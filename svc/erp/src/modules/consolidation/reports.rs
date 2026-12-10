use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use rust_decimal::Decimal;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::models::consolidation::*;
use crate::modules::consolidation_report_approval_status::ConsolidationReportApprovalStatus;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

use super::account_mapping;
use super::common::{
    call_finance_core_approval, log_audit, require_action_permission, ConsolidationListParams,
};
use super::ApiState;
use topems_shared_boundary::only_own_schema_query;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/reports",
    tag = "Consolidation",
    responses((status = 200, description = "获取合并报表列表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn list_reports(
    State(_state): State<ApiState>,
    Query(params): Query<ConsolidationListParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<ConsolidationReport>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();

    let result = sqlx::query_as::<_, ConsolidationReport>(
        r#"
        SELECT cr.*, cs.name as scope_name
        FROM erp.consolidation_reports cr
        LEFT JOIN erp.consolidation_scopes cs ON cs.id = cr.scope_id
        WHERE ($1::uuid IS NULL OR cr.scope_id = $1)
          AND ($2::text IS NULL OR cr.report_type = $2)
          AND ($3::text IS NULL OR cr.period >= $3)
          AND ($4::text IS NULL OR cr.period <= $4)
        ORDER BY cr.created_at DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(params.scope_id)
    .bind(&params.report_type)
    .bind(&params.period_from)
    .bind(&params.period_to)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(reports) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM erp.consolidation_reports
                WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR scope_id = $1)
                  AND ($2::text IS NULL OR report_type = $2)
                  AND ($3::text IS NULL OR period >= $3)
                  AND ($4::text IS NULL OR period <= $4)
                "#,
            )
            .bind(params.scope_id)
            .bind(&params.report_type)
            .bind(&params.period_from)
            .bind(&params.period_to)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);
            ApiResponse::success(
                PaginatedResponse::new(reports, total, page, page_size),
                "获取合并报表列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取合并报表列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取合并报表列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/reports/{reportId}",
    tag = "Consolidation",
    params(("reportId" = String, Path, description = "报表ID")),
    responses((status = 200, description = "获取合并报表详情成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_report(
    State(_state): State<ApiState>,
    Path(report_id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ConsolidationReport> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    match sqlx::query_as::<_, ConsolidationReport>(
        r#"
        SELECT cr.*, cs.name as scope_name
        FROM erp.consolidation_reports cr
        LEFT JOIN erp.consolidation_scopes cs ON cs.id = cr.scope_id
        WHERE cr.id = $1
        "#,
    )
    .bind(report_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(report)) => ApiResponse::success(report, "获取合并报表成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("合并报表不存在".to_string())),
        Err(e) => {
            tracing::error!("获取合并报表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取合并报表失败".to_string()))
        }
    }
}

// 未接入，不进 OpenAPI：handler 保留（返回 501），但该路径被
// /erp/consolidation/reports/{reportId} 的 GET/DELETE 抢占，POST 永远不会命中，
// 文档声明它等于承诺一个取不到的端点。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:consolidation-report:write"])),
    path = "/erp/consolidation/reports/generate",
    tag = "Consolidation",
    request_body = GenerateConsolidationReportRequest,
    responses(
        (status = 200, description = "合并报表已生成", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数校验失败"),
        (status = 404, description = "合并范围不存在"),
    )
)]
pub async fn generate_report(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<GenerateConsolidationReportRequest>,
) -> ApiResponse<ConsolidationReport> {
    if let Err(e) = require_action_permission(&claims, "erp:consolidation-report:write") {
        return e.0;
    }

    let Some((period_month, period_ledger, year, month, quarter)) = normalize_period(&req.period)
    else {
        return ApiResponse::bad_request("period 需为 YYYY-MM 或 YYYYMM 格式");
    };
    let report_type = req.report_type.trim();
    if !matches!(
        report_type,
        "balance_sheet" | "income_statement" | "cash_flow_statement" | "combined"
    ) {
        return ApiResponse::bad_request(
            "report_type 仅支持 balance_sheet / income_statement / cash_flow_statement / combined",
        );
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };

    // 1) 合并范围：取架构配置，主体清单与持股比例都在这里，不从公司关系表反推。
    let scope: Option<(String, Option<Uuid>)> = match sqlx::query_as(
        "SELECT name, tenant_id FROM erp.consolidation_scopes WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(req.scope_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "读取合并范围失败");
            return ApiResponse::from(TopemsError::Internal("读取合并范围失败".to_string()));
        }
    };
    let Some((scope_name, scope_tenant)) = scope else {
        return ApiResponse::from(TopemsError::ResourceNotFound("合并范围不存在".to_string()));
    };

    let companies: Vec<(Uuid, String, Decimal, Decimal, bool)> = match sqlx::query_as(
        r#"
        SELECT company_id,
               COALESCE(company_name, ''),
               ownership_percentage,
               consolidation_percentage,
               is_parent
        FROM erp.consolidation_scope_companies
        WHERE scope_id = $1
          AND deleted_at IS NULL
        ORDER BY is_parent DESC, company_name
        "#,
    )
    .bind(req.scope_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "读取合并范围主体失败");
            return ApiResponse::from(TopemsError::Internal("读取合并范围主体失败".to_string()));
        }
    };
    if companies.is_empty() {
        return ApiResponse::from(TopemsError::BusinessLogic(
            "合并范围内没有主体，请先在合并范围配置子公司".to_string(),
        ));
    }

    // 2) 逐主体取数：与单体接口共用 financials::compute，口径不会漂移。
    let year_from = format!("{year}01");
    let mut per_company = Vec::with_capacity(companies.len());
    for (company_id, _company_name, ownership, _consolidation, is_parent) in &companies {
        match super::financials::compute(&mut **txn, *company_id, &period_ledger, &year_from).await
        {
            Ok(data) => per_company.push((data, *ownership, *is_parent)),
            Err(e) => {
                // 单体取数失败必须整体失败：合并数由各单体相加而来，缺一家就是错数。
                tracing::error!(error = %e, %company_id, "合并汇总单体取数失败");
                return ApiResponse::from(e);
            }
        }
    }

    let f = |v: f64| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO);
    let mut total_assets = Decimal::ZERO;
    let mut total_liabilities = Decimal::ZERO;
    let mut total_equity = Decimal::ZERO;
    let mut current_assets = Decimal::ZERO;
    let mut non_current_assets = Decimal::ZERO;
    let mut current_liabilities = Decimal::ZERO;
    let mut non_current_liabilities = Decimal::ZERO;
    let mut revenue = Decimal::ZERO;
    let mut cogs = Decimal::ZERO;
    let mut gross_profit = Decimal::ZERO;
    let mut operating_profit = Decimal::ZERO;
    let mut profit_before_tax = Decimal::ZERO;
    let mut net_profit = Decimal::ZERO;
    let mut minority_interest = Decimal::ZERO;

    for (data, ownership, is_parent) in &per_company {
        total_assets += f(data.total_assets);
        total_liabilities += f(data.total_liabilities);
        total_equity += f(data.total_equity);
        current_assets += f(data.current_assets);
        non_current_assets += f(data.non_current_assets);
        current_liabilities += f(data.current_liabilities);
        non_current_liabilities += f(data.non_current_liabilities);
        revenue += f(data.revenue);
        cogs += f(data.cost_of_goods_sold);
        gross_profit += f(data.gross_profit);
        operating_profit += f(data.operating_profit);
        profit_before_tax += f(data.profit_before_tax);
        let np = f(data.net_profit);
        net_profit += np;

        // 少数股东损益 = 子公司净利润 × 少数股东持股比例（仅非母公司主体）。
        if !is_parent {
            let own = *ownership;
            if own < Decimal::from(100u32) {
                let minority_ratio = (Decimal::from(100u32) - own) / Decimal::from(100u32);
                minority_interest += np * minority_ratio;
            }
        }
    }
    let parent_net_profit = net_profit - minority_interest;
    let company_count = i32::try_from(per_company.len()).unwrap_or(i32::MAX);

    // 3) 内部交易抵消（本期）。eliminated 状态说明凭证已入账、账里已经净过，
    //    再扣一次就是重复抵消，所以只取 confirmed。
    let scope_ids: Vec<Uuid> = companies.iter().map(|(id, ..)| *id).collect();

    // 现金流量：三项与净额共用同一完整性判定——任一主体缺一项，整张现金流量表不出数。
    // 这里不做内部现金往来抵消（集团内划转在合并层面应当抵消，但需要交易号级依据，
    // 属下一期；本期只保证「单体打标 → 合并按主体加总」这一步不错）。
    let mut cash = CashFlowTotals::default();
    let mut cash_buckets: std::collections::BTreeMap<Uuid, [Decimal; 3]> =
        std::collections::BTreeMap::new();
    for (data, _, _) in &per_company {
        cash.add(data);
        if let (Some(o), Some(i), Some(fi)) = (
            data.operating_cash_flow,
            data.investing_cash_flow,
            data.financing_cash_flow,
        ) {
            let f = |v: f64| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO);
            cash_buckets.insert(data.company_id, [f(o), f(i), f(fi)]);
        }
    }
    if report_type == "cash_flow_statement" && !cash.complete {
        // 现金科目集合与资产负债表同源：这里是给错误消息用的计数，不另立一套前缀。
        let cash_patterns = match account_mapping::load_rules(&mut **txn).await {
            Ok(rules) => account_mapping::cash_patterns(&rules),
            Err(e) => return ApiResponse::from(e),
        };
        let (total_rows, untagged) = match count_cash_rows(
            &mut **txn,
            &scope_ids,
            &cash_patterns,
            &year_from,
            &period_ledger,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        };
        let reason = if total_rows == 0 {
            "本期合并范围内没有现金类科目凭证行，无法证明现金流量完整性".to_string()
        } else {
            format!("存在 {untagged} 笔现金类科目凭证行未打现金流量项目标记（共 {total_rows} 笔）")
        };
        return ApiResponse::from(TopemsError::BusinessLogic(format!(
            "现金流量数据不完整：{reason}；请补齐凭证的现金流量项目标记后再生成现金流量表"
        )));
    }
    let current_elim =
        match query_eliminations(&mut **txn, &period_month, &period_ledger, &scope_ids).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        };
    if cash.complete && !current_elim.cash_transfers.is_empty() {
        let mut sums = [cash.operating, cash.investing, cash.financing];
        apply_cash_transfers(&current_elim.cash_transfers, &cash_buckets, &mut sums);
        cash.operating = sums[0];
        cash.investing = sums[1];
        cash.financing = sums[2];
    }

    let applied_income = current_elim.income.min(revenue).min(cogs);
    let applied_balance = current_elim
        .current
        .min(current_assets)
        .min(current_liabilities);
    revenue -= applied_income;
    cogs -= applied_income;
    current_assets -= applied_balance;
    total_assets -= applied_balance;
    current_liabilities -= applied_balance;
    total_liabilities -= applied_balance;
    let eliminated_company_count = i32::try_from(current_elim.pairs.len()).unwrap_or(i32::MAX);

    // 4) 上期比较数：合并报表没有可比数基本没法读，所以缺省就算；显式 false 才跳过。
    let with_prior = req.include_prior_period.unwrap_or(true);
    let prior_period_month = format!("{}-{:02}", year - 1, month);
    let prior_period_ledger = format!("{}{:02}", year - 1, month);
    let prior_year_from = format!("{}01", year - 1);
    let mut prior = None;
    if with_prior {
        let mut pt = PriorTotals::default();
        for (company_id, _name, ownership, _consolidation, is_parent) in &companies {
            // 本年之前没有凭证 → 该主体上年不存在，比较数就是 0，不必硬算期初。
            let has_history: i64 = match sqlx::query_scalar(only_own_schema_query!(
                "erp",
                "SELECT COUNT(*) FROM finance.core_finance_ledger \
                 WHERE company_id = $1 AND deleted_at IS NULL AND period < $2",
                "finance"
            ))
            .bind(company_id)
            .bind(&year_from)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, %company_id, "检查上期历史失败");
                    return ApiResponse::from(TopemsError::Internal(
                        "检查上期历史失败".to_string(),
                    ));
                }
            };
            if has_history == 0 {
                continue;
            }
            match super::financials::compute(
                &mut **txn,
                *company_id,
                &prior_period_ledger,
                &prior_year_from,
            )
            .await
            {
                Ok(data) => {
                    pt.add(&data);
                    // 少数股东损益上期同口径：非母公司主体净利润 × 少数股东比例。
                    if !is_parent && *ownership < Decimal::from(100u32) {
                        let ratio = (Decimal::from(100u32) - *ownership) / Decimal::from(100u32);
                        let np = Decimal::from_f64_retain(data.net_profit).unwrap_or(Decimal::ZERO);
                        pt.minority_interest += np * ratio;
                    }
                }
                Err(e) => {
                    tracing::error!(error = %e, %company_id, "上期比较数取数失败");
                    return ApiResponse::from(e);
                }
            }
        }
        // 上期同样做抵消：抵消口径与本期一致，否则本期/上期不可比。
        let prior_elim = match query_eliminations(
            &mut **txn,
            &prior_period_month,
            &prior_period_ledger,
            &scope_ids,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        };
        pt.eliminate(&prior_elim);
        prior = Some(pt);
    }

    // 4) 落库：状态 draft + approval pending，金额全部来自真实汇总（无 rand、无占位）。
    let tenant_id = scope_tenant.or_else(|| {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    });
    let generated_by = Uuid::parse_str(&claims.sub).ok();
    let report_no = format!(
        "CR-{}-{}",
        period_ledger,
        &Uuid::new_v4().simple().to_string()[..8]
    );

    let insert = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO erp.consolidation_reports
            (tenant_id, report_no, report_type, scope_id, scope_name, period, year, month, quarter,
             status, approval_status, company_count, eliminated_company_count,
             total_assets, total_liabilities, total_equity,
             total_revenue, total_profit, net_profit, minority_interest, parent_net_profit,
             generated_at, generated_by)
        VALUES
            ($1::uuid, $2, $3, $4::uuid, $5, $6, $7, $8, $9,
             'draft', 'pending', $10, $11,
             $12::numeric, $13::numeric, $14::numeric,
             $15::numeric, $16::numeric, $17::numeric, $18::numeric, $19::numeric,
             now(), $20::uuid)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(&report_no)
    .bind(report_type)
    .bind(req.scope_id)
    .bind(&scope_name)
    .bind(&period_month)
    .bind(year)
    .bind(month)
    .bind(quarter)
    .bind(company_count)
    .bind(eliminated_company_count)
    .bind(total_assets)
    .bind(total_liabilities)
    .bind(total_equity)
    .bind(revenue)
    .bind(profit_before_tax)
    .bind(net_profit)
    .bind(minority_interest)
    .bind(parent_net_profit)
    .bind(generated_by)
    .fetch_one(&mut **txn)
    .await;

    let report_id = match insert {
        Ok(id) => id,
        Err(e) => {
            tracing::error!(error = %e, "写入合并报表主行失败");
            return ApiResponse::from(TopemsError::Internal("写入合并报表失败".to_string()));
        }
    };

    // 4) 行项目：每个项目带主体分解，便于审计「这个合并数是怎么加出来的」。
    let breakdown = |pick: &dyn Fn(&CompanyFinancialData) -> f64| -> serde_json::Value {
        serde_json::Value::Array(
            per_company
                .iter()
                .map(|(d, _, _)| {
                    serde_json::json!({
                        "company_id": d.company_id,
                        "company_name": d.company_name,
                        "value": pick(d),
                    })
                })
                .collect(),
        )
    };
    let mut lines: Vec<(&str, &str, Decimal, serde_json::Value)> = Vec::new();
    if matches!(report_type, "balance_sheet" | "combined") {
        lines.push((
            "BS001",
            "资产总额",
            total_assets,
            breakdown(&|d| d.total_assets),
        ));
        lines.push((
            "BS002",
            "流动资产",
            current_assets,
            breakdown(&|d| d.current_assets),
        ));
        lines.push((
            "BS003",
            "非流动资产",
            non_current_assets,
            breakdown(&|d| d.non_current_assets),
        ));
        lines.push((
            "BS004",
            "负债总额",
            total_liabilities,
            breakdown(&|d| d.total_liabilities),
        ));
        lines.push((
            "BS005",
            "流动负债",
            current_liabilities,
            breakdown(&|d| d.current_liabilities),
        ));
        lines.push((
            "BS006",
            "非流动负债",
            non_current_liabilities,
            breakdown(&|d| d.non_current_liabilities),
        ));
        lines.push((
            "BS007",
            "所有者权益",
            total_equity,
            breakdown(&|d| d.total_equity),
        ));
    }
    if matches!(report_type, "income_statement" | "combined") {
        lines.push(("IS001", "营业收入", revenue, breakdown(&|d| d.revenue)));
        lines.push((
            "IS002",
            "营业成本",
            cogs,
            breakdown(&|d| d.cost_of_goods_sold),
        ));
        lines.push((
            "IS003",
            "毛利",
            gross_profit,
            breakdown(&|d| d.gross_profit),
        ));
        lines.push((
            "IS004",
            "营业利润",
            operating_profit,
            breakdown(&|d| d.operating_profit),
        ));
        lines.push((
            "IS005",
            "利润总额",
            profit_before_tax,
            breakdown(&|d| d.profit_before_tax),
        ));
        lines.push(("IS006", "净利润", net_profit, breakdown(&|d| d.net_profit)));
        lines.push((
            "IS007",
            "少数股东损益",
            minority_interest,
            serde_json::json!([]),
        ));
        lines.push((
            "IS008",
            "归属于母公司净利润",
            parent_net_profit,
            serde_json::json!([]),
        ));
    }

    // 现金流量行：只在数据完整时写行项目。缺失时整表不出（cash_flow_statement 直接报错，
    // combined 保留 BS/IS 但不写 CF 行），绝不写 0 冒充「无流量」。
    if matches!(report_type, "cash_flow_statement" | "combined") && cash.complete {
        lines.push((
            "CF001",
            "经营活动现金流量净额",
            cash.operating,
            breakdown(&|d| d.operating_cash_flow.unwrap_or(0.0)),
        ));
        lines.push((
            "CF002",
            "投资活动现金流量净额",
            cash.investing,
            breakdown(&|d| d.investing_cash_flow.unwrap_or(0.0)),
        ));
        lines.push((
            "CF003",
            "筹资活动现金流量净额",
            cash.financing,
            breakdown(&|d| d.financing_cash_flow.unwrap_or(0.0)),
        ));
        lines.push((
            "CF004",
            "现金及现金等价物净增加额",
            cash.operating + cash.investing + cash.financing,
            serde_json::json!([]),
        ));
    }

    // 抵消明细挂到被扣减的行上，审计时能逐笔追到是哪几笔内部交易抵掉的。
    let elimination_detail = |code: &str| -> serde_json::Value {
        let (bucket, applied, items) = match code {
            "BS002" | "BS005" => (
                "current_account",
                applied_balance,
                &current_elim.balance_items,
            ),
            "IS001" | "IS002" => ("sale_purchase", applied_income, &current_elim.income_items),
            _ => return serde_json::Value::Array(Vec::new()),
        };
        if items.is_empty() {
            return serde_json::Value::Array(Vec::new());
        }
        serde_json::json!({
            "bucket": bucket,
            "applied": applied.to_string(),
            "items": items,
        })
    };

    // 上期比较数按同一个行项目码取；上期缺失（本年是首个会计年度）时保持 NULL，
    // 不写 0 —— 「没有上期」和「上期是 0」必须能区分。
    let prior_value = |code: &str| -> Option<Decimal> {
        let p = prior.as_ref()?;
        // 上期现金流量同样按完整性判定：上期缺标记就留 NULL，不与本期数据拼读。
        if matches!(code, "CF001" | "CF002" | "CF003" | "CF004")
            && (p.cash_companies == 0 || p.cash_incomplete)
        {
            return None;
        }
        Some(match code {
            "BS001" => p.total_assets,
            "BS002" => p.current_assets,
            "BS003" => p.non_current_assets,
            "BS004" => p.total_liabilities,
            "BS005" => p.current_liabilities,
            "BS006" => p.non_current_liabilities,
            "BS007" => p.total_equity,
            "IS001" => p.revenue,
            "IS002" => p.cogs,
            "IS003" => p.gross_profit,
            "IS004" => p.operating_profit,
            "IS005" => p.profit_before_tax,
            "IS006" => p.net_profit,
            "IS007" => p.minority_interest,
            "IS008" => p.net_profit - p.minority_interest,
            "CF001" => p.cash_operating,
            "CF002" => p.cash_investing,
            "CF003" => p.cash_financing,
            "CF004" => p.cash_operating + p.cash_investing + p.cash_financing,
            _ => return None,
        })
    };

    for (idx, (code, name, amount, detail)) in lines.iter().enumerate() {
        let line_no = i32::try_from(idx + 1).unwrap_or(i32::MAX);
        if let Err(e) = sqlx::query(
            r#"
            INSERT INTO erp.consolidation_report_lines
                (tenant_id, report_id, line_no, item_code, item_name, item_level,
                 current_period, prior_period, company_breakdown, elimination_breakdown)
            VALUES ($1::uuid, $2::uuid, $3, $4, $5, 1, $6::numeric, $7::numeric, $8, $9)
            "#,
        )
        .bind(tenant_id)
        .bind(report_id)
        .bind(line_no)
        .bind(code)
        .bind(name)
        .bind(*amount)
        .bind(prior_value(code))
        .bind(detail.clone())
        .bind(elimination_detail(code))
        .execute(&mut **txn)
        .await
        {
            tracing::error!(error = %e, "写入合并报表行项目失败");
            return ApiResponse::from(TopemsError::Internal("写入合并报表行项目失败".to_string()));
        }
    }

    match sqlx::query_as::<_, ConsolidationReport>(
        r#"
        SELECT cr.*, cs.name as scope_name
        FROM erp.consolidation_reports cr
        LEFT JOIN erp.consolidation_scopes cs ON cs.id = cr.scope_id
        WHERE cr.id = $1
        "#,
    )
    .bind(report_id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(report) => ApiResponse::success(report, "合并报表已生成"),
        Err(e) => {
            tracing::error!(error = %e, "回读合并报表失败");
            ApiResponse::from(TopemsError::Internal("回读合并报表失败".to_string()))
        }
    }
}

