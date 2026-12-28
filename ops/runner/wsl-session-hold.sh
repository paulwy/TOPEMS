#!/usr/bin/env bash
# WSL 会话保活（跨机托管形态）：从一台稳定的对端长连 ssh，在目标宿主的 distro 里
# 维持一条 age 远超回收阈值的 `tail -f /dev/null` 客户端会话。
#
# 背景见 docs/ci/runner-hardening.md §七（K61 + 2026-12-27 ws04 补记）：
#   WSL 在**最后一条 wsl.exe 客户端会话退出**时回收 distro。回收时 distro 内 systemd 走完整
#   关机流程，`actions.runner.*` 全部 SIGKILL；VM 不重启，所以 `wsl -l -v` 一直是 Running、
#   `uptime -s` 一直是几天前——**Windows 侧看不出来**，只有进 distro 读 journalctl 才看得到。
#   发行版内部的 `sleep 999999`（wsl-keepalive.service）不占客户端会话，挡不住回收，
#   它随 distro 一起死、随下一个 wsl.exe 一起起，看起来「装了保活」而实际每几分钟死一次。
#
# 与 ops/runner/wsl-keepalive.cmd 的分工：那份是**宿主自己**用计划任务挂常驻会话（要求有
# 登录态的用户计划任务）；本脚本是**跨机托管**（对端 launchd / systemd 托管），
# 宿主重启、无人登录也能立刻把会话挂回去。两种形态任选其一即可，不要两台对端互相保。
#
# 用法：
#   # 常驻（交给 systemd / launchd，见同目录 wsl-session-hold@.service、*.plist）
#   ./wsl-session-hold.sh --host ws04
#   ./wsl-session-hold.sh --host ws03:Ubuntu-26.04:tykj        # 发行版名/用户按宿主区分
#   # 体检：distro 里有 age>min 的常驻会话则退出 0，否则 1（宿主不可达 69）
#   ./wsl-session-hold.sh --check --host ws04
#   # 全池体检：任一宿主缺常驻会话即退出 1，逐条列出缺口
#   ./wsl-session-hold.sh --check --audit ws01,ws03:Ubuntu-26.04,ws04,ws06,ws07:Ubuntu-26.04,ws08,ws09,ws10
#
# 退出码：0 正常 / 1 缺常驻会话 / 64 参数错误 / 69 宿主不可达
set -uo pipefail

PROG=$(basename "$0")
DISTRO_DEFAULT=Ubuntu
USER_DEFAULT=tykj
MODE=hold
INTERVAL=15
MIN_AGE=300
SSH_USER=${SSH_USER:-admin}
SSH_KEY=${SSH_KEY:-}
# 有的宿主的 ssh 账号调 System32\wsl.exe 被「拒绝访问」（过滤令牌），只能走 Store 版：
#   WSL_BIN="C:\Program Files\WSL\wsl.exe"
WSL_BIN=${WSL_BIN:-wsl.exe}
LOG=""

usage() {
  cat <<'EOS'
用法: wsl-session-hold.sh --host <宿主[:发行版[:用户]]> [选项]
      wsl-session-hold.sh --check --audit <宿主[:发行版[:用户]],...>

  --host <spec>     目标宿主；spec = host[:distro[:user]]
  --audit <列表>    逗号分隔的 spec 列表，逐个体检；任一缺常驻会话即退出 1
  --check           只体检，不常驻
  --distro <名字>   覆盖 spec 里的发行版名（默认 Ubuntu）
  --user <名字>     覆盖 spec 里的 distro 内用户（默认 tykj）
  --interval <秒>   断线重连间隔（默认 15）
  --min-age <秒>    判定「常驻」的最小存活秒数（默认 300）
  --log <路径>      常驻日志（默认 /var/log/wsl-session-hold-<host>.log，不可写则落 stdout）

环境变量：SSH_USER（默认 admin）、SSH_KEY（不设则用 ssh 自己的 identity，推荐密钥认证）、
          WSL_BIN（默认 wsl.exe；ssh 账号调 System32 版被拒的宿主改 Store 版路径）。
          含空格的路径（`C:\Program Files\WSL\wsl.exe`）靠下面的远端引号保住：
          ssh 把整条命令发给远端 shell 重新解析，不加引号会切在 `C:\Program`。
EOS
}
die() { echo "$PROG: $*" >&2; exit 64; }

