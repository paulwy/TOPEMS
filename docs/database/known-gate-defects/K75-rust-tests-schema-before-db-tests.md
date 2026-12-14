# K75 PR 上的 `Rust Tests` 第 16 步在 schema 初始化前跑 `*_db_tests` → 7 条 finance 用例必红 — 已修（2026-12-13 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-14
- **现象**：`#1598` 的 run `49155543836`（head `3b70b54dc`）里 `Rust Tests` 挂在 **`Run unit tests with nextest (no database required)`**（第 16 步）：`Summary 6366/24389 tests run: 6359 passed, 7 failed, 398 skipped`，7 条全在 `topems-finance event_handlers::prepayment_voucher_db_tests`（`received_*` / `applied_*` / `refunded_*` / `missing_*`），每条 0.03 秒即 panic 在 `svc/finance/src/event_handlers/mod.rs:1890` 的 `SELECT finance.bootstrap_defaults($1)`（「播种默认科目失败」）。后端 17/18 两步 `Initialize test schema`、`Run integration tests` 全 `skipped`。
- **根因**：第 16 步名字叫「no database required」，但 job 挂了 postgres service，命令走 `--workspace`，于是 `*_db_tests` 一并执行；而建表/播种函数所在的 `Initialize test schema (baseline + forward)` 排在第 17 步——库是空的，`finance.bootstrap_defaults` 不存在。不是某个 finance 改动的回归：另一个无关分支 `fix/mobile-kpi-window` 的 run `49139910149` 同样 `Rust Tests=failure`。
- **为什么长期没被发现**：`rust-test` 的 `if` 只要 `pull_request` / `schedule` / `workflow_dispatch`，**main push 上是 `skipped`**（main 的 `49138607465`/`49134288147`/`49132525285` 三条皆 skipped）。所以这条红只在 PR 上出现，一直被当成「这个 PR 自己的红」，谁也没去看它其实是全仓恒红。
- **判定法**：`Rust Tests` 第 16 步失败、失败集合恰好是 `topems-finance ... prepayment_voucher_db_tests::*`、耗时 0.0x 秒、报错文案含「播种默认科目失败」→ 本条。真回归会在断言处给出业务值差异，且不会像这样 7 条同时以 0.03 秒齐崩。
- **处置**：把 `Initialize test schema` 提到第一次 `cargo nextest run` 之前（`ci.yml` 里就是本节所在的 diff），步骤名改成 `Run tests with nextest (schema initialized)` 以免再误导。代价是每个 push 都要先付一次回放：run `49167986741` 实测 `Initialize test schema` **173 秒（2.9 分钟）**，整 job 56.2 分钟；编译/校验失败时仍不会浪费回放。
- **边界**：只修了执行顺序，没有把 `*_db_tests` 从「无库」集合里摘出去——它们本来就需要库，现在库和 schema 都在，跑它们是对的。真正的隐患是「main push 跳过 Rust Tests」，等于这条链在 main 上永远没人跑；要不要给 main 加一条夜间全量（已有 `schedule`，需要确认它覆盖到 workspace 全量）另议。
