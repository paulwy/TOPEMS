//! SCM 询价单受邀供应商（`scm.purchase_inquiry_suppliers`）。
//!
//! 询价 → 报价 → 比价链路里缺的一环：询价单没有「把询价发给哪些供应商」的载体，
//! 报价单只能手工挑供应商，无法约束「只有受邀方才能报价」，列表也统计不出
//! 「邀请几家 / 几家已报价」。
//!
//! 状态：invited（已邀请）→ quoted（已有报价单，读时由 `scm.supplier_quotes` 推导）
//! / declined（已谢绝，本期保留字段，暂不外露写接口）。
//! 草稿可自由增删；T67 起已发布（active）的询价单允许**追加**受邀供应商——
//! 报价家数不足最低要求时，只有能补邀才谈得上补齐；删除仍只在草稿阶段开放。

use axum::{
    extract::{Extension, Path, State},
    routing::{delete, get},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/inquiries/{id}/suppliers",
            get(list_inquiry_suppliers).post(invite_inquiry_suppliers),
        )
        .route(
            "/inquiries/{id}/suppliers/{link_id}",
            delete(remove_inquiry_supplier),
        )
}

#[derive(Debug, Clone, FromRow)]
struct InvitedSupplierRow {
    id: Uuid,
    supplier_id: Uuid,
    supplier_name: String,
    supplier_code: Option<String>,
    status: String,
    remarks: Option<String>,
    invited_at: DateTime<Utc>,
    /// 该供应商在此询价下最早一张报价单的 id（没有报价为 NULL）
    quote_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct InviteInquirySuppliersRequest {
    #[serde(alias = "supplierIds", alias = "suppliers")]
    pub supplier_ids: Vec<Uuid>,
    pub remarks: Option<String>,
}

fn invited_json(row: &InvitedSupplierRow) -> serde_json::Value {
    // 有效状态：库里记 invited，但只要已存在报价单，对外即 quoted；
    // 但 declined（未中标退出 / 主动谢绝）是终态，不能被报价单存在性盖掉。
    let effective_status = if row.status == "declined" {
        "declined"
    } else if row.quote_id.is_some() {
        "quoted"
    } else {
        row.status.as_str()
    };
    json!({
        "id": row.id,
        "supplierId": row.supplier_id,
        "supplier_id": row.supplier_id,
        "supplierName": row.supplier_name,
        "supplier_name": row.supplier_name,
        "supplierCode": row.supplier_code,
        "supplier_code": row.supplier_code,
        "status": effective_status,
        "quoted": row.quote_id.is_some() && effective_status != "declined",
        "quoteId": row.quote_id,
        "quote_id": row.quote_id,
        "remarks": row.remarks,
        "invitedAt": row.invited_at,
        "invited_at": row.invited_at,
    })
}

/// 读取询价单状态；不存在或不属于当前租户直接报 404。
async fn inquiry_status(
    scope: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<String, TopemsError> {
    let status: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_inquiries \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| TopemsError::internal("查询询价单状态失败", e))?;

    status.ok_or_else(|| TopemsError::ResourceNotFound("询价单不存在".to_string()))
}

/// 统计某张询价单当前有效的受邀供应商数量（发布前校验共用）。
pub async fn count_invited_suppliers(
    scope: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_inquiry_suppliers \
         WHERE inquiry_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_one(&mut *scope)
    .await
}

/// 批量统计多张询价单的受邀供应商数（列表页避免 N+1）。
pub async fn counts_by_inquiry(
    scope: &mut ScopedTxn<'_>,
    inquiry_ids: &[Uuid],
    tenant_id: Uuid,
) -> Result<Vec<(Uuid, i64)>, sqlx::Error> {
    sqlx::query_as::<_, (Uuid, i64)>(only_own_schema_query!(
        "scm",
        "SELECT inquiry_id, COUNT(*) FROM scm.purchase_inquiry_suppliers \
         WHERE inquiry_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL \
         GROUP BY inquiry_id"
    ))
    .bind(inquiry_ids)
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/inquiries/{id}/suppliers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn list_inquiry_suppliers(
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
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价受邀供应商作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = inquiry_status(&mut scope, id, tenant_bind).await {
        return ApiResponse::from(e);
    }

    let rows = sqlx::query_as::<_, InvitedSupplierRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               s.supplier_id,
               s.supplier_name,
               s.supplier_code,
               s.status,
               s.remarks,
               s.invited_at,
               (SELECT q.id FROM scm.supplier_quotes q
                 WHERE q.inquiry_id = s.inquiry_id
                   AND q.supplier_id = s.supplier_id
                   AND q.deleted_at IS NULL
                   AND q.tenant_id = $2::uuid
                 ORDER BY q.created_at ASC
                 LIMIT 1) AS quote_id
        FROM scm.purchase_inquiry_suppliers s
        WHERE s.inquiry_id = $1
          AND s.tenant_id = $2::uuid
          AND s.deleted_at IS NULL
        ORDER BY s.invited_at ASC
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询受邀供应商失败", e)),
    };

    let items: Vec<serde_json::Value> = rows.iter().map(invited_json).collect();
    let quoted = rows.iter().filter(|r| r.quote_id.is_some()).count();

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        json!({
            "items": items,
            "total": items.len(),
            "invitedCount": items.len(),
            "quotedCount": quoted,
        }),
        "获取受邀供应商成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = InviteInquirySuppliersRequest,
    path = "/inquiries/{id}/suppliers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn invite_inquiry_suppliers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<InviteInquirySuppliersRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut supplier_ids: Vec<Uuid> = Vec::new();
    for sid in req.supplier_ids {
        if !supplier_ids.contains(&sid) {
            supplier_ids.push(sid);
        }
    }
    if supplier_ids.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请至少选择一家供应商".to_string(),
        ));
    }

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价受邀供应商作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let status = match inquiry_status(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if status != "draft" && status != "active" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有草稿或已发布的询价单可以追加受邀供应商".to_string(),
        ));
    }

    // 只接受本租户、未删除的供应商；顺带拿名称快照
    let suppliers = sqlx::query_as::<_, (Uuid, String, Option<String>)>(only_own_schema_query!(
        "scm",
        "SELECT id, name, code FROM scm.suppliers \
         WHERE id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(&supplier_ids)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    let suppliers = match suppliers {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询供应商失败", e)),
    };
    if suppliers.len() != supplier_ids.len() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "部分供应商不存在或不属于当前租户".to_string(),
        ));
    }

    let now = Utc::now();
    for (sid, name, code) in &suppliers {
        let inserted = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_inquiry_suppliers \
             (id, tenant_id, inquiry_id, supplier_id, supplier_name, supplier_code, status, remarks, invited_at, created_at, updated_at) \
             VALUES (gen_random_uuid(), $1::uuid, $2, $3, $4, $5, 'invited', $6, $7, $7, $7) \
             ON CONFLICT DO NOTHING"
        ))
        .bind(tenant_bind)
        .bind(id)
        .bind(sid)
        .bind(name)
        .bind(code)
        .bind(&req.remarks)
        .bind(now)
        .execute(&mut scope)
        .await;

        if let Err(e) = inserted {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("写入受邀供应商失败", e));
        }
    }

    let total = count_invited_suppliers(&mut scope, id, tenant_bind)
        .await
        .unwrap_or(0);

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        json!({"inquiryId": id, "invitedCount": total}),
        "已添加受邀供应商",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inquiries/{id}/suppliers/{link_id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Invitation not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn remove_inquiry_supplier(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, link_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价受邀供应商作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let status = match inquiry_status(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if status != "draft" && status != "active" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有草稿或已发布的询价单可以撤销受邀供应商".to_string(),
        ));
    }

    // T67：已发布后只允许撤销「还没报价」的邀请，已提交报价的不能撤
    if status == "active" {
        let quoted = match sqlx::query_scalar::<_, bool>(only_own_schema_query!(
            "scm",
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM scm.purchase_inquiry_suppliers s
                JOIN scm.supplier_quotes q
                  ON q.inquiry_id = s.inquiry_id AND q.supplier_id = s.supplier_id
                 AND q.deleted_at IS NULL AND q.status = 'submitted'
                WHERE s.id = $1 AND s.inquiry_id = $2 AND s.tenant_id = $3::uuid
                  AND s.deleted_at IS NULL
            )
            "#
        ))
        .bind(link_id)
        .bind(id)
        .bind(tenant_bind)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "报价状态校验失败，拒绝撤销邀请");
                return ApiResponse::from(TopemsError::internal(
                    "报价状态校验失败，拒绝撤销邀请",
                    e,
                ));
            }
        };

        if quoted {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该供应商已提交报价，不能撤销邀请".to_string(),
            ));
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(link_id)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            let total = count_invited_suppliers(&mut scope, id, tenant_bind)
                .await
                .unwrap_or(0);
            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(
                json!({"inquiryId": id, "invitedCount": total}),
                "已撤销邀请",
            )
        }
        Ok(_) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::ResourceNotFound("受邀记录不存在".to_string()))
        }
        Err(e) => ApiResponse::from(TopemsError::internal("撤销受邀供应商失败", e)),
    }
}
