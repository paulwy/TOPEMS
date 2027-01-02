//! User Permission submodule - User permission management handlers

use crate::AppState;
use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

fn err_json(code: u16, message: &str) -> Response {
    (
        axum::http::StatusCode::from_u16(code)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        Json(topems_shared_core::response::error_value(code, message)),
    )
        .into_response()
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
struct UserPermissionRow {
    permission_id: Uuid,
    code: String,
    name: String,
    description: Option<String>,
    resource: Option<String>,
    action: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct UserPermissionResponse {
    id: String,
    code: String,
    name: String,
    description: Option<String>,
    category: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:read"])),
    path = "/iam/user-permissions/{user_id}",
    tag = "Core-IAM",
    params(
        ("user_id" = String, Path, description = "user_id"),
    ),
    responses(
        (status = 200, description = "用户直接分配的权限"),
        (status = 400, description = "无效的用户ID格式"),
        (status = 404, description = "用户不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn get_user_permissions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(user_id): Path<String>,
) -> Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err_json(500, "数据库事务上下文缺失");
    };
    let mut rls_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开 IAM 权限作用域失败: {}", e);
            return err_json(500, &format!("查询权限失败: {}", e));
        }
    };

    tracing::info!(
        "IAM user_permission get_user_permissions called with user_id: {}",
        user_id
    );

    let user_uuid = match Uuid::parse_str(&user_id) {
        Ok(id) => id,
        Err(_) => {
            return err_json(400, "无效的用户ID格式");
        }
    };

    // 检查用户是否是超级管理员
    let is_superuser: bool = match sqlx::query_scalar(
        "SELECT is_superuser FROM iam.users WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(user_uuid)
    .fetch_optional(&mut rls_scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => {
            return err_json(404, "用户不存在");
        }
        Err(e) => {
            tracing::error!("查询用户超级管理员状态失败: {}", e);
            return err_json(500, &format!("查询失败: {}", e));
        }
    };

    // 超级管理员拥有所有权限
    if is_superuser {
        let all_permissions = match sqlx::query_as::<_, UserPermissionRow>(
            "SELECT p.id as permission_id, p.code, p.name, p.description, p.resource, p.action FROM public.core_permissions p ORDER BY p.code"
        )
        .fetch_all(&mut rls_scope)
        .await
        {
            Ok(perms) => perms,
            Err(e) => {
                tracing::error!("获取所有权限失败: {}", e);
                return err_json(500, &format!("获取权限失败: {}", e));
            }
        };

        let permission_responses: Vec<UserPermissionResponse> = all_permissions
            .into_iter()
            .map(|p| {
                let category = extract_category(&p.code);
                UserPermissionResponse {
                    id: p.permission_id.to_string(),
                    code: p.code,
                    name: p.name,
                    description: p.description,
                    category,
                }
            })
            .collect();

        return Json(serde_json::json!({
            "success": true,
            "message": "获取用户权限成功（超级管理员）",
            "data": permission_responses
        }))
        .into_response();
    }

    // 普通用户：从用户角色获取权限
    let result = sqlx::query_as::<_, UserPermissionRow>(
        r#"
        SELECT DISTINCT p.id as permission_id, p.code, p.name, p.description, p.resource, p.action
        FROM public.core_permissions p
        INNER JOIN public.core_role_permissions rp ON p.id = rp.permission_id
        INNER JOIN public.core_user_roles ur ON rp.role_id = ur.role_id
        WHERE ur.user_id = $1
        ORDER BY p.code
        "#,
    )
    .bind(user_uuid)
    .fetch_all(&mut rls_scope)
    .await;

    match result {
        Ok(permissions) => {
            let permission_responses: Vec<UserPermissionResponse> = permissions
                .into_iter()
                .map(|p| {
                    let category = extract_category(&p.code);
                    UserPermissionResponse {
                        id: p.permission_id.to_string(),
                        code: p.code,
                        name: p.name,
                        description: p.description,
                        category,
                    }
                })
                .collect();

            Json(serde_json::json!({
                "success": true,
                "message": "获取用户权限成功",
                "data": permission_responses
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("获取用户权限失败: {}", e);
            err_json(500, &format!("获取用户权限失败: {}", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/iam/user-permissions/{user_id}",
    tag = "Core-IAM",
    params(
        ("user_id" = String, Path, description = "user_id"),
    ),
    responses(
        (status = 200, description = "用户权限已更新"),
        (status = 400, description = "无效的用户ID或权限ID格式"),
        (status = 404, description = "用户不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn update_user_permissions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(user_id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err_json(500, "数据库事务上下文缺失");
    };
    let mut rls_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开 IAM 权限作用域失败: {}", e);
            return err_json(500, &format!("查询权限失败: {}", e));
        }
    };

    tracing::info!(
        "IAM user_permission update_user_permissions called with user_id: {} and payload: {:?}",
        user_id,
        payload
    );

    let user_uuid = match Uuid::parse_str(&user_id) {
        Ok(id) => id,
        Err(_) => {
            return err_json(400, "无效的用户ID格式");
        }
    };

    // 解析请求
    let role_ids: Vec<String> = serde_json::from_value(
        payload
            .get("role_ids")
            .cloned()
            .unwrap_or(serde_json::Value::Array(vec![])),
    )
    .unwrap_or_default();

    // 验证所有角色ID都是有效的 UUID
    for role_id in &role_ids {
        if Uuid::parse_str(role_id).is_err() {
            return err_json(400, &format!("无效的角色ID格式: {}", role_id));
        }
    }

    // 检查用户是否存在
    let user_exists: bool = match sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM iam.users WHERE deleted_at IS NULL AND id = $1)",
    )
    .bind(user_uuid)
    .fetch_one(&mut rls_scope)
    .await
    {
        Ok(exists) => exists,
        Err(e) => {
            tracing::error!("检查用户存在性失败: {}", e);
            return err_json(500, &format!("检查用户失败: {}", e));
        }
    };

    if !user_exists {
        return err_json(404, "用户不存在");
    }

    // 删除现有角色关联 + 添加新角色关联，复用本请求已开启的 RLS 事务（`rls_scope`）。
    //
    // 此前这里在请求事务仍被 `guard` 持有时又 `state.pool.begin()` 开第二条事务：
    // 一个请求占两条连接，且外层请求事务回滚覆盖不到这条写入（§17.2）。
    // 失败分支返回 5xx，由 tenant 中间件统一回滚本请求事务。
    if let Err(e) = sqlx::query("DELETE FROM public.core_user_roles WHERE user_id = $1")
        .bind(user_uuid)
        .execute(&mut rls_scope)
        .await
    {
        tracing::error!("删除用户角色关联失败: {}", e);
        return err_json(500, &format!("删除用户角色关联失败: {}", e));
    }

    // 添加新的角色关联
    for role_id in &role_ids {
        let role_uuid = match Uuid::parse_str(role_id) {
            Ok(v) => v,
            // L244 已对全部 role_ids 做过格式校验，走到这里说明前置校验被改动过：
            // 跳过而不是写 nil，避免把关联挂到全零角色上。
            Err(_) => {
                tracing::warn!(role_id = %role_id, "角色 id 非法，跳过关联写入");
                continue;
            }
        };
        if let Err(e) = sqlx::query(
            "INSERT INTO public.core_user_roles (user_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(user_uuid)
        .bind(role_uuid)
        .execute(&mut rls_scope)
        .await
        {
            tracing::error!("添加用户角色关联失败: {}", e);
            return err_json(
                500,
                &format!("添加用户角色关联失败: {}", e),
            );
        }
    }

    topems_shared_auth::invalidate_user_permission_cache(user_uuid);
    tracing::info!("更新用户 {} 的角色权限成功", user_id);

    Json(serde_json::json!({
        "success": true,
        "message": "更新用户权限成功",
        "data": {
            "user_id": user_id,
            "role_ids": role_ids
        }
    }))
    .into_response()
}

/// 从权限 code 中提取 category（例如 "iam:users_read" -> "iam"）
fn extract_category(code: &str) -> String {
    code.split(':').next().unwrap_or("other").to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_category_standard() {
        assert_eq!(extract_category("iam:users_read"), "iam");
        assert_eq!(extract_category("crm:customers_create"), "crm");
        assert_eq!(extract_category("finance:invoices_approve"), "finance");
    }

    #[test]
    fn test_extract_category_nested() {
        assert_eq!(extract_category("iam:users:read"), "iam");
        assert_eq!(extract_category("a:b:c:d:e"), "a");
    }

    #[test]
    fn test_extract_category_no_colon() {
        assert_eq!(extract_category("admin_access"), "admin_access");
        assert_eq!(extract_category("superuser"), "superuser");
    }

    #[test]
    fn test_extract_category_edge_cases() {
        assert_eq!(extract_category(""), "");
        assert_eq!(extract_category(":test"), "");
        assert_eq!(extract_category("test:"), "test");
    }

    #[test]
    fn test_user_permission_row_struct() {
        let row = UserPermissionRow {
            permission_id: Uuid::nil(),
            code: "iam:users_read".to_string(),
            name: "读取用户".to_string(),
            description: Some("读取用户列表".to_string()),
            resource: Some("users".to_string()),
            action: Some("read".to_string()),
        };
        assert_eq!(row.code, "iam:users_read");
        assert_eq!(extract_category(&row.code), "iam");
    }
}
