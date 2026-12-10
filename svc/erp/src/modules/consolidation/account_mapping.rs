// 科目 → 报表项目映射（合并报表·单体归集）
//
// 背景：`get_company_financial_data` 曾返回 501，理由是「财务账簿尚无法人主体维度」。
// 但 `20261108140000_p2a_company_dimension.sql` 已给 `finance.core_finance_ledger`
// 补上 `company_id` 并 `SET NOT NULL`，数据层阻塞已解除，缺的只是这层映射与聚合。
//
// 设计原则：
//   1. 只按 `account_code` 前缀归类，不猜科目名称——名称各租户可自定义，码表遵循准则。
//   2. 映射优先取租户配置表 `erp.consolidation_account_mapping`；租户未配置时落到
//      本模块的 `default_rules()`（企业会计准则常用一级科目）。这样既能按租户调整，
//      又不至于开箱即错。
//   3. 遇到未登记的一级科目直接报错并列出，绝不静默归零：财务数字宁可失败也不许糊。
//
// 已知局限：
//   - 现金流量表三项无法从科目余额推导，返回 `null`（不是 0），见 `CompanyFinancialData`。
//   - 资产负债表按「期间累计」取数（`period <= 目标期间`），依赖期末结转把损益类
//     结平到权益；账套若无期初余额/年结数据，需后续接入期初余额表再校正。

use rust_decimal::Decimal;
use std::collections::BTreeSet;
use topems_shared_core::TopemsError;

/// 报表项目：与 `CompanyFinancialData` 的字段一一对应（现金流量三项除外）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FinField {
    /// 现金及现金等价物（流动资产子集，同时充当现金流量取数的科目集合来源）。
    Cash,
    CurrentAssets,
    NonCurrentAssets,
    CurrentLiabilities,
    NonCurrentLiabilities,
    PaidInCapital,
    CapitalReserve,
    SurplusReserve,
    UndistributedProfit,
    Revenue,
    OtherRevenue,
    CostOfGoodsSold,
    OtherCost,
    TaxesAndSurcharges,
    SellingExpense,
    AdminExpense,
    FinanceExpense,
    NonOperatingIncome,
    NonOperatingExpense,
    IncomeTaxExpense,
}

impl FinField {
    /// 配置表里存的字段名（snake_case），与 `CompanyFinancialData` 字段同名。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::CurrentAssets => "current_assets",
            Self::NonCurrentAssets => "non_current_assets",
            Self::CurrentLiabilities => "current_liabilities",
            Self::NonCurrentLiabilities => "non_current_liabilities",
            Self::PaidInCapital => "paid_in_capital",
            Self::CapitalReserve => "capital_reserve",
            Self::SurplusReserve => "surplus_reserve",
            Self::UndistributedProfit => "undistributed_profit",
            Self::Revenue => "revenue",
            Self::OtherRevenue => "other_revenue",
            Self::CostOfGoodsSold => "cost_of_goods_sold",
            Self::OtherCost => "other_cost",
            Self::TaxesAndSurcharges => "taxes_and_surcharges",
            Self::SellingExpense => "selling_expense",
            Self::AdminExpense => "admin_expense",
            Self::FinanceExpense => "finance_expense",
            Self::NonOperatingIncome => "non_operating_income",
            Self::NonOperatingExpense => "non_operating_expense",
            Self::IncomeTaxExpense => "income_tax_expense",
        }
    }

    pub fn from_code(value: &str) -> Option<Self> {
        Some(match value {
            "cash" => Self::Cash,
            "current_assets" => Self::CurrentAssets,
            "non_current_assets" => Self::NonCurrentAssets,
            "current_liabilities" => Self::CurrentLiabilities,
            "non_current_liabilities" => Self::NonCurrentLiabilities,
            "paid_in_capital" => Self::PaidInCapital,
            "capital_reserve" => Self::CapitalReserve,
            "surplus_reserve" => Self::SurplusReserve,
            "undistributed_profit" => Self::UndistributedProfit,
            "revenue" => Self::Revenue,
            "other_revenue" => Self::OtherRevenue,
            "cost_of_goods_sold" => Self::CostOfGoodsSold,
            "other_cost" => Self::OtherCost,
            "taxes_and_surcharges" => Self::TaxesAndSurcharges,
            "selling_expense" => Self::SellingExpense,
            "admin_expense" => Self::AdminExpense,
            "finance_expense" => Self::FinanceExpense,
            "non_operating_income" => Self::NonOperatingIncome,
            "non_operating_expense" => Self::NonOperatingExpense,
            "income_tax_expense" => Self::IncomeTaxExpense,
            _ => return None,
        })
    }
}

