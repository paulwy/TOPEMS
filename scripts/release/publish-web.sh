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

# sha256：macOS 用 shasum，Linux 通常是 sha256sum；输出统一为 <hash>。
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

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
# 本脚本真正实现的能力集合（单一事实源）。--self-check 打印，fastlane 解析比对；
# 不再 grep 源码里的 case 字符串——注释中出现 “--via)” 也会被误判为已支持。
CAPS="--prebuilt --sha --keep --via"
# 预检要求发布卷至少剩余的字节数（默认 512MiB）；设为 0 关闭余量硬门槛。
WEB_MIN_FREE_BYTES="${TOPEMS_WEB_MIN_FREE_BYTES:-536870912}"
SELF_CHECK=0
MIN_VERSION=""
EXPECT_SHA=""
WANT_VERSION=0
WANT_HELP=0

# 版本比较：actual>=required 返回 0。优先 python3；缺失时用 awk 按 “.” 分段整数比较，
# 不把 python3 当成隐形前置（否则缺 python3 会让预检莫名失败、前端被静默跳过）。
version_ge() {
  local a="$1" b="$2"
  # 两条路径语义必须一致：按 “.” 切分、非数字段按 0、不足三段补 0，再逐段比较。
  if command -v python3 >/dev/null 2>&1; then
    python3 - "$a" "$b" <<'PY'
import sys, re
def v(s):
    out = []
    for x in (s.split(".") + ["0", "0"])[:3]:
        m = re.match(r"\d+", x)
        out.append(int(m.group()) if m else 0)
    return tuple(out)
sys.exit(0 if v(sys.argv[1]) >= v(sys.argv[2]) else 1)
PY
  else
    awk -v a="$a" -v b="$b" 'BEGIN{
      split(a,A,"."); split(b,B,".");
      for(i=1;i<=3;i++){ if(A[i]=="")A[i]=0; if(B[i]=="")B[i]=0; }
      for(i=1;i<=3;i++){
        if(A[i]+0 > B[i]+0) exit 0;
        if(A[i]+0 < B[i]+0) exit 1;
      }
      exit 0;
    }'
  fi
}

# 发布目标只读预检：目录可写（不存在则父目录可写）+ 卷余量。不创建/修改任何东西。
# 注意：[ -w ] 只按“当前执行身份”判定（fastlane 经 ssh 以实际发布用户 xingzhai 运行，
# 与后续真实发布同一身份）；若将来改用别的用户跑预检，需在该用户下重跑，不能据此推断
# 发布用户一定可写。
check_publish_target() {
  local target="$DIST_ROOT" parent df_path avail_kb min_kb
  if [ -e "$target" ]; then
    if [ ! -w "$target" ]; then
      echo "self-check FAIL: 发布目录不可写: $target" >&2
      return 1
    fi
  else
    parent="$(dirname "$target")"
    if [ ! -w "$parent" ]; then
      echo "self-check FAIL: 发布目录不存在且父目录不可写: $parent" >&2
      return 1
    fi
  fi
  df_path="$target"; [ -e "$df_path" ] || df_path="$(dirname "$target")"
  avail_kb="$(df -Pk "$df_path" 2>/dev/null | awk 'NR==2{print $4}')" || avail_kb=""
  if [[ "$avail_kb" =~ ^[0-9]+$ ]]; then
    min_kb=$(( WEB_MIN_FREE_BYTES / 1024 ))
    if [ "$min_kb" -gt 0 ] && [ "$avail_kb" -lt "$min_kb" ]; then
      echo "self-check FAIL: 发布卷剩余 ${avail_kb}KiB 低于阈值 ${min_kb}KiB（TOPEMS_WEB_MIN_FREE_BYTES 可调，0 关闭）" >&2
      return 1
    fi
  else
    echo "self-check WARN: 无法读取 $df_path 所在卷余量（df 失败），跳过余量判定" >&2
  fi
  return 0
}

