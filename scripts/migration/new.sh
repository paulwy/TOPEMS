#!/usr/bin/env bash
# 迁移版本号分配器：取「磁盘最大值 + 当前时间」的较大者并原子占位，避免手排时间戳撞车。
#
# 用法：bash scripts/migration/new.sh <slug>
#   slug 用下划线，例：nav_menu_rows_backfill
# 产物：database/migrations/<14 位版本>_<slug>.sql，带最小头部注释，内容自行补。
#
# 为什么需要它：版本号是全局单例资源，多人并行按「现在时间」手排几乎必然撞车
# （2026-12-09 的菜单回填就与 #1124 的 employee 迁移撞在 20261209230000）。
set -euo pipefail

slug="${1:-}"
if [[ -z "$slug" || "$slug" == "-h" || "$slug" == "--help" ]]; then
  echo "用法：bash scripts/migration/new.sh <slug>（例：nav_menu_rows_backfill）" >&2
  exit 2
fi
if [[ ! "$slug" =~ ^[a-z0-9_]+$ ]]; then
  echo "slug 只允许小写字母/数字/下划线：$slug" >&2
  exit 2
fi

root="$(git rev-parse --show-toplevel)"
dir="$root/database/migrations"

max=""
for f in "$dir"/*.sql; do
  b="${f##*/}"
  [[ "$b" =~ ^([0-9]{14})_ ]] || continue
  v="${BASH_REMATCH[1]}"
  if [[ -z "$max" || "$v" > "$max" ]]; then max="$v"; fi
done
max=${max:-20250101000000}
now="$(date +%Y%m%d%H%M%S)"
cand=$(( 10#$now > 10#$max ? 10#$now : 10#$max + 1 ))
while compgen -G "$dir/$(printf '%014d' "$cand")_*.sql" >/dev/null; do
  cand=$(( cand + 1 ))
done
version="$(printf '%014d' "$cand")"
file="$dir/${version}_${slug}.sql"

{
  echo "-- ${slug}：一句话说明本迁移做什么"
  echo "--"
  echo "-- 背景：门禁/缺陷出处（带脚本名或 issue 号）"
  echo "-- 幂等：靠 IF NOT EXISTS / DROP ... IF EXISTS / NOT EXISTS 判重，可安全重放"
} > "$file"

echo "$file"
echo "下一步：补齐 SQL → bash scripts/migration/validate.sh --check → 台账补 effect/destructive_scan → regen-assets.sh --write"
