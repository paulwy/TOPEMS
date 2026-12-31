use axum::routing::{delete, get, post, put};
use axum::Router;

use crate::middleware::permission::{require_any_permission, require_permission};
use crate::modules;
use crate::modules::iam::tenant_scope;
use crate::AppState;

const USER_READ_PERMS: &[&str] = &["iam:read", tenant_scope::TENANT_USER_READ];
const USER_WRITE_PERMS: &[&str] = &["admin:iam:write", tenant_scope::TENANT_USER_WRITE];
const USER_DELETE_PERMS: &[&str] = &["admin:iam:delete", tenant_scope::TENANT_USER_DELETE];
const ROLE_READ_PERMS: &[&str] = &["iam:read", tenant_scope::TENANT_ROLE_READ];
const ROLE_WRITE_PERMS: &[&str] = &["admin:iam:write", tenant_scope::TENANT_ROLE_WRITE];
const ROLE_DELETE_PERMS: &[&str] = &["admin:iam:delete", tenant_scope::TENANT_ROLE_DELETE];

pub fn iam_routes(state: &AppState) -> Router<AppState> {
    // 平台专属读端点：租户管理员（仅持 tenant:iam:*）继续 403。
    let read = Router::new()
        .route("/health", get(modules::iam::permission::health))
        .route(
            "/users/{user_id}/effective-permissions",
            get(modules::iam::user::get_effective_permissions),
        )
        .route(
            "/users/{user_id}/login-history",
            get(modules::iam::user::get_login_history),
        )
        .route("/access-logs", get(modules::iam::user::list_access_logs))
        .route(
            "/access-logs/user/{user_id}",
            get(modules::iam::user::get_user_access_logs),
        )
        .route(
            "/permissions",
            get(modules::iam::permission::list_permissions),
        )
        .route(
            "/user-permissions/{user_id}",
            get(modules::iam::user_permission::get_user_permissions),
        )
        .route("/positions", get(modules::iam::position::list_positions))
        .route("/positions/{id}", get(modules::iam::position::get_position))
        .route(
            "/permissions/verify",
            post(modules::iam::permission_verify::verify_permission),
        )
        .route(
            "/permissions/verify-multiple",
            post(modules::iam::permission_verify::verify_multiple_permissions),
        )
        .route(
            "/users/{user_id}/positions",
            get(modules::iam::user_position::get_user_positions),
        )
        .route(
            "/positions/{position_id}/users",
            get(modules::iam::user_position::get_position_users),
        )
        // 会话管理 / 安全设置（前端契约 /iam/auth/sessions、/password-policy、/security-settings）
        .route("/auth/sessions", get(modules::iam::auth::list_sessions))
        .route(
            "/auth/sessions/revoke-all",
            post(modules::iam::auth::revoke_all_sessions),
        )
        .route(
            "/auth/sessions/{id}",
            delete(modules::iam::auth::delete_session),
        )
        .route(
            "/auth/password-policy",
            get(modules::iam::auth::get_password_policy),
        )
        .route(
            "/auth/security-settings",
            get(modules::iam::auth::get_security_settings),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("iam:read"),
        ));

    // 租户管理员可读：用户列表/详情/角色、用户可用性检查。
    let tenant_user_read = Router::new()
        .route("/users", get(modules::iam::user::list_users))
        .route("/users/{id}", get(modules::iam::user::get_user))
        .route(
            "/users/{user_id}/permissions",
            get(modules::iam::user::get_user_permissions),
        )
        .route(
            "/users/{user_id}/roles",
            get(modules::iam::user::get_user_roles),
        )
        .route(
            "/users/{user_id}/company-scopes",
            get(modules::iam::company_scope::get_user_company_scopes),
        )
        .route(
            "/users/check-email",
            get(modules::iam::user::check_email_availability),
        )
        .route(
            "/users/check-username",
            get(modules::iam::user::check_username_availability),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(USER_READ_PERMS),
        ));

    // 租户管理员可写：建号/改资料/停用启用/分配角色。
    let tenant_user_write = Router::new()
        .route("/users", post(modules::iam::user::create_user))
        .route("/users/{id}", put(modules::iam::user::update_user))
        .route(
            "/users/{user_id}/roles/{role_id}",
            post(modules::iam::user::assign_user_role),
        )
        .route(
            "/users/{user_id}/company-scopes",
            put(modules::iam::company_scope::update_user_company_scopes),
        )
        .route(
            "/users/{id}/disable",
            post(modules::iam::user::disable_user),
        )
        .route("/users/{id}/enable", post(modules::iam::user::enable_user))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(USER_WRITE_PERMS),
        ));

    let tenant_user_delete = Router::new()
        .route("/users/{id}", delete(modules::iam::user::delete_user))
        .route(
            "/users/{user_id}/roles/{role_id}",
            delete(modules::iam::user::remove_user_role),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(USER_DELETE_PERMS),
        ));

    // 资源级 ACL 独立入口：用户例外不再复用「能改用户」的权限码。
    // 授予/撤销角色资源授予仍走角色写/删权限；用户例外单独用
    // iam:resource_acl:write / delete。
    // 口径修正（2026-12-30）：iam:* 是平台码前缀，tenant_admin 默认码集按
    // 20261210150000 已排除全部 iam:*（20261210160000 亦回收了历史 3 个
    // resource_acl 码），所以这两组端点对租户管理员是 403，只有平台管理员可用；
    // 旧注释「租户管理员默认持有」已过期。租户域对齐菜单见迁移 20261230092258。
    let resource_acl_write = Router::new()
        .route(
            "/users/{user_id}/resource-permissions",
            put(modules::iam::resource_permission::set_user_resource_exception),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("iam:resource_acl:write"),
        ));

    let resource_acl_delete = Router::new()
        .route(
            "/users/{user_id}/resource-permissions",
            delete(modules::iam::resource_permission::remove_user_resource_exception),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("iam:resource_acl:delete"),
        ));

    // 资源级 ACL 只读入口：授权查询 / 按资源反查。
    // 作用域与写路径同源：平台管理员全量，租户管理员收敛到本租户。
    let resource_acl_read = Router::new()
        .route(
            "/roles/{id}/resource-permissions",
            get(modules::iam::resource_permission::list_role_resource_permissions),
        )
        .route(
            "/users/{user_id}/resource-permissions",
            get(modules::iam::resource_permission::list_user_resource_permissions),
        )
        .route(
            "/resource-permissions",
            get(modules::iam::resource_permission::list_resource_permissions),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("iam:resource_acl:read"),
        ));

    // 租户角色读：列表/详情/已授权限 + 可授权限目录（仅返回操作者自身权限集）。
    let tenant_role_read = Router::new()
        .route("/roles", get(modules::iam::role::list_roles))
        .route("/roles/{id}", get(modules::iam::role::get_role))
        .route(
            "/roles/{id}/permissions",
            get(modules::iam::role::get_role_permissions),
        )
        .route(
            "/permissions/grantable",
            get(modules::iam::permission::list_grantable_permissions),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(ROLE_READ_PERMS),
        ));

    let tenant_role_write = Router::new()
        .route("/roles", post(modules::iam::role::create_role))
        .route("/roles/{id}", put(modules::iam::role::update_role))
        .route(
            "/roles/{id}/permissions",
            post(modules::iam::role::add_role_permission),
        )
        .route(
            "/roles/{id}/resource-permissions",
            post(modules::iam::resource_permission::grant_role_resource_permissions),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(ROLE_WRITE_PERMS),
        ));

    let tenant_role_delete = Router::new()
        .route("/roles/{id}", delete(modules::iam::role::delete_role))
        .route(
            "/roles/{id}/permissions/{permission_id}",
            delete(modules::iam::role::remove_role_permission),
        )
        .route(
            "/roles/{id}/resource-permissions",
            delete(modules::iam::resource_permission::revoke_role_resource_permissions),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(ROLE_DELETE_PERMS),
        ));

    // 重置他人密码：平台管理员与租户管理员共用入口，作用域与目标校验在 handler 内。
    // 目标为超管、跨租户成员一律 403/404；重置后置 must_change_password=true 并吊销会话。
    let user_password_reset = Router::new()
        .route(
            "/users/{id}/password/reset",
            put(modules::iam::user::reset_user_password),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_any_permission(USER_WRITE_PERMS),
        ));

    // 平台专属写端点：租户管理员继续 403。
    let write = Router::new()
        .route(
            "/users/batch-delete",
            post(modules::iam::user::batch_delete_users),
        )
        .route(
            "/users/batch-update",
            put(modules::iam::user::batch_update_users),
        )
        // 管理员为他人重置密码仍限平台管理员；本人改密走 /users/me/password。
        .route(
            "/users/{id}/password",
            put(modules::iam::user::change_password),
        )
        .route("/access-logs", post(modules::iam::user::create_access_log))
        // 前端 PermissionManagementPage createPermission：POST /permissions（契约兜底 stub）
        .route(
            "/permissions",
            post(modules::iam::permission::create_permission),
        )
        .route(
            "/permissions/{id}",
            put(modules::iam::permission::update_permission),
        )
        .route(
            "/user-permissions/{user_id}",
            put(modules::iam::user_permission::update_user_permissions),
        )
        .route("/positions", post(modules::iam::position::create_position))
        .route(
            "/positions/{id}",
            put(modules::iam::position::update_position),
        )
        .route(
            "/permissions/check-resource",
            post(modules::iam::permission_verify::check_resource_permission),
        )
        .route(
            "/users/{user_id}/positions",
            post(modules::iam::user_position::assign_position),
        )
        .route(
            "/users/batch-positions",
            post(modules::iam::user_position::batch_assign_positions),
        )
        .route(
            "/users/{user_id}/positions/{position_id}",
            delete(modules::iam::user_position::unassign_position),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("admin:iam:write"),
        ));

    // 平台专属删除端点。
    let delete_routes = Router::new()
        .route(
            "/permissions/{id}",
            delete(modules::iam::permission::delete_permission),
        )
        .route(
            "/positions/{id}",
            delete(modules::iam::position::delete_position),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("admin:iam:delete"),
        ));

    // P1-5 自服务路由组：只操作「当前登录人自己」（身份一律取自 Claims.sub，不接受
    // body/路径指定他人）。全局 auth_middleware 已校验登录并注入 Claims，故此处不再叠加
    // iam:read / admin:iam:write 管理权限层——普通登录用户即可访问；未带有效 token 由
    // auth_middleware 返回 401。管理类端点（增删改他人、角色/权限/岗位管理）仍在 read/write/delete 层。
    let me = Router::new()
        .route("/users/me", get(modules::iam::user::get_current_user))
        .route(
            "/users/me/permissions",
            get(modules::iam::user::get_my_permissions),
        )
        .route(
            "/users/me/preferences",
            get(modules::iam::user::get_preferences),
        )
        .route(
            "/permissions/my-permissions",
            get(modules::iam::permission_verify::get_my_permissions),
        )
        .route("/users/me", put(modules::iam::user::update_current_user))
        .route(
            "/users/me/permissions/check",
            post(modules::iam::user::check_my_permission),
        )
        .route(
            "/users/me/password",
            post(modules::iam::user::change_my_password),
        )
        .route(
            "/users/me/avatar",
            post(modules::iam::user::update_my_avatar),
        )
        .route(
            "/users/me/preferences",
            put(modules::iam::user::update_preferences),
        );

    Router::new().nest(
        "/iam",
        read.merge(me)
            .merge(write)
            .merge(user_password_reset)
            .merge(delete_routes)
            .merge(tenant_user_read)
            .merge(tenant_user_write)
            .merge(tenant_user_delete)
            .merge(resource_acl_write)
            .merge(resource_acl_delete)
            .merge(resource_acl_read)
            .merge(tenant_role_read)
            .merge(tenant_role_write)
            .merge(tenant_role_delete),
    )
}
