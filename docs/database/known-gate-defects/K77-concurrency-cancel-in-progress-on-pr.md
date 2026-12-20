# K77 同一 PR 的新 push 被上一条 run 冻结到小时级：`concurrency` 一律不取消的反面代价 — RESOLVED（2026-12-19 登记，随 `#1937` 修复）

- **状态**：RESOLVED
- **登记日期**：2026-12-19
- **现象**：同分支再推一个 commit，新 run 长时间停在 `pending`，`/jobs` 里 job 全是 `queued`，池子里却有大量空闲 lane。最坏一次：`#1933` 旧 head `c9ab5e8c8` 的 `Rust Tests` 在 `topems-ws09-02` 上跑了 **50 分钟**，这期间该分支新 head 的 run 一直 `pending`；`gh run cancel` 与 `POST /runs/{id}/force-cancel` 都退不掉那条 run，最后只能 `systemctl restart` 该 lane 单元，它才转 `cancelled`，新 run 立刻起跑。
- **根因**：`ci.yml` 的 `concurrency` 在 K39 里被设成 `cancel-in-progress: false`（理由是「不砍已经跑了 10~20 分钟的重活」），组内只允许 1 running + 1 pending，新 run 会把**排队中**的那条顶掉，但**在跑的那条必须自己结束**。一旦在跑的是长活（`Rust Tests` / `db-tests` / `Migration Up-Down-Up`），同分支的反馈延迟就退化成「长活的剩余时长」，实测到小时级。`sweep-stale-runs.py` 只清 `queued/pending`，对这一层无效。
- **判定法**：`gh api repos/<o>/<r>/actions/runs/<id> --jq '{status,conclusion,run_attempt}'` 显示 `pending`/`in_progress` 且 `updated_at` 长期不动；同组内另有一条 run 处于 `in_progress`，其 job 落在某条 lane 上且 `started_at` 已久。**不要**先怀疑容量或 GitHub 调度（K67）：K67 是「0 job 的 pending」，本条是「job 齐、只是被组挡住」。
- **处置**：`cancel-in-progress: ${{ github.event_name == 'pull_request' }}`。组名本来就带 `-${{ github.event_name }}`，PR 组（`pr-{head.repo.full_name}-{head.ref}`）与 push 组（`github.ref`）永不互相取消，因此只对 PR 生效。之所以敢砍：`#1933` 已给 44 个 job 全部补上 `timeout-minutes`，被砍的损失从「无限」变成「最长 75 分钟」；而 PR 上旧 run 的结论本来就没人要（作者已推新 commit）。
- **边界**：① push 到 main 的 run 仍然不取消（发布门禁要留档），过期排队继续交给 `scripts/ci/sweep-stale-runs.py`；② 取消会中断长活，被中断的 job 留下的测试库/lane 残留由宿主侧 `topems-ci-clean`、`topems-clean-runner-work` 两条 cron 收；③ 聚合门禁（K60）对 `cancelled` 的判定不变，旧 commit 上 cancelled 会变多，属预期噪声；④ fork PR 暂无样本（本仓 PR 均来自本仓分支）。回退：把该行改回 `false` 即可，无其它耦合。
- **关联**：PR `#1937`（修复）/ PR `#1946`（补登时误用 K72，与 `K72-docs-index-cross-platform-determinism.md` 重号，本文件即该条迁移后的落点）
