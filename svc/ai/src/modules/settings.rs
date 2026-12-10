use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::shared::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct AiSettings {
    pub default_model: String,
    pub max_tokens: i32,
    pub temperature: f64,
    pub enable_streaming: bool,
    pub enable_function_calling: bool,
    pub available_models: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAiSettingsRequest {
    pub default_model: Option<String>,
    pub max_tokens: Option<i32>,
    pub temperature: Option<f64>,
    pub enable_streaming: Option<bool>,
    pub enable_function_calling: Option<bool>,
    pub available_models: Option<Vec<String>>,
}

/// 获取AI配置
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ai:read"])),
    path = "/api/ai/settings",
    tag = "AI",
    responses(
        (status = 200, description = "获取成功", body = serde_json::Value)
    )
)]
pub async fn get_settings(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
) -> Response {
    // 从请求头获取租户ID（缺失即请求错误，不能以 200 + 默认配置冒充成功）
    let tenant_id = match get_tenant_id_from_header(&state).await {
        Some(id) => id,
        None => return missing_tenant_response(),
    };

    // 从数据库查询配置
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "success": false,
                "code": 500,
                "message": "数据库事务上下文缺失"
            })),
        )
            .into_response();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("获取AI配置失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "code": 500,
                    "message": "获取AI配置失败"
                })),
            )
                .into_response();
        }
    };
    let result = sqlx::query!(
        "SELECT default_model, max_tokens, temperature, enable_streaming, enable_function_calling, available_models FROM ai.ai_settings WHERE tenant_id = $1",
        tenant_id
    )
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交AI配置读事务失败: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "success": false,
                        "code": 500,
                        "message": "提交AI配置读事务失败"
                    })),
                )
                    .into_response();
            }
            let available_models: Vec<String> =
                serde_json::from_value(row.available_models).unwrap_or_default();
            Json(json!({
                "success": true,
                "data": {
                    "default_model": row.default_model,
                    "max_tokens": row.max_tokens,
                    "temperature": row.temperature,
                    "enable_streaming": row.enable_streaming,
                    "enable_function_calling": row.enable_function_calling,
                    "available_models": available_models
                }
            }))
            .into_response()
        }
        Ok(None) => {
            // 如果没有配置，插入默认配置；插入或提交失败即真实故障，不得回退成"默认配置"掩盖
            if let Err(e) = sqlx::query!(
                "INSERT INTO ai.ai_settings (tenant_id) VALUES ($1) ON CONFLICT (tenant_id) DO NOTHING",
                tenant_id
            )
            .execute(&mut scope)
            .await
            {
                tracing::error!("初始化AI默认配置失败: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "success": false,
                        "code": 500,
                        "message": "初始化AI默认配置失败"
                    })),
                )
                    .into_response();
            }
            if let Err(e) = scope.commit().await {
                tracing::error!("提交AI默认配置事务失败: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "success": false,
                        "code": 500,
                        "message": "提交AI默认配置事务失败"
                    })),
                )
                    .into_response();
            }

            // 返回默认配置
            Json(json!({
                "success": true,
                "data": {
                    "default_model": "gpt-3.5-turbo",
                    "max_tokens": 4096,
                    "temperature": 0.7,
                    "enable_streaming": true,
                    "enable_function_calling": true,
                    "available_models": ["gpt-3.5-turbo", "gpt-4", "claude-3-opus", "claude-3-sonnet"]
                }
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("获取AI配置失败: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "code": 500,
                    "message": "获取AI配置失败"
                })),
            )
                .into_response()
        }
    }
}

/// 更新AI配置
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ai:write"])),
    path = "/api/ai/settings",
    tag = "AI",
    request_body = UpdateAiSettingsRequest,
    responses(
        (status = 200, description = "更新成功", body = serde_json::Value)
    )
)]
pub async fn update_settings(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Json(req): Json<UpdateAiSettingsRequest>,
) -> Response {
    let tenant_id = match get_tenant_id_from_header(&state).await {
        Some(id) => id,
        None => {
            // 缺租户上下文按 400 处理（与 SCM require_tenant_bind 口径一致），
            // 不能以 200 + success:false 掩盖失败。
            return missing_tenant_response();
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Json(json!({
            "success": false,
            "message": "数据库事务上下文缺失"
        }))
        .into_response();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("更新AI配置失败: {}", e);
            return Json(json!({
                "success": false,
                "message": format!("更新AI配置失败: {}", e)
            }))
            .into_response();
        }
    };

    // 更新配置
    let result = sqlx::query!(
        r#"
        INSERT INTO ai.ai_settings (
            tenant_id, default_model, max_tokens, temperature, 
            enable_streaming, enable_function_calling, available_models, updated_at
        )
        VALUES (
            $1, $2, $3, $4, $5, $6, $7, NOW()
        )
        ON CONFLICT (tenant_id) DO UPDATE SET
            default_model = COALESCE($2, ai.ai_settings.default_model),
            max_tokens = COALESCE($3, ai.ai_settings.max_tokens),
            temperature = COALESCE($4, ai.ai_settings.temperature),
            enable_streaming = COALESCE($5, ai.ai_settings.enable_streaming),
            enable_function_calling = COALESCE($6, ai.ai_settings.enable_function_calling),
            available_models = COALESCE($7, ai.ai_settings.available_models),
            updated_at = NOW()
        RETURNING default_model, max_tokens, temperature, enable_streaming, enable_function_calling, available_models
        "#,
        tenant_id,
        req.default_model,
        req.max_tokens,
        req.temperature,
        req.enable_streaming,
        req.enable_function_calling,
        req.available_models.map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(row) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交AI配置更新事务失败: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "success": false,
                        "code": 500,
                        "message": "提交AI配置更新事务失败"
                    })),
                )
                    .into_response();
            }
            let available_models: Vec<String> =
                serde_json::from_value(row.available_models).unwrap_or_default();
            Json(json!({
                "success": true,
                "data": {
                    "default_model": row.default_model,
                    "max_tokens": row.max_tokens,
                    "temperature": row.temperature,
                    "enable_streaming": row.enable_streaming,
                    "enable_function_calling": row.enable_function_calling,
                    "available_models": available_models
                }
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("更新AI配置失败: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "code": 500,
                    "message": "更新AI配置失败"
                })),
            )
                .into_response()
        }
    }
}

/// 缺租户上下文响应：返回真实 HTTP 400，而非 200 + success:false。
fn missing_tenant_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "success": false,
            "code": 400,
            "message": "未找到租户ID"
        })),
    )
        .into_response()
}

// 辅助函数：从请求头获取租户ID
async fn get_tenant_id_from_header(_state: &AppState) -> Option<Uuid> {
    // 这里我们可以从auth_state或者请求头获取租户ID
    // 暂时返回None，后面我们再完善
    None
}
use utoipa::ToSchema;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_update_settings_missing_tenant_returns_http_400() {
        let res = missing_tenant_response();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .expect("read response body");
        let body: serde_json::Value = serde_json::from_slice(&bytes).expect("response body json");
        assert_eq!(body.get("success"), Some(&serde_json::json!(false)));
        assert_eq!(body.get("code"), Some(&serde_json::json!(400)));
    }
}
