use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::purchase_requisition_approval_status::PurchaseRequisitionApprovalStatus;
use super::purchase_requisition_status::PurchaseRequisitionStatus;
use super::ApiState;
use crate::models::purchase_requisition::{
    CreatePurchaseRequisitionRequest, PurchaseRequisition, PurchaseRequisitionQueryParams,
    UpdatePurchaseRequisitionRequest,
};
use crate::modules::requisition_resubmit_approval::append_note;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

/// 审批动作的审计行：只追加、不覆盖原备注。
///
/// 审批/驳回此前用 `remarks = COALESCE($2, remarks)` 直接覆盖，操作说明一填，
/// 「退回草稿 / 重新提交审批」的历史就整段丢失。这里把操作说明单独拼成一行，
/// 由 SQL 追加到原备注末尾；无说明时返回 None，保持原备注不动。
#[must_use]
fn approval_audit_line(remarks: Option<&str>, operator: &str, action: &str) -> Option<String> {
    remarks
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|reason| append_note(None, operator, action, reason, Utc::now()))
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-requisitions",
            get(list_requisitions).post(create_requisition),
        )
        .route(
            "/purchase-requisitions/{id}",
            get(get_requisition)
                .put(update_requisition)
                .delete(delete_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/submit",
            post(submit_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/approve",
            post(approve_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/reject",
            post(reject_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/cancel",
            post(cancel_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/convert-to-order",
            post(convert_to_order),
        )
        .route(
            "/purchase-requisitions/{id}/items",
            get(list_requisition_items).post(create_requisition_item),
        )
        .route(
            "/purchase-requisitions/{id}/items/{item_id}",
            put(update_requisition_item).delete(delete_requisition_item),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn list_requisitions(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PurchaseRequisitionQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match PurchaseRequisitionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购申请状态".to_string(),
                ))
            }
        },
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立采购申请列表查询作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取采购申请列表失败", e));
        }
    };
    let requisitions = sqlx::query_as::<_, PurchaseRequisition>(
        only_own_schema_query!("scm", "SELECT id, tenant_id, requisition_no, title, applicant_id, applicant_name, department_id, department_name, request_date, required_date, total_amount, currency, status, priority, supplier_id, supplier_name, approval_status, approver, approved_at, remarks, created_at, updated_at, deleted_at FROM scm.purchase_requisitions WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND tenant_id = $4::uuid ORDER BY created_at DESC LIMIT $2 OFFSET $3"),
    )
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    // 统计失败不再洗成「总共 0 条」，否则列表看起来是空数据
    let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_requisitions WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND tenant_id = $2::uuid"
    ))
    .bind(status_filter)
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计采购申请总数失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取采购申请列表失败", e));
        }
    };

    match requisitions {
        Ok(mut items) => {
            for item in &mut items {
                item.approval_status = PurchaseRequisitionApprovalStatus::normalize_option(
                    item.approval_status.as_deref(),
                )
                .map(str::to_string);
            }
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取采购申请列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取采购申请列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购申请列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body = CreatePurchaseRequisitionRequest,
    path = "/purchase-requisitions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn create_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<CreatePurchaseRequisitionRequest>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let request_date = DateTime::parse_from_rfc3339(&data.request_date)
        .unwrap_or_else(|_| chrono::Utc::now().into())
        .with_timezone(&chrono::Utc);

    let required_date = data.required_date.as_ref().map(|d| {
        DateTime::parse_from_rfc3339(d)
            .unwrap_or_else(|_| chrono::Utc::now().into())
            .with_timezone(&chrono::Utc)
    });

    let applicant_id = data
        .applicant_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let department_id = data
        .department_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let supplier_id = data
        .supplier_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());

    // 自动生成采购申请编号
    let requisition_no = data.requisition_no.clone().unwrap_or_else(|| {
        let now = chrono::Utc::now();
        format!("PR-{}", now.timestamp_millis())
    });

    let requisition = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_requisitions (
            requisition_no, title, applicant_id, department_id,
            request_date, required_date, priority, supplier_id, supplier_name, remarks, status, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
            (SELECT name FROM scm.suppliers WHERE id = $8 AND deleted_at IS NULL),
            $9, $10, $11)
        RETURNING *
        "#
    ))
    .bind(&requisition_no)
    .bind(&data.title)
    .bind(applicant_id)
    .bind(department_id)
    .bind(request_date)
    .bind(required_date)
    .bind(&data.priority)
    .bind(supplier_id)
    .bind(&data.remarks)
    .bind(PurchaseRequisitionStatus::DEFAULT.as_db_str())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "创建采购申请成功")
        }
        Err(e) => {
            tracing::error!("创建采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn get_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let requisition = sqlx::query_as::<_, PurchaseRequisition>(
        only_own_schema_query!("scm", "SELECT id, tenant_id, requisition_no, title, applicant_id, applicant_name, department_id, department_name, request_date, required_date, total_amount, currency, status, priority, supplier_id, supplier_name, approval_status, approver, approved_at, remarks, created_at, updated_at, deleted_at FROM scm.purchase_requisitions WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid")
    )
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(mut item) => {
            item.approval_status = PurchaseRequisitionApprovalStatus::normalize_option(
                item.approval_status.as_deref(),
            )
            .map(str::to_string);
            ApiResponse::success(item, "获取采购申请成功")
        }
        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::from(TopemsError::ResourceNotFound("采购申请不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("获取采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body = UpdatePurchaseRequisitionRequest,
    path = "/purchase-requisitions/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn update_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<UpdatePurchaseRequisitionRequest>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let required_date = data.required_date.as_ref().map(|d| {
        DateTime::parse_from_rfc3339(d)
            .unwrap_or_else(|_| chrono::Utc::now().into())
            .with_timezone(&chrono::Utc)
    });

    let supplier_id = data
        .supplier_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let status = match data.status.as_deref() {
        None | Some("") => None,
        Some(raw) => match PurchaseRequisitionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购申请状态".to_string(),
                ))
            }
        },
    };

    let requisition = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_requisitions SET
            title = COALESCE($1, title),
            required_date = COALESCE($2, required_date),
            priority = COALESCE($3, priority),
            supplier_id = COALESCE($4, supplier_id),
            supplier_name = CASE WHEN $4::uuid IS NULL THEN supplier_name
                                 ELSE (SELECT name FROM scm.suppliers WHERE id = $4 AND deleted_at IS NULL) END,
            status = COALESCE($5, status),
            remarks = COALESCE($6, remarks)
        WHERE id = $7 AND deleted_at IS NULL AND tenant_id = $8::uuid
        RETURNING *
        "#
    ))
    .bind(&data.title)
    .bind(required_date)
    .bind(&data.priority)
    .bind(supplier_id)
    .bind(status)
    .bind(&data.remarks)
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "更新采购申请成功")
        }
        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::from(TopemsError::ResourceNotFound("采购申请不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("更新采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn delete_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query(
        only_own_schema_query!("scm", "UPDATE scm.purchase_requisitions SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid")
    )
    .bind(requisition_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success("".to_string(), "删除采购申请成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("采购申请不存在".to_string())),
        Err(e) => {
            tracing::error!("删除采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/purchase-requisitions/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn submit_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let requisition = sqlx::query_as::<_, PurchaseRequisition>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_requisitions SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status = 'draft' AND tenant_id = $4::uuid RETURNING *"),
    )
    .bind(PurchaseRequisitionStatus::Pending.as_db_str())
    .bind(remarks)
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "提交采购申请成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购申请状态不正确，无法提交".to_string(),
        )),
        Err(e) => {
            tracing::error!("提交采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("提交采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:approve"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/purchase-requisitions/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn approve_requisition(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:approve") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let audit_line = approval_audit_line(remarks.as_deref(), &claims.username, "审批通过");
    // T66：先读自动转单开关（审批事务内只读，不影响后续提交）
    let auto_convert =
        crate::modules::sourcing_rules::load_auto_convert_requisition(&mut **txn, tenant_bind)
            .await;

    let requisition = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_requisitions SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(),
            remarks = CASE WHEN $2::text IS NULL THEN remarks
                           ELSE concat_ws(E'\n', NULLIF(btrim(remarks), ''), $2::text) END
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' AND tenant_id = $4::uuid
        RETURNING *
        "#
    ))
    .bind(&claims.sub)
    .bind(audit_line)
    .bind(requisition_id)
    .bind(tenant_bind)
    .bind(PurchaseRequisitionStatus::Approved.as_db_str())
    .bind(PurchaseRequisitionApprovalStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(mut item) => {
            // T66：审批与转单同一事务。业务性跳过（无供应商 / 已有单）不影响审批；
            // 真正的写库异常则整体回滚，避免「审批通过但没有订单」的中间态。
            let mut converted = false;
            if auto_convert {
                if item.supplier_id.is_none() {
                    tracing::warn!(
                        requisition = %requisition_id,
                        "采购申请未指定供应商，跳过自动转单（审批照常通过）"
                    );
                } else {
                    match state.db.scope_with(txn).await {
                        Ok(mut scope) => {
                            match insert_order_from_requisition(&mut scope, tenant_bind, &item)
                                .await
                            {
                                Ok((_, po_no, _)) => {
                                    converted = true;
                                    item.status = PurchaseRequisitionStatus::Converted
                                        .as_db_str()
                                        .to_string();
                                    tracing::info!(
                                        requisition = %requisition_id, po_no = %po_no,
                                        "采购申请审批通过后已自动转采购订单"
                                    );
                                }
                                Err(OrderInsertError::MissingItems(msg)) => {
                                    tracing::warn!(
                                        requisition = %requisition_id, reason = %msg,
                                        "采购申请没有明细，跳过自动转单（审批照常通过）"
                                    );
                                }
                                Err(OrderInsertError::AlreadyExists(_)) => {
                                    converted = true;
                                    item.status = PurchaseRequisitionStatus::Converted
                                        .as_db_str()
                                        .to_string();
                                    tracing::info!(
                                        requisition = %requisition_id,
                                        "采购申请已有采购订单，复用既有单"
                                    );
                                }
                                Err(OrderInsertError::Failed(msg)) => {
                                    tracing::error!(
                                        requisition = %requisition_id, reason = %msg,
                                        "自动转单失败，回滚审批"
                                    );
                                    return ApiResponse::from(TopemsError::Internal(format!(
                                        "自动转采购订单失败：{msg}"
                                    )));
                                }
                            }
                        }
                        Err(e) => {
                            tracing::error!("建立转单作用域失败: {}", e);
                            return ApiResponse::from(TopemsError::internal(
                                "建立转单作用域失败",
                                e,
                            ));
                        }
                    }
                }
            }

            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            if converted {
                ApiResponse::success(item, "审批通过并自动生成采购订单")
            } else {
                ApiResponse::success(item, "审批通过采购申请成功")
            }
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购申请状态不正确，无法审批".to_string(),
        )),
        Err(e) => {
            tracing::error!("审批采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审批采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:approve"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/purchase-requisitions/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn reject_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:approve") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let audit_line = approval_audit_line(remarks.as_deref(), &claims.username, "审批驳回");
    let requisition = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_requisitions SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(),
            remarks = CASE WHEN $2::text IS NULL THEN remarks
                           ELSE concat_ws(E'\n', NULLIF(btrim(remarks), ''), $2::text) END
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' AND tenant_id = $4::uuid
        RETURNING *
        "#
    ))
    .bind(&claims.sub)
    .bind(audit_line)
    .bind(requisition_id)
    .bind(tenant_bind)
    .bind(PurchaseRequisitionStatus::Rejected.as_db_str())
    .bind(PurchaseRequisitionApprovalStatus::Rejected.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "拒绝采购申请成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购申请状态不正确，无法拒绝".to_string(),
        )),
        Err(e) => {
            tracing::error!("拒绝采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("拒绝采购申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/purchase-requisitions/{id}/cancel",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn cancel_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseRequisition> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let requisition = sqlx::query_as::<_, PurchaseRequisition>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_requisitions SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status IN ('draft', 'pending') AND tenant_id = $4::uuid RETURNING *"),
    )
    .bind(PurchaseRequisitionStatus::Cancelled.as_db_str())
    .bind(remarks)
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match requisition {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "取消采购申请成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购申请状态不正确，无法取消".to_string(),
        )),
        Err(e) => {
            tracing::error!("取消采购申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("取消采购申请失败".to_string()))
        }
    }
}