HOST_ARG=""
AUDIT_ARG=""
while [ $# -gt 0 ]; do
  case "$1" in
    --host)     [ $# -ge 2 ] || die "--host 需要参数"; HOST_ARG=$2; shift 2 ;;
    --audit)    [ $# -ge 2 ] || die "--audit 需要参数"; AUDIT_ARG=$2; shift 2 ;;
    --check)    MODE=check; shift ;;
    --distro)   [ $# -ge 2 ] || die "--distro 需要参数"; DISTRO_DEFAULT=$2; shift 2 ;;
    --user)     [ $# -ge 2 ] || die "--user 需要参数"; USER_DEFAULT=$2; shift 2 ;;
    --interval) [ $# -ge 2 ] || die "--interval 需要参数"; INTERVAL=$2; shift 2 ;;
    --min-age)  [ $# -ge 2 ] || die "--min-age 需要参数"; MIN_AGE=$2; shift 2 ;;
    --log)      [ $# -ge 2 ] || die "--log 需要参数"; LOG=$2; shift 2 ;;
    -h|--help)  usage; exit 0 ;;
    *)          die "未知参数: $1" ;;
  esac
done
[ -n "$HOST_ARG" ] || [ -n "$AUDIT_ARG" ] || { usage >&2; exit 64; }

ssh_opts=(-o BatchMode=yes -o StrictHostKeyChecking=accept-new -o ConnectTimeout=10)
[ -n "$SSH_KEY" ] && ssh_opts+=(-i "$SSH_KEY")

# spec = host[:distro[:user]] → 三个全局变量 HOST/DISTRO/RUN_USER
split_spec() {
  local spec=$1 rest
  HOST=${spec%%:*}
  rest=""
  case "$spec" in *:*) rest=${spec#*:} ;; esac
  DISTRO=$DISTRO_DEFAULT
  RUN_USER=$USER_DEFAULT
  if [ -n "$rest" ]; then
    DISTRO=${rest%%:*}
    case "$rest" in *:*) RUN_USER=${rest#*:} ;; esac
    [ -n "$DISTRO" ] || DISTRO=$DISTRO_DEFAULT
    [ -n "$RUN_USER" ] || RUN_USER=$USER_DEFAULT
  fi
  [ -n "$HOST" ] || die "spec 缺宿主名: $spec"
}

# 远端脚本走 stdin（bash -s），命令行只拼 wsl.exe 与三个参数，且**不放引号**。
# 远端 shell 不是我们能定的：ws03 是 **PowerShell**（`& "path"` 才认带空格的路径，裸双引号报
# 「意外标记 -d」），ws06/ws07/ws08/ws09/ws10 是 **cmd.exe**（`"path" -d` 前缀可用，但 `&` 直接被
# 当成命令分隔符，报「无法将 & 项识别为 cmdlet」）。两种引号规则相反，命令行里加引号必然在另一半
# 机器上炸。所以：命令行保持裸调用，含空格的路径一律换成 8.3 短名（`C:\PROGRA~1\WSL\wsl.exe`），
# 空格消失后 cmd / PowerShell 都能直接执行；实测 ws03 与 ws06 两种 shell 下短名均正常返回。

# 远端 shell 兼容：命令行里不放引号，含空格的路径换成 8.3 短名（只处理 Program Files 这一种，
# 其余含空格路径直接拒绝——猜错了会在目标机上静默报「找不到指定的文件」）。
remote_wsl_bin() {
  local p=$WSL_BIN
  # 外部传进来的路径可能自带引号（`WSL_BIN='C:\Program Files\WSL\wsl.exe'` 被 plist /
  # 调用方原样透传时，引号会进到值里；`${VAR:-'...'}` 那种写法也会）。先剥首尾引号，
  # 否则归一成 8.3 短名后首尾仍剩 `'`，目标机上变成「找不到指定的文件」，且只看日志像路径问题。
  case "$p" in
    \"* | \'*) p=${p:1} ;;
  esac
  case "$p" in
    *\" | *\') p=${p%?} ;;
  esac
  case "$p" in
    *' '*)
      case "$p" in
        *'Program Files'*) p=${p//Program Files/PROGRA~1} ;;
      esac
      case "$p" in
        *' '*)
          die "WSL_BIN 含空格且不是 Program Files 路径：$WSL_BIN（远端 shell 可能是 cmd 或 PowerShell，两者引号规则相反，命令行里无法兼容；请改用 8.3 短路径，如 C:\\PROGRA~1\\WSL\\wsl.exe）"
          ;;
      esac
      [ -n "${WB_CONVERTED_NOTE:-}" ] || { WB_CONVERTED_NOTE=1; echo "提示: WSL_BIN 含空格，已按 8.3 短名执行：$p" >&2; }
      ;;
  esac
  printf '%s' "$p"
}

