use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use rust_decimal::Decimal;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::models::consolidation::*;
use topems_shared_auth::auth::Claims;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{response::ApiResponse, TopemsError};

use super::account_mapping;
use super::common::{
    company_scope_error, ensure_company_scope, log_audit, CompanyAccess, ConsolidationListParams,
};
use super::ApiState;

fn viewer_id(claims: &Claims) -> Result<Option<Uuid>, ()> {
    if claims.is_superuser {
        Ok(None)
    } else {
        Uuid::parse_str(&claims.sub).map(Some).map_err(|_| ())
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/company-relations",
    tag = "Consolidation",
    responses((status = 200, description = "获取公司关系列表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn list_company_relations(
    State(_state): State<ApiState>,
    Query(params): Query<ConsolidationListParams>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<CompanyRelation>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let viewer = match viewer_id(&claims) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::PermissionDenied {
                required: "company-scope".to_string(),
            })
        }
    };
    let result = sqlx::query_as::<_, CompanyRelation>(
        r#"
        SELECT * FROM erp.company_relations r
        WHERE r.deleted_at IS NULL AND ($1::uuid IS NULL OR r.parent_company_id = $1 OR r.child_company_id = $1)
          AND ($2::text IS NULL OR r.relation_type = $2)
          AND r.status = 'active'
          AND (
              $3::uuid IS NULL
              OR EXISTS (
                  SELECT 1 FROM public.core_user_company_scopes s
                  WHERE s.tenant_id = r.tenant_id
                    AND s.user_id = $3
                    AND s.company_id = r.child_company_id
              )
          )
        ORDER BY r.effective_date DESC
        "#,
    )
    .bind(params.scope_id)
    .bind(params.report_type)
    .bind(viewer)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(relations) => ApiResponse::success(relations, "获取公司关系列表成功"),
        Err(e) => {
            tracing::error!("获取公司关系列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取公司关系列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/company-tree",
    tag = "Consolidation",
    responses((status = 200, description = "获取公司架构树成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_company_tree(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<CompanyTreeNode>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let viewer = match viewer_id(&claims) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::PermissionDenied {
                required: "company-scope".to_string(),
            })
        }
    };
    let relations: Vec<CompanyRelation> = sqlx::query_as::<_, CompanyRelation>(
        r#"
        SELECT * FROM erp.company_relations r
        WHERE r.deleted_at IS NULL AND r.status = 'active'
          AND (
              $1::uuid IS NULL
              OR EXISTS (
                  SELECT 1 FROM public.core_user_company_scopes s
                  WHERE s.tenant_id = r.tenant_id
                    AND s.user_id = $1
                    AND s.company_id = r.child_company_id
              )
          )
        "#,
    )
    .bind(viewer)
    .fetch_all(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "relations 查询失败，按空集返回");
        Vec::new()
    });

    fn build_tree(
        relations: &[CompanyRelation],
        parent_id: Option<uuid::Uuid>,
        level: i32,
    ) -> Vec<CompanyTreeNode> {
        relations
            .iter()
            .filter(|r| r.parent_company_id == parent_id.unwrap_or(uuid::Uuid::nil()))
            .map(|r| CompanyTreeNode {
                id: r.child_company_id,
                name: r.child_company_name.clone().unwrap_or_default(),
                code: String::new(),
                level,
                is_parent: relations
                    .iter()
                    .any(|tr| tr.parent_company_id == r.child_company_id),
                relation_type: r.relation_type.clone(),
                ownership_percentage: r.ownership_percentage.to_string().parse().unwrap_or(0.0),
                children: build_tree(relations, Some(r.child_company_id), level + 1),
            })
            .collect()
    }

    let tree = build_tree(&relations, None, 0);
    ApiResponse::success(tree, "获取公司架构树成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/consolidation/company-relations",
    tag = "Consolidation",
    responses((status = 200, description = "创建公司关系成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn create_company_relation(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCompanyRelationRequest>,
) -> ApiResponse<CompanyRelation> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 父/子都必须指向本租户真实主体，且当前用户具备 write 主体范围。
    for company_id in [req.parent_company_id, req.child_company_id] {
        if let Err(e) =
            ensure_company_scope(&mut **txn, &claims, company_id, CompanyAccess::Write).await
        {
            return company_scope_error(e);
        }
    }
    let id = Uuid::new_v4();
    let effective_date = req
        .effective_date
        .parse::<chrono::NaiveDate>()
        .unwrap_or_else(|_| chrono::Utc::now().date_naive());

    let result = sqlx::query_as::<_, CompanyRelation>(
        r#"
        INSERT INTO erp.company_relations
        (id, parent_company_id, child_company_id, relation_type, ownership_percentage, control_percentage, effective_date, expiry_date, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, erp.group_tenant_of(NULLIF(current_setting('app.tenant_id', true), '')::UUID))
        RETURNING *
        "#,
    )
    .bind(id)
    .bind(req.parent_company_id)
    .bind(req.child_company_id)
    .bind(&req.relation_type)
    .bind(req.ownership_percentage)
    .bind(req.control_percentage.unwrap_or(req.ownership_percentage))
    .bind(effective_date)
    .bind(req.expiry_date.as_ref().and_then(|s| s.parse::<chrono::NaiveDate>().ok()))
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(relation) => {
            log_audit(
                &state.system_pool,
                "create",
                "company_relation",
                Some(id),
                &headers,
            )
            .await;
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(relation, "创建公司关系成功")
        }
        Err(e) => {
            tracing::error!("创建公司关系失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建公司关系失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/consolidation/company-relations/{relationId}",
    tag = "Consolidation",
    params(("relationId" = String, Path, description = "公司关系ID")),
    responses((status = 200, description = "更新公司关系成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn update_company_relation(
    State(state): State<ApiState>,
    Path(relation_id): Path<Uuid>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateCompanyRelationRequest>,
) -> ApiResponse<CompanyRelation> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let target: Option<(Uuid, Uuid)> = match sqlx::query_as(
        r#"
        SELECT parent_company_id, child_company_id FROM erp.company_relations
        WHERE id = $1 AND deleted_at IS NULL
          AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        "#,
    )
    .bind(relation_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询公司关系失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询公司关系失败".to_string()));
        }
    };
    let Some((parent_id, child_id)) = target else {
        return ApiResponse::from(TopemsError::ResourceNotFound("公司关系不存在".to_string()));
    };
    for company_id in [parent_id, child_id] {
        if let Err(e) =
            ensure_company_scope(&mut **txn, &claims, company_id, CompanyAccess::Write).await
        {
            return company_scope_error(e);
        }
    }
    let result = sqlx::query_as::<_, CompanyRelation>(
        r#"
        UPDATE erp.company_relations
        SET ownership_percentage = COALESCE($2, ownership_percentage),
            control_percentage = COALESCE($3, control_percentage),
            expiry_date = COALESCE($4, expiry_date),
            status = COALESCE($5, status),
            updated_at = NOW()
        WHERE id = $1 AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        RETURNING *
        "#,
    )
    .bind(relation_id)
    .bind(req.ownership_percentage)
    .bind(req.control_percentage)
    .bind(
        req.expiry_date
            .as_ref()
            .and_then(|s| s.parse::<chrono::NaiveDate>().ok()),
    )
    .bind(&req.status)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(relation)) => {
            log_audit(
                &state.system_pool,
                "update",
                "company_relation",
                Some(relation_id),
                &headers,
            )
            .await;
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(relation, "更新公司关系成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("公司关系不存在".to_string())),
        Err(e) => {
            tracing::error!("更新公司关系失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新公司关系失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/consolidation/company-relations/{relationId}",
    tag = "Consolidation",
    params(("relationId" = String, Path, description = "公司关系ID")),
    responses((status = 200, description = "删除公司关系成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn delete_company_relation(
    State(state): State<ApiState>,
    Path(relation_id): Path<Uuid>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let target: Option<(Uuid, Uuid)> = match sqlx::query_as(
        r#"
        SELECT parent_company_id, child_company_id FROM erp.company_relations
        WHERE id = $1 AND deleted_at IS NULL
          AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        "#,
    )
    .bind(relation_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询公司关系失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询公司关系失败".to_string()));
        }
    };
    let Some((parent_id, child_id)) = target else {
        return ApiResponse::from(TopemsError::ResourceNotFound("公司关系不存在".to_string()));
    };
    for company_id in [parent_id, child_id] {
        if let Err(e) =
            ensure_company_scope(&mut **txn, &claims, company_id, CompanyAccess::Write).await
        {
            return company_scope_error(e);
        }
    }
    match sqlx::query("UPDATE erp.company_relations SET deleted_at = NOW() WHERE id = $1 AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)")
        .bind(relation_id)
        .execute(&mut **txn)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                ApiResponse::from(TopemsError::ResourceNotFound(
                    "公司关系不存在".to_string(),
                ))
            } else {
                log_audit(
                    &state.system_pool,
                    "delete",
                    "company_relation",
                    Some(relation_id),
                    &headers,
                )
                .await;
                if let Some(t) = guard.take() {
                    if let Err(e) = t.commit().await {
                        tracing::error!("事务提交失败: {}", e);
                        return ApiResponse::server_error("事务提交失败");
                    }
                }
                ApiResponse::success((), "删除公司关系成功")
            }
        }
        Err(e) => {
            tracing::error!("删除公司关系失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "删除公司关系失败".to_string(),
            ))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/consolidation/companies/{companyId}/financial-data",
    tag = "Consolidation",
    params(("companyId" = String, Path, description = "公司ID")),
    responses((status = 200, description = "获取公司财务数据成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_company_financial_data(
    State(_state): State<ApiState>,
    Path(company_id): Path<Uuid>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ConsolidationListParams>,
) -> ApiResponse<CompanyFinancialData> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = ensure_company_scope(&mut **txn, &claims, company_id, CompanyAccess::Read).await
    {
        return company_scope_error(e);
    }

    // 期间口径：`period_to` 为报表期末（yyyyMM），缺省取当前月；
    // 利润表按「期初至期末」累计（缺省为本年 1 月至期末），资产负债表按
    // 「截止期末累计余额」取数（依赖租户完成期末结转）。
    let period = params
        .period_to
        .clone()
        .filter(|p| p.len() == 6 && p.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| chrono::Utc::now().format("%Y%m").to_string());
    let year_from = params
        .period_from
        .clone()
        .unwrap_or_else(|| format!("{}01", &period[..4]));

    // 资产负债表口径：期初余额（finance.opening_balances，period = 年首）+ 本年发生额。
    let opening_period = format!("{}01", &period[..4]);

    // 跨年历史检测：账套有本年之前的凭证，却没录年首期初余额时，直接报错——否则
    // 资产总额会静默少算，这类错误在合并报表里最难发现。
    let prior_year_rows: i64 = match sqlx::query_scalar(only_own_schema_query!(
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
    .bind(&year_from)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "检测跨年历史凭证失败");
            return ApiResponse::from(TopemsError::Internal("查询公司财务数据失败".to_string()));
        }
    };

    let opening_rows: Vec<(String, Decimal, Decimal)> = match sqlx::query_as(
        only_own_schema_query!(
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
        ),
    )
    .bind(company_id)
    .bind(&opening_period)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "读取期初余额失败");
            return ApiResponse::from(TopemsError::Internal("查询公司财务数据失败".to_string()));
        }
    };

    if prior_year_rows > 0 && opening_rows.is_empty() {
        let name: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "erp",
            "SELECT name FROM hrm.companies WHERE id = $1 AND deleted_at IS NULL",
            "hrm"
        ))
        .bind(company_id)
        .fetch_optional(&mut **txn)
        .await
        .ok()
        .flatten();
        let name = name.unwrap_or_else(|| company_id.to_string());
        return ApiResponse::from(TopemsError::BusinessLogic(format!(
            "主体「{name}」存在 {} 年之前的历史凭证，但未录入 {opening_period} 期初余额。\
             请先在财务-期初余额录入后再生成报表，否则资产负债会被少算",
            &period[..4]
        )));
    }

    let balance_rows: Result<Vec<(String, Decimal, Decimal)>, sqlx::Error> =
        sqlx::query_as(only_own_schema_query!(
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
        .bind(&year_from)
        .bind(&period)
        .fetch_all(&mut **txn)
        .await;

    let balance_rows = match balance_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "聚合公司资产负债表科目失败");
            return ApiResponse::from(TopemsError::Internal("查询公司财务数据失败".to_string()));
        }
    };

    let pnl_rows: Result<Vec<(String, Decimal, Decimal)>, sqlx::Error> =
        sqlx::query_as(only_own_schema_query!(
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
        .bind(&year_from)
        .bind(&period)
        .fetch_all(&mut **txn)
        .await;

    let pnl_rows = match pnl_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "聚合公司损益科目失败");
            return ApiResponse::from(TopemsError::Internal("查询公司财务数据失败".to_string()));
        }
    };

    let company_name: Option<String> = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT name FROM hrm.companies WHERE id = $1 AND deleted_at IS NULL",
        "hrm"
    ))
    .bind(company_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(name) => name,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "读取公司名称失败");
            return ApiResponse::from(TopemsError::Internal("查询公司财务数据失败".to_string()));
        }
    };
    let Some(company_name) = company_name else {
        return ApiResponse::from(TopemsError::ResourceNotFound("公司不存在".to_string()));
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

    // 科目映射优先取租户配置；租户未配置时用准则默认表（不硬编码单一租户口径）。
    let mapping_rows: Vec<(String, String, String)> = match sqlx::query_as(
        r#"
        SELECT account_prefix, report_field, balance_side
        FROM erp.consolidation_account_mapping
        WHERE deleted_at IS NULL
          AND enabled
        ORDER BY account_prefix
        "#,
    )
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, %company_id, "读取合并报表科目映射配置失败");
            return ApiResponse::from(TopemsError::Internal("读取科目映射配置失败".to_string()));
        }
    };

    let (rules, invalid_rules) = account_mapping::rules_from_rows(&mapping_rows);
    if !invalid_rules.is_empty() {
        return ApiResponse::from(TopemsError::BusinessLogic(format!(
            "合并报表科目映射配置存在非法行：{}",
            invalid_rules.join("；")
        )));
    }
    let rules = if rules.is_empty() {
        account_mapping::default_rules()
    } else {
        rules
    };

    let mut agg = account_mapping::aggregate(&to_rows(&opening_rows), &rules);
    agg.merge(account_mapping::aggregate(&to_rows(&balance_rows), &rules));
    agg.merge(account_mapping::aggregate(&to_rows(&pnl_rows), &rules));

    // 未登记科目一律报错：合并报表宁可失败也不许把未知科目静默归零。
    if let Some(msg) = account_mapping::unmapped_error(&agg) {
        return ApiResponse::from(TopemsError::BusinessLogic(msg));
    }

    let st = account_mapping::derive(&agg);
    let f = |d: Decimal| -> f64 { d.to_string().parse::<f64>().unwrap_or_default() };

    ApiResponse::success(
        CompanyFinancialData {
            company_id,
            company_name,
            period: period.clone(),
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
        },
        "公司财务数据",
    )
}