/// 由采购申请生成采购订单（转单与自动转单共用）。
pub(crate) enum OrderInsertError {
    /// 并发下已有订单（返回既有单快照）
    AlreadyExists(serde_json::Value),
    /// 申请没有明细行：转出来的订单只有表头金额，属空壳单，必须先在申请里补行
    MissingItems(String),
    Failed(String),
}

/// 把一张「已审批」的采购申请落成 draft 采购订单：
/// 生成单号（冲突重试 8 次）→ 建订单头 → 整表复制明细 → 重算金额 →
/// 申请状态改 converted。调用方负责事务提交。
pub(crate) async fn insert_order_from_requisition(
    scope: &mut ScopedTxn<'_>,
    tenant_bind: Uuid,
    requisition: &PurchaseRequisition,
) -> Result<(Uuid, String, Option<f64>), OrderInsertError> {
    let requisition_id = requisition.id;
    let supplier_id = match requisition.supplier_id {
        Some(v) => v,
        None => {
            return Err(OrderInsertError::Failed(
                "采购申请缺少供应商：请在该采购申请的编辑表单中补选供应商，再执行转采购订单"
                    .to_string(),
            ))
        }
    };
    let currency = requisition
        .currency
        .clone()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| "CNY".to_string());
    let remarks = format!(
        "由采购申请 {} 转入",
        requisition
            .requisition_no
            .clone()
            .unwrap_or_else(|| requisition_id.to_string())
    );
    let day = Utc::now().format("%Y%m%d").to_string();

    // T71：申请没有明细行时不落单。此前会转出一张只有表头金额的「空壳订单」，
    // 下游转入库单只能按 1 个到货单位兜底，收货数量与成本全部失真。
    let requisition_lines = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_requisition_items \
         WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_one(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0
    });
    if requisition_lines <= 0 {
        return Err(OrderInsertError::MissingItems(
            "采购申请没有明细行：请先在「申请明细」里补一行物料再转采购订单，\
             否则生成的订单没有可执行的明细"
                .to_string(),
        ));
    }

    let mut created: Option<(Uuid, String, Option<f64>)> = None;
    let mut last_error: Option<sqlx::Error> = None;
    for _ in 0..8 {
        let po_no = match next_order_no(scope, tenant_bind, &day).await {
            Ok(no) => no,
            Err(e) => {
                tracing::error!("生成采购单号失败: {}", e);
                return Err(OrderInsertError::Failed("生成采购单号失败".to_string()));
            }
        };
        let inserted = sqlx::query_as::<_, (Uuid, String, Option<f64>)>(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_orders \
             (po_no, supplier_id, order_date, expected_date, total_amount, currency, status, \
              remarks, requisition_id, created_by, tenant_id) \
             VALUES ($1, $2, now(), $3, $4, $5, 'draft', $6, $7, $8, $9::uuid) \
             RETURNING id, po_no, total_amount::float8"
        ))
        .bind(&po_no)
        .bind(supplier_id)
        .bind(requisition.required_date)
        .bind(requisition.total_amount)
        .bind(&currency)
        .bind(&remarks)
        .bind(requisition_id)
        .bind(None::<Uuid>)
        .bind(tenant_bind)
        .fetch_one(&mut *scope)
        .await;

        match inserted {
            Ok(row) => {
                created = Some(row);
                break;
            }
            Err(e) if is_unique_violation(&e) => {
                // 并发已建单 → 优先返回既有单
                if let Some(existing) =
                    load_requisition_order(scope, requisition_id, tenant_bind).await
                {
                    return Err(OrderInsertError::AlreadyExists(existing));
                }
                last_error = Some(e);
            }
            Err(e) => {
                tracing::error!("生成采购订单失败: {}", e);
                return Err(OrderInsertError::Failed("生成采购订单失败".to_string()));
            }
        }
    }

    let (order_id, po_no, _total_amount) = match created {
        Some(row) => row,
        None => {
            tracing::error!("采购单号连续冲突: {:?}", last_error);
            return Err(OrderInsertError::Failed(
                "采购单号生成冲突，请重试".to_string(),
            ));
        }
    };

    // 把申请明细整套复制成订单明细（无明细时订单保持表头金额）
    let copied = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.purchase_order_items \
         (tenant_id, order_id, line_no, item_name, specification, unit, quantity, \
          unit_price, total_price, remarks) \
         SELECT tenant_id, $1, line_no, item_name, specification, unit, quantity, \
                unit_price, total_price, remarks \
         FROM scm.purchase_requisition_items \
         WHERE requisition_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL \
         ORDER BY line_no, created_at"
    ))
    .bind(order_id)
    .bind(requisition_id)
    .bind(tenant_bind)
    .execute(&mut *scope)
    .await;
    if let Err(e) = copied {
        tracing::error!("复制采购申请明细到订单失败: {}", e);
        return Err(OrderInsertError::Failed(
            "复制采购申请明细到订单失败".to_string(),
        ));
    }

    let total_amount = match sqlx::query_scalar::<_, Option<f64>>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders po SET \
            total_amount = COALESCE((SELECT SUM(poi.total_price) \
                                     FROM scm.purchase_order_items poi \
                                     WHERE poi.order_id = po.id AND poi.deleted_at IS NULL), \
                                    po.total_amount), \
            updated_at = now() \
         WHERE po.id = $1 \
         RETURNING po.total_amount::float8"
    ))
    .bind(order_id)
    .fetch_one(&mut *scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("更新订单总额失败: {}", e);
            return Err(OrderInsertError::Failed("更新订单总额失败".to_string()));
        }
    };

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisitions SET status = $1, updated_at = now() \
         WHERE id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(PurchaseRequisitionStatus::Converted.as_db_str())
    .bind(requisition_id)
    .bind(tenant_bind)
    .execute(&mut *scope)
    .await;

    if let Err(e) = updated {
        tracing::error!("更新采购申请状态失败: {}", e);
        return Err(OrderInsertError::Failed("更新采购申请状态失败".to_string()));
    }

    Ok((order_id, po_no, total_amount))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/convert-to-order",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn convert_to_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let requisition_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    // 锁住申请行，避免并发重复转单
    let requisition = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_requisitions \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         FOR UPDATE"
    ))
    .bind(requisition_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let requisition = match requisition {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购申请不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询采购申请失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询采购申请失败".to_string()));
        }
    };

    // 已转单：幂等返回既有订单（软删后可重新生成）
    if let Some(existing) = load_requisition_order(&mut scope, requisition_id, tenant_bind).await {
        drop(scope);
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("rls commit failed: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
        }
        return ApiResponse::success(
            serde_json::json!({
                "created": false,
                "order": existing,
                "requisition": requisition,
            }),
            "该采购申请已生成采购订单",
        );
    }

    if requisition.status != PurchaseRequisitionStatus::Approved.as_db_str() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有已审批的采购申请可以转采购订单".to_string(),
        ));
    }
    if requisition.supplier_id.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "采购申请缺少供应商：请在该采购申请的编辑表单中补选供应商，再执行转采购订单"
                .to_string(),
        ));
    }

    let (order_id, po_no, total_amount) =
        match insert_order_from_requisition(&mut scope, tenant_bind, &requisition).await {
            Ok(v) => v,
            Err(OrderInsertError::AlreadyExists(existing)) => {
                drop(scope);
                if let Some(t) = guard.take() {
                    if let Err(e) = t.commit().await {
                        tracing::error!("rls commit failed: {}", e);
                        return ApiResponse::server_error("提交事务失败");
                    }
                }
                return ApiResponse::success(
                    serde_json::json!({
                        "created": false,
                        "order": existing,
                        "requisition": requisition,
                    }),
                    "该采购申请已生成采购订单",
                );
            }
            Err(OrderInsertError::MissingItems(msg)) => {
                return ApiResponse::from(TopemsError::ValidationFailed(msg));
            }
            Err(OrderInsertError::Failed(msg)) => {
                tracing::error!("生成采购订单失败: {}", msg);
                return ApiResponse::from(TopemsError::Internal(msg));
            }
        };

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "created": true,
            "order": {
                "id": order_id,
                "po_no": po_no,
                "status": "draft",
                "total_amount": total_amount,
                "supplier_id": requisition.supplier_id,
                "requisition_id": requisition_id,
                "expected_date": requisition.required_date,
            },
            "requisition": {
                "id": requisition.id,
                "requisition_no": requisition.requisition_no,
                "status": PurchaseRequisitionStatus::Converted.as_db_str(),
            },
        }),
        "转换为采购订单成功",
    )
}

