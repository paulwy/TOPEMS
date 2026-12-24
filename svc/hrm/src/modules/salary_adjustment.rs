use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::salary_adjustment_status::SalaryAdjustmentStatus;
use super::ApiState;
use crate::shared::db_error::classify_write_violation;

/// 审批人解析：优先请求体显式 UUID，其次当前登录用户；都拿不到返回 400
fn resolve_approver(body_approver: Option<Uuid>, claims: &Claims) -> Result<Uuid, &'static str> {
    if let Some(id) = body_approver.filter(|id| !id.is_nil()) {
        return Ok(id);
    }
    Uuid::parse_str(&claims.sub)
        .map_err(|_| "无法确定审批人：请求体 approver_id 缺省且当前登录用户不是有效 UUID")
}

/// 响应兜底：未知历史值回落枚举默认态
fn normalize_sa(mut v: SalaryAdjustment) -> SalaryAdjustment {
    v.status = SalaryAdjustmentStatus::normalize(&v.status).to_string();
    v
}
use crate::models::{
    ApproveSalaryAdjustmentRequest, CreateSalaryAdjustmentRequest, RejectSalaryAdjustmentRequest,
    SalaryAdjustment, UpdateSalaryAdjustmentRequest,
};
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SalaryAdjustmentPaginationParams {
    pub page: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub employee_id: Option<Uuid>,
    pub status: Option<String>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/salary-adjustments",
            get(list_salary_adjustments).post(create_salary_adjustment),
        )
        .route(
            "/salary-adjustments/{id}",
            get(get_salary_adjustment).put(update_salary_adjustment),
        )
        .route(
            "/salary-adjustments/{id}/approve",
            put(approve_salary_adjustment),
        )
        .route(
            "/salary-adjustments/{id}/reject",
            put(reject_salary_adjustment),
        )
}

