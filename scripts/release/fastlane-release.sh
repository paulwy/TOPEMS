#!/bin/bash
# =====================================================================
# fastlane-release.sh — 开发直连生产快车道（air 侧一键/定时发布）
# =====================================================================
# 定位：www.topmap.net 由 xingzhai 生产机直接对外，开发需要及时上线。
#       本脚本在 air 上按「origin/main 有新提交」自动构建、打包、安装，
#       安装仍走唯一入口 install-release.sh（备份/重签/DSN 断言/探针/自动回滚/记账）。
#
# 调用方式：
#   ./fastlane-release.sh --check   # 只判定「该不该发」，不构建、不碰生产
#   ./fastlane-release.sh --run     # 执行一轮（launchd 每 5 分钟调用）
#
# 安全边界（缺一不可，任一不满足就本轮跳过并记录原因）：
#   1) 暂停开关：$HOME/topems-release/PAUSE 存在即不发布
#   2) 单实例：本机 run.lock + 生产端 install-release 的 release-lock 双层互斥
#   3) 合批：主干最新提交需「冷却」≥ TIP_AGE 秒，避免一个 PR 一次构建
#   4) 限速：两次发布间隔 ≥ MIN_INTERVAL；每小时 ≤ MAX_PER_HOUR 次
#   5) 迁移闸门：只自动应用「非破坏性」迁移；命中破坏性守卫的一律停下等人
#   6) 失败隔离：构建/安装失败的 sha 进黑名单，不自动重试同一份代码
#
# 产物与留痕：
#   $HOME/topems-release/{pkgs,fastlane.log,status.json,releases.log,bad-shas.txt}
#   生产端：releases/RELEASES.md + ops/release-ledger.jsonl（install-release.sh 写）
# =====================================================================
set -uo pipefail

SELF_DIR="$(cd "$(dirname "$0")" && pwd)"
# REPO 解析需同时兼容两种布局：
#   1) 仓库内 scripts/release/fastlane-release.sh：上两级是仓库根（.git 为目录或文件）；
#   2) 部署副本 ~/topems-release/bin/fastlane-release.sh（仓库外，由同步流程拷贝）：
#      上两级是 $HOME，不能据此当仓库根。
# 优先级：TOPEMS_REPO 显式指定 > 仓库内自动探测 > $HOME/TOPEMS 默认。
if [ -n "${TOPEMS_REPO:-}" ]; then
  REPO="$TOPEMS_REPO"
elif [ -e "$SELF_DIR/../../.git" ]; then
  REPO="$(cd "$SELF_DIR/../.." && pwd)"
else
  REPO="$HOME/TOPEMS"
fi
WT="${TOPEMS_FASTLANE_WT:-$HOME/ws/topems-release}"
DIR="${TOPEMS_FASTLANE_DIR:-$HOME/topems-release}"
PROD="${TOPEMS_PROD_HOST:-topems-prod}"
PROD_REPO="${TOPEMS_PROD_REPO:-/Users/xingzhai/topems}"
PSQL_PROD="${TOPEMS_PROD_PSQL:-/opt/homebrew/bin/psql}"
LOCK="$DIR/run.lock"

MIN_INTERVAL_SEC="${TOPEMS_FASTLANE_MIN_INTERVAL:-480}"   # 8 分钟
TIP_AGE_SEC="${TOPEMS_FASTLANE_TIP_AGE:-0}"               # 默认不冷却：提交持续不断时按轮次快照发布
MAX_PER_HOUR="${TOPEMS_FASTLANE_MAX_PER_HOUR:-6}"
MIN_FREE_GB="${TOPEMS_FASTLANE_MIN_FREE_GB:-20}"
KEEP_LOCAL_PKGS="${TOPEMS_FASTLANE_KEEP_PKGS:-3}"
SMOKE_PORT="${TOPEMS_FASTLANE_SMOKE_PORT:-18199}"
SMOKE_DB="${TOPEMS_FASTLANE_SMOKE_DB:-topems_smoke}"
WEB_ENABLED="${TOPEMS_FASTLANE_WEB:-1}"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin:${PATH:-}"
export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"

MODE="run"
for a in "$@"; do
  case "$a" in
    --check|--dry-run) MODE="check" ;;
    --run) MODE="run" ;;
    --help|-h) sed -n '2,40p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数: $a" >&2; exit 2 ;;
  esac
done

mkdir -p "$DIR/pkgs"
LOG="$DIR/fastlane.log"
STATUS="$DIR/status.json"
BAD="$DIR/bad-shas.txt"
RELEASES_LOG="$DIR/releases.log"

log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG"; }
stage() { log "== $*"; }

# 记录本次运行的脚本指纹；仓库内副本与运行副本不一致时告警（多为其他会话把旧内容写回）
SELF_SHA="$(shasum -a 256 "$0" 2>/dev/null | cut -c1-12)"
repo_script="$REPO/scripts/release/fastlane-release.sh"
if [ -f "$repo_script" ] && [ "$(shasum -a 256 "$repo_script" 2>/dev/null | cut -c1-12)" != "$SELF_SHA" ]; then
  log "注意：仓库内脚本（$(shasum -a 256 "$repo_script" 2>/dev/null | cut -c1-12)）与运行副本（${SELF_SHA}）不一致，以运行副本为准"
fi

# ---------- 机器身份断言（2026-12-11）----------
# 发布端只有 air 一条。把 ~/topems-release 整个拷到别的机器也能跑，故按硬件 UUID 认机；
# 换机需显式改 TOPEMS_FASTLANE_HOST_UUID，避免「谁都能发」退化成事故。
AIR_HOST_UUID="${TOPEMS_FASTLANE_HOST_UUID:-5896EB72-8CAD-57C9-816A-27FBA4938970}"
host_uuid() { ioreg -rd1 -c IOPlatformExpertDevice 2>/dev/null | awk -F'"' '/IOPlatformUUID/{print $4}'; }
assert_release_host() {
  local uuid
  uuid="$(host_uuid)"
  if [ "$uuid" != "$AIR_HOST_UUID" ]; then
    log "拒绝执行：本机 UUID=${uuid:-未知} ≠ 发布机 air(${AIR_HOST_UUID})"
    log "                发布端只有 air；确需换机请显式设置 TOPEMS_FASTLANE_HOST_UUID 并更新文档"
    exit 9
  fi
}
assert_release_host

