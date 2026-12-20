#!/usr/bin/env bash
# 数据层硬化：把 2026-12-15 生成的 DDL 落成三笔正式迁移，并刷新派生资产。
# 用法：bash database/hardening/2026-12-15/apply.sh
#
# 只做「写入仓库 + 校验」，不连生产库、不执行 DDL。执行 DDL 走：
#   sqlx migrate run（先 dev，再生产窗口）
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
kit="database/hardening/2026-12-15"
[ -f "$kit/10_tx.sql" ] || { echo "缺少 $kit/10_tx.sql，先跑 psql -f $kit/gen.sql" >&2; exit 1; }

land() { # land <slug> <source> <banner>
  local slug="$1" src="$2" banner="$3"
  local file; file="$(bash scripts/migration/new.sh "$slug" | head -n1)"
  {
    echo "$banner"
    echo "-- 生成来源：${kit}/${src}（勿手改，改生成器后重跑）"
    echo "-- 幂等：IF NOT EXISTS / DROP ... IF EXISTS / VALIDATE 幂等，可安全重放"
    echo
    cat "${kit}/${src}"
  } > "$file"
  echo "已写入 ${file}"
}

land data_layer_hardening_tx  "10_tx.sql"          "-- 数据层硬化（事务段）：updated_at 触发器 / CHECK VALIDATE / 金额 numeric(18,4) / tenant_id 默认值清零 / 审计表租户策略"
land data_layer_hardening_idx "20_concurrent.sql"  "-- no-transaction
-- 数据层硬化（索引段）：tenant 首列索引 / 审计复合索引 / lower() 唯一 / 清理重复索引"
land scm_demo_purge_unconditional "30_purge_demo.sql" "-- SCM 演示数据清退（无环境嗅探，按固定指纹）"
land dict_provisioning_fn "40_dict_provisioning.sql" "-- 字典开通：fn_seed_tenant_dicts(tenant) 从平台模板复制；存量租户补数"
land status_check_literals "50_status_literals.sql" "-- 状态 CHECK 由 string_to_array 改为 ARRAY 字面量（口径与 TS 注册表对齐）"

echo
echo "== 台账 =="
bash scripts/migration/validate.sh --check || {
  echo "↑ 红灯是预期：请在 database/migration_manifest.yaml 为以上 5 个版本补条目（effect / destructive_scan / why_deferred），" >&2
  echo "  补完重跑 bash scripts/migration/validate.sh --check" >&2
}

echo
echo "== 派生资产 =="
bash scripts/ci/regen-assets.sh --write
bash scripts/ci/regen-derived.sh

echo
echo "完成。下一步："
echo "  sqlx migrate run            # dev 库"
echo "  bash scripts/dev/preflight.sh --rust --web"
echo "  python3 scripts/ci/run-gate-board.py --skip-heavy"
