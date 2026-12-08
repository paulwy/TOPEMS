use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::env;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::TopemsError;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use topems_shared_core::response::ApiResponse;

const DEFAULT_AI_SERVICE_URL: &str = "http://localhost:8013";

/// 解析 AI 服务 URL，优先从环境变量 AI_SERVICE_URL 读取，否则使用权威默认端口。
/// 每次解析都会输出结构化日志，方便排查端口/连接配置问题。
fn resolve_ai_service_url() -> Option<String> {
    match env::var("AI_SERVICE_URL") {
        Ok(url) if !url.is_empty() => {
            info!(
                target: "rd::ai_integration",
                url = %url,
                source = "env:AI_SERVICE_URL",
                "[AI Service] 使用环境变量配置的 AI_SERVICE_URL"
            );
            Some(url)
        }
        _ => {
            warn!(
                target: "rd::ai_integration",
                url = %DEFAULT_AI_SERVICE_URL,
                source = "default_fallback",
                env_var = "AI_SERVICE_URL",
                "[AI Service] 环境变量 AI_SERVICE_URL 未设置，回退到默认端口"
            );
            Some(DEFAULT_AI_SERVICE_URL.to_string())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AiAnalysis {
    pub id: Uuid,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub analysis_type: String,
    pub prompt: String,
    pub response: String,
    pub ai_service_url: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAnalysisRequest {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub analysis_type: String,
    pub prompt: String,
    /// 分析发起人（UUID）。留空时取当前登录用户；显式传入时必须是合法 UUID。
    #[serde(default)]
    pub created_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AiChatRequest {
    pub query: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AiChatResponse {
    pub answer: String,
}

pub use topems_shared_core::response::PaginatedResponse;

#[derive(Debug, Deserialize)]
struct AiAnalysisQuery {
    page: Option<i32>,
    page_size: Option<i32>,
}

pub fn create_routes() -> axum::Router<super::ApiState> {
    axum::Router::<super::ApiState>::new()
        .route("/ai/analyses", axum::routing::get(list_analyses))
        .route("/ai/analyses", axum::routing::post(create_analysis))
        .route("/ai/analyses/{id}", axum::routing::get(get_analysis))
        .route("/ai/chat", axum::routing::post(ai_chat))
        .route(
            "/entities/{entity_type}/{entity_id}/analyses",
            axum::routing::get(get_entity_analyses),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/ai/analyses",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai_integration"
)]
#[allow(clippy::as_conversions)]
async fn list_analyses(
    State(_state): State<super::ApiState>,
    axum::extract::Query(params): axum::extract::Query<AiAnalysisQuery>,

    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<PaginatedResponse<AiAnalysis>>::error(
                    500,
                    "rls transaction unavailable",
                ),
            )
        }
    };

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);
    let offset = ((page - 1) * page_size) as i64;

    let result: Result<Vec<AiAnalysis>, sqlx::Error> = sqlx::query_as(
        "SELECT id, entity_type, entity_id, analysis_type, prompt, response, ai_service_url, created_by, created_at
         FROM rs.ai_analyses
         ORDER BY created_at DESC
         LIMIT $1 OFFSET $2"
    )
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    let total: Result<i64, sqlx::Error> = sqlx::query_scalar("SELECT COUNT(*) FROM rs.ai_analyses")
        .fetch_one(&mut **txn)
        .await;

    match (result, total) {
        (Ok(items), Ok(total_count)) => {
            let response = ApiResponse::success(
                PaginatedResponse::new(items, total_count, page as i64, page_size as i64),
                "AI分析列表获取成功",
            );
            (StatusCode::OK, response)
        }
        (_, Err(e)) | (Err(e), _) => {
            let response = ApiResponse::<PaginatedResponse<AiAnalysis>>::error(
                500,
                &format!("获取AI分析列表失败: {}", e),
            );
            (StatusCode::INTERNAL_SERVER_ERROR, response)
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/ai/analyses",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai_integration"
)]
async fn create_analysis(
    State(_state): State<super::ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<topems_shared_auth::auth::Claims>,
    Json(request): Json<CreateAnalysisRequest>,
) -> impl IntoResponse {
    // created_by 落库列是 uuid：未传时用当前登录用户，显式传入时先校验格式，
    // 避免非法字符串直接被 `$8::uuid` 抛成 500。
    let created_by = match request
        .created_by
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(v) => match Uuid::parse_str(v) {
            Ok(u) => u.to_string(),
            Err(_) => {
                let response = ApiResponse::<AiAnalysis>::from(TopemsError::ValidationFailed(
                    "created_by 必须是合法 UUID".to_string(),
                ));
                return (StatusCode::BAD_REQUEST, response);
            }
        },
        None => match claims.user_id() {
            Ok(u) => u.to_string(),
            Err(e) => {
                let response = ApiResponse::<AiAnalysis>::from(e);
                return (StatusCode::UNAUTHORIZED, response);
            }
        },
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<AiAnalysis>::server_error("rls transaction unavailable"),
            )
        }
    };

    let ai_service_url = resolve_ai_service_url();

    let ai_response = match call_ai_service(&request.prompt, &ai_service_url).await {
        Ok(resp) => resp,
        Err(e) => {
            let response =
                ApiResponse::<AiAnalysis>::from(TopemsError::internal("AI服务调用失败", e));
            return (StatusCode::INTERNAL_SERVER_ERROR, response);
        }
    };

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result: Result<AiAnalysis, sqlx::Error> = sqlx::query_as(
        "INSERT INTO rs.ai_analyses (
            id, entity_type, entity_id, analysis_type, prompt, response, ai_service_url, created_by, created_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8::uuid, $9)
        RETURNING id, entity_type, entity_id, analysis_type, prompt, response, ai_service_url, created_by, created_at"
    )
    .bind(id)
    .bind(&request.entity_type)
    .bind(request.entity_id)
    .bind(&request.analysis_type)
    .bind(&request.prompt)
    .bind(&ai_response)
    .bind(&ai_service_url)
    .bind(&created_by)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(analysis) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("提交事务失败"),
                    );
                }
            }
            let response = ApiResponse::success(analysis, "AI分析创建成功");
            (StatusCode::CREATED, response)
        }
        Err(e) => {
            let response =
                ApiResponse::<AiAnalysis>::from(TopemsError::internal("创建AI分析失败", e));
            (StatusCode::INTERNAL_SERVER_ERROR, response)
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/ai/analyses/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai_integration"
)]
async fn get_analysis(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,

    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<AiAnalysis>::server_error("rls transaction unavailable"),
            )
        }
    };

    let result: Result<Option<AiAnalysis>, sqlx::Error> = sqlx::query_as(
        "SELECT id, entity_type, entity_id, analysis_type, prompt, response, ai_service_url, created_by, created_at
         FROM rs.ai_analyses WHERE id = $1"
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(analysis)) => {
            let response = ApiResponse::success(analysis, "获取AI分析成功");
            (StatusCode::OK, response)
        }
        Ok(None) => {
            let response = ApiResponse::<AiAnalysis>::not_found("AI分析不存在");
            (StatusCode::NOT_FOUND, response)
        }
        Err(e) => {
            let response =
                ApiResponse::<AiAnalysis>::from(TopemsError::internal("获取AI分析失败", e));
            (StatusCode::INTERNAL_SERVER_ERROR, response)
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/ai/chat",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai_integration"
)]
async fn ai_chat(Json(request): Json<AiChatRequest>) -> impl IntoResponse {
    let ai_service_url = resolve_ai_service_url();

    match call_ai_service(&request.query, &ai_service_url).await {
        Ok(answer) => {
            let response = ApiResponse::success(AiChatResponse { answer }, "AI聊天成功");
            (StatusCode::OK, response)
        }
        Err(e) => {
            let response =
                ApiResponse::<AiChatResponse>::from(TopemsError::internal("AI聊天失败", e));
            (StatusCode::INTERNAL_SERVER_ERROR, response)
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/entities/{entity_type}/{entity_id}/analyses",
    params(
("entity_type" = String, Path, description = "entity_type"),
("entity_id" = String, Path, description = "entity_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai_integration"
)]
async fn get_entity_analyses(
    State(_state): State<super::ApiState>,
    Path((entity_type, entity_id)): Path<(String, Uuid)>,

    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<Vec<AiAnalysis>>::error(500, "rls transaction unavailable"),
            )
        }
    };

    let result: Result<Vec<AiAnalysis>, sqlx::Error> = sqlx::query_as(
        "SELECT id, entity_type, entity_id, analysis_type, prompt, response, ai_service_url, created_by, created_at
         FROM rs.ai_analyses
         WHERE entity_type = $1 AND entity_id = $2
         ORDER BY created_at DESC"
    )
    .bind(entity_type)
    .bind(entity_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(analyses) => {
            let response = ApiResponse::success(analyses, "获取实体AI分析列表成功");
            (StatusCode::OK, response)
        }
        Err(e) => {
            let response = ApiResponse::<Vec<AiAnalysis>>::error(
                500,
                &format!("获取实体AI分析列表失败: {}", e),
            );
            (StatusCode::INTERNAL_SERVER_ERROR, response)
        }
    }
}

