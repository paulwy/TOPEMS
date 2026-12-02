# finance 报表中心：取数失败洗成全 0 报表 + 权限注解与运行时门禁三套口径（B384）

- 日期：2026-11-29
- 范围：`svc/finance/src/modules/report_center.rs`
- 结论：三个增强报表 handler（资产负债表 / 利润表 / 财务分析）用 `unwrap_or_else(|_| empty_*(&period))` 与 `.await.ok()` 把 DB/RLS/权限错误降级成「全 0 报表 + 200 查询成功」；同时 6 个操作的 utoipa `security()` 与路由层真实门禁不一致（4 个写 `= []`、1 个写 `finance:read`、路由层统一 `finance:report:read`）。已改为错误上抛 + 标注对齐，并加 5 条棘轮。

## 1. 缺口定性

### 1.1 取数失败被洗成假报表（假成功）

```rust
// 改前：get_enhanced_balance_sheet_handler
let current = service
    .get_balance_sheet(tenant_id, &period, txn)
    .await
    .unwrap_or_else(|_| empty_balance_sheet(&period));   // ← DB 错误 / RLS 拒绝都被吃掉
let previous = match previous_period(&period) {
    Some(p) => service.get_balance_sheet(tenant_id, &p, txn).await.ok(), // ← 错误变成 None
    None => None,
};
...
ApiResponse::success(report, "查询成功")                  // ← 恒 200
```

`get_income_statement`、`get_financial_analysis` 三处同样写法（共 4 处 `unwrap_or_else(empty_*)`、6 处 `.await.ok()`）。

后果按严重度排序：

1. **财务分析报告最危险**：`get_financial_analysis_handler` 同时拿资产负债表与利润表，两张都降级成全 0 后仍会走 `calculate_financial_ratios` → `generate_analysis_report`，产出一份「数字全 0、结论照常」的分析报告。用户看到的是「分析成功」，而不是「取数失败」。
2. **资产负债表/利润表**：DB 报错、RLS 拒绝、事务问题全部显示为「本期科目余额全 0」，与「本期确实没有账务数据」无法区分。
3. **对比期**：`.await.ok()` 把上期/去年同期取数错误变成 `None`，报表直接少掉对比列，用户以为「上期无数据」。

服务层 `FinanceService::get_balance_sheet` 本身对「期间无数据」返回 `Ok(全 0 科目行)`、对「查询失败」返回 `Err`，语义是清楚的 —— 是 handler 把两者的区别抹掉了。

### 1.2 权限注解与运行时门禁三套口径

`report_center::create_routes()` 尾部统一挂：

```rust
.layer(axum::middleware::from_fn(
    topems_shared_auth::middleware::require_permission("finance:report:read"),
))
```

但 6 个操作的 utoipa 注解分别是：`finance:read` × 1（balance-sheet）、`= []` × 4（income-statement / cash-flow / financial-analysis / export）、`finance:report:read` × 1（comparative）。OpenAPI 上「无鉴权」的 4 个操作实际运行时要 `finance:report:read`，前端按文档生成客户端/做权限判断会得出错误结论。

## 2. 修复

1. **错误上抛**：三个 handler 的主表与对比期取数全部改成 `match ... Err(e) => return crate::shared::err_resp(TopemsError::internal("<上下文>", e))`，按路径给 10 个不同上下文（`finance.reports.enhanced_balance_sheet[.previous/.last_year]`、`...enhanced_income_statement[.previous]`、`...financial_analysis[.balance_sheet/.income_statement/.previous/.last_year_balance/.last_year_income]`），便于日志定位是哪一段取数失败。
2. **「无数据」语义不变**：期间没有账务数据时服务层仍返回 `Ok(空科目)`，报表照常 200，不制造 404。
3. **注解对齐**：6 个 `security(("BearerAuth" = [...]))` 统一为 `["finance:report:read"]`，与路由层 `require_permission` 一致。

## 3. 棘轮

`svc/finance/src/report_center_error_visibility_ratchet.rs`（5 条，已注册 `svc/finance/src/lib.rs`）：

1. `handlers_never_degrade_failed_queries_to_empty_reports`：禁止 `.unwrap_or_else(|_| empty_balance_sheet(` / `empty_income_statement(`。
2. `handlers_never_swallow_query_errors_with_await_ok`：禁止 `report_center.rs` 内出现 `.await.ok()`。
3. `handlers_propagate_errors_with_context`：10 个错误上下文必须都在，且 `err_resp(TopemsError::internal(` ≥ 10 处。
4. `ratio_and_analysis_still_compute_from_real_inputs_only`：禁止 `let balance_cur = empty_balance_sheet` 这类「先造空表再算比例」的绕法。
5. `utoipa_security_matches_router_gate`：报表中心 6 个 `security(("BearerAuth"` 行必须都是 `finance:report:read`，且数量为 6（新增操作漏标注会红）。

## 4. 验证

- `cargo test -p topems-finance --lib`：**1183 通过**（含 5 条新棘轮）。
- `cargo fmt --all` 已跑；`cargo clippy -p topems-finance --all-targets -- -D warnings` 干净。
- 行为差异只在失败路径：DB/RLS 错误从「200 + 全 0 报表」变成「500 + 上下文」，成功路径与「无数据」路径输出不变。

## 5. 未覆盖 / 已知边界

1. **没有运行期失败注入用例**：验证靠静态棘轮与单测，未在集成环境造 DB 错误断言 500（需要可控故障注入）。
2. **前端依赖 200 空报表的地方未逐一核对**：若某页面把「全 0」当正常态渲染，现在会收到 500 走错误分支（这正是本次想要的诚实化），但前端提示文案质量未在本批验收。
3. **导出/对比/现金流仍是 501**：`export_report_handler`、`get_comparative_report_handler`、`get_enhanced_cash_flow_handler` 诚实返回 501，未在本批改。

## 6. 门禁现状（本批实测）

- `perm-matrix`：本批不动门禁本身，仅把注解对齐到既有运行时口径，R1–R7 保持全 0。
- `openapi-gate` / `api-gate` / `contract-gate`：见提交时 pre-commit 结果（注解变更可能需要重生成 `docs/api/openapi.json`，本批按门禁要求处理）。