/// 科目类别：决定取数方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceSide {
    /// 资产类：借方余额为正
    Debit,
    /// 负债/权益类：贷方余额为正
    Credit,
    /// 备抵类（累计折旧、累计摊销、坏账准备等）：余额在贷方，按资产方向取数后自然为负
    ContraDebit,
}

impl BalanceSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
            Self::ContraDebit => "contra_debit",
        }
    }

    pub fn from_code(value: &str) -> Option<Self> {
        Some(match value {
            "debit" => Self::Debit,
            "credit" => Self::Credit,
            "contra_debit" | "contra" => Self::ContraDebit,
            _ => return None,
        })
    }
}

/// 一条科目规则（拥有所有权，便于来自配置表）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// 科目码前缀，命中的科目必须以此开头
    pub prefix: String,
    pub field: FinField,
    pub side: BalanceSide,
}

impl Rule {
    fn new(prefix: &str, field: FinField, side: BalanceSide) -> Self {
        Self {
            prefix: prefix.to_string(),
            field,
            side,
        }
    }
}

/// 默认映射（企业会计准则常用一级科目）。租户配置表为空时使用。
pub fn default_rules() -> Vec<Rule> {
    use BalanceSide::{ContraDebit, Credit, Debit};
    use FinField::*;
    vec![
        // —— 资产·流动（10xx–14xx）——
        Rule::new("1001", Cash, Debit),                // 库存现金
        Rule::new("1002", Cash, Debit),                // 银行存款
        Rule::new("1012", Cash, Debit),                // 其他货币资金
        Rule::new("1101", CurrentAssets, Debit),       // 交易性金融资产
        Rule::new("1121", CurrentAssets, Debit),       // 应收票据
        Rule::new("1122", CurrentAssets, Debit),       // 应收账款
        Rule::new("1123", CurrentAssets, Debit),       // 预付账款
        Rule::new("1131", CurrentAssets, Debit),       // 应收股利
        Rule::new("1132", CurrentAssets, Debit),       // 应收利息
        Rule::new("1221", CurrentAssets, Debit),       // 其他应收款
        Rule::new("1231", CurrentAssets, ContraDebit), // 坏账准备
        Rule::new("1401", CurrentAssets, Debit),       // 材料采购
        Rule::new("1402", CurrentAssets, Debit),       // 在途物资
        Rule::new("1403", CurrentAssets, Debit),       // 原材料
        Rule::new("1404", CurrentAssets, Debit),       // 材料成本差异
        Rule::new("1405", CurrentAssets, Debit),       // 库存商品
        Rule::new("1406", CurrentAssets, Debit),       // 发出商品
        Rule::new("1407", CurrentAssets, Debit),       // 商品进销差价
        Rule::new("1408", CurrentAssets, Debit),       // 委托加工物资
        Rule::new("1411", CurrentAssets, Debit),       // 周转材料
        Rule::new("1471", CurrentAssets, ContraDebit), // 存货跌价准备
        // —— 资产·非流动（15xx–18xx）——
        Rule::new("1501", NonCurrentAssets, Debit), // 持有至到期投资
        Rule::new("1511", NonCurrentAssets, Debit), // 长期股权投资
        Rule::new("1521", NonCurrentAssets, Debit), // 投资性房地产
        Rule::new("1601", NonCurrentAssets, Debit), // 固定资产
        Rule::new("1602", NonCurrentAssets, ContraDebit), // 累计折旧
        Rule::new("1604", NonCurrentAssets, Debit), // 在建工程
        Rule::new("1605", NonCurrentAssets, Debit), // 工程物资
        Rule::new("1606", NonCurrentAssets, Debit), // 固定资产清理
        Rule::new("1701", NonCurrentAssets, Debit), // 无形资产
        Rule::new("1702", NonCurrentAssets, ContraDebit), // 累计摊销
        Rule::new("1801", NonCurrentAssets, Debit), // 长期待摊费用
        Rule::new("1811", NonCurrentAssets, Debit), // 递延所得税资产
        // —— 负债·流动（20xx–22xx）——
        Rule::new("2001", CurrentLiabilities, Credit), // 短期借款
        Rule::new("2201", CurrentLiabilities, Credit), // 应付票据
        Rule::new("2202", CurrentLiabilities, Credit), // 应付账款
        Rule::new("2203", CurrentLiabilities, Credit), // 预收账款
        Rule::new("2211", CurrentLiabilities, Credit), // 应付职工薪酬
        Rule::new("2221", CurrentLiabilities, Credit), // 应交税费
        Rule::new("2231", CurrentLiabilities, Credit), // 应付利息
        Rule::new("2232", CurrentLiabilities, Credit), // 应付股利
        Rule::new("2241", CurrentLiabilities, Credit), // 其他应付款
        // —— 负债·非流动（25xx–28xx）——
        Rule::new("2501", NonCurrentLiabilities, Credit), // 长期借款
        Rule::new("2502", NonCurrentLiabilities, Credit), // 应付债券
        Rule::new("2701", NonCurrentLiabilities, Credit), // 长期应付款
        Rule::new("2801", NonCurrentLiabilities, Credit), // 递延所得税负债
        // —— 所有者权益（4xxx）——
        Rule::new("4001", PaidInCapital, Credit), // 实收资本
        Rule::new("4002", CapitalReserve, Credit), // 资本公积
        Rule::new("4101", SurplusReserve, Credit), // 盈余公积
        Rule::new("4104", UndistributedProfit, Credit), // 利润分配-未分配利润
        // —— 损益（6xxx）——
        Rule::new("6001", Revenue, Credit),        // 主营业务收入
        Rule::new("6051", OtherRevenue, Credit),   // 其他业务收入
        Rule::new("6401", CostOfGoodsSold, Debit), // 主营业务成本
        Rule::new("6402", OtherCost, Debit),       // 其他业务成本
        Rule::new("6403", TaxesAndSurcharges, Debit), // 税金及附加
        Rule::new("6601", SellingExpense, Debit),  // 销售费用
        Rule::new("6602", AdminExpense, Debit),    // 管理费用
        Rule::new("6603", FinanceExpense, Debit),  // 财务费用
        Rule::new("6701", NonOperatingIncome, Credit), // 营业外收入
        Rule::new("6711", NonOperatingExpense, Debit), // 营业外支出
        Rule::new("6801", IncomeTaxExpense, Debit), // 所得税费用
    ]
}