write_status() { # $1=action $2=reason
  FL_TS="$(date '+%F %T')"
  export FL_TS FL_ACTION="$1" FL_REASON="$2" \
         FL_MAIN="$MAIN_SHA" FL_PROD="$PROD_COMMIT" FL_PKG="${PKG_NAME:-}" \
         FL_RESULT="${RESULT:-skip}" FL_BUILD_SECS="${BUILD_SECS:-0}" \
         FL_STATUS="$STATUS" FL_SKIPLOG="$DIR/skip-log.jsonl" \
         FL_TRIGGER="${TOPEMS_FASTLANE_TRIGGER:-launchd}"
  # shellcheck disable=SC2086
  python3 - <<'PY' 2>/dev/null || true
import json, os
st = {
    "ts": os.environ.get("FL_TS"),
    "action": os.environ.get("FL_ACTION"),
    "reason": os.environ.get("FL_REASON"),
    "main_sha": os.environ.get("FL_MAIN"),
    "prod_sha": os.environ.get("FL_PROD"),
    "pkg": os.environ.get("FL_PKG") or None,
    "result": os.environ.get("FL_RESULT"),
    "build_secs": int(os.environ.get("FL_BUILD_SECS") or 0),
    "trigger": os.environ.get("FL_TRIGGER") or "launchd",
}
open(os.environ["FL_STATUS"], "w", encoding="utf-8").write(json.dumps(st, ensure_ascii=False, indent=1) + "\n")

# 跳过/失败历史：check-release-freshness.mjs 用它判「同一原因连续跳过 N 次」，
# 只留最近 200 行，避免无限增长。写失败不影响发布主流程。
skip_log = os.environ.get("FL_SKIPLOG")
if skip_log and st["action"] == "skip":
    line = json.dumps({"ts": st["ts"], "reason": st["reason"], "main_sha": st["main_sha"]}, ensure_ascii=False)
    try:
        prev = []
        if os.path.exists(skip_log):
            with open(skip_log, encoding="utf-8") as fh:
                prev = [ln for ln in fh.read().split("\n") if ln.strip()]
        prev.append(line)
        with open(skip_log, "w", encoding="utf-8") as fh:
            fh.write("\n".join(prev[-200:]) + "\n")
    except Exception:
        pass
PY
}

notify() {
  command -v osascript >/dev/null 2>&1 || return 0
  osascript -e "display notification \"$1\" with title \"TOPEMS 快车道\"" >/dev/null 2>&1 || true
}

die_skip() { # $1=reason $2=message
  REASON="$1"; RESULT="skip"
  log "跳过：$2"
  write_status "skip" "$REASON"
  exit 0
}

# ---------- 单实例锁（带陈旧回收）----------
acquire_lock() {
  if mkdir "$LOCK" 2>/dev/null; then
    printf '%s\n' $$ > "$LOCK/pid"
    trap 'rm -rf "$LOCK"' EXIT INT TERM
    return 0
  fi
  local pid; pid="$(cat "$LOCK/pid" 2>/dev/null || true)"
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    return 1
  fi
  log "回收陈旧锁（pid=${pid:-unknown} 已不存在）"
  rm -rf "$LOCK"
  mkdir "$LOCK" 2>/dev/null && printf '%s\n' $$ > "$LOCK/pid" && trap 'rm -rf "$LOCK"' EXIT INT TERM
}

acquire_lock || { log "另一轮快车道仍在运行，本轮退出"; exit 0; }

MAIN_SHA=""; PROD_COMMIT=""; REASON=""; RESULT="skip"; PKG_NAME=""; BUILD_SECS=0

# ---------- 0 暂停开关 ----------
[ -f "$DIR/PAUSE" ] && die_skip paused "存在 PAUSE 开关（$DIR/PAUSE），暂停自动发布"

# ---------- 1 取主干 ----------
stage "1/10 同步 origin/main"
git -C "$REPO" fetch -q origin main || die_skip fetch_failed "git fetch 失败"
MAIN_SHA="$(git -C "$REPO" rev-parse origin/main)" || die_skip rev_parse_failed "解析 origin/main 失败"
MAIN_SHORT="$(printf '%s' "$MAIN_SHA" | cut -c1-9)"
log "主干 ${MAIN_SHORT} $(git -C "$REPO" log -1 --format='%s' origin/main | cut -c1-60)"

# ---------- 2 生产当前版本 ----------
stage "2/10 读取生产版本"
PROD_COMMIT="$(ssh -o BatchMode=yes -o ConnectTimeout=8 "$PROD" \
  "tail -1 $PROD_REPO/ops/release-ledger.jsonl" 2>/dev/null \
  | python3 -c 'import json,sys
try:
    d=json.loads(sys.stdin.read() or "{}")
except Exception:
    d={}
print(d.get("commit") or d.get("revision") or "")' 2>/dev/null)"
if [ -z "$PROD_COMMIT" ]; then
  die_skip prod_unreachable "读不到生产发布账本（ssh/台账异常），本轮不发布"
fi
log "生产 ${PROD_COMMIT}"
PROD_SHORT="$(printf '%s' "$PROD_COMMIT" | cut -c1-9)"

[ "$PROD_SHORT" = "$MAIN_SHORT" ] && die_skip up_to_date "生产已是最新 ${PROD_COMMIT}"

if git -C "$REPO" cat-file -e "${PROD_COMMIT}^{commit}" 2>/dev/null; then
  git -C "$REPO" merge-base --is-ancestor "$PROD_COMMIT" "$MAIN_SHA" 2>/dev/null \
    || die_skip prod_diverged "生产版本 ${PROD_COMMIT} 不是主干祖先（分叉/回滚态），需人工确认"
  # 反向：生产装了主干之外的更新提交（另一路发布/未合入），本轮会把生产往回带
  if git -C "$REPO" merge-base --is-ancestor "$MAIN_SHA" "$PROD_COMMIT" 2>/dev/null \
     && [ "${TOPEMS_FASTLANE_ALLOW_DOWNGRADE:-0}" != "1" ]; then
    die_skip prod_ahead "生产 ${PROD_COMMIT} 领先主干（含未合入提交），拒绝回退；确需降级设 TOPEMS_FASTLANE_ALLOW_DOWNGRADE=1"
  fi
else
  die_skip prod_unknown "生产版本 ${PROD_COMMIT} 本机仓库不存在，需人工确认"