/// 一期内部交易的抵消效应，本期与上期比较数共用同一套取数与归类。
#[derive(Default)]
struct EliminationEffect {
    income: Decimal,
    current: Decimal,
    income_items: Vec<serde_json::Value>,
    balance_items: Vec<serde_json::Value>,
    pairs: std::collections::BTreeSet<(Uuid, Uuid)>,
    /// 资金划转：只影响合并现金流量表，不碰资产负债表与损益表。
    cash_transfers: Vec<CashTransfer>,
}

/// 现金流量三项的下标固定，避免用字符串到处 match。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CashActivity {
    Operating,
    Investing,
    Financing,
}

impl CashActivity {
    fn index(self) -> usize {
        match self {
            Self::Operating => 0,
            Self::Investing => 1,
            Self::Financing => 2,
        }
    }

    fn from_tag(value: &str) -> Option<Self> {
        match value {
            "operating" => Some(Self::Operating),
            "investing" => Some(Self::Investing),
            "financing" => Some(Self::Financing),
            _ => None,
        }
    }
}

/// 一笔已确认的内部资金划转。
#[derive(Debug, Clone)]
struct CashTransfer {
    from: Uuid,
    to: Uuid,
    amount: Decimal,
    activity: CashActivity,
}

/// 内部资金划转在合并层面要双向冲回：付款方少一笔流出、收款方少一笔流入。
///
/// 单边封顶，避免「内部划转金额大于该主体该活动净流量」时把合并数冲成反向流量：
/// 真实的净流量最多只有那么多，多出来的部分本来就不是划转造成的。
fn apply_cash_transfers(
    transfers: &[CashTransfer],
    buckets: &std::collections::BTreeMap<Uuid, [Decimal; 3]>,
    sums: &mut [Decimal; 3],
) {
    for t in transfers {
        let idx = t.activity.index();
        // index() 由枚举映射到 0..=2，但 clippy 无法证明数组长度，用 get 避免直接下标 panic。
        if let Some(from_bucket) = buckets.get(&t.from) {
            if let (Some(&outflow_src), Some(sum)) = (from_bucket.get(idx), sums.get_mut(idx)) {
                let outflow = (-outflow_src).max(Decimal::ZERO);
                *sum += outflow.min(t.amount);
            }
        }
        if let Some(to_bucket) = buckets.get(&t.to) {
            if let (Some(&inflow_src), Some(sum)) = (to_bucket.get(idx), sums.get_mut(idx)) {
                let inflow = inflow_src.max(Decimal::ZERO);
                *sum -= inflow.min(t.amount);
            }
        }
    }
}