// ===================== T36：采购申请明细行 =====================
//
// 申请此前只有表头；这里补明细的读/增/改/删，金额由明细自动重算，
// 转采购订单时把明细整套复制成订单明细（见 convert_to_order）。

#[derive(Debug, Clone, FromRow, serde::Serialize)]
struct RequisitionItemRow {
    id: Uuid,
    line_no: i32,
    product_code: Option<String>,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    unit_price: Option<f64>,
    total_price: Option<f64>,
    remarks: Option<String>,
}

/// 与订单明细同口径：草稿 / 待审批阶段可维护，审批后金额已对外承诺。
const REQ_ITEM_EDITABLE_STATUSES: [&str; 2] = ["draft", "pending"];

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RequisitionItemWriteRequest {
    #[serde(default, alias = "productCode")]
    pub product_code: Option<String>,
    #[serde(default, alias = "productName", alias = "itemName")]
    pub item_name: String,
    #[serde(default)]
    pub specification: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub quantity: f64,
    #[serde(default, alias = "unitPrice")]
    pub unit_price: Option<f64>,
    #[serde(default)]
    pub remarks: Option<String>,
}

fn validate_requisition_item(req: &RequisitionItemWriteRequest) -> Result<(), TopemsError> {
    if req.item_name.trim().is_empty() {
        return Err(TopemsError::ValidationFailed(
            "物料名称不能为空".to_string(),
        ));
    }
    if !req.quantity.is_finite() || req.quantity <= 0.0 {
        return Err(TopemsError::ValidationFailed("数量必须大于 0".to_string()));
    }
    if let Some(price) = req.unit_price {
        if !price.is_finite() || price < 0.0 {
            return Err(TopemsError::ValidationFailed("单价不能为负数".to_string()));
        }
    }
    Ok(())
}