fi

# ---------- 3 合批与限速 ----------
stage "3/10 合批与限速"
tip_ts="$(git -C "$REPO" log -1 --format=%ct origin/main)"
age=$(( $(date +%s) - tip_ts ))
if [ "$TIP_AGE_SEC" -gt 0 ] && [ "$age" -lt "$TIP_AGE_SEC" ]; then
  die_skip tip_too_new "主干最新提交仅 ${age}s，等待合批（≥${TIP_AGE_SEC}s）"
fi

last_ts="$(cat "$DIR/last_release_epoch" 2>/dev/null || echo 0)"
[ $(( $(date +%s) - last_ts )) -lt "$MIN_INTERVAL_SEC" ] \
  && die_skip throttled "距上次发布不足 ${MIN_INTERVAL_SEC}s"

if [ -f "$RELEASES_LOG" ]; then
  hour_count="$(awk -v since="$(( $(date +%s) - 3600 ))" '$1 >= since {c++} END{print c+0}' "$RELEASES_LOG" 2>/dev/null)"
else
  hour_count=0
fi
[ "${hour_count:-0}" -ge "$MAX_PER_HOUR" ] && die_skip rate_limited "过去一小时已发布 ${hour_count} 次（上限 ${MAX_PER_HOUR}）"

# ---------- 4 黑名单 ----------
if [ -f "$BAD" ] && grep -qx "$MAIN_SHORT" "$BAD" 2>/dev/null; then
  die_skip bad_sha "该提交此前构建/安装失败（$BAD 记录），等新提交覆盖"
fi

# ---------- 5 磁盘 ----------
free_gb="$(df -g "$HOME" | awk 'NR==2{print $4}')"
[ "${free_gb:-0}" -lt "$MIN_FREE_GB" ] && die_skip low_disk "磁盘可用 ${free_gb}G < ${MIN_FREE_GB}G"

# ---------- 6 更新构建工作树 ----------
stage "4/10 更新构建工作树 $WT"
if [ ! -e "$WT/.git" ]; then
  mkdir -p "$(dirname "$WT")"
  git -C "$REPO" worktree add --detach "$WT" origin/main >/dev/null 2>&1 \
    || die_skip wt_create_failed "无法创建构建工作树 $WT"
fi
git -C "$WT" fetch -q origin main || die_skip wt_fetch_failed "工作树 fetch 失败"
git -C "$WT" checkout -q --detach "$MAIN_SHA" || die_skip wt_checkout_failed "工作树 checkout $MAIN_SHORT 失败"
git -C "$WT" reset -q --hard "$MAIN_SHA"
git -C "$WT" clean -qfd
# 构建期只读环境变量：避免缺 .env 导致 build.rs/编译期宏取不到配置
if [ ! -f "$WT/.env" ] && [ -f "$REPO/.env" ]; then cp "$REPO/.env" "$WT/.env"; fi
log "工作树就绪：$(git -C "$WT" rev-parse --short HEAD)"

# ---------- 7 迁移闸门 ----------
stage "5/10 迁移闸门"
# 闸门结果按 main sha 记忆：同一份树重扫一遍迁移目录要 3~5 分钟（每版本两次 SSH），
# 而 main 未变时待应用集合必然不变（人工应用只会让它变小），因此同 sha 直接复用。
# 缓存键是「main sha + 生产账本水位」两个值：只看 sha 不够——生产库从备份恢复、
# 或有人回退 _sqlx_migrations 时，同一份树下的待应用集合会变大，只看 sha 就会跳过
# 整个闸门，把新二进制装在旧 schema 上。多一次 max(version) 探针换这个假设变成事实。
GATE_MARK="$DIR/gate-passed.sha"
GATE_CACHE_HIT=0
if [ "$MODE" != "check" ] && [ -n "$MAIN_SHA" ] && [ -f "$GATE_MARK" ]; then
  mark_sha=""; mark_max=""
  read -r mark_sha mark_max _ < "$GATE_MARK" 2>/dev/null || true
  if [ "$mark_sha" = "$MAIN_SHA" ]; then
    probe_max="$(ssh -o BatchMode=yes -o ConnectTimeout=8 "$PROD" \
      "$PSQL_PROD \"postgres:///topems_prod?host=/tmp\" -tAc 'select max(version) from public._sqlx_migrations where success'" 2>/dev/null \
      | tr -d '[:space:]')"
    if [ -n "$mark_max" ] && [ "$probe_max" = "$mark_max" ]; then
      GATE_CACHE_HIT=1
      log "迁移闸门：main ${MAIN_SHORT} + 账本 ${mark_max} 已通过（复用 ${GATE_MARK}），跳过重扫"
    elif [ -n "$probe_max" ]; then
      log "迁移闸门：账本水位变了（记录 ${mark_max}，现值 ${probe_max}），重扫待应用迁移"
    fi
  fi
fi
if [ "$GATE_CACHE_HIT" -eq 0 ]; then
prod_max="$(ssh -o BatchMode=yes -o ConnectTimeout=8 "$PROD" \
  "$PSQL_PROD \"postgres:///topems_prod?host=/tmp\" -tAc 'select max(version) from public._sqlx_migrations where success'" 2>/dev/null \
  | tr -d '[:space:]')"
case "$prod_max" in
  ''|*[!0-9]*) die_skip migration_probe_failed "查不到生产迁移账本最大版本" ;;
esac
log "生产迁移账本 max=${prod_max}"

PENDING=""
WINDOW_OK=""
WINDOW_TICKETS=""
for f in "$WT"/database/migrations/[0-9]*_*.sql; do
  [ -f "$f" ] || continue
  case "$f" in *.rollback.sql) continue ;; esac
  v="$(basename "$f" | cut -d_ -f1)"
  [ "$v" -gt "$prod_max" ] 2>/dev/null && PENDING="$PENDING $v:$f"
done

