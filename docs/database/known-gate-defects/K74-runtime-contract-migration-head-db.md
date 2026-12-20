# K74 `Gate · runtime SQL contract` 建库源是 prod 历史快照：PR 加列就被判 `42703` 假红 — 已修复（2026-12-14）

- **状态**：RESOLVED
- **登记日期**：2026-12-14
- **现象**：`#1634`（`feat/doc-workspace-real`）的 `Gate · runtime SQL contract (all 29 crates)` 只报一条 HARD：
  `HARD 42703 svc/unified-core/src/modules/doc/services/governance.rs:1322 :: column i.sort_order does not exist`。
  该列由同一 PR 里的 `database/migrations/20261213152141_doc_workspace_item_sort_order.sql` 新建，代码与迁移自洽。
- **根因**：job 的库来源是 `fixtures/full_schema_contract.sql`——一份 **prod 某时刻的 pg_dump 快照**，不含 PR 自己的新迁移。于是任何「迁移加列 + 运行时 SQL 用新列」的 PR 都必然在这个门上假红，与代码质量无关。快照本身也不是「迁移链头」：`docs/database/ledger-triage-20261125.md` 已记录它与代码不一致（`finance.budgets` 多出一批列的来源不明）。
- **修法**：ci.yml 的 `runtime-sql-contract-gate` 改用 `scripts/ci/init-test-db.sh --dsn ... --create-roles`（基线锚点回放 + `apply-forward.sh` 到迁移链头），与 `db-tests` / `rust-coverage` 同一套建库口径。契约的判定对象回到「代码 vs 迁移链」，而不是「代码 vs 某台 prod 的历史快照」。
- **自测（2026-12-14，本机 PG 18.4）**：
  ```bash
  createdb topems_gate_probe
  bash scripts/ci/init-test-db.sh --dsn "postgresql:///topems_gate_probe" --create-roles   # 84s，anchor=20261117235500，应用 433 条前向迁移
  python3 scripts/dev/check-runtime-sql-contract.py --all --db-url "postgresql:///topems_gate_probe"
  ```
  结果 29 crate 全绿：0 HARD、4 WARN（`unified-core` 789 条语句、`scm` 1107 条、`finance` 1028 条均在列），`governance.rs` 的 `workspace_tree` 通过。
- **边界**：`fixtures/full_schema_contract.sql` 仍留在仓库里作历史证据（manifest 与若干审计文档引用它做「与 prod 的结构对照」），但不再充当本门禁的建库源。按快照做的 RLS/列对照类结论要继续标注「快照口径」，别当成迁移链头。
- **关联**：`#1634`、`.github/workflows/ci.yml`（`runtime-sql-contract-gate`）、`scripts/ci/init-test-db.sh`、`fixtures/full_schema_contract.sql`
