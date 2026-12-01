//! SCM 分析聚合 API
//! 提供采购趋势、状态分布、供应商排名等聚合查询
//! 路径前缀: /scm/analytics

use axum::{
    extract::{Extension, State},
    http::HeaderMap,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};

use crate::modules::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

// ===== 数据类型 =====

#[derive(Debug, Serialize, Deserialize)]
pub struct PurchaseTrendItem {
    pub date: String,
    pub count: i64,
    pub amount: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PurchaseStatusItem {
    pub status: String,
    pub count: i64,
    pub percentage: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SupplierRankingItem {
    pub supplier_id: String,
    pub supplier_name: String,
    pub order_count: i64,
    pub total_amount: f64,
}

// ===== API 处理函数 =====

/// 获取采购趋势（最近7天）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:analytics:read"])),
    path = "/analytics/purchase-trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/analytics"
)]
pub async fn get_purchase_trend(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<PurchaseTrendItem>> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:analytics:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    tracing::info!("获取SCM采购趋势数据");
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    // B-2 之后 scm 全表 fail-closed：裸池读会 0 行，必须走带租户 GUC 的读作用域。
    // M-1：复用 tenant_middleware 注入的请求事务，禁止再自开事务。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("请求事务缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 采购趋势读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let rows: Vec<(Option<String>, Option<i64>, Option<f64>)> = match sqlx::query_as(
        "SELECT 
            dates.date::text as date,
            COALESCE(po.count, 0) as count,
            COALESCE(po.amount, 0) as amount
         FROM (
             SELECT generate_series(CURRENT_DATE - INTERVAL '6 days', CURRENT_DATE, '1 day')::date as date
         ) dates
         LEFT JOIN (
             SELECT DATE(created_at) as date, COUNT(*) as count, COALESCE(SUM(total_amount)::float8, 0) as amount
             FROM scm.purchase_orders
             WHERE deleted_at IS NULL AND created_at >= CURRENT_DATE - INTERVAL '6 days'
               AND tenant_id = $1::uuid
             GROUP BY DATE(created_at)
         ) po ON dates.date = po.date
         ORDER BY dates.date",
    )
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交 SCM 采购趋势读作用域失败: {}", e);
            }
            rows
        }
        Err(e) => {
            tracing::error!("获取SCM采购趋势失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "获取SCM采购趋势失败".to_string(),
            ));
        }
    };

    let items: Vec<PurchaseTrendItem> = rows
        .into_iter()
        .map(|(date, count, amount)| PurchaseTrendItem {
            date: date.unwrap_or_default(),
            count: count.unwrap_or(0),
            amount: amount.unwrap_or(0.0),
        })
        .collect();

    ApiResponse::success(items, "获取成功")
}

/// 获取采购状态分布
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:analytics:read"])),
    path = "/analytics/purchase-status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_purchase_status(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<PurchaseStatusItem>> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:analytics:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    tracing::info!("获取SCM采购状态分布");
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("请求事务缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 采购状态读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar("SELECT COUNT(*) FROM scm.purchase_orders WHERE deleted_at IS NULL AND tenant_id = $1::uuid")
            .bind(tenant_bind)
            .fetch_one(&mut scope)
            .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("获取SCM采购订单总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "获取SCM采购状态分布失败".to_string(),
            ));
        }
    };

    let rows: Vec<(Option<String>, Option<i64>)> = match sqlx::query_as(
        "SELECT status, COUNT(*) as count
         FROM scm.purchase_orders
         WHERE deleted_at IS NULL
           AND tenant_id = $1::uuid
         GROUP BY status
         ORDER BY count DESC",
    )
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交 SCM 采购状态读作用域失败: {}", e);
            }
            rows
        }
        Err(e) => {
            tracing::error!("获取SCM采购状态分布失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取SCM采购状态分布失败".to_string()));
        }
    };

    let items: Vec<PurchaseStatusItem> = rows
        .into_iter()
        .map(|(status, count)| {
            let cnt = count.unwrap_or(0);
            let percentage = if total > 0 {
                (cnt as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            PurchaseStatusItem {
                status: status.unwrap_or_else(|| "未知".to_string()),
                count: cnt,
                percentage,
            }
        })
        .collect();

    ApiResponse::success(items, "获取成功")
}

/// 获取供应商采购排名
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:analytics:read"])),
    path = "/analytics/supplier-ranking",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/analytics"
)]
pub async fn get_supplier_ranking(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<Vec<SupplierRankingItem>> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:analytics:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    tracing::info!("获取SCM供应商采购排名");
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("请求事务缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 供应商排名读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let locale = Locale::from_headers(&headers).as_sql();
    let rows: Vec<(Option<String>, Option<String>, Option<i64>, Option<f64>)> = match sqlx::query_as(
        "SELECT po.supplier_id::text as supplier_id,
                CASE WHEN $1 = 'en' THEN COALESCE(s.name_en, s.name) ELSE s.name END as supplier_name,
                COUNT(*) as order_count, COALESCE(SUM(po.total_amount)::float8, 0) as total_amount
         FROM scm.purchase_orders po
         LEFT JOIN scm.suppliers s ON po.supplier_id = s.id
         WHERE po.deleted_at IS NULL AND po.supplier_id IS NOT NULL
           AND po.tenant_id = $2::uuid
           AND s.tenant_id = $2::uuid
         GROUP BY po.supplier_id, s.name, s.name_en
         ORDER BY total_amount DESC
         LIMIT 10",
    )
    .bind(locale)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交 SCM 供应商排名读作用域失败: {}", e);
            }
            rows
        }
        Err(e) => {
            tracing::error!("获取SCM供应商采购排名失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "获取SCM供应商采购排名失败".to_string(),
            ));
        }
    };

    let items: Vec<SupplierRankingItem> = rows
        .into_iter()
        .map(
            |(supplier_id, supplier_name, order_count, total_amount)| SupplierRankingItem {
                supplier_id: supplier_id.unwrap_or_default(),
                supplier_name: supplier_name.unwrap_or_else(|| "未知供应商".to_string()),
                order_count: order_count.unwrap_or(0),
                total_amount: total_amount.unwrap_or(0.0),
            },
        )
        .collect();

    ApiResponse::success(items, "获取成功")
}

// ===== 路由注册 =====

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/analytics/purchase-trend", get(get_purchase_trend))
        .route("/analytics/purchase-status", get(get_purchase_status))
        .route("/analytics/supplier-ranking", get(get_supplier_ranking))
}