if [ -n "$PENDING" ]; then
  pending_count=0
  for _i in $PENDING; do pending_count=$((pending_count + 1)); done
  log "待应用迁移：${pending_count} 条"
  BLOCKED=""
  for item in $PENDING; do
    v="${item%%:*}"; f="${item#*:}"
    if ! ( cd "$WT" && node scripts/ci/check-destructive-sql.mjs --check-file "$f" >/dev/null 2>&1 ); then
      BLOCKED="$BLOCKED $v"
    fi
  done
  if [ -n "$BLOCKED" ]; then
    # 破坏性迁移开窗：先查仓库里的「已批准窗口」记忆（ops/release-window.json）。
    # 命中且未过期 → 自动以 --apply-deferred + --allow-destructive 开窗应用；
    # 未命中 → 仍 fail-closed 停下等人（这一条不允许被任何环境变量绕过）。
    WINDOW_OK=""; WINDOW_BAD=""; WINDOW_TICKETS=""
    for v in $BLOCKED; do
      if tk="$( node "$REPO/scripts/release/release-window.mjs" --check --version "$v" \
                   --mig-dir "$WT/database/migrations" --print-ticket 2>/dev/null )"; then
        WINDOW_OK="$WINDOW_OK $v"
        WINDOW_TICKETS="$WINDOW_TICKETS $v=$tk"
      else
        WINDOW_BAD="$WINDOW_BAD $v"
      fi
    done
    if [ -n "$WINDOW_BAD" ]; then
      blocked_first="$(tr -s ' ' '\n' <<<"$WINDOW_BAD" | grep -v '^$' | head -1)"
      log "破坏性/未豁免迁移，停下等人工窗口：$WINDOW_BAD"
      if [ -n "$WINDOW_OK" ]; then log "已批准窗口（将先应用）：$WINDOW_OK"; fi
      log "人工窗口入口（--allow-destructive 只接受单个版本，命令也只带这一个版本）："
      log "  PROD_CHANGE_TICKET=<变更单号> bash scripts/migration/apply-forward.sh --prod --db topems_prod \\"
      log "    --only=${blocked_first} --allow-destructive=${blocked_first}"
      log "  长期做法：把已批准的窗口写进 ops/release-window.json（含票据与到期日），闸门会自动开窗"
      die_skip destructive_migration "迁移含破坏性语句（${WINDOW_BAD}），且无有效已批准窗口；按 FASTLANE 日志给出的人工入口开窗"
    fi
  fi

  # check 模式只判定不动手：BLOCKED 已分类完（有窗口/没窗口都已被上面判过），
  # 这里统一出口，避免「有窗口时 check 也真去开窗」与「两处重复判定只一处在跑」。
  [ "$MODE" = "check" ] && die_skip check_mode "待应用迁移 ${PENDING}（check 模式不执行）"

  # 已批准窗口逐个开窗（--apply-deferred 允许 version <= 账本水位，单版本单票据）
  for pair in $WINDOW_TICKETS; do
    v="${pair%%=*}"; tk="${pair#*=}"
    log "开窗应用（ops/release-window.json 已批准）${v}，票据 ${tk}"
    if ! ( cd "$WT" && PROD_CHANGE_TICKET="$tk" bash scripts/migration/apply-forward.sh \
            --prod --db topems_prod --ssh-host "$PROD" --remote-db topems_prod \
            --remote-mig-dir "$PROD_REPO/database/migrations" \
            --apply-deferred "$v" --ticket "$tk" --allow-destructive="$v" ) >>"$LOG" 2>&1; then
      die_skip migration_apply_failed "已批准破坏性迁移 $v 应用失败（生产库可能半途，需人工介入）"
    fi
    ssh -o BatchMode=yes "$PROD" "cd $PROD_REPO && bash scripts/ops/deploy-record.sh --kind migration --target $v --note 'fastlane 开窗应用（ops/release-window.json 已批准）'" >/dev/null 2>&1 || true
  done

  # 非破坏性迁移：逐条应用（每条独立事务），失败即停
  for item in $PENDING; do
    v="${item%%:*}"; f="${item#*:}"
    case " $WINDOW_OK " in
      *" $v "*) continue ;;   # 已在上面按开窗路径应用过
    esac
    base="$(basename "$f")"
    local_sha="$(shasum -a 256 "$f" | awk '{print $1}')"
    remote_sha="$(ssh -o BatchMode=yes "$PROD" "shasum -a 256 $PROD_REPO/database/migrations/$base 2>/dev/null | awk '{print \$1}'" 2>/dev/null)"
    if [ -z "$remote_sha" ]; then
      log "上传迁移 $base → 生产"
      scp -q "$f" "$PROD:$PROD_REPO/database/migrations/$base" || die_skip migration_push_failed "迁移 $v 上传失败"
    elif [ "$remote_sha" != "$local_sha" ]; then
      die_skip migration_mismatch "迁移 $v 在生产已存在但内容不同，需人工比对"
    fi

    # 迁移前结构快照（秒级，可回查）
    ssh -o BatchMode=yes "$PROD" "$PSQL_PROD --version >/dev/null 2>&1; \
      /opt/homebrew/bin/pg_dump 'postgres:///topems_prod?host=/tmp' -s \
      -f '$PROD_REPO/backups/pre-fastlane-$v-$(date +%H%M%S).sql'" >/dev/null 2>&1 || log "警告：迁移前结构快照失败（继续）"

    log "应用迁移 $v"
    if ! ssh -o BatchMode=yes "$PROD" "cd $PROD_REPO && bash scripts/db/migrate.sh apply --db topems_prod --only $v" >>"$LOG" 2>&1; then
      die_skip migration_apply_failed "迁移 $v 应用失败，生产库可能半途（停止发布，需人工介入）"
    fi
    ssh -o BatchMode=yes "$PROD" "cd $PROD_REPO && bash scripts/ops/deploy-record.sh --kind migration --target $v --note 'fastlane 自动应用（非破坏性守卫通过）'" >/dev/null 2>&1 || true
  done
else
  log "无待应用迁移"
fi
if [ "$MODE" != "check" ] && [ -n "$MAIN_SHA" ]; then printf '%s %s\n' "$MAIN_SHA" "$prod_max" > "$GATE_MARK" 2>/dev/null || true; fi
fi   # end 闸门缓存分支

# ---------- 8 构建 ----------
if [ "$MODE" = "check" ]; then
  die_skip check_mode "可发布：主干 ${MAIN_SHORT}（check 模式不构建）"
fi

