#!/bin/bash
# codeload 镜像上游 IP 校正 v4 —— 只认「活着没」这一件事，彻底消除抖动
# 根因（本轮实测）：阿里 DoH 对 codeload.github.com 基本只返回 1 条 A 记录，且这条记录在
#   20.247.166.65 / 20.205.243.165 / 20.6.7.16 之间轮换（5 次查询里 4 次是 .247.166.65、1 次是 .205.243.165）。
#   v1 逻辑是「当前 IP ≠ DoH 第一条就换」→ 每次 DNS 轮换都触发切换 + reload nginx，15 分钟一次。
#   v2 用「延迟/单次探活」选 IP → 单次 TLS 抖动就被当成不通，连跑两次换两次，8 台各选一个，更糟。
# v4 规则：
#   1) 候选集 = 本地持久化的已知可用列表 ∪ 本次 DoH 结果（新 IP 追加，最多保留 8 条）
#   2) 当前 IP 探活通过（两次尝试任一成功）→ 一律不动、失败计数清零；不看 DNS、不比延迟
#   3) 当前 IP 连续 3 轮（约 45 分钟）不通 → 按候选表顺序换到第一个能探通的
#   4) 候选表顺序固定 → 8 台收敛到同一个 IP
set -u
CONF=/etc/nginx/conf.d/codeload-mirror.conf
LOG=/var/log/topems-codeload-upstream.log
IPS=/var/lib/topems-codeload-upstream.ips
FAILF=/var/lib/topems-codeload-upstream.failcount
log() { echo "[$(date -Is)] $*" >> "$LOG"; }

[ -f "$CONF" ] || exit 0
CUR=$(grep -oP 'proxy_pass https://\K[0-9.]+' "$CONF" | head -1)
[ -n "${CUR:-}" ] || { log "配置里找不到静态上游 IP，跳过"; exit 0; }

# 候选集：持久化表 + 3 次 DoH 结果
[ -s "$IPS" ] || printf '%s\n' 20.247.166.65 20.205.243.165 20.6.7.16 > "$IPS"
DOH=$(for _ in 1 2 3; do
  curl -s --max-time 6 "https://dns.alidns.com/resolve?name=codeload.github.com&type=A" \
    | python3 -c 'import sys,json
try: d=json.load(sys.stdin)
except Exception: sys.exit(0)
print("\n".join(sorted({a["data"] for a in d.get("Answer",[]) if a.get("type")==1})))' 2>/dev/null
done | awk 'NF&&!s[$0]++')
for ip in $DOH; do grep -qx "$ip" "$IPS" || echo "$ip" >> "$IPS"; done
tail -8 "$IPS" > "$IPS.tmp" && mv "$IPS.tmp" "$IPS"

probe(){  # 两次尝试，任意一次拿到 HTTP 码即算通
  local c
  for _ in 1 2; do
    c=$(curl -sk -o /dev/null -w '%{http_code}' --max-time 6 \
        --resolve codeload.github.com:443:"$1" https://codeload.github.com/robots.txt 2>/dev/null)
    [ "$c" != "000" ] && return 0
  done
  return 1
}

if probe "$CUR"; then
  echo 0 > "$FAILF" 2>/dev/null || true
  exit 0
fi

n=$(cat "$FAILF" 2>/dev/null || echo 0); n=$((n+1)); echo "$n" > "$FAILF" 2>/dev/null || true
[ "$n" -lt 3 ] && { log "CUR $CUR 探测不通（第 $n/3 次），暂不切换"; exit 0; }

TARGET=""
for ip in $(cat "$IPS"); do
  [ "$ip" = "$CUR" ] && continue
  if probe "$ip"; then TARGET=$ip; break; fi
done
[ -z "$TARGET" ] && { log "CUR $CUR 连续 $n 次不通且候选全不通，保持"; exit 1; }

TMP=$(mktemp); BAK=$(mktemp)
cp "$CONF" "$BAK"
sed "s#proxy_pass https://$CUR:443;#proxy_pass https://$TARGET:443;#" "$CONF" > "$TMP"
install -m 0644 "$TMP" "$CONF"
if nginx -t >/dev/null 2>&1; then
  systemctl reload nginx && { log "上游 $CUR -> $TARGET（CUR 连续 $n 次不通）"; echo 0 > "$FAILF"; }
else
  install -m 0644 "$BAK" "$CONF"; nginx -t >/dev/null 2>&1 || true
  log "新配置($TARGET)校验失败，已回滚为 $CUR"
fi
rm -f "$TMP" "$BAK"
