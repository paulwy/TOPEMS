#!/usr/bin/env bash
# 巡检包装：每 30 分钟跑一次「WSL 宿主是否真有常驻客户端会话」的全池体检。
#
#   rc 0 → GREEN：只追加 $PATROL_DIR/wsl-hold.log
#   rc 1 → RED（某台宿主缺常驻会话，distro 随时会被回收）：
#          写 $PATROL_DIR/wsl-hold-last-red.log + 通知
#   rc 3 → ERROR（宿主不可达 / wsl 探测跑不起来）：
#          写 $PATROL_DIR/wsl-hold-last-error.log + 通知，不当成 RED
#
# 通知只在**状态变化**时弹一次（GREEN→RED、GREEN→ERROR、RED/ERROR→GREEN），
# 与 patrol-migration-drift 同一套口径（唯一的差别：本单元的产物落仓库外
# `~/Library/Logs/topems/patrol`，理由见下方 PATROL_DIR 注释）；状态记在 $PATROL_DIR/wsl-hold.state。
#
# plist: ops/launchd/com.topems.wsl-session-hold-audit.plist（StartInterval=1800）
# 判据与部署口径：docs/ci/runner-hardening.md §七；脚本本体：ops/runner/wsl-session-hold.sh
set -uo pipefail

export PATH="/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"

# 日志与状态落 ~/Library/Logs，不落 git 克隆里：巡检每 30 分钟写一次 state/log，写在 `ops/patrol/`
# 会让宿主的仓库常驻未跟踪文件（`git status` 脏 → 发布/体检脚本误判）。plist 的
# EnvironmentVariables 也注入同一路径，两处按同一口径；Linux 宿主用 PATROL_DIR 覆盖。
PATROL_DIR=${PATROL_DIR:-$HOME/Library/Logs/topems/patrol}
# 默认 macOS 口径：/usr/local/bin 属 root（xingzhai 无 sudo），脚本装在 ~/bin。
# Linux 宿主没有这个约束，用 AUDIT_BIN=/usr/local/bin/wsl-session-hold.sh 覆盖。
AUDIT_BIN=${AUDIT_BIN:-$HOME/bin/wsl-session-hold.sh}
# 池里已铺保活的 Windows 宿主；发行版名不同的用 host:distro 形态（ws03/ws07 是 Ubuntu-26.04）。
HOSTS=${WSL_HOLD_HOSTS:-ws03:Ubuntu-26.04,ws04,ws06,ws07:Ubuntu-26.04,ws08,ws09,ws10}
# ssh 账号调 System32\wsl.exe 被「拒绝访问」的宿主走 Store 版，单独一趟（默认空）。
# ws01 属这类且 Store 版 `-d Ubuntu -u tykj` 仍报「找不到指定的文件」——修通后把 ws01 填进这里。
HOSTS_WSLBIN=${WSL_HOLD_HOSTS_WSLBIN:-}
# `${VAR:-word}` 里反斜杠是转义字符（实测 `bash -c 'X=${V:-C:\Program Files\WSL\wsl.exe}'`
# → `C:Program FilesWSLwsl.exe`），所以这里写成**双反斜杠转义**，得到 `C:\Program Files\WSL\wsl.exe`。
# 不要用 `'...'` 包一层：`${VAR:-word}` 里单引号不参与引号解析，会变成路径里的字面字符
# （实测 `printf '<%s>' "${V:-'C:\...'}"` 直接打出 `<'C:\...'>`），一旦注进
# WSL_HOLD_HOSTS_WSLBIN，路径首尾带引号 → 那趟恒 ERROR。若外部环境变量传进来就带引号，
# ops/runner/wsl-session-hold.sh 的 remote_wsl_bin 会先剥掉首尾引号再归一成 8.3 短名。
WSLBIN_PATH=${WSL_HOLD_WSLBIN_PATH:-C:\\Program Files\\WSL\\wsl.exe}

mkdir -p "$PATROL_DIR" || exit 3
LOG="$PATROL_DIR/wsl-hold.log"
STATE_FILE="$PATROL_DIR/wsl-hold.state"

if [ -f "$LOG" ] && [ "$(wc -c < "$LOG" | tr -d ' ')" -gt 1048576 ]; then
  tail -c 200000 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
