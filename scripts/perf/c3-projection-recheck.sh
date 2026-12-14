#!/usr/bin/env bash
# C3 权限投影运行时采样器（只读）
#
# 背景：8e0e6a606 把 IAM 权限投影的 5 处三表 join 改写为 `p.id = ANY(子查询)`，
# 该语句在 pg_stat_statements 里的 calls / mean_ms / max_ms / total_ms 是这条改写
# 唯一的线上收益度量。读数落到 docs/performance/iam-permission-projection-runtime.md。
#
# 与旧版（已丢失、从未入库）的差别：
#   1) 入库并由 install-c3-recheck.sh 安装到 $HOME/topems-runtime/perf/（不在 git 克隆目录内，
#      不会被 `git clean -xfd` 扫掉）；
#   2) 只在计数器真正变化时追加一行（旧版每 15 分钟无条件追加快照，168 个采样点里大量重复）；
#   3) 日志自截断，不会无限增长；
#   4) 会话级 default_transaction_read_only=on，且不碰 pg_stat_statements_reset。
#
# 用法：
#   c3-projection-recheck.sh            采样一次；有变化才追加日志
#   c3-projection-recheck.sh --check    打印安装状态、日志行数、最后一行与当前库内读数（不写日志）
#   c3-projection-recheck.sh --print    只打印当前库内读数一行（不写日志）
#
# 输出行格式（6 列，前 5 列与旧版一致，第 6 列为 queryid）：
#   <采集时间 Asia/Shanghai ISO8601>|<calls>|<mean_ms>|<max_ms>|<total_ms>|<queryid>
#
# 环境变量：C3_LOG / C3_DB / C3_PSQL / C3_LOG_MAX_LINES / C3_LOCK
set -euo pipefail

SELF_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOG="${C3_LOG:-$SELF_DIR/c3-projection-recheck.log}"
DB="${C3_DB:-topems_prod}"
MAX_LINES="${C3_LOG_MAX_LINES:-500}"
LOCK="${C3_LOCK:-/tmp/com.topems.c3-projection-recheck.lock}"

if [[ -n "${C3_PSQL:-}" ]]; then
  PSQL="$C3_PSQL"
elif [[ -x /opt/homebrew/bin/psql ]]; then
  PSQL=/opt/homebrew/bin/psql
else
  PSQL="$(command -v psql || true)"
fi
if [[ -z "$PSQL" || ! -x "$PSQL" ]]; then
  echo "找不到 psql（可用 C3_PSQL 指定）" >&2
  exit 69
fi

# 匹配规则按语句开头的规范化文本，而不是 queryid：queryid 会随语句文本/统计代次变化，
# 而开头签名稳定。**这个 LIKE 前缀是唯一定位手段——前缀一变（例如 SELECT 列表改了、
# AS permissions 换了别名），采集就静默断流，日志不再增长但 launchd 仍然显示 exit 0**，
# 所以改动投影 SQL 时必须同步改这里，并跑一次 --check 确认还能命中。
# 不能用更宽的 "含 core_permissions + array_agg + p.id = ANY"：会话用户信息查询也内嵌了
# 同一条投影子查询，会把那条 159 次 / 11.63ms 的语句误采成投影本身。
# 要采的是独立的投影语句：SELECT COALESCE(ARRAY_AGG(DISTINCT p.code), $n) AS permissions
# FROM public.core_permissions p WHERE p.id = ANY (...)。
read_stats() {
  PGOPTIONS='-c default_transaction_read_only=on' "$PSQL" -X -A -t -F '|' -d "$DB" -v ON_ERROR_STOP=1 <<'SQL'
SELECT to_char(now() AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD"T"HH24:MI:SS'),
       calls,
       round((total_exec_time / NULLIF(calls, 0))::numeric, 2),
       round(max_exec_time::numeric, 2),
       round(total_exec_time::numeric, 1),
       queryid
FROM pg_stat_statements
WHERE lower(regexp_replace(ltrim(query), '\s+', ' ', 'g'))
      LIKE 'select coalesce(array_agg(distinct p.code)%'
ORDER BY calls DESC, queryid
LIMIT 1;
SQL
}

log_lines() {
  [[ -f "$LOG" ]] && wc -l < "$LOG" | tr -d ' ' || echo 0
}

last_line() {
  [[ -f "$LOG" ]] && tail -n 1 "$LOG" || true
}

rotate_log() {
  local n
  n="$(log_lines)"
  if (( n > MAX_LINES )); then
    tail -n "$MAX_LINES" "$LOG" > "$LOG.tmp.$$"
    mv "$LOG.tmp.$$" "$LOG"
  fi
}

acquire_lock() {
  local tries=0
  while ! mkdir "$LOCK" 2>/dev/null; do
    tries=$((tries + 1))
    if (( tries > 30 )); then
      echo "另一实例持锁超过 30s，跳过本次采样（锁目录 ${LOCK}）" >&2
      exit 0
    fi
    sleep 1
  done
  trap 'rmdir "$LOCK" 2>/dev/null || true' EXIT
}

case "${1:-}" in
  --print)
    read_stats
    exit 0
    ;;
  --check)
    echo "脚本: $SELF_DIR/$(basename "${BASH_SOURCE[0]}")"
    echo "psql: $PSQL   库: $DB   日志: ${LOG}（$(log_lines) 行）"
    printf '最后一行: %s\n' "$(last_line)"
    echo "当前库内:"
    row_now="$(read_stats)"
    if [[ -z "$row_now" ]]; then
      echo "  （无该语句：自上次 pg_stat_statements 重置以来未执行过投影查询）"
    else
      echo "  $row_now"
    fi
    exit 0
    ;;
  "")
    ;;
  *)
    echo "未知参数: ${1}（可用：--check / --print）" >&2
    exit 64
    ;;
esac

acquire_lock

row="$(read_stats)"
if [[ -z "$row" ]]; then
  # 该语句自上次统计重置以来从未执行：与旧版语义一致，不追加任何行。
  exit 0
fi

IFS='|' read -r _ts _calls _mean _max _total _qid _extra <<<"$row"
prev="$(last_line)"
if [[ -n "$prev" ]]; then
  prev_calls="$(cut -d'|' -f2 <<<"$prev")"
  prev_total="$(cut -d'|' -f5 <<<"$prev")"
  if [[ "$prev_calls" == "$_calls" && "$prev_total" == "$_total" ]]; then
    # calls 与 total 均未变化 → 该窗口没有新执行，日志只记“变化”，不记定时心跳。
    exit 0
  fi
fi

mkdir -p "$(dirname "$LOG")"
printf '%s\n' "$row" >> "$LOG"
rotate_log
