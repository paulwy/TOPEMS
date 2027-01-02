use crate::AppState;
use axum::http::StatusCode;
use axum::Extension;
use axum::{
    extract::{Path, State},
    Json,
};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use super::models::record_audit_log;
use crate::modules::iam::auth::validate_password_strength;
use crate::modules::iam::tenant_scope::{self, IamScope, UserTarget};

#[utoipa::path(
    post,
    security(("BearerAuth" = ["iam:write"])),
    path = "/iam/users/{id}/disable",
    tag = "Core-IAM",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "/iam/users/{id}/disable post"), (status = 500, description = "服务内部错误")),
)]
pub async fn disable_user(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    tracing::info!("IAM user disable_user called with id: {}", id);

    let operator_id = &claims.sub;

    let user_id = match Uuid::parse_str(&id) {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("Invalid user ID format: {}", e);
            return (
                StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "无效的用户ID",
                )),
            );
        }
    };

    let scope = match tenant_scope::iam_write_scope(&claims, "admin:iam:write") {
        Ok(scope) => scope,
        Err(_) => return tenant_scope::forbidden("缺少租户上下文，无法停用用户"),
    };

    match tenant_scope::check_user_target(&state.db, &txn_arc, scope, user_id, claims.is_superuser)
        .await
    {
        Ok(UserTarget::Ok) => {}
        Ok(UserTarget::NotFound) => return tenant_scope::not_found_detail("用户不存在"),
        Ok(UserTarget::Superuser) => return tenant_scope::forbidden("无权停用超级管理员"),
        Err(e) => {
            tracing::error!("Failed to check user target scope: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "数据库事务上下文缺失",
            )),
        );
    };
    let mut rls_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开 IAM 用户作用域失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    };

    let result =
        sqlx::query("UPDATE iam.users SET status = 'inactive', updated_at = NOW() WHERE id = $1")
            .bind(user_id)
            .execute(&mut rls_scope)
            .await;

    match result {
        Ok(_) => {
            tracing::info!("User disabled successfully: {}", id);

            let response_body = serde_json::json!({
                "success": true,
                "message": "禁用用户成功",
                "data": null,
                "code": 200
            });

            record_audit_log(
                &state.db,
                operator_id,
                "disable",
                "user",
                &id,
                None,
                Some(response_body.clone()),
                200,
            )
            .await;

            (StatusCode::OK, Json(response_body))
        }
        Err(e) => {
            tracing::error!("Failed to disable user: {}", e);
            let response_body =
                topems_shared_core::response::error_value(500, &format!("禁用用户失败: {}", e));

            record_audit_log(
                &state.db,
                operator_id,
                "disable",
                "user",
                &id,
                None,
                Some(response_body.clone()),
                500,
            )
            .await;

            (StatusCode::INTERNAL_SERVER_ERROR, Json(response_body))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["iam:write"])),
    path = "/iam/users/{id}/enable",
    tag = "Core-IAM",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "/iam/users/{id}/enable post"), (status = 500, description = "服务内部错误")),
)]
pub async fn enable_user(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    tracing::info!("IAM user enable_user called with id: {}", id);

    let operator_id = &claims.sub;

    let user_id = match Uuid::parse_str(&id) {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("Invalid user ID format: {}", e);
            return (
                StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "无效的用户ID",
                )),
            );
        }
    };

    let scope = match tenant_scope::iam_write_scope(&claims, "admin:iam:write") {
        Ok(scope) => scope,
        Err(_) => return tenant_scope::forbidden("缺少租户上下文，无法启用用户"),
    };

    match tenant_scope::check_user_target(&state.db, &txn_arc, scope, user_id, claims.is_superuser)
        .await
    {
        Ok(UserTarget::Ok) => {}
        Ok(UserTarget::NotFound) => return tenant_scope::not_found_detail("用户不存在"),
        Ok(UserTarget::Superuser) => return tenant_scope::forbidden("无权启用超级管理员"),
        Err(e) => {
            tracing::error!("Failed to check user target scope: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "数据库事务上下文缺失",
            )),
        );
    };
    let mut rls_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开 IAM 用户作用域失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    };

    let result =
        sqlx::query("UPDATE iam.users SET status = 'active', updated_at = NOW() WHERE id = $1")
            .bind(user_id)
            .execute(&mut rls_scope)
            .await;

    match result {
        Ok(_) => {
            tracing::info!("User enabled successfully: {}", id);

            let response_body = serde_json::json!({
                "success": true,
                "message": "启用用户成功",
                "data": null,
                "code": 200
            });

            record_audit_log(
                &state.db,
                operator_id,
                "enable",
                "user",
                &id,
                None,
                Some(response_body.clone()),
                200,
            )
            .await;

            (StatusCode::OK, Json(response_body))
        }
        Err(e) => {
            tracing::error!("Failed to enable user: {}", e);
            let response_body =
                topems_shared_core::response::error_value(500, &format!("启用用户失败: {}", e));

            record_audit_log(
                &state.db,
                operator_id,
                "enable",
                "user",
                &id,
                None,
                Some(response_body.clone()),
                500,
            )
            .await;

            (StatusCode::INTERNAL_SERVER_ERROR, Json(response_body))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["iam:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/iam/users/{id}/password",
    tag = "Core-IAM",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "/iam/users/{id}/password put"), (status = 500, description = "服务内部错误")),
)]
pub async fn change_password(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    // 不记录请求体：payload 含 current_password/new_password，避免明文密码进入应用日志。
    tracing::info!(
        "IAM user change_password called for user: {} by actor: {}",
        id,
        claims.sub
    );

    // 仅允许超级管理员或本人修改密码
    if !claims.is_superuser && claims.sub != id {
        return (
            StatusCode::FORBIDDEN,
            Json(topems_shared_core::response::error_value(
                403,
                "无权修改他人密码",
            )),
        );
    }

    let user_id = match Uuid::parse_str(&id) {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("Invalid user ID format: {}", e);
            return (
                StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "无效的用户ID",
                )),
            );
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "数据库事务上下文缺失",
            )),
        );
    };
    let mut rls_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开 IAM 用户作用域失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    };

    let existing_user_count: i64 =
        match sqlx::query_scalar("SELECT COUNT(*) FROM iam.users WHERE id = $1::UUID")
            .bind(&id)
            .fetch_one(&mut rls_scope)
            .await
        {
            Ok(count) => count,
            Err(e) => {
                tracing::error!("Database query failed: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(topems_shared_core::response::error_value(
                        500,
                        &format!("查询用户失败: {}", e),
                    )),
                );
            }
        };

    if existing_user_count == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(topems_shared_core::response::error_value(404, "用户不存在")),
        );
    }

    let new_password = payload
        .get("new_password")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if new_password.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(
                400,
                "新密码不能为空",
            )),
        );
    }
    if let Err(message) = validate_password_strength(new_password) {
        return (
            StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(400, &message)),
        );
    }

    let hashed_password = bcrypt::hash(new_password, bcrypt::DEFAULT_COST).unwrap_or_else(|_| {
        tracing::error!("Failed to hash password");
        "".to_string()
    });

    if hashed_password.is_empty() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "密码加密失败",
            )),
        );
    }

    let result =
        sqlx::query("UPDATE iam.users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
            .bind(hashed_password)
            .bind(user_id)
            .execute(&mut rls_scope)
            .await;

    match result {
        Ok(_) => {
            tracing::info!("Password changed successfully for user: {}", id);
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "message": "修改密码成功",
                    "data": null,
                    "code": 200
                })),
            )
        }
        Err(e) => {
            tracing::error!("Failed to change password: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("修改密码失败: {}", e),
                )),
            )
        }
    }
}