async fn call_ai_service(
    prompt: &str,
    ai_service_url: &Option<String>,
) -> Result<String, TopemsError> {
    let url = ai_service_url.as_deref().unwrap_or(DEFAULT_AI_SERVICE_URL);
    let client = topems_shared_core::shared_http_client();
    let endpoint = format!("{}/api/core/rd/ai/chat", url);

    debug!(
        target: "rd::ai_integration",
        ai_service_url = %url,
        endpoint = %endpoint,
        prompt_len = prompt.len(),
        "[AI Service] 发起 AI 服务请求"
    );

    let request_body = serde_json::json!({
        "query": prompt
    });

    match client
        .post(&endpoint)
        .json(&request_body)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            debug!(
                target: "rd::ai_integration",
                ai_service_url = %url,
                status = %resp.status(),
                "[AI Service] AI 服务请求成功"
            );
            match resp.json::<serde_json::Value>().await {
                Ok(json) => {
                    if let Some(answer) = json["data"]["answer"].as_str() {
                        Ok(answer.to_string())
                    } else if let Some(answer) = json["answer"].as_str() {
                        Ok(answer.to_string())
                    } else if let Some(data) = json["data"].as_str() {
                        Ok(data.to_string())
                    } else {
                        Ok("AI服务返回了响应，但格式不符合预期".to_string())
                    }
                }
                Err(e) => {
                    error!(
                        target: "rd::ai_integration",
                        ai_service_url = %url,
                        error = %e,
                        "[AI Service] 解析 AI 响应失败"
                    );
                    Err(TopemsError::BusinessLogic(format!("解析AI响应失败: {}", e)))
                }
            }
        }
        Ok(resp) => {
            error!(
                target: "rd::ai_integration",
                ai_service_url = %url,
                status = %resp.status(),
                "[AI Service] AI 服务返回非成功状态，请检查 AI 服务端口与可用性"
            );
            Err(TopemsError::BusinessLogic(format!(
                "AI服务返回错误: {}",
                resp.status()
            )))
        }
        Err(e) => {
            error!(
                target: "rd::ai_integration",
                ai_service_url = %url,
                error = %e,
                "[AI Service] 调用 AI 服务失败，请检查端口配置与网络连通性"
            );
            Err(TopemsError::BusinessLogic(format!("调用AI服务失败: {}", e)))
        }
    }
}
