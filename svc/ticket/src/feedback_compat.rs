//! Feedback 兼容层（从 feedback 服务迁移至 ticket 服务）
//!
//! 将客户反馈作为 ticket 的一种类型（ticket_type = "customer_feedback"），
//! feedback 特有字段（screenshots, satisfaction, response）存储在 ticket.metadata JSON 中。
//!
//! API 兼容：保留 /feedbacks 端点，内部映射到 tickets 表。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use crate::models::{generate_ticket_number, Ticket};

/// 从 Claims 解析请求租户。
///
/// feedback 详情/回复/删除三条路径都必须带租户谓词：缺失或非法 `tenant_id` 一律
/// fail-closed（返回 400），不得退回 nil 租户或用默认租户放行。
fn require_request_tenant(claims: &Claims) -> Result<Uuid, &'static str> {
    match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(tenant) if !tenant.is_nil() => Ok(tenant),
        _ => Err("缺少租户上下文"),
    }
}

/// Feedback 兼容响应结构（保持与原 feedback 服务 API 兼容）
#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct FeedbackCompat {
    pub id: Uuid,
    pub user_id: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub description: String,
    pub screenshots: Vec<String>,
    pub satisfaction: i32,
    pub status: String,
    pub response: String,
    pub responded_by: Option<String>,
    pub responded_at: Option<chrono::DateTime<Utc>>,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

impl From<Ticket> for FeedbackCompat {
    #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
    fn from(t: Ticket) -> Self {
        let meta = t.metadata.unwrap_or(serde_json::json!({}));
        FeedbackCompat {
            id: t.id,
            user_id: t.reporter_id.map(|u| u.to_string()).unwrap_or_default(),
            title: t.title,
            description: t.description.unwrap_or_default(),
            screenshots: meta
                .get("screenshots")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
            satisfaction: meta
                .get("satisfaction")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
                .unwrap_or(3),
            // 反馈类型存储在 metadata.type；缺失时回退为 ticket_type
            type_: meta
                .get("type")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or(t.ticket_type),
            status: t.status,
            response: meta
                .get("response")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_default(),
            responded_by: meta
                .get("responded_by")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            responded_at: t.resolved_at,
            created_at: t.created_at,
            updated_at: t.updated_at,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFeedbackRequest {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub description: String,
    pub screenshots: Option<Vec<String>>,
    pub satisfaction: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResponseFeedbackRequest {
    pub response: String,
}

#[derive(Debug, Deserialize)]
pub struct ListFeedbackParams {
    pub page: Option<i64>,
    #[serde(rename = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub status: Option<String>,
    #[allow(dead_code)]
    pub user_id: Option<String>,
}

/// 创建反馈（兼容端点，内部创建 customer_feedback 类型的 ticket）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ticket:feedback_compat:write"])),
    path = "/api/ticket/feedbacks",
    request_body = CreateFeedbackRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "FeedbackCompat"
)]
#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
pub async fn create_feedback(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateFeedbackRequest>,
) -> ApiResponse<FeedbackCompat> {
    let ticket_no = generate_ticket_number("FB", Utc::now().timestamp_millis() as u64);
    let tenant_id = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) if !t.is_nil() => t,
        _ => return ApiResponse::error(400, "缺少租户上下文：拒绝反馈写操作"),
    };
    let metadata = serde_json::json!({
        "type": payload.type_,
        "screenshots": payload.screenshots.unwrap_or_default(),
        "satisfaction": payload.satisfaction.unwrap_or(3),
        "response": "",
    });

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open scope: {}", e);
            return ApiResponse::server_error("创建反馈失败");
        }
    };
    let result = sqlx::query_as::<_, Ticket>(
        r#"INSERT INTO ticket.core_tickets (ticket_no, tenant_id, title, description, ticket_type, severity, status, source_service, reporter_id, tags, metadata)
           VALUES ($1, $2, $3, $4, 'customer_feedback', 'medium', 'open', 'feedback', $5, $6, $7)
           RETURNING id, ticket_no, tenant_id, title, description, ticket_type, severity, status, source_service, source_business_id, assignee_id, reporter_id, sla_due_at, resolved_at, closed_at, created_at, updated_at, tags, metadata"#,
    )
    .bind(ticket_no)
    .bind(tenant_id)
    .bind(&payload.title)
    .bind(&payload.description)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(None::<Vec<String>>)
    .bind(metadata)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(ticket) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("创建反馈事务提交失败: {}", e);
                return ApiResponse::server_error("创建反馈事务提交失败");
            }
            ApiResponse::success(ticket.into(), "创建反馈成功")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to create feedback via ticket: {}", e);
            ApiResponse::server_error("创建反馈失败")
        }
    }
}