#[utoipa::path(
    get,
    path = "/salary-adjustments",
    tag = "salary_adjustment",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页大小"),
        ("employee_id" = Option<Uuid>, Query, description = "员工ID"),
        ("status" = Option<String>, Query, description = "状态")
    ),
    responses(
        (status = 200, description = "获取薪资调整列表成功", body = serde_json::Value),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn list_salary_adjustments(
    State(_state): State<ApiState>,
    Query(params): Query<SalaryAdjustmentPaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let status_filter = match SalaryAdjustmentStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的薪资调整状态筛选值"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            sa.id,
            sa.tenant_id,
            sa.employee_id,
            e.name as employee_name,
            d.name as department,
            sa.adjustment_type,
            sa.previous_salary AS old_salary,
            sa.new_salary,
            sa.adjustment_amount,
            sa.reason,
            sa.effective_date::timestamptz AS effective_date,
            sa.status,
            sa.approver_id,
            sa.approval_date::timestamptz AS approved_at,
            sa.rejection_reason,
            sa.created_at,
            sa.updated_at
        FROM hrm.salary_adjustments sa
        LEFT JOIN hrm.employees e ON sa.employee_id = e.id
        LEFT JOIN hrm.departments d ON e.department_id = d.id
        WHERE sa.deleted_at IS NULL
          AND ($1::uuid IS NULL OR sa.employee_id = $1)
          AND ($2::text IS NULL OR sa.status = $2)
        ORDER BY sa.created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(params.employee_id)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*) FROM hrm.salary_adjustments sa
                WHERE sa.deleted_at IS NULL
                  AND ($1::uuid IS NULL OR sa.employee_id = $1)
                  AND ($2::text IS NULL OR sa.status = $2)
                "#
            ))
            .bind(params.employee_id)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_sa).collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取薪资调整列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取薪资调整列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取薪资调整列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    path = "/salary-adjustments/{id}",
    tag = "salary_adjustment",
    params(
        ("id" = Uuid, Path, description = "薪资调整ID")
    ),
    responses(
        (status = 200, description = "获取薪资调整成功", body = SalaryAdjustment),
        (status = 404, description = "薪资调整不存在"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn get_salary_adjustment(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Option<SalaryAdjustment>> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            sa.id,
            sa.tenant_id,
            sa.employee_id,
            e.name as employee_name,
            d.name as department,
            sa.adjustment_type,
            sa.previous_salary AS old_salary,
            sa.new_salary,
            sa.adjustment_amount,
            sa.reason,
            sa.effective_date::timestamptz AS effective_date,
            sa.status,
            sa.approver_id,
            sa.approval_date::timestamptz AS approved_at,
            sa.rejection_reason,
            sa.created_at,
            sa.updated_at
        FROM hrm.salary_adjustments sa
        LEFT JOIN hrm.employees e ON sa.employee_id = e.id
        LEFT JOIN hrm.departments d ON e.department_id = d.id
        WHERE sa.id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(sa) => ApiResponse::success(sa.map(normalize_sa), "获取薪资调整成功"),
        Err(e) => {
            tracing::error!("获取薪资调整失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取薪资调整失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    path = "/salary-adjustments",
    tag = "salary_adjustment",
    request_body = CreateSalaryAdjustmentRequest,
    responses(
        (status = 200, description = "薪资调整创建成功", body = SalaryAdjustment),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn create_salary_adjustment(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSalaryAdjustmentRequest>,
) -> ApiResponse<SalaryAdjustment> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let adjustment_amount = match (&req.old_salary, &req.new_salary) {
        (Some(old), Some(new)) => Some(new.clone() - old.clone()),
        _ => None,
    };

    // 先确认员工存在：tenant_id 子查询在员工不存在时取到 NULL，会撞非空约束变成 500
    let employee_tenant = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
        "hrm",
        "SELECT tenant_id FROM hrm.employees WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(req.employee_id)
    .fetch_optional(&mut **txn)
    .await;
    match employee_tenant {
        Ok(None) | Ok(Some(None)) => {
            return ApiResponse::<SalaryAdjustment>::not_found("员工不存在")
        }
        Ok(Some(Some(_))) => {}
        Err(e) => {
            tracing::error!("校验薪资调整员工失败: {}", e);
            return ApiResponse::<SalaryAdjustment>::server_error("校验员工失败");
        }
    }

    let id = Uuid::new_v4();

    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        INSERT INTO hrm.salary_adjustments (
            id, tenant_id, employee_id, adjustment_type,
            previous_salary, new_salary, adjustment_amount, reason, effective_date, status
        ) VALUES (
            $1,
            (SELECT tenant_id FROM hrm.employees WHERE id = $2),
            $2, $3, $4, $5, $6, $7, $8, $9
        )
        RETURNING id, tenant_id, employee_id, NULL as employee_name, NULL as department,
                  adjustment_type, previous_salary AS old_salary, new_salary, adjustment_amount,
                  reason, effective_date::timestamptz AS effective_date, status,
                  NULL as approver_id, NULL as approved_at,
                  NULL as rejection_reason, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(req.employee_id)
    .bind(req.adjustment_type)
    .bind(req.old_salary)
    .bind(req.new_salary)
    .bind(adjustment_amount)
    .bind(req.reason)
    .bind(req.effective_date)
    .bind(SalaryAdjustmentStatus::DEFAULT.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(sa) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(normalize_sa(sa), "创建薪资调整成功")
        }
        Err(e) => {
            tracing::error!("创建薪资调整失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("创建薪资调整失败".to_string()));
            ApiResponse::from(err)
        }
    }
}

#[utoipa::path(
    put,
    path = "/salary-adjustments/{id}",
    tag = "salary_adjustment",
    params(
        ("id" = Uuid, Path, description = "薪资调整ID")
    ),
    request_body = UpdateSalaryAdjustmentRequest,
    responses(
        (status = 200, description = "薪资调整更新成功", body = SalaryAdjustment),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "薪资调整不存在"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn update_salary_adjustment(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateSalaryAdjustmentRequest>,
) -> ApiResponse<Option<SalaryAdjustment>> {
    let status = match req.status.as_deref().map(str::trim) {
        None => None,
        Some("") => None,
        Some(v) => match SalaryAdjustmentStatus::from_db_str(v) {
            // 审批结论只能由 approve/reject 两个入口写，避免用 PUT 直接把单子改成
            // approved 而绕开审批人留痕。
            Some(SalaryAdjustmentStatus::Approved) | Some(SalaryAdjustmentStatus::Rejected) => {
                return ApiResponse::bad_request("审批结论请通过批准/驳回接口提交")
            }
            Some(s) => Some(s.as_db_str()),
            None => return ApiResponse::bad_request("非法的薪资调整状态"),
        },
    };
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let existing = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            sa.id,
            sa.tenant_id,
            sa.employee_id,
            NULL as employee_name,
            NULL as department,
            sa.adjustment_type,
            sa.previous_salary AS old_salary,
            sa.new_salary,
            sa.adjustment_amount,
            sa.reason,
            sa.effective_date::timestamptz AS effective_date,
            sa.status,
            sa.approver_id,
            sa.approval_date::timestamptz AS approved_at,
            sa.rejection_reason,
            sa.created_at,
            sa.updated_at
        FROM hrm.salary_adjustments sa WHERE sa.id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(sa)) => sa,
        Ok(None) => return ApiResponse::not_found("薪资调整不存在"),
        Err(e) => {
            tracing::error!("获取薪资调整失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取薪资调整失败".to_string()));
        }
    };

    let old_salary = req.old_salary.or(existing.old_salary);
    let new_salary = req.new_salary.or(existing.new_salary);
    let adjustment_amount = match (&old_salary, &new_salary) {
        (Some(old), Some(new)) => Some(new.clone() - old.clone()),
        _ => None,
    };

    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        UPDATE hrm.salary_adjustments
        SET
            adjustment_type = COALESCE($1, adjustment_type),
            previous_salary = COALESCE($2, previous_salary),
            new_salary = COALESCE($3, new_salary),
            adjustment_amount = COALESCE($4, adjustment_amount),
            reason = COALESCE($5, reason),
            effective_date = COALESCE($6, effective_date),
            status = COALESCE($7, status),
            updated_at = NOW()
        WHERE id = $8
        RETURNING id, tenant_id, employee_id, NULL as employee_name, NULL as department,
                  adjustment_type, previous_salary AS old_salary, new_salary, adjustment_amount,
                  reason, effective_date::timestamptz AS effective_date, status,
                  approver_id, approval_date::timestamptz AS approved_at,
                  rejection_reason, created_at, updated_at
        "#
    ))
    .bind(req.adjustment_type)
    .bind(old_salary)
    .bind(new_salary)
    .bind(adjustment_amount)
    .bind(req.reason)
    .bind(req.effective_date)
    .bind(status)
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(sa) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(sa.map(normalize_sa), "更新薪资调整成功")
        }
        Err(e) => {
            tracing::error!("更新薪资调整失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("更新薪资调整失败".to_string()));
            ApiResponse::from(err)
        }
    }
}

