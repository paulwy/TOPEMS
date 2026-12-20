# K78 `Rust Tests` 在 PR 上必然超时成假红（60 分钟线卡在第 11 步）— RESOLVED（2026-12-13 登记，随 `#1598` 修）

- **状态**：RESOLVED
- **登记日期**：2026-12-13
- **现象**：`#1598` 的 `ci.yml` run `49121459428`（head `bbc6f5bae`）里 `Rust Tests` 连续两次被判失败，但失败点都是同一个 `completed/cancelled` 的步骤，不是编译错误也不是测试失败：
  - a1：`started_at=16:58:16Z`、`completed_at=17:58:42Z`，第 11 步 `Verify sqlx offline cache consistency` 记 `cancelled`，其后 12~18 步全部 `skipped`（下一步 `Quick check` 没开始）。
  - a2：`18:25Z` 起跑，`19:20Z` 同样的第 11 步 `cancelled`。
- **根因（不是 flaky）**：`rust-test` 的 `if` 只允许 `pull_request` / `schedule` / `workflow_dispatch`，**main push 上这个 job 是 `skipped`**（实测 main 的 `49138607465`/`49134288147`/`49132525285` 三条都是 `skipped`）。也就是说它只在 PR 上跑，sccache 里几乎没有它要的那批产物；而第 11 步本质是 `cargo sqlx prepare --check`，要整仓编译一遍。实测两次都在第 59~60 分钟被 `timeout-minutes: 60` 掐在最后一段，GitHub 把正在跑的步骤记成 `cancelled`、job 记成 `failure`。
- **判定法**：job `failure` 但失败步骤是 `Verify sqlx offline cache consistency` 且结论 `cancelled`、`started_at` 到 `completed_at` 恰好 ≈60 分钟 → 本条。对照：真编译失败会有 `error[E…]` / `error: could not compile`，真测试失败会落在 `Run unit tests with nextest` 或 `Run integration tests with nextest`。
- **处置**：`timeout-minutes` 60 → 120（随 `ci.yml` 一起改）。它不是 required check（required 只有 `ci-fast`），但它的假红会污染 `reviewDecision`、`pr-merge.sh --ci-state` 的 `state`（`failure` → 红）与 run 终态，等于把「基础设施慢」记到 PR 作者头上。
- **边界**：调时限只是止血。真正的修法是让 PR 侧不再重编整仓（把 `sqlx prepare --check` 挪到有缓存维护的 lane，或改成只校验 diff 涉及的 crate），这条留着待评估；另外 sccache 已顶到 32G 上限、`Cache errors=4`，缓存驱逐也会放大耗时（见 K65 的宿主侧问题）。
- **关联**：PR `#1598`；编号说明：该条在 `#1598` rebase 时曾落成 `## K72`，与 `K72-docs-index-cross-platform-determinism.md` 撞号（`git-defect-entries` 在 main 上恒红），本次按 `--next` 迁为 K78
