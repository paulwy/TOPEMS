# CI 门禁索引（由 lefthook.yml 生成，勿手改）

本文件是 [`lefthook.yml`](../../lefthook.yml) 的机械投影，按 hook + tag 分组，
用于按域定位门禁脚本。条数以生成时 `lefthook.yml` 实数为准，不要在别处写死。

重新生成：`python3 scripts/ci/gen-gate-index.py`
漂移校验：`python3 scripts/ci/gen-gate-index.py --check`（Derived Assets Drift 工作流每周巡检）。

标记：⛁ 表示需要数据库 DSN（`TOPEMS_AUDIT_DSN` 或 `.env` 里的 `DATABASE_URL`）。

## pre-commit（100 条）

### api boundary frontend（1 条）

- `api-boundary-gate` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/.*\.(ts|tsx)$|^svc/.*\.rs$' || true)`

### api permission db（1 条）

- `perm-codegen` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(database/migrations/.*\.sql|apps/web/src/config/permissions\.ts|scripts/ci/gen-permissions\.mjs)$' || true)`

### api rust（1 条）

- `api-gate` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`

### backend database（1 条）

- `time-binding` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`

### boundary rust（2 条）

- `boundary-gate` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$' || true)`
- `boundary-gate-py` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$|^scripts/schema_boundary.*\.json$' || true)`

### ci allowlist（1 条）

- `allowlist-integrity` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^scripts/ci/.*\.json$|^scripts/ci/check-allowlist-integrity\.mjs$' || true)`

### ci config（1 条）

- `node-version-pinned` — `python3 scripts/ci/check-node-version-pin.py`

### ci format（1 条）

- `eol-normalized` — `node scripts/ci/check-eol.mjs --staged`

### ci gates（1 条）

- `nonblocking-aggregation` — `node scripts/ci/check-nonblocking-aggregation.mjs`

### ci rust（1 条）

- `cargo-pkg-names` — `python3 scripts/ci/check-cargo-pkg-names.py`

### config deploy（1 条）

- `prod-config` — `node scripts/ci/check-prod-config.mjs`

### config network（1 条）

- `git-mirror-env` — `python3 scripts/ci/check-no-git-mirror-env.py --changed-only`

### config ports（1 条）