/// 从配置表行构造规则：`(account_prefix, report_field, balance_side)`。
///
/// 非法行不丢弃、不静默兜底，按 `prefix: 原因` 返回，调用方据此报配置错误。
pub fn rules_from_rows(rows: &[(String, String, String)]) -> (Vec<Rule>, Vec<String>) {
    let mut rules = Vec::new();
    let mut invalid = Vec::new();
    for (prefix, field, side) in rows {
        let Some(f) = FinField::from_code(field) else {
            invalid.push(format!("{prefix}: 未知报表项目 {field}"));
            continue;
        };
        let Some(s) = BalanceSide::from_code(side) else {
            invalid.push(format!("{prefix}: 未知取数方向 {side}"));
            continue;
        };
        if prefix.trim().is_empty() {
            invalid.push("空科目前缀".to_string());
            continue;
        }
        rules.push(Rule {
            prefix: prefix.trim().to_string(),
            field: f,
            side: s,
        });
    }
    (rules, invalid)
}

/// 一条科目发生额（来自 `finance.core_finance_ledger`）。
#[derive(Debug, Clone)]
pub struct LedgerRow {
    pub account_code: String,
    pub debit: Decimal,
    pub credit: Decimal,
}

/// 按 `account_code` 找规则：前缀最长匹配优先。
pub fn classify<'a>(code: &str, rules: &'a [Rule]) -> Option<&'a Rule> {
    let mut best: Option<&'a Rule> = None;
    for r in rules {
        if code.starts_with(r.prefix.as_str())
            && best.is_none_or(|b: &Rule| r.prefix.len() > b.prefix.len())
        {
            best = Some(r);
        }
    }
    best
}

