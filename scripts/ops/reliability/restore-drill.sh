#!/bin/bash
# =====================================================================
# restore-drill.sh — 季度恢复演练（把最新 dump 恢复到临时库并核对）
# =====================================================================
# 用法：./restore-drill.sh [dump文件] --yes
# 流程：createdb 临时库 → pg_restore → 核对迁移数/核心表 → dropdb
# 注意：只在低峰执行；临时库名 topems_restore_drill，不触碰 topems_prod
# =====================================================================
set -euo pipefail
export PATH="/opt/homebrew/bin:/opt/homebrew/opt/postgresql@18/bin:/usr/bin:/bin"
BASE="/Users/xingzhai/TOPEMS"
DUMP="${1:-$(ls -t "$BASE"/backups/topems_prod-*.dump 2>/dev/null | head -1)}"
CONFIRM="${2:-}"
[ -f "$DUMP" ] || { echo "找不到 dump"; exit 2; }
[ "$CONFIRM" = "--yes" ] || { echo "将创建临时库 topems_restore_drill 并恢复 $(basename "$DUMP")；确认请加 --yes"; exit 2; }

DB="topems_restore_drill"
OUT="$BASE/ops/logs/restore-drill-$(date +%Y%m%d-%H%M%S).log"
mkdir -p "$BASE/ops/logs"
{
  echo "dump=$DUMP size=$(du -h "$DUMP" | cut -f1) start=$(date -Iseconds)"
  dropdb --if-exists "$DB" 2>/dev/null || true
  createdb "$DB"
  pg_restore -d "$DB" --no-owner --exit-on-error "$DUMP"
  echo "迁移数: $(psql -d "$DB" -tAc 'select count(*) from _sqlx_migrations')"
  echo "表数:   $(psql -d "$DB" -tAc "select count(*) from information_schema.tables where table_schema not in ('pg_catalog','information_schema')")"
  echo "用户数: $(psql -d "$DB" -tAc 'select count(*) from public_core_users' 2>/dev/null || echo n/a)"
  echo "结束: $(date -Iseconds)"
} 2>&1 | tee "$OUT"
dropdb "$DB"
echo "OK：演练完成，临时库已删除，日志 $OUT"