/// 重置他人密码（平台管理员 / 租户管理员）
///
/// 与 `PUT /iam/users/{id}/password`（仅超管或本人）互补：
/// - 平台管理员：可重置任意非超管账号；
/// - 租户管理员（`tenant:iam:user:write`）：只能重置本租户 `active` 成员；
/// - 目标为超级管理员时一律 403（`check_user_target`）。
///
/// 重置后强制该账号下次登录改密（`must_change_password = TRUE`），并吊销会话与刷新令牌。
///
/// **吊销范围按调用方作用域，不是全账号级**（此前注释写成「吊销其会话与刷新令牌」属于
/// 与实现相反的承诺，已按实现改口）：
/// - 平台管理员（`IamScope::Platform`，`tenant_filter = None`）：吊销该账号**全部**会话与
///   刷新令牌；
/// - 租户管理员（`IamScope::Tenant`）：只吊销**本租户**的会话与刷新令牌，同账号在其他租户
///   的登录态不受影响，按各自有效期自然过期。
///
/// 因为 `iam.users.password_hash` 是全局一行，租户级重置后其他租户手里的旧 refresh token
/// 在自然过期前仍能换出新 access token —— 这是已知缺口，「口令变更即全账号吊销会话」需要
/// 单独立项（涉及跨租户 RLS 写路径），本端点先用响应里的 `revoked_scope` 把范围告知前端。
///
/// 临时口令由调用方给出，不在日志与审计里落明文（`record_audit_log` 本身也会脱敏）。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:write", "tenant:iam:user:write"])),
    path = "/iam/users/{id}/password/reset",
    tag = "Core-IAM",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "重置成功，账号需下次登录改密"),
        (status = 400, description = "口令为空或不满足强度策略"),
        (status = 403, description = "越权（跨租户 / 目标为超级管理员）"),
        (status = 404, description = "用户不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn reset_user_password(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    // 不记录 payload：里面是明文临时口令。
    tracing::info!(
        "IAM reset_user_password called for user: {} by actor: {}",
        id,
        claims.sub
    );

    let user_id = match Uuid::parse_str(&id) {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("Invalid user ID format: {}", e);
            return (
                StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "无效的用户ID",
                )),
            );
        }
    };

    let scope = match tenant_scope::iam_write_scope(&claims, "admin:iam:write") {
        Ok(scope) => scope,
        Err(_) => return tenant_scope::forbidden("缺少租户上下文，无法重置密码"),
    };

    match tenant_scope::check_user_target(&state.db, &txn_arc, scope, user_id, claims.is_superuser)
        .await
    {
        Ok(UserTarget::Ok) => {}
        Ok(UserTarget::NotFound) => return tenant_scope::not_found_detail("用户不存在"),
        Ok(UserTarget::Superuser) => return tenant_scope::forbidden("无权重置超级管理员密码"),
        Err(e) => {
            tracing::error!("Failed to check reset target scope: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    }

    let new_password = payload
        .get("new_password")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if new_password.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(
                400,
                "新密码不能为空",
            )),
        );
    }
    if let Err(message) = validate_password_strength(new_password) {
        return (
            StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(400, &message)),
        );
    }

    let hashed_password = match bcrypt::hash(new_password, bcrypt::DEFAULT_COST) {
        Ok(hash) => hash,
        Err(e) => {
            tracing::error!("Failed to hash reset password: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "密码加密失败",
                )),
            );
        }
    };

    let tenant_filter = match scope {
        IamScope::Platform => None,
        IamScope::Tenant(t) => Some(t),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "数据库事务上下文缺失",
            )),
        );
    };
    let rls_scope = match scope {
        IamScope::Platform => state.db.scope_with_system(txn).await,
        IamScope::Tenant(_) => state.db.scope_with(txn).await,
    };
    let mut rls_scope = match rls_scope {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开重置密码作用域失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("查询用户失败: {}", e),
                )),
            );
        }
    };

    let updated = match sqlx::query(
        "UPDATE iam.users SET password_hash = $1, must_change_password = TRUE, updated_at = NOW() \
         WHERE id = $2 AND deleted_at IS NULL",
    )
    .bind(&hashed_password)
    .bind(user_id)
    .execute(&mut rls_scope)
    .await
    {
        Ok(result) => result.rows_affected(),
        Err(e) => {
            let _ = rls_scope.rollback().await;
            tracing::error!("Failed to reset password: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("重置密码失败: {}", e),
                )),
            );
        }
    };

    if updated == 0 {
        let _ = rls_scope.rollback().await;
        return tenant_scope::not_found_detail("用户不存在");
    }

    // 吊销会话与刷新令牌：**仅当前作用域内**（平台=全部；租户=本租户），
    // 旧口令对应的登录态失效，前台按 30s TTL 收敛缓存。其他租户的登录态按各自有效期
    // 自然过期，范围由响应里的 `revoked_scope` 告知前端（见 handler doc）。
    let revoked_sessions = match sqlx::query(
        "UPDATE public.core_sessions SET deleted_at = NOW() \
         WHERE user_id = $1 AND deleted_at IS NULL \
           AND ($2::uuid IS NULL OR tenant_id = $2::uuid)",
    )
    .bind(user_id)
    .bind(tenant_filter)
    .execute(&mut rls_scope)
    .await
    {
        Ok(result) => result.rows_affected(),
        Err(e) => {
            let _ = rls_scope.rollback().await;
            tracing::error!("Failed to revoke sessions after password reset: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("吊销会话失败: {}", e),
                )),
            );
        }
    };

    let revoked_refresh = match sqlx::query(
        "UPDATE public.core_refresh_tokens SET revoked_at = NOW(), revoked_reason = 'admin_reset' \
         WHERE user_id = $1 AND revoked_at IS NULL \
           AND ($2::uuid IS NULL OR tenant_id = $2::uuid OR tenant_id IS NULL)",
    )
    .bind(user_id)
    .bind(tenant_filter)
    .execute(&mut rls_scope)
    .await
    {
        Ok(result) => result.rows_affected(),
        Err(e) => {
            let _ = rls_scope.rollback().await;
            tracing::error!(
                "Failed to revoke refresh tokens after password reset: {}",
                e
            );
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    &format!("吊销刷新令牌失败: {}", e),
                )),
            );
        }
    };

    if let Err(e) = rls_scope.commit().await {
        tracing::error!("提交重置密码事务失败: {}", e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "提交重置密码事务失败",
            )),
        );
    }

    // 吊销范围随作用域：平台管理员是全账号，租户管理员只有本租户。
    let revoked_scope = if tenant_filter.is_none() {
        "platform"
    } else {
        "tenant"
    };

    let response_body = serde_json::json!({
        "success": true,
        "message": if revoked_scope == "platform" {
            "已重置密码，该账号下次登录需修改口令，全部会话已吊销"
        } else {
            "已重置密码，该账号下次登录需修改口令，本租户会话已吊销（其他租户会话按有效期自然过期）"
        },
        "data": {
            "user_id": user_id.to_string(),
            "must_change_password": true,
            "revoked_sessions": revoked_sessions,
            "revoked_refresh_tokens": revoked_refresh,
            "revoked_scope": revoked_scope,
        },
        "code": 200
    });

    record_audit_log(
        &state.db,
        &claims.sub,
        "reset_password",
        "user",
        &id,
        None,
        Some(response_body.clone()),
        200,
    )
    .await;

    tracing::info!(
        "Password reset for user {} (sessions={}, refresh={})",
        id,
        revoked_sessions,
        revoked_refresh
    );

    (StatusCode::OK, Json(response_body))
}
