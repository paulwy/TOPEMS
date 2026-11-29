//! 棘轮：finance 报表中心的「取数失败」不得被洗成全 0 报表 + 200 成功。
//!
//! 背景（B384）：`report_center.rs` 的三个增强报表 handler 曾用
//! `unwrap_or_else(|_| empty_balance_sheet(&period))` / `empty_income_statement(...)`
//! 和 `.await.ok()` 把 DB/RLS/权限错误降级成全 0 报表，再回 `200 查询成功`：
//! 前端拿到的是「本期资产负债全 0、利润全 0、分析结论照常输出」，
//! 与「本期确实没有账务数据」无法区分 —— 属最危险的一类假成功
//! （财务分析的结论甚至是拿全 0 算出来的）。
//!
//! 现在三个 handler（enhanced balance-sheet / enhanced income-statement /
//! financial-analysis）的主表和对比期取数都改为 `match ... Err(e) => return err_resp(internal)`。
//! 本棘轮盯住：这两个降级写法一旦被加回来就红。

const REPORT_CENTER: &str = include_str!("modules/report_center.rs");

#[test]
fn handlers_never_degrade_failed_queries_to_empty_reports() {
    for forbidden in [
        ".unwrap_or_else(|_| empty_balance_sheet(",
        ".unwrap_or_else(|_| empty_income_statement(",
    ] {
        assert!(
            !REPORT_CENTER.contains(forbidden),
            "报表取数失败不得降级成空报表（{forbidden}）：必须 return err_resp(TopemsError::internal(..))"
        );
    }
}

#[test]
fn handlers_never_swallow_query_errors_with_await_ok() {
    assert!(
        !REPORT_CENTER.contains(".await.ok()"),
        "报表取数不得用 `.await.ok()` 吞错（None 会被渲染成「无对比期/无数据」），必须上抛"
    );
}

#[test]
fn handlers_propagate_errors_with_context() {
    // 三个 handler 的每条取数路径都要有带上下文的 internal 包装
    for ctx in [
        "finance.reports.enhanced_balance_sheet",
        "finance.reports.enhanced_balance_sheet.previous",
        "finance.reports.enhanced_balance_sheet.last_year",
        "finance.reports.enhanced_income_statement",
        "finance.reports.enhanced_income_statement.previous",
        "finance.reports.financial_analysis.balance_sheet",
        "finance.reports.financial_analysis.income_statement",
        "finance.reports.financial_analysis.previous",
        "finance.reports.financial_analysis.last_year_balance",
        "finance.reports.financial_analysis.last_year_income",
    ] {
        let needle = format!("\"{ctx}\"");
        assert!(
            REPORT_CENTER.contains(&needle),
            "缺少取数失败的带上下文包装：{ctx}"
        );
    }
    let propagated = REPORT_CENTER
        .matches("err_resp(TopemsError::internal(")
        .count();
    assert!(
        propagated >= 10,
        "报表取数失败的上抛点只找到 {propagated} 处（应 >= 10）"
    );
}

#[test]
fn ratio_and_analysis_still_compute_from_real_inputs_only() {
    // 防「曲线救国」：不许在 handler 里直接构造空报表再喂给分析
    assert!(
        !REPORT_CENTER.contains("let balance_cur = empty_balance_sheet"),
        "financial-analysis 不得用空资产负债表演算比例"
    );
    assert!(
        !REPORT_CENTER.contains("let income_cur = empty_income_statement"),
        "financial-analysis 不得用空利润表演算比例"
    );
}

#[test]
fn utoipa_security_matches_router_gate() {
    // 路由层统一挂 require_permission("finance:report:read")（见 create_routes 尾部注释），
    // 注解必须与运行时一致：曾经 4 个 handler 写 `= []`（文档上等于「无鉴权」），
    // 另 1 个写 `finance:read`，与真实门禁三套口径。
    let mut checked = 0;
    for line in REPORT_CENTER.lines() {
        if !line.contains("security((\"BearerAuth\"") {
            continue;
        }
        checked += 1;
        assert!(
            line.contains("\"finance:report:read\""),
            "报表中心 utoipa security 必须与路由层门禁一致（finance:report:read），实际：{line}"
        );
    }
    assert_eq!(
        checked, 6,
        "报表中心应有 6 个带 security 的操作（balance-sheet/income-statement/cash-flow/financial-analysis/comparative/export），实际 {checked}"
    );
}
