# Runner 拓扑与僵死 busy 只读审计（2026-12-15）

> 数据来源：`gh api repos/paulwy/TOPEMS/actions/runners`、`gh run list`、`gh run view`。
> 快照时间：2026-12-15 17:46 （CST）。仅只读核查，未对任何 Windows/WS 主机做远程变更。

## 1. 结论

- 注册 runner **33 台，全部 online、全部 busy=true**。
- 但同一时刻 `status=in_progress` 的 workflow run 仅 **4 个**、各 1 个在跑 job（3× Rust Tests、1× OpenAPI Gate），另有 **19 个 queued run**。
- 即“33 台 busy”与“实际约 4 个执行中 job + 19 排队”明显不一致：大概率是 runner 进程心跳/任务状态未释放（僵死 busy），或排队 job 因标签不匹配未被领取。**需在 Windows 主机侧核对 runner 服务与日志后再处置，不要直接批量重启/删除。**
- 命名上只有 `topems-win-04`，**没有名为 WS04 的 runner**；“WS04 带 WS03/07/10 光纤组网”的物理对应关系（哪台是 WS04、win-01..11 是物理机还是其上的 VM/容器）无法从 GitHub 侧确定，见 Q-5。

## 2. 分组清单

| 物理组（按命名推断） | 数量 | runner | 标签画像 |
|---|---:|---|---|
| WIN 系列（疑似 WS04/其虚拟机） | 9 | win-01, win-02, win-03, win-04, win-05, win-06, win-07, win-10, win-11 | heavy,io,lane-1,lane-2×4；heavy,io,lane-1,lane-2,tail×3；io,tail×2 |
| WS03 | 4 | ws03-01, ws03-02, ws03-03, ws03-04 | heavy,io×2；io,lane-1,lane-2×2 |
| WS07 | 4 | ws07-01, ws07-02, ws07-03, ws07-04 | heavy,io,lane-1,lane-2×2；io,lane-1,lane-2×2 |
| WS10 | 16 | ws10-01, ws10-02, ws10-03, ws10-04, ws10-05, ws10-06, ws10-07, ws10-08, ws10-09, ws10-10, ws10-11, ws10-12, ws10-13, ws10-14, ws10-15, ws10-16 | heavy,io,lane-1,lane-2×13；heavy,io,tail×2；heavy,io×1 |

标签覆盖（33 台）：`io` 33、`heavy` 27、`lane-1` 26、`lane-2` 26、`tail` 7。
`tail` 仅 win-01/02/03、win-10/11、ws10-01/02 共 7 台；若 tail 类 job 排队，需确认是否标签不足。

## 3. 当时在跑的 4 个 job

| run | 分支 | 任务 | 启动(UTC) |
|---|---|---|---|
| 49450540480 | ci/gitattributes-union-audit | Rust Tests | 08:36:52 |
| 49450477705 | chore/nonblocking-aggregation | Rust Tests | 08:53:30 |
| 49450349392 | feat/asset-transfer-ledger | Rust Tests | 09:10:50 |
| 49406802127 | feat/ai-code-assistant-real | OpenAPI Contract Gate (W6-C) | 09:34:01 |

注：run 创建于 02:52–02:53 UTC，但 Rust Tests 到 08:36–09:10 才启动，排队约 5.7–6.3 小时，反映排队/调度积压；`runnerName` 在该接口未返回，需在 run 页面或 Windows 侧确认落在哪些机器。

## 4. 建议处置（按风险从低到高，均需在对应 Windows 主机执行）

1. **先只读核对**：在 WS03/07/10 与 win-04 上看 runner 服务状态与最近日志：
   - PowerShell（管理员）：`Get-Service actions.runner.*`；`Get-Content "$env:RUNNER_ROOT\_diag\Worker_*.log" -Tail 100`。
   - 对比 GitHub 上该 runner 的 `busy` 与本机是否真有 `Worker` 进程在跑 job。
2. **僵死 busy 释放**：确认无真实 job 后，在该机重启 runner 服务（`Restart-Service actions.runner.*`）；不要在有 in_progress job 时重启，避免 job 被强制失败。
3. **长排队/卡死 run**：对超过合理时长（如 >2h 无心跳/无日志）的 run，先 cancel 再重跑；优先处理 19 个 queued 中最老的，避免队列雪崩。
4. **标签与容量**：按 `heavy/io/tail/lane-1/lane-2` 重新核对各物理机标签；`tail` 仅 7 台，若 tail job 长期排队，评估扩标签或扩容。
5. **Q-5 物理拓扑固化**：在每台 Windows 上记录 `hostname`、IP、`_work` 路径、runner 名称，形成“物理机 ↔ runner 实例 ↔ 光纤/网卡”映射表；明确 WS04 是否即 `topems-win-04`、win-01..11 是裸机还是 VM。

## 5. 未做的事

- 未远程重启/删除任何 runner，未 cancel 任何 run（属生产 CI 变更，需用户确认窗口）。
- 未改 runner 标签或组；标签调整需结合 CI 调度与 self-hosted 安全策略（fork PR 不触发自托管）。
