# ERP 提交失败与查询失败可见性（B388）

日期：2026-11-29
范围：`svc/erp/src/modules/{customer,sales_order,settings,searchable_projection}.rs`

## 1. 缺口（假成功四类）

### 1.1 写路径提交失败被吞（13 处）

`customer.rs` 3 处、`sales_order.rs` 4 处、`settings.rs` 6 处，形状统一：

```rust
if let Some(t) = guard.take() {
    let _ = t.commit().await;   // ← 提交失败被丢弃
}
... ApiResponse::success(.., "xx成功")
```

后果按端点：

| 端点族 | 提交失败时的真实结果 | 对外表现 |
| --- | --- | --- |
| `PUT /erp/customers/{id}/status`、批量改状态、批量改分类 | 事务回滚，状态没变 | 「客户状态更新成功」 |
| `POST /erp/sales-orders/batch/{approve,ship,complete,cancel}` | 订单状态没变 | 「批量审批/发货/完成/取消成功」 |
| `POST /erp/system/settings`、`PUT/DELETE /erp/system/settings/{key}`、`GET /erp/system/settings*` | 配置没落库/没删掉 | 「创建/更新/删除成功」 |
| `PUT /erp/system/settings/batch` | 一批配置全回滚 | 「批量更新成功」 |

`customer.rs` / `sales_order.rs` 更严重：commit 之后还会调 `searchable_projection::emit_after_commit`，
于是 search 索引里更新了，源表却是旧值/无值 —— 索引与源表长期不一致。

### 1.2 平台参数列表把查询失败洗成空列表

`settings.rs::list_settings`：`fetch_all(&mut *tx).await.unwrap_or_default()`。
数据库/RLS 报错时返回 `[]` + 200「查询成功」，与「平台参数库是空的」不可区分。

### 1.3 批量更新静默跳过失败键

`settings.rs::batch_update_settings`：`if let Ok(s) = result { updated.push(s); }`，
部分键 INSERT/UPSERT 失败时仍提交其余键、回「批量更新成功」，并把只有成功键的
`entity_ids` + 全量 `new_values` 写进审计（`status: "success"`）—— 审计记录本身失真。

### 1.4 搜索投影把「读失败」当成「已删除」

`searchable_projection.rs`：

- `fetch_snapshot_with_tenant` 用 `fetch_optional(..).await.ok().flatten()`：
  一次瞬时读失败 → `snap = None` → 构造 `op: "delete"` 事件 → **search 里真实存在的
  客户/销售订单/采购订单被删掉**（索引数据丢失，且不会再自动回来）。
- 未知 `entity_type` 同样回落 `(None, None)` → 退化成 delete 事件。
- `build_payload_from_pool` 用 `scope_read_system().await.ok()?` 静默返回 None：
  连原因都不记。
- `searchable_snapshot`（`GET /internal/searchable-snapshot`）三张表全用 `if let Ok(rows)`
  ——某张表读失败就少一整类实体，接口仍 200「快照」，search 启动 backfill 据此认为
  「已补齐」，缺口被永久固化。
- 快照行 `id` 用 `unwrap_or_default()`，解码失败会产出 `00000000-...` 的 nil uuid 行。

## 2. 修复

1. 13 处提交点统一改为显式失败并且**不触发后置副作用**：

```rust
if let Some(t) = guard.take() {
    if let Err(e) = t.commit().await {
        tracing::error!("客户状态更新失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("客户状态更新失败".to_string()));
    }
}
// 只有提交成功才发投影事件 / 写审计
```

文案：客户状态更新失败 / 批量状态更新失败 / 批量更新客户分类失败 / 批量审批失败 /
批量发货失败 / 批量完成失败 / 批量取消失败 / 查询设置失败 / 查询设置项失败 /
创建设置项失败 / 更新设置项失败 / 删除设置项失败 / 批量更新设置失败。

2. `list_settings`：`fetch_all` 改 `match`，失败 `rollback` + 记日志 + 5xx；提交失败同 5xx。