stage "6/10 构建 topems-server（release）"
build_start="$(date +%s)"
# 构建身份必须显式注入：这里是在 `git worktree add --detach` 出来的树上编，HEAD 处于
# detached 状态，`ref` 只能来自这里的 TOPEMS_BUILD_REF；提交号也以 MAIN_SHA 为准，
# 免得 build.rs 拿工作树的 HEAD 或者（在无 .git 环境里）什么都拿不到。
# 少了这个 export，产物就不带身份，install-release.sh 的自证会判「不可验证」。
( cd "$WT" && TOPEMS_BUILD_SHA="$MAIN_SHA" TOPEMS_BUILD_REF="main" \
    CARGO_TARGET_DIR="$HOME/cargo-target/topems" cargo build --release --locked -p topems-server ) >>"$LOG" 2>&1
rc=$?
BUILD_SECS=$(( $(date +%s) - build_start ))
if [ "$rc" -ne 0 ]; then
  RESULT="fail"; REASON="build_failed"
  echo "$MAIN_SHORT" >> "$BAD"
  log "构建失败（${BUILD_SECS}s），$MAIN_SHORT 进黑名单"
  write_status "blocked" "build_failed"
  notify "构建失败 ${MAIN_SHORT}，生产保持上一版"
  exit 1
fi
log "构建完成（${BUILD_SECS}s）"

# ---------- 7 启动冒烟（本机空库 + 备用端口，挡住启动期 panic）----------
stage "7/10 启动冒烟"
# 不用固定端口：从 SMOKE_PORT 起找第一个空闲口，找不到就算环境不可用（不拉黑代码）
smoke_port=""
for _p in $(seq 0 20); do
  cand=$((SMOKE_PORT + _p))
  if ! lsof -nP -iTCP:"$cand" -sTCP:LISTEN >/dev/null 2>&1; then smoke_port="$cand"; break; fi
done
if [ -z "$smoke_port" ]; then
  log "冒烟环境不可用：端口 ${SMOKE_PORT}..$((SMOKE_PORT + 20)) 全部被占用，本轮不发布（不拉黑）"
  write_status "blocked" "smoke_port_busy"; notify "冒烟端口全被占用，本轮未发布"
  exit 1
fi
smoke_dir="$DIR/smoke"
mkdir -p "$smoke_dir"
[ -f "$smoke_dir/.env" ] || cp "$REPO/.env" "$smoke_dir/.env" 2>/dev/null || true
smoke_src="$HOME/cargo-target/topems/release/topems-server"
[ -f "$smoke_src" ] || smoke_src="$WT/target/release/topems-server"
smoke_bin="$smoke_dir/topems-smoke-${MAIN_SHORT}"
cp "$smoke_src" "$smoke_bin"; chmod +x "$smoke_bin"
# 每个 sha 用独立空库：避免两轮/两路冒烟抢同一库的迁移锁，导致启动挂住
smoke_db="${SMOKE_DB}_${MAIN_SHORT}"
/opt/homebrew/bin/psql "postgres:///postgres?host=/tmp" -c 'select 1' >/dev/null 2>&1 \
  || log "注意：本机 postgres 不可达，冒烟大概率失败"
if ! /opt/homebrew/bin/psql "postgres:///$smoke_db?host=/tmp" -c 'select 1' >/dev/null 2>&1; then
  /opt/homebrew/bin/dropdb --if-exists "$smoke_db" >/dev/null 2>&1 || true
  /opt/homebrew/bin/createdb "$smoke_db" >/dev/null 2>&1 || true
fi
if ! /opt/homebrew/bin/psql "postgres:///$smoke_db?host=/tmp" -c 'select 1' >/dev/null 2>&1; then
  log "冒烟环境不可用：冒烟库 ${smoke_db} 无法连接，本轮不发布（不拉黑）"
  write_status "blocked" "smoke_db_unavailable"; notify "冒烟库不可用，本轮未发布"
  exit 1
