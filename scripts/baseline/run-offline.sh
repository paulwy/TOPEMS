#!/usr/bin/env bash
# 离线基线批一：仓库自带的 15 项审计脚本（全部只读，不连库）。连库的 4 项见 run-db-gates.sh。
# 用法：bash scripts/baseline/run-offline.sh
# 环境变量：
#   TOPEMS_BASELINE_OUT     输出目录（默认 $HOME/.cache/topems-baseline）
#   TOPEMS_BASELINE_ONLY    只跑名字包含该串的项，如 TOPEMS_BASELINE_ONLY=03-
#   TOPEMS_BASELINE_TIMEOUT 单项超时秒数（默认 300）
set -u
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

baseline_init offline

baseline_run offline-01-status-enums       node scripts/check-status-enums.mjs --gate
baseline_run offline-02-status-registry    node scripts/gen-status-registry.mjs --check
baseline_run offline-03-time-binding       node scripts/check-time-binding.mjs --gate
baseline_run offline-05-status-vocab       node scripts/audit-status-vocabulary.mjs --gate
baseline_run offline-06-auth-cookie        node scripts/check-auth-cookie-hardening.mjs --gate
baseline_run offline-07-public-writes      node scripts/audit-public-write-routes.mjs
baseline_run offline-08-portal-coverage    node scripts/audit-portal-frontend-coverage.mjs --gate
baseline_run offline-09-status-evidence   python3 scripts/audit-status-evidence.py --check
baseline_run offline-10-status-liveness   python3 scripts/audit-status-liveness.py --check
baseline_run offline-12-api-domain         node scripts/check-api-domain-uniqueness.mjs --explain
baseline_run offline-13-inventory          node scripts/generate-inventory.mjs --check
baseline_run offline-14-migrations         node scripts/check-migrations.mjs
baseline_run offline-15-migration-names    node scripts/check-migration-names.mjs
baseline_run offline-16-design-tokens      node scripts/check-design-tokens.mjs
baseline_run offline-17-config-consistency python3 scripts/dev/check-config-consistency.py
# 基线锚点是否仍然可信：账本里有没有「快照之后才应用、版本号却更小」的迁移。
# 这一项现在是红的（26 条，详见 check-anchor-integrity.py 头部），重新生成基线快照后会转绿。
# 故意不豁免：锚点失真会让所有重建环境静默缺结构，属于必须暴露的基线缺陷。
baseline_run offline-18-anchor-integrity  python3 scripts/baseline/check-anchor-integrity.py

baseline_finish