/// 现金流量表的「缺失显式」：出错时要说清是「没有现金行」还是「几笔没打标」，
/// 否则用户只看到一个 null，不知道该补哪张凭证。
async fn count_cash_rows(
    txn: &mut sqlx::PgConnection,
    scope_ids: &[Uuid],
    cash_patterns: &[String],
    year_from: &str,
    period: &str,
) -> Result<(i64, i64), TopemsError> {
    let row: (i64, i64) = sqlx::query_as(only_own_schema_query!(
        "erp",
        r#"
        SELECT COUNT(*), COUNT(*) FILTER (WHERE l.cash_flow_item IS NULL)
        FROM finance.core_finance_ledger l
        WHERE l.company_id = ANY($1)
          AND l.deleted_at IS NULL
          AND l.period >= $2
          AND l.period <= $3
          AND l.account_code LIKE ANY($4::text[])
        "#,
        "finance"
    ))
    .bind(scope_ids)
    .bind(year_from)
    .bind(period)
    .bind(cash_patterns)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(e.to_string()))?;
    Ok(row)
}

async fn query_eliminations(
    txn: &mut sqlx::PgConnection,
    period_month: &str,
    period_ledger: &str,
    scope_ids: &[Uuid],
) -> Result<EliminationEffect, TopemsError> {
    let rows: Vec<(String, String, Decimal, Uuid, Uuid, Option<String>)> = sqlx::query_as(
        r#"
        SELECT transaction_no, transaction_type, amount, from_company_id, to_company_id,
               cash_flow_item
        FROM erp.internal_transactions
        WHERE deleted_at IS NULL
          AND elimination_status = 'confirmed'
          AND (period = $1 OR period = $2)
          AND from_company_id = ANY($3)
          AND to_company_id = ANY($3)
        ORDER BY transaction_no
        "#,
    )
    .bind(period_month)
    .bind(period_ledger)
    .bind(scope_ids)
    .fetch_all(txn)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "读取内部交易失败");
        TopemsError::Internal("读取内部交易失败".to_string())
    })?;

    let mut effect = EliminationEffect::default();
    for (no, ty, amount, from, to, tag) in &rows {
        let item = serde_json::json!({
            "transaction_no": no,
            "transaction_type": ty,
            "from_company_id": from,
            "to_company_id": to,
            "amount": amount.to_string(),
        });
        match EliminationBucket::of(ty) {
            Some(EliminationBucket::IncomeStatement) => {
                effect.income += *amount;
                effect.income_items.push(item);
            }
            Some(EliminationBucket::BalanceSheet) => {
                effect.current += *amount;
                effect.balance_items.push(item);
            }
            // 资金划转不进资产负债表/损益表，只在现金流量表里对冲。
            None if ty == "cash_transfer" => {
                let Some(activity) = tag.as_deref().and_then(CashActivity::from_tag) else {
                    tracing::error!(transaction_no = %no, "资金划转缺少现金流量项目");
                    return Err(TopemsError::BusinessLogic(format!(
                        "内部资金划转 {no} 未指定 cash_flow_item（operating/investing/financing），                         无法在合并现金流量表中抵消"
                    )));
                };
                effect.cash_transfers.push(CashTransfer {
                    from: *from,
                    to: *to,
                    amount: *amount,
                    activity,
                });
                effect.pairs.insert((*from, *to));
                continue;
            }
            // 类型是封闭集合（内部交易表只允许 current_account / sale_purchase），
            // 出现别的值说明数据被绕过接口写入，必须显式报错而不是猜。
            None => {
                tracing::error!(transaction_no = %no, transaction_type = %ty, "内部交易类型不可归类");
                return Err(TopemsError::BusinessLogic(format!(
                    "内部交易 {no} 的类型 `{ty}` 无法归类为往来或购销，请先修正数据再生成合并报表"
                )));
            }
        }
        effect.pairs.insert((*from, *to));
    }
    Ok(effect)
}