while [ $# -gt 0 ]; do
  case "$1" in
    --sha)
      [ -n "${2:-}" ] || { echo "--sha 缺少值" >&2; exit 2; }
      SHA="$2"; shift 2 ;;
    --prebuilt)
      [ -n "${2:-}" ] || { echo "--prebuilt 缺少目录" >&2; exit 2; }
      PREBUILT="$2"; DO_BUILD=0; shift 2 ;;
    --keep)
      [ -n "${2:-}" ] || { echo "--keep 缺少值" >&2; exit 2; }
      KEEP="$2"; shift 2 ;;
    --dist-root)
      [ -n "${2:-}" ] || { echo "--dist-root 缺少目录" >&2; exit 2; }
      DIST_ROOT="$2"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    --skip-nginx) DO_NGINX=0; shift ;;
    --skip-verify) DO_VERIFY=0; shift ;;
    --allow-non-main) ALLOW_NONMAIN=1; shift ;;
    --via)
      [ -n "${2:-}" ] || { echo "--via 缺少来源标识" >&2; exit 2; }
      VIA="$2"; shift 2 ;;
    --version) WANT_VERSION=1; shift ;;
    --self-check) SELF_CHECK=1; shift ;;
    --min-version)
      [ -n "${2:-}" ] || { echo "--min-version 缺少版本号" >&2; exit 2; }
      MIN_VERSION="$2"; shift 2 ;;
    --expect-sha256)
      [ -n "${2:-}" ] || { echo "--expect-sha256 缺少哈希" >&2; exit 2; }
      EXPECT_SHA="$2"; shift 2 ;;
    -h|--help) WANT_HELP=1; shift ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

# 早退参数放到参数解析之后：先把所有参数校验完（未知参数/缺值仍 exit 2），再响应
# --version/--help，避免 “--via x --version” 提前退出而掩盖后面的参数错误。
if [ "$WANT_HELP" = 1 ]; then sed -n '1,30p' "$0"; exit 0; fi
if [ "$WANT_VERSION" = 1 ]; then echo "publish-web $PUBLISH_WEB_VERSION"; exit 0; fi

# 本脚本自身 sha256 只算一次（预检比对与 OK 输出共用）。
# 先把 $0 解析成绝对路径，避免调用方在脚本运行期间改变工作目录导致相对路径失效。
SELF_PATH="$(cd "$(dirname "$0")" 2>/dev/null && pwd)/$(basename "$0")"
SELF_SHA="$(sha256_of "$SELF_PATH")"

# ── 远程预检（fastlane 调用）：不执行真实发布，只验证脚本版本/能力/完整性/目标可写 ──
if [ "$SELF_CHECK" = "1" ]; then
  if [ -n "$MIN_VERSION" ] && ! version_ge "$PUBLISH_WEB_VERSION" "$MIN_VERSION"; then
    echo "self-check FAIL: version $PUBLISH_WEB_VERSION < required $MIN_VERSION" >&2
    exit 1
  fi
  if [ -n "$EXPECT_SHA" ] && [ "$SELF_SHA" != "$EXPECT_SHA" ]; then
    echo "self-check FAIL: sha256 mismatch actual=$SELF_SHA expected=$EXPECT_SHA" >&2
    exit 1
  fi
  if ! check_publish_target; then exit 1; fi
  # 人类可读的一行摘要 + 机器可解析的独占行（fastlane 用锚定前缀提取，避免依赖
  # 单行固定格式/贪婪 sed）。
  echo "self-check OK version=$PUBLISH_WEB_VERSION caps=$CAPS sha256=$SELF_SHA dist=$DIST_ROOT"
  echo "caps=$CAPS"
  echo "sha256=$SELF_SHA"
  exit 0
fi

# 真实发布若带 --expect-sha256（fastlane 预检后、pnpm install+build 数分钟内生产
# 工作树可能被改动），在此再钉一次当前脚本哈希，确保“预检的那份”就是“执行的这份”。
if [ -n "$EXPECT_SHA" ] && [ "$SELF_SHA" != "$EXPECT_SHA" ]; then
  # 这是“真实发布前的二次钉版”，不是 --self-check 预检；前缀区分，避免排障时误判。
  echo "publish-web FAIL: 实际执行脚本 sha256=$SELF_SHA 与预检钉版 $EXPECT_SHA 不符，拒绝发布" >&2
  exit 2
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
INDEX_SHA="$(sha256_of "$TARGET/web/index.html" 2>/dev/null || true)"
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
