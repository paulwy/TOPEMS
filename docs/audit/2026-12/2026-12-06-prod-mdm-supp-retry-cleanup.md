# 生产 MDM 供应商事件重试积压清理（2026-12-06）

## 现象

生产机（xingzhai）发布 `17efa1262` 并重启后，`~/topems/logs/server.out` 持续出现：

```
ERROR topems_shared_event::event::stream_subscriber: MDM 事件处理失败 - ...
ERROR topems_erp::event_handlers: [erp-mdm] 本地 ref 同步失败 - master_data_id=supp-test,
      tenant_id=<租户>, domain=supplier: error returned from database:
      new row violates row-level security policy (USING expression)
      for table "erp_master_data_refs"
```

启动后 2 小时累计 2600+ 条，且随时间线性增长（约 80 条/分钟）。

## 根因

三层叠加，缺一不可：

1. **数据层**：`erp.erp_master_data_refs` 以 `master_data_id` 单列唯一（`ON CONFLICT (master_data_id)`），但同一测试主数据 `supp-test` 被 40+ 个租户共用。首个写入租户占住该行，其余租户 UPSERT 撞上「别人租户的行」，`rls_tenant_isolation` 的 USING 表达式不匹配当前 `app.tenant_id` → 42501。
2. **事件层**：这些事件来自 2026-09~11 的 `test-service`（payload 内 `source_service: "test-service"`、`code: "SUPPTEST"`），至今留在 `topems:stream:master_data:supp`（`pending` 573 条）与 `topems:stream:master_data:supp:retry:*`（753 个计数键）。
3. **重试层**：消费失败后重试计数键不清理，进程重启即从 pending / retry 键重投，形成「每次重启刷屏」的循环。

代码本身无缺陷：`upsert_local_master_data_ref` 已按 nil 租户走 `scope_system()`（`app.rls_system='on'`），非 nil 走 `scope_for_tenant()`；psql 模拟同参数 UPSERT 可正常通过。

## 处置（2026-12-06，生产只读核验 + 定向清理）

| 对象 | 处理 | 结果 |
| --- | --- | --- |
| `topems:stream:master_data:supp:retry:*` | 删除 2026-11-01 之前的 741 个计数键，再清剩余 12 个 11 月陈旧键 | 753 → 0 |
| `topems:mdm_dlq:supp`（list） | Lua 重建列表，移除内容含 `supp-test` 的条目 | 185 → 4（后续新增至 7） |
| `topems:stream:master_data:supp` pending（573） | 逐条 `XRANGE` 比对内容，`XACK` 命中 `supp-test` 的 569 条 | 573 → 1 |
| `erp.erp_master_data_refs` | 删除 `master_data_id='supp-test'` 行（1 行，测试垃圾） | 0 行残留 |

**验证**：清理后连续观察 5 分钟，`本地 ref 同步失败` 计数恒定在 2708，不再增长；BFF `/health` 200、nginx 200。

## 复发防护

- 新增运维脚本 `scripts/ops/purge-mdm-retry.sh`：默认 dry-run，按「消息时间戳早于 N 天 + 内容模式」清理 retry 计数键、DLQ 条目与 pending（`--apply` 才写入，支持 `--domain mat/cust/org/emp`）。
- 生产环境不应运行 `test-service` 类测试写入；MDM 侧测试主数据须使用「租户前缀 + 唯一 ID」（如 `supp-test-<tenant前8>-<seq>`），避免同一 `master_data_id` 跨租户复用。
- 后续若出现同类刷屏，先跑 `purge-mdm-retry.sh`（dry-run）评估量级，再决定是否 `--apply`。

## 遗留与观察

- `erp.erp_master_data_refs` 仍有 `supp-20261026-087387a1 / 0cd0a425 / 4de665c7` 三个历史测试 ID 存在跨租户行；对应事件已不再重投，当前无触发。若后续重放，按同一脚本清理。

## DLQ 审阅与收口（2026-12-06 续）

对清理后残留的 7 条 `topems:mdm_dlq:supp` 逐条解析：

| # | master_data_id | action | tenant | 判读 |
| --- | --- | --- | --- | --- |
| 1–3 | `supp-20261026-0cd0a425` / `4de665c7` / `087387a1` | deleted | nil | payload 的 `code`/`name` 为空、`id` 重复，属脏测试事件的删除动作；`erp_master_data_refs` 无对应行，删除语义无需落库 |
| 4–7 | `supp-20261117-8d295caf` / `ee8a5098` / `0d15f0d3` / `c7f13ef7` | created | nil | `erp_master_data_refs` 已有对应行（`status=active`，`updated_at` 2026-12-06 09:24:41），即重启后重试已自愈，DLQ 记录是 11-17 的历史残留 |

处置：7 条原样备份到生产 `~/topems/ops/dq-backup/mdm-supp-dlq-20261206.jsonl`，随后清空 DLQ；`XPENDING` 归零，`retry:*` 为 0。

结论：**无待重放事件**，supp 域事件通道恢复干净状态（stream 内保留历史消息供追溯，pending/retry/DLQ 全部清零）。