/// 合并现金流量的三项加总。完整性是「与」：任一主体缺一项就整张表不出。
#[derive(Default)]
struct CashFlowTotals {
    operating: Decimal,
    investing: Decimal,
    financing: Decimal,
    /// 参与过加总的主体数；0 表示没有主体，视同不完整。
    companies: usize,
    /// 首个主体进场即置 true，遇到缺失项才落回 false。
    complete: bool,
}

impl CashFlowTotals {
    fn add(&mut self, d: &CompanyFinancialData) {
        if self.companies == 0 {
            self.complete = true;
        }
        self.companies += 1;
        match (
            d.operating_cash_flow,
            d.investing_cash_flow,
            d.financing_cash_flow,
        ) {
            (Some(o), Some(i), Some(f)) => {
                let to_decimal = |v: f64| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO);
                self.operating += to_decimal(o);
                self.investing += to_decimal(i);
                self.financing += to_decimal(f);
            }
            _ => self.complete = false,
        }
    }
}

/// 上期比较数：与本期同口径加总，再按同一抵消规则扣减。
#[derive(Default)]
struct PriorTotals {
    total_assets: Decimal,
    current_assets: Decimal,
    non_current_assets: Decimal,
    total_liabilities: Decimal,
    current_liabilities: Decimal,
    non_current_liabilities: Decimal,
    total_equity: Decimal,
    revenue: Decimal,
    cogs: Decimal,
    gross_profit: Decimal,
    operating_profit: Decimal,
    profit_before_tax: Decimal,
    net_profit: Decimal,
    minority_interest: Decimal,
    /// 上期现金流量三项；`cash_companies == 0` 或 `cash_incomplete` 时比较数留 NULL。
    cash_operating: Decimal,
    cash_investing: Decimal,
    cash_financing: Decimal,
    cash_companies: usize,
    cash_incomplete: bool,
    /// 上期各主体的现金流量三项，仅用于内部划转抵消的封顶判断。
    cash_buckets: std::collections::BTreeMap<Uuid, [Decimal; 3]>,
}

