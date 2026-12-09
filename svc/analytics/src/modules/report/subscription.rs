//! Report Subscription handlers

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row};
use std::fmt;
use topems_shared_auth::auth::Claims;
use tracing::info;
use uuid::Uuid;

use super::{begin_tenant_txn, tenant_uuid};
use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/subscriptions",
            get(list_subscriptions).post(create_subscription),
        )
        .route(
            "/subscriptions/{id}",
            get(get_subscription)
                .put(update_subscription)
                .delete(delete_subscription),
        )
        .route("/subscriptions/{id}/toggle", post(toggle_subscription))
        .route("/subscriptions/user/{user_id}", get(get_user_subscriptions))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SubscriptionFrequency {
    Daily,
    Weekly,
    Monthly,
    Quarterly,
}

impl fmt::Display for SubscriptionFrequency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubscriptionFrequency::Daily => write!(f, "daily"),
            SubscriptionFrequency::Weekly => write!(f, "weekly"),
            SubscriptionFrequency::Monthly => write!(f, "monthly"),
            SubscriptionFrequency::Quarterly => write!(f, "quarterly"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSubscription {
    pub id: Uuid,
    pub template_id: Uuid,
    pub template_name: String,
    pub user_id: Uuid,
    pub email: Option<String>,
    pub frequency: SubscriptionFrequency,
    pub enabled: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSubscriptionRequest {
    pub template_id: Uuid,
    pub user_id: Uuid,
    pub email: Option<String>,
    pub frequency: SubscriptionFrequency,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSubscriptionRequest {
    pub email: Option<String>,
    pub frequency: Option<SubscriptionFrequency>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SubscriptionRow {
    pub id: Uuid,
    pub template_id: Uuid,
    pub user_id: Uuid,
    pub email: Option<String>,
    pub frequency: String,
    pub enabled: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:read"])),
    path = "/subscriptions/{id}",
    tag = "Subscriptions",
    operation_id = "get_subscription",
    responses((status = 200, description = "OK")),
)]
pub async fn get_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting subscription: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let subscription = sqlx::query(
        r#"
        SELECT s.id, s.template_id, t.name as template_name, s.user_id::text AS user_id, 
               s.email, s.frequency, s.enabled, s.created_at
        FROM bi.report_subscriptions s
        LEFT JOIN bi.report_templates t ON s.template_id = t.id
        WHERE s.id = $1
          AND s.deleted_at IS NULL
        "#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await;

    match subscription {
        Ok(Some(s)) => Json(serde_json::json!({
            "success": true,
            "data": {
                "id": s.get::<Uuid, _>("id"),
                "template_id": s.get::<Uuid, _>("template_id"),
                "template_name": s.get::<Option<String>, _>("template_name"),
                "user_id": s.get::<String, _>("user_id"),
                "email": s.get::<Option<String>, _>("email"),
                "frequency": s.get::<String, _>("frequency"),
                "enabled": s.get::<Option<bool>, _>("enabled"),
                "created_at": s.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            }
        })),
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Subscription not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to get subscription: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:read"])),
    path = "/subscriptions",
    tag = "Subscriptions",
    operation_id = "list_subscriptions",
    responses((status = 200, description = "OK")),
)]
pub async fn list_subscriptions(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Json<serde_json::Value> {
    info!("Listing subscriptions");

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let subscriptions = sqlx::query(
        r#"
        SELECT s.id, s.template_id, s.user_id::text AS user_id, s.email, s.frequency, s.enabled, s.created_at
        FROM bi.report_subscriptions s
        WHERE s.deleted_at IS NULL
        ORDER BY s.created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await;

    let subscriptions = match subscriptions {
        Ok(rows) => rows,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to list subscriptions: {}", e),
            ))
        }
    };

    let result: Vec<serde_json::Value> = subscriptions
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "id": s.get::<Uuid, _>("id"),
                "template_id": s.get::<Uuid, _>("template_id"),
                "user_id": s.get::<String, _>("user_id"),
                "email": s.get::<Option<String>, _>("email"),
                "frequency": s.get::<String, _>("frequency"),
                "enabled": s.get::<Option<bool>, _>("enabled"),
                "created_at": s.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            })
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "data": result,
        "total": result.len()
    }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:read"])),
    path = "/subscriptions/user/{user_id}",
    tag = "Subscriptions",
    operation_id = "get_user_subscriptions",
    responses((status = 200, description = "OK")),
)]
pub async fn get_user_subscriptions(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(user_id): Path<String>,
) -> Json<serde_json::Value> {
    info!("Listing subscriptions for user: {}", user_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let subscriptions = sqlx::query(
        r#"
        SELECT s.id, s.template_id, t.name as template_name, s.user_id::text AS user_id, 
               s.email, s.frequency, s.enabled, s.created_at
        FROM bi.report_subscriptions s
        LEFT JOIN bi.report_templates t ON s.template_id = t.id
        WHERE s.user_id = $1
          AND s.deleted_at IS NULL
        ORDER BY s.created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await;

    let subscriptions = match subscriptions {
        Ok(rows) => rows,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to list user subscriptions: {}", e),
            ))
        }
    };

    let result: Vec<serde_json::Value> = subscriptions
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "id": s.get::<Uuid, _>("id"),
                "template_id": s.get::<Uuid, _>("template_id"),
                "template_name": s.get::<Option<String>, _>("template_name"),
                "user_id": s.get::<String, _>("user_id"),
                "email": s.get::<Option<String>, _>("email"),
                "frequency": s.get::<String, _>("frequency"),
                "enabled": s.get::<Option<bool>, _>("enabled"),
                "created_at": s.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            })
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "data": result,
        "total": result.len()
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:write"])),
    path = "/subscriptions",
    tag = "Subscriptions",
    operation_id = "create_subscription",
    responses((status = 200, description = "OK")),
)]
pub async fn create_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateSubscriptionRequest>,
) -> Json<serde_json::Value> {
    info!("Creating subscription for user: {}", req.user_id);

    let id = Uuid::new_v4();

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query(
        r#"
        INSERT INTO bi.report_subscriptions (id, template_id, user_id, email, frequency, enabled, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(id)
    .bind(req.template_id)
    .bind(req.user_id.to_string())
    .bind(&req.email)
    .bind(req.frequency.to_string())
    .bind(true)
    .bind(tenant_uuid(&claims))
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Subscription created",
                "data": id
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit subscription: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to create subscription: {}", e),
        )),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["analytics:update"])),
    path = "/subscriptions/{id}",
    tag = "Subscriptions",
    operation_id = "update_subscription",
    responses((status = 200, description = "OK")),
)]
pub async fn update_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateSubscriptionRequest>,
) -> Json<serde_json::Value> {
    info!("Updating subscription: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.report_subscriptions
        SET email = COALESCE($1, email),
            frequency = COALESCE($2, frequency),
            enabled = COALESCE($3, enabled)
        WHERE id = $4
          AND deleted_at IS NULL
        "#,
        req.email,
        req.frequency.map(|f| f.to_string()),
        req.enabled,
        id,
    )
    .execute(&mut *tx)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => Json(topems_shared_core::response::error_value(
            404,
            "Subscription not found or already deleted",
        )),
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Subscription updated"
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit subscription: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to update subscription: {}", e),
        )),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["analytics:delete"])),
    path = "/subscriptions/{id}",
    tag = "Subscriptions",
    operation_id = "delete_subscription",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Deleting subscription: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.report_subscriptions SET deleted_at = NOW()
        WHERE id = $1
          AND deleted_at IS NULL
        "#,
        id,
    )
    .execute(&mut *tx)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => Json(topems_shared_core::response::error_value(
            404,
            "Subscription not found or already deleted",
        )),
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Subscription deleted"
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit subscription: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to delete subscription: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:write"])),
    path = "/subscriptions/{id}/toggle",
    tag = "Subscriptions",
    operation_id = "toggle_subscription",
    responses((status = 200, description = "OK")),
)]
pub async fn toggle_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Toggling subscription: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.report_subscriptions
        SET enabled = NOT enabled
        WHERE id = $1
          AND deleted_at IS NULL
        RETURNING id, enabled
        "#,
        id,
    )
    .fetch_optional(&mut *tx)
    .await;

    match result {
        Ok(Some(row)) => {
            let enabled = row.enabled.unwrap_or(false);
            let _ = tx.commit().await;
            Json(serde_json::json!({
                "success": true,
                "message": format!("Subscription {}d", if enabled { "enable" } else { "disable" }),
                "data": {
                    "id": row.id,
                    "enabled": enabled
                }
            }))
        }
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Subscription not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to toggle subscription: {}", e),
        )),
    }
}

#[cfg(test)]
mod frequency_tests {
    use super::*;

    #[test]
    fn frequency_display_daily() {
        assert_eq!(SubscriptionFrequency::Daily.to_string(), "daily");
    }

    #[test]
    fn frequency_display_weekly() {
        assert_eq!(SubscriptionFrequency::Weekly.to_string(), "weekly");
    }

    #[test]
    fn frequency_display_monthly() {
        assert_eq!(SubscriptionFrequency::Monthly.to_string(), "monthly");
    }

    #[test]
    fn frequency_display_quarterly() {
        assert_eq!(SubscriptionFrequency::Quarterly.to_string(), "quarterly");
    }
}
