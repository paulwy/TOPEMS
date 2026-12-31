#!/usr/bin/env bash
# =============================================================================
# clean-runner-work.sh  —  TOPEMS self-hosted runner 的 _work-N 可重建产物清理
#
# 状态：草案（交 WS04 负责人 review）。review 通过后建议移到
#       scripts/ci/clean-runner-work.sh 并走 PR，不要直接在生产机手改。
#
# 设计原则
#   1. 默认 dry-run，只打印不删除；必须显式 --apply 才真正删除。
#   2. 先做廉价的空间阈值判断：空间充足直接跳过（不扫进程）；只有低于阈值才
#      进入 busy 检测与清理。
#   3. busy 判定：本地扫描 Runner.Worker 进程，按其 cmdline 中的
#      <runner目录>/bin/Runner.Worker 关联到具体 runner（注意 Worker 的 cwd 是
#      runner/bin，不是 work 目录，不能用 cwd 匹配）。可选 GitHub API 双保险
#      （设置 GH_TOKEN；API 不可用时仅用本地检测，不阻断）。busy 一律跳过。
#   4. 默认只删纯构建产物：target/、node_modules/、_temp 旧内容；
#      保留 checkout 源码、_actions（预取缓存，下载慢）、.pnpm-store（#1597
#      特意把 pnpm store 放到 work 内以加速依赖安装）。
#      更激进的删除必须显式开关：--purge-pnpm-store / --purge-checkout /
#      --purge-actions / --purge-all。
#   5. 年龄过滤：只删最后修改超过 --older-than-days 天的产物，避免删掉刚跑完、
#      仍可能被下一个 job 复用的热缓存。磁盘紧张需立即清时传 0。
#
# 多机布局（脚本自动探测，无需手工指定）
#   - WS03：/opt/gh/runner-N/_work            （.runner 内 workFolder="_work"）
#   - WS09/WS10：/opt/gh/runner-N/_work-N      （runner 目录内，带编号后缀）
#   - WS04：/home/tykj/actions-runner-N，实际 work 可能在 /home/tykj/_work-N
#           （runner 目录外），也可能在 runner 内 _work-N；以 .runner.workFolder 为准。
#   权威来源是每个 runner 目录下 .runner 的 workFolder 字段；解析失败再用
#   runner 目录内 / 父目录 / /home/* 下的 _work* 兜底。
#   若同一 runner 存在多个 _work*（历史残留），只清理权威路径，其余仅提示。
#
# 重要边界（不要误以为本脚本能回收 Windows 宿主盘空间）
#   - WSL2 的 ext4.vhdx 是动态盘：在 WSL 内删除文件只会让 ext4 内部空闲，
#     不会自动缩小 vhdx，Windows C 盘可用空间不会因此增加。
#   - 要把已膨胀的 vhdx 物理空间还给宿主盘，必须在“无 job”窗口：
#       wsl --shutdown
#       diskpart -> select vdisk file="<vhdx路径>" / attach vdisk readonly /
#                   compact vdisk / detach vdisk / exit
#     或把 vhdx 迁移到 D/E 盘。本脚本只降低 vhdx 继续增长的概率。
#   - 本脚本不碰 sccache（/opt/gh/sccache，由其自身 50G LRU 管理），
#     也不碰 runner 自身文件（bin/externals/config.sh/.runner/.credentials/_diag）。
#
# 用法
#   bash clean-runner-work.sh                         # dry-run，自动探测全部 runner
#   bash clean-runner-work.sh --apply                 # 真正删除（阈值+年龄过滤）
#   bash clean-runner-work.sh --apply --older-than-days 0 --min-free-gb 0
#   bash clean-runner-work.sh --runner-root /opt/gh/runner-4 --apply
#   GH_TOKEN=xxx GH_REPO=paulwy/TOPEMS bash clean-runner-work.sh --apply
#
# cron 示例（每 4 小时；与现有 /etc/cron.d/topems-ci-clean 的 docker prune 互补）
#   0 */4 * * * root /usr/local/sbin/clean-runner-work.sh --apply \
#       --min-free-gb 20 --older-than-days 1 \
#       >>/var/log/topems-clean-runner-work.log 2>&1
#   （若以 runner 所属用户 tykj 运行，把 root 换成 tykj；root 删除 tykj 文件无属主问题，
#     后续 runner 重建文件仍归 tykj。）
# =============================================================================

set -euo pipefail

