#!/bin/bash
# =====================================================================
# publish-web.sh — 生产前端发布（必须持发布锁）
# =====================================================================
# 背景（2026-12-10）：dist/ 下的发布目录是手工建的——`pnpm build` 完手工
# rsync 到 `dist/topems-web-<sha>-<时间>/web`、手工 `ln -sfn` 切 current，
# 老目录没人清，一天就堆到 60 个、2.1G。2026-12-10 手工清过一次。
#
# 本脚本把这条流水线固定下来：
#   构建 → 命名目录（topems-web-<9位sha>-<YYYYMMDD-HHMMSS>）→ 原子切 current
#   → nginx 校验并 reload → 逐字节核对线上 index.html → 清理旧目录（默认留 3 个）
#
# 与 install-release.sh / restart-prod.sh 共用 ~/.topems-release.lock：
# 拿不到锁直接退出、不排队。
#
# 用法：
#   bash scripts/release/publish-web.sh                    # 从当前 HEAD 构建并发布
#   bash scripts/release/publish-web.sh --sha <sha>        # 指定版本号（仅用于命名）
#   bash scripts/release/publish-web.sh --prebuilt <dir>   # 用已构建好的目录，跳过 pnpm build
#   bash scripts/release/publish-web.sh --keep 5           # 保留 5 个版本目录
#   bash scripts/release/publish-web.sh --dry-run          # 只打印计划，不构建不切换
#   bash scripts/release/publish-web.sh --via fastlane@air # 记录调用来源（写入 RELEASES/台账）
#
# 留痕：成功后追加 releases/RELEASES.md（web 段）与 deploy-registry.tsv；
#       不写 ops/release-ledger.jsonl（那是二进制安装账本，prune 取末行判活跃版本）。
#
# 防呆：默认只允许在 HEAD == origin/main 且 apps/web 无未提交改动时构建；
#       临时构建可用 --allow-non-main 越过（会写进日志）。
#
# 退出码：0 成功；1 校验失败（已自动回滚 current）；2 参数错误；3 锁被占用
# =====================================================================
set -euo pipefail

REPO="${TOPEMS_REPO:-$HOME/topems}"
DIST_ROOT="${TOPEMS_DIST_ROOT:-$REPO/dist}"
WEB_APP="$REPO/apps/web"
SITE_URL="${TOPEMS_WEB_URL:-https://www.topmap.net/}"
KEEP=3
DRY=0
DO_BUILD=1
DO_NGINX=1
DO_VERIFY=1
ALLOW_NONMAIN=0
PREBUILT=""
SHA=""
VIA="publish-web"
TS="$(date +%Y%m%d-%H%M%S)"
# 脚本能力版本：fastlane 远程预检据此判断生产工作树里的 publish-web.sh 是否足够新。
PUBLISH_WEB_VERSION="1.1.0"
SELF_CHECK=0
MIN_VERSION=""
EXPECT_SHA=""

while [ $# -gt 0 ]; do
  case "$1" in
    --sha) SHA="${2:-}"; shift 2 ;;
    --prebuilt) PREBUILT="${2:-}"; DO_BUILD=0; shift 2 ;;
    --keep) KEEP="${2:-}"; shift 2 ;;
    --dist-root) DIST_ROOT="${2:-}"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    --skip-nginx) DO_NGINX=0; shift ;;
    --skip-verify) DO_VERIFY=0; shift ;;
    --allow-non-main) ALLOW_NONMAIN=1; shift ;;
    --via) VIA="${2:-}"; shift 2 ;;
    --version) echo "publish-web $PUBLISH_WEB_VERSION"; exit 0 ;;
    --self-check) SELF_CHECK=1; shift ;;
    --min-version) MIN_VERSION="${2:-}"; shift 2 ;;
    --expect-sha256) EXPECT_SHA="${2:-}"; shift 2 ;;
    -h|--help) sed -n '1,30p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

