use axum::{
    extract::{Extension, Json, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{postgres::PgRow, Row};
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use super::auth_utils::extract_user_id_from_token;
use topems_shared_auth::auth::{AuthState, Claims};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

fn tenant_filter(claims: &Claims) -> Option<Uuid> {
    if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineSyncRequest {
    pub sync_type: String,
    pub data: serde_json::Value,
    pub last_sync_time: Option<DateTime<Utc>>,
    pub records_count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineSyncResponse {
    pub sync_id: Uuid,
    pub sync_type: String,
    pub status: String,
    pub synced_count: i32,
    pub failed_count: i32,
    pub server_time: DateTime<Utc>,
    pub next_sync_time: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineStatusResponse {
    pub last_sync_time: Option<DateTime<Utc>>,
    pub pending_records: i32,
    pub sync_status: String,
    pub network_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineSyncRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub sync_type: String,
    pub sync_data: serde_json::Value,
    pub status: String,
    pub synced_count: i32,
    pub failed_count: i32,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl OfflineSyncRecord {
    pub fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            user_id: row.try_get("user_id")?,
            sync_type: row.try_get("sync_type")?,
            sync_data: row.try_get("sync_data")?,
            status: row.try_get("status")?,
            synced_count: row.try_get("synced_count")?,
            failed_count: row.try_get("failed_count")?,
            created_at: row.try_get("created_at")?,
            completed_at: row.try_get("completed_at")?,
        })
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:offline:write"])),
    path = "/offline/sync",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "offline"
)]
pub async fn sync_offline_data(
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Json(payload): Json<OfflineSyncRequest>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id_str = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let user_id = match Uuid::parse_str(&user_id_str) {
        Ok(u) => u,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::bad_request("无效的用户ID"),
            );
        }
    };

    let sync_id = Uuid::new_v4();

    if let Err(e) = sqlx::query(only_own_schema_query!("mobile", "INSERT INTO mobile.offline_sync_records (id, user_id, sync_type, sync_data, status, synced_count, failed_count, tenant_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"))
        .bind(sync_id)
        .bind(user_id)
        .bind(&payload.sync_type)
        .bind(&payload.data)
        .bind("pending")
        .bind(0)
        .bind(0)
        .bind(tenant_filter(&claims))
        .execute(&mut scope)
        .await
    {
        tracing::error!("创建同步记录失败: {}", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, ApiResponse::server_error("创建同步记录失败"));
    }

    let synced_count = payload.records_count;
    let failed_count = 0;

    if let Err(e) = sqlx::query(only_own_schema_query!("mobile", "UPDATE mobile.offline_sync_records SET status = $1, synced_count = $2, failed_count = $3, completed_at = NOW() WHERE id = $4 "))
        .bind("completed")
        .bind(synced_count)
        .bind(failed_count)
        .bind(sync_id)
        .execute(&mut scope)
        .await
    {
        tracing::error!("更新同步状态失败: {}", e);
    }

    let __mobile_response = {
        let response = OfflineSyncResponse {
            sync_id,
            sync_type: payload.sync_type,
            status: "completed".to_string(),
            synced_count,
            failed_count,
            server_time: Utc::now(),
            next_sync_time: Some(Utc::now() + chrono::Duration::minutes(5)),
        };

        (
            StatusCode::OK,
            ApiResponse::success(response, "离线数据同步成功"),
        )
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("离线数据同步提交失败: {}", e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("离线数据同步提交失败"),
        );
    }
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:offline:read"])),
    path = "/offline/status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "offline"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn get_offline_status(
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id_str = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let user_id = match Uuid::parse_str(&user_id_str) {
        Ok(u) => u,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::bad_request("无效的用户ID"),
            );
        }
    };

    let last_sync = match sqlx::query(only_own_schema_query!("mobile", "SELECT completed_at FROM mobile.offline_sync_records WHERE user_id = $1 AND status = 'completed' ORDER BY completed_at DESC LIMIT 1"))
        .bind(user_id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => row.try_get("completed_at").ok(),
        Ok(None) => None,
        Err(e) => {
            tracing::error!("查询最后同步时间失败: {}", e);
            None
        }
    };

    let pending_count = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) FROM mobile.offline_sync_records WHERE user_id = $1 AND status = 'pending'"),
    )
    .bind(user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(row) => row.try_get::<i64, _>(0).unwrap_or(0) as i32,
        Err(e) => {
            tracing::error!("统计待同步记录失败: {}", e);
            0
        }
    };

    let __mobile_response = {
        let response = OfflineStatusResponse {
            last_sync_time: last_sync,
            pending_records: pending_count,
            sync_status: if pending_count > 0 {
                "pending"
            } else {
                "synced"
            }
            .to_string(),
            network_status: "online".to_string(),
        };

        (
            StatusCode::OK,
            ApiResponse::success(response, "获取离线状态成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        // roundtrip verified by JSON comparison
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn offline_sync_request_roundtrip() {
        use chrono::Utc;
        roundtrip(&OfflineSyncRequest {
            sync_type: "full".into(),
            data: serde_json::json!({"items":[]}),
            last_sync_time: Some(Utc::now()),
            records_count: 0,
        });
    }

    #[test]
    fn offline_sync_response_roundtrip() {
        use chrono::{Duration, Utc};
        let now = Utc::now();
        roundtrip(&OfflineSyncResponse {
            sync_id: uuid::Uuid::new_v4(),
            sync_type: "full".into(),
            status: "done".into(),
            synced_count: 10,
            failed_count: 0,
            server_time: now,
            next_sync_time: Some(now + Duration::minutes(5)),
        });
    }

    #[test]
    fn offline_status_response_roundtrip() {
        roundtrip(&OfflineStatusResponse {
            last_sync_time: None,
            pending_records: 5,
            sync_status: "pending".into(),
            network_status: "online".into(),
        });
    }

    #[test]
    fn offline_sync_record_roundtrip() {
        use chrono::Utc;
        roundtrip(&OfflineSyncRecord {
            id: uuid::Uuid::new_v4(),
            user_id: uuid::Uuid::new_v4(),
            sync_type: "full".into(),
            sync_data: serde_json::json!({}),
            status: "completed".into(),
            synced_count: 1,
            failed_count: 0,
            created_at: Utc::now(),
            completed_at: Some(Utc::now()),
        });
    }
}
