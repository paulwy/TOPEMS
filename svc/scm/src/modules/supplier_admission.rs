use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::supplier_admission_approval_status::SupplierAdmissionApprovalStatus;
use super::supplier_admission_status::SupplierAdmissionStatus;
use super::ApiState;
use crate::models::supplier_admission::{
    AuditRequest, CreateSupplierAdmissionRequest, SupplierAdmission, SupplierAdmissionQueryParams,
    UpdateSupplierAdmissionRequest,
};
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/supplier-admissions",
            get(list_admissions).post(create_admission),
        )
        .route(
            "/supplier-admissions/{id}",
            get(get_admission)
                .put(update_admission)
                .delete(delete_admission),
        )
        .route("/supplier-admissions/{id}/submit", post(submit_admission))
        .route("/supplier-admissions/{id}/approve", post(approve_admission))
        .route("/supplier-admissions/{id}/reject", post(reject_admission))
        .route("/supplier-admissions/{id}/audit", post(audit_admission))
        .route(
            "/supplier-admissions/{id}/activate-supplier",
            post(activate_supplier),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/supplier-admissions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn list_admissions(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<SupplierAdmissionQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:read",
        &ModulePermission::SupplierRead,
    ) {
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
        Some(raw) => match SupplierAdmissionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商准入状态".to_string(),
                ))
            }
        },
    };

    let approval_status_filter = match params.approval_status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match SupplierAdmissionApprovalStatus::from_db_str(raw) {
            Some(value) => Some(value.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商准入审批状态".to_string(),
                ))
            }
        },
    };

    let admissions = sqlx::query_as::<_, SupplierAdmission>(
        only_own_schema_query!("scm", "SELECT id, admission_no, supplier_name, short_name, contact_person, contact_phone, contact_email, address, business_license, tax_registration, organization_code, legal_representative, registered_capital, established_date, business_scope, supplier_category, risk_level, status, approval_status, approver, approved_at, applicant, application_date, remarks, created_at, updated_at, deleted_at FROM scm.supplier_admissions WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND ($5::text IS NULL OR approval_status = $5) AND tenant_id = $4::uuid ORDER BY created_at DESC LIMIT $2 OFFSET $3"),
    )
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .bind(approval_status_filter)
    .fetch_all(&mut **txn)
    .await;

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.supplier_admissions WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND ($3::text IS NULL OR approval_status = $3) AND tenant_id = $2::uuid"
    ))
    .bind(status_filter)
    .bind(tenant_bind)
    .bind(approval_status_filter)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or(0);

    match admissions {
        Ok(mut items) => {
            for item in &mut items {
                item.approval_status = SupplierAdmissionApprovalStatus::normalize_option(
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
                "获取供应商准入列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取供应商准入列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取供应商准入列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn create_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<CreateSupplierAdmissionRequest>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission = sqlx::query_as::<_, SupplierAdmission>(
        only_own_schema_query!("scm", r#"
        INSERT INTO scm.supplier_admissions (
            admission_no, supplier_name, short_name, contact_person,
            contact_phone, contact_email, address, business_license,
            tax_registration, organization_code, legal_representative,
            registered_capital, established_date, business_scope,
            supplier_category, applicant, remarks, status, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13::date, $14, $15, $16, $17, $18, $19)
        RETURNING *
        "#),
    )
    .bind(&data.admission_no)
    .bind(&data.supplier_name)
    .bind(&data.short_name)
    .bind(&data.contact_person)
    .bind(&data.contact_phone)
    .bind(&data.contact_email)
    .bind(&data.address)
    .bind(&data.business_license)
    .bind(&data.tax_registration)
    .bind(&data.organization_code)
    .bind(&data.legal_representative)
    .bind(&data.registered_capital)
    .bind(&data.established_date)
    .bind(&data.business_scope)
    .bind(&data.supplier_category)
    .bind(&data.applicant)
    .bind(&data.remarks)
    .bind(SupplierAdmissionStatus::DEFAULT.as_db_str())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "创建供应商准入成功")
        }
        Err(e) => {
            tracing::error!("创建供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/supplier-admissions/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn get_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:read",
        &ModulePermission::SupplierRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let admission = sqlx::query_as::<_, SupplierAdmission>(
        only_own_schema_query!("scm", "SELECT id, admission_no, supplier_name, short_name, contact_person, contact_phone, contact_email, address, business_license, tax_registration, organization_code, legal_representative, registered_capital, established_date, business_scope, supplier_category, risk_level, status, approval_status, approver, approved_at, applicant, application_date, remarks, created_at, updated_at, deleted_at FROM scm.supplier_admissions WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"),
    )
    .bind(admission_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(mut item) => {
            item.approval_status =
                SupplierAdmissionApprovalStatus::normalize_option(item.approval_status.as_deref())
                    .map(str::to_string);
            ApiResponse::success(item, "获取供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ResourceNotFound(
            "供应商准入不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn update_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<UpdateSupplierAdmissionRequest>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let status = match data.status.as_deref() {
        None | Some("") => None,
        Some(raw) => match SupplierAdmissionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商准入状态".to_string(),
                ))
            }
        },
    };
    let admission = sqlx::query_as::<_, SupplierAdmission>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_admissions SET
            supplier_name = COALESCE($1, supplier_name),
            short_name = COALESCE($2, short_name),
            contact_person = COALESCE($3, contact_person),
            contact_phone = COALESCE($4, contact_phone),
            contact_email = COALESCE($5, contact_email),
            address = COALESCE($6, address),
            business_license = COALESCE($7, business_license),
            tax_registration = COALESCE($8, tax_registration),
            organization_code = COALESCE($9, organization_code),
            legal_representative = COALESCE($10, legal_representative),
            registered_capital = COALESCE($11, registered_capital),
            established_date = COALESCE($12::date, established_date),
            business_scope = COALESCE($13, business_scope),
            supplier_category = COALESCE($14, supplier_category),
            risk_level = COALESCE($15, risk_level),
            status = COALESCE($16, status),
            remarks = COALESCE($17, remarks)
        WHERE id = $18 AND deleted_at IS NULL
          AND tenant_id = $19::uuid
        RETURNING *
        "#
    ))
    .bind(&data.supplier_name)
    .bind(&data.short_name)
    .bind(&data.contact_person)
    .bind(&data.contact_phone)
    .bind(&data.contact_email)
    .bind(&data.address)
    .bind(&data.business_license)
    .bind(&data.tax_registration)
    .bind(&data.organization_code)
    .bind(&data.legal_representative)
    .bind(&data.registered_capital)
    .bind(&data.established_date)
    .bind(&data.business_scope)
    .bind(&data.supplier_category)
    .bind(&data.risk_level)
    .bind(status)
    .bind(&data.remarks)
    .bind(admission_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "更新供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ResourceNotFound(
            "供应商准入不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("更新供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn delete_admission(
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
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let result = sqlx::query(
        only_own_schema_query!("scm", "UPDATE scm.supplier_admissions SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"),
    )
    .bind(admission_id)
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
            ApiResponse::success("".to_string(), "删除供应商准入成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound(
            "供应商准入不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("删除供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn submit_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let admission = sqlx::query_as::<_, SupplierAdmission>(
        only_own_schema_query!("scm", "UPDATE scm.supplier_admissions SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status = 'draft' AND tenant_id = $4::uuid RETURNING *"),
    )
    .bind(SupplierAdmissionStatus::Pending.as_db_str())
    .bind(remarks)
    .bind(admission_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "提交供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "供应商准入状态不正确，无法提交".to_string(),
        )),
        Err(e) => {
            tracing::error!("提交供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("提交供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn approve_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let admission = sqlx::query_as::<_, SupplierAdmission>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_admissions SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(), remarks = COALESCE($2, remarks)
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' 
          AND tenant_id = $4::uuid
        RETURNING *
        "#
    ))
    .bind(&claims.sub)
    .bind(remarks)
    .bind(admission_id)
    .bind(tenant_bind)
    .bind(SupplierAdmissionStatus::Approved.as_db_str())
    .bind(SupplierAdmissionApprovalStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "审批通过供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "供应商准入状态不正确，无法审批".to_string(),
        )),
        Err(e) => {
            tracing::error!("审批供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审批供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn reject_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let admission = sqlx::query_as::<_, SupplierAdmission>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_admissions SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(), remarks = COALESCE($2, remarks)
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' 
          AND tenant_id = $4::uuid
        RETURNING *
        "#
    ))
    .bind(&claims.sub)
    .bind(remarks)
    .bind(admission_id)
    .bind(tenant_bind)
    .bind(SupplierAdmissionStatus::Rejected.as_db_str())
    .bind(SupplierAdmissionApprovalStatus::Rejected.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "拒绝供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "供应商准入状态不正确，无法拒绝".to_string(),
        )),
        Err(e) => {
            tracing::error!("拒绝供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("拒绝供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}/audit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn audit_admission(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<AuditRequest>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    for item in &data.audit_items {
        let written = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.supplier_admission_audit_items (
                admission_id, audit_item, audit_result, auditor, remarks, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6)
            "#
        ))
        .bind(admission_id)
        .bind(&item.audit_item)
        .bind(&item.audit_result)
        .bind(&claims.sub)
        .bind(&item.remarks)
        .bind(tenant_bind)
        .execute(&mut **txn)
        .await;

        // 审核明细写失败必须整体回滚，不能"审核成功但明细没落库"。
        if let Err(e) = written {
            tracing::error!(
                target: "scm_admission",
                admission_id = %admission_id,
                audit_item = %item.audit_item,
                "写入审核明细失败，回滚整个审核: {}",
                e
            );
            if let Some(t) = guard.take() {
                if let Err(re) = t.rollback().await {
                    tracing::error!(target: "scm_admission", "回滚请求事务失败: {}", re);
                }
            }
            return ApiResponse::from(TopemsError::Internal("写入供应商审核明细失败".to_string()));
        }
    }

    let all_passed = data.audit_items.iter().all(|i| i.audit_result == "passed");
    let status = if all_passed {
        SupplierAdmissionStatus::Approved.as_db_str()
    } else {
        SupplierAdmissionStatus::Rejected.as_db_str()
    };
    let approval_status = if all_passed {
        SupplierAdmissionApprovalStatus::Approved.as_db_str()
    } else {
        SupplierAdmissionApprovalStatus::Rejected.as_db_str()
    };

    let admission = sqlx::query_as::<_, SupplierAdmission>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_admissions SET 
            status = $1, approval_status = $2, 
            approver = $3, approved_at = NOW()
        WHERE id = $4 AND deleted_at IS NULL 
          AND tenant_id = $5::uuid
        RETURNING *
        "#
    ))
    .bind(status)
    .bind(approval_status)
    .bind(&claims.sub)
    .bind(admission_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "审核供应商准入成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ResourceNotFound(
            "供应商准入不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("审核供应商准入失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审核供应商准入失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-admissions/{id}/activate-supplier",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn activate_supplier(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SupplierAdmission> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::SupplierWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let admission_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的供应商准入ID".to_string(),
            ))
        }
    };

    let admission = sqlx::query_as::<_, SupplierAdmission>(
        only_own_schema_query!("scm", "UPDATE scm.supplier_admissions SET status = $1 WHERE id = $2 AND deleted_at IS NULL AND status = 'approved' AND tenant_id = $3::uuid RETURNING *"),
    )
    .bind(SupplierAdmissionStatus::Active.as_db_str())
    .bind(admission_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match admission {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "激活供应商成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "供应商准入状态不正确，无法激活".to_string(),
        )),
        Err(e) => {
            tracing::error!("激活供应商失败: {}", e);
            ApiResponse::from(TopemsError::Internal("激活供应商失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::supplier_admission::{
        AuditItem, AuditRequest, CreateSupplierAdmissionRequest, SupplierAdmissionQueryParams,
        UpdateSupplierAdmissionRequest,
    };

    #[test]
    fn supplier_admission_query_params_defaults_via_serde() {
        let q: SupplierAdmissionQueryParams =
            serde_json::from_str("{}").expect("deserialize empty");
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
        assert!(q.status.is_none());
        assert!(q.approval_status.is_none());
        assert!(q.supplier_category.is_none());
        assert!(q.start_date.is_none());
        assert!(q.end_date.is_none());
    }

    #[test]
    fn supplier_admission_query_params_roundtrip_preserves_fields() {
        let json = r#"{
            "page": 2,
            "page_size": 25,
            "status": "draft",
            "approval_status": "approved",
            "supplier_category": "raw",
            "start_date": "2026-01-01",
            "end_date": "2026-01-31"
        }"#;
        let q: SupplierAdmissionQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page, Some(2));
        assert_eq!(q.page_size, Some(25));
        assert_eq!(q.status.as_deref(), Some("draft"));
        assert_eq!(q.approval_status.as_deref(), Some("approved"));
        assert_eq!(q.supplier_category.as_deref(), Some("raw"));
        assert_eq!(q.start_date.as_deref(), Some("2026-01-01"));
        assert_eq!(q.end_date.as_deref(), Some("2026-01-31"));
    }

    #[test]
    fn supplier_admission_query_params_ignores_unknown_fields() {
        let json = r#"{"status": "active", "extra": "ignored"}"#;
        let q: SupplierAdmissionQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.status.as_deref(), Some("active"));
    }

    #[test]
    fn create_supplier_admission_request_serde_roundtrip_preserves_required_fields() {
        let req = CreateSupplierAdmissionRequest {
            admission_no: "ADM-001".to_string(),
            supplier_name: "Acme Corp".to_string(),
            short_name: Some("Acme".to_string()),
            contact_person: Some("Alice".to_string()),
            contact_phone: Some("13800000000".to_string()),
            contact_email: Some("alice@acme.com".to_string()),
            address: Some("123 Main St".to_string()),
            business_license: Some("BL-001".to_string()),
            tax_registration: Some("TAX-001".to_string()),
            organization_code: Some("ORG-001".to_string()),
            legal_representative: Some("Bob".to_string()),
            registered_capital: Some("1,000,000".to_string()),
            established_date: Some("2020-01-01".to_string()),
            business_scope: Some("Manufacturing".to_string()),
            supplier_category: Some("raw".to_string()),
            applicant: Some("Carol".to_string()),
            remarks: Some("test".to_string()),
        };
        let json = serde_json::to_string(&req).expect("serialize");
        let back: CreateSupplierAdmissionRequest =
            serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.admission_no, req.admission_no);
        assert_eq!(back.supplier_name, req.supplier_name);
        assert_eq!(back.short_name, req.short_name);
        assert_eq!(back.business_license, req.business_license);
        assert_eq!(back.remarks, req.remarks);
    }

    #[test]
    fn update_supplier_admission_request_defaults_all_none_via_serde() {
        let req: UpdateSupplierAdmissionRequest =
            serde_json::from_str("{}").expect("deserialize empty");
        assert!(req.supplier_name.is_none());
        assert!(req.status.is_none());
        assert!(req.risk_level.is_none());
        assert!(req.remarks.is_none());
    }

    #[test]
    fn update_supplier_admission_request_partial_population() {
        let json = r#"{"status": "approved", "risk_level": "high"}"#;
        let req: UpdateSupplierAdmissionRequest = serde_json::from_str(json).expect("deserialize");
        assert_eq!(req.status.as_deref(), Some("approved"));
        assert_eq!(req.risk_level.as_deref(), Some("high"));
        assert!(req.supplier_name.is_none());
    }

    #[test]
    fn audit_request_deserialize_preserves_items() {
        let json = r#"{
            "audit_items": [
                {"audit_item": "营业执照", "audit_result": "pass", "remarks": "有效"},
                {"audit_item": "税务登记", "audit_result": "fail"}
            ]
        }"#;
        let req: AuditRequest = serde_json::from_str(json).expect("deserialize");
        assert_eq!(req.audit_items.len(), 2);
        assert_eq!(req.audit_items[0].audit_item, "营业执照");
        assert_eq!(req.audit_items[0].audit_result, "pass");
        assert_eq!(req.audit_items[0].remarks.as_deref(), Some("有效"));
        assert_eq!(req.audit_items[1].audit_item, "税务登记");
        assert_eq!(req.audit_items[1].audit_result, "fail");
        assert!(req.audit_items[1].remarks.is_none());
    }

    #[test]
    fn audit_request_empty_items_list() {
        let json = r#"{"audit_items": []}"#;
        let req: AuditRequest = serde_json::from_str(json).expect("deserialize");
        assert!(req.audit_items.is_empty());
    }

    #[test]
    fn audit_item_with_optional_remarks_none() {
        let json = r#"{"audit_item": "证件", "audit_result": "pass"}"#;
        let item: AuditItem = serde_json::from_str(json).expect("deserialize");
        assert_eq!(item.audit_item, "证件");
        assert_eq!(item.audit_result, "pass");
        assert!(item.remarks.is_none());
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}