impl PriorTotals {
    fn add(&mut self, d: &CompanyFinancialData) {
        let f = |v: f64| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO);
        self.total_assets += f(d.total_assets);
        self.current_assets += f(d.current_assets);
        self.non_current_assets += f(d.non_current_assets);
        self.total_liabilities += f(d.total_liabilities);
        self.current_liabilities += f(d.current_liabilities);
        self.non_current_liabilities += f(d.non_current_liabilities);
        self.total_equity += f(d.total_equity);
        self.revenue += f(d.revenue);
        self.cogs += f(d.cost_of_goods_sold);
        self.gross_profit += f(d.gross_profit);
        self.operating_profit += f(d.operating_profit);
        self.profit_before_tax += f(d.profit_before_tax);
        self.net_profit += f(d.net_profit);

        // 上期现金流同样按完整性累计：任一主体缺项，整列比较数都不出。
        self.cash_companies += 1;
        match (
            d.operating_cash_flow,
            d.investing_cash_flow,
            d.financing_cash_flow,
        ) {
            (Some(o), Some(i), Some(fi)) => {
                self.cash_operating += f(o);
                self.cash_investing += f(i);
                self.cash_financing += f(fi);
                self.cash_buckets.insert(d.company_id, [f(o), f(i), f(fi)]);
            }
            _ => self.cash_incomplete = true,
        }
    }

    fn eliminate(&mut self, effect: &EliminationEffect) {
        let income = effect.income.min(self.revenue).min(self.cogs);
        let current = effect
            .current
            .min(self.current_assets)
            .min(self.current_liabilities);
        self.revenue -= income;
        self.cogs -= income;
        self.current_assets -= current;
        self.total_assets -= current;
        self.current_liabilities -= current;
        self.total_liabilities -= current;

        if !self.cash_incomplete && !effect.cash_transfers.is_empty() {
            let mut sums = [
                self.cash_operating,
                self.cash_investing,
                self.cash_financing,
            ];
            apply_cash_transfers(&effect.cash_transfers, &self.cash_buckets, &mut sums);
            self.cash_operating = sums[0];
            self.cash_investing = sums[1];
            self.cash_financing = sums[2];
        }
    }
}