fn requisition_item_total(quantity: f64, unit_price: Option<f64>) -> Option<f64> {
    unit_price.map(|price| {
        let v = quantity * price;
        (v * 100.0).round() / 100.0
    })
}

async fn load_requisition_status_for_items(
    txn: &mut PgConnection,
    requisition_id: Uuid,
    tenant_id: Uuid,
) -> Result<String, TopemsError> {
    let status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_requisitions \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(requisition_id)
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("查询采购申请状态失败", e))?;

    match status {
        Some(status) => Ok(status),
        None => Err(TopemsError::ResourceNotFound("采购申请不存在".to_string())),
    }
}

fn ensure_requisition_items_editable(status: &str) -> Result<(), TopemsError> {
    if REQ_ITEM_EDITABLE_STATUSES.contains(&status) {
        Ok(())
    } else {
        Err(TopemsError::ValidationFailed(
            "只有草稿或待审批的采购申请可以修改明细".to_string(),
        ))
    }
}

async fn recalc_requisition_total(
    txn: &mut PgConnection,
    requisition_id: Uuid,
    tenant_id: Uuid,
) -> Result<f64, sqlx::Error> {
    sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisitions pr SET \
            total_amount = COALESCE((SELECT SUM(pri.total_price) \
                                     FROM scm.purchase_requisition_items pri \
                                     WHERE pri.requisition_id = pr.id AND pri.deleted_at IS NULL), 0), \
            updated_at = now() \
         WHERE pr.id = $1 AND pr.tenant_id = $2::uuid \
         RETURNING pr.total_amount::float8"
    ))
    .bind(requisition_id)
    .bind(tenant_id)
    .fetch_one(&mut *txn)
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/{id}/items",
    params(("id" = Uuid, Path, description = "id")),
    responses((status = 200, description = "OK")),
    tag = "SCM/purchase-requisition"
)]
pub async fn list_requisition_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    if let Err(e) = load_requisition_status_for_items(txn, id, tenant_bind).await {
        return ApiResponse::from(e);
    }

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    let result = sqlx::query_as::<_, RequisitionItemRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, line_no, product_code, item_name, specification, unit,
               quantity::float8 AS quantity, unit_price::float8 AS unit_price,
               total_price::float8 AS total_price, remarks
        FROM scm.purchase_requisition_items
        WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no, created_at
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(items) => ApiResponse::success(
            serde_json::json!({
                "requisitionId": id,
                "items": items,
                "total": items.len(),
            }),
            "获取采购申请明细成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("获取采购申请明细失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/items",
    request_body = RequisitionItemWriteRequest,
    params(("id" = Uuid, Path, description = "id")),
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Validation failed")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn create_requisition_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RequisitionItemWriteRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    if let Err(e) = validate_requisition_item(&req) {
        return ApiResponse::from(e);
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let status = match load_requisition_status_for_items(txn, id, tenant_bind).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = ensure_requisition_items_editable(&status) {
        return ApiResponse::from(e);
    }

    let total = requisition_item_total(req.quantity, req.unit_price);
    let inserted = sqlx::query_as::<_, RequisitionItemRow>(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_requisition_items
            (tenant_id, requisition_id, line_no, product_code, item_name, specification,
             unit, quantity, unit_price, total_price, remarks)
        VALUES ($1::uuid, $2, COALESCE((SELECT MAX(line_no) FROM scm.purchase_requisition_items
                                        WHERE requisition_id = $2 AND deleted_at IS NULL), 0) + 1,
                $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id, line_no, product_code, item_name, specification, unit,
                  quantity::float8 AS quantity, unit_price::float8 AS unit_price,
                  total_price::float8 AS total_price, remarks
        "#
    ))
    .bind(tenant_bind)
    .bind(id)
    .bind(&req.product_code)
    .bind(req.item_name.trim())
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.quantity)
    .bind(req.unit_price)
    .bind(total)
    .bind(&req.remarks)
    .fetch_one(&mut scope)
    .await;

    let item = match inserted {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(TopemsError::internal("新增采购申请明细失败", e)),
    };

    drop(scope);
    let requisition_total = match recalc_requisition_total(txn, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("重算采购申请金额失败", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "item": item,
            "requisitionId": id,
            "requisitionTotal": requisition_total,
        }),
        "采购申请明细已新增",
    )
}

