//! 棘轮：finance 不得再把「提交事务 / 读作用域 / 源单金额查询」的失败吞掉。
//!
//! 背景（B389）：`svc/finance` 全量 80 处 `let _ = <scope>.commit().await;`，失败一律静默：
//! - 写路径（`decision_v60` 12、`risk_v59` 16、`financial_reports` 15、`treasury_v58` 11、
//!   `risk_v54` 9、`voucher_template` 2、`voucher_template_entries` 2、`audit_v52` 1、
//!   `mod.rs` 1）提交失败仍回「成功」，前端以为已落库；
//! - 看板统计 helper 把「作用域创建失败 / 查询失败 / 提交失败」三种情况全洗成 `0`，
//!   页面呈现「全 0 看板」看起来像正常业务数据；
//! - `period_net_total` 同样失败回零，同比/环比/趋势整张报表按 0 展示；
//! - `check_velocity` 失败回 `0.0`，风控据此判定「无异常」，等于静默放行；
//! - `update_reconcile_item` 连订单聚合 `execute` 的结果都丢掉，明细改了、订单总额没改还回成功；
//! - `resolve_source_amounts` 查询失败/未知 `source_type` 时按 `1000.00` 伪造金额，
//!   预览与**真实生成凭证**共用这条路径，会落下假金额凭证。
//!
//! 现全部改为显式失败（`?` / `match` 后回 500 或 400 + `error!` 日志），凭证生成对缺金额源单逐条拒绝。
//! 本棘轮把这些口径钉死。

const FINANCE_MODULES: &[(&str, &str)] = &[
    ("modules/audit_v52.rs", include_str!("modules/audit_v52.rs")),
    (
        "modules/decision_v60.rs",
        include_str!("modules/decision_v60.rs"),
    ),
    (
        "modules/financial_reports.rs",
        include_str!("modules/financial_reports.rs"),
    ),
    ("modules/mod.rs", include_str!("modules/mod.rs")),
    (
        "modules/reconcile_orders.rs",
        include_str!("modules/reconcile_orders.rs"),
    ),
    ("modules/risk_v54.rs", include_str!("modules/risk_v54.rs")),
    ("modules/risk_v59.rs", include_str!("modules/risk_v59.rs")),
    (
        "modules/treasury_v58.rs",
        include_str!("modules/treasury_v58.rs"),
    ),
    (
        "modules/voucher_template.rs",
        include_str!("modules/voucher_template.rs"),
    ),
    (
        "modules/voucher_template_entries.rs",
        include_str!("modules/voucher_template_entries.rs"),
    ),
];

const AUDIT_V52: &str = include_str!("modules/audit_v52.rs");
const FINANCIAL_REPORTS: &str = include_str!("modules/financial_reports.rs");
const MOD_RS: &str = include_str!("modules/mod.rs");
const RECONCILE_ORDERS: &str = include_str!("modules/reconcile_orders.rs");
const RISK_V54: &str = include_str!("modules/risk_v54.rs");
const VOUCHER_TEMPLATE: &str = include_str!("modules/voucher_template.rs");

/// 全量口径：finance 任何模块都不允许再出现 `let _ = <scope>.commit().await;`。
#[test]
fn no_module_swallows_commit_failure() {
    for (name, src) in FINANCE_MODULES {
        for (idx, line) in src.lines().enumerate() {
            let trimmed = line.trim_start();
            // 注释里提到历史写法是允许的（本批证据文档/注释会引用），只拦真实代码
            if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with('*') {
                continue;
            }
            assert!(
                !(trimmed.contains("let _ =") && trimmed.contains("commit().await")),
                "{name}:{} 仍在吞提交失败：{line}",
                idx + 1
            );
        }
    }
}