/// 一个科目的净发生额（按规则方向取正）。
fn signed_amount(row: &LedgerRow, side: BalanceSide) -> Decimal {
    match side {
        BalanceSide::Debit => row.debit - row.credit,
        BalanceSide::Credit => row.credit - row.debit,
        // 备抵科目余额在贷方，按资产方向取数后符号自然为负
        BalanceSide::ContraDebit => row.debit - row.credit,
    }
}

/// 聚合结果：按报表项目的金额。
#[derive(Debug, Default, Clone)]
pub struct Aggregate {
    pub totals: std::collections::BTreeMap<FinField, Decimal>,
    pub unmapped: BTreeSet<String>,
    pub unmapped_amount: Decimal,
}

impl Aggregate {
    fn add(&mut self, field: FinField, amount: Decimal) {
        *self.totals.entry(field).or_insert(Decimal::ZERO) += amount;
    }

    pub fn get(&self, f: FinField) -> Decimal {
        self.totals.get(&f).copied().unwrap_or(Decimal::ZERO)
    }

    /// 合并另一份聚合（如损益科目与资产负债科目分别查询后汇总）。
    pub fn merge(&mut self, other: Aggregate) {
        for (field, amount) in other.totals {
            self.add(field, amount);
        }
        self.unmapped.extend(other.unmapped);
        self.unmapped_amount += other.unmapped_amount;
    }
}

/// 把一组科目发生额聚合到报表项目。
///
/// 未登记科目不会静默归零：记入 `unmapped`（按一级科目去重）并要求调用方报错。
pub fn aggregate(rows: &[LedgerRow], rules: &[Rule]) -> Aggregate {
    let mut agg = Aggregate::default();
    for row in rows {
        match classify(&row.account_code, rules) {
            Some(rule) => {
                let amount = signed_amount(row, rule.side);
                agg.add(rule.field, amount);
            }
            None => {
                let top = if row.account_code.len() >= 4 {
                    row.account_code[..4].to_string()
                } else {
                    row.account_code.clone()
                };
                agg.unmapped.insert(top);
                agg.unmapped_amount += row.debit.abs() + row.credit.abs();
            }
        }
    }
    agg
}

/// 由聚合结果推导报表金额（不含主体名等元信息）。
///
/// 计算链：资产/负债/权益按科目余额；利润表按「收入 − 成本 − 税金及附加 −
/// 三费 + 营业外收支 − 所得税」逐级推导。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Statements {
    pub current_assets: Decimal,
    pub non_current_assets: Decimal,
    pub total_assets: Decimal,
    pub current_liabilities: Decimal,
    pub non_current_liabilities: Decimal,
    pub total_liabilities: Decimal,
    pub paid_in_capital: Decimal,
    pub capital_reserve: Decimal,
    pub surplus_reserve: Decimal,
    pub undistributed_profit: Decimal,
    pub total_equity: Decimal,
    pub revenue: Decimal,
    pub cost_of_goods_sold: Decimal,
    pub gross_profit: Decimal,
    pub operating_profit: Decimal,
    pub profit_before_tax: Decimal,
    pub net_profit: Decimal,
}