APPLY=0
OLDER_DAYS=1
MIN_FREE_GB=20
PURGE_PNPM_STORE=0
PURGE_CHECKOUT=0
PURGE_ACTIONS=0
PURGE_ALL=0
RUNNER_ROOTS=()
LOG_FILE=""

log() { printf '[%s] %s\n' "$(date '+%F %T')" "$*"; }
warn() { log "WARN: $*" >&2; }

usage() { sed -n '2,46p' "$0"; exit "${1:-0}"; }

while [ $# -gt 0 ]; do
  case "$1" in
    --apply) APPLY=1; shift ;;
    --dry-run) APPLY=0; shift ;;
    --older-than-days) OLDER_DAYS="$2"; shift 2 ;;
    --min-free-gb) MIN_FREE_GB="$2"; shift 2 ;;
    --runner-root) RUNNER_ROOTS+=("$2"); shift 2 ;;
    --purge-pnpm-store) PURGE_PNPM_STORE=1; shift ;;
    --purge-checkout) PURGE_CHECKOUT=1; shift ;;
    --purge-actions) PURGE_ACTIONS=1; shift ;;
    --purge-all) PURGE_ALL=1; shift ;;
    --help|-h) usage 0 ;;
    *) echo "未知参数: $1" >&2; usage 2 ;;
  esac
done

# 日志：优先 /var/log，不可写则退到 /tmp
if [ -z "$LOG_FILE" ]; then
  if [ "$(id -u)" -eq 0 ] || [ -w /var/log ]; then
    LOG_FILE=/var/log/topems-clean-runner-work.log
  else
    LOG_FILE=/tmp/topems-clean-runner-work.log
  fi
fi
exec > >(tee -a "$LOG_FILE") 2>&1

[ "$APPLY" -eq 1 ] && log "=== APPLY 模式（将真正删除）===" || log "=== DRY-RUN 模式（不删除；加 --apply 生效）==="

# ---------- 工具函数 ----------

# 从 .runner 读取 workFolder / agentName（兼容 UTF-8 BOM）
read_runner_field() {
  local runner_dir="$1" field="$2"
  local rf="$runner_dir/.runner"
  [ -f "$rf" ] || { echo ""; return 0; }
  python3 - "$rf" "$field" <<'PY'
import json, sys
try:
    with open(sys.argv[1], encoding="utf-8-sig") as f:
        d = json.load(f)
    print(d.get(sys.argv[2]) or "")
except Exception:
    print("")
PY
}

# 解析单个 runner 的权威 work 目录（绝对路径）；失败返回非零
resolve_workdir() {
  local runner_dir="$1"
  local wf
  wf="$(read_runner_field "$runner_dir" workFolder)"
  if [ -n "$wf" ]; then
    case "$wf" in
      /*) printf '%s\n' "$wf" ;;
      *)  printf '%s/%s\n' "$runner_dir" "$wf" ;;
    esac
    return 0
  fi
  # 兜底：runner 目录内 _work*，其次父目录 _work*
  local parent base num cand
  parent="$(dirname "$runner_dir")"
  base="$(basename "$runner_dir")"
  num="${base##*-}"
  for cand in "$runner_dir"/_work* "$parent"/_work*; do
    [ -d "$cand" ] || continue
    case "$cand" in
      *"_work-$num"|*"_work" ) printf '%s\n' "$cand"; return 0 ;;
    esac
  done
  for cand in /home/*/_work-"$num"; do
    [ -d "$cand" ] && { printf '%s\n' "$cand"; return 0; }
  done
  return 1
}

# 列出同一 runner 编号的其他 work 候选（历史残留），仅提示，不自动删
list_legacy_workdirs() {
  local runner_dir="$1" authoritative="$2"
  local parent base num cand
  parent="$(dirname "$runner_dir")"
  base="$(basename "$runner_dir")"
  num="${base##*-}"
  for cand in "$runner_dir/_work" "$runner_dir/_work-$num" \
              "$parent/_work" "$parent/_work-$num" \
              /home/*/_work-"$num"; do
    [ -d "$cand" ] || continue
    [ "$cand" = "$authoritative" ] && continue
    log "  提示：同编号的其他 work 目录（默认不清理，需人工确认）: $cand"
  done
}

# 一次性扫描所有 Runner.Worker，输出其所属 runner 根目录（每行一个）。
# Worker cmdline 形如：/home/tykj/actions-runner-6/bin/Runner.Worker spawnclient ...
BUSY_RUNNERS=()
BUSY_SCANNED=0
scan_busy_runners() {
  [ "$BUSY_SCANNED" -eq 1 ] && return 0
  BUSY_SCANNED=1
  BUSY_RUNNERS=()
  local proc cmd r
  for proc in /proc/[0-9]*; do
    # 注意：2>/dev/null 必须在输入重定向之前，否则文件打开失败的报错无法被捕获
    cmd="$(tr '\0' ' ' 2>/dev/null < "$proc/cmdline")" || continue
    case "$cmd" in
      *Runner.Worker*)
        if [[ "$cmd" =~ ^([^[:space:]]*/bin/Runner\.Worker) ]]; then
          r="${BASH_REMATCH[1]%/bin/Runner.Worker}"
          BUSY_RUNNERS+=("$r")
        fi
        ;;
    esac
  done
}

