# K83 状态目录新鲜度在 CI 上零入口 — MITIGATED（2026-12-22 登记）

- **状态**：MITIGATED
- **登记日期**：2026-12-22
- **现象**：迁移新增或改动了 status/state 列上的 CHECK 约束，但 `docs/database/status-check-catalog.json` 没重生成，CI 全绿放行。目录里少一个值、少一张表都不会有人发现，直到下一次真的需要它判漂移时才发现基准本身是错的。
- **根因**：`scripts/ci/dump-status-checks.mjs --check` 只有两个入口——lefthook 的 `status-catalog` pre-commit（`--changed-only`，且必须有本地校验库，缺库直接 fail，实际普遍靠 `--no-verify` 绕过）和人工手跑。`ci.yml` 里没有任何 job 调用它，所以「库终态」与「已提交目录」从未在 CI 上比对过。`migration-test` 本来是最合适的位置（baseline + 全量前向、有真实的 `DATABASE_URL`），但 2026-12-19 那次计划接进去的两步被撤回：该脚本当时没有 `--selftest`，Gate ST 的覆盖率账本（`gate-selftest-coverage.py --check`）不接受没有自证的门禁。
- **判定法**：在「baseline 快照 + 全量前向迁移」的终态库上跑 `node scripts/ci/dump-status-checks.mjs --check --dsn "$DATABASE_URL"`，出现 `FAIL: 状态目录与 DB CHECK 漂移` 并列出「目录有库中无 / 库中有目录无 / 定义不一致」即为本条。`PASS` 行会带约束条数、枚举数与无约束列数，可用来核对规模是否合理。
- **处置**：分两步。① PR #2029 给 `dump-status-checks.mjs` 补了 `--selftest`（13 条离线夹具，`extractValues` 5 / `normalizeTable` 2 / `fullDiff` 双向 6），并接进 `run-gate-selftests.sh`，覆盖率基线 71→72；② 本 PR 在 `migration-test` 的「Menu permission code integrity」之后加一步 `Derived asset freshness — status catalog`，直接对 job 内的终态库跑 `--check`。比对按结构（`stripVolatile` 丢掉 `definition` 文本），PG 17↔18 的渲染差异不产生假红。
- **边界**：本条只覆盖 `docs/database/status-check-catalog.json`。`database/rls_policy_expected.json` 的新鲜度**不在**此列——`check-rls-policy-snapshot.mjs` 明确拒绝 superuser/BYPASSRLS（`assertNonPrivileged`），而 `migration-test` 的 `topems_test` 是镜像默认超管，要接必须先建非特权探针角色；且它逐字比对策略表达式，跨 PG 版本的表达式文本差异是否会造成假红尚未验证。真要做需单独立项，别把两者混成一条红。
- **关联**：PR #2029（`--selftest` + 覆盖率基线）/ 本 PR（CI 入口）/ 脚本 `scripts/ci/dump-status-checks.mjs` / 目录 `docs/database/status-check-catalog.json` / job `migration-test`（`ci.yml`）