pub fn derive(agg: &Aggregate) -> Statements {
    // 现金及现金等价物是流动资产的子集：科目可单独标 cash，但仍要计入流动资产。
    let current_assets = agg.get(FinField::CurrentAssets) + agg.get(FinField::Cash);
    let non_current_assets = agg.get(FinField::NonCurrentAssets);
    let total_assets = current_assets + non_current_assets;

    let current_liabilities = agg.get(FinField::CurrentLiabilities);
    let non_current_liabilities = agg.get(FinField::NonCurrentLiabilities);
    let total_liabilities = current_liabilities + non_current_liabilities;

    let paid_in_capital = agg.get(FinField::PaidInCapital);
    let capital_reserve = agg.get(FinField::CapitalReserve);
    let surplus_reserve = agg.get(FinField::SurplusReserve);
    let undistributed_profit = agg.get(FinField::UndistributedProfit);
    let total_equity = paid_in_capital + capital_reserve + surplus_reserve + undistributed_profit;

    let revenue = agg.get(FinField::Revenue) + agg.get(FinField::OtherRevenue);
    let cost_of_goods_sold = agg.get(FinField::CostOfGoodsSold) + agg.get(FinField::OtherCost);
    let gross_profit = revenue - cost_of_goods_sold;
    let operating_profit = gross_profit
        - agg.get(FinField::TaxesAndSurcharges)
        - agg.get(FinField::SellingExpense)
        - agg.get(FinField::AdminExpense)
        - agg.get(FinField::FinanceExpense);
    let profit_before_tax = operating_profit + agg.get(FinField::NonOperatingIncome)
        - agg.get(FinField::NonOperatingExpense);
    let net_profit = profit_before_tax - agg.get(FinField::IncomeTaxExpense);

    Statements {
        current_assets,
        non_current_assets,
        total_assets,
        current_liabilities,
        non_current_liabilities,
        total_liabilities,
        paid_in_capital,
        capital_reserve,
        surplus_reserve,
        undistributed_profit,
        total_equity,
        revenue,
        cost_of_goods_sold,
        gross_profit,
        operating_profit,
        profit_before_tax,
        net_profit,
    }
}

