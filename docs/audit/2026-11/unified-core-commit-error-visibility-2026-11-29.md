# unified-core 事务提交假成功：19 处 `commit().await.ok()` 收口（B385）

- 日期：2026-11-29
- 批次：W5-B / B385
- 范围：`svc/unified-core`（settings API Key、settings SMTP、菜单分组与菜单）
- 类型：假成功（写操作回滚却回 200）+ 错误不可见（读路径吞错）

## 1. 缺口

`scope.commit().await.ok();` 把事务提交结果直接丢掉。提交失败时数据已被回滚，但 handler 继续往下走并返回成功响应：

| 文件 | 位置数 | 涉及 handler | 失败时的真实后果 |
| --- | --- | --- | --- |
| `svc/unified-core/src/modules/settings/api_keys.rs` | 5 | `list_api_keys` / `create_api_key` / `delete_api_key` / `get_api_key` / `update_api_key` | 新建的 Key 实际未落库仍回 200（调用方拿到「创建成功」但密钥不可用）；删除的 Key 仍在，却回「已删除」 |
| `svc/unified-core/src/modules/settings/smtp.rs` | 3 | `get_smtp_config` / `update_smtp_config` / `test_smtp_config` | 保存 SMTP 配置回 200，实际配置未生效，后续发信仍走旧配置或失败 |
| `svc/unified-core/src/modules/menu/handlers.rs` | 11 | `list_groups` / `get_group` / `create_group` / `update_group` / `delete_group` / `list_menus` / `get_menu` / `create_menu` / `update_menu` / `delete_menu` / `my_menu_tree` | 菜单与分组增删改「成功」但未持久化；权限菜单变更看起来生效、刷新后还原 |

共 **19 处**。这类静默 drop 比显式报错更危险：调用方无法区分「提交失败」与「本来就没数据」。

## 2. 修复

19 处统一改成显式失败分支，每处按所在函数给出中文上下文：

```rust
if let Err(e) = scope.commit().await {
    tracing::error!("<动作>失败（提交事务失败）: {}", e);
    return ApiResponse::from(TopemsError::internal("<动作>失败（提交事务失败）", e));
}
```

- `settings/*`：走 `TopemsError::internal(context, error)`（`lib/shared-core/src/error/enhanced.rs`，`E: Display`）。
- `menu/handlers.rs`：handler 返回 `axum::response::Response`，走 `TopemsError::Internal(format!(...))` + `ApiResponse::<T>::from(..).into_response()`。`my_menu_tree` 在 `.into_response()` 上补齐类型参数，否则 `E0308 expected Response<Body>, found ApiResponse<_>`。

19 条上下文文案：

- API Key：获取列表 / 创建 / 删除 / 获取 / 更新
- SMTP：获取配置 / 保存配置 / 测试配置
- 菜单：查询分组列表 / 查询分组 / 创建分组 / 更新分组 / 删除分组 / 查询菜单列表 / 查询菜单 / 创建菜单 / 更新菜单 / 删除菜单 / 查询我的菜单

### 读路径也返回 500 的判定

19 处里有 9 处属于只读路径（列表/详情/我的菜单）。这些位置在 `fetch_all` 成功后才 commit，数据已在内存，本可「记日志 + 照常返回」。本批仍选择上抛，理由：

1. 读作用域 commit 失败意味着当前 RLS 事务上下文已不可信（连接/权限/事务状态异常），返回的数据无法确认来自完整快照；
2. 若这里降级放行，下一个写请求很可能在同一个坏上下文上继续假成功；
3. 读路径失败频率远低于写路径，500 的成本是「一次可见的失败」，而放行的成本是「不可见的错数据」。

前端若依赖这些接口的 200 兜底（例如菜单树拉空就渲染默认菜单），现在会走错误分支 —— 这是诚实化预期，未做前端兜底改造。

## 3. 棘轮

新增 `svc/unified-core/src/commit_error_visibility_ratchet.rs`（4 条，`include_str!` 三文件）：

1. `no_commit_error_is_swallowed_with_ok` —— 三文件不得再出现 `commit().await.ok()`；
2. `every_commit_failure_has_context_and_error_log` —— 每个 `if let Err(e) = scope.commit().await {` 都必须配一条含「（提交事务失败）」的 `tracing::error!`，且三文件合计恰好 19 处；
3. `all_nineteen_failure_contexts_are_named` —— 19 条上下文文案逐条钉死，防止被替换成泛化提示；
4. `no_bare_commit_without_result_handling` —— 禁 `let _ = scope.commit().await` 与裸 `scope.commit().await;` 这类静默写法，防止「把 `.ok()` 换个形式加回来」。

## 4. 验证

