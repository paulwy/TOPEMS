#!/usr/bin/env bash
# =============================================================================
# purge-mdm-retry.sh — 清理主数据事件流的历史重试积压
# =============================================================================
# 背景：MDM 供应商/物料/客户事件消费失败后，会在 Redis 留下
#   topems:stream:master_data:<domain>:retry:<msgid>  （string，值=重试次数）
#   topems:mdm_dlq:<domain>                            （list，失败事件 JSON）
# 老事件（尤其早期 test-service 造的 supp-test 测试数据）会在每次进程重启后
# 被重新投递：同一 master_data_id 被多个租户共用 → UPSERT 撞上别的租户的行 →
# RLS USING 拒绝 → 3 次重试后继续滚动，日志被同一错误刷屏。
#
# 本脚本按「消息时间戳早于 N 天」回收 retry 计数键、按内容模式清理 DLQ、
# 并对 pending 中命中模式的旧消息做 XACK，从而终止重放循环。
#
# 默认 dry-run，只打印将要处理的数量；加 --apply 才真正写入。
#
# 用法：
#   ./scripts/ops/purge-mdm-retry.sh                          # dry-run（domain=supp，pattern=supp-test，7 天）
#   ./scripts/ops/purge-mdm-retry.sh --apply                  # 执行
#   ./scripts/ops/purge-mdm-retry.sh --domain mat --apply     # 处理物料域
#   ./scripts/ops/purge-mdm-retry.sh --pattern supp-test --older-than-days 30 --apply
#
# 环境变量：REDIS_HOST（默认 127.0.0.1）、REDIS_PORT（默认 6379）、
#          REDIS_CLI（默认 redis-cli）
# =============================================================================

set -euo pipefail

REDIS_CLI="${REDIS_CLI:-redis-cli}"
REDIS_HOST="${REDIS_HOST:-127.0.0.1}"
REDIS_PORT="${REDIS_PORT:-6379}"

DOMAIN="supp"
PATTERN="supp-test"
OLDER_THAN_DAYS=7
APPLY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --apply) APPLY=1 ;;
    --dry-run) APPLY=0 ;;
    --domain) DOMAIN="${2:?--domain 需要值}"; shift ;;
    --pattern) PATTERN="${2:?--pattern 需要值}"; shift ;;
    --older-than-days) OLDER_THAN_DAYS="${2:?--older-than-days 需要值}"; shift ;;
    -h | --help) sed -n '1,30p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
  shift
done

command -v "$REDIS_CLI" >/dev/null 2>&1 || { echo "找不到 $REDIS_CLI" >&2; exit 2; }

r() { "$REDIS_CLI" -h "$REDIS_HOST" -p "$REDIS_PORT" "$@"; }

STREAM="topems:stream:master_data:${DOMAIN}"
GROUP="erp-group"
RETRY_GLOB="${STREAM}:retry:*"
DLQ="topems:mdm_dlq:${DOMAIN}"

# 消息 id 是 Redis Stream 毫秒时间戳；早于 cutoff 的视为陈旧积压
CUTOFF_MS=$(python3 - "$OLDER_THAN_DAYS" <<'PY'
import sys, datetime
days = int(sys.argv[1])
print(int((datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=days)).timestamp() * 1000))
PY
)

echo "== MDM 重试积压清理（$( [ "$APPLY" = 1 ] && echo apply || echo dry-run )）"
echo "   stream=${STREAM} dlq=${DLQ}"
echo "   模式=${PATTERN}  早于=${OLDER_THAN_DAYS}d（cutoff=${CUTOFF_MS}）"

# ── 1. retry 计数键 ────────────────────────────────────────────────────────
r --scan --pattern "$RETRY_GLOB" | while read -r key; do
  id="${key##*retry:}"
  ts="${id%%-*}"
  case "$ts" in '' | *[!0-9]*) continue ;; esac
  [ "$ts" -lt "$CUTOFF_MS" ] && printf '%s\n' "$key"
done >/tmp/purge-mdm-retry-keys.txt
RETRY_N=$(wc -l </tmp/purge-mdm-retry-keys.txt | tr -d ' ')
echo "1) retry 计数键命中: ${RETRY_N}"
if [ "$APPLY" = 1 ] && [ "$RETRY_N" -gt 0 ]; then
  xargs -n 40 "$REDIS_CLI" -h "$REDIS_HOST" -p "$REDIS_PORT" DEL </tmp/purge-mdm-retry-keys.txt >/tmp/purge-mdm-retry-del.log
  echo "   已删除；剩余: $(r --scan --pattern "$RETRY_GLOB" | wc -l | tr -d ' ')"
fi

# ── 2. DLQ 中命中模式的事件 ────────────────────────────────────────────────
DLQ_N=$(r LRANGE "$DLQ" 0 -1 2>/dev/null | grep -c -F "$PATTERN" || true)
DLQ_TOTAL=$(r LLEN "$DLQ" 2>/dev/null || echo 0)
echo "2) DLQ 命中 ${PATTERN}: ${DLQ_N} / 共 ${DLQ_TOTAL}"
if [ "$APPLY" = 1 ] && [ "$DLQ_N" -gt 0 ]; then
  r EVAL "local t=redis.call('LRANGE',KEYS[1],0,-1) local kept=0 redis.call('DEL',KEYS[1]) for i,v in ipairs(t) do if string.find(v,ARGV[1],1,true)==nil then redis.call('RPUSH',KEYS[1],v) kept=kept+1 end end return 'kept='..kept" 1 "$DLQ" "$PATTERN"
fi

# ── 3. pending 中命中模式的旧消息 ACK ─────────────────────────────────────
r XPENDING "$STREAM" "$GROUP" - + 2000 2>/dev/null | awk 'NR%4==1' >/tmp/purge-mdm-pending-ids.txt || true
: >/tmp/purge-mdm-pending-hit.txt
if [ -s /tmp/purge-mdm-pending-ids.txt ]; then
  while read -r id; do
    body=$(r XRANGE "$STREAM" "$id" "$id" 2>/dev/null || true)
    case "$body" in *"$PATTERN"*) printf '%s\n' "$id" >>/tmp/purge-mdm-pending-hit.txt ;; esac
  done </tmp/purge-mdm-pending-ids.txt
fi
PEND_N=$(wc -l </tmp/purge-mdm-pending-hit.txt | tr -d ' ')
echo "3) pending 命中 ${PATTERN}: ${PEND_N} / 共 $(wc -l </tmp/purge-mdm-pending-ids.txt | tr -d ' ')"
if [ "$APPLY" = 1 ] && [ "$PEND_N" -gt 0 ]; then
  xargs -n 50 "$REDIS_CLI" -h "$REDIS_HOST" -p "$REDIS_PORT" XACK "$STREAM" "$GROUP" </tmp/purge-mdm-pending-hit.txt >/dev/null
  echo "   已 ACK；剩余 pending: $(r XPENDING "$STREAM" "$GROUP" - + 2000 2>/dev/null | awk 'NR%4==1' | wc -l | tr -d ' ')"
fi

echo "== 完成。后续观察 5 分钟内 server 日志中 '本地 ref 同步失败' 是否停止增长。"
if [ "$APPLY" = 0 ]; then echo "   （dry-run，未写入；确认后加 --apply）"; fi
