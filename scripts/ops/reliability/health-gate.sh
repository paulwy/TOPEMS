#!/bin/bash
# =====================================================================
# health-gate.sh — 生产机统一健康门禁（每 30 分钟由 launchd 调起）
# =====================================================================
# 检查：服务健康 / launchd 三件套 / 本地 dump 时效 / 异地快照时效 /
#       Time Machine 时效 / 磁盘余量 / 本机违规构建迹象
# 产出：ops/state.json、ops/logs/health-YYYYMMDD.log
# 告警：.secrets/ops-alert.env 中 FEISHU_WEBHOOK 存在则推送飞书文本
# 退出：0=全通过，1=有 FAIL（launchd 会记录失败）
# =====================================================================
set -uo pipefail
BASE="/Users/xingzhai/TOPEMS"
OPS="$BASE/ops"
mkdir -p "$OPS/logs"
LOG="$OPS/logs/health-$(date +%Y%m%d).log"
STAMP="$(date '+%F %T')"
FAILS=""
WARNS=""

ok()   { echo "[OK]   $*" | tee -a "$LOG" >/dev/null; }
bad()  { echo "[FAIL] $*" | tee -a "$LOG" >/dev/null; FAILS="${FAILS}- $*
"; }
warn() { echo "[WARN] $*" | tee -a "$LOG" >/dev/null; WARNS="${WARNS}- $*
"; }

echo "===== $STAMP health-gate =====" >> "$LOG"

# 1) 服务健康
H=$(curl -fsS --max-time 5 http://127.0.0.1:8099/api/server/health 2>/dev/null)
if [ -n "$H" ] && echo "$H" | grep -q '"status":"ok"'; then
  if echo "$H" | grep -q '"degraded_count":0'; then ok "server health ok, degraded 0"
  else bad "server health ok 但有降级模块：$(echo "$H" | grep -o '"degraded_modules":\[[^]]*\]')"; fi
else
  bad "server health 不可达（127.0.0.1:8099）"
fi

# 2) launchd 三件套
for svc in com.topems.server com.topems.nginx com.topems.cloudflared; do
  PID=$(launchctl list 2>/dev/null | awk -v s="$svc" '$3==s {print $1}')
  case "$PID" in
    ''|'-') bad "$svc 未运行（pid=$PID）" ;;
    *)      ok "$svc 运行中 pid=$PID" ;;
  esac
done

# 3) 本地最新 dump ≤ 26h
NEWEST=$(find "$BASE/backups" -maxdepth 1 -name 'topems_prod-*.dump' -mmin -1560 2>/dev/null | head -1)
if [ -n "$NEWEST" ]; then ok "本地 dump 新鲜：$(basename "$NEWEST")"
else bad "本地 26h 内无 topems_prod dump"; fi

# 4) TC 近线仓在线 + restic 最新快照 ≤ 26h
if mount | grep -q " on /Volumes/TC "; then ok "TC 挂载在线"; else bad "TC 未挂载（/Volumes/TC）"; fi

if [ -f "$BASE/.secrets/restic-pass" ]; then
  export RESTIC_REPOSITORY=/Volumes/TC/backup-topems/restic
  export RESTIC_PASSWORD_FILE="$BASE/.secrets/restic-pass"
  export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
  if mount | grep -q " on /Volumes/TC "; then
    LAST=$(restic snapshots --latest 1 --json 2>/dev/null \
      | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d[0]["time"] if d else "")' 2>/dev/null)
    if [ -n "$LAST" ]; then
      AGE=$(( $(date +%s) - $(date -j -f '%Y-%m-%dT%H:%M:%S' "${LAST%%.*}" +%s 2>/dev/null || echo 0) ))
      if [ "$AGE" -lt 93600 ]; then ok "restic 最新快照 ${AGE}s 前"; else bad "restic 最新快照 ${AGE}s 前（>26h）"; fi
    else
      bad "restic 仓库无快照或不可读"
    fi
  fi
else
  bad "缺少 restic 密码文件 .secrets/restic-pass"
fi

# 4b) 备份任务自身状态（失败原因）
if [ -f "$BASE/ops/backup-state.json" ]; then
  BST=$(python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));print(d.get("status",""),d.get("message",""))' "$BASE/ops/backup-state.json" 2>/dev/null)
  case "$BST" in
    ok*) ;;
    failed*) bad "备份任务上次失败：${BST#failed }" ;;
    *) warn "备份状态未知：$BST" ;;
  esac
fi

# 6) 磁盘余量 ≥ 15%
AVAIL=$(df -k / | awk 'NR==2 {print $4}')
TOTAL=$(df -k / | awk 'NR==2 {print $2}')
PCT=$(( AVAIL * 100 / TOTAL ))
if [ "$PCT" -ge 15 ]; then ok "磁盘可用 ${PCT}%"; else bad "磁盘可用仅 ${PCT}%（阈值 15%）"; fi

# 7) 违规构建迹象：target/release 比生产 bin 新
TR="$BASE/target/release/topems-server"; BIN="$BASE/bin/topems-server"
if [ -f "$TR" ] && [ -f "$BIN" ]; then
  if [ "$TR" -nt "$BIN" ]; then warn "本机 release 产物比生产 bin 新（疑似违规构建，见构建收敛）"; fi
fi

# 状态落盘
/usr/bin/python3 - "$STAMP" "$FAILS" "$WARNS" "$OPS/state.json" <<'PY'
import json, sys
ts, fails, warns, out = sys.argv[1:5]
f = [l[2:] for l in fails.splitlines() if l.startswith('- ')]
w = [l[2:] for l in warns.splitlines() if l.startswith('- ')]
json.dump({"ts": ts, "fail_count": len(f), "warn_count": len(w),
           "fails": f, "warns": w}, open(out, "w"), ensure_ascii=False, indent=1)
PY

# 告警（仅 FAIL 时）
if [ -n "$FAILS" ] && [ -f "$BASE/.secrets/ops-alert.env" ]; then
  # shellcheck disable=SC1090
  . "$BASE/.secrets/ops-alert.env"
  if [ -n "${FEISHU_WEBHOOK:-}" ]; then
    TEXT="【TOPEMS 生产告警】$STAMP\n$FAILS"
    curl -fsS --max-time 8 -H 'Content-Type: application/json' \
      -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"$TEXT\"}}" "$FEISHU_WEBHOOK" >/dev/null 2>&1 \
      && echo "[ALERT] 已推送飞书" >> "$LOG" || echo "[ALERT] 飞书推送失败" >> "$LOG"
  fi
fi

# 日志保留 30 天
find "$OPS/logs" -name 'health-*.log' -mtime +30 -delete 2>/dev/null

if [ -n "$FAILS" ]; then echo "FAIL:$FAILS"; exit 1; fi
if [ -n "$WARNS" ]; then echo "WARN（不阻断）：$WARNS"; exit 0; fi
echo "PASS"; exit 0