fi
( cd "$smoke_dir" && DATABASE_URL="postgres:///$smoke_db?host=/tmp" SERVER_PORT="$smoke_port" BIND_ADDR=127.0.0.1 MIGRATE_URL="" "./$(basename "$smoke_bin")" >smoke.out 2>smoke.err & echo $! > smoke.pid )
smoke_pid="$(cat "$smoke_dir/smoke.pid" 2>/dev/null || true)"
smoke_ok=0
for _i in $(seq 1 90); do
  [ "$(curl -s -o /dev/null -w '%{http_code}' --max-time 2 "http://127.0.0.1:${smoke_port}/api/server/health" 2>/dev/null)" = "200" ] && { smoke_ok=1; break; }
  # 进程已经退出就不用再等：属于启动崩溃，不是慢启动
  if [ -n "$smoke_pid" ] && ! kill -0 "$smoke_pid" 2>/dev/null; then break; fi
  sleep 2
done
smoke_alive=0
[ -n "$smoke_pid" ] && kill -0 "$smoke_pid" 2>/dev/null && smoke_alive=1
if [ -n "$smoke_pid" ]; then kill "$smoke_pid" 2>/dev/null || true; fi
sleep 1
# 兜底按端口回收：冒烟进程若没被 pid 杀掉，会长期占住冒烟口，连带把后续轮次误判为「端口被占」
port_pids="$(lsof -nP -tiTCP:"$smoke_port" -sTCP:LISTEN 2>/dev/null | tr '\n' ' ')"
# shellcheck disable=SC2086
[ -n "$port_pids" ] && kill -9 $port_pids 2>/dev/null || true
if [ -n "$smoke_pid" ]; then kill -9 "$smoke_pid" 2>/dev/null || true; fi
if [ "$smoke_ok" != "1" ]; then
  # 归档本轮的 stderr，便于事后区分「panic」与「环境/慢启动」
  cp "$smoke_dir/smoke.err" "$DIR/smoke/${MAIN_SHORT}.err" 2>/dev/null || true
  smoke_err_head="$(head -c 400 "$smoke_dir/smoke.err" 2>/dev/null | tr '\n' ' ')"
  /opt/homebrew/bin/dropdb --if-exists "$smoke_db" >/dev/null 2>&1 || true
  if [ "$smoke_alive" = "1" ]; then
    # 进程活着但 120s 没就绪：慢启动/环境抖动，不拉黑代码，本轮不发布
    RESULT="fail"; REASON="smoke_timeout"
    log "启动冒烟超时（${smoke_db}@${smoke_port}，180s 未就绪，进程仍在运行），本轮不发布、不拉黑"
    write_status "blocked" "smoke_timeout"; notify "启动冒烟超时 ${MAIN_SHORT}，生产保持上一版"
  else
    RESULT="fail"; REASON="smoke_failed"
    echo "$MAIN_SHORT" >> "$BAD"
    log "启动冒烟失败（${smoke_db}@${smoke_port}，进程已退出），不进入生产：${smoke_err_head:-（stderr 为空）}"
    write_status "blocked" "smoke_failed"; notify "启动冒烟失败 ${MAIN_SHORT}，生产保持上一版"
  fi
  exit 1
fi
log "冒烟通过：${smoke_db}@${smoke_port} 上 /api/server/health=200"
/opt/homebrew/bin/dropdb --if-exists "$smoke_db" >/dev/null 2>&1 || true

# ---------- 9 打包 ----------
stage "8/10 打包并上传"
stamp="$(date +%Y%m%d-%H%M%S)"
PKG_NAME="topems-server-${MAIN_SHORT}-${stamp}"
stage_dir="/tmp/${PKG_NAME}"
rm -rf "$stage_dir"; mkdir -p "$stage_dir"
src_bin=""
for c in "$HOME/cargo-target/topems/release/topems-server" "$WT/target/release/topems-server"; do
  [ -f "$c" ] && { src_bin="$c"; break; }
done
[ -n "$src_bin" ] || { RESULT="fail"; REASON="binary_missing"; echo "$MAIN_SHORT" >> "$BAD"; write_status "blocked" "binary_missing"; notify "找不到构建产物 ${MAIN_SHORT}"; exit 1; }
# 产物必须是本轮构建出来的（防止拿到上一版缓存二进制）
bin_mtime="$(stat -f %m "$src_bin")"
if [ "$bin_mtime" -lt $((build_start - 30)) ]; then
  RESULT="fail"; REASON="binary_stale"
  echo "$MAIN_SHORT" >> "$BAD"
  log "构建产物时间早于本轮构建（${src_bin}），拒绝发布"
  write_status "blocked" "binary_stale"; notify "构建产物陈旧 ${MAIN_SHORT}，生产保持上一版"
  exit 1
fi
cp "$src_bin" "$stage_dir/topems-server"

{
  echo "commit=$MAIN_SHA"
  echo "commit_short=$MAIN_SHORT"
  echo "built_at=$(date '+%F %T %z')"
  echo "built_by=fastlane@air"
  # built_by 是「发布机」标记而非主机名：macOS 的 hostname -s 返回 "Mac"，会随网络/主机名漂移，
  # 装端按它判来源只会误杀。真实主机与硬件 UUID 另记，供追溯。
  echo "built_host=$(hostname -s)"
  echo "built_uuid=$(ioreg -rd1 -c IOPlatformExpertDevice 2>/dev/null | awk -F'"' '/IOPlatformUUID/{print $4}')"
  echo "toolchain=$(cargo --version 2>/dev/null)"
  echo "profile=release"
} > "$stage_dir/VERSION"

pkg_path="$DIR/pkgs/${PKG_NAME}.tar.gz"
tar czf "$pkg_path" -C /tmp "$PKG_NAME" || die_skip package_failed "打包失败"
shasum -a 256 "$pkg_path" | awk '{print $1"  '"$(basename "$pkg_path")"'"}' > "$pkg_path.sha256"
log "包 $(basename "$pkg_path") $(du -h "$pkg_path" | awk '{print $1}')"

scp -q "$pkg_path" "$pkg_path.sha256" "$PROD:$PROD_REPO/releases/" || die_skip scp_failed "包上传失败"

# ---------- 10 安装（唯一入口，自带回滚）----------
stage "9/10 安装到生产"
ssh -o BatchMode=yes "$PROD" "bash $PROD_REPO/scripts/release/install-release.sh $PROD_REPO/releases/$(basename "$pkg_path")" >>"$LOG" 2>&1
rc=$?
if [ "$rc" -ne 0 ]; then
  if [ "$rc" -eq 3 ]; then
    RESULT="skip"; REASON="prod_lock_busy"
    log "生产端发布锁被占用，本轮放弃（不重试）"
    write_status "skip" "prod_lock_busy"
    exit 0
  fi
  RESULT="fail"; REASON="install_failed"
  echo "$MAIN_SHORT" >> "$BAD"
  log "安装失败，install-release.sh 已自动回滚（见日志尾部）"
  write_status "blocked" "install_failed"
  notify "安装失败并回滚 ${MAIN_SHORT}，生产仍是上一版"
  exit 1
fi
# 装完回读账本：若生产 commit 不是本轮目标，说明有另一路发布插进来（并发/回滚）
prod_after="$(ssh -o BatchMode=yes -o ConnectTimeout=8 "$PROD" \
  "tail -1 $PROD_REPO/ops/release-ledger.jsonl" 2>/dev/null \
  | python3 -c 'import json,sys
try:
    print(json.loads(sys.stdin.readline()).get("commit","")[:9])
except Exception:
    print("")' 2>/dev/null || true)"
if [ -n "$prod_after" ] && [ "$prod_after" != "$MAIN_SHORT" ]; then
  log "警告：安装后生产 commit=${prod_after}，与本轮目标 ${MAIN_SHORT} 不一致（可能有另一路发布写入了生产）"
  notify "生产版本与本轮目标不一致：${prod_after}（目标 ${MAIN_SHORT}），请检查是否有并行发布"
fi

# 生产端 publish-web.sh 预检：存在、版本/能力满足，可选精确 sha 钉版。
# 失败只跳过前端（后端已发布），不中断整条 fastlane。
# WEB_PREFLIGHT_SHA 记录预检时远端脚本的完整 sha256，供实际发布调用再钉一次，
# 缩小“预检通过→pnpm install+build 数分钟→实际发布”之间生产工作树被改动的窗口。
WEB_PREFLIGHT_SHA=""
WEB_PREFLIGHT_REASON=""
WEB_PREFLIGHT_SKIP_FILE="$DIR/web_preflight_skips"
WEB_PREFLIGHT_SKIP_ESCALATE="${WEB_PREFLIGHT_SKIP_ESCALATE:-3}"
# 非法值（空/非数字/0）会让后面的取模除零或永不升级，统一回落 3。
case "$WEB_PREFLIGHT_SKIP_ESCALATE" in
  ''|*[!0-9]*) WEB_PREFLIGHT_SKIP_ESCALATE=3 ;;
esac
[ "$WEB_PREFLIGHT_SKIP_ESCALATE" -ge 1 ] || WEB_PREFLIGHT_SKIP_ESCALATE=3