#[utoipa::path(
    put,
    security(("bearerAuth" = [])),
    path = "/salary-adjustments/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "salary_adjustment"
)]
pub async fn approve_salary_adjustment(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApproveSalaryAdjustmentRequest>,
) -> ApiResponse<Option<SalaryAdjustment>> {
    let approver = match resolve_approver(req.approver_id, &claims) {
        Ok(id) => id,
        Err(msg) => return ApiResponse::<Option<SalaryAdjustment>>::bad_request(msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        UPDATE hrm.salary_adjustments
        SET
            status = $3,
            approver_id = $1,
            approval_date = NOW(),
            updated_at = NOW()
        WHERE id = $2 AND status = $4
        RETURNING id, tenant_id, employee_id, NULL as employee_name, NULL as department,
                  adjustment_type, previous_salary AS old_salary, new_salary, adjustment_amount,
                  reason, effective_date::timestamptz AS effective_date, status,
                  approver_id, approval_date::timestamptz AS approved_at,
                  rejection_reason, created_at, updated_at
        "#
    ))
    .bind(approver)
    .bind(id)
    .bind(SalaryAdjustmentStatus::Approved.as_db_str())
    .bind(SalaryAdjustmentStatus::Pending.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(sa)) => {
            // 审批通过即生效：员工档案月薪与当前生效合同薪资同步，否则发薪取数
            // （load_payroll_sources 优先读 active 合同、回退员工档案）仍是旧值。
            if let Some(new_salary) = sa.new_salary.clone() {
                if let Err(e) = sqlx::query(only_own_schema_query!(
                    "hrm",
                    "UPDATE hrm.employees SET monthly_salary = $2, updated_at = NOW()
                     WHERE id = $1 AND deleted_at IS NULL"
                ))
                .bind(sa.employee_id)
                .bind(&new_salary)
                .execute(&mut **txn)
                .await
                {
                    tracing::error!("薪资调整生效-回写员工月薪失败: {}", e);
                    return ApiResponse::server_error("批准薪资调整失败：回写员工月薪异常");
                }
                if let Err(e) = sqlx::query(only_own_schema_query!(
                    "hrm",
                    r#"UPDATE hrm.contracts SET salary = $2, updated_at = NOW()
                       WHERE id = (
                           SELECT id FROM hrm.contracts
                           WHERE employee_id = $1 AND status = 'active' AND deleted_at IS NULL
                           ORDER BY start_date DESC LIMIT 1
                       )"#
                ))
                .bind(sa.employee_id)
                .bind(&new_salary)
                .execute(&mut **txn)
                .await
                {
                    tracing::error!("薪资调整生效-回写合同薪资失败: {}", e);
                    return ApiResponse::server_error("批准薪资调整失败：回写合同薪资异常");
                }
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(Some(normalize_sa(sa)), "批准薪资调整成功")
        }
        Ok(None) => ApiResponse::not_found("薪资调整不存在或已处理"),
        Err(e) => {
            tracing::error!("批准薪资调整失败: {}", e);
            ApiResponse::from(TopemsError::Internal("批准薪资调整失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("bearerAuth" = [])),
    path = "/salary-adjustments/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "salary_adjustment"
)]
pub async fn reject_salary_adjustment(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RejectSalaryAdjustmentRequest>,
) -> ApiResponse<Option<SalaryAdjustment>> {
    let approver = match resolve_approver(req.approver_id, &claims) {
        Ok(id) => id,
        Err(msg) => return ApiResponse::<Option<SalaryAdjustment>>::bad_request(msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, SalaryAdjustment>(only_own_schema_query!(
        "hrm",
        r#"
        UPDATE hrm.salary_adjustments
        SET
            status = $4,
            approver_id = $1,
            rejection_reason = $2,
            updated_at = NOW()
        WHERE id = $3 AND status = $5
        RETURNING id, tenant_id, employee_id, NULL as employee_name, NULL as department,
                  adjustment_type, previous_salary AS old_salary, new_salary, adjustment_amount,
                  reason, effective_date::timestamptz AS effective_date, status,
                  approver_id, approval_date::timestamptz AS approved_at,
                  rejection_reason, created_at, updated_at
        "#
    ))
    .bind(approver)
    .bind(req.reason)
    .bind(id)
    .bind(SalaryAdjustmentStatus::Rejected.as_db_str())
    .bind(SalaryAdjustmentStatus::Pending.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(sa)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(Some(normalize_sa(sa)), "拒绝薪资调整成功")
        }
        Ok(None) => ApiResponse::not_found("薪资调整不存在或已处理"),
        Err(e) => {
            tracing::error!("拒绝薪资调整失败: {}", e);
            ApiResponse::from(TopemsError::Internal("拒绝薪资调整失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims_with_sub(sub: &str) -> Claims {
        serde_json::from_value(serde_json::json!({
            "sub": sub,
            "username": "admin",
            "role": "admin",
            "roles": ["admin"],
            "is_superuser": true,
            "exp": 9999999999usize,
            "iat": 0usize
        }))
        .expect("claims")
    }

    #[test]
    fn test_approve_body_without_approver_id_is_accepted() {
        // 旧前端传 "current_user" 之类占位符会 422；缺省必须能反序列化
        let body: ApproveSalaryAdjustmentRequest = serde_json::from_str("{}").expect("deserialize");
        assert!(body.approver_id.is_none());
    }

    #[test]
    fn test_resolve_approver_prefers_body_and_falls_back_to_sub() {
        let body = Uuid::new_v4();
        let sub = "33333333-3333-3333-3333-333333333333";
        let claims = claims_with_sub(sub);
        assert_eq!(resolve_approver(Some(body), &claims).expect("ok"), body);
        assert_eq!(
            resolve_approver(None, &claims).expect("ok"),
            Uuid::parse_str(sub).expect("uuid")
        );
        assert_eq!(
            resolve_approver(Some(Uuid::nil()), &claims).expect("ok"),
            Uuid::parse_str(sub).expect("uuid")
        );
    }

    #[test]
    fn test_resolve_approver_rejects_non_uuid_sub() {
        let claims = claims_with_sub("current_user");
        assert!(resolve_approver(None, &claims).is_err());
    }

    #[test]
    fn test_create_routes_returns_router() {
        let _router = create_routes();
    }

    #[test]
    fn test_salary_adjustment_pagination_params_deserialize_all_none() {
        let json = r#"{}"#;
        let params: SalaryAdjustmentPaginationParams =
            serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.employee_id.is_none());
        assert!(params.status.is_none());
    }

    #[test]
    fn test_salary_adjustment_pagination_params_deserialize_all_some() {
        let emp = Uuid::new_v4();
        let json = format!(
            r#"{{"page":3,"page_size":25,"employee_id":"{}","status":"approved"}}"#,
            emp
        );
        let params: SalaryAdjustmentPaginationParams =
            serde_json::from_str(&json).expect("deserialize");
        assert_eq!(params.page, Some(3));
        assert_eq!(params.page_size, Some(25));
        assert_eq!(params.employee_id, Some(emp));
        assert_eq!(params.status.as_deref(), Some("approved"));
    }

    #[test]
    fn test_salary_adjustment_pagination_params_deserialize_partial() {
        let emp = Uuid::new_v4();
        let json = format!(r#"{{"employee_id":"{}"}}"#, emp);
        let params: SalaryAdjustmentPaginationParams =
            serde_json::from_str(&json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert_eq!(params.employee_id, Some(emp));
        assert!(params.status.is_none());
    }

    #[test]
    fn test_salary_adjustment_pagination_params_deserialize_status_only() {
        let json = r#"{"status":"pending"}"#;
        let params: SalaryAdjustmentPaginationParams =
            serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.employee_id.is_none());
        assert_eq!(params.status.as_deref(), Some("pending"));
    }
}
