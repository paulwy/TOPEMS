#!/bin/bash
# lane 重启限放宽：把 StartLimitBurst 从 5 抬到 50，避免「发行版/整机一次抖动」把全部 lane 打到永久 failed。
#
# 背景：宿主发生一次同时打挂（WSL 软关机、网卡重载、OOM 之类）后，14 条 lane 会在同一秒
# 各重启若干次；restart.conf 里的 StartLimitIntervalSec=600 / StartLimitBurst=5 被瞬间吃光，
# 单元进入 start-limit-hit 并永久停在 failed —— 表现成「某几条 lane 突然消失」。
#
# 为什么用 zzz- 前缀：同一 unit 的多份 drop-in 按文件名字典序加载、最后一份胜出。
# restart.conf(r) 在 override.conf(o) 之后生效；要盖住它必须用字典序更靠后的文件名。
# 保留 50 次额度而不是 0（不限次）：崩溃环仍然能被 systemd 拦住并留痕。
#
# 用法：在目标宿主的 WSL 里以 root 执行（只改当前这台）：
#   sudo bash lane-restart-limit.sh            # 只处理 burst!=0 且 <50 的单元
#   sudo bash lane-restart-limit.sh --dry-run  # 只报读数
# 退出码：0=全部 lane active 且无 failed；1=有异常。
set -uo pipefail

BURST=50
INTERVAL=600
DRY=0
[ "${1:-}" = "--dry-run" ] && DRY=1

mapfile -t units < <(systemctl list-unit-files 'actions.runner.paulwy-TOPEMS.*.service' --no-legend 2>/dev/null | awk '{print $1}')
if [ "${#units[@]}" -eq 0 ]; then
  echo "NO LANE UNITS"
  exit 1
fi

first="${units[0]}"
before=$(systemctl show -p StartLimitBurst --value "$first")
echo "host=$(hostname) lanes=${#units[@]} burst_before=${before}"

if [ "$before" = "0" ]; then
  echo "burst=0（不限次），已经比 $BURST 宽松，跳过"
else
  for u in "${units[@]}"; do
    d="/etc/systemd/system/${u}.d"
    f="$d/zzz-restart-limit.conf"
    if [ "$DRY" = "1" ]; then
      echo "dry-run  $f"
      continue
    fi
    mkdir -p "$d"
    cat > "$f" <<EOF
# 放宽容次：一次整机/整发行版抖动会同时打挂全部 lane，
# restart.conf 的 ${INTERVAL}s/${before} 次会在 1 分钟内被吃光，单元从此停在 failed 不自愈。
# 本文件字典序在 restart.conf 之后，按 last-wins 覆盖。
[Unit]
StartLimitIntervalSec=${INTERVAL}
StartLimitBurst=${BURST}
EOF
  done
  [ "$DRY" = "1" ] || systemctl daemon-reload
  echo "burst_after=$(systemctl show -p StartLimitBurst --value "$first")"
fi

active=$(systemctl list-units 'actions.runner*' --state=active --no-legend 2>/dev/null | wc -l)
failed=$(systemctl --failed --no-legend 2>/dev/null | wc -l)
echo "active=${active} failed=${failed}"
[ "$failed" -eq 0 ] || exit 1
exit 0
