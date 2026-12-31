#!/usr/bin/env bash
# runner-fleet-check-run.sh — 只读巡检包装器（冻结 timeout 与无缓冲输出）
#
# 背景（2026-12-29 实测）：runner-fleet-check.py 只在结束时一次性落盘，
# 且新版本每台宿主多两次 sudo 调用，单轮耗时 250–480s。原 275s 包装实测被
# timeout 杀掉，留下 0 字节日志（exit=124）；日志为 0 字节时极易被误当成
# 「无异常」结果。因此把 timeout 下限与 python3 -u 固化在本脚本里。
#
# 只读约束：本包装器不执行任何 systemctl start/restart/reset-failed/disable，
# 不重注册 runner，不搬动或改动目录，不删除或清理任何文件，不改 ci.yml，
# 不评论也不操作 PR。它只负责「跑检查脚本 + 落日志 + 透传退出码」。
#
# 用法：
#   bash runner-fleet-check-run.sh [传给 runner-fleet-check.py 的参数...]
#
# 环境变量：
#   FLEET_CHECK         检查脚本路径，默认 /home/tykj/bin/runner-fleet-check.py
#   FLEET_TIMEOUT       超时秒数，默认 600；低于 600 会被抬回 600
#   FLEET_LOG_DIR       日志目录，默认 /mnt/c/Temp
#   FLEET_LOG_PREFIX    日志前缀，默认 run（生成 runNNNN.log / runNNNN.err）
#
# 退出码：
#   透传 runner-fleet-check.py：0 全部正常 / 1 存在异常项 / 2 采集失败
#   124 撞 timeout（日志不可用）  9 已有实例在跑或锁文件打不开（本轮跳过）  127 检查脚本缺失
set -u

CHECK="${FLEET_CHECK:-/home/tykj/bin/runner-fleet-check.py}"
TIMEOUT_S="${FLEET_TIMEOUT:-600}"
LOG_DIR="${FLEET_LOG_DIR:-/mnt/c/Temp}"
PREFIX="${FLEET_LOG_PREFIX:-run}"
MIN_TIMEOUT=600
# 锁放状态目录（StateDirectory=topems-fleet）：放 /var/tmp 时 root 打不开 tykj 属主的锁文件
# （fs.protected_regular=2），会静默 exit 9 被当成「已有巡检在跑」。
LOCK_FILE="${FLEET_LOCK:-${LOG_DIR}/.runner-fleet-check-run.lock}"

if [ ! -f "$CHECK" ]; then
  echo "runner-fleet-check-run: 检查脚本不存在：$CHECK" >&2
  exit 127
fi

case "$TIMEOUT_S" in
  ''|*[!0-9]*)
    echo "runner-fleet-check-run: FLEET_TIMEOUT 必须是整数秒（当前 '$TIMEOUT_S'）" >&2
    exit 2
    ;;
esac

if [ "$TIMEOUT_S" -lt "$MIN_TIMEOUT" ]; then
  echo "runner-fleet-check-run: FLEET_TIMEOUT=$TIMEOUT_S 低于下限 ${MIN_TIMEOUT}s" \
       "（实测单轮 250–480s，275s 会被中途杀掉），本次按 ${MIN_TIMEOUT}s 执行" >&2
  TIMEOUT_S=$MIN_TIMEOUT
fi

mkdir -p "$LOG_DIR" 2>/dev/null || true

# 轮次编号：取现有 <PREFIX>NNNN.log 的最大值 +1，避免覆盖历史证据
n=0
for f in "$LOG_DIR/$PREFIX"*.log; do
  [ -e "$f" ] || continue
  b=$(basename "$f" .log)
  b=${b#"$PREFIX"}
  case "$b" in ''|*[!0-9]*) continue ;; esac
  [ "$b" -gt "$n" ] && n=$b
done
n=$((n + 1))
LOG="$LOG_DIR/${PREFIX}${n}.log"
# stderr 也落日志目录：/tmp 下同名 .err 一旦由另一身份创建，sticky + protected_regular 会
# 让 open(2) 直接 Permission denied，诊断信息就丢了。
ERR="${LOG_DIR}/${PREFIX}${n}.err"

# 8 宿主 ssh 串行，重叠两轮会互相拖慢并污染日志编号；同刻只跑一轮。
# 锁文件可能由另一身份先建（root 建、tykj 的定时器再开，或反过来），非属主的
# 写打开会 EACCES。先探测：写打开（>>，不截断）失败就退回只读 fd —— flock 对
# 只读 fd 同样有效；两种都失败才算锁真坏，且必须报出原因，不能静默 exit 9。
mkdir -p "$(dirname "$LOCK_FILE")" 2>/dev/null || true
if ( exec 3>>"$LOCK_FILE" ) 2>/dev/null; then
  exec 9>>"$LOCK_FILE"
elif ( exec 3<"$LOCK_FILE" ) 2>/dev/null; then
  exec 9<"$LOCK_FILE"
else
  echo "runner-fleet-check-run: 锁文件打不开：$LOCK_FILE（目录权限或属主被改）" >&2
  exit 9
fi
if ! flock -n 9; then
  echo "runner-fleet-check-run: 已有巡检在跑（$LOCK_FILE 被占用），本轮跳过" >&2
  exit 9
fi

# -u 必须保留：脚本输出不流式，缓冲 + timeout 双杀会留下 0 字节日志
timeout "$TIMEOUT_S" python3 -u "$CHECK" "$@" >"$LOG" 2>"$ERR"
rc=$?

size=$(wc -c <"$LOG" | tr -d ' ')
echo "runner-fleet-check-run: log=$LOG bytes=$size rc=$rc timeout=${TIMEOUT_S}s err=$ERR"

if [ "$rc" -eq 124 ]; then
  echo "runner-fleet-check-run: 撞 timeout ${TIMEOUT_S}s（bytes=$size），日志不可用；" \
       "请提高 FLEET_TIMEOUT 后重跑，勿把本轮当巡检结果" >&2
elif [ "$size" -eq 0 ]; then
  echo "runner-fleet-check-run: 日志为空（bytes=0, rc=$rc），先看 $ERR 定位；" \
       "勿把空日志当巡检结果" >&2
fi

exit "$rc"