# 从预检输出里取最后一条 FAIL 行作为对外通知的具体原因（版本/空间/sha/可写性）。
web_preflight_extract_reason() {
  printf '%s\n' "$1" \
    | grep -E 'FAIL|拒绝|不足|不可写|不符' \
    | tail -1 | sed 's/^[[:space:]]*//'
}

web_preflight() {
  local remote="$PROD_REPO/scripts/release/publish-web.sh"
  # 版本门槛只表达“至少具备 --via/--prebuilt 等能力”的粗基线（默认 1.0.0）；
  # “必须是含本改动的那一版”由 PROD_PUBLISH_WEB_EXPECT_SHA256 精确钉版，
  # 实际能力集合由下面解析 caps= 比对。抬 PUBLISH_WEB_VERSION 时不必同步抬默认门槛。
  local min="${MIN_PUBLISH_WEB_VERSION:-1.0.0}"
  local cmd="test -f '$remote' && bash -n '$remote' && '$remote' --self-check --min-version '$min'"
  # 配置的精确钉版也必须是 64 位十六进制，避免把任意字符串拼进远端 ssh 命令。
  if [ -n "${PROD_PUBLISH_WEB_EXPECT_SHA256:-}" ]; then
    if [[ "${PROD_PUBLISH_WEB_EXPECT_SHA256}" =~ ^[0-9a-f]{64}$ ]]; then
      cmd="$cmd --expect-sha256 '${PROD_PUBLISH_WEB_EXPECT_SHA256}'"
    else
      log "警告：PROD_PUBLISH_WEB_EXPECT_SHA256 非 64 位十六进制，忽略精确钉版"
    fi
  fi
  local out caps sha missing c reason
  WEB_PREFLIGHT_REASON=""
  if ! out="$(ssh -o BatchMode=yes -o ConnectTimeout=8 "$PROD" "$cmd" 2>&1)"; then
    log "生产 publish-web.sh 预检失败：$out"
    reason="$(web_preflight_extract_reason "$out")"
    WEB_PREFLIGHT_REASON="${reason:-预检命令执行失败（ssh/脚本异常）}"
    return 1
  fi
  # caps/sha 优先取独占机器行（锚定前缀，不依赖单行固定格式）；
  # 兼容旧版只在 OK 摘要行里带 caps=/sha256= 的输出。
  caps="$(printf '%s\n' "$out" | sed -n 's/^caps=//p' | tail -1)"
  if [ -z "$caps" ]; then
    caps="$(printf '%s\n' "$out" | sed -n 's/.*caps=\(.*\) sha256=.*/\1/p' | tail -1)"
  fi
  sha="$(printf '%s\n' "$out" | sed -n 's/^sha256=\([0-9a-f]\{64\}\)$/\1/p' | tail -1)"
  if [ -z "$sha" ]; then
    sha="$(printf '%s\n' "$out" | sed -n 's/.*sha256=\([0-9a-f]\{64\}\).*/\1/p' | tail -1)"
  fi
  missing=""
  for c in --prebuilt --sha --keep --via; do
    case " $caps " in *" $c "*) ;; *) missing="$missing $c" ;; esac
  done
  if [ -n "$missing" ]; then
    log "生产 publish-web.sh 预检缺少能力:${missing}（caps=${caps}）"
    WEB_PREFLIGHT_REASON="生产脚本缺少能力:${missing}（caps=${caps}）"
    return 1
  fi
  WEB_PREFLIGHT_SHA="$sha"
  web_preflight_note_success
  log "生产 publish-web.sh 预检通过：$out"
  return 0
}

# 连续预检失败计数：首次与每到阈值升级一次通知，避免生产树长期不同步时每小时重复
# 弹同样的“狼来了”。计数落 $DIR，跨轮次保留；预检恢复即清零。
web_preflight_note_failure() {
  local reason="${1:-版本/完整性/目标可写性不满足}"
  local n=0
  if [ -f "$WEB_PREFLIGHT_SKIP_FILE" ]; then
    n="$(cat "$WEB_PREFLIGHT_SKIP_FILE" 2>/dev/null || echo 0)"
  fi
  case "$n" in ''|*[!0-9]*) n=0 ;; esac
  n=$((n + 1))
  printf '%s\n' "$n" > "$WEB_PREFLIGHT_SKIP_FILE" 2>/dev/null || true
  if [ "$n" -eq 1 ] || { [ "$n" -ge "$WEB_PREFLIGHT_SKIP_ESCALATE" ] \
      && [ $((n % WEB_PREFLIGHT_SKIP_ESCALATE)) -eq 0 ]; }; then
    notify "前端发布预检连续 ${n} 次失败（${reason}）：请更新生产工作树 publish-web.sh（详见 ${LOG}）"
  fi
}

web_preflight_note_success() {
  rm -f "$WEB_PREFLIGHT_SKIP_FILE" 2>/dev/null || true
}

# ---------- 10 前端静态（仅当 web 相关路径有变更，失败不影响后端）----------
stage "10/10 前端静态"
if [ "$WEB_ENABLED" != "1" ]; then
  log "前端静态：已关闭（TOPEMS_FASTLANE_WEB=0）"
