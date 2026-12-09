// 科目 → 报表项目映射（合并报表 P1·单体归集）
//
// 背景：`get_company_financial_data` 曾返回 501，理由是「财务账簿尚无法人主体维度」。
// 但 `20261108140000_p2a_company_dimension.sql` 已给 `finance.core_finance_ledger`
// 补上 `company_id` 并 `SET NOT NULL`，数据层阻塞已解除，缺的只是这层映射与聚合。
//
// 设计原则：
//   1. 只按 `account_code` 前缀归类，不猜科目名称——名称各租户可自定义，码表遵循准则。
//   2. 映射表集中在本模块，新增/调整科目只改这里，不改 SQL。
//   3. 遇到未登记的一级科目直接报错并列出，绝不静默归零：财务数字宁可失败也不许糊。
//
// 已知局限（P1 明确不做，留给后续期次）：
//   - 现金流量表三项（经营/投资/筹资）无法从科目余额直接推导，本模块统一置 0，
//     并在返回值备注里说明；等现金流量表取数口径确定后再接。
//   - 资产负债表按「期间累计」取数（`period <= 目标期间`），依赖期末结转把损益类
//     结平到权益；若某租户不做年结，需要改用 `erp.opening_balances` 做期初加总。

use rust_decimal::Decimal;
use std::collections::BTreeSet;

/// 报表项目：与 `CompanyFinancialData` 的字段一一对应（现金流量三项除外）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FinField {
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

/// 科目类别：决定「借方为正」还是「贷方为正」，以及是否作为备抵项取负。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceSide {
    /// 资产类：借方余额为正
    Debit,
    /// 负债/权益类：贷方余额为正
    Credit,
    /// 备抵类（累计折旧、累计摊销、坏账准备等）：按资产方向取数但符号取反
    ContraDebit,
}

/// 一条科目规则。
#[derive(Debug, Clone, Copy)]
pub struct AccountRule {
    /// 一级科目码（4 位），命中的科目必须以此开头
    pub prefix: &'static str,
    pub field: FinField,
    pub side: BalanceSide,
}