distro_run() { # $1=脚本片段 → 远端 stdout
  printf '%s\n' "$1" | ssh "${ssh_opts[@]}" "$SSH_USER@$HOST" \
    "$WSL_BIN_REMOTE -d $DISTRO -u $RUN_USER -- bash -s"
}

# 远端实际用的 wsl 路径（含空格的 Store 版路径在这里归一成 8.3 短名）
WSL_BIN_REMOTE=$(remote_wsl_bin)

# 判据：distro 内存在 age > MIN_AGE 的 `tail -f /dev/null`。
# 不能用 `who`：本脚本/探活自己的 ssh 就会新建一条短命会话，恒为「有会话」，永远绿。
holder_count() {
  distro_run "ps -eo etimes=,args= | awk -v min=$MIN_AGE '\$1+0 > min && /tail -f \/dev\/null/ {n++} END{print n+0}'" \
    2>/tmp/.wsl-hold-err.$$ | tail -1
}

check_one() { # $1=spec → 0 有 / 1 无 / 69 不可达
  local spec=$1 n err
  split_spec "$spec"
  n=$(holder_count)
  if [ -z "$n" ]; then
    err=$(tr -d '\r' </tmp/.wsl-hold-err.$$ 2>/dev/null | grep -v '^$' | tail -1)
    rm -f /tmp/.wsl-hold-err.$$
    echo "$HOST: 不可达或 distro/用户不存在（$DISTRO/$RUN_USER）${err:+: $err}" >&2
    return 69
  fi
  rm -f /tmp/.wsl-hold-err.$$
  case "$n" in ''|*[!0-9]*) echo "$HOST: 判据输出异常（$n）" >&2; return 69 ;; esac
  if [ "$n" -ge 1 ]; then
    echo "$HOST: OK（$DISTRO/$RUN_USER 常驻会话 ${n} 条，age>${MIN_AGE}s）"
    return 0
  fi
  echo "$HOST: 缺常驻会话（$DISTRO/$RUN_USER）—— 下一次「最后一条 wsl.exe 会话退出」即回收 distro，该机 runner 集体 SIGKILL" >&2
  return 1
}

hold() { # $1=spec  不返回
  split_spec "$1"
  [ -n "$LOG" ] || LOG="/var/log/wsl-session-hold-${HOST}.log"
  log() {
    local line
    line="$(date '+%F %T') $*"
    if [ -w "$LOG" ] || [ -w "$(dirname "$LOG")" ]; then
      printf '%s\n' "$line" >> "$LOG"
    else
      printf '%s\n' "$line"
    fi
  }
  log "hold start host=$HOST distro=$DISTRO user=$RUN_USER interval=${INTERVAL}s"
  while :; do
    # 只会因「会话被回收 / 网络抖动 / 宿主重启」退出，退出即重连。
    ssh "${ssh_opts[@]}" -o ServerAliveInterval=30 -o ServerAliveCountMax=3 \
      "$SSH_USER@$HOST" "$WSL_BIN_REMOTE -d $DISTRO -u $RUN_USER -- bash -c 'exec tail -f /dev/null'" >/dev/null 2>&1
    log "session dropped, retry in ${INTERVAL}s"
    sleep "$INTERVAL"
  done
}

if [ "$MODE" = check ]; then
  if [ -n "$AUDIT_ARG" ]; then
    # 聚合语义：只要有一台「缺常驻会话」就是 1（RED，可动手）；
    # 全是「探不动」才报 69（ERROR，先修通道别当红灯）。巡检单元靠这个分级决定告警措辞。
    red=0; err=0; seen=0
    specs=${AUDIT_ARG//,/ }
    for spec in $specs; do
      seen=$((seen + 1))
      check_one "$spec"
      case $? in
        0) ;;
        1) red=1 ;;
        *) err=1 ;;
      esac
    done
    [ "$seen" -gt 0 ] || die "--audit 列表为空"
    [ "$red" -eq 1 ] && exit 1
    [ "$err" -eq 1 ] && exit 69
    exit 0
  fi
  check_one "$HOST_ARG"
  exit $?
fi

[ -n "$HOST_ARG" ] || die "常驻模式需要 --host"
[ -n "$AUDIT_ARG" ] && die "常驻模式不接受 --audit"
hold "$HOST_ARG"