async fn load_requisition_item_for_update(
    txn: &mut PgConnection,
    requisition_id: Uuid,
    item_id: Uuid,
    tenant_id: Uuid,
) -> Result<Option<RequisitionItemRow>, TopemsError> {
    sqlx::query_as::<_, RequisitionItemRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, line_no, product_code, item_name, specification, unit,
               quantity::float8 AS quantity, unit_price::float8 AS unit_price,
               total_price::float8 AS total_price, remarks
        FROM scm.purchase_requisition_items
        WHERE id = $1 AND requisition_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(item_id)
    .bind(requisition_id)
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("查询采购申请明细失败", e))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/items/{item_id}",
    request_body = RequisitionItemWriteRequest,
    params(
        ("id" = Uuid, Path, description = "requisition id"),
        ("item_id" = Uuid, Path, description = "item id")
    ),
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Validation failed")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn update_requisition_item(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RequisitionItemWriteRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    if let Err(e) = validate_requisition_item(&req) {
        return ApiResponse::from(e);
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let status = match load_requisition_status_for_items(txn, id, tenant_bind).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    if let Err(e) = ensure_requisition_items_editable(&status) {
        return ApiResponse::from(e);
    }

    match load_requisition_item_for_update(txn, id, item_id, tenant_bind).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "采购申请明细不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(e),
    }

    let total = requisition_item_total(req.quantity, req.unit_price);
    let updated = sqlx::query_as::<_, RequisitionItemRow>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_requisition_items SET
            product_code = $1, item_name = $2, specification = $3, unit = $4,
            quantity = $5, unit_price = $6, total_price = $7, remarks = $8,
            updated_at = now()
        WHERE id = $9 AND requisition_id = $10 AND tenant_id = $11::uuid AND deleted_at IS NULL
        RETURNING id, line_no, product_code, item_name, specification, unit,
                  quantity::float8 AS quantity, unit_price::float8 AS unit_price,
                  total_price::float8 AS total_price, remarks
        "#
    ))
    .bind(&req.product_code)
    .bind(req.item_name.trim())
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.quantity)
    .bind(req.unit_price)
    .bind(total)
    .bind(&req.remarks)
    .bind(item_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let item = match updated {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新采购申请明细失败", e)),
    };

    let requisition_total = match recalc_requisition_total(txn, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("重算采购申请金额失败", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "item": item,
            "requisitionId": id,
            "requisitionTotal": requisition_total,
        }),
        "采购申请明细已保存",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/items/{item_id}",
    params(
        ("id" = Uuid, Path, description = "requisition id"),
        ("item_id" = Uuid, Path, description = "item id")
    ),
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "Not found")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn delete_requisition_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-requisition:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let status = match load_requisition_status_for_items(txn, id, tenant_bind).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = ensure_requisition_items_editable(&status) {
        return ApiResponse::from(e);
    }

    let deleted = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisition_items SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND requisition_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL \
         RETURNING id"
    ))
    .bind(item_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    match deleted {
        Ok(Some(item_id)) => {
            drop(scope);
            let requisition_total = match recalc_requisition_total(txn, id, tenant_bind).await {
                Ok(v) => v,
                Err(e) => {
                    return ApiResponse::from(TopemsError::internal("重算采购申请金额失败", e))
                }
            };
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "deleted": item_id,
                    "requisitionId": id,
                    "requisitionTotal": requisition_total,
                }),
                "采购申请明细已删除",
            )
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "采购申请明细不存在".to_string(),
        )),
        Err(e) => ApiResponse::from(TopemsError::internal("删除采购申请明细失败", e)),
    }
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|db| db.code())
        .map(|code| code == "23505")
        .unwrap_or(false)
}