# ── 远程预检（fastlane 调用）：不执行真实发布，只验证脚本版本/能力/完整性 ──
if [ "$SELF_CHECK" = "1" ]; then
  CAPS="--prebuilt --sha --keep --via"
  MISSING=""
  for c in $CAPS; do
    if ! grep -q -- "$c)" "$0"; then MISSING="$MISSING $c"; fi
  done
  if [ -n "$MIN_VERSION" ]; then
    if ! python3 - "$PUBLISH_WEB_VERSION" "$MIN_VERSION" <<'PY'
import sys
def v(s):
    return tuple(int(x) for x in (s.split(".") + ["0", "0"])[:3] if x.isdigit())
sys.exit(0 if v(sys.argv[1]) >= v(sys.argv[2]) else 1)
PY
    then
      echo "self-check FAIL: version $PUBLISH_WEB_VERSION < required $MIN_VERSION" >&2
      exit 1
    fi
  fi
  if [ -n "$EXPECT_SHA" ]; then
    ACTUAL_SHA="$(shasum -a 256 "$0" | awk '{print $1}')"
    if [ "$ACTUAL_SHA" != "$EXPECT_SHA" ]; then
      echo "self-check FAIL: sha256 mismatch actual=$ACTUAL_SHA expected=$EXPECT_SHA" >&2
      exit 1
    fi
  fi
  if [ -n "$MISSING" ]; then
    echo "self-check FAIL: 缺少参数支持:$MISSING" >&2
    exit 1
  fi
  echo "self-check OK version=$PUBLISH_WEB_VERSION caps=$CAPS sha256=$(shasum -a 256 "$0" | cut -c1-12)"
  exit 0
fi

case "$KEEP" in ''|*[!0-9]*) echo "--keep 必须是正整数" >&2; exit 2 ;; esac
[ "$KEEP" -ge 1 ] || { echo "--keep 至少为 1" >&2; exit 2; }