/// 获取反馈（兼容端点）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ticket:feedback_compat:read"])),
    path = "/api/ticket/feedbacks/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "FeedbackCompat"
)]
pub async fn get_feedback(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<FeedbackCompat> {
    let tenant_id = match require_request_tenant(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open scope: {}", e);
            return ApiResponse::server_error("获取反馈失败");
        }
    };
    let result = sqlx::query_as::<_, Ticket>(
        r#"SELECT id, ticket_no, tenant_id, title, description, ticket_type, severity, status, source_service, source_business_id, assignee_id, reporter_id, sla_due_at, resolved_at, closed_at, created_at, updated_at, tags, metadata
           FROM ticket.core_tickets WHERE id = $1 AND tenant_id = $2 AND ticket_type = 'customer_feedback'"#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(ticket)) => {
            if let Err(e) = scope.commit().await {
                tracing::warn!("反馈详情读事务提交失败: {}", e);
            }
            ApiResponse::success(ticket.into(), "获取反馈成功")
        }
        Ok(None) => {
            let _ = scope.rollback().await;
            ApiResponse::not_found("反馈不存在")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to get feedback: {}", e);
            ApiResponse::server_error("获取反馈失败")
        }
    }
}

/// 反馈列表（兼容端点）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ticket:read"])),
    path = "/feedbacks",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ticket"
)]
pub async fn list_feedbacks(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListFeedbackParams>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);
    let offset = (page - 1) * page_size;

    // 软删工单不应出现在反馈列表：详情/回复/删除三条路径都带 deleted_at，这里跟上。
    let mut conditions = vec![
        "ticket_type = 'customer_feedback'".to_string(),
        "deleted_at IS NULL".to_string(),
    ];
    let mut args: Vec<String> = Vec::new();

    // 租户隔离：与同文件其它三条路径一致，缺失/非法租户 fail-closed（原实现退成 nil 租户，静默返回空列表）
    let tenant_id = match require_request_tenant(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    conditions.push(format!("tenant_id = ${}::uuid", args.len() + 1));
    args.push(tenant_id.to_string());

    if let Some(type_) = params.type_ {
        conditions.push(format!("metadata->>'type' = ${}", args.len() + 1));
        args.push(type_);
    }
    if let Some(status) = params.status {
        conditions.push(format!("status = ${}", args.len() + 1));
        args.push(status);
    }
    if !claims.is_superuser {
        conditions.push(format!("reporter_id = ${}", args.len() + 1));
        args.push(claims.sub.clone());
    }

    let where_clause = conditions.join(" AND ");

    let query = format!(
        r#"SELECT id, ticket_no, tenant_id, title, description, ticket_type, severity, status, source_service, source_business_id, assignee_id, reporter_id, sla_due_at, resolved_at, closed_at, created_at, updated_at, tags, metadata
           FROM ticket.core_tickets WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}"#,
        where_clause,
        args.len() + 1,
        args.len() + 2
    );

    let count_query = format!(
        "SELECT COUNT(*) FROM ticket.core_tickets WHERE {}",
        where_clause
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open scope: {}", e);
            return ApiResponse::server_error("获取反馈列表失败");
        }
    };
    let mut sqlx_query = sqlx::query_as::<_, Ticket>(sqlx::AssertSqlSafe(query));
    for arg in &args {
        sqlx_query = sqlx_query.bind(arg);
    }
    let tickets = sqlx_query
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;

    match tickets {
        Ok(tickets) => {
            let mut count_sqlx = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_query));
            for arg in &args {
                count_sqlx = count_sqlx.bind(arg);
            }
            // 纯翻页计数：失败不影响条目内容，但也不能按 0 条上报，
            // 那会让「有 30 条反馈」的列表显示成「共 0 条」。
            let total = match count_sqlx.fetch_one(&mut scope).await {
                Ok(v) => v,
                Err(e) => {
                    let _ = scope.rollback().await;
                    tracing::error!(error = %e, "统计反馈总数失败");
                    return ApiResponse::server_error("统计反馈总数失败");
                }
            };
            if let Err(e) = scope.commit().await {
                tracing::warn!("反馈列表读事务提交失败: {}", e);
            }
            let feedbacks: Vec<FeedbackCompat> = tickets.into_iter().map(Into::into).collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": feedbacks,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取反馈列表成功",
            )
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to list feedbacks: {}", e);
            ApiResponse::server_error("获取反馈列表失败")
        }
    }
}