async fn next_order_no(
    txn: &mut ScopedTxn<'_>,
    tenant_id: Uuid,
    day: &str,
) -> Result<String, sqlx::Error> {
    let prefix = format!("PO-{day}-");
    let last = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT po_no FROM scm.purchase_orders \
         WHERE po_no LIKE $1 AND tenant_id = $2::uuid \
         ORDER BY po_no DESC LIMIT 1"
    ))
    .bind(format!("{prefix}%"))
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await?;

    let seq = last
        .as_deref()
        .and_then(|no| no.rsplit('-').next())
        .and_then(|tail| tail.parse::<i32>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{prefix}{seq:03}"))
}

pub(crate) async fn load_requisition_order(
    txn: &mut ScopedTxn<'_>,
    requisition_id: Uuid,
    tenant_id: Uuid,
) -> Option<serde_json::Value> {
    let row = match sqlx::query_as::<_, (Uuid, String, String, Option<f64>, Option<Uuid>)>(
        only_own_schema_query!(
            "scm",
            "SELECT id, po_no, status, total_amount::float8, requisition_id \
             FROM scm.purchase_orders \
             WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
             LIMIT 1"
        ),
    )
    .bind(requisition_id)
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(row) => row,
        // 读失败不得静默成「没有已有订单」——那会让转单逻辑再建一张重复采购订单
        Err(e) => {
            tracing::warn!(error = %e, requisition_id = %requisition_id, "读取申请单已有采购订单失败，按未找到处理");
            None
        }
    };

    row.map(|(id, po_no, status, total_amount, requisition_id)| {
        serde_json::json!({
            "id": id,
            "po_no": po_no,
            "status": status,
            "total_amount": total_amount,
            "requisition_id": requisition_id,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::purchase_requisition::PurchaseRequisitionQueryParams;

    #[test]
    fn approval_audit_line_skips_blank_reason() {
        assert!(approval_audit_line(None, "admin", "审批通过").is_none());
        assert!(approval_audit_line(Some("   "), "admin", "审批驳回").is_none());
    }

    #[test]
    fn approval_audit_line_appends_one_line_without_leading_newline() {
        let line =
            approval_audit_line(Some("  已核对单价  "), "admin", "审批通过").expect("应有审计行");
        assert!(line.contains("admin] 审批通过：已核对单价"), "{line}");
        assert!(!line.starts_with('\n'), "{line}");
        assert!(!line.ends_with('\n'), "{line}");
        assert_eq!(line.lines().count(), 1, "{line}");
    }

    #[test]
    fn purchase_requisition_query_params_defaults_via_serde() {
        let q: PurchaseRequisitionQueryParams =
            serde_json::from_str("{}").expect("deserialize empty");
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
        assert!(q.status.is_none());
    }

    #[test]
    fn purchase_requisition_query_params_roundtrip_preserves_fields() {
        let json = r#"{
            "page": 3,
            "page_size": 15,
            "status": "approved"
        }"#;
        let q: PurchaseRequisitionQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page, Some(3));
        assert_eq!(q.page_size, Some(15));
        assert_eq!(q.status.as_deref(), Some("approved"));
    }

    #[test]
    fn purchase_requisition_query_params_partial_population() {
        let json = r#"{"status": "draft"}"#;
        let q: PurchaseRequisitionQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.status.as_deref(), Some("draft"));
        assert!(q.page.is_none());
    }

    #[test]
    fn purchase_requisition_query_params_ignores_unknown_fields() {
        let json = r#"{"page": 1, "extra": "ignored"}"#;
        let q: PurchaseRequisitionQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page, Some(1));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }

    #[test]
    fn uuid_parse_str_validates_id_format() {
        // Replicates the ID validation logic used in the handlers.
        let valid = "550e8400-e29b-41d4-a716-446655440000";
        assert!(Uuid::parse_str(valid).is_ok());
        let invalid = "not-a-uuid";
        assert!(Uuid::parse_str(invalid).is_err());
    }
}
