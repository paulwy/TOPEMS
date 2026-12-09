//! 单体财务取数（合并报表共用的唯一入口）
//!
//! 口径（与 `docs/architecture/consolidation-report-generation.md` 一致）：
//! - 资产负债表 = 年首期初余额（`finance.opening_balances`, period=YYYY01）+ 本年 1/2/4 类发生额；
//! - 损益表 = 本年 6 类发生额（年初至期末）；
//! - 科目映射优先租户配置表，空表回落准则默认表；
//! - 有本年之前凭证却无年初期初余额 → 业务错误（不静默少算资产）；
//! - 未登记科目 → 业务错误并列出科目码。
//!
//! 单点实现的目的：`get_company_financial_data` 与合并汇总 `generate_report` 必须
//! 用同一套算法，否则单体数与合并数会互相打架，且两处口径漂移极难排查。

use rust_decimal::Decimal;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use crate::models::consolidation::CompanyFinancialData;

use super::account_mapping;

fn decimal_to_f64(d: Decimal) -> f64 {
    d.to_string().parse::<f64>().unwrap_or_default()
}

/// 计算某主体某期末的单体报表数。
///
/// `period`、`year_from` 由调用方给定（yyyyMM），便于合并汇总对同一期间批量取数。
pub async fn compute(
    txn: &mut sqlx::PgConnection,
    company_id: Uuid,
    period: &str,
    year_from: &str,
) -> Result<CompanyFinancialData, TopemsError> {
    let opening_period = format!("{}01", &period[..4]);

    let company_name: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT name FROM hrm.companies WHERE id = $1 AND deleted_at IS NULL",
        "hrm"
    ))
    .bind(company_id)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;
    let Some(company_name) = company_name else {
        return Err(TopemsError::ResourceNotFound("公司不存在".to_string()));
    };

    // 跨年历史检测：有本年之前的 1/2/4 类凭证，却没有年初期初余额 → 明确报错。
    let prior_year_rows: i64 = sqlx::query_scalar(only_own_schema_query!(
        "erp",
        r#"
        SELECT COUNT(*)
        FROM finance.core_finance_ledger
        WHERE company_id = $1
          AND deleted_at IS NULL
          AND period < $2
          AND account_code ~ '^[124]'
        "#,
        "finance"
    ))
    .bind(company_id)
    .bind(year_from)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    let opening_rows: Vec<(String, Decimal, Decimal)> = sqlx::query_as(only_own_schema_query!(
        "erp",
        r#"
        SELECT subject_code,
               COALESCE(SUM(debit_balance), 0)  AS debit,
               COALESCE(SUM(credit_balance), 0) AS credit
        FROM finance.opening_balances
        WHERE company_id = $1
          AND period = $2
          AND deleted_at IS NULL
        GROUP BY subject_code
        "#,
        "finance"
    ))
    .bind(company_id)
    .bind(&opening_period)
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    if prior_year_rows > 0 && opening_rows.is_empty() {
        return Err(TopemsError::BusinessLogic(format!(
            "主体「{company_name}」存在 {} 年之前的历史凭证，但未录入 {opening_period} 期初余额。\
             请先在财务-期初余额录入后再生成报表，否则资产负债会被少算",
            &period[..4]
        )));
    }

    let balance_rows: Vec<(String, Decimal, Decimal)> = sqlx::query_as(only_own_schema_query!(
        "erp",
        r#"
        SELECT account_code,
               COALESCE(SUM(debit), 0)  AS debit,
               COALESCE(SUM(credit), 0) AS credit
        FROM finance.core_finance_ledger
        WHERE company_id = $1
          AND deleted_at IS NULL
          AND period >= $2
          AND period <= $3
          AND account_code ~ '^[124]'
        GROUP BY account_code
        "#,
        "finance"
    ))
    .bind(company_id)
    .bind(year_from)
    .bind(period)
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    let pnl_rows: Vec<(String, Decimal, Decimal)> = sqlx::query_as(only_own_schema_query!(
        "erp",
        r#"
        SELECT account_code,
               COALESCE(SUM(debit), 0)  AS debit,
               COALESCE(SUM(credit), 0) AS credit
        FROM finance.core_finance_ledger
        WHERE company_id = $1
          AND deleted_at IS NULL
          AND period >= $2
          AND period <= $3
          AND account_code ~ '^6'
        GROUP BY account_code
        "#,
        "finance"
    ))
    .bind(company_id)
    .bind(year_from)
    .bind(period)
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    let mapping_rows: Vec<(String, String, String)> = sqlx::query_as(
        r#"
        SELECT account_prefix, report_field, balance_side
        FROM erp.consolidation_account_mapping
        WHERE deleted_at IS NULL
          AND enabled
        ORDER BY account_prefix
        "#,
    )
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    let (rules, invalid_rules) = account_mapping::rules_from_rows(&mapping_rows);
    if !invalid_rules.is_empty() {
        return Err(TopemsError::BusinessLogic(format!(
            "合并报表科目映射配置存在非法行：{}",
            invalid_rules.join("；")
        )));
    }
    let rules = if rules.is_empty() {
        account_mapping::default_rules()
    } else {
        rules
    };

    let to_rows = |rows: &[(String, Decimal, Decimal)]| -> Vec<account_mapping::LedgerRow> {
        rows.iter()
            .map(|(code, debit, credit)| account_mapping::LedgerRow {
                account_code: code.clone(),
                debit: *debit,
                credit: *credit,
            })
            .collect()
    };

    let mut agg = account_mapping::aggregate(&to_rows(&opening_rows), &rules);
    agg.merge(account_mapping::aggregate(&to_rows(&balance_rows), &rules));
    agg.merge(account_mapping::aggregate(&to_rows(&pnl_rows), &rules));

    if let Some(msg) = account_mapping::unmapped_error(&agg) {
        return Err(TopemsError::BusinessLogic(msg));
    }

    let st = account_mapping::derive(&agg);
    let f = decimal_to_f64;

    Ok(CompanyFinancialData {
        company_id,
        company_name,
        period: period.to_string(),
        current_assets: f(st.current_assets),
        non_current_assets: f(st.non_current_assets),
        total_assets: f(st.total_assets),
        current_liabilities: f(st.current_liabilities),
        non_current_liabilities: f(st.non_current_liabilities),
        total_liabilities: f(st.total_liabilities),
        paid_in_capital: f(st.paid_in_capital),
        capital_reserve: f(st.capital_reserve),
        surplus_reserve: f(st.surplus_reserve),
        undistributed_profit: f(st.undistributed_profit),
        total_equity: f(st.total_equity),
        revenue: f(st.revenue),
        cost_of_goods_sold: f(st.cost_of_goods_sold),
        gross_profit: f(st.gross_profit),
        operating_profit: f(st.operating_profit),
        profit_before_tax: f(st.profit_before_tax),
        net_profit: f(st.net_profit),
        // 现金流量三项必须依赖凭证行的现金流量项目标记，未接入前返回 null（不是 0）。
        operating_cash_flow: None,
        investing_cash_flow: None,
        financing_cash_flow: None,
        net_cash_flow: None,
    })
}