3. `batch_update_settings`：单键失败立即 `rollback` + 返回 5xx 并带上失败的 key
   （`批量更新设置失败：{key}`）；提交失败显式 5xx；审计只在提交成功后写。

4. 投影链路：

- `fetch_snapshot_with_tenant` 返回 `Result<(Option<Snapshot>, Option<Uuid>), String>`：
  查询失败 `Err`，只有真的查不到行才 `Ok((None, ..))`；未知 `entity_type` 也 `Err`。
- `build_payload_from_pool` 返回 `Result<Payload, String>`，作用域打开失败与快照读失败都上抛。
- `emit_after_commit`：读快照失败 → `tracing::warn!` + `push_retry_searchable` 入重试队列，
  **不发布任何事件**（宁可不更新索引，也绝不误删）。
- `retry_due_events`：`.ok()` 后交给 `run_relay`，返回 None 时任务留在 ZSET 内按既有退避重试。
- `searchable_snapshot`：三张表各自 `match`，任一读失败直接 `ApiResponse::server_error`；
  行 id 解码失败 `warn` + 跳过该行，不再产出 nil uuid。

## 3. 棘轮

`svc/erp/src/commit_error_visibility_ratchet.rs`（5 条）：

1. `write_paths_never_swallow_commit_errors` —— 三文件禁 `let _ = (t|tx).commit().await;`，
   且必须存在显式 `if let Err(e) = ...commit()`。
2. `list_settings_never_fakes_an_empty_result` —— 禁该 `unwrap_or_default()` 形态 + 必须有失败文案。
3. `batch_update_settings_reports_per_key_failures` —— 禁 `if let Ok(s) = result`，
   必须有 `批量更新设置项失败 key=`。
4. `projection_never_turns_read_failure_into_delete` —— 禁 `fetch_optional(..).ok().flatten()`，
   必须记录「跳过本次发布并入重试队列」与「未知 entity_type=」。
5. `searchable_snapshot_fails_loudly_instead_of_partial` —— 禁 `if let Ok(rows) = sqlx::query(`，
   三张表的失败文案必须齐，禁 id `unwrap_or_default()`。

## 4. 验证

- `cargo test -p topems-erp --lib`：**926 passed**（含 5 条新棘轮）。
- `cargo clippy -p topems-erp --all-targets -- -D warnings`：干净。
- 全量 pre-commit / pre-push 见合入记录。

## 5. 留档（本批未做）

- 没有失败注入集成用例（提交失败路径目前只有静态棘轮 + 代码审查保证）。
- 投影重试队列依赖 Redis；无 Redis 环境下读失败会丢事件（与既有 best-effort 语义一致，仅多了 warn 日志）。
- `settings.rs` 里公司作用域分支（`scope.commit()`）已是显式失败，未在本批改动范围内。
- erp 之外同类形态仍存在：`svc/finance` 的 `audit_v52/decision_v60/risk_v54/risk_v59/treasury_v58/voucher_template*` 仍有大量 `let _ = scope.commit().await`（含读路径，口径待定），另批处理。

## 6. 本批顺带清掉的 main 外来红（ehs 危化品/字典两批）

- `20261129160000_ehs_material_categories.sql`（`0c22825b4` 带入）与
  `20261129180000_ehs_dict_sources.sql`（`d11aba9f9` 带入）都没登记进
  `database/migration_manifest.yaml` / `database/checksums.txt` → `manifest-drift`
  报 `unregistered_pending`，**阻断所有分支 pre-push**。本批补两条登记（含 effect /
  destructive_scan / note），`gen-manifest.sh --check` 回到 `unregistered_pending=0`。
- 这两条迁移各带 FORCE RLS 表（`ehs.qa_ehs_material_categories`、
  `ehs.qa_ehs_env_monitor_types` / `qa_ehs_env_regulation_categories` /
  `qa_ehs_plan_categories`），但 `database/rls_policy_expected.json` 未刷新 →
  `migration-drill-anchor` 必然红。本批用
  `MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor`
  重生成快照（791s，6 步 PASS，`表 821 / 策略 881` 与实测完全一致），diff 只有新增 72 行、无删除。