else
  last_web="$(cat "$DIR/last_web_sha" 2>/dev/null || true)"
  web_needed=1
  if [ -n "$last_web" ] && git -C "$REPO" cat-file -e "${last_web}^{commit}" 2>/dev/null; then
    if git -C "$WT" diff --name-only "$last_web" "$MAIN_SHA" 2>/dev/null \
       | grep -qE '^(apps/web/|packages/|package\.json|pnpm-lock\.yaml|pnpm-workspace\.yaml)'; then
      web_needed=1
    else
      web_needed=0
    fi
  fi
  if [ "$web_needed" = "0" ]; then
    log "前端静态：自 ${last_web} 起无 web 相关变更，跳过"
  else
    # 先远程预检生产工作树里的 publish-web.sh，避免脚本缺失/过旧/被本地改坏时
    # 上传构建产物后才失败（#1820 评审阻断）。预检失败仅跳过前端，不影响后端。
    if ! web_preflight; then
      log "警告：生产 publish-web.sh 预检未通过，跳过前端构建与发布（后端不受影响）"
      web_preflight_note_failure "$WEB_PREFLIGHT_REASON"
    elif ! ( cd "$WT" && pnpm install --frozen-lockfile --prefer-offline ) >>"$LOG" 2>&1; then
      log "警告：pnpm install 失败，跳过前端（后端已发布）"
    elif ! ( cd "$WT" && pnpm --filter topems-portal build ) >>"$LOG" 2>&1 || [ ! -f "$WT/apps/web/dist/index.html" ]; then
      log "警告：前端构建失败，current 保持上一版（后端已发布）"
      notify "前端构建失败，静态保持上一版"
    else
      # 打包：目录内顶层为 web/（与 publish-web.sh --prebuilt 的输入约定一致）
      web_name="topems-web-${MAIN_SHORT}-$(date +%Y%m%d-%H%M%S)"
      web_dir="$DIR/webpkg/$web_name"
      rm -rf "$web_dir"; mkdir -p "$web_dir/web"
      rsync -a --delete "$WT/apps/web/dist/" "$web_dir/web/"
      tar czf "$DIR/webpkg/${web_name}.tar.gz" -C "$DIR/webpkg" "$web_name"

      # 生产端解到临时暂存目录，再交给 publish-web.sh 完成：
      # 共享发布锁、原子切链、nginx 配置校验+reload、线上 index 逐字节核对、
      # 失败自动回滚、保留最近 3 份、写 VERSION 与 verify-web-release 自证。
      # fastlane 不再内联 ln -sfn / curl localhost / 手工清理，避免绕过账本与回滚。
      web_stage="/tmp/topems-web-stage-${web_name}"
      # 把预检时的远端脚本 sha 钉到实际发布调用：构建数分钟内若生产工作树被改动，
      # publish-web.sh 会在真正发布前以 expect-sha 不符拒绝（exit 2）。
      # 预检返回的 sha 必须是 64 位十六进制才允许拼进远端双引号 ssh 命令；
      # 非法时降级为“不钉版”，而不是把任意字符串当参数/注入远端 shell。
      web_expect_arg=""
      if [[ "$WEB_PREFLIGHT_SHA" =~ ^[0-9a-f]{64}$ ]]; then
        web_expect_arg="--expect-sha256 $WEB_PREFLIGHT_SHA"
      elif [ -n "$WEB_PREFLIGHT_SHA" ]; then
        log "警告：预检返回的 sha 格式非法，实际发布不钉版: $WEB_PREFLIGHT_SHA"
      fi
      if scp -q "$DIR/webpkg/${web_name}.tar.gz" "$PROD:/tmp/${web_name}.tar.gz" \
         && ssh -o BatchMode=yes "$PROD" "set -e
            STAGE='$web_stage'
            rm -rf \"\$STAGE\"; mkdir -p \"\$STAGE\"
            tar xzf /tmp/${web_name}.tar.gz -C \"\$STAGE\"
            test -s \"\$STAGE/${web_name}/web/index.html\"
            TOPEMS_REPO='$PROD_REPO' bash '$PROD_REPO/scripts/release/publish-web.sh' \
              --prebuilt \"\$STAGE/${web_name}/web\" \
              --sha '$MAIN_SHA' --keep 3 --via fastlane@air $web_expect_arg
            rm -rf \"\$STAGE\" /tmp/${web_name}.tar.gz" >>"$LOG" 2>&1; then
        web_cur="$(ssh -o BatchMode=yes "$PROD" "readlink '$PROD_REPO/dist/current' 2>/dev/null" 2>/dev/null || true)"
        if [ -n "$web_cur" ]; then
          printf '%s\n' "$MAIN_SHORT" > "$DIR/last_web_sha"
          # deploy-registry.tsv 与 RELEASES.md 由 publish-web.sh 统一写入（--via fastlane@air），此处不再重复登记
          log "前端静态已发布并校验：current → ${web_cur}"
        else
          log "警告：publish-web 成功但读不到 current 软链，保留现场待查"
          notify "前端发布后 current 读取异常，请检查 nginx 与发布日志"
        fi
      else
        # 仅“线上核对/自证失败”时 publish-web 会自动回滚；若为写账等后置失败，current 可能已切换。
        # /tmp 暂存与包保留以便排查。
        log "警告：前端上传或 publish-web 失败（校验失败已自动回滚；否则 current 可能已切换），请查 $LOG"
        notify "前端发布失败，请查 $LOG 与生产 current 指针"
      fi
      rm -rf "$web_dir" "$DIR/webpkg/${web_name}.tar.gz"
    fi
  fi
fi

# ---------- 11 留痕与清理 ----------
# 部署登记（deploy-registry.tsv）：动生产必须留一行
ssh -o BatchMode=yes "$PROD" "cd $PROD_REPO && bash scripts/ops/deploy-record.sh --kind server --target $MAIN_SHORT --note '快车道自动发布（构建 ${BUILD_SECS}s，包 $(basename "$pkg_path")）'" >/dev/null 2>&1 \
  || log "警告：deploy-registry 登记失败（不影响已完成的发布）"

# 生产端只保留最近 3 个包与对应解包目录
ssh -o BatchMode=yes "$PROD" "cd $PROD_REPO/releases && ls -1t topems-server-*.tar.gz 2>/dev/null | tail -n +4 | while read -r f; do rm -f \"\$f\" \"\$f.sha256\"; rm -rf \"\${f%.tar.gz}\"; done" >/dev/null 2>&1 || true

date +%s > "$DIR/last_release_epoch"
printf '%s\n' "$MAIN_SHORT" > "$DIR/last_release_sha"
printf '%s %s %s %s\n' "$(date +%s)" "$MAIN_SHORT" "$BUILD_SECS" "$(basename "$pkg_path")" >> "$RELEASES_LOG"

ls -1t "$DIR"/pkgs/*.tar.gz 2>/dev/null | tail -n +$((KEEP_LOCAL_PKGS + 1)) | while read -r old; do
  rm -f "$old" "$old.sha256"
done
ls -1t "$DIR"/pkgs/*.sha256 2>/dev/null | tail -n +$((KEEP_LOCAL_PKGS + 1)) | while read -r old; do
  [ -f "${old%.sha256}.tar.gz" ] || rm -f "$old"
done
rm -rf "$stage_dir"

RESULT="ok"; REASON="released"
write_status "release" "ok"
log "发布成功：${MAIN_SHORT} → 生产（构建 ${BUILD_SECS}s，包 $(basename "$pkg_path")）"
exit 0