- `ports-consistency` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(config/ports.env|config/services.yaml|Cargo.toml|apps/web/src/config/ports.ts|apps/web/vite.config.ts|apps/web/nginx.conf|scripts/ci/check-config-sour`

### contract api openapi（3 条）

- `openapi-gate` — `STAGED=$(bash scripts/ci/diff-base.sh | grep -E           '^svc/.*/src/(openapi|routes)\.rs$|^svc/.*/src/(main|embedded)\.rs$|^svc/.*/src/bin/.*\.rs$|^svc/.*/src/(modules/)?mod\.rs$|^svc/.*/src/.*/mod\.rs$|^docs/api/open`
- `openapi-request-body` — `node scripts/ci/check-openapi-request-body.mjs`
- `route-annotation-gate` — `if [ ! -x target/release/route-graph ] && [ ! -x target/debug/route-graph ]; then`

### contract backend（1 条）

- `contract-gate` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(rs|ts|tsx)$' || true)`

### crm contract（1 条）

- `crm-contract` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(rs|ts|tsx)$' || true)`

### database（5 条）

- `sql-insert-param-order` — `python3 scripts/ci/check-sql-insert-param-order.py --changed-only`
  - 判据差异：pre-commit 走 `--changed-only`：只扫暂存区 `.rs`、不校验「基线只减不增」、不报 stale；CI 恒传 `--baseline-ref origin/<base>`：全仓口径 + 基线只减不增硬校验（ref 读不到即硬失败）
- `bare-user-table` — `python3 scripts/ci/check-bare-user-table.py --changed-only`
- `iam-legacy-rbac` — `python3 scripts/ci/check-iam-legacy-rbac.py --changed-only`
- `migration-deletion` — `python3 scripts/ci/check-migration-deletion.py --changed-only`
- `manifest-yaml` — `CHANGED=$(git diff --cached --name-only --diff-filter=ACM | grep -F 'database/migration_manifest.yaml' || true)`

### database deploy（1 条）

- `prod-migration-entry` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^scripts/.*\.(sh|mjs|py)$|^\.github/workflows/' || true)`

### database frontend menu（1 条）

- `menu-consistency` — `STAGED=$(bash scripts/ci/diff-base.sh | grep -E '^(apps/web/src/module-configs/|database/migrations/.*menu.*\.sql|database/init/)' || true)`

### database frontend status（1 条）

- `status-codegen` — `node scripts/ci/gen-finance-status.mjs --check`

### database migrations（6 条）

- `duplicate-upstream` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^database/(migrations/.*\.sql|rollback/.*\.sql|checksums\.txt|migration_manifest\.yaml)$|^scripts/migration/' || true)`
- `manifest-drift-precommit` — `if bash scripts/migration/gen-manifest.sh --check; then exit 0; fi`
- `migration-validate` — `set -e`
- `migration-prod-guard` — `set -e`
- `migration-state` — `python3 scripts/audit_migration_state.py --gate`
- `baseline-integrity` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^database/(migrations|baseline)/|^scripts/ci/check-baseline-integrity\.mjs$' || true)`

### database migrations menu（1 条）

- `core-menu-tenant` — `node scripts/ci/check-core-menu-tenant.mjs --gate`

### database rls security（1 条）

- `rls-permissions` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^scripts/db/|^database/migrations/' || true)`

### database rls tenant（2 条）

- `tenant-write-sources` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(svc|lib|scripts)/.*\.(rs|sql)$' || true)`
- `tenant-context` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`

### database rust connection（1 条）

- `pool-acquire` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`

### database rust errors（1 条）

- `silent-fallback` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$|^scripts/ci/check-silent-fallback\.mjs$|^scripts/ci/silent-fallback-baseline\.json$' || true)`

### database rust schema（3 条）

- `schema-prefix` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`
- `runtime-ddl` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$|^scripts/ci/check-runtime-ddl\.mjs$|^scripts/ci/runtime-ddl-baseline\.json$' || true)`
- `search-path` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^scripts/ci/check-search-path\.mjs$|^scripts/ci/search-path-baseline\.json$' || true)`

### database rust sql（1 条）

- `soft-delete-precedence` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$' || true)`

### database rust transaction（2 条）

- `request-txn` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^scripts/ci/check-request-txn\.mjs$|^scripts/ci/request-txn-baseline\.json$' || true)`
- `scope-api` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$|^scripts/ci/check-scope-api\.mjs$|^scripts/ci/scope-api-baseline\.json$' || true)`

### database schema（1 条）

- `schema-defense-drift` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*/schema_defense[^/]*\.rs$|^svc/.*/db/schema\.rs$|^svc/.*/models/(mod|schema_defense)\.rs$|^database/migrations/' || true)`

### database schema org（1 条）

- `org-field` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^database/migrations/.*\.sql$|^scripts/ci/check-org-field\.mjs$|^scripts/ci/org-field-baseline\.json$' || true)`

### database security config（1 条）

- `no-prod-dsn-defaults` — `bash scripts/ci/check-no-prod-dsn-defaults.sh`

### database seed（1 条）

- `seed-quality` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^database/(seeds|migrations)/.*\.sql$' || true)`

### database status（2 条）

- `status-catalog` — `node scripts/ci/dump-status-checks.mjs --check --changed-only`
- `status-queue` — `node scripts/ci/status-db-check-queue.mjs --check`

### database status rust（1 条）

- `status-enum-contract` — `node scripts/ci/check-status-enum-contract.mjs`

### docs（4 条）

- `gate-defect-entries` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^docs/database/known-gate-defects' || true)`
- `docs-index` — `STAGED=$(git diff --cached --name-only --diff-filter=ACMD | grep -E '^docs/.*\.md$|^scripts/generate-docs-index\.mjs$' || true)`
- `docs-path` — `STAGED=$(git diff --cached --name-only --diff-filter=ACMD | grep -E '\.(md|ts|tsx|mjs|ya?ml|json|sh)$' || true)`
- `todo-size` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(TODO\.md|scripts/split-todo-evidence\.py)$' || true)`

### docs architecture（1 条）

- `inventory` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(svc/[^/]+/Cargo\.toml|apps/web/src/module-configs/|docs/architecture/inventory\.md|README\.md|docs/README\.md|scripts/generate-inventory\.mjs)' || tru`

### files size（1 条）

- `large-files` — `bash scripts/ci/check-large-files.sh`

### frontend（1 条）

- `ui-placeholder-prompts` — `node scripts/ci/check-ui-placeholder-prompts.mjs`

### frontend a11y（1 条）

- `a11y-changed` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/(pages|components)/.*\.tsx$' || true)`

### frontend api（1 条）

- `duplicate-api-endpoints` — `node scripts/ci/check-duplicate-api-endpoints.mjs`

### frontend architecture（3 条）

- `module-tier` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/(module-configs/|routes/|config/moduleTiers\.ts)' || true)`
- `api-domain` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/(api/|config/(runtime|types)\.ts)' || true)`
- `module-service-map` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(apps/web/src/(api|module-configs|components|config/runtime\.ts)|config/(services\.yaml|module-service-map\.yaml)|scripts/(schema_boundary\.json|genera`

### frontend database（1 条）

- `status-enum` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(docs/database/status-check-catalog\.json|scripts/ci/status-set-classification\.json|packages/shared-types/src/(status-vocabulary|status-registry\.gene`

### frontend design-tokens（1 条）

- `design-tokens-changed` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(apps/web|packages/shared-components)/src/.*\.(ts|tsx|css|scss)$' || true)`

### frontend i18n（3 条）

- `i18n-quality` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/.*\.(ts|tsx|js|jsx|cjs|mjs|json)$' || true)`
- `i18n-namespace-refs` — `node scripts/ci/check-i18n-namespace-refs.mjs`
- `i18n-referenced-keys` — `node scripts/ci/check-i18n-referenced-keys.mjs`

### frontend i18n glossary（1 条）

- `glossary-verify` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/.*\.(ts|tsx|js|jsx|cjs|mjs|json|csv)$' || true)`

### frontend i18n hardcoded（2 条）

- `hardcoded-precise` — `bash scripts/ci/check-hardcoded-precise.sh`
- `i18n-hardcode-admin` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(ts|tsx)$' || true)`

### frontend icon page（1 条）

- `icon-page` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(ts|tsx)$' || true)`

### frontend lint（1 条）

- `frontend-lint` — `bash scripts/ci/frontend-lint.sh`

### frontend status（1 条）

- `status-palette` — `node scripts/ci/dump-status-code-inventory.mjs --check --strict-palette`

### frontend typecheck（1 条）

- `frontend-typecheck` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/.*\.(ts|tsx|js|jsx|cjs|mjs|json)$' || true)`

### hygiene ci（1 条）

- `base64-payload` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM || true)`

### mobile contract smoke（1 条）

- `mobile-contract-smoke` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(apps/mobile/src/api/|svc/mobile/src/|lib/shared-service-client/src/)' || true)`

### ops runner systemd（1 条）

- `systemd-manifest` — `python3 scripts/ci/check-systemd-manifest.py`

### permission database（1 条）

- `perm-seed-guard` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$' || true)`

### permission security（2 条）

- `perm-matrix` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(rs|ts|tsx)$' || true)`
- `perm-3way` — `python3 scripts/audit_permission_consistency.py --gate`

### release build（1 条）

- `build-identity` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(lib/shared-core/(build\.rs|src/api_version\.rs)|deploy/docker/Dockerfile|scripts/release/(fastlane|install)-release\.sh|scripts/ops/remote-release\.sh`

### rust api（1 条）

- `query-param-discard` — `node scripts/ci/check-query-param-discard.cjs --changed-only`

### rust axum layer（1 条）

- `axum-layer` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(rs|toml|lock)$' || true)`

### rust axum routes（1 条）

- `stub-route-collision` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/server/src/modules/.*\.rs$|^scripts/ci/check-notification-stub-collision\.mjs$' || true)`

### rust axum tenant（1 条）

- `real-module-tenant` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/server/src/modules/.*_real_module\.rs$|^scripts/ci/check-real-module-tenant-middleware\.mjs$|^scripts/ci/real-module-tenant-baseline\.json$' || tru`

### rust errors（3 条）

- `error-handling` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$' || true)`
- `noop-param-discard` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$' || true)`
- `bridge-coverage` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^lib/.*\.rs$|scripts/ci/check-bridge-coverage.cjs|scripts/ci/bridge-coverage-allowlist.json' || true)`

### rust fmt（1 条）

- `cargo-fmt-staged` — `bash scripts/ci/check-cargo-fmt-staged.sh`

### rust rls transaction（2 条）

- `txn-write-non2xx` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^scripts/ci/check-txn-write-non2xx' || true)`
- `pool-direct-system-scope` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^svc/.*\.rs$|^scripts/ci/check-pool-direct-system-scope' || true)`

### rust sqlx cache（1 条）

- `sqlx-cache-freshness` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^database/.*\.sql$|^migrations_deferred/.*\.sql$|^svc/.*\.sql$|^lib/.*\.sql$|^\.sqlx/' || true)`

### security secrets（3 条）

- `gitleaks` — `if ! command -v gitleaks >/dev/null 2>&1; then`
- `sensitive-info` — `bash scripts/ci/check-sensitive-info.sh`
- `hardcoded-passwords` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(sh|bash|zsh|ps1|mjs|cjs|js|ts|tsx|jsx|rs|py|toml|yaml|yml|sql)$|\.env' || true)`

### shellcheck（2 条）

- `shellcheck-changed` — `bash scripts/ci/check-shellcheck.sh --changed-only`
- `bash-var-cjk-punct` — `python3 scripts/ci/check-bash-var-cjk-punct.py --changed-only`

### web contract smoke（1 条）

- `web-contract-smoke` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^(apps/web/src/api/|apps/web/src/utils/apiPath.ts|svc/server/src/|lib/shared-service-client/src/)' || true)`

## pre-push（77 条）

### architecture（1 条）

- `module-service-map-drift` — `if node scripts/generate-module-service-map.mjs --check; then exit 0; fi`

### backend（1 条）

- `portal-memory-store` — `python3 scripts/audit-portal-memory-store.py --gate`

### backend frontend（1 条）

- `portal-rest-consumers` — `python3 scripts/audit-memory-store-endpoints.py --check`

### backend security（1 条）

- `public-write-routes` — `node scripts/audit-public-write-routes.mjs`

### ci allowlist（1 条）

- `allowlist-integrity` — `node scripts/ci/check-allowlist-integrity.mjs --gate`

### ci gates（4 条）

- `selftest-coverage` — `python3 scripts/ci/gate-selftest-coverage.py --check`
- `launchd-secrets` — `bash scripts/ci/check-launchd-secrets.sh`
- `pg-auth-hardening` — `bash scripts/ci/check-pg-auth-hardening.sh`
- `reused-route-prefix` — `python3 scripts/ci/check-reused-route-prefix.py`

### ci ownership（2 条）

- `codeowners-paths` — `node scripts/ci/check-codeowners-paths.mjs`
- `merge-audit-criteria` — `node scripts/ci/merge-audit-criteria.mjs --selftest`

### ci shell（1 条）

- `shell-pipefail-grepq` — `python3 scripts/ci/check-shell-pipefail-grepq.py`

### config（1 条）

- `config-consistency` — `python3 scripts/dev/check-config-consistency.py`

### config docker（1 条）

- `docker-build-context` — `python3 scripts/ci/check-docker-build-context.py`

### contract api gates（1 条）

- `api-contract` — `node scripts/ci/api-contract.mjs --fail-on-missing --fail-on-stale`

### database（10 条）

- `status-apply` ⛁ — `_dsn="${TOPEMS_DSN:-${DATABASE_URL:-}}"`
- `status-closure` ⛁ — `_dsn="${TOPEMS_DSN:-${DATABASE_URL:-}}"`
- `status-dead-columns` — `if [ -z "$STATUS_DEAD_COLUMNS_DSN" ] && [ -f .env ]; then`
- `status-legacy-schema` ⛁ — `DSN="${TOPEMS_AUDIT_DSN:-${DATABASE_URL:-}}"`
- `status-default-conflict` — `python3 scripts/audit-status-default-conflict.py --check`
- `wms-lock-budget` ⛁ — `DSN="${TOPEMS_AUDIT_DSN:-${DATABASE_URL:-}}"`
- `wms-post-commit-publish` — `python3 scripts/audit-wms-post-commit-publish.py --check`
- `migration-order` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}" ] && [ -f .env ]; then`
- `migration-immutability` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`
- `status-code-write-align` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`

### database documentation（10 条）

- `status-evidence` — `python3 scripts/audit-status-evidence.py --check`
- `status-liveness` — `python3 scripts/audit-status-liveness.py --check`
- `status-candidates` — `python3 scripts/gen-status-check-candidates.py --check`
- `status-flow` — `python3 scripts/gen-status-flow-design.py --check`
- `status-undecided` — `python3 scripts/gen-status-undecided-report.py --check`
- `status-frozen` — `python3 scripts/gen-status-frozen-candidates.py --check`
- `status-sibling` — `python3 scripts/audit-status-sibling-vocabulary.py --check`
- `status-scope` — `python3 scripts/gen-status-confirm-scope.py --check`
- `status-confirm` — `python3 scripts/gen-status-business-confirm.py --check`
- `status-input` — `python3 scripts/gen-status-input-tasks.py --check`

### database documentation frontend（1 条）

- `status-parity` — `python3 scripts/audit-status-fe-be-parity.py --gate`

### database frontend menu（1 条）

- `menu-db-verify` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`

### database frontend menu permission（1 条）

- `menu-perm-align` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`

### database migrations（12 条）

- `duplicate-upstream` — `python3 scripts/ci/check-duplicate-upstream.py`
- `migration-state-db` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`
- `bootstrap-schema-coverage` — `python3 scripts/db/check-bootstrap-schema-coverage.py`
- `resource-read-gaps` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`
- `shadow-copies` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`
- `rls-coverage` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`
- `migration-drill-anchor` ⛁ — `_dsn="${MIGRATION_DRILL_DB_URL:-${TEST_DATABASE_URL:-}}"`
- `schema-defense-check` — `node scripts/migration/check-schema-defense.mjs`
- `ledger-ddl-drift` ⛁ — `_dsn="${MIGRATION_DRIFT_DB_URL:-${DATABASE_URL:-}}"`
- `manifest-drift` — `if bash scripts/migration/gen-manifest.sh --check; then exit 0; fi`
- `migration-insert-shape` — `bash scripts/ci/check-migration-insert-shape.sh`
- `migration-txn-blocks` — `python3 scripts/ci/check-migration-txn-blocks.py`

### database rust contract（1 条）

- `decode-contract` — `SNAPSHOT="scripts/ci/data/prod_cols.psv"`

### frontend（3 条）

- `status-provenance` — `node scripts/ci/check-status-provenance.mjs --gate`
- `frontend-mock-fallback` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/.*\.(ts|tsx)$' || true)`
- `dev-only-demo-routes` — `STAGED=$(git diff --cached --name-only --diff-filter=ACM | grep -E '^apps/web/src/routes/.*\.(ts|tsx)$' || true)`

### frontend backend（1 条）

- `portal-coverage` — `node scripts/audit-portal-frontend-coverage.mjs --gate`

### frontend backend security（1 条）

- `auth-cookie-hardening` — `node scripts/check-auth-cookie-hardening.mjs --gate`

### frontend database（2 条）

- `fe-permission-codes` — `node scripts/audit-fe-permission-codes.mjs --gate`
- `status-vocab` — `if node scripts/audit-status-vocabulary.mjs --gate && node scripts/audit-status-vocabulary.mjs --check; then`

### frontend design-tokens（3 条）

- `design-tokens-all` — `node scripts/check-design-tokens.mjs --gate`
- `css-vars-all` — `node scripts/check-css-vars.mjs --gate`
- `token-layer-conflicts` — `node scripts/check-token-layers.mjs --gate`

### frontend i18n（1 条）

- `i18n-quality-all` — `node scripts/ci/check-i18n.cjs --mode=quality --strict`

### permission database（1 条）

- `rls-grant-context` — `node scripts/ci/check-rls-grant-context.cjs`

### permission security database（1 条）

- `perm-3way-db` ⛁ — `if [ -z "${TOPEMS_AUDIT_DSN:-}${DATABASE_URL:-}" ] && ! grep -q '^DATABASE_URL=' .env 2>/dev/null; then`

### runtime probe（1 条）

- `domain-probe` — `if [ -z "${LEFTHOOK_RUN_HEAVY:-}" ]; then`

### rust（1 条）

- `test-ignore-reason` — `node scripts/ci/check-test-ignore-reason.mjs`

### rust check（1 条）

- `cargo-check-workspace` — `bash scripts/ci/check-stale-base.sh && bash scripts/ci/run-cargo-changed.sh check`

### rust clippy（1 条）

- `cargo-clippy-workspace` — `bash scripts/ci/run-cargo-changed.sh clippy`

### rust config（2 条）

- `module-write-parity` — `node scripts/ci/check-module-write-parity.mjs`
- `search-path-env` — `node scripts/ci/check-search-path-env.mjs`

### rust fmt（1 条）

- `cargo-fmt-check` — `bash scripts/ci/run-cargo-changed.sh fmt`

### rust test（1 条）

- `cargo-test-workspace` — `if [ -z "${TOPEMS_PUSH_TEST:-}" ]; then`

### security（3 条）

- `push-url-credentials` — `bash scripts/ci/check-push-url.sh {1} {2}`
- `rust-audit-invariants` — `python3 scripts/ci/check-rust-audit-invariants.py`
- `plugin-token-enforce` — `python3 scripts/audit-plugin-token-enforce.py --readiness`

### security secrets（1 条）

- `gitleaks-full` — `GITLEAKS_LOG_OPTS="HEAD --not --remotes" bash scripts/ci/check-gitleaks-full.sh`

### shellcheck（1 条）

- `shellcheck-workspace` — `bash scripts/ci/check-shellcheck.sh`