is_busy_local() {
  local runner_dir="$1" r
  scan_busy_runners
  for r in "${BUSY_RUNNERS[@]:-}"; do
    [ "$r" = "$runner_dir" ] && return 0
  done
  return 1
}

# 可选 GitHub API busy 判定。返回：0=busy 1=idle 2=未知(无 token/查询失败)
is_busy_api() {
  local agent="$1"
  local token="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
  [ -n "$token" ] || return 2
  local repo="${GH_REPO:-paulwy/TOPEMS}"
  local body
  body="$(curl -fsS --max-time 10 \
      -H "Authorization: Bearer $token" \
      -H "Accept: application/vnd.github+json" \
      "https://api.github.com/repos/$repo/actions/runners?per_page=100" 2>/dev/null || true)"
  [ -n "$body" ] || return 2
  BODY="$body" AGENT="$agent" python3 - <<'PY'
import json, os, sys
try:
    data = json.loads(os.environ["BODY"])
except Exception:
    sys.exit(2)
agent = os.environ.get("AGENT", "")
for r in data.get("runners", []):
    if r.get("name") == agent:
        sys.exit(0 if r.get("busy") else 1)
sys.exit(2)
PY
}

# 可用空间（GB，1K 块）；取不到返回 9999（不阻断）
avail_gb() {
  local path="$1"
  df -Pk "$path" 2>/dev/null | awk 'NR==2{printf "%d", $4/1024/1024}'
}

# 删除一个目标（dry-run 只打印）
remove_path() {
  local p="$1"
  [ -e "$p" ] || return 0
  if [ "$APPLY" -eq 1 ]; then
    rm -rf -- "$p"
    log "  deleted: $p"
  else
    log "  [dry-run] would rm -rf: $p"
  fi
}

# 按年龄清理 work 内的 target/node_modules
clean_build_artifacts() {
  local work="$1"
  local depth=8
  # -mtime +N：N=0 时表示超过 0 天（当前分钟之前），可接受。
  while IFS= read -r -d '' d; do
    remove_path "$d"
  done < <(find "$work" -maxdepth "$depth" -type d \
      \( -name target -o -name node_modules \) \
      -mtime "+$OLDER_DAYS" -print0 2>/dev/null)
}

# 清理 _temp 内超过年龄的条目（保留 _temp 目录本身）
clean_temp() {
  local work="$1"
  [ -d "$work/_temp" ] || return 0
  while IFS= read -r -d '' d; do
    remove_path "$d"
  done < <(find "$work/_temp" -mindepth 1 -maxdepth 1 \
      -mtime "+$OLDER_DAYS" -print0 2>/dev/null)
}

# 清理 pnpm store（默认保留）
clean_pnpm_store() {
  local work="$1"
  [ "$PURGE_PNPM_STORE" -eq 1 ] || return 0
  while IFS= read -r -d '' d; do
    remove_path "$d"
  done < <(find "$work" -maxdepth 3 -type d -name '.pnpm-store' -print0 2>/dev/null)
}

# 清理 checkout 源码目录（含 .git 的目录，深度 1-2）
clean_checkout() {
  local work="$1"
  [ "$PURGE_CHECKOUT" -eq 1 ] || return 0
  while IFS= read -r -d '' d; do
    remove_path "$d"
  done < <(find "$work" -maxdepth 2 -type d -name .git -printf '%h\0' 2>/dev/null)
}

# 清理 _actions（默认保留，预取缓存）
clean_actions() {
  local work="$1"
  [ "$PURGE_ACTIONS" -eq 1 ] || return 0
  remove_path "$work/_actions"
}

# 激进模式：清空整个 work 目录内容（保留目录本身）
purge_all() {
  local work="$1"
  [ "$PURGE_ALL" -eq 1 ] || return 0
  log "  PURGE-ALL: 清空 $work 下全部条目（保留目录本身）"
  find "$work" -mindepth 1 -maxdepth 1 -print0 2>/dev/null | while IFS= read -r -d '' d; do
    remove_path "$d"
  done
}