/// 内部交易抵消的两条通道：购销冲收入成本，往来冲流动资产负债。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EliminationBucket {
    IncomeStatement,
    BalanceSheet,
}

impl EliminationBucket {
    /// 类型是封闭集合（`internal_transactions` 只允许这两种），
    /// 返回 `None` 表示数据异常，由调用方显式报错，不做兜底归类。
    fn of(transaction_type: &str) -> Option<Self> {
        match transaction_type {
            "sale_purchase" => Some(Self::IncomeStatement),
            "current_account" => Some(Self::BalanceSheet),
            _ => None,
        }
    }
}

/// 期间归一：接受 `YYYY-MM` / `YYYYMM`，返回 (存库格式, 总账期间, 年, 月, 季)。
fn normalize_period(raw: &str) -> Option<(String, String, i32, i32, i32)> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 6 {
        return None;
    }
    let year: i32 = digits[..4].parse().ok()?;
    let month: i32 = digits[4..].parse().ok()?;
    if !(1..=12).contains(&month) || !(2000..=2100).contains(&year) {
        return None;
    }
    let quarter = (month - 1) / 3 + 1;
    Some((
        format!("{year:04}-{month:02}"),
        digits.clone(),
        year,
        month,
        quarter,
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/reports/{reportId}/lines",
    tag = "Consolidation",
    params(("reportId" = String, Path, description = "报表ID")),
    responses((status = 200, description = "获取合并报表行项目成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_report_lines(
    State(state): State<ApiState>,
    Path(report_id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ConsolidationReportLine>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("开启请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取合并报表行项目失败".to_string()));
        }
    };
    let report_exists = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM erp.consolidation_reports WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(report_id)
    .fetch_one(&mut scope)
    .await;

    match report_exists {
        Ok(0) => return ApiResponse::<Vec<ConsolidationReportLine>>::error(404, "合并报表不存在"),
        Ok(_) => {}
        Err(e) => {
            tracing::error!("校验合并报表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取合并报表行项目失败".to_string()));
        }
    }

    match sqlx::query_as::<_, ConsolidationReportLine>(
        "SELECT * FROM erp.consolidation_report_lines WHERE report_id = $1 ORDER BY line_no ASC",
    )
    .bind(report_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(lines) => ApiResponse::success(lines, "获取合并报表行项目成功"),
        Err(e) => {
            tracing::error!("获取合并报表行项目失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取合并报表行项目失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/reports/{reportId}/export",
    tag = "ConsolidationReports",
    operation_id = "export_report",
    responses(
        (status = 200, description = "操作成功"),
    ),
)]
pub async fn export_report(Path(_report_id): Path<Uuid>) -> ApiResponse<serde_json::Value> {
    // P0 止血：历史假数据仍可能残留于 erp.consolidation_reports，
    // 导出会把这些金额带走。真实合并链路落地前统一不提供导出。
    ApiResponse::not_implemented("合并报表导出未接入：合并数据生成能力尚未开放")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/consolidation/reports/{reportId}/submit",
    tag = "ConsolidationReports",
    operation_id = "submit_report",
    responses(
        (status = 200, description = "操作成功"),
    ),
)]
pub async fn submit_report(
    State(state): State<ApiState>,
    Path(report_id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ConsolidationReport> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let username = headers
        .get("x-username")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("system");

    let report_result = sqlx::query_as::<_, ConsolidationReport>(
        "SELECT * FROM erp.consolidation_reports WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(report_id)
    .fetch_optional(&mut **txn)
    .await;

    let report = match report_result {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("合并报表不存在".to_string()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败: {}", e)),
    };

    let approval_status =
        match ConsolidationReportApprovalStatus::from_db_str(&report.approval_status) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request(&format!(
                    "合并报表审批状态非法: {}",
                    report.approval_status
                ));
            }
        };
    if !approval_status.can_submit_from() {
        return ApiResponse::bad_request("当前审批状态不允许提交");
    }

    if let Err(e) = call_finance_core_approval(
        &state.finance_client,
        &state.system_pool,
        "consolidation_report",
        report_id,
        &report.report_no,
        "submit",
        username,
        None,
        None,
    )
    .await
    {
        tracing::warn!("调用 Finance Core 审批失败: {}", e);
    }

    let result = sqlx::query_as::<_, ConsolidationReport>(
        r#"
        UPDATE erp.consolidation_reports
        SET approval_status = $2
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(report_id)
    .bind(ConsolidationReportApprovalStatus::Pending.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(report) => {
            log_audit(
                &state.system_pool,
                "submit",
                "consolidation_report",
                Some(report_id),
                &headers,
            )
            .await;
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(report, "提交审批成功")
        }
        Err(e) => {
            tracing::error!("提交审批失败: {}", e);
            ApiResponse::from(TopemsError::Internal("提交审批失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/consolidation/reports/{reportId}/approve",
    tag = "Consolidation",
    params(("reportId" = String, Path, description = "报表ID")),
    responses((status = 200, description = "审批合并报表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn approve_report(
    State(state): State<ApiState>,
    Path(report_id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ConsolidationReport> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let username = headers
        .get("x-username")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("system");

    let report_result = sqlx::query_as::<_, ConsolidationReport>(
        "SELECT * FROM erp.consolidation_reports WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(report_id)
    .fetch_optional(&mut **txn)
    .await;

    let report = match report_result {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("合并报表不存在".to_string()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败: {}", e)),
    };

    let approval_status =
        match ConsolidationReportApprovalStatus::from_db_str(&report.approval_status) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request(&format!(
                    "合并报表审批状态非法: {}",
                    report.approval_status
                ));
            }
        };
    if !approval_status.can_approve_from() {
        return ApiResponse::bad_request("仅待审批状态的合并报表可审批");
    }

    if let Err(e) = call_finance_core_approval(
        &state.finance_client,
        &state.system_pool,
        "consolidation_report",
        report_id,
        &report.report_no,
        "approve",
        username,
        None,
        None,
    )
    .await
    {
        tracing::warn!("调用 Finance Core 审批失败: {}", e);
    }

    let result = sqlx::query_as::<_, ConsolidationReport>(
        r#"
        UPDATE erp.consolidation_reports
        SET approval_status = $2, approved_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(report_id)
    .bind(ConsolidationReportApprovalStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(report) => {
            log_audit(
                &state.system_pool,
                "approve",
                "consolidation_report",
                Some(report_id),
                &headers,
            )
            .await;
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(report, "审批合并报表成功")
        }
        Err(e) => {
            tracing::error!("审批合并报表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审批合并报表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:consolidation-report:approve"])),
    path = "/erp/consolidation/reports/{reportId}/publish",
    tag = "Consolidation",
    params(("reportId" = String, Path, description = "报表ID")),
    responses(
        (status = 200, description = "发布合并报表成功", body = ApiResponse<serde_json::Value>),
        (status = 501, description = "功能未接入"),
    )
)]
pub async fn publish_report(
    Extension(claims): Extension<Claims>,
    Path(_report_id): Path<Uuid>,
) -> ApiResponse<ConsolidationReport> {
    if let Err(e) = require_action_permission(&claims, "erp:consolidation-report:approve") {
        return e.0;
    }

    // P0 止血：生成链路已停用，历史报表中的金额不可信，禁止把假数据发布出去。
    ApiResponse::not_implemented("合并报表发布未接入：合并数据生成能力尚未开放")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/consolidation/reports/{reportId}",
    tag = "Consolidation",
    params(("reportId" = String, Path, description = "报表ID")),
    responses((status = 200, description = "删除合并报表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn delete_report(
    State(state): State<ApiState>,
    Path(report_id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    match sqlx::query(
        "UPDATE erp.consolidation_reports SET deleted_at = NOW() WHERE id = $1 AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)",
    )
        .bind(report_id)
        .execute(&mut **txn)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                ApiResponse::from(TopemsError::ResourceNotFound(
                    "合并报表不存在".to_string(),
                ))
            } else {
                log_audit(
                    &state.system_pool,
                    "delete",
                    "consolidation_report",
                    Some(report_id),
                    &headers,
                )
                .await;
                if let Some(t) = guard.take() {
                    if let Err(e) = t.commit().await {
                        tracing::error!("事务提交失败: {}", e);
                        return ApiResponse::server_error("事务提交失败");
                    }
                }
                ApiResponse::success((), "删除合并报表成功")
            }
        }
        Err(e) => {
            tracing::error!("删除合并报表失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "删除合并报表失败".to_string(),
            ))
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod p0_tests {
    use super::*;

    fn claims(permissions: Vec<String>, is_superuser: bool) -> Claims {
        Claims {
            sub: "11111111-1111-1111-1111-111111111111".to_string(),
            username: "tester".to_string(),
            role: "employee".to_string(),
            roles: vec!["employee".to_string()],
            permissions,
            is_superuser,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: None,
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    fn generate_req() -> GenerateConsolidationReportRequest {
        GenerateConsolidationReportRequest {
            scope_id: Uuid::nil(),
            report_type: "balance_sheet".to_string(),
            period: "2026-10".to_string(),
            include_prior_period: None,
            auto_eliminate: None,
        }
    }

    #[tokio::test]
    async fn generate_denies_module_level_user() {
        let resp = generate_report(
            Extension(claims(vec!["erp:write".to_string()], false)),
            Extension(RlsTxnCell::default()),
            Json(generate_req()),
        )
        .await;
        assert_eq!(resp.code, 403);
        assert!(resp.data.is_none());
    }

    #[test]
    fn prior_elimination_clamps_instead_of_going_negative() {
        let mut p = PriorTotals {
            revenue: Decimal::from(100u32),
            cogs: Decimal::from(80u32),
            current_assets: Decimal::from(50u32),
            total_assets: Decimal::from(200u32),
            current_liabilities: Decimal::from(30u32),
            total_liabilities: Decimal::from(120u32),
            ..Default::default()
        };
        let effect = EliminationEffect {
            income: Decimal::from(120u32),
            current: Decimal::from(40u32),
            ..Default::default()
        };
        p.eliminate(&effect);
        // 收入成本各冲 80（受营业成本上限约束），往来冲 30（受流动负债上限约束）。
        assert_eq!(p.revenue, Decimal::from(20u32));
        assert_eq!(p.cogs, Decimal::ZERO);
        assert_eq!(p.current_assets, Decimal::from(20u32));
        assert_eq!(p.total_assets, Decimal::from(170u32));
        assert_eq!(p.current_liabilities, Decimal::ZERO);
        assert_eq!(p.total_liabilities, Decimal::from(90u32));
    }

    #[test]
    fn elimination_bucket_maps_closed_set_and_rejects_unknown() {
        assert_eq!(
            EliminationBucket::of("sale_purchase"),
            Some(EliminationBucket::IncomeStatement)
        );
        assert_eq!(
            EliminationBucket::of("current_account"),
            Some(EliminationBucket::BalanceSheet)
        );
        // 大小写/别名都不放过：写入侧只允许这两个规范值，其他一律显式报错。
        assert_eq!(EliminationBucket::of("SALE_PURCHASE"), None);
        assert_eq!(EliminationBucket::of("loan"), None);
    }

    fn company_with_cash(
        name: &str,
        cash: (Option<f64>, Option<f64>, Option<f64>),
    ) -> CompanyFinancialData {
        CompanyFinancialData {
            company_id: Uuid::nil(),
            company_name: name.to_string(),
            period: "202610".to_string(),
            current_assets: 0.0,
            non_current_assets: 0.0,
            total_assets: 0.0,
            current_liabilities: 0.0,
            non_current_liabilities: 0.0,
            total_liabilities: 0.0,
            paid_in_capital: 0.0,
            capital_reserve: 0.0,
            surplus_reserve: 0.0,
            undistributed_profit: 0.0,
            total_equity: 0.0,
            revenue: 0.0,
            cost_of_goods_sold: 0.0,
            gross_profit: 0.0,
            operating_profit: 0.0,
            profit_before_tax: 0.0,
            net_profit: 0.0,
            operating_cash_flow: cash.0,
            investing_cash_flow: cash.1,
            financing_cash_flow: cash.2,
            net_cash_flow: match cash {
                (Some(o), Some(i), Some(f)) => Some(o + i + f),
                _ => None,
            },
        }
    }

    #[test]
    fn cash_transfer_cancels_out_on_both_sides() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut buckets = std::collections::BTreeMap::new();
        buckets.insert(
            a,
            [
                Decimal::from(-500i32),
                Decimal::from(0i32),
                Decimal::from(0i32),
            ],
        );
        buckets.insert(
            b,
            [
                Decimal::from(500i32),
                Decimal::from(0i32),
                Decimal::from(0i32),
            ],
        );
        let transfers = vec![CashTransfer {
            from: a,
            to: b,
            amount: Decimal::from(500i32),
            activity: CashActivity::Operating,
        }];
        let mut sums = [
            Decimal::from(0i32),
            Decimal::from(0i32),
            Decimal::from(0i32),
        ];
        apply_cash_transfers(&transfers, &buckets, &mut sums);
        assert_eq!(
            sums[0],
            Decimal::from(0i32),
            "集团内划转不得留在合并经营流量里"
        );
        assert_eq!(sums[1], Decimal::from(0i32));
    }

    #[test]
    fn cash_transfer_caps_each_side_independently() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut buckets = std::collections::BTreeMap::new();
        buckets.insert(
            a,
            [
                Decimal::from(-100i32),
                Decimal::from(0i32),
                Decimal::from(0i32),
            ],
        );
        buckets.insert(
            b,
            [
                Decimal::from(400i32),
                Decimal::from(0i32),
                Decimal::from(0i32),
            ],
        );
        let transfers = vec![CashTransfer {
            from: a,
            to: b,
            amount: Decimal::from(300i32),
            activity: CashActivity::Operating,
        }];
        let mut sums = [
            Decimal::from(300i32),
            Decimal::from(0i32),
            Decimal::from(0i32),
        ];
        apply_cash_transfers(&transfers, &buckets, &mut sums);
        // 付款方最多退回它真实流出的 100，收款方冲掉 300。
        assert_eq!(sums[0], Decimal::from(100i32));
    }

    #[test]
    fn cash_transfer_ignores_company_without_buckets() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut buckets = std::collections::BTreeMap::new();
        buckets.insert(
            b,
            [
                Decimal::from(0i32),
                Decimal::from(200i32),
                Decimal::from(0i32),
            ],
        );
        let transfers = vec![CashTransfer {
            from: a,
            to: b,
            amount: Decimal::from(200i32),
            activity: CashActivity::Investing,
        }];
        let mut sums = [
            Decimal::from(0i32),
            Decimal::from(200i32),
            Decimal::from(0i32),
        ];
        apply_cash_transfers(&transfers, &buckets, &mut sums);
        assert_eq!(
            sums[1],
            Decimal::from(0i32),
            "缺付款方数据时仍要冲掉收款方流入"
        );
        assert_eq!(sums[0], Decimal::from(0i32));
    }

    #[test]
    fn cash_transfer_with_unknown_activity_is_not_silently_dropped() {
        assert!(CashActivity::from_tag("other").is_none());
        assert_eq!(
            CashActivity::from_tag("investing"),
            Some(CashActivity::Investing)
        );
    }

    #[test]
    fn cash_flow_totals_sum_only_when_every_company_is_tagged() {
        let mut t = CashFlowTotals::default();
        t.add(&company_with_cash("A", (Some(10.0), Some(-4.0), Some(3.0))));
        t.add(&company_with_cash("B", (Some(5.0), Some(-1.0), Some(0.0))));
        assert!(t.complete);
        assert_eq!(t.operating, Decimal::from(15u32));
        assert_eq!(t.investing, Decimal::from(-5i32));
        assert_eq!(t.financing, Decimal::from(3u32));
    }

    #[test]
    fn one_untagged_company_voids_the_whole_statement() {
        let mut t = CashFlowTotals::default();
        t.add(&company_with_cash("A", (Some(10.0), Some(-4.0), Some(3.0))));
        t.add(&company_with_cash("B", (Some(5.0), None, Some(0.0))));
        // 缺一项即整表不出：不保留打标那部分的合计。
        assert!(!t.complete);
    }

    #[test]
    fn no_company_means_incomplete_not_zero() {
        let t = CashFlowTotals::default();
        assert!(!t.complete);
        assert_eq!(t.companies, 0);
    }

    #[test]
    fn prior_cash_flow_flags_incomplete_company() {
        let mut p = PriorTotals::default();
        p.add(&company_with_cash("A", (Some(1.0), Some(2.0), Some(3.0))));
        p.add(&company_with_cash("B", (None, Some(0.0), Some(0.0))));
        assert!(p.cash_incomplete);
        assert_eq!(p.cash_companies, 2);
        assert_eq!(p.cash_operating, Decimal::from(1u32));
    }

    #[test]
    fn normalize_period_accepts_both_shapes() {
        let (month, ledger, year, m, q) = normalize_period("2026-10").expect("dash form");
        assert_eq!(month, "2026-10");
        assert_eq!(ledger, "202610");
        assert_eq!((year, m, q), (2026, 10, 4));

        let (month, ledger, _, _, _) = normalize_period("202612").expect("compact form");
        assert_eq!(month, "2026-12");
        assert_eq!(ledger, "202612");
        assert_eq!(normalize_period("2026-13"), None);
        assert_eq!(normalize_period("2026-1"), None);
        assert_eq!(normalize_period("abc"), None);
    }

    #[tokio::test]
    async fn publish_denies_module_level_user() {
        let resp = publish_report(
            Extension(claims(vec!["erp:write".to_string()], false)),
            Path(Uuid::nil()),
        )
        .await;
        assert_eq!(resp.code, 403);
        assert!(resp.data.is_none());
    }

    #[tokio::test]
    async fn publish_returns_not_implemented_for_authorized_user() {
        let resp = publish_report(
            Extension(claims(
                vec!["erp:consolidation-report:approve".to_string()],
                false,
            )),
            Path(Uuid::nil()),
        )
        .await;
        assert_eq!(resp.code, 501);
        assert!(resp.data.is_none());
        assert!(resp.message.contains("未接入"));
    }
}
