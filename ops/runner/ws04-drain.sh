#!/bin/bash
# 精确排空：以 Runner.Worker 进程为准（GitHub busy 标记滞后不可靠）
# 每个 runner 轮询 3 秒；一旦没有 worker 进程立即停单元（抢在下一个 job 派发前）
set -uo pipefail
DEADLINE=$(( $(date +%s) + 900 ))   # 15 分钟上限

stop_one() {
  local n=$1 unit=$2 dir=$3
  echo "[$(date +%H:%M:%S)] $n 等待 worker 退出"
  while [ "$(date +%s)" -lt "$DEADLINE" ]; do
    if ! pgrep -f "$dir/bin/Runner.Worker" >/dev/null 2>&1; then
      sudo -n systemctl stop "$unit"
      echo "[$(date +%H:%M:%S)] $n worker 已退出 -> 已停 ($(systemctl is-active "$unit"))"
      return 0
    fi
    sleep 3
  done
  echo "[$(date +%H:%M:%S)] $n 到点仍有 worker，保持运行未停"
  return 1
}

stop_one topems-ws04-01 actions.runner.paulwy-TOPEMS.topems-ws04-01.service /home/tykj/actions-runner-1 &
stop_one topems-ws04-02 actions.runner.paulwy-TOPEMS.topems-ws04-02.service /home/tykj/actions-runner-2 &
stop_one topems-ws04-03 actions.runner.paulwy-TOPEMS.topems-ws04-03.service /home/tykj/actions-runner-3 &
stop_one topems-ws04-04 actions.runner.paulwy-TOPEMS.topems-ws04-04.service /home/tykj/actions-runner-4 &
stop_one topems-ws04-05 actions.runner.paulwy-TOPEMS.topems-ws04-05.service /home/tykj/actions-runner-5 &
stop_one topems-ws04-06 actions.runner.paulwy-TOPEMS.topems-ws04-06.service /home/tykj/actions-runner-6 &
stop_one topems-ws04-07 actions.runner.paulwy-TOPEMS.topems-ws04-07.service /home/tykj/actions-runner-7 &
stop_one topems-ws04-08 actions.runner.paulwy-TOPEMS.topems-ws04-08.service /home/tykj/actions-runner-10 &
stop_one topems-ws04-09 actions.runner.paulwy-TOPEMS.topems-ws04-09.service /home/tykj/actions-runner-11 &
wait
echo "=== 结束后仍在跑的单元 ==="
for i in 01 02 03 04 05 06 07 08 09; do
  u="actions.runner.paulwy-TOPEMS.topems-ws04-$i.service"
  echo "  ws04-$i $(systemctl is-active "$u")"
done
echo "=== 剩余 worker 数 ==="
pgrep -c -f 'actions-runner-.*/bin/Runner.Worker' || echo 0
echo "WORKER_DRAIN_DONE"
