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
    // 读/写分流挂门（模块内显式对齐 + 棘轮防回归）。
    //
    // 事实基线（2026-12-28 复核，勿再按旧说法立项）：服务内**外层写门已存在**——
    // main.rs 的 `require_scope_write("finance", modules::scopes::WRITE_SCOPES)`，
    // scopes.rs 把 `/reconciliation` 映射到 `reconciliation` 域，
    // shared-auth 的 `write_scope_for_path` 对非 GET 请求走
    // `has_scope_write_permission("finance","reconciliation")`（接受
    // finance:reconciliation:{write|create|update|delete|approve|disburse|repay} 或
    // finance:admin）。因此「持对账只读码能调写端点」在 base 上**不成立**。
    //
    // 本改动的价值在于把同一权限要求收敛到一处、不再只有外层一道隐式门：
    // 原先整模块统一挂 finance:reconciliation:read，写端点能不能进取决于是哪一层
    // 先拒（外层 scope 门 vs 模块内 read 门），语义模糊、改口径要动两处。此处按
    // finance 其它模块（audit_v52 / financial_reports）的 read_routes + write_routes
    // 写法拆开、与 utoipa 注解逐一对齐，并用棘轮测试钉住「写端点必须挂 write」，
    // 防的是后续把某个写端点误挂回 read_routes 的回归。
    //
    // 注：对账域在权限种子里只登记了 `:write` 一个细码
    // （`20261204280000_finance_scope_write_permissions.sql`），没有 :create/
    // :update/:delete 变体；外层 scope 门接受这四类，本域只需判 :write。
    let read_routes = Router::new()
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
            "/reconciliation/aging",
            axum::routing::get(get_aging_handler),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:reconciliation:read"),
        ));

    let write_routes = Router::new()
        .route(
            "/reconciliation/sessions",
            axum::routing::post(create_session_handler),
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
            "/reconciliation/items/{item_id}/diff",
            axum::routing::put(update_diff_handler),
        )
        .route(
            "/reconciliation/items/diff/batch",
            axum::routing::post(batch_update_diff_handler),
        )
        // 写 = finance:reconciliation:write（码已在 20261204280000 种子里登记，
        // 20261204360000 已给角色回填）：不回落到 finance:write 模块级门，
        // 否则持任一 finance 写码即可改对账差异。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:reconciliation:write"),
        ));

    read_routes.merge(write_routes)
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    request_body = CreateReconciliationSessionRequest,
    path = "/api/finance/reconciliation/sessions",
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
    // `page=0` 会让 service 拼出 `OFFSET -20`，Postgres 直接报错 500；
    // `page_size` 无上限则一次拉全表。与 loans / sales_invoice 等模块口径对齐。
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);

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
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    request_body = ImportReconciliationItemsRequest,
    path = "/api/finance/reconciliation/sessions/{session_id}/items/import",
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
    security(("BearerAuth" = ["finance:reconciliation:read"])),
    path = "/api/finance/reconciliation/sessions/{session_id}/items",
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

    let source_type = match parse_query_enum(
        params.source_type.as_deref(),
        "source_type",
        &["bank", "erp"],
        |s| match s {
            "bank" => Some(ItemSource::Bank),
            "erp" => Some(ItemSource::Erp),
            _ => None,
        },
    ) {
        Ok(v) => v,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let match_status = match parse_query_enum(
        params.match_status.as_deref(),
        "match_status",
        &["unmatched", "matched", "diff", "manual"],
        |s| match s {
            "unmatched" => Some(MatchStatus::Unmatched),
            "matched" => Some(MatchStatus::Matched),
            "diff" => Some(MatchStatus::Diff),
            "manual" => Some(MatchStatus::Manual),
            _ => None,
        },
    ) {
        Ok(v) => v,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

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
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    request_body = UpdateDiffRequest,
    path = "/api/finance/reconciliation/items/{item_id}/diff",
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

/// 查询参数里的枚举取值：未传或空白视为「不过滤」；传了但不在允许集合内 → 422。
///
/// 原先 handler 用 `match ... { "bank" => Some(..), _ => None }`，非法值会静默变成
/// 「不过滤」，前端传错枚举（`source_type=bankk`）时拿到全量数据却以为已筛选。
fn parse_query_enum<T, F>(
    raw: Option<&str>,
    field: &str,
    allowed: &[&str],
    map: F,
) -> Result<Option<T>, (u16, String)>
where
    F: Fn(&str) -> Option<T>,
{
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    match map(raw) {
        Some(v) => Ok(Some(v)),
        None => Err((
            422,
            format!("{field} 取值无效：{raw}，可选 {}", allowed.join(" / ")),
        )),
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
    security(("BearerAuth" = ["finance:reconciliation:write"])),
    request_body = BatchDiffRequest,
    path = "/api/finance/reconciliation/items/diff/batch",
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

    // 解析失败不能静默回退「今天」：会按另一个基准日算出一套账龄数字，还带着用户
    // 指定的 as_of_date 标签返回，看上去完全正常。
    let as_of_date = match params.as_of_date.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => match s.parse::<chrono::NaiveDate>() {
            Ok(v) => v,
            Err(_) => {
                return ApiResponse::error(
                    422,
                    &format!("as_of_date 格式无效：{s}，应为 YYYY-MM-DD"),
                )
            }
        },
        _ => chrono::Utc::now().date_naive(),
    };
    // 非法 direction 不能静默按「应付」算：查应收却拿到应付数字，且返回体里
    // direction 字段回显的还是原值，无从发现。
    let direction = match params.direction.trim() {
        "receivable" => "receivable",
        "payable" => "payable",
        other => {
            return ApiResponse::error(
                422,
                &format!("direction 取值无效：{other}，可选 receivable / payable"),
            )
        }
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

    // ===== 对账路由读/写分流的结构棘轮（防「只读码可写」回归） =====

    /// 解析 create_routes 里 read/write 两个子 Router 各自挂的 (verb, path)。
    fn recon_route_blocks(src: &str) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let start = src
            .find("pub fn create_routes() -> Router<AppState> {")
            .expect("create_routes 不存在");
        let seg = &src[start..];
        let read_start = seg
            .find("let read_routes = Router::new()")
            .expect("read 块缺失");
        let read_end = seg
            .find("require_permission(\"finance:reconciliation:read\")")
            .expect("read 层缺失");
        let write_start = seg
            .find("let write_routes = Router::new()")
            .expect("write 块缺失");
        let write_end = seg
            .find("require_permission(\"finance:reconciliation:write\")")
            .expect("write 层缺失");
        assert!(read_end < write_start, "read 层必须出现在 write 块之前");
        let routes = |block: &str| -> Vec<(String, String)> {
            let mut out = Vec::new();
            let mut rest = block;
            while let Some(i) = rest.find(".route(") {
                rest = &rest[i + 7..];
                let end = rest.find(')').unwrap_or(rest.len());
                let chunk = &rest[..end];
                if let (Some(a), Some(b)) = (chunk.find('"'), chunk.rfind('"')) {
                    let path = chunk[a + 1..b].to_string();
                    let tail = &chunk[b..];
                    if let Some(v) = tail.find("routing::") {
                        let verb: String = tail[v + "routing::".len()..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphabetic())
                            .collect();
                        out.push((verb.to_uppercase(), path));
                    }
                }
            }
            out
        };
        (
            routes(&seg[read_start..read_end]),
            routes(&seg[write_start..write_end]),
        )
    }

    #[test]
    fn reconciliation_write_routes_are_not_behind_read_gate() {
        let (read, write) = recon_route_blocks(include_str!("reconciliation.rs"));
        assert!(
            !read.is_empty() && !write.is_empty(),
            "两个子 Router 都不应为空"
        );
        let leaked: Vec<_> = read
            .iter()
            .filter(|(verb, _)| verb != "GET")
            .map(|(v, p)| format!("{v} {p}"))
            .collect();
        assert!(
            leaked.is_empty(),
            "写路由误挂到只读 Router（只读码可写）: {leaked:?}"
        );
        // 每条路由必须恰好出现在一个子 Router 里（漏挂 = 404，重复 = panic）
        let mut all: Vec<String> = read
            .iter()
            .chain(write.iter())
            .map(|(v, p)| format!("{v} {p}"))
            .collect();
        let total = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), total, "同一 method+path 被挂了两次: {all:?}");
    }

    /// 抽出文件里每个 utoipa path 注解块的 (verb, path, 注解码)。
    ///
    /// 解析不出三要素就带着块内容直接 panic —— 不再「解析不到就跳过」：跳过一个
    /// 再靠条数断言报错，会把「哪条注解坏了」变成「条数不对」，排障要多跑一轮。
    ///
    /// 起始标记在运行时拼出来，避免本文件里出现会被 R5 规则误判的字面量。
    fn recon_annotations(src: &str) -> Vec<(String, String, String)> {
        let needle = format!("#[{}{}(", "utoipa::", "path");
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(i) = rest.find(&needle) {
            rest = &rest[i..];
            let Some(end) = rest.find(")]") else {
                panic!("utoipa 注解块未闭合: {}", &rest[..rest.len().min(200)]);
            };
            let block = &rest[..end];
            rest = &rest[end..];
            let verb = match ["get", "post", "put", "delete", "patch"]
                .iter()
                .find(|v| block.contains(&format!("\n    {v},")))
            {
                Some(v) => v.to_uppercase(),
                None => panic!(
                    "注解块缺少 http 方法（期望 4 空格缩进的 get/post/put/delete/patch）: {}",
                    &block[..block.len().min(200)]
                ),
            };
            let path = match block.find("path = \"") {
                Some(p) => {
                    let ps = &block[p + 8..];
                    let e = ps.find('"').unwrap_or_else(|| {
                        panic!("path 引号未闭合: {}", &block[..block.len().min(200)])
                    });
                    ps[..e].to_string()
                }
                None => panic!(
                    "注解块缺少 path = \"...\": {}",
                    &block[..block.len().min(200)]
                ),
            };
            let code = match block.find("\"finance:") {
                Some(c) => {
                    let cs = &block[c + 1..];
                    let e = cs.find('"').unwrap_or_else(|| {
                        panic!("security 码引号未闭合: {}", &block[..block.len().min(200)])
                    });
                    cs[..e].to_string()
                }
                None => panic!(
                    "注解块缺少 security((\"BearerAuth\" = [\"finance:...\"])): {}",
                    &block[..block.len().min(200)]
                ),
            };
            out.push((verb, path, code));
        }
        out
    }

    /// 反证：注解块写坏（缺 http 方法）必须被 panic 抓到，而不是被静默跳过。
    #[test]
    #[should_panic(expected = "注解块缺少 http 方法")]
    fn recon_annotations_panics_on_bad_block() {
        let bad = format!(
            "#[{}{}(\n    path = \"/reconciliation/sessions\",\n    security((\"BearerAuth\" = [\"finance:reconciliation:read\"])),\n)]",
            "utoipa::", "path"
        );
        let _ = recon_annotations(&bad);
    }

    #[test]
    fn reconciliation_annotations_match_enforced_gate() {
        let src = include_str!("reconciliation.rs");
        let (read, write) = recon_route_blocks(src);
        let anns = recon_annotations(src);

        // 注解统一写对外路径（必须带 /api/finance 前缀，本文件不再允许服务内相对写法）；
        // Router 里是服务内相对路径，比对前去掉前缀。缺前缀直接判为坏注解。
        let mut prefix_problems: Vec<String> = Vec::new();
        let mut by_route: Vec<((String, String), String)> = anns
            .iter()
            .map(|(v, p, c)| {
                let rel = match p.strip_prefix("/api/finance/") {
                    Some(rest) => format!("/{rest}"),
                    None => {
                        prefix_problems.push(format!("{v} {p}: 注解 path 缺 /api/finance/ 前缀"));
                        p.clone()
                    }
                };
                ((v.clone(), rel), c.clone())
            })
            .collect();
        by_route.sort();
        let before = by_route.len();
        by_route.dedup();
        assert_eq!(
            before,
            by_route.len(),
            "同一 method+path 出现多条注解: {by_route:?}"
        );

        let mut problems: Vec<String> = prefix_problems;
        let check_gate = |routes: &[(String, String)], want: &str, problems: &mut Vec<String>| {
            for (verb, path) in routes {
                match by_route.iter().find(|((v, p), _)| v == verb && p == path) {
                    None => problems.push(format!("{verb} {path}: 缺 utoipa 注解")),
                    Some((_, code)) if code != want => {
                        problems.push(format!("{verb} {path}: 注解 {code} ≠ 实际门 {want}"))
                    }
                    Some(_) => {}
                }
            }
        };
        check_gate(&read, "finance:reconciliation:read", &mut problems);
        check_gate(&write, "finance:reconciliation:write", &mut problems);

        let total = read.len() + write.len();
        if by_route.len() != total {
            problems.push(format!(
                "注解条数 {} ≠ 路由条数 {}：存在没有对应路由的注解",
                by_route.len(),
                total
            ));
        }
        assert!(problems.is_empty(), "路由与注解不一致: {problems:?}");
    }
}