# ---------- 发现 runner 根 ----------
if [ "${#RUNNER_ROOTS[@]}" -eq 0 ]; then
  for g in /opt/gh/runner-* /home/*/actions-runner-* "$HOME"/actions-runner-*; do
    [ -d "$g" ] && RUNNER_ROOTS+=("$g")
  done
fi

if [ "${#RUNNER_ROOTS[@]}" -eq 0 ]; then
  log "未发现 runner 目录（/opt/gh/runner-*、/home/*/actions-runner-*）。"
  log "如为非常规布局，请用 --runner-root 显式指定。"
  exit 0
fi

# 宿主盘阈值：WSL 内 /mnt/c 反映 Windows C 盘真实剩余；不存在则只看 work 所在 fs
host_avail=9999
if [ -d /mnt/c ]; then
  host_avail="$(avail_gb /mnt/c)"
fi

processed=0
skipped_busy=0
skipped_space=0

for runner in "${RUNNER_ROOTS[@]}"; do
  [ -d "$runner" ] || { warn "跳过不存在的 runner 根: $runner"; continue; }
  agent="$(read_runner_field "$runner" agentName)"
  work="$(resolve_workdir "$runner" || true)"

  if [ -z "$work" ] || [ ! -d "$work" ]; then
    warn "$runner: 无法解析 work 目录（.runner.workFolder 与兜底 glob 均失败），跳过"
    continue
  fi

  log "---- $(basename "$runner") agent=${agent:-?} work=$work ----"
  list_legacy_workdirs "$runner" "$work"

  # 1) 空间阈值（廉价，先做）：充足则不扫进程、不清理
  work_avail="$(avail_gb "$work")"
  min_avail="$work_avail"
  [ "$host_avail" -lt "$min_avail" ] && min_avail="$host_avail"
  if [ "$MIN_FREE_GB" -gt 0 ] && [ "$min_avail" -ge "$MIN_FREE_GB" ]; then
    log "  跳过：可用空间 ${min_avail}G >= 阈值 ${MIN_FREE_GB}G（work fs=${work_avail}G, /mnt/c=${host_avail}G）"
    skipped_space=$((skipped_space+1))
    continue
  fi
  log "  触发清理：可用 ${min_avail}G < 阈值 ${MIN_FREE_GB}G（work fs=${work_avail}G, /mnt/c=${host_avail}G）"

  # 2) busy 判定（仅在需要清理时扫描一次 /proc）
  if is_busy_local "$runner"; then
    log "  跳过：本地检测到 Runner.Worker 正在执行 job"
    skipped_busy=$((skipped_busy+1))
    continue
  fi
  if [ -n "$agent" ]; then
    api_state="$(is_busy_api "$agent" || true)"
    case "$api_state" in
      0) log "  跳过：GitHub API 报告 $agent busy"; skipped_busy=$((skipped_busy+1)); continue ;;
      1) log "  GitHub API: idle" ;;
      *) log "  GitHub API: 不可用/未知，仅依据本地检测" ;;
    esac
  fi

  # 3) 清理
  before_kb="$(du -sk "$work" 2>/dev/null | awk '{print $1}')"
  before_kb="${before_kb:-0}"

  if [ "$PURGE_ALL" -eq 1 ]; then
    purge_all "$work"
  else
    clean_build_artifacts "$work"
    clean_temp "$work"
    clean_pnpm_store "$work"
    clean_checkout "$work"
    clean_actions "$work"
  fi

  if [ "$APPLY" -eq 1 ]; then
    after_kb="$(du -sk "$work" 2>/dev/null | awk '{print $1}')"
    after_kb="${after_kb:-0}"
    freed_gb="$(awk -v b="$before_kb" -v a="$after_kb" 'BEGIN{printf "%.2f", (b-a)/1024/1024}')"
    log "  完成：work 占用 ${before_kb}K -> ${after_kb}K（约释放 ${freed_gb}G；WSL 内删除不缩小 vhdx）"
  else
    log "  [dry-run] 未实际删除；加 --apply 执行"
  fi
  processed=$((processed+1))
done

log "=== 汇总：处理 $processed 个，busy 跳过 $skipped_busy 个，空间充足跳过 $skipped_space 个 ==="
log "提醒：回收 Windows 宿主盘物理空间需在无 job 窗口 wsl --shutdown 后 compact vhdx 或迁移到 D/E。"