fi

TS="$(date '+%Y-%m-%d %H:%M:%S')"
RUN_OUT="$PATROL_DIR/.wsl-hold-run.tmp"
: > "$RUN_OUT"

# 两趟结果归并：RED 压过 ERROR 压过 GREEN
red=0; err=0

audit_pass() { # $1=hosts  $2=wsl 二进制（空=默认）
  [ -n "$1" ] || return 0
  local out rc
  # 两趟（默认 wsl 一趟 / Store 版 wsl 一趟）输出直接拼接，分不清是哪一趟；
  # 每趟前打一行标记，故障归因不用再猜。
  printf '### pass wslbin=%s hosts=%s\n' "${2:-default}" "$1" >> "$RUN_OUT"
  if [ ! -x "$AUDIT_BIN" ]; then
    echo "巡检脚本缺失或不可执行: $AUDIT_BIN" >> "$RUN_OUT"
    err=1; return 0
  fi
  if [ -n "$2" ]; then
    out=$(WSL_BIN="$2" bash "$AUDIT_BIN" --check --audit "$1" 2>&1)
  else
    out=$(bash "$AUDIT_BIN" --check --audit "$1" 2>&1)
  fi
  rc=$?
  printf '%s\n' "$out" >> "$RUN_OUT"
  case "$rc" in
    0) ;;
    1) red=1 ;;
    *) err=1 ;;
  esac
}

audit_pass "$HOSTS" ""
audit_pass "$HOSTS_WSLBIN" "$WSLBIN_PATH"


if [ "$red" -eq 1 ]; then RC=1; STATE=RED
elif [ "$err" -eq 1 ]; then RC=3; STATE=ERROR
else RC=0; STATE=GREEN
fi

echo "=== $TS rc=$RC state=$STATE hosts=$HOSTS${HOSTS_WSLBIN:+ +wslbin:$HOSTS_WSLBIN}" >> "$LOG"
cat "$RUN_OUT" >> "$LOG"

PREV=""
[ -f "$STATE_FILE" ] && PREV=$(cat "$STATE_FILE" 2>/dev/null)
printf '%s\n' "$STATE" > "$STATE_FILE"

notify() { # $1=title  $2=subtitle
  # 通知失败（无 GUI 会话、osascript 被 TCC 挡）不能静默吞：巡检靠它提醒人，吞掉后
  # 「没通知」与「没故障」长得一样。失败在日志里留一行，state/log 仍照常落盘。
  if ! /usr/bin/osascript -e "display notification \"$2\" with title \"$1\"" >/dev/null 2>&1; then
    echo "notify-failed ts=$TS title=$1" >> "$LOG"
  fi
}

case "$STATE" in
  RED)
    # 状态切换时清掉另一份旧产物：RED 与 ERROR 的 last-*.log 同时存在时，人工会读错那一份。
    [ "$PREV" = ERROR ] && rm -f "$PATROL_DIR/wsl-hold-last-error.log"
    { echo "=== RED $TS ==="; cat "$RUN_OUT"; } > "$PATROL_DIR/wsl-hold-last-red.log"
    [ "$PREV" = RED ] || notify "TOPEMS WSL 保活 RED" "有宿主缺常驻会话，详见 $PATROL_DIR/wsl-hold-last-red.log"
    ;;
  ERROR)
    [ "$PREV" = RED ] && rm -f "$PATROL_DIR/wsl-hold-last-red.log"
    { echo "=== ERROR $TS rc=$RC ==="; cat "$RUN_OUT"; } > "$PATROL_DIR/wsl-hold-last-error.log"
    [ "$PREV" = ERROR ] || notify "TOPEMS WSL 保活巡检 ERROR" "宿主探不动（非 RED），详见 wsl-hold-last-error.log"
    ;;
  GREEN)
    if [ "$PREV" = RED ] || [ "$PREV" = ERROR ]; then
      notify "TOPEMS WSL 保活巡检已恢复" "全部宿主都有常驻会话"
      rm -f "$PATROL_DIR/wsl-hold-last-red.log" "$PATROL_DIR/wsl-hold-last-error.log"
    fi
    ;;
esac

rm -f "$RUN_OUT"
exit "$RC"