/// 默认科目映射（企业会计准则常用科目）。
///
/// 顺序有意义：先匹配更长的前缀（如 `1602` 累计折旧 vs `1601` 固定资产），
/// 因此查表时按 prefix 长度倒序匹配。
pub const DEFAULT_RULES: &[AccountRule] = &[
    // —— 资产·流动（10xx–14xx）——
    AccountRule {
        prefix: "1001",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 库存现金
    AccountRule {
        prefix: "1002",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 银行存款
    AccountRule {
        prefix: "1012",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 其他货币资金
    AccountRule {
        prefix: "1101",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 交易性金融资产
    AccountRule {
        prefix: "1121",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 应收票据
    AccountRule {
        prefix: "1122",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 应收账款
    AccountRule {
        prefix: "1123",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 预付账款
    AccountRule {
        prefix: "1131",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 应收股利
    AccountRule {
        prefix: "1132",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 应收利息
    AccountRule {
        prefix: "1221",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 其他应收款
    AccountRule {
        prefix: "1231",
        field: FinField::CurrentAssets,
        side: BalanceSide::ContraDebit,
    }, // 坏账准备
    AccountRule {
        prefix: "1401",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 材料采购
    AccountRule {
        prefix: "1402",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 在途物资
    AccountRule {
        prefix: "1403",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 原材料
    AccountRule {
        prefix: "1404",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 材料成本差异
    AccountRule {
        prefix: "1405",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 库存商品
    AccountRule {
        prefix: "1406",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 发出商品
    AccountRule {
        prefix: "1407",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 商品进销差价
    AccountRule {
        prefix: "1408",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 委托加工物资
    AccountRule {
        prefix: "1411",
        field: FinField::CurrentAssets,
        side: BalanceSide::Debit,
    }, // 周转材料
    AccountRule {
        prefix: "1471",
        field: FinField::CurrentAssets,
        side: BalanceSide::ContraDebit,
    }, // 存货跌价准备
    // —— 资产·非流动（15xx–18xx）——
    AccountRule {
        prefix: "1501",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 持有至到期投资
    AccountRule {
        prefix: "1511",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 长期股权投资
    AccountRule {
        prefix: "1521",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 投资性房地产
    AccountRule {
        prefix: "1601",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 固定资产
    AccountRule {
        prefix: "1602",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::ContraDebit,
    }, // 累计折旧
    AccountRule {
        prefix: "1604",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 在建工程
    AccountRule {
        prefix: "1605",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 工程物资
    AccountRule {
        prefix: "1606",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 固定资产清理
    AccountRule {
        prefix: "1701",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 无形资产
    AccountRule {
        prefix: "1702",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::ContraDebit,
    }, // 累计摊销
    AccountRule {
        prefix: "1801",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 长期待摊费用
    AccountRule {
        prefix: "1811",
        field: FinField::NonCurrentAssets,
        side: BalanceSide::Debit,
    }, // 递延所得税资产
    // —— 负债·流动（20xx–22xx）——
    AccountRule {
        prefix: "2001",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 短期借款
    AccountRule {
        prefix: "2201",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付票据
    AccountRule {
        prefix: "2202",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付账款
    AccountRule {
        prefix: "2203",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 预收账款
    AccountRule {
        prefix: "2211",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付职工薪酬
    AccountRule {
        prefix: "2221",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应交税费
    AccountRule {
        prefix: "2231",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付利息
    AccountRule {
        prefix: "2232",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付股利
    AccountRule {
        prefix: "2241",
        field: FinField::CurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 其他应付款
    // —— 负债·非流动（25xx–28xx）——
    AccountRule {
        prefix: "2501",
        field: FinField::NonCurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 长期借款
    AccountRule {
        prefix: "2502",
        field: FinField::NonCurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 应付债券
    AccountRule {
        prefix: "2701",
        field: FinField::NonCurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 长期应付款
    AccountRule {
        prefix: "2801",
        field: FinField::NonCurrentLiabilities,
        side: BalanceSide::Credit,
    }, // 递延所得税负债
    // —— 所有者权益（4xxx）——
    AccountRule {
        prefix: "4001",
        field: FinField::PaidInCapital,
        side: BalanceSide::Credit,
    }, // 实收资本
    AccountRule {
        prefix: "4002",
        field: FinField::CapitalReserve,
        side: BalanceSide::Credit,
    }, // 资本公积
    AccountRule {
        prefix: "4101",
        field: FinField::SurplusReserve,
        side: BalanceSide::Credit,
    }, // 盈余公积
    AccountRule {
        prefix: "4104",
        field: FinField::UndistributedProfit,
        side: BalanceSide::Credit,
    }, // 利润分配-未分配利润
    // —— 损益（6xxx）——
    AccountRule {
        prefix: "6001",
        field: FinField::Revenue,
        side: BalanceSide::Credit,
    }, // 主营业务收入
    AccountRule {
        prefix: "6051",
        field: FinField::OtherRevenue,
        side: BalanceSide::Credit,
    }, // 其他业务收入
    AccountRule {
        prefix: "6401",
        field: FinField::CostOfGoodsSold,
        side: BalanceSide::Debit,
    }, // 主营业务成本
    AccountRule {
        prefix: "6402",
        field: FinField::OtherCost,
        side: BalanceSide::Debit,
    }, // 其他业务成本
    AccountRule {
        prefix: "6403",
        field: FinField::TaxesAndSurcharges,
        side: BalanceSide::Debit,
    }, // 税金及附加
    AccountRule {
        prefix: "6601",
        field: FinField::SellingExpense,
        side: BalanceSide::Debit,
    }, // 销售费用
    AccountRule {
        prefix: "6602",
        field: FinField::AdminExpense,
        side: BalanceSide::Debit,
    }, // 管理费用
    AccountRule {
        prefix: "6603",
        field: FinField::FinanceExpense,
        side: BalanceSide::Debit,
    }, // 财务费用
    AccountRule {
        prefix: "6701",
        field: FinField::NonOperatingIncome,
        side: BalanceSide::Credit,
    }, // 营业外收入
    AccountRule {
        prefix: "6711",
        field: FinField::NonOperatingExpense,
        side: BalanceSide::Debit,
    }, // 营业外支出
    AccountRule {
        prefix: "6801",
        field: FinField::IncomeTaxExpense,
        side: BalanceSide::Debit,
    }, // 所得税费用
];

/// 一条科目发生额（来自 `finance.core_finance_ledger`）。
#[derive(Debug, Clone)]
pub struct LedgerRow {
    pub account_code: String,
    pub debit: Decimal,
    pub credit: Decimal,
}

/// 按 `account_code` 找规则：前缀最长匹配优先。
pub fn classify<'a>(code: &str, rules: &'a [AccountRule]) -> Option<&'a AccountRule> {
    let mut best: Option<&'a AccountRule> = None;
    for r in rules {
        if code.starts_with(r.prefix)
            && best.is_none_or(|b: &AccountRule| r.prefix.len() > b.prefix.len())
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
}

/// 把一组科目发生额聚合到报表项目。
///
/// 未登记科目不会静默归零：记入 `unmapped`（按一级科目去重）并要求调用方报错。
pub fn aggregate(rows: &[LedgerRow], rules: &[AccountRule]) -> Aggregate {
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

/// 由聚合结果推导 `CompanyFinancialData` 的金额部分（不含主体名等元信息）。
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
    let current_assets = agg.get(FinField::CurrentAssets);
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
        "存在未登记合并报表映射的科目（一级码）：{}。请在 account_mapping.rs 的 DEFAULT_RULES 补齐后重试",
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
        // 1602 累计折旧必须命中备抵，而不是 1601 固定资产
        let r = classify("1602", DEFAULT_RULES).unwrap();
        assert_eq!(r.field, FinField::NonCurrentAssets);
        assert_eq!(r.side, BalanceSide::ContraDebit);
        let r = classify("1601001", DEFAULT_RULES).unwrap();
        assert_eq!(r.prefix, "1601");
    }

    #[test]
    fn unknown_account_is_reported_not_swallowed() {
        let agg = aggregate(&[row("9999", 100, 0)], DEFAULT_RULES);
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
        let s = derive(&aggregate(&rows, DEFAULT_RULES));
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
        let s = derive(&aggregate(&rows, DEFAULT_RULES));
        assert_eq!(s.revenue, Decimal::from(1000));
        assert_eq!(s.cost_of_goods_sold, Decimal::from(600));
        assert_eq!(s.gross_profit, Decimal::from(400));
        assert_eq!(s.operating_profit, Decimal::from(290)); // 400-30-20-50-10
        assert_eq!(s.profit_before_tax, Decimal::from(280)); // 290+5-15
        assert_eq!(s.net_profit, Decimal::from(220)); // 280-60
    }
}