LOG="$REPO/logs/web-release.log"
mkdir -p "$(dirname "$LOG")"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG"; }
err() { printf '%s ERROR %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG" >&2; }

# ── 版本号 ──
if [ -z "$SHA" ]; then
  SHA="$(git -C "$REPO" rev-parse HEAD 2>/dev/null || true)"
fi
[ -n "$SHA" ] || { err "取不到版本号，用 --sha 指定"; exit 2; }
SHORT="$(printf '%s' "$SHA" | cut -c1-9)"
NAME="topems-web-${SHORT}-${TS}"
TARGET="$DIST_ROOT/$NAME"

# ── 锁 ──
LOCK="$REPO/scripts/release/release-lock.sh"
if [ "$DRY" -eq 0 ]; then
  if ! bash "$LOCK" acquire "publish-web $NAME" --pid "$$"; then
    err "发布锁被占用，未做任何改动"
    exit 3
  fi
  trap 'bash "$LOCK" release --pid "$$" >/dev/null 2>&1 || true' EXIT
else
  bash "$LOCK" status >/dev/null 2>&1 || true
fi

log "publish start name=$NAME site=$SITE_URL keep=$KEEP dry=$DRY"

# ── 构建 ──
if [ "$DO_BUILD" -eq 1 ] && [ "$DRY" -eq 0 ]; then
  head_sha="$(git -C "$REPO" rev-parse HEAD 2>/dev/null || echo none)"
  main_sha="$(git -C "$REPO" rev-parse origin/main 2>/dev/null || echo none)"
  if [ "$ALLOW_NONMAIN" -eq 0 ] && [ "$head_sha" != "$main_sha" ]; then
    err "工作树 HEAD=$head_sha 不是 origin/main=${main_sha}，拒绝构建发布（确认无误后加 --allow-non-main）"
    exit 2
  fi
  # 必须连索引一起查：`git diff --quiet` 只比工作区 vs 索引，改动一旦 git add
  # 进索引就会被判成「干净」，未评审的内容会直接被打进产物。
  # -uno 只看已跟踪文件，避免 apps/web 下未忽略的临时文件把发版卡死。
  if [ "$ALLOW_NONMAIN" -eq 0 ] && [ -n "$(git -C "$REPO" status --porcelain -uno -- apps/web)" ]; then
    err "apps/web 有未提交或已暂存改动，拒绝构建发布（确认无误后加 --allow-non-main）"
    exit 2
  fi
fi

if [ "$DO_BUILD" -eq 1 ]; then
  SRC="$WEB_APP/dist"
  if [ "$DRY" -eq 1 ]; then
    SRC=""
    log "[dry-run] 将构建 apps/web（HEAD=${SHORT}）"
  else
    log "build apps/web (HEAD=$SHORT)"
    ( cd "$WEB_APP" && pnpm build ) >"$REPO/logs/web-build.log" 2>&1 || {
      err "pnpm build 失败，见 logs/web-build.log"; exit 1; }
  fi
else
  SRC="$PREBUILT"
  [ -n "$SRC" ] && [ -d "$SRC" ] || { err "--prebuilt 目录不存在: ${SRC:-<空>}"; exit 2; }
fi

if [ -n "${SRC:-}" ] && [ ! -f "$SRC/index.html" ]; then
  err "构建产物缺 index.html: $SRC"; exit 1
fi

if [ "$DRY" -eq 0 ]; then
  # ── 落盘 ──
  mkdir -p "$TARGET/web"
  rsync -a --delete "$SRC"/ "$TARGET/web"/
  {
    echo "sha=$SHA"
    echo "name=$NAME"
    echo "built_at=$(date '+%F %T')"
    echo "host=$(hostname -s)"
  } > "$TARGET/VERSION"
  [ -s "$TARGET/web/index.html" ] || { err "落盘后 index.html 为空"; rm -rf -- "$TARGET"; exit 1; }
  log "staged $TARGET ($(du -sh "$TARGET" | cut -f1))"
else
  log "[dry-run] 会落盘到 ${TARGET}（来源 ${SRC:-apps/web/dist}）"
fi

# ── 切 current ──
PREV="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
if [ "$DRY" -eq 0 ]; then
  ln -sfn "$NAME" "$DIST_ROOT/.current.new"
  mv -fh "$DIST_ROOT/.current.new" "$DIST_ROOT/current"
  CUR="$(readlink "$DIST_ROOT/current")"
  [ "$CUR" = "$NAME" ] || { err "current 未指向新版本（现在 ${CUR}）"; exit 1; }
  log "current -> $CUR (prev=${PREV:-无})"
else
  log "[dry-run] 会把 current 从 ${PREV:-无} 切到 $NAME"
fi

# ── nginx ──
NGINX="$(command -v nginx || echo /opt/homebrew/bin/nginx)"
NGINX_CONFS=(/opt/homebrew/etc/nginx/servers/topems.conf /opt/homebrew/etc/nginx/servers/topems-ssl.conf)
if [ "$DRY" -eq 0 ]; then
  if [ "$DO_NGINX" -eq 0 ]; then
    log "跳过 nginx reload（--skip-nginx）"
  elif grep -qs "dist/current" "${NGINX_CONFS[@]}" 2>/dev/null; then
    bash "$REPO/scripts/verify-nginx-config.sh" --require >/dev/null 2>&1 || {
      err "nginx 配置校验失败，回滚 current"
      [ -n "$PREV" ] && { ln -sfn "$PREV" "$DIST_ROOT/.current.new"; mv -fh "$DIST_ROOT/.current.new" "$DIST_ROOT/current"; }
      exit 1; }
    "$NGINX" -s reload
    log "nginx reloaded"
  else
    log "nginx 配置未指向 dist/current，跳过 reload"
  fi
fi

# ── 线上核对：返回 200 且 index.html 与落盘逐字节一致 ──
if [ "$DO_VERIFY" -eq 0 ]; then
  log "跳过线上核对（--skip-verify）"
elif [ "$DRY" -eq 0 ]; then
  CODE="$(curl -s -m 10 -o /tmp/publish-web-index.html -w '%{http_code}' "$SITE_URL" || echo 000)"
  if [ "$CODE" != "200" ] || ! cmp -s /tmp/publish-web-index.html "$TARGET/web/index.html"; then
    err "线上核对失败 code=${CODE}，回滚 current 到 ${PREV:-无}"
    if [ -n "$PREV" ]; then
      ln -sfn "$PREV" "$DIST_ROOT/.current.new"; mv -fh "$DIST_ROOT/.current.new" "$DIST_ROOT/current"
      "$NGINX" -s reload || true
    fi
    exit 1
  fi
  log "verified $SITE_URL code=200 index 一致"
else
  log "[dry-run] 会核对 $SITE_URL 返回 200 且 index.html 一致"
fi

# ── 清理旧目录（只动 topems-web-*，永不动 current 指向的那个）──
prune() {
  local keep="$1" cur="$2" d base n=0
  while IFS= read -r d; do
    [ -n "$d" ] || continue
    base="$(basename "$d")"
    case "$d" in "$DIST_ROOT"/topems-web-*/) ;; *) continue ;; esac
    if [ "$base" = "$cur" ]; then n=$((n + 1)); continue; fi
    if [ "$n" -lt "$keep" ]; then n=$((n + 1)); continue; fi
    if [ "$DRY" -eq 1 ]; then log "[dry-run] 会删除 $base"; else
      rm -rf -- "$d" && log "pruned $base"
    fi
  done < <(ls -1dt "$DIST_ROOT"/topems-web-*/ 2>/dev/null || true)
}
prune "$KEEP" "$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"

