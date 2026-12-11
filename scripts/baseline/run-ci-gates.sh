#!/usr/bin/env bash
# 离线基线批二：CI 门禁（scripts/ci/）的本地复现，29 项，全部只读。
# 用法：bash scripts/baseline/run-ci-gates.sh
# 提示：批一里的 04-shadow-copies 与 11-perm-usage 需要数据库，单独走 run-db-gates.sh。
set -u
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

baseline_init ci-gates

baseline_run ci-01-test-ignore         node scripts/ci/check-test-ignore-reason.mjs
baseline_run ci-02-form-values         node scripts/ci/check-translated-form-values.mjs
baseline_run ci-03-schema-values       node scripts/ci/check-schema-translated-values.mjs
baseline_run ci-04-schema-prefix       node scripts/ci/check-schema-prefix.mjs
baseline_run ci-05-search-path         node scripts/ci/check-search-path.mjs
baseline_run ci-06-search-path-env     node scripts/ci/check-search-path-env.mjs
baseline_run ci-07-pool-acquire        node scripts/ci/check-pool-acquire.mjs
baseline_run ci-08-request-txn         node scripts/ci/check-request-txn.mjs
baseline_run ci-09-scope-api           node scripts/ci/check-scope-api.mjs
baseline_run ci-10-runtime-ddl         node scripts/ci/check-runtime-ddl.mjs
baseline_run ci-11-module-write-parity node scripts/ci/check-module-write-parity.mjs
baseline_run ci-12-tenant-middleware   node scripts/ci/check-real-module-tenant-middleware.mjs
baseline_run ci-13-tenant-write-src    node scripts/ci/check-tenant-write-sources.cjs --strict
baseline_run ci-14-pool-direct         python3 scripts/ci/check-pool-direct-system-scope.py
baseline_run ci-15-repo-tenant-bind    node scripts/ci/check-repo-tenant-nil-bind.cjs
baseline_run ci-16-ledger-staleness    node scripts/ci/check-ledger-staleness.mjs
baseline_run ci-17-prod-migration      node scripts/ci/check-prod-migration-entry.mjs
baseline_run ci-18-hardcoded-pw        node scripts/ci/check-hardcoded-passwords.mjs
baseline_run ci-19-workspace-registry  python3 scripts/check-workspace-registry.py --check
baseline_run ci-20-config-sources      node scripts/ci/check-config-sources.cjs --check
baseline_run ci-21-manifest            bash scripts/migration/gen-manifest.sh --check
baseline_run ci-22-openapi-security    python3 scripts/ci/check-openapi-security-ratchet.py --check
baseline_run ci-23-nullable-mapping    node scripts/ci/check-nullable-mapping.mjs --gate
baseline_run ci-24-seed-quality        node scripts/ci/check-seed-quality.mjs
baseline_run ci-25-swagger-vendor      bash scripts/ci/check-swagger-ui-vendor.sh
baseline_run ci-26-rust-audit          python3 scripts/ci/check-rust-audit-invariants.py
baseline_run ci-27-date-type           python3 scripts/date-type-audit.py
baseline_run ci-28-schema-defense      python3 scripts/check-schema-defense-drift.py
baseline_run ci-29-empty-handlers      node scripts/ci/check-empty-handlers.mjs --gate

baseline_finish
