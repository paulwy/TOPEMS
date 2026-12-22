# K83 状态目录滞后于迁移链终态，CI 无入口 — OPEN（2026-12-22 登记）

- **状态**：OPEN
- **登记日期**：2026-12-22
- **现象**：`docs/database/status-check-catalog.json` 与「baseline 快照 + 全量前向迁移」后的终态库不一致，共 **8 处**（首次接入 CI 时实测，见下「实证」）；而 `ci.yml` 里没有任何 job 调用 `dump-status-checks.mjs --check`，所以这个不一致一直没人知道。迁移新增或改动 status/state 列上的 CHECK 约束后不刷新目录，CI 也照样全绿。
- **根因**：该门禁只有两个入口——lefthook 的 `status-catalog` pre-commit（`--changed-only`，必须有本地校验库，缺库直接 fail，实际普遍靠 `--no-verify` 绕过）和人工手跑。`migration-test` 本来是最合适的位置（baseline + 全量前向、有真实 `DATABASE_URL`），但 2026-12-19 那次计划接进去的两步被撤回：脚本当时没有 `--selftest`，Gate ST 的覆盖率账本（`gate-selftest-coverage.py --check`）不接受没有自证的门禁。PR #2029 已补自证（13 条离线夹具 + 两处变异判红），前置解除。
- **实证**（run `50976214582` / job `157399353577`，库为 `pgvector/pgvector:pg18`，PG 18.7）：
  - `constraints` 目录有库中无 **1**：`iam.roles.ck_roles_status_sc`
  - `constraints` 库中有目录无 **4**：`finance.accounting_subjects.ck_accounting_subjects_status_sc`、`lims.qa_lims_uncertainty_projects.ck_qa_lims_uncertainty_projects_status_codes`、`rs.rs_experiments.ck_rs_experiments_status_codes` 等（日志按前 3 条截断）
  - `uncovered` 目录有库中无 **5**：`finance.accounting_subjects.status`、`lims.qa_lims_uncertainty_projects.status`、`plugin_finance.accounting_subjects.status` 等
  - `uncovered` 库中有目录无 **1**：`public._archive_ctu_20261125_163913.status` —— 这是**非迁移产物的脏归档表**，随 baseline dump 进了资产，不该进目录
  - 取值/列不一致 **1**：`public.core_workflow_instances.status`
- **判定法**：在终态库上跑 `node scripts/ci/dump-status-checks.mjs --check --dsn "$DATABASE_URL"`，出现 `FAIL: 状态目录与 DB CHECK 漂移` 并列出「目录有库中无 / 库中有目录无 / 定义不一致」即为本条。`PASS` 行会带约束条数、枚举数与无约束列数。
- **处置**：分两步，不要一次做完。
  - 第一步（本 PR）：接进 `migration-test`，但**只观察不判红**——日志写 step summary，DB 侧实际目录作为 `status-check-catalog-db` artifact 产出（保留 7 天），供逐条核对。理由：8 处是**存量**滞后，一上来就断开会卡住所有迁移 PR。
  - 第二步（单独立项）：拿 artifact 与已提交目录逐条 diff，**逐项判定**再改——`public._archive_ctu_20261125_163913` 属脏表应排除（对应 baseline 资产的清理），其余 7 处要能各自对上一条迁移的语义（`iam.roles` 的约束名 `ck_roles_status_sc` 与目录里的名字口径不同，属重命名还是漏登记需对照迁移）。修平后去掉 step 里的 `|| true`，翻转为阻断，并把本条改 RESOLVED。
- **边界**：本条只覆盖 `docs/database/status-check-catalog.json`。`database/rls_policy_expected.json` 的新鲜度**不在**此列——`check-rls-policy-snapshot.mjs` 明确拒绝 superuser/BYPASSRLS（`assertNonPrivileged`），而 `migration-test` 的 `topems_test` 是镜像默认超管，要接必须先建非特权探针角色；且它逐字比对策略表达式，跨 PG 版本是否造成假红尚未验证。真要做需单独立项，别把两者混成一条红。
- **关联**：PR #2029（`--selftest` + 覆盖率基线）/ PR #2038（CI 入口，观察期）/ 脚本 `scripts/ci/dump-status-checks.mjs` / 目录 `docs/database/status-check-catalog.json` / job `migration-test`（`ci.yml`）/ 历史记录 `docs/database/prod-only-status-checks-2026-11-23.md`
