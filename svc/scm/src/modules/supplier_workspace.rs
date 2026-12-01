//! 供应商工作台（T100）。
//!
//! 360 画像只说"有 5 张在途单、2 单退货没闭环"，可真要处理时还得自己去列表页翻：
//! 哪 5 张、哪天该到、谁卡着；哪 2 单没闭环、卡在发货还是收货。
//!
//! 这里把四块明细摊开，按"过期/逾期优先"排序，点开画像就能直接看到具体是哪几笔。

use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

use uuid::Uuid;

use super::supplier_profile::resolve_supplier;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

const LINE_LIMIT: i32 = 20;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/{id}/workspace", get(workspace))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub status: Option<String>,
    pub inflight_orders: Vec<OrderLine>,
    pub open_returns: Vec<ReturnLine>,
    pub certificates: Vec<CertLine>,
    pub claims: Vec<ClaimLine>,
    /// T103：资质催办（在催的）——画像说"催不动"时，这里是具体哪几条
    pub cert_requests: Vec<CertRequestLine>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderLine {
    pub po_id: Option<String>,
    pub po_no: Option<String>,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub total_amount: f64,
    pub status: Option<String>,
    /// 正数=已逾期天数，负数=还有几天，空=没定交期
    pub days_left: Option<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnLine {
    pub return_order_id: Option<String>,
    pub return_number: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub return_quantity: f64,
    pub reason: Option<String>,
    pub status: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertLine {
    pub certificate_id: Option<String>,
    pub cert_name: Option<String>,
    pub cert_no: Option<String>,
    pub valid_to: Option<String>,
    pub days_left: Option<i32>,
    pub status: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertRequestLine {
    pub request_id: String,
    pub cert_type: String,
    pub cert_name: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    /// 正数=已超期天数，负数=还有几天
    pub days_left: Option<i64>,
    pub overdue_days: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimLine {
    pub followup_number: Option<String>,
    pub return_order_id: Option<String>,
    pub return_number: Option<String>,
    pub followup_type: Option<String>,
    pub amount: f64,
    pub status: Option<String>,
    pub created_at: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/workspace",
    params(("id" = String, Path, description = "供应商 ID 或业务编号")),
    responses(
        (status = 200, description = "供应商工作台（在途单、退货、扣款等待办明细）"),
        (status = 404, description = "供应商不存在"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-profile"
)]
pub async fn workspace(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Workspace> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_workspace 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    let base = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_no, name, status
        FROM scm.suppliers
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "SCM 里没有这家供应商的业务档案，先在供应商准入里建档或等主数据同步后再看".into(),
            ));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
    };

    let order_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id AS po_id,
               po_no,
               to_char(order_date, 'YYYY-MM-DD') AS order_date,
               to_char(expected_date, 'YYYY-MM-DD') AS expected_date,
               COALESCE(total_amount, 0)::float8 AS total_amount,
               status,
               CASE WHEN expected_date IS NULL THEN NULL
                    ELSE (expected_date::date - CURRENT_DATE) END AS days_left
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('draft', 'pending', 'approved', 'confirmed')
        ORDER BY expected_date NULLS LAST, created_at DESC
        LIMIT $2
        "#
    ))
    .bind(supplier)
    .bind(LINE_LIMIT)
    .fetch_all(&mut *scope)
    .await;

    let inflight_orders = match order_rows {
        Ok(rows) => rows
            .iter()
            .map(|r| OrderLine {
                po_id: r
                    .try_get::<Option<Uuid>, _>("po_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                po_no: r.try_get("po_no").ok(),
                order_date: r.try_get("order_date").ok(),
                expected_date: r.try_get("expected_date").ok(),
                total_amount: r.try_get::<f64, _>("total_amount").unwrap_or(0.0),
                status: r.try_get("status").ok(),
                days_left: r.try_get::<Option<i32>, _>("days_left").ok().flatten(),
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("load inflight orders", e)),
    };

    let return_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id AS return_order_id, return_number, material_code, material_name,
               COALESCE(return_quantity, 0)::float8 AS return_quantity,
               reason, status,
               to_char(created_at, 'YYYY-MM-DD') AS created_at
        FROM scm.incoming_return_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND COALESCE(status, '') NOT IN ('completed', 'cancelled', 'closed')
          AND created_at >= now() - interval '180 days'
        ORDER BY created_at DESC
        LIMIT $2
        "#
    ))
    .bind(supplier)
    .bind(LINE_LIMIT)
    .fetch_all(&mut *scope)
    .await;

    let open_returns = match return_rows {
        Ok(rows) => rows
            .iter()
            .map(|r| ReturnLine {
                return_order_id: r
                    .try_get::<Option<Uuid>, _>("return_order_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                return_number: r.try_get("return_number").ok(),
                material_code: r.try_get("material_code").ok(),
                material_name: r.try_get("material_name").ok(),
                return_quantity: r.try_get::<f64, _>("return_quantity").unwrap_or(0.0),
                reason: r.try_get("reason").ok(),
                status: r.try_get("status").ok(),
                created_at: r.try_get("created_at").ok(),
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("load open returns", e)),
    };

    // renewed 是续证归档的旧证，不列，避免"续过了还是过期"
    let cert_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id AS certificate_id, cert_name, cert_no,
               to_char(valid_to, 'YYYY-MM-DD') AS valid_to,
               (valid_to - CURRENT_DATE) AS days_left,
               status
        FROM scm.supplier_certificates
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND COALESCE(status, '') <> 'renewed'
        ORDER BY valid_to ASC
        LIMIT $2
        "#
    ))
    .bind(supplier)
    .bind(LINE_LIMIT)
    .fetch_all(&mut *scope)
    .await;

    let certificates = match cert_rows {
        Ok(rows) => rows
            .iter()
            .map(|r| CertLine {
                certificate_id: r
                    .try_get::<Option<Uuid>, _>("certificate_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                cert_name: r.try_get("cert_name").ok(),
                cert_no: r.try_get("cert_no").ok(),
                valid_to: r.try_get("valid_to").ok(),
                days_left: r.try_get::<Option<i32>, _>("days_left").ok().flatten(),
                status: r.try_get("status").ok(),
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("load certificates", e)),
    };

    let claim_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT f.followup_number, f.return_number, f.return_order_id, f.followup_type,
               COALESCE(f.amount, 0)::float8 AS amount,
               f.status,
               to_char(f.created_at, 'YYYY-MM-DD') AS created_at
        FROM scm.incoming_return_followups f
        JOIN scm.incoming_return_orders o ON o.id = f.return_order_id
        WHERE o.supplier_id = $1::uuid AND f.deleted_at IS NULL AND o.deleted_at IS NULL
          AND COALESCE(f.status, '') NOT IN ('done', 'waived', 'closed', 'completed')
        ORDER BY f.created_at DESC
        LIMIT $2
        "#
    ))
    .bind(supplier)
    .bind(LINE_LIMIT)
    .fetch_all(&mut *scope)
    .await;

    let claims = match claim_rows {
        Ok(rows) => rows
            .iter()
            .map(|r| ClaimLine {
                followup_number: r.try_get("followup_number").ok(),
                return_order_id: r
                    .try_get::<Option<Uuid>, _>("return_order_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                return_number: r.try_get("return_number").ok(),
                followup_type: r.try_get("followup_type").ok(),
                amount: r.try_get::<f64, _>("amount").unwrap_or(0.0),
                status: r.try_get("status").ok(),
                created_at: r.try_get("created_at").ok(),
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("load claims", e)),
    };

    let cert_requests = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS request_id, cert_type, cert_name, owner,
               to_char(due_date, 'YYYY-MM-DD') AS due_date,
               CASE WHEN due_date IS NOT NULL THEN (due_date - CURRENT_DATE)::bigint ELSE NULL END AS days_left,
               CASE WHEN due_date IS NOT NULL THEN GREATEST(CURRENT_DATE - due_date, 0) ELSE 0 END::bigint AS overdue_days
        FROM scm.supplier_certificate_requests
        WHERE supplier_id = $1::uuid AND status = 'open' AND deleted_at IS NULL
        ORDER BY due_date NULLS LAST
        LIMIT 20
        "#
    ))
    .bind(supplier)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| CertRequestLine {
                request_id: r.try_get("request_id").unwrap_or_default(),
                cert_type: r
                    .try_get("cert_type")
                    .unwrap_or_else(|_| "business_license".to_string()),
                cert_name: r.try_get("cert_name").unwrap_or_default(),
                owner: r.try_get("owner").ok(),
                due_date: r.try_get("due_date").ok(),
                days_left: r.try_get("days_left").ok(),
                overdue_days: r.try_get("overdue_days").unwrap_or(0),
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("load cert requests", e)),
    };

    ApiResponse::success(
        Workspace {
            supplier_id: supplier.to_string(),
            supplier_no: base.try_get("supplier_no").ok(),
            supplier_name: base.try_get("name").ok(),
            status: base.try_get("status").ok(),
            inflight_orders,
            open_returns,
            certificates,
            claims,
            cert_requests,
        },
        "ok",
    )
}