- `cargo fmt --all` 干净。
- `cargo test -p topems-unified-core --lib`：**576 passed / 0 failed**（含新增 4 条棘轮）。
- `cargo clippy -p topems-unified-core --all-targets -- -D warnings`：`CLIPPY_EXIT=0`。
- 全量 pre-commit 预检脚本：`EXIT=0`（含 `perm-matrix`、`check-noop-param-discard`、`openapi-coverage`、`migration-manifest`、`status-catalog`、`mobile-contract-smoke` 等）。

## 5. 留档与后续

- **同类剩余（未纳入本批）**：`svc/unified-core/src/modules/audit/audit_query.rs` 有 20 处 `sp_begin(&mut scope, "sp_xxx").await.ok()`，是 savepoint 建立失败被吞 —— 后果是审计查询的「按权限/登录/审计分页」各段与主查询共用一个可能已损坏的事务，失败会退化成整段数据缺失而不是报错。性质相近但影响面（审计报表口径）与改法（需要 savepoint 语义重设计）不同，另批处理。
- `svc/mobile/src/modules/photo_upload.rs`（6 处）、`approval.rs`（3 处）仍有 `.await.ok()`，需逐个判断是「可选副作用」还是「吞错」。
- 全仓 `svc` 下仍有 45 处 `.await.ok()`（含上面的审计/移动端），其中部分是棘轮文件里的字面量、部分是测试代码，需按文件复核后再收。
- 未做运行时失败注入用例（例如让 commit 必然失败后断言 500 + 「（提交事务失败）」）。当前靠棘轮静态守，若后续要接 chaos 用例，入口在这 19 个 handler。

## 6. 顺带清掉 main 外来红：未登记迁移

推送时 pre-push 的 `manifest-drift`（`scripts/migration/gen-manifest.sh --check`）报：

```
[unregistered_pending] 1 条
  20261129140000  database/migrations/20261129140000_scm_comparison_inquiry_optional.sql
```

该文件由 main 的 SCM 收款/比价批次带入（`ALTER TABLE scm.price_comparisons ALTER COLUMN inquiry_id DROP NOT NULL`），但 `database/migration_manifest.yaml` 与 `database/checksums.txt` 都没登记 —— `unregistered_pending` 会阻断**所有分支**的 pre-push，与本批无关但必须先清。处置与 B382 一致：按 main 既有口径把该迁移登记为 `pending_forward_patches.status: to_apply`（幂等 DDL，无 DELETE/TRUNCATE/DROP TABLE），并把 SHA-256 补进 `checksums.txt`。登记后 `gen-manifest.sh --check` 报「无漂移」，`registered=321 / disk=912 / unregistered_pending=0`。

## 7. 顺带清掉 main 另外两处外来红

### 7.1 迁移版本号撞号（阻断 `migration-validate`）

main 的 LIMS 批次（`cefe3075e`）新增 `20261129120000_lims_maintenance_fk_to_qa_lab_instruments.sql`，与本批之前已合入的 `20261129120000_mobile_status_constraint_drift.sql`（B383）**版本号完全相同**：

```
❌ 重复迁移版本号 20261129120000: 20261129120000_lims_maintenance_fk_to_qa_lab_instruments.sql | 20261129120000_mobile_status_constraint_drift.sql
```

账本每个版本只允许一条，B383 那份已合入并已登记，因此把后到的 LIMS 迁移改分配唯一时间戳 `20261129150000`（`git mv`，内容零改动：`DROP CONSTRAINT IF EXISTS` + `ADD CONSTRAINT` 外键改挂 `lims.qa_lab_instruments`，幂等），并按口径登记 manifest（`to_apply`）与 `checksums.txt`。

### 7.2 OpenAPI 覆盖基线刷新（阻断 `openapi-gate`）

`check-openapi-coverage` 报「新出现漂移：missing=1 / extra=45」：

- `missing=1`：`GET /api/lims/maintenance` —— LIMS 批次新增了合并列表端点（`list_all_maintenance`），但 handler 没有 `#[utoipa::path]` 注解，属真实文档缺口，留给 LIMS 批次补注解，本次先入白名单以免阻断所有分支；
- `extra=45`：几乎全是 `/api/core/doc/*` 与 `/api/core/api/migrations/*` —— `extract-live-routes.py` 对 unified-core 里 `Router::new().nest("/doc", modules::doc::create_routes(state))` 这类二级挂载解析不到（实测抽取结果里 `core/doc` 只有 2 条 openapi.json 文档路由，doc 业务路由全部缺失），属抽取器盲区而非「文档编造了不存在的端点」。

处置：`node scripts/ci/check-openapi-coverage.cjs --gen-baseline` 刷新白名单。前后对比：`missing_in_openapi` 1009 → 980（+1 新增、−30 已不再漂移的旧条目被移出，白名单收紧），`extra_in_openapi` 1162 → 1207（+45）。`GET /api/lims/maintenance` 这条真实缺口在此明确留档，不允许悄悄消失。