/// 看板统计 helper 必须回 `Result`，不能把失败洗成 0（页面会显示「全 0 看板」）。
#[test]
fn dashboard_helpers_surface_query_failures() {
    assert_eq!(
        MOD_RS.matches(") -> Result<i64, sqlx::Error> {").count(),
        1,
        "看板统计 helper（dashboard_scalar）必须返回 Result<i64, sqlx::Error>"
    );
    assert!(
        MOD_RS.contains("财务看板统计失败"),
        "看板取数失败必须显形（缺少「财务看板统计失败」文案）"
    );
    assert!(
        !MOD_RS.contains("return 0;\n    };"),
        "看板 helper 不得在作用域创建失败时 return 0"
    );
    assert!(
        !MOD_RS.contains("Err(_) => 0,"),
        "看板 helper 不得把查询/提交失败映射成 0"
    );
    assert!(
        MOD_RS.contains("SUM(GREATEST(amount - COALESCE(received_amount, 0), 0))"),
        "逾期应收必须按净额（单据金额扣减已收）计入，不得按全额高估"
    );
    assert!(
        MOD_RS.contains("SUM(GREATEST(amount - COALESCE(paid_amount, 0), 0))"),
        "逾期应付必须按净额（单据金额扣减已付）计入，不得按全额高估"
    );
}

/// 报表期间汇总失败必须显形，不能整张报表按 0 展示。
#[test]
fn report_period_totals_surface_failures() {
    assert!(
        FINANCIAL_REPORTS.contains(") -> Result<(Decimal, Decimal, Decimal), sqlx::Error> {"),
        "period_net_total 必须返回 Result<(Decimal, Decimal, Decimal), sqlx::Error>"
    );
    assert!(
        FINANCIAL_REPORTS.contains("报表期间汇总失败"),
        "期间汇总失败必须显形（缺少「报表期间汇总失败」文案）"
    );
    assert!(
        !FINANCIAL_REPORTS.contains("Err(_) => (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO)"),
        "period_net_total 不得把失败映射成全 0"
    );
}

/// 风控速度检查失败不得按 0 分静默放行。
#[test]
fn velocity_check_surfaces_failures() {
    assert!(
        RISK_V54.contains(") -> Result<f64, sqlx::Error> {"),
        "check_velocity 必须返回 Result<f64, sqlx::Error>"
    );
    assert!(
        !RISK_V54.contains("Err(_) => return 0.0"),
        "check_velocity 不得在作用域创建失败时 return 0.0"
    );
    assert!(
        RISK_V54.contains("rule.threshold).await?"),
        "check_velocity 的调用点必须 `?` 上抛"
    );
}

/// 对账明细更新不得丢掉订单聚合写入/提交的失败。
#[test]
fn reconcile_aggregate_update_is_not_discarded() {
    assert!(
        RECONCILE_ORDERS.contains("重算对账订单聚合金额失败"),
        "订单聚合 execute 失败必须显形"
    );
    assert!(
        RECONCILE_ORDERS.contains("提交对账订单聚合作用域失败"),
        "订单聚合 commit 失败必须显形"
    );
}

/// 凭证生成不得再用 1000.00 伪造源单金额；预览兜底必须点名。
#[test]
fn voucher_generation_never_fabricates_source_amount() {
    for required in [
        "fallback_amount_ids",
        "拒绝按默认金额生成凭证",
        ") -> Result<std::collections::HashMap<String, Option<Decimal>>, (u16, String)> {",
        "未知的 source_type",
    ] {
        assert!(
            VOUCHER_TEMPLATE.contains(required),
            "凭证生成必须显式处理源单金额（缺少 `{required}`）"
        );
    }
    for forbidden in [
        "unwrap_or(default)",
        "使用默认金额 1000.00 兜底",
        "使用默认金额 1000.00；支持值",
    ] {
        assert!(
            !VOUCHER_TEMPLATE.contains(forbidden),
            "凭证生成不得再伪造金额（发现 `{forbidden}`）"
        );
    }
}

/// 调度器读路径失败不得静默空转。
#[test]
fn audit_scheduler_logs_read_failures() {
    assert!(
        AUDIT_V52.contains("调度器查询待审计租户失败")
            && AUDIT_V52.contains("调度器读作用域提交失败"),
        "auto_audit_scheduler 的查询/提交失败必须记 error 日志"
    );
    assert!(
        !AUDIT_V52.contains(
            ".fetch_all(&mut scope)\n                .await\n                .unwrap_or_default();"
        ),
        "调度器查询不得用 unwrap_or_default 静默吞错"
    );
}