/// 未登记科目错误信息：列出科目码，便于财务补映射而不是逐条翻库。
pub fn unmapped_error(agg: &Aggregate) -> Option<String> {
    if agg.unmapped.is_empty() {
        return None;
    }
    let codes: Vec<String> = agg.unmapped.iter().cloned().collect();
    Some(format!(
        "存在未登记合并报表映射的科目（一级码）：{}。请在合并报表科目映射配置中补齐后重试",
        codes.join(", ")
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn row(code: &str, debit: i64, credit: i64) -> LedgerRow {
        LedgerRow {
            account_code: code.to_string(),
            debit: Decimal::from(debit),
            credit: Decimal::from(credit),
        }
    }

    #[test]
    fn classifies_by_longest_prefix() {
        let rules = default_rules();
        // 1602 累计折旧必须命中备抵，而不是 1601 固定资产
        let r = classify("1602", &rules).unwrap();
        assert_eq!(r.field, FinField::NonCurrentAssets);
        assert_eq!(r.side, BalanceSide::ContraDebit);
        let r = classify("1601001", &rules).unwrap();
        assert_eq!(r.prefix, "1601");
    }

    #[test]
    fn unknown_account_is_reported_not_swallowed() {
        let agg = aggregate(&[row("9999", 100, 0)], &default_rules());
        assert!(agg.unmapped.contains("9999"));
        assert!(agg.totals.is_empty());
        assert!(unmapped_error(&agg).unwrap().contains("9999"));
    }

    #[test]
    fn balance_sheet_sides_are_sign_correct() {
        let rows = [
            row("1001", 500, 0),  // 现金 500
            row("1601", 1000, 0), // 固定资产 1000
            row("1602", 0, 200),  // 累计折旧 200（备抵，取负）
            row("2202", 0, 300),  // 应付账款 300（贷方为正）
            row("4001", 0, 400),  // 实收资本 400
        ];
        let s = derive(&aggregate(&rows, &default_rules()));
        assert_eq!(s.current_assets, Decimal::from(500));
        assert_eq!(s.non_current_assets, Decimal::from(800)); // 1000 - 200
        assert_eq!(s.total_assets, Decimal::from(1300));
        assert_eq!(s.total_liabilities, Decimal::from(300));
        assert_eq!(s.total_equity, Decimal::from(400));
    }

    #[test]
    fn income_statement_chain() {
        let rows = [
            row("6001", 0, 1000), // 主营收入 1000
            row("6401", 600, 0),  // 主营成本 600
            row("6403", 30, 0),   // 税金及附加 30
            row("6601", 20, 0),
            row("6602", 50, 0),
            row("6603", 10, 0),
            row("6701", 0, 5),
            row("6711", 15, 0),
            row("6801", 60, 0),
        ];
        let s = derive(&aggregate(&rows, &default_rules()));
        assert_eq!(s.revenue, Decimal::from(1000));
        assert_eq!(s.cost_of_goods_sold, Decimal::from(600));
        assert_eq!(s.gross_profit, Decimal::from(400));
        assert_eq!(s.operating_profit, Decimal::from(290)); // 400-30-20-50-10
        assert_eq!(s.profit_before_tax, Decimal::from(280)); // 290+5-15
        assert_eq!(s.net_profit, Decimal::from(220)); // 280-60
    }

    #[test]
    fn tenant_config_overrides_defaults() {
        // 租户把 6601 归到「其他业务成本」，默认表里是销售费用
        let rows = vec![(
            "6601".to_string(),
            "other_cost".to_string(),
            "debit".to_string(),
        )];
        let (rules, invalid) = rules_from_rows(&rows);
        assert!(invalid.is_empty());
        let agg = aggregate(&[row("6601", 100, 0)], &rules);
        assert_eq!(agg.get(FinField::OtherCost), Decimal::from(100));
        assert_eq!(agg.get(FinField::SellingExpense), Decimal::ZERO);
    }

    #[test]
    fn invalid_config_rows_are_reported() {
        let rows = vec![
            (
                "6601".to_string(),
                "unknown_field".to_string(),
                "debit".to_string(),
            ),
            (
                "7000".to_string(),
                "revenue".to_string(),
                "sideways".to_string(),
            ),
        ];
        let (rules, invalid) = rules_from_rows(&rows);
        assert!(rules.is_empty());
        assert_eq!(invalid.len(), 2);
        assert!(invalid[0].contains("unknown_field"));
    }
}

/// 读取租户科目映射（配置优先，空表回落准则默认表）。
///
/// 同一份规则既用于利润/资产负债归类，也用于现金流量取数的科目集合，
/// 避免「资产负债表按配置走、现金流量还写死 1001/1002」的两套口径。
pub async fn load_rules(conn: &mut sqlx::PgConnection) -> Result<Vec<Rule>, TopemsError> {
    let mapping_rows: Vec<(String, String, String)> = sqlx::query_as(
        r#"
        SELECT account_prefix, report_field, balance_side
        FROM erp.consolidation_account_mapping
        WHERE deleted_at IS NULL
          AND enabled
        ORDER BY account_prefix
        "#,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;

    let (rules, invalid_rules) = rules_from_rows(&mapping_rows);
    if !invalid_rules.is_empty() {
        return Err(TopemsError::BusinessLogic(format!(
            "合并报表科目映射配置存在非法行：{}",
            invalid_rules.join("；")
        )));
    }
    Ok(if rules.is_empty() {
        default_rules()
    } else {
        rules
    })
}

/// 现金流量取数用的科目前缀（`LIKE` 模式）。
///
/// 租户一条 cash 规则都没配时回落到准则默认的三个现金科目——否则老租户会在
/// 升级后突然「没有现金行」，合并现金流量表永久不可用。
pub fn cash_patterns(rules: &[Rule]) -> Vec<String> {
    let configured: Vec<String> = rules
        .iter()
        .filter(|r| r.field == FinField::Cash)
        .map(|r| format!("{}%", r.prefix))
        .collect();
    if configured.is_empty() {
        return vec![
            "1001%".to_string(),
            "1002%".to_string(),
            "1012%".to_string(),
        ];
    }
    configured
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod cash_pattern_tests {
    use super::{cash_patterns, default_rules, BalanceSide, FinField, Rule};

    #[test]
    fn default_rules_yield_three_cash_prefixes() {
        let patterns = cash_patterns(&default_rules());
        assert_eq!(patterns, vec!["1001%", "1002%", "1012%"]);
    }

    #[test]
    fn tenant_override_replaces_defaults() {
        let rules = vec![Rule {
            prefix: "1009".to_string(),
            field: FinField::Cash,
            side: BalanceSide::Debit,
        }];
        assert_eq!(cash_patterns(&rules), vec!["1009%"]);
    }

    #[test]
    fn no_cash_rule_falls_back_to_defaults() {
        let rules = vec![Rule {
            prefix: "1122".to_string(),
            field: FinField::CurrentAssets,
            side: BalanceSide::Debit,
        }];
        assert_eq!(cash_patterns(&rules), vec!["1001%", "1002%", "1012%"]);
    }

    #[test]
    fn cash_field_parses_from_config() {
        assert_eq!(FinField::from_code("cash"), Some(FinField::Cash));
        assert_eq!(FinField::Cash.as_str(), "cash");
    }
}
