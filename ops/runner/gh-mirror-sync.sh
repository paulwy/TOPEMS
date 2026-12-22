#!/usr/bin/env bash
# gh-mirror-sync.sh — TOPEMS 本地 git 镜像同步（自托管 runner 集群）
#
# 部署位置：/home/tykj/bin/gh-mirror-sync.sh（属主 tykj:tykj，755）
# 调度：/etc/cron.d/topems-gh-mirror → */3 * * * * tykj /home/tykj/bin/gh-mirror-sync.sh
# 消费方：/usr/bin/git 是 topems-git-shim，MIRROR=git://127.0.0.1/TOPEMS.git
#
# 为什么需要这个文件（2026-12-22）：
#   原脚本只做 `git fetch --prune --tags`，从不 repack。每 3 分钟一次同步就新增一个 pack，
#   实测 2 天涨到 56~78 个 pack / 8400+ loose，clone 从 3 秒退化到 39 秒，
#   直接把 ws03 的 CI checkout 拖到 616 秒超时。
#
# 三道保护（缺一不可）：
#   1) compact：pack 数 > THRESHOLD 且距上次 compact 超过 COOLDOWN 才全量 repack；
#   2) 与 CI 互斥：宿主上有活跃 Runner.Worker 就跳过本轮 compact（不是降优先级，是不参与竞争）；
#   3) 低优先级：ionice -c3 + nice -n 19，即使开始跑也不抢 IO/CPU。
#   2 和 3 都是 2026-12-22 的教训——只做 3 不够：clippy 的链接阶段是突发 IO，
#   idle 类 IO 仍会排队把 Rust Lint 拖过 45 分钟上限。
#
# 验证：
#   bash gh-mirror-sync.sh                       # 手跑一次，看 sync.log
#   git -C /home/tykj/gh-mirror/TOPEMS.git count-objects -v | grep packs
#   tail -5 /home/tykj/gh-mirror/sync.log        # 出现 "compact ok packs=N -> M" 即生效
set -uo pipefail
export PATH=/usr/local/bin:/usr/bin:/bin

M=${TOPEMS_MIRROR:-/home/tykj/gh-mirror/TOPEMS.git}
LOG=${TOPEMS_MIRROR_LOG:-/home/tykj/gh-mirror/sync.log}
LOCK=${TOPEMS_MIRROR_LOCK:-/tmp/gh-mirror-sync.lock}
GIT=${TOPEMS_MIRROR_GIT:-/usr/bin/git.real}
[ -x "$GIT" ] || GIT=/usr/lib/git-core/git

# compact 触发条件
THRESHOLD=${TOPEMS_MIRROR_PACK_THRESHOLD:-20}   # pack 数超过就考虑 compact
COOLDOWN=${TOPEMS_MIRROR_COMPACT_COOLDOWN:-3600} # 两次 compact 最小间隔（秒）
# 让路判据：宿主有 Runner.Worker 且 load1 > 核数 * 该比例 时让路
LOAD_PCT=${TOPEMS_MIRROR_LOAD_PCT:-70}
# 保底：距上次 compact 超过这么多秒就无条件做一次（仍走 ionice）。
# 没有保底的话，多 runner 宿主 24 小时都有 job，"有 worker 就让路"会把 compact 永久饿死
# ——2026-12-22 实测：本机 WSL 常驻 8 个 Runner.Worker，首版判据导致 compact 一次都没跑到。
FORCE_AFTER=${TOPEMS_MIRROR_FORCE_AFTER:-43200}

exec 9>"$LOCK"
flock -n 9 || exit 0

active_workers() {
  # 宿主上正在跑的 GitHub Actions Job 数。
  local n
  n=$(ps -eo args 2>/dev/null | grep -c '[R]unner.Worker' || true)
  echo "${n:-0}"
}

load1_x100() {
  # /proc/loadavg 第一列，放大 100 倍避免浮点运算
  awk '{printf "%d\n", $1 * 100}' /proc/loadavg
}

compact_if_needed() {
  local pck now last t0 pck2 workers load cores busy defer
  pck=$("$GIT" -C "$M" count-objects -v 2>/dev/null | awk '/^packs:/{print $2}')
  pck=${pck:-0}
  [ "$pck" -gt "$THRESHOLD" ] || return 0

  now=$(date +%s)
  last=$(cat "$M/.last-compact" 2>/dev/null || echo 0)
  last_try=$(cat "$M/.last-attempt" 2>/dev/null || echo 0)
  # 成功与失败都要退避。repack 被 timeout 300 打断时最需要退避：3 分钟的 cron
  # 会让它每轮重新起跑，占空比 5/6，正好把本脚本要保护的 CI IO 占满。
  [ $((now - last)) -gt "$COOLDOWN" ] || return 0
  [ $((now - last_try)) -gt "$COOLDOWN" ] || return 0

  # 保护 2：宿主正被 CI 重压时让路（3 分钟后 cron 自然重试）。
  workers=$(active_workers)
  load=$(load1_x100)          # 放大 100 倍，例如 14.01 → 1401
  cores=$(nproc)
  busy=0
  # 用 x100 单位直接比，避免整除把 14.01 截成 14 而漏判繁忙
  [ "$load" -gt $(( cores * LOAD_PCT )) ] && busy=1
  load_raw=${load%??}.${load: -2}
  defer=0
  if [ "$workers" -gt 0 ] && [ "$busy" -eq 1 ] && [ $((now - last)) -lt "$FORCE_AFTER" ]; then
    defer=1
  fi
  if [ "$defer" -eq 1 ]; then
    echo "[$(date -Is)] compact deferred: packs=$pck workers=$workers load=$load_raw cores=$cores" >> "$LOG"
    return 0
  fi

  t0=$now
  # 保护 3：最低 IO / CPU 优先级。
  if timeout 300 ionice -c3 nice -n 19 "$GIT" -C "$M" repack -a -d -q 2>/dev/null; then
    ionice -c3 nice -n 19 "$GIT" -C "$M" prune-packed 2>/dev/null || true
    echo "$now" > "$M/.last-compact"
    pck2=$("$GIT" -C "$M" count-objects -v 2>/dev/null | awk '/^packs:/{print $2}')
    echo "[$(date -Is)] compact ok packs=$pck -> ${pck2:-?} $(( $(date +%s) - t0 ))s workers=$workers load=$load_raw" >> "$LOG"
  else
    # 记失败时间戳，否则下一轮 cron（3 分钟后）会立刻重放一次 300 秒的 repack。
    echo "$now" > "$M/.last-attempt"
    echo "[$(date -Is)] compact FAILED packs=$pck workers=$workers load=$load_raw（${COOLDOWN}s 内不再重试）" >> "$LOG"
  fi
}

for url in "https://ghfast.top/https://github.com/paulwy/TOPEMS.git" \
           "https://ghproxy.net/https://github.com/paulwy/TOPEMS.git" \
           "https://gh-proxy.com/https://github.com/paulwy/TOPEMS.git"; do
  if timeout 240 "$GIT" -C "$M" fetch --prune --tags "$url" '+refs/heads/*:refs/heads/*' >/tmp/ghm.out 2>&1; then
    echo "[$(date -Is)] ok via $url $("$GIT" -C "$M" rev-parse --short refs/heads/main)" >> "$LOG"
    compact_if_needed
    exit 0
  fi
done

echo "[$(date -Is)] FAIL all: $(tail -2 /tmp/ghm.out | tr '\n' ' ')" >> "$LOG"
exit 1