log "publish done name=$NAME"

# ── 自证：发布完立刻按同一判据复核一遍（VERSION / 日志 / 指针 / index）──
VERIFY="$(cd "$(dirname "$0")" && pwd)/verify-web-release.sh"
if [ -x "$VERIFY" ]; then
  if OUT="$(bash "$VERIFY" --dist-root "$DIST_ROOT" --expect-sha "$SHA" 2>&1)"; then
    log "self-check $OUT"
  else
    err "自证失败：$OUT"
    exit 1
  fi
fi

# ── 留痕：RELEASES.md（人类发布账本）+ deploy-registry.tsv（变更台账）──
# 不写 ops/release-ledger.jsonl：那是二进制安装账本（prune-releases 取末行
# bin_sha256 判定活跃版本），混入 web 记录会破坏其 schema。
# 此时站点已切换并通过线上核对/自证；写账失败不回滚（回滚只发生在前面的校验失败分支），
# 但 RELEASES.md 追加失败要非零退出，便于 fastlane/CI 发现“已发布但漏账”。
RELEASES_MD="$REPO/releases/RELEASES.md"
mkdir -p "$(dirname "$RELEASES_MD")"
INDEX_SHA="$(shasum -a 256 "$TARGET/web/index.html" 2>/dev/null | awk '{print $1}')"
if ! {
  echo "## $(date '+%Y-%m-%d %H:%M:%S') ${SHA} (web)"
  echo "- 前端目录: $NAME"
  echo "- index.sha256: ${INDEX_SHA:-unknown}"
  echo "- 来源: ${PREBUILT:-apps/web 构建}（via ${VIA}）"
  if [ "$DO_VERIFY" = "1" ]; then
    echo "- 线上核对: ${SITE_URL} code=200 且 index 逐字节一致"
  else
    echo "- 线上核对: 已跳过（--skip-verify），未做逐字节比对"
  fi
  echo "- 保留策略: keep=${KEEP}；current 由 publish-web.sh 原子切换"
  echo ""
} >> "$RELEASES_MD"; then
  err "RELEASES.md 追加失败: $RELEASES_MD"
  exit 1
fi
log "RELEASES.md 已追加 web 条目: $NAME"

DEPLOY_RECORD="$REPO/scripts/ops/deploy-record.sh"
if [ -x "$DEPLOY_RECORD" ]; then
  if ! bash "$DEPLOY_RECORD" \
      --kind web --target "$NAME" \
      --note "publish-web 发布（${SHA:0:9}，index ${INDEX_SHA:0:12}，keep=${KEEP}，via ${VIA}）" \
      --operator "${USER:-unknown}" \
      --registry "$REPO/deploy-registry.tsv" >/dev/null 2>&1; then
    err "deploy-registry.tsv 登记失败（不影响已切换版本，需人工补登记）"
  fi
else
  err "deploy-record.sh 不存在，跳过 deploy-registry 登记"
fi
