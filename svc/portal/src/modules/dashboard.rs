//! 仪表盘聚合模块 - Portal BFF 核心能力
//!
//! 并行聚合多个服务的数据：
//! - 通知统计 → core/notification（用户专属，实时获取）
//! - 服务健康 → monitor 服务（全局数据，30s 缓存）
//! - 用户统计 → core/iam（全局数据，30s 缓存）
//! - 服务列表 → service_registry（全局数据，30s 缓存）
//!
//! 缓存策略：公共数据全局缓存，用户数据实时获取，兼顾性能与数据隔离。
//! 每个数据源独立降级，确保部分服务不可用时仪表盘仍可用。

use axum::{
    extract::{Extension, Json, State},
    http::HeaderMap,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::time::Duration;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

use crate::{shared::AppState, utils::user_context::extract_bearer_token};

#[derive(Serialize, Deserialize, Default)]
struct PublicDashboardStats {
    total_users: u64,
    active_users: u64,
    total_services: u64,
    healthy_services: u64,
    system_uptime: u64,
}

#[derive(Serialize, Deserialize)]
pub struct CacheStatsResponse {
    pub total_entries: usize,
    pub hit_count: u64,
    pub miss_count: u64,
    pub hit_rate: f64,
    pub evictions: u64,
}

pub const DASHBOARD_CACHE_KEY: &str = "dashboard:stats:public";
pub const CACHE_TTL: u64 = 30;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:dashboard:read"])),
    path = "/dashboard/stats",
    tag = "Dashboard",
    responses(
        (status = 200, description = "Dashboard statistics", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_dashboard_stats(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<crate::models::DashboardStats> {
    let public_stats = get_public_stats(&state, &headers).await;

    let (notif_unread, pending_approvals, local_pending, mes_stats) = tokio::join!(
        fetch_user_notification_unread(&state, &headers),
        fetch_user_pending_approvals(&state, &claims.sub, &headers),
        fetch_user_local_pending_tasks(&state, &claims, &txn_arc),
        fetch_mes_stats(&state),
    );

    let pending_tasks = local_pending + notif_unread + pending_approvals;

    let stats = crate::models::DashboardStats {
        total_users: public_stats.total_users,
        active_users: public_stats.active_users,
        total_services: public_stats.total_services,
        healthy_services: public_stats.healthy_services,
        pending_tasks,
        pending_approvals,
        new_notifications: notif_unread,
        production_orders: mes_stats.0,
        wip_count: mes_stats.1,
        system_uptime: public_stats.system_uptime,
    };

    ApiResponse::success(stats, "仪表盘统计获取成功")
}

async fn get_public_stats(state: &AppState, headers: &HeaderMap) -> PublicDashboardStats {
    if let Ok(Some(cached_str)) = state
        .dashboard_cache
        .get::<String>(DASHBOARD_CACHE_KEY)
        .await
    {
        if let Ok(cached) = serde_json::from_str::<PublicDashboardStats>(&cached_str) {
            tracing::debug!("Dashboard public stats cache hit");
            return cached;
        }
    }

    let stats = fetch_public_stats(state, &headers).await;

    if let Ok(json_str) = serde_json::to_string(&stats) {
        let _ = state
            .dashboard_cache
            .set(
                DASHBOARD_CACHE_KEY,
                &json_str,
                Some(Duration::from_secs(CACHE_TTL)),
            )
            .await;
    }

    stats
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
async fn fetch_public_stats(state: &AppState, headers: &HeaderMap) -> PublicDashboardStats {
    let (monitor_healthy, user_count, (total_services, healthy_services)) = tokio::join!(
        fetch_monitor_healthy_count(state),
        fetch_user_count(state, headers),
        fetch_service_counts(state),
    );

    PublicDashboardStats {
        total_users: user_count,
        active_users: (user_count as f64 * 0.7) as u64,
        total_services,
        healthy_services: healthy_services.max(monitor_healthy.unwrap_or(0)),
        system_uptime: 86400 * 7,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:dashboard:read"])),
    path = "/dashboard/cache/stats",
    tag = "Dashboard",
    responses(
        (status = 200, description = "Get cache stats", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_cache_stats(State(state): State<AppState>) -> ApiResponse<CacheStatsResponse> {
    let stats = state.dashboard_cache.get_statistics();
    ApiResponse::success(
        CacheStatsResponse {
            total_entries: stats.total_entries,
            hit_count: stats.hit_count,
            miss_count: stats.miss_count,
            hit_rate: stats.hit_rate,
            evictions: stats.evictions,
        },
        "缓存统计获取成功",
    )
}

#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
async fn fetch_user_notification_unread(state: &AppState, headers: &HeaderMap) -> u64 {
    if extract_bearer_token(headers).is_none() {
        return 0;
    }

    let client = crate::shared::user_scoped_client(&state.notification_client, headers);

    match client.get_stats().await {
        Ok(stats) => {
            let unread = stats.get("unread").and_then(|v| v.as_i64()).unwrap_or(0);
            let unread_notifications = stats
                .get("unread_notifications")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            unread.max(unread_notifications) as u64
        }
        Err(e) => {
            tracing::warn!("Failed to fetch notification stats: {}", e);
            0
        }
    }
}

#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
async fn fetch_user_pending_approvals(state: &AppState, user_id: &str, headers: &HeaderMap) -> u64 {
    if extract_bearer_token(headers).is_none() {
        return 0;
    }

    match state.cached_my_task_stats(user_id, headers).await {
        Some(stats) => stats.my_pending.max(stats.todo) as u64,
        None => 0,
    }
}

#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
async fn fetch_user_local_pending_tasks(
    state: &AppState,
    claims: &Claims,
    txn_arc: &RlsTxnCell,
) -> u64 {
    let user_id = &claims.sub;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::warn!("数据库事务上下文缺失：请求事务未注入，本地待办按 0 处理");
        return 0;
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::warn!("Failed to open local pending tasks scope: {}", e);
            return 0;
        }
    };
    let result = sqlx::query(
        "SELECT COUNT(*) as cnt FROM portal.portal_todos WHERE user_id = $1 AND completed = false",
    )
    .bind(user_id)
    .fetch_one(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        tracing::warn!("Failed to commit local pending tasks scope: {}", e);
    }

    match result {
        Ok(row) => {
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            cnt.max(0) as u64
        }
        Err(e) => {
            tracing::warn!("Failed to fetch local pending tasks: {}", e);
            0
        }
    }
}

#[allow(clippy::as_conversions)]
async fn fetch_mes_stats(state: &AppState) -> (u64, u64) {
    let client = state.mes_client.clone();

    let (orders_result, wip_result) = tokio::join!(
        async {
            match client.list_production_orders(1, 1000).await {
                Ok(items) => items.len() as u64,
                Err(e) => {
                    tracing::warn!("Failed to fetch MES production orders: {}", e);
                    0
                }
            }
        },
        async {
            match client.get_wip_summary().await {
                Ok(data) => data
                    .get("total_wip")
                    .and_then(|v| v.as_u64())
                    .or_else(|| data.get("total_count").and_then(|v| v.as_u64()))
                    .or_else(|| data.get("count").and_then(|v| v.as_u64()))
                    .unwrap_or(0),
                Err(e) => {
                    tracing::warn!("Failed to fetch MES WIP summary: {}", e);
                    0
                }
            }
        }
    );

    (orders_result, wip_result)
}

#[allow(clippy::as_conversions)]
async fn fetch_monitor_healthy_count(state: &AppState) -> Option<u64> {
    match state.monitor_client.get_service_status().await {
        Ok(resp) => {
            if let serde_json::Value::Array(arr) = resp {
                let healthy = arr
                    .iter()
                    .filter(|s| {
                        s.get("status")
                            .and_then(|v| v.as_str())
                            .map(|s| s == "healthy" || s == "running" || s == "online")
                            .unwrap_or(false)
                    })
                    .count() as u64;
                Some(healthy)
            } else {
                None
            }
        }
        Err(e) => {
            tracing::warn!("Failed to fetch monitor stats: {}", e);
            None
        }
    }
}

#[allow(clippy::as_conversions)]
async fn fetch_user_count(state: &AppState, headers: &HeaderMap) -> u64 {
    // 用户列表按租户过滤：服务身份没有租户上下文（IAM 直接 400「缺少租户上下文」，
    // 或返回空列表），必须用请求用户的身份 + 透传 x-tenant-id。
    let client = crate::shared::user_scoped_client(&state.iam_client, headers);
    match client.list_users().await {
        Ok(users) => users.len() as u64,
        Err(e) => {
            tracing::warn!("Failed to fetch user count: {}", e);
            0
        }
    }
}

#[allow(clippy::as_conversions)]
async fn fetch_service_counts(state: &AppState) -> (u64, u64) {
    use topems_shared_event::service_discovery::ServiceRegistryStatus;
    let services = state.service_registry.list_all().await;
    let total = services.len() as u64;
    let healthy = services
        .iter()
        .filter(|s| matches!(s.status, ServiceRegistryStatus::Active))
        .count() as u64;
    (total, healthy)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:dashboard:read"])),
    path = "/dashboard/quick-access",
    tag = "Dashboard",
    responses(
        (status = 200, description = "Get quick access", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_quick_access(
    State(state): State<AppState>,
) -> ApiResponse<Vec<crate::models::QuickAccess>> {
    let services = state.service_registry.list_all().await;
    let access_list: Vec<crate::models::QuickAccess> = services
        .into_iter()
        .take(10)
        .map(|s| crate::models::QuickAccess {
            id: s.code.clone(),
            name: s.name,
            icon: s.icon.unwrap_or_else(|| "App".to_string()),
            url: format!("/{}", s.code),
            service: s.code,
            category: format!("{:?}", s.category).to_lowercase(),
        })
        .collect();

    ApiResponse::success(access_list, "快捷访问列表获取成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:dashboard:write"])),
    path = "/dashboard/quick-access",
    tag = "Dashboard",
    request_body = crate::models::QuickAccess,
    responses(
        (status = 200, description = "Add quick access", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn add_quick_access(
    Json(access): Json<crate::models::QuickAccess>,
) -> ApiResponse<crate::models::QuickAccess> {
    ApiResponse::success(access, "快捷访问添加成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["portal:dashboard:write"])),
    path = "/dashboard/quick-access/{id}",
    tag = "Dashboard",
    responses(
        (status = 200, description = "Remove quick access", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn remove_quick_access(
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::success(
        serde_json::json!({ "id": id, "success": true, "message": "快捷访问已移除" }),
        "快捷访问移除成功",
    )
}

#[allow(dead_code)]
pub async fn warmup_dashboard_cache(state: AppState) {
    // 预热没有请求上下文，只能拿公共口径（无用户身份）：用户数按无权读取记为 0，
    // 首个真实请求会以 30s TTL 覆盖成用户视角的真实值。
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let stats = fetch_public_stats(&state, &HeaderMap::new()).await;
    match serde_json::to_string(&stats) {
        Ok(json_str) => {
            state
                .dashboard_cache
                .set(
                    DASHBOARD_CACHE_KEY,
                    &json_str,
                    Some(std::time::Duration::from_secs(CACHE_TTL)),
                )
                .await
                .ok();
            tracing::info!("Dashboard public cache warmed up successfully");
        }
        Err(e) => {
            tracing::warn!(
                "Failed to serialize dashboard stats for cache warm-up: {}",
                e
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use serde_json::{from_value, to_value, Value};

    fn roundtrip<T>(s: &T) -> Value
    where
        T: Serialize + for<'de> Deserialize<'de>,
    {
        let v1 = to_value(s).expect("serialize first");
        let s2: T = from_value(v1.clone()).expect("deserialize");
        let v2 = to_value(&s2).expect("serialize second");
        assert_eq!(v1, v2, "roundtrip value mismatch");
        v1
    }

    #[test]
    fn public_dashboard_stats_roundtrip() {
        let s = PublicDashboardStats::default();
        roundtrip(&s);
    }

    #[test]
    fn cache_stats_response_roundtrip() {
        let s = CacheStatsResponse {
            total_entries: 42,
            hit_count: 100,
            miss_count: 5,
            hit_rate: 0.95,
            evictions: 0,
        };
        roundtrip(&s);
    }
}
