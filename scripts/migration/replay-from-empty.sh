#!/usr/bin/env bash
# =============================================================================
# 空库重放诊断：把 database/migrations/*.sql 按版本序灌进一个全新库，逐条记录失败。
#
# 用途：回答「迁移链能不能从零建库」。**这不是受支持的新建库路径**——新建库走
# scripts/migration/rebuild-from-baseline.sh（基线恢复 + 前向应用），见
# database/migrations/README.md「新建库路径」。
#
# 为什么这么写：
#   - 每个迁移用 psql -1 包在**单个事务**里，与 sqlx 执行语义一致。裸跑会让
#     `SET LOCAL app.rls_system` 不生效，断言类迁移直接中止（实测裸跑 62 红、
#     事务化 55 红，多出来的 7 条全是这个原因）。
#   - 仓库内没有 `-- no-transaction` 标记的迁移，所以不需要例外分支。
#   - 失败不中断，全量跑完再汇总，便于一次性看清链断在哪。
#
# 已知基线：scripts/migration/replay-known-fails.txt（2026-12-12 实测 55 条）。
#   --gate 时与基线比对：出现**新增**失败 → 非 0（说明改动让链更脆）；
#   出现**已修复**的也提示（该更新基线了）。
#
# 用法：
#   bash scripts/migration/replay-from-empty.sh --db topems_replay_check
#   bash scripts/migration/replay-from-empty.sh --db topems_replay_check --gate
#   bash scripts/migration/replay-from-empty.sh --db topems_replay_check --gate --write-known
#
# 退出码：0 通过 / 与基线一致；1 有新增失败；2 环境或参数错误。
# =============================================================================
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DB="topems_replay_check"
GATE=0
WRITE_KNOWN=0
KNOWN="$ROOT/scripts/migration/replay-known-fails.txt"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --db) DB="$2"; shift 2 ;;
    --gate) GATE=1; shift ;;
    --write-known) WRITE_KNOWN=1; shift ;;
    --known-fails) KNOWN="$2"; shift 2 ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

# 只在 scratch 库上跑，名字必须自证是临时的（同 rebuild-from-baseline.sh 口径）
[[ "$DB" =~ (replay|scratch|tmp|test|verify) ]] || {
  echo "拒绝：目标库名需含 replay/scratch/tmp/test/verify（本脚本会 DROP 该库）" >&2
  exit 2
}

LOG="$(mktemp -t replay-XXXXXX.log)"
mapfile -d '' -t FILES < <(find "$ROOT/database/migrations" -maxdepth 1 -name '*.sql' -print0 | sort -z)
[[ ${#FILES[@]} -gt 0 ]] || { echo "找不到迁移文件" >&2; exit 2; }

psql -d postgres -q -c "DROP DATABASE IF EXISTS $DB" || exit 2
psql -d postgres -q -c "CREATE DATABASE $DB" || exit 2

total=0 ok=0 fail=0
for f in "${FILES[@]}"; do
  total=$((total+1))
  if err=$(psql -d "$DB" -v ON_ERROR_STOP=1 -q -1 -f "$f" 2>&1); then
    ok=$((ok+1))
  else
    fail=$((fail+1))
    first=$(printf '%s\n' "$err" | grep -E 'ERROR|错误' | head -1 | sed -E 's/^psql:[^:]+:[0-9]+: *//')
    printf '%s|%s\n' "$(basename "$f")" "$first" >> "$LOG"
  fi
done

echo "重放完成：$total 个迁移，通过 ${ok}，失败 ${fail}（库 ${DB}，日志 ${LOG}）"
if [[ $fail -gt 0 ]]; then
  echo "失败形态 Top："
  cut -d'|' -f2- "$LOG" | sed -E 's/"[^"]+"/"X"/g; s/[0-9]+/N/g' | sort | uniq -c | sort -rn | head -5
fi

if [[ $WRITE_KNOWN -eq 1 ]]; then
  cut -d'|' -f1 "$LOG" | sort > "$KNOWN"
  echo "已写入已知基线：${KNOWN}（${fail} 条）"
  exit 0
fi

[[ $GATE -eq 1 ]] || exit 0

[[ -f "$KNOWN" ]] || { echo "缺少已知基线文件 ${KNOWN}（先用 --write-known 生成）" >&2; exit 2; }
cur=$(mktemp); cut -d'|' -f1 "$LOG" | sort > "$cur"
new=$(comm -23 "$cur" <(sort "$KNOWN"))
fixed=$(comm -13 "$cur" <(sort "$KNOWN"))
rm -f "$cur"

if [[ -n "$new" ]]; then
  echo "❌ 新增重放失败 $(printf '%s\n' "$new" | grep -c .) 条（基线之外）："
  printf '%s\n' "$new" | sed 's/^/  + /'
  echo "  这意味着改动让迁移链更不可重放。修法：查这几条的前置断言，或显式更新基线并说明理由。"
fi
if [[ -n "$fixed" ]]; then
  echo "✅ 有 $(printf '%s\n' "$fixed" | grep -c .) 条基线内的失败已消失（该更新基线）："
  printf '%s\n' "$fixed" | sed 's/^/  - /'
fi
[[ -z "$new" ]] && [[ -z "$fixed" ]] && echo "✅ 与基线一致（$fail 条已知失败，未新增）"
[[ -z "$new" ]] || exit 1