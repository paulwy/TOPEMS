use axum::{
    extract::{Json, Path, Query, State},
    Extension, Router,
};
use serde::Deserialize;
use topems_shared_core::error::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::*;
use crate::services::ReconciliationService;
use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/reconciliation/sessions",
            axum::routing::post(create_session_handler),
        )
        .route(
            "/reconciliation/sessions",
            axum::routing::get(list_sessions_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}",
            axum::routing::get(get_session_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/items",
            axum::routing::get(get_items_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/items/import",
            axum::routing::post(import_items_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/match",
            axum::routing::post(auto_match_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/complete",
            axum::routing::post(complete_session_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/summary",
            axum::routing::get(get_summary_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/report",
            axum::routing::get(get_report_handler),
        )
        .route(
            "/reconciliation/sessions/{session_id}/diff-stats",
            axum::routing::get(get_diff_statistics_handler),
        )
        .route(
            "/reconciliation/items/{item_id}/diff",
            axum::routing::put(update_diff_handler),
        )
        .route(
            "/reconciliation/items/diff/batch",
            axum::routing::post(batch_update_diff_handler),
        )
        .route(
            "/reconciliation/aging",
            axum::routing::get(get_aging_handler),
        )
        // 批 41：对账会话路由统一挂 finance:reconciliation:read 细码（纵深防御；
        // 写端点在网关层 require_finance_write 已要求 finance:admin）
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:reconciliation:read"),
        ))
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:invoice:write"])),
    path = "/reconciliation/sessions",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Reconciliation",
    operation_id = "create_session_handler",
)]

pub async fn create_session_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<CreateReconciliationSessionRequest>,
) -> ApiResponse<ReconciliationSession> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();

    match service
        .create_session(tenant_id, req, &created_by, txn)
        .await
    {
        Ok(session) => ApiResponse::success(session, "对账会话创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/sessions/{session_id}",
    tag = "Auto-Backfill",
    params(
        ("session_id" = String, Path, description = "session_id"),
    ),
    responses((status = 200, description = "get /api/finance/reconciliation/sessions/{session_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_session_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<ReconciliationSession> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.get_session(tenant_id, session_id, txn).await {
        Ok(session) => ApiResponse::success(session, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/sessions",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reconciliation/sessions"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_sessions_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Query(params): Query<ReconciliationSessionListQuery>,
) -> ApiResponse<ReconciliationSessionListResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);

    match service
        .list_sessions(
            tenant_id,
            params.reco_type,
            params.status,
            page,
            page_size,
            txn,
        )
        .await
    {
        Ok((items, total)) => ApiResponse::success(
            ReconciliationSessionListResponse {
                items,
                total,
                page,
                page_size,
            },
            "查询成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/reconciliation/sessions/{session_id}/items/import",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("session_id" = String, Path, description = "资源 ID"),
    ),
    tag = "Reconciliation",
    operation_id = "import_items_handler",
)]

pub async fn import_items_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
    Json(mut req): Json<ImportReconciliationItemsRequest>,
) -> ApiResponse<i32> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    req.session_id = session_id;

    match service.import_items(tenant_id, req, txn).await {
        Ok(count) => ApiResponse::success(count, "导入成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    path = "/api/finance/reconciliation/sessions/{session_id}/match",
    tag = "Auto-Backfill",
    params(
        ("session_id" = String, Path, description = "session_id"),
    ),
    responses((status = 200, description = "post /api/finance/reconciliation/sessions/{session_id}/match"), (status = 500, description = "服务内部错误")),
)]
pub async fn auto_match_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<MatchResult> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.auto_match(tenant_id, session_id, txn).await {
        Ok(result) => ApiResponse::success(result, "自动匹配完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    path = "/api/finance/reconciliation/sessions/{session_id}/complete",
    tag = "Auto-Backfill",
    params(
        ("session_id" = String, Path, description = "session_id"),
    ),
    responses((status = 200, description = "post /api/finance/reconciliation/sessions/{session_id}/complete"), (status = 500, description = "服务内部错误")),
)]
pub async fn complete_session_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<ReconciliationSession> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.complete_session(tenant_id, session_id, txn).await {
        Ok(session) => ApiResponse::success(session, "对账会话已完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reconciliation/sessions/{session_id}/items",
    responses(
        (status = 200, description = "成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("session_id" = String, Path, description = "资源 ID"),
        ("query" = ItemsQueryParams, Query, description = "查询参数"),
    ),
    tag = "Reconciliation",
    operation_id = "get_items_handler",
)]
#[axum::debug_handler]
pub async fn get_items_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
    Query(params): Query<ItemsQueryParams>,
) -> ApiResponse<Vec<ReconciliationItem>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    let source_type = params.source_type.as_ref().and_then(|s| match s.as_str() {
        "bank" => Some(ItemSource::Bank),
        "erp" => Some(ItemSource::Erp),
        _ => None,
    });
    let match_status = params.match_status.as_ref().and_then(|s| match s.as_str() {
        "unmatched" => Some(MatchStatus::Unmatched),
        "matched" => Some(MatchStatus::Matched),
        "diff" => Some(MatchStatus::Diff),
        "manual" => Some(MatchStatus::Manual),
        _ => None,
    });

    match service
        .get_items(tenant_id, session_id, source_type, match_status, txn)
        .await
    {
        Ok(items) => ApiResponse::success(items, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/sessions/{session_id}/summary",
    tag = "Auto-Backfill",
    params(
        ("session_id" = String, Path, description = "session_id"),
    ),
    responses((status = 200, description = "get /api/finance/reconciliation/sessions/{session_id}/summary"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_summary_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<ReconciliationSummary> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.get_summary(tenant_id, session_id, txn).await {
        Ok(summary) => ApiResponse::success(summary, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:update"])),
    path = "/reconciliation/items/{item_id}/diff",
    responses(
        (status = 200, description = "成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("item_id" = String, Path, description = "资源 ID"),
    ),
    tag = "Reconciliation",
    operation_id = "update_diff_handler",
)]

pub async fn update_diff_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(item_id): Path<Uuid>,
    Json(req): Json<UpdateDiffRequest>,
) -> ApiResponse<ReconciliationItem> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service
        .update_diff(tenant_id, item_id, req.diff_reason, req.notes, txn)
        .await
    {
        Ok(item) => ApiResponse::success(item, "差异标记成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams, ToSchema)]
pub struct ItemsQueryParams {
    pub source_type: Option<String>,
    pub match_status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams, ToSchema)]
pub struct AgingQueryParams {
    pub as_of_date: Option<String>,
    pub direction: String,
}

#[utoipa::path(
    get,
    path = "/api/finance/reconciliation/sessions/{session_id}/report",
    tag = "Filled",
    responses((status = 200, description = "ok")),
    security(("BearerAuth" = ["finance:reconciliation:read"])),
)]
pub async fn get_report_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<ReconciliationReport> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.get_report(tenant_id, session_id, txn).await {
        Ok(report) => {
            // V15 Phase 5+: 差异项 > 0 时自动创建工单
            if report.diff_items > 0 {
                let _ = create_ticket_for_reconciliation(&report, &claims).await;
            }
            ApiResponse::success(report, "对账报告生成成功")
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

/// 对账差异自动开单：调用 unified-core ticket API
async fn create_ticket_for_reconciliation(
    report: &ReconciliationReport,
    claims: &Claims,
) -> Result<(), TopemsError> {
    let core_url = std::env::var("UNIFIED_CORE_URL")
        .or_else(|_| std::env::var("CORE_URL"))
        .unwrap_or_else(|_| "http://localhost:8000".to_string());

    let severity = if report.diff_items >= 10 {
        "critical"
    } else if report.diff_items >= 5 {
        "high"
    } else {
        "medium"
    };

    let title = format!(
        "对账差异工单 [{}] - 差异 {} 项",
        report.session_no, report.diff_items
    );

    let description = format!(
        "对账类型: {}\n期间: {} ~ {}\n差异项: {}\n差异金额: {}\n未匹配项: {}\n完成率: {:.1}%",
        report.reco_type,
        report.period_start,
        report.period_end,
        report.diff_items,
        report.total_diff_amount,
        report.unmatched_items,
        report.match_rate
    );

    let body = serde_json::json!({
        "title": title,
        "description": description,
        "ticket_type": "reconciliation_diff",
        "severity": severity,
        "source_service": "finance",
        "source_business_id": report.session_id.to_string(),
        "sla_hours": 24,
        "tags": ["reconciliation", "auto-created"],
        "metadata": {
            "session_no": report.session_no,
            "reco_type": report.reco_type,
            "period_start": report.period_start.to_string(),
            "period_end": report.period_end.to_string(),
            "diff_items": report.diff_items,
            "diff_amount": report.total_diff_amount.to_string(),
            "match_rate": report.match_rate,
        }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| topems_shared_core::shared_http_client());

    let url = format!("{}/api/core/master/tickets", core_url.trim_end_matches('/'));

    let mut req = client.post(&url).json(&body);
    if let Some(tid) = &claims.tenant_id {
        req = req.header("x-tenant-id", tid);
    }
    if !claims.sub.is_empty() {
        req = req.header("x-user-id", &claims.sub);
    }

    match req.send().await {
        Ok(resp) => {
            if resp.status().is_success() {
                tracing::debug!("对账差异工单自动创建成功: session_id={}", report.session_id);
                Ok(())
            } else {
                let text = resp.text().await.unwrap_or_default();
                tracing::warn!("对账差异工单创建失败: {}", text);
                Err(TopemsError::BusinessLogic(text))
            }
        }
        Err(e) => {
            tracing::warn!("对账差异工单创建请求失败: {}", e);
            Err(TopemsError::NetworkRequest(e.to_string()))
        }
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/reconciliation/items/diff/batch",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Reconciliation",
    operation_id = "batch_update_diff_handler",
)]

pub async fn batch_update_diff_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<BatchDiffRequest>,
) -> ApiResponse<BatchDiffResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service.batch_update_diff(tenant_id, req, txn).await {
        Ok(resp) => ApiResponse::success(resp, "批量差异处理完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/sessions/{session_id}/diff-stats",
    tag = "Auto-Backfill",
    params(
        ("session_id" = String, Path, description = "session_id"),
    ),
    responses((status = 200, description = "get /api/finance/reconciliation/sessions/{session_id}/diff-stats"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_diff_statistics_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(session_id): Path<Uuid>,
) -> ApiResponse<DiffStatistics> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    match service
        .get_diff_statistics(tenant_id, session_id, txn)
        .await
    {
        Ok(stats) => ApiResponse::success(stats, "差异统计查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/aging",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reconciliation/aging"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_aging_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Query(params): Query<AgingQueryParams>,
) -> ApiResponse<AgingReport> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = ReconciliationService::new(state.db.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    let as_of_date = match params.as_of_date {
        Some(s) => s
            .parse::<chrono::NaiveDate>()
            .unwrap_or_else(|_| chrono::Utc::now().date_naive()),
        None => chrono::Utc::now().date_naive(),
    };
    let direction = match params.direction.as_str() {
        "receivable" | "payable" => params.direction.clone(),
        _ => "payable".to_string(), // 默认应付
    };

    match service
        .get_aging(tenant_id, as_of_date, &direction, txn)
        .await
    {
        Ok(report) => ApiResponse::success(report, "账龄分析查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_items_query_params_deserialize() {
        let json = r#"{"source_type": "bank", "match_status": "matched"}"#;
        let params: ItemsQueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.source_type.as_deref(), Some("bank"));
        assert_eq!(params.match_status.as_deref(), Some("matched"));
    }

    #[test]
    fn test_items_query_params_default() {
        let json = r#"{}"#;
        let params: ItemsQueryParams = serde_json::from_str(json).unwrap();
        assert!(params.source_type.is_none());
        assert!(params.match_status.is_none());
    }

    #[test]
    fn test_aging_query_params_deserialize() {
        let json = r#"{"as_of_date": "2024-01-31", "direction": "debit"}"#;
        let params: AgingQueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.as_of_date.as_deref(), Some("2024-01-31"));
        assert_eq!(params.direction, "debit");
    }
}
