//! PM 分析聚合 API
//! 提供项目创建趋势等聚合查询
//! 路径前缀: /pm/analytics

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use topems_shared_db::scope::Db;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use topems_shared_auth::middleware::tenant::RlsTxnCell;

// ===== 数据类型 =====

#[derive(Debug, Serialize, Deserialize)]
pub struct ProjectTrendItem {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProjectStatusItem {
    pub status: String,
    pub count: i64,
    pub percentage: f64,
}

// ===== API 处理函数 =====

/// 获取项目创建趋势（最近7天）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/analytics/project-trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
pub async fn get_project_trend(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<Vec<ProjectTrendItem>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    tracing::info!("获取PM项目创建趋势数据");

    let rows: Vec<(Option<String>, Option<i64>)> = match sqlx::query_as(
        "SELECT 
            dates.date::text as date,
            COALESCE(p.count, 0) as count
         FROM (
             SELECT generate_series(CURRENT_DATE - INTERVAL '6 days', CURRENT_DATE, '1 day')::date as date
         ) dates
         LEFT JOIN (
             SELECT DATE(created_at) as date, COUNT(*) as count
             FROM pm.projects
             WHERE deleted_at IS NULL AND created_at >= CURRENT_DATE - INTERVAL '6 days'
             GROUP BY DATE(created_at)
         ) p ON dates.date = p.date
         ORDER BY dates.date"
    )
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询项目创建趋势失败: {}", e);
            return ApiResponse::server_error("获取项目创建趋势失败");
        }
    };

    let items: Vec<ProjectTrendItem> = rows
        .into_iter()
        .map(|(date, count)| ProjectTrendItem {
            date: date.unwrap_or_default(),
            count: count.unwrap_or(0),
        })
        .collect();

    ApiResponse::success(items, "获取成功")
}

/// 获取项目状态分布
#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/analytics/project-status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_project_status(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ProjectStatusItem>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    tracing::info!("获取PM项目状态分布");

    // C 类：项目状态统计只服务租户内用户，缺租户即 400。
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(tenant_scope) => tenant_scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    let total_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM pm.projects WHERE deleted_at IS NULL AND tenant_id = $1::uuid",
    )
    .bind_tenant_scope(&tenant_scope)
    .fetch_one(&mut scope)
    .await;
    // 看板统计失败必须失败关闭：按 0 会显示「零项目」这种不存在的结论。
    let total: i64 = match total_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计项目总数失败");
            return ApiResponse::server_error("统计项目总数失败");
        }
    };

    let rows_row = sqlx::query_as::<_, (Option<String>, Option<i64>)>(
        "SELECT status, COUNT(*) as count
         FROM pm.projects
         WHERE deleted_at IS NULL AND tenant_id = $1::uuid
         GROUP BY status
         ORDER BY count DESC",
    )
    .bind_tenant_scope(&tenant_scope)
    .fetch_all(&mut scope)
    .await;
    let rows: Vec<(Option<String>, Option<i64>)> = match rows_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "查询项目状态分布失败");
            return ApiResponse::server_error("查询项目状态分布失败");
        }
    };

    let items: Vec<ProjectStatusItem> = rows
        .into_iter()
        .map(|(status, count)| {
            let cnt = count.unwrap_or(0);
            let percentage = if total > 0 {
                (cnt as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            ProjectStatusItem {
                status: status.unwrap_or_else(|| "未知".to_string()),
                count: cnt,
                percentage,
            }
        })
        .collect();

    ApiResponse::success(items, "获取成功")
}

// ===== 路由注册 =====

pub fn create_routes(db: Db) -> Router {
    Router::new()
        .route("/analytics/project-trend", get(get_project_trend))
        .route("/analytics/project-status", get(get_project_status))
        .with_state(db)
}