/// 响应反馈（兼容端点，更新 ticket.metadata.response 并标记 resolved）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ticket:read"])),
    path = "/feedbacks/{id}",
    request_body = ResponseFeedbackRequest,
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ticket"
)]
pub async fn response_feedback(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(payload): Json<ResponseFeedbackRequest>,
) -> ApiResponse<bool> {
    if !claims.is_superuser {
        return ApiResponse::forbidden("无权限回复反馈");
    }

    let tenant_id = match require_request_tenant(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::bad_request(msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open scope: {}", e);
            return ApiResponse::server_error("回复反馈失败");
        }
    };
    let result = sqlx::query(
        r#"UPDATE ticket.core_tickets
           SET status = 'resolved',
               resolved_at = NOW(),
               metadata = jsonb_set(
                   jsonb_set(COALESCE(metadata, '{}'::jsonb), '{response}', to_jsonb($1::text)),
                   '{responded_by}', to_jsonb($2::text)
               ),
               updated_at = NOW()
           WHERE id = $3 AND tenant_id = $4 AND ticket_type = 'customer_feedback'"#,
    )
    .bind(&payload.response)
    .bind(&claims.sub)
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("回复反馈事务提交失败: {}", e);
                return ApiResponse::server_error("回复反馈事务提交失败");
            }
            ApiResponse::success(true, "回复反馈成功")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to response feedback: {}", e);
            ApiResponse::server_error("回复反馈失败")
        }
    }
}

/// 删除反馈（兼容端点，软删除 ticket）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ticket:read"])),
    path = "/feedbacks/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ticket"
)]
pub async fn delete_feedback(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<bool> {
    let tenant_id = match require_request_tenant(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::bad_request(msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open scope: {}", e);
            return ApiResponse::server_error("删除反馈失败");
        }
    };
    let ticket = sqlx::query_as::<_, Ticket>(
        r#"SELECT id, ticket_no, tenant_id, title, description, ticket_type, severity, status, source_service, source_business_id, assignee_id, reporter_id, sla_due_at, resolved_at, closed_at, created_at, updated_at, tags, metadata
           FROM ticket.core_tickets WHERE id = $1 AND tenant_id = $2 AND ticket_type = 'customer_feedback'"#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match ticket {
        Ok(Some(t)) => {
            let reporter_str = t.reporter_id.map(|u| u.to_string()).unwrap_or_default();
            if reporter_str != claims.sub && !claims.is_superuser {
                let _ = scope.rollback().await;
                return ApiResponse::forbidden("无权限删除反馈");
            }

            let result = sqlx::query(
                r#"UPDATE ticket.core_tickets SET status = 'cancelled', closed_at = NOW(), updated_at = NOW()
                   WHERE id = $1 AND tenant_id = $2"#,
            )
            .bind(id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = scope.commit().await {
                        tracing::error!("删除反馈事务提交失败: {}", e);
                        return ApiResponse::server_error("删除反馈事务提交失败");
                    }
                    ApiResponse::success(true, "删除反馈成功")
                }
                Err(e) => {
                    let _ = scope.rollback().await;
                    tracing::error!("Failed to delete feedback: {}", e);
                    ApiResponse::server_error("删除反馈失败")
                }
            }
        }
        Ok(None) => {
            let _ = scope.rollback().await;
            ApiResponse::not_found("反馈不存在")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to delete feedback: {}", e);
            ApiResponse::server_error("删除反馈失败")
        }
    }
}

pub fn feedback_compat_routes() -> Router<Db> {
    Router::new()
        .route("/feedbacks", post(create_feedback).get(list_feedbacks))
        .route(
            "/feedbacks/{id}",
            get(get_feedback)
                .put(response_feedback)
                .delete(delete_feedback),
        )
}
