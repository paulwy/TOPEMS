#!/usr/bin/env bash
# prune-stale-redis-consumers.sh — 清理 Redis Streams 里遗留的「一次性消费者」
#
# 背景（2026-11-29）：
#   旧二进制给每个消费者名拼了随机 UUID（如 mobile-consumer-<uuid>），每次重启都
#   新建一个 consumer，永不过期。生产 77 条事件流累计 16479 个僵尸消费者，
#   XAUTOCLAIM 每轮扫描这些空 PEL，日志刷出 1759 条「XAUTOCLAIM 失败 - ... timed out」。
#   现行代码已改为稳定消费者名（{service}-consumer），僵尸只来自历史进程。
#
# 安全边界：
#   只删除「名字以 UUID 结尾」且「pending == 0」的消费者——没有未确认消息，
#   XGROUP DELCONSUMER 不会丢事件。pending > 0 的一律保留并打印出来人工确认。
#
# 用法：
#   bash scripts/dev/prune-stale-redis-consumers.sh            # 预演（只打印）
#   bash scripts/dev/prune-stale-redis-consumers.sh --yes      # 执行删除
#   REDIS_URL=redis://:pass@host:6379 bash ... --yes
#
# 依赖：redis-cli、python3（仅用于生成 RESP 批量管道）。
set -euo pipefail

APPLY=0
[ "${1:-}" = "--yes" ] && APPLY=1

: "${REDIS_URL:=redis://localhost:6379}"
# 只有 URL 里带口令时才设置 REDISCLI_AUTH（空值导出会让 redis-cli 对无口令实例发 AUTH 而报错）
REDIS_PASS="$(printf '%s' "$REDIS_URL" | sed -nE 's#^redis://[^:/]*:([^@]*)@.*#\1#p')"
[ -n "$REDIS_PASS" ] && export REDISCLI_AUTH="$REDIS_PASS"
HOSTPORT="$(printf '%s' "$REDIS_URL" | sed -nE 's#^redis://([^@]*@)?([^/]*).*#\2#p')"
HOST="${HOSTPORT%%:*}"
PORT="${HOSTPORT##*:}"
[ "$PORT" = "$HOSTPORT" ] && PORT=6379

CLI=(redis-cli -h "$HOST" -p "$PORT")

tmp="$(mktemp)"
trap 'rm -f "$tmp" "$tmp.resp"' EXIT

# 兼容 macOS bash 3.2：不用 mapfile/readarray
STREAMS="$("${CLI[@]}" --scan --pattern "topems:stream:*" | grep -v ':test:' | sort)"
stream_count=$(printf '%s\n' "$STREAMS" | grep -c . || true)
printf '%s\n' "$STREAMS" | while IFS= read -r s; do
  [ -n "$s" ] || continue
  "${CLI[@]}" XINFO GROUPS "$s" 2>/dev/null | awk 'NR%2==1{f=$0} NR%2==0 && f=="name"{print $0}' | while IFS= read -r g; do
    [ -n "$g" ] || continue
    "${CLI[@]}" XINFO CONSUMERS "$s" "$g" 2>/dev/null \
      | awk 'NR%2==1{f=$0} NR%2==0{if(f=="name")n=$0; if(f=="pending")p=$0; if(f=="idle")print n"\t"p"\t"$0}' \
      | while IFS=$'\t' read -r name pending idle; do
          # 近 10 分钟仍活跃的消费者不动（可能是正在跑的旧进程，删了会丢未 ACK 消息）
          [ "${idle:-999999}" -lt 600 ] 2>/dev/null && continue
          case "$name" in
            *-????????-????-????-????-????????????)
              if [ "$pending" = "0" ]; then
                printf '%s\t%s\t%s\n' "$s" "$g" "$name"
              else
                printf 'KEEP(pending=%s)\t%s\t%s\t%s\n' "$pending" "$s" "$g" "$name" >&2
              fi
              ;;
          esac
        done
  done
done > "$tmp"

count=$(grep -c . "$tmp" || true)
echo "扫描事件流：${stream_count:-0} 条，可清理僵尸消费者：${count:-0} 个"
[ "${count:-0}" -eq 0 ] && { echo "无需清理"; exit 0; }

head -5 "$tmp" | awk -F'\t' '{printf "  - %s [%s] %s\n", $1, $2, $3}'
[ "$count" -gt 5 ] && echo "  ... 其余 $((count - 5)) 个略"

if [ "$APPLY" -ne 1 ]; then
  echo "预演模式：加 --yes 执行删除"
  exit 0
fi

python3 - "$tmp" > "$tmp.resp" <<'PY'
import sys
out = []
for line in open(sys.argv[1]):
    parts = line.rstrip("\n").split("\t")
    if len(parts) != 3:
        continue
    s, g, c = (p.encode() for p in parts)
    args = [b"XGROUP", b"DELCONSUMER", s, g, c]
    out.append(b"*%d\r\n" % len(args) + b"".join(b"$%d\r\n%s\r\n" % (len(a), a) for a in args))
sys.stdout.buffer.write(b"".join(out))
PY

"${CLI[@]}" --pipe < "$tmp.resp" | tail -2
echo "清理完成"
