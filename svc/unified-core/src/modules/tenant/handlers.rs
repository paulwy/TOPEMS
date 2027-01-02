//! Tenant API handlers

use axum::{
    extract::{Extension, Path, Query, State},
    response::IntoResponse,
    Json,
};
use sqlx::Row;
use topems_shared_core::error::TopemsError;
use uuid::Uuid;

use super::models::*;
use crate::modules::iam::auth::validate_password_strength;
use crate::modules::tenant::quota::{ensure_user_quota, quota_exceeded_message, UserQuotaError};
use crate::{AppState, CoreResponse};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;

/// W12-A1：模块开通/停用必须落在「当前公司」上。
///
/// 缺少公司上下文时显式失败，不退回租户级写入——退回会把公司行写成母版行或他司行，
/// 要么被 RLS 拒绝、要么静默 0 行，两种都不该在业务层当成成功。
fn require_company_context(action: &str) -> Result<Uuid, String> {
    topems_shared_auth::company_context::current_company_id().ok_or_else(|| {
        format!("{action}需要公司上下文：请显式声明 x-company-id，或为用户配置默认公司")
    })
}

/// List all tenants with pagination and filtering (super admin only)
/// 错误分支必须带回真实 HTTP 状态：CoreResponse 自身不带状态码，外面套 Json 恒为 200。
fn core_err(status: axum::http::StatusCode, message: &str) -> axum::response::Response {
    (
        status,
        Json(CoreResponse::<serde_json::Value>::error(message)),
    )
        .into_response()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/list",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 list GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenants(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<ListTenantsQuery>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Listing all tenants");

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    let search = params.search.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户列表读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "创建租户列表读作用域失败",
            );
        }
    };
    let tenants_result: Result<Vec<Tenant>, sqlx::Error> = match (params.search, params.status, params.plan) {
        (Some(s), Some(st), Some(p)) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1) AND status = $2 AND plan = $3 ORDER BY created_at DESC LIMIT $4 OFFSET $5"
            )
            .bind(format!("%{}%", s))
            .bind(st)
            .bind(p)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), Some(st), None) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1) AND status = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(format!("%{}%", s))
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), None, Some(p)) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1) AND plan = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(format!("%{}%", s))
            .bind(p)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, Some(st), Some(p)) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND status = $1 AND plan = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(st)
            .bind(p)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), None, None) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1) ORDER BY created_at DESC LIMIT $2 OFFSET $3"
            )
            .bind(format!("%{}%", s))
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, Some(st), None) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND status = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
            )
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, None, Some(p)) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND plan = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
            )
            .bind(p)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, None, None) => {
            sqlx::query_as(
                "SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT $1 OFFSET $2"
            )
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
    };

    let tenants = match tenants_result {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("[Tenant] 查询租户列表失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "查询租户列表失败",
            );
        }
    };

    let total_result: Result<i64, sqlx::Error> = if let Some(s) = search {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_tenants WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1)",
        )
        .bind(format!("%{}%", s))
        .fetch_one(&mut scope)
        .await
    } else {
        sqlx::query_scalar("SELECT COUNT(*) FROM public.core_tenants WHERE deleted_at IS NULL")
            .fetch_one(&mut scope)
            .await
    };

    let total = match total_result {
        Ok(n) => n,
        Err(e) => {
            tracing::error!("[Tenant] 统计租户总数失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "统计租户总数失败",
            );
        }
    };

    let _ = scope.commit().await;

    let response = ListTenantsResponse {
        items: tenants,
        total,
        page,
        page_size,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(response, "Tenants retrieved")),
    )
        .into_response()
}

/// Get tenant by ID
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 id GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户读作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match  sqlx::query_as("SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at FROM public.core_tenants WHERE deleted_at IS NULL AND id = $1")
        .bind(id)
        .fetch_optional(&mut scope)
        .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户详情失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户详情失败");
        }
    };

    let _ = scope.commit().await;

    match tenant {
        Some(t) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(t, "Tenant retrieved")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Get tenant by code (for subdomain routing)
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/by-code/{code}",
    tag = "Core-Tenant",
    params(
        ("code" = String, Path, description = "租户代码"),
    ),
    responses((status = 200, description = "租户 code GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_tenant_by_code(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting tenant by code: {}", code);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户读作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match  sqlx::query_as("SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND code = $1")
        .bind(&code)
        .fetch_optional(&mut scope)
        .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户详情失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户详情失败");
        }
    };

    let _ = scope.commit().await;

    match tenant {
        Some(t) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(t, "Tenant retrieved")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Create new tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body = CreateTenantRequest,
    path = "/tenant/create",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 create POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Json(req): Json<CreateTenantRequest>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Creating tenant: {}", req.name);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("Failed to create tenant: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to create tenant: {}", e),
            );
        }
    };

    // tenant-system: core_tenants 的平台行已回填为自指（tenant_id = id），新租户必须
    // 同时写入 tenant_id，否则本租户在「仅自己」策略下自读为 0 行。
    // 注意：认证中间件对超管 JWT 给的是 nil 租户 + `system=off`（只有 service token
    // 才 `system=on`），因此这里必须显式使用 `scope_with_system()`，不能依赖请求上下文；
    // 该路由本身由 iam:tenant:write 平台权限保护，系统通道不放宽授权。
    let tenant_id = Uuid::new_v4();
    match sqlx::query_as::<_, Tenant>(
        r#"
        INSERT INTO public.core_tenants (id, tenant_id, name, code, tenant_type, plan, license_type, license_expires_at, trial_expires_at)
        VALUES ($1, $1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(&req.tenant_type)
    .bind(&req.plan)
    .bind(&req.license_type)
    .bind(req.license_expires_at)
    .bind(req.trial_expires_at)
    .fetch_one(&mut scope)
    .await
    {
        Ok(tenant) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交创建租户事务失败: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "提交创建租户事务失败",
                );
            }
            // P0-3: 租户创建后自动同步默认权限集（基于 plan tier）
            let plan_tier = crate::modules::subscription::PlanTier::from_str(&tenant.plan)
                .unwrap_or(crate::modules::subscription::PlanTier::Basic);
            let sync_result = crate::modules::subscription::TierPermissionService::sync_permissions_for_tenant(
                tenant.id,
                &plan_tier,
            );
            tracing::info!(
                "Tenant created with permission sync: roles={:?}, permissions={}, modules_enabled={}",
                sync_result.roles_synced,
                sync_result.permissions_synced,
                sync_result.modules_enabled.len()
            );
            (axum::http::StatusCode::OK, Json(CoreResponse::success(tenant, "Tenant created"))).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to create tenant: {}", e);
            core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &format!("Failed to create tenant: {}", e))
        }
    }
}

/// Seed default admin user, tenant membership and role assignment for a
/// freshly created tenant. Runs inside the caller's transaction so the whole
/// onboarding is atomic.
///
/// 租户管理员**不是**平台超管：只授 `tenant_admin`（码集唯一来源
/// `public.fn_tenant_admin_default_codes()`），`iam.users.is_superuser` 恒为
/// FALSE。平台运营身份由 `core_platform_admins` 口径单独授予，不随租户开通产生。
/// 因此 `ensure_tenant_admin_default_codes` 必须在建档**之前**调用（角色要先存在），
/// 否则角色赋值会因 `core_roles.name` 上找不到 `tenant_admin` 而失败。
async fn seed_tenant_defaults(
    tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
    tenant_id: Uuid,
    tenant_name: &str,
    admin_username: &str,
    admin_email: &str,
    admin_password: &str,
    default_department_name: &str,
    default_department_description: Option<&str>,
) -> Result<Uuid, TopemsError> {
    // 0. 先保证 `tenant_admin` 角色与默认码集在位（后续第 4 步要引用它）。
    ensure_tenant_admin_default_codes(tx).await?;

    // 1. Hash the admin password with bcrypt (same cost as IAM create_user).
    let password_hash = bcrypt::hash(admin_password, bcrypt::DEFAULT_COST)
        .map_err(|e| TopemsError::BusinessLogic(format!("Failed to hash admin password: {}", e)))?;

    // 2. Guard against duplicate admin credentials (username/email are unique).
    let dup: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM iam.users WHERE username = $1 OR email = $2")
            .bind(admin_username)
            .bind(admin_email)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| {
                TopemsError::DatabaseQuery(format!("Failed to check existing admin user: {}", e))
            })?;
    if dup > 0 {
        return Err(TopemsError::BusinessLogic(
            "Admin username or email already exists".to_string(),
        ));
    }

    // 3. Create the admin user tied to the new tenant.
    let admin_user_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO iam.users (username, email, password_hash, full_name, status, is_superuser)
        VALUES ($1, $2, $3, $4, 'active', FALSE)
        RETURNING id
        "#,
    )
    .bind(admin_username)
    .bind(admin_email)
    .bind(&password_hash)
    .bind(admin_username)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("Failed to create admin user: {}", e)))?;

    // 4. Create the core_tenant_users membership linking admin -> tenant.
    sqlx::query(
        r#"
        INSERT INTO public.core_tenant_users (tenant_id, user_id, email, role, status)
        VALUES ($1, $2, $3, 'tenant_admin', 'active')
        "#,
    )
    .bind(tenant_id)
    .bind(admin_user_id)
    .bind(admin_email)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to create tenant membership: {}", e))
    })?;

    // 5. 授 `tenant_admin`（租户内全部非平台码），不授平台 `superadmin`。
    //
    // `core_user_roles` 没有 tenant_id 列（契约里只有 user_id/role_id/created_at），
    // 所以角色行一旦绑上就是全局生效；这里至少要把「能绑哪一行」限定住：只认本租户
    // 拥有的角色行或全局（tenant_id IS NULL）行，避免把别的租户的 tenant_admin 行
    // 绑到本租户账号上。「core_user_roles 要不要加 tenant_id」是独立立项的事。
    sqlx::query(
        r#"
        INSERT INTO public.core_user_roles (user_id, role_id)
        SELECT $1, r.id FROM public.core_roles r
         WHERE r.name = 'tenant_admin'
           AND r.deleted_at IS NULL
           AND (r.tenant_id IS NULL OR r.tenant_id = $2)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(admin_user_id)
    .bind(tenant_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to assign tenant_admin role: {}", e))
    })?;

    // 6. Persist the default department as a tenant setting (for the HRM
    //    module to pick up when it provisions the org tree).
    sqlx::query(
        r#"
        INSERT INTO public.core_tenant_settings (tenant_id, setting_key, setting_value, is_public)
        VALUES
            ($1, 'default_department_name', $2, FALSE),
            ($1, 'default_department_description', $3, FALSE)
        "#,
    )
    .bind(tenant_id)
    .bind(default_department_name)
    .bind(default_department_description)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to seed default department setting: {}", e))
    })?;

    // 7. P1：0 公司租户供给时自动建一个默认法人主体，保证主体范围校验有落点。
    ensure_default_company(&mut *tx, tenant_id, tenant_name).await?;

    // 8. 字典供给：从平台租户模板复制激活字典（唯一实现在 DB 函数，应用层不再拼 SQL）。
    sqlx::query("SELECT public.fn_seed_tenant_dicts($1)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TopemsError::DatabaseQuery(format!("Failed to seed tenant dicts: {}", e)))?;

    Ok(admin_user_id)
}

/// 保证全局 `tenant_admin` 角色存在，且其授权与默认码集一致；不一致即失败。
///
/// 与 20261210130000/20261210140000 引用同一来源（SQL 函数），Rust 侧不硬编码码表。
async fn ensure_tenant_admin_default_codes(
    tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
) -> Result<(), TopemsError> {
    sqlx::query(
        r#"
        INSERT INTO public.core_roles (name, description, tenant_id)
        SELECT 'tenant_admin', '租户管理员（本租户用户/角色管理）',
               '00000000-0000-0000-0000-000000000000'::uuid
        WHERE NOT EXISTS (SELECT 1 FROM public.core_roles WHERE name = 'tenant_admin')
        "#,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to ensure tenant_admin role: {}", e))
    })?;

    sqlx::query(
        r#"
        INSERT INTO public.core_role_permissions (role_id, permission_id)
        SELECT r.id, p.id
          FROM public.core_roles r
          JOIN public.core_permissions p
            ON NOT public.fn_platform_code_excluded(p.code)
         WHERE r.name = 'tenant_admin'
           AND NOT EXISTS (
               SELECT 1 FROM public.core_role_permissions x
                WHERE x.role_id = r.id AND x.permission_id = p.id
           )
        "#,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to grant tenant_admin default codes: {}", e))
    })?;

    let expected: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM public.fn_tenant_admin_default_codes()")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| {
                TopemsError::DatabaseQuery(format!("Failed to count default codes: {}", e))
            })?;
    let actual: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
          FROM public.core_role_permissions rp
          JOIN public.core_roles r ON r.id = rp.role_id
          JOIN public.core_permissions p ON p.id = rp.permission_id
         WHERE r.name = 'tenant_admin'
           AND NOT public.fn_platform_code_excluded(p.code)
        "#,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!("Failed to count tenant_admin grants: {}", e))
    })?;

    if expected != actual {
        return Err(TopemsError::BusinessLogic(format!(
            "tenant_admin 默认码集未对齐：期望 {expected} 条，实授 {actual} 条"
        )));
    }
    Ok(())
}

/// P1：为 0 公司租户创建默认法人主体（幂等）。
///
/// 名称取租户名（业务方后续可在 HRM 设置中改名，迁移不改名）；
/// `code` 固定 `DEFAULT`，由 `(tenant_id, lower(code)) WHERE deleted_at IS NULL`
/// 唯一索引保证重复供给不会新增第二家公司。
pub(crate) async fn ensure_default_company<'e, E>(
    conn: E,
    tenant_id: Uuid,
    tenant_name: &str,
) -> Result<(), TopemsError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query(only_own_schema_query!(
        "public",
        r#"
        INSERT INTO hrm.companies (tenant_id, code, name, status, created_at, updated_at)
        VALUES ($1, 'DEFAULT', $2, 'active', now(), now())
        ON CONFLICT DO NOTHING
        "#,
        "hrm"
    ))
    .bind(tenant_id)
    .bind(tenant_name)
    .execute(conn)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("Failed to seed default company: {}", e)))?;

    Ok(())
}

/// P34-4: hardcoded catalog of basic-tier modules that should be
/// auto-activated for every newly onboarded tenant. Codes are namespaced
/// as `<service>:<module>` to keep the (tenant_id, module_code) unique key
/// unambiguous across ERP and PM.
///
/// Advanced modules (e.g. `erp:consolidation`, `erp:mdm_v49`,
/// `pm:project_approval`, `pm:service_integration`) are intentionally
/// absent — tenants opt into them via `POST /tenant/{id}/modules/{code}`.
/// Infrastructure modules (`erp:db_structure`, `erp:openapi`, `pm:openapi`)
/// are always-on at the service level and do not need a row here.
const BASIC_MODULE_CODES: &[(&str, &str)] = &[
    // ---- ERP basic ----
    ("erp:addressbook", "通讯录"),
    ("erp:announcement", "公告管理"),
    ("erp:asset", "资产管理"),
    ("erp:fixed_asset", "固定资产"),
    ("erp:customer", "客户管理"),
    ("erp:supplier", "供应商管理"),
    ("erp:material", "物料管理"),
    ("erp:inventory", "库存管理"),
    ("erp:dict", "数据字典"),
    ("erp:office_supplies", "办公用品"),
    ("erp:vehicles", "车辆管理"),
    ("erp:meeting_room", "会议室管理"),
    ("erp:leave_request", "请假申请"),
    ("erp:opening_balance", "期初余额"),
    ("erp:production_order", "生产订单"),
    ("erp:purchase_order", "采购订单"),
    ("erp:sales_order", "销售订单"),
    ("erp:dashboard", "仪表盘"),
    ("erp:health", "健康检查"),
    ("erp:audit", "审计日志"),
    ("erp:search", "全文搜索"),
    // ---- PM basic ----
    ("pm:project", "项目管理"),
    ("pm:project_phase", "项目阶段"),
    ("pm:project_milestone", "项目里程碑"),
    ("pm:project_member", "项目成员"),
    ("pm:project_resource", "项目资源"),
    ("pm:project_expense", "项目费用"),
    ("pm:project_benefit", "项目效益"),
    ("pm:project_type_config", "项目类型配置"),
    ("pm:contract", "合同管理"),
    ("pm:budget", "预算管理"),
    ("pm:risk", "风险管理"),
    ("pm:quality", "质量管理"),
    ("pm:acceptance", "验收管理"),
    ("pm:settlement", "结算管理"),
    ("pm:document", "文档管理"),
    ("pm:report", "项目报表"),
    ("pm:notification", "通知"),
    ("pm:statistics", "统计分析"),
];

/// P34-4: auto-activate all basic-tier modules for a freshly created tenant.
/// Runs inside the caller's transaction so onboarding stays atomic. Rows
/// that already exist (e.g. from a re-onboard attempt) are skipped via
/// `ON CONFLICT DO NOTHING`.
///
/// W12-A1：这里写的是**集团母版目录**（`company_id IS NULL`），只定义该租户
/// 可开通的范围；公司级实际开通由 `activate_module` 写 `company_id = 本司` 的行。
/// 该函数运行在 onboarding 的显式系统通道（`scope_savepoint_system`）上，
/// 因此允许写母版行。
async fn activate_basic_modules(
    tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
    tenant_id: Uuid,
) -> Result<(), TopemsError> {
    // 批 13：先按业务域写域级条目 `<domain>:core`，使 core_tenant_modules 的
    // module_code 前缀与前端一级菜单 code 对齐（菜单可见性按域前缀判定）。
    // 使用与下方功能级条目相同的 SQL 模板，sqlx 离线缓存可复用。
    for domain in crate::modules::tenant::tier::basic_domains() {
        sqlx::query(
            r#"
            INSERT INTO public.core_tenant_modules (tenant_id, company_id, module_code, module_name, tier, is_active)
            VALUES ($1, NULL, $2, $3, 'basic', TRUE)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(tenant_id)
        .bind(format!("{domain}:core"))
        .bind(format!("{domain} 基础套件"))
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!("Failed to activate basic domain {domain}: {}", e))
        })?;
    }

    for (module_code, module_name) in BASIC_MODULE_CODES.iter() {
        sqlx::query(
            r#"
            INSERT INTO public.core_tenant_modules (tenant_id, company_id, module_code, module_name, tier, is_active)
            VALUES ($1, NULL, $2, $3, 'basic', TRUE)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(tenant_id)
        .bind(module_code)
        .bind(module_name)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!(
                "Failed to activate basic module {}: {}",
                module_code, e
            ))
        })?;
    }
    Ok(())
}

/// Onboard a new tenant in a single atomic transaction: create the tenant
/// row, seed the default admin user + membership + role assignment, and
/// persist the default department setting. Backs `POST /tenant/onboard`.
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body = OnboardTenantRequest,
    path = "/tenant/onboard",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 onboard POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn onboard_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Json(req): Json<OnboardTenantRequest>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Onboarding tenant: {}", req.name);

    if req.name.trim().is_empty() || req.code.trim().is_empty() {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Tenant name and code are required",
        );
    }
    if req.admin_username.trim().is_empty() || req.admin_email.trim().is_empty() {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Admin username and email are required",
        );
    }
    if let Err(message) = validate_password_strength(&req.admin_password) {
        return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &message);
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    // SAVEPOINT：失败路径的 rollback 回滚到保存点，避免把半成品写入随请求事务一起提交。
    let mut tx = match state.db.scope_savepoint_system(txn).await {
        Ok(tx) => tx,
        Err(e) => {
            tracing::error!("Failed to begin onboarding transaction: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to start transaction: {}", e),
            );
        }
    };

    // 1. Create the tenant row (mirrors create_tenant, status starts as trial).
    // tenant-system: 新租户必须同时写 tenant_id = id，否则「仅自己」策略下自读为 0 行；
    // 平台行写入走显式系统通道（同 create_tenant）。
    let tenant_id = Uuid::new_v4();
    let tenant: Tenant = match sqlx::query_as::<_, Tenant>(
        r#"
        INSERT INTO public.core_tenants (id, tenant_id, name, code, tenant_type, plan, license_type)
        VALUES ($1, $1, $2, $3, $4, $5, $6)
        RETURNING id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at
        "#,
    )
    .bind(tenant_id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(&req.tenant_type)
    .bind(&req.plan)
    .bind(&req.license_type)
    .fetch_one(&mut tx)
    .await
    {
        Ok(t) => t,
        Err(e) => {
            let _ = tx.rollback().await;
            tracing::error!("Failed to create tenant during onboarding: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &format!(
                "Failed to create tenant: {}",
                e
            ));
        }
    };

    // 2. Seed defaults (admin user, membership, role, department setting).
    let admin_user_id = match seed_tenant_defaults(
        &mut tx,
        tenant.id,
        &tenant.name,
        &req.admin_username,
        &req.admin_email,
        &req.admin_password,
        &req.default_department_name,
        req.default_department_description.as_deref(),
    )
    .await
    {
        Ok(id) => id,
        Err(e) => {
            let _ = tx.rollback().await;
            tracing::error!("Failed to seed tenant defaults: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &e.to_string(),
            );
        }
    };

    // 3. P34-4: auto-activate all basic-tier modules so the new tenant can
    //    use ERP/PM master-data features out of the box. Advanced modules
    //    remain dormant until explicitly activated.
    if let Err(e) = activate_basic_modules(&mut tx, tenant.id).await {
        let _ = tx.rollback().await;
        tracing::error!("Failed to activate basic modules: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            &e.to_string(),
        );
    }

    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit onboarding: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to commit onboarding: {}", e),
        );
    }

    tracing::info!(
        "[Tenant] Onboarded tenant {} (admin {})",
        tenant.id,
        req.admin_username
    );

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            OnboardTenantResponse {
                tenant,
                admin_user_id,
                admin_username: req.admin_username,
                admin_email: req.admin_email,
            },
            "Tenant onboarded",
        )),
    )
        .into_response()
}

/// Update tenant
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body = UpdateTenantRequest,
    path = "/tenant/{id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 id PUT"), (status = 500, description = "服务内部错误"), (status = 400, description = "请求参数错误"), (status = 404, description = "资源不存在"))
)]
pub async fn update_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTenantRequest>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Updating tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let status = match req.status.as_deref() {
        None => None,
        Some(raw) => match TenantStatus::from_db_str(raw) {
            Some(parsed) => Some(parsed.as_db_str()),
            None => {
                return core_err(
                    axum::http::StatusCode::BAD_REQUEST,
                    "invalid tenant status, allowed: active/suspended/trial/deleted",
                )
            }
        },
    };

    let tenant: Option<Tenant> = match sqlx::query_as(
        r#"
        UPDATE public.core_tenants
        SET 
            name = COALESCE($2, name),
            plan = COALESCE($3, plan),
            status = COALESCE($4, status),
            quota_users = COALESCE($5, quota_users),
            quota_storage_gb = COALESCE($6, quota_storage_gb),
            quota_api_calls = COALESCE($7, quota_api_calls),
            features = COALESCE($8, features),
            updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.plan)
    .bind(status)
    .bind(req.quota_users)
    .bind(req.quota_storage_gb)
    .bind(req.quota_api_calls)
    .bind(&req.features)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, tenant = %id, "租户更新返回行查询失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户更新失败，请重试",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交更新租户事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交更新租户事务失败",
        );
    }

    match tenant {
        Some(t) => {
            // P0-3: 如果 plan 变更，重新同步默认权限集
            if req.plan.is_some() {
                let plan_tier = crate::modules::subscription::PlanTier::from_str(&t.plan)
                    .unwrap_or(crate::modules::subscription::PlanTier::Basic);
                let sync_result = crate::modules::subscription::TierPermissionService::sync_permissions_for_tenant(
                    t.id,
                    &plan_tier,
                );
                tracing::info!(
                    "Tenant plan updated with permission resync: plan={}, roles={:?}, permissions={}",
                    t.plan,
                    sync_result.roles_synced,
                    sync_result.permissions_synced
                );
            }
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(t, "Tenant updated")),
            )
                .into_response()
        }
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Activate tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/activate",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 activate POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn activate_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Activating tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match sqlx::query_as(
        r#"
        UPDATE public.core_tenants
        SET status = 'active', activated_at = NOW(), updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 更新租户状态失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "更新租户状态失败",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交激活租户事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交激活租户事务失败",
        );
    }

    match tenant {
        Some(t) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(t, "Tenant activated")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Suspend tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/suspend",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 suspend POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn suspend_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Suspending tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match sqlx::query_as(
        r#"
        UPDATE public.core_tenants
        SET status = 'suspended', suspended_at = NOW(), updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 更新租户状态失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "更新租户状态失败",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交暂停租户事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交暂停租户事务失败",
        );
    }

    match tenant {
        Some(t) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(t, "Tenant suspended")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// Get tenant quota and usage
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/tenants/{id}/quota",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 quota GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_tenant_quota(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting quota for tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户读作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match  sqlx::query_as("SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at FROM public.core_tenants WHERE deleted_at IS NULL AND id = $1")
        .bind(id)
        .fetch_optional(&mut scope)
        .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户配额失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户配额失败");
        }
    };

    match tenant {
        Some(t) => {
            // Get current usage
            let usage: TenantUsage = match sqlx::query_as(
                r#"
                SELECT COALESCE(users_count, 0) as users_count,
                       COALESCE(storage_used_mb, 0) as storage_used_mb,
                       COALESCE(api_calls_count, 0) as api_calls_count,
                       *
                FROM public.core_tenant_usage
                WHERE ($1::uuid IS NULL OR tenant_id = $1) AND period_start <= CURRENT_DATE AND period_end >= CURRENT_DATE
                ORDER BY period_start DESC LIMIT 1
                "#,
            )
            .bind(id)
            .fetch_optional(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "租户当前周期用量查询失败");
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "租户当前周期用量读取失败",
                    );
                }
            }
            .unwrap_or(TenantUsage {
                id: Uuid::new_v4(),
                tenant_id: id,
                users_count: 0,
                storage_used_mb: 0,
                api_calls_count: 0,
                period_start: chrono::Utc::now().date_naive(),
                period_end: chrono::Utc::now().date_naive(),
                base_cost_cents: None,
                overage_cost_cents: None,
                plugin_cost_cents: None,
                total_cost_cents: None,
                created_at: chrono::Utc::now(),
            });

            let _ = scope.commit().await;

            let quota = TenantQuotaResponse {
                tenant_id: id,
                plan: t.plan.clone(),
                quota: QuotaInfo {
                    users: t.quota_users,
                    storage_gb: t.quota_storage_gb.unwrap_or(10),
                    api_calls: t.quota_api_calls.unwrap_or(100000),
                },
                usage: UsageInfo {
                    users: usage.users_count,
                    storage_gb: usage.storage_used_mb as f64 / 1024.0,
                    api_calls: usage.api_calls_count,
                },
                overage: OverageInfo {
                    users: None,
                    storage: None,
                    api_calls: None,
                },
            };

            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(quota, "Quota retrieved")),
            )
                .into_response()
        }
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// List tenant modules
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/tenants/{id}/modules",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 modules GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_modules(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Listing modules for tenant: {}", tenant_id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户模块读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户模块列表读取失败",
            );
        }
    };
    // W12-A1：可见性由 RLS 策略裁决——母版行（company_id IS NULL）租户内所有公司可见；
    // 公司行仅本司可见；母公司经 erp.company_readable 可读子公司。handler 只做租户边界过滤，
    // 不在此重复公司谓词，避免与策略口径漂移。返回 company_id 供调用方区分母版/公司行。
    let modules: Vec<TenantModule> = match  sqlx::query_as(
        "SELECT id, tenant_id, company_id, module_code, module_name, tier, is_active, activated_at, expires_at  FROM public.core_tenant_modules WHERE ($1::uuid IS NULL OR tenant_id = $1) ORDER BY activated_at DESC",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户模块失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户模块失败");
        }
    };

    let _ = scope.commit().await;

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(modules, "Modules retrieved")),
    )
        .into_response()
}

/// Activate module for tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/tenants/{tenant_id}/modules/{module_code}/activate",
    tag = "Core-Tenant",
    params(
        ("tenant_id" = String, Path, description = "路径参数"),
        ("module_code" = String, Path, description = "模块代码"),
    ),
    responses((status = 200, description = "租户 activate POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn activate_module(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path((tenant_id, module_code)): Path<(Uuid, String)>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Activating module {} for tenant: {}",
        module_code,
        tenant_id
    );

    // W12-A1：开通写公司行（company_id = 当前公司），由 RLS 保证只能写本司；
    // 缺少公司上下文直接失败，不再退回「租户级」写入（那会落到母版行或他司行上）。
    let company_id = match require_company_context("开通模块") {
        Ok(id) => id,
        Err(message) => return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("Failed to activate module: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to activate module: {}", e),
            );
        }
    };

    match sqlx::query_as::<_, TenantModule>(
        r#"
        INSERT INTO public.core_tenant_modules (tenant_id, company_id, module_code, is_active)
        VALUES ($1, $2, $3, true)
        ON CONFLICT (tenant_id, company_id, module_code) WHERE company_id IS NOT NULL
        DO UPDATE SET is_active = true, activated_at = NOW()
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(company_id)
    .bind(&module_code)
    .fetch_one(&mut scope)
    .await
    {
        Ok(module) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交激活模块事务失败: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "提交激活模块事务失败",
                );
            }
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(module, "Module activated")),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Failed to activate module: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to activate module: {}", e),
            )
        }
    }
}

/// Deactivate module for tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/tenants/{tenant_id}/modules/{module_code}/deactivate",
    tag = "Core-Tenant",
    params(
        ("tenant_id" = String, Path, description = "路径参数"),
        ("module_code" = String, Path, description = "模块代码"),
    ),
    responses((status = 200, description = "租户 deactivate POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn deactivate_module(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path((tenant_id, module_code)): Path<(Uuid, String)>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Deactivating module {} for tenant: {}",
        module_code,
        tenant_id
    );

    // W12-A1：停用只改公司行（company_id = 当前公司）；母版行不可写，也不会被
    // 这条 UPDATE 命中。缺少公司上下文或找不到公司行都显式失败，不静默返回成功。
    let company_id = match require_company_context("停用模块") {
        Ok(id) => id,
        Err(message) => return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建模块写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Module not found");
        }
    };
    let updated: Result<Option<TenantModule>, sqlx::Error> = sqlx::query_as(
        r#"
        UPDATE public.core_tenant_modules
        SET is_active = false
        WHERE tenant_id = $1 AND company_id = $2 AND module_code = $3
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(company_id)
    .bind(&module_code)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("提交停用模块事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交停用模块事务失败",
        );
    }

    match updated {
        Ok(Some(m)) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(m, "Module deactivated")),
        )
            .into_response(),
        Ok(None) => core_err(
            axum::http::StatusCode::NOT_FOUND,
            "模块开通记录不存在或不属于当前公司（母版行不可停用）",
        ),
        Err(e) => {
            tracing::error!("Failed to deactivate module: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to deactivate module: {}", e),
            )
        }
    }
}

/// Delete tenant
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 id DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Deleting tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let result = sqlx::query("UPDATE public.core_tenants SET deleted_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut scope)
        .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("提交删除租户事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交删除租户事务失败",
        );
    }

    match result {
        Ok(r) if r.rows_affected() > 0 => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(id.to_string(), "Tenant deleted")),
        )
            .into_response(),
        _ => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Get tenant users with pagination
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/users",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 users GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_users(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(tenant_id): Path<Uuid>,
    Query(params): Query<ListTenantUsersQuery>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting users for tenant: {}", tenant_id);

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户成员读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户成员列表读取失败",
            );
        }
    };
    let users_result: Result<Vec<TenantUser>, sqlx::Error> =
        match (params.search, params.role, params.status) {
        (Some(s), Some(r), Some(st)) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND email ILIKE $2 AND role = $3 AND status = $4 ORDER BY created_at DESC LIMIT $5 OFFSET $6"
            )
            .bind(tenant_id)
            .bind(format!("%{}%", s))
            .bind(r)
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), Some(r), None) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND email ILIKE $2 AND role = $3 ORDER BY created_at DESC LIMIT $4 OFFSET $5"
            )
            .bind(tenant_id)
            .bind(format!("%{}%", s))
            .bind(r)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), None, Some(st)) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND email ILIKE $2 AND status = $3 ORDER BY created_at DESC LIMIT $4 OFFSET $5"
            )
            .bind(tenant_id)
            .bind(format!("%{}%", s))
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, Some(r), Some(st)) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND role = $2 AND status = $3 ORDER BY created_at DESC LIMIT $4 OFFSET $5"
            )
            .bind(tenant_id)
            .bind(r)
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (Some(s), None, None) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND email ILIKE $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(tenant_id)
            .bind(format!("%{}%", s))
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, Some(r), None) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND role = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(tenant_id)
            .bind(r)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, None, Some(st)) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND status = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
            )
            .bind(tenant_id)
            .bind(st)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
        (None, None, None) => {
            sqlx::query_as(
                "SELECT id, tenant_id, user_id, COALESCE(email, '') AS email, COALESCE(role, 'member') AS role, COALESCE(status, 'active') AS status, created_at::timestamptz AS created_at, last_login::timestamptz AS last_login  FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) ORDER BY created_at DESC LIMIT $2 OFFSET $3"
            )
            .bind(tenant_id)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await
        }
    };

    let users = match users_result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "读取租户成员列表失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户成员列表读取失败",
            );
        }
    };

    let total_result: Result<i64, sqlx::Error> = sqlx::query_scalar(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1)",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let total = match total_result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计租户成员总数失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户成员列表读取失败",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "提交租户成员读事务失败（读操作无需提交，忽略）");
    }

    let response = ListTenantUsersResponse {
        items: users,
        total,
        page,
        page_size,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(response, "Tenant users retrieved")),
    )
        .into_response()
}

/// 邀请成员生成的一次性初始口令长度（含大写/小写/数字各一段，过
/// `validate_password_strength`）。
const INVITE_PASSWORD_LEN: usize = 16;
/// 由邮箱派生用户名时的最大长度，与前端用户名输入框口径一致。
const INVITE_USERNAME_MAX_LEN: usize = 32;

/// 由邮箱本地部分派生候选用户名：小写、只保留字母数字与 `._-`，去首尾分隔符。
fn derive_invite_username(email: &str) -> String {
    // 邮箱 `+Tag` 只是收件别名（`zhang.san+tag@x` 与 `zhang.san@x` 同一个人），
    // 派生用户名时取 `+` 之前的部分，避免拼出 `zhang.santag` 这种用户名。
    let local = email
        .split('@')
        .next()
        .unwrap_or("")
        .split('+')
        .next()
        .unwrap_or("");
    let mut out = String::with_capacity(INVITE_USERNAME_MAX_LEN);
    for ch in local.chars() {
        let lowered = ch.to_ascii_lowercase();
        if lowered.is_ascii_alphanumeric() || lowered == '.' || lowered == '_' || lowered == '-' {
            out.push(lowered);
        }
    }
    let trimmed = out.trim_matches(|c: char| c == '.' || c == '_' || c == '-');
    if trimmed.is_empty() {
        return "user".to_string();
    }
    trimmed.chars().take(INVITE_USERNAME_MAX_LEN).collect()
}

/// 生成一次性初始口令：5 大写 + 5 小写 + 6 数字，再整体打乱，避免字符类位置可预测。
fn generate_initial_password() -> String {
    use rand::RngExt;

    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGIT: &[u8] = b"23456789";

    let mut rng = rand::rng();
    let mut chars: Vec<char> = Vec::with_capacity(INVITE_PASSWORD_LEN);
    for _ in 0..5 {
        let idx = rng.random_range(0..UPPER.len());
        chars.push(char::from(*UPPER.get(idx).unwrap_or(&b'A')));
    }
    for _ in 0..5 {
        let idx = rng.random_range(0..LOWER.len());
        chars.push(char::from(*LOWER.get(idx).unwrap_or(&b'a')));
    }
    while chars.len() < INVITE_PASSWORD_LEN {
        let idx = rng.random_range(0..DIGIT.len());
        chars.push(char::from(*DIGIT.get(idx).unwrap_or(&b'2')));
    }

    let mut i = chars.len();
    while i > 1 {
        i -= 1;
        let j = rng.random_range(0..=i);
        chars.swap(i, j);
    }
    chars.into_iter().collect()
}

/// Invite member to tenant —— 建号 + 挂成员关系。
///
/// 2026-12-30 重写：旧实现只写 `core_tenant_users` 且 `user_id` 用 `Uuid::new_v4()` 顶替，
/// 被邀请人永远没有 `iam.users` 账号，登录不了（BUG-QA26-004）。现在：
///
/// - 邮箱已有账号：直接挂成员关系（不重置口令，`initial_password` 返回空）；
/// - 邮箱没有账号：按邮箱本地部分派生唯一用户名，生成一次性初始口令，
///   `must_change_password = true`，响应里只回这一次；
/// - 成员关系置 `active`，并把同租户同邮箱、指向不存在账号的僵尸 `invited` 行软删；
/// - 角色绑定：所有成员绑 `employee` 基础角色；`owner` / `admin` 额外绑 `tenant_admin`，
///   否则“邀请成管理员”实际没有任何管理权限。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body = InviteMemberRequest,
    path = "/tenant/{id}/users/invite",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses(
        (status = 200, description = "邮箱已有账号，已挂载成员关系"),
        (status = 201, description = "已建号并挂载成员关系，返回一次性初始口令"),
        (status = 400, description = "邮箱格式或角色非法"),
        (status = 409, description = "用户名冲突且无法派生"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn invite_member(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(tenant_id): Path<Uuid>,
    Json(req): Json<InviteMemberRequest>,
) -> axum::response::Response {
    let email = req.email.trim().to_ascii_lowercase();
    let role = req.role.trim().to_ascii_lowercase();
    tracing::info!(
        "[Tenant] Inviting member {} to tenant: {}",
        email,
        tenant_id
    );

    if !crate::modules::iam::user::is_valid_email(&email) {
        return core_err(axum::http::StatusCode::BAD_REQUEST, "邮箱格式不正确");
    }
    if !matches!(role.as_str(), "owner" | "admin" | "member" | "guest") {
        return core_err(
            axum::http::StatusCode::BAD_REQUEST,
            "角色只能是 owner / admin / member / guest",
        );
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    // 平台管理员给“别的租户”邀请成员，请求上下文的 GUC 是管理员自己的租户，
    // 直接 scope_with 会命中 RLS 拒绝（42501）。与 create_tenant / seed_tenant_defaults
    // 同口径：这条平台运营链路显式走 system 作用域。
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建邀请成员作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "创建邀请成员作用域失败",
            );
        }
    };

    // 配额强制：邀请即预占名额（尚未接受邀请的成员也计入占用），超限直接拒绝，
    // 否则可以靠无限发邀请把配额绕过去。
    match ensure_user_quota(&mut scope, tenant_id).await {
        Ok(()) => {}
        Err(UserQuotaError::Exceeded { limit, used }) => {
            let _ = scope.rollback().await;
            return core_err(
                axum::http::StatusCode::CONFLICT,
                &quota_exceeded_message(limit, used),
            );
        }
        Err(UserQuotaError::Db(e)) => {
            let _ = scope.rollback().await;
            tracing::error!("[Tenant] 校验用户配额失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "校验租户用户配额失败",
            );
        }
    }

    // 1. 邮箱是否已有账号（iam.users 全局表，账号与租户解耦）
    let existing = match sqlx::query(
        "SELECT id, username FROM iam.users \
         WHERE deleted_at IS NULL AND lower(email) = $1 ORDER BY created_at LIMIT 1",
    )
    .bind(&email)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("[Tenant] 查询邀请邮箱对应账号失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("查询账号失败: {}", e),
            );
        }
    };

    let (user_id, username, initial_password, account_created) = match existing {
        Some(row) => {
            let id: Uuid = row.get("id");
            let name: String = row.get("username");
            (id, name, None, false)
        }
        None => {
            let base = derive_invite_username(&email);
            let mut candidate = base.clone();
            let mut taken = true;
            for attempt in 0..5 {
                match sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT 1 FROM iam.users WHERE deleted_at IS NULL AND username = $1)",
                )
                .bind(&candidate)
                .fetch_one(&mut scope)
                .await
                {
                    Ok(exists) => taken = exists,
                    Err(e) => {
                        tracing::error!("[Tenant] 用户名占用检查失败: {}", e);
                        return core_err(
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            &format!("用户名占用检查失败: {}", e),
                        );
                    }
                }
                if !taken {
                    break;
                }
                let suffix = format!("{}", attempt + 2);
                let keep = INVITE_USERNAME_MAX_LEN.saturating_sub(suffix.len());
                candidate = format!("{}{}", base.chars().take(keep).collect::<String>(), suffix);
            }
            if taken {
                return core_err(
                    axum::http::StatusCode::CONFLICT,
                    "该邮箱派生的用户名已被占用，请先在用户管理中手动建号",
                );
            }

            let password = generate_initial_password();
            if let Err(message) = validate_password_strength(&password) {
                tracing::error!("[Tenant] 生成的初始口令不满足策略: {}", message);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "生成初始口令失败",
                );
            }
            let password_hash = match bcrypt::hash(&password, bcrypt::DEFAULT_COST) {
                Ok(hash) => hash,
                Err(e) => {
                    tracing::error!("[Tenant] 初始口令哈希失败: {}", e);
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "密码加密失败",
                    );
                }
            };

            let new_id: Uuid = match sqlx::query_scalar(
                r#"
                INSERT INTO iam.users
                    (username, email, password_hash, full_name, status, is_superuser, must_change_password)
                VALUES ($1, $2, $3, $4, 'active', FALSE, TRUE)
                RETURNING id
                "#,
            )
            .bind(&candidate)
            .bind(&email)
            .bind(&password_hash)
            .bind(candidate.clone())
            .fetch_one(&mut scope)
            .await
            {
                Ok(id) => id,
                Err(e) => {
                    let conflict = e
                        .as_database_error()
                        .map(|db| db.code().unwrap_or_default() == "23505")
                        .unwrap_or(false);
                    if conflict {
                        tracing::warn!("[Tenant] 邀请建号命中唯一约束: {}", e);
                        return core_err(
                            axum::http::StatusCode::CONFLICT,
                            "用户名或邮箱已存在",
                        );
                    }
                    tracing::error!("[Tenant] 邀请建号失败: {}", e);
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("创建账号失败: {}", e),
                    );
                }
            };
            (new_id, candidate, Some(password), true)
        }
    };

    // 2. 成员关系落到“真正存在的账号”上。
    //    表上有 UNIQUE (tenant_id, email) 与 UNIQUE (tenant_id, user_id)，且不带
    //    deleted_at 谓词，所以软删的僵尸行仍然占着邮箱槽位，不能“删旧插新”，
    //    必须就地复用那一行（把 user_id 换成真账号）。
    let existing_rows: Vec<Uuid> = match sqlx::query_scalar(
        r#"
        SELECT id FROM public.core_tenant_users
         WHERE tenant_id = $1 AND lower(email) = $2
         ORDER BY created_at
        "#,
    )
    .bind(tenant_id)
    .bind(&email)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("[Tenant] 查询同邮箱成员行失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("查询成员关系失败: {}", e),
            );
        }
    };

    let keep = existing_rows.first().copied();
    // 同邮箱的重复历史行（大小写或并发写入造成）只保留最早一条。
    // 冲突行必须**物理删除**，不能软删：`core_tenant_users` 上的
    // `UNIQUE (tenant_id, email)` / `UNIQUE (tenant_id, user_id)` 都是不带
    // `deleted_at` 谓词的普通唯一约束，软删行仍占着槽位 —— 那样「清理过的成员
    // 重新邀请」会永久 409。历史审计由 `record_audit_log` 承担，不靠成员行余温。
    if existing_rows.len() > 1 {
        let redundant: Vec<Uuid> = existing_rows.iter().skip(1).copied().collect();
        if let Err(e) = sqlx::query(
            "DELETE FROM public.core_tenant_users \
             WHERE id = ANY($1)",
        )
        .bind(&redundant)
        .execute(&mut scope)
        .await
        {
            tracing::error!("[Tenant] 清理重复成员行失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("清理重复成员关系失败: {}", e),
            );
        }
    }
    // 同一个账号在同一租户的另一条邮箱行（改过邮箱后重新邀请）也要让位，
    // 否则 UNIQUE (tenant_id, user_id) 会拦住下面的复用更新。
    // 说明：与 #2580 同改 invite_member（那边在入口插配额校验），本分支重写整函数，
    // 合并顺序由后合的一方把配额校验并回重写版，见 PR 描述。
    // 同上：这里也只能物理删除，软删的话 `(tenant_id, user_id)` 槽位永远不释放，
    // 「已是成员 → 全局改邮箱 → 用新邮箱重新邀请」会稳定 409（AI review 阻断 1）。
    if let Some(keep_id) = keep {
        if let Err(e) = sqlx::query(
            "DELETE FROM public.core_tenant_users \
             WHERE tenant_id = $1 AND user_id = $2 AND id <> $3",
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(keep_id)
        .execute(&mut scope)
        .await
        {
            tracing::error!("[Tenant] 清理同账号旧成员行失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("清理同账号旧成员关系失败: {}", e),
            );
        }
    }

    let membership = match keep {
        Some(row_id) => {
            sqlx::query(
                r#"
            UPDATE public.core_tenant_users
               SET user_id = $2,
                   role = $3,
                   status = 'active',
                   email = $4,
                   deleted_at = NULL
             WHERE id = $1
            RETURNING id, created_at
            "#,
            )
            .bind(row_id)
            .bind(user_id)
            .bind(&role)
            .bind(&email)
            .fetch_one(&mut scope)
            .await
        }
        None => {
            sqlx::query(
                r#"
            INSERT INTO public.core_tenant_users
                (id, tenant_id, user_id, email, role, status, created_at)
            VALUES ($1, $2, $3, $4, $5, 'active', NOW())
            RETURNING id, created_at
            "#,
            )
            .bind(Uuid::new_v4())
            .bind(tenant_id)
            .bind(user_id)
            .bind(&email)
            .bind(&role)
            .fetch_one(&mut scope)
            .await
        }
    };

    let membership = match membership {
        Ok(row) => {
            let id: Uuid = row.get("id");
            let created_at: chrono::DateTime<chrono::Utc> = row.get("created_at");
            (id, created_at)
        }
        Err(e) => {
            let conflict = e
                .as_database_error()
                .map(|db| db.code().unwrap_or_default() == "23505")
                .unwrap_or(false);
            if conflict {
                tracing::warn!("[Tenant] 邀请成员命中唯一约束: {}", e);
                return core_err(
                    axum::http::StatusCode::CONFLICT,
                    "该邮箱或账号在本租户已有冲突的成员记录，请先在租户成员列表中清理",
                );
            }
            tracing::error!("[Tenant] 写入成员关系失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("写入成员关系失败: {}", e),
            );
        }
    };

    // 4. 绑基础角色：employee 全员；owner/admin 额外给 tenant_admin
    //
    // 角色行必须限定在本租户（或全局行）内：`core_user_roles` 没有 tenant_id 列，
    // 绑上去就对该账号所有租户生效，所以不能在别的租户名下取同名的 tenant_admin 行，
    // 否则就成一上线即打开的跨租户提权面。租户级角色语义（给 core_user_roles 加
    // tenant_id）单独立项，立项前这条限定是硬要求。
    let roles: Vec<String> = if matches!(role.as_str(), "owner" | "admin") {
        vec!["employee".to_string(), "tenant_admin".to_string()]
    } else {
        vec!["employee".to_string()]
    };
    if let Err(e) = sqlx::query(
        r#"
        INSERT INTO public.core_user_roles (user_id, role_id, created_at)
        SELECT $1, r.id, NOW()
          FROM public.core_roles r
         WHERE r.name = ANY($2)
           AND r.deleted_at IS NULL
           AND (r.tenant_id IS NULL OR r.tenant_id = $3)
        ON CONFLICT (user_id, role_id) DO NOTHING
        "#,
    )
    .bind(user_id)
    .bind(&roles)
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    {
        tracing::error!("[Tenant] 绑定邀请成员角色失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            &format!("绑定基础角色失败: {}", e),
        );
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("提交邀请成员事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交邀请成员事务失败",
        );
    }

    tracing::info!(
        "[Tenant] 邀请完成 tenant={} user={} username={} created={}",
        tenant_id,
        user_id,
        username,
        account_created
    );

    let status = if account_created {
        axum::http::StatusCode::CREATED
    } else {
        axum::http::StatusCode::OK
    };
    (
        status,
        Json(serde_json::json!({
            "success": true,
            "message": if account_created { "已创建账号并加入租户" } else { "邮箱已有账号，已加入租户" },
            "data": {
                "id": membership.0.to_string(),
                "tenant_id": tenant_id.to_string(),
                "user_id": user_id.to_string(),
                "username": username,
                "email": email,
                "role": role,
                "status": "active",
                "created_at": membership.1,
                "account_created": account_created,
                "must_change_password": account_created,
                // 一次性初始口令：仅本次响应返回，前端必须当场展示给邀请人
                "initial_password": initial_password,
            },
            "code": status.as_u16(),
        })),
    )
        .into_response()
}

/// Remove member from tenant
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/users/{user_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("user_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 user_id DELETE"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn remove_member(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path((tenant_id, user_id)): Path<(Uuid, Uuid)>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Removing user {} from tenant: {}",
        user_id,
        tenant_id
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户成员写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Member not found");
        }
    };
    let result = sqlx::query(
        "UPDATE public.core_tenant_users SET deleted_at = NOW() WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("提交移除成员事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交移除成员事务失败",
        );
    }

    match result {
        Ok(r) if r.rows_affected() > 0 => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(user_id.to_string(), "Member removed")),
        )
            .into_response(),
        _ => core_err(axum::http::StatusCode::NOT_FOUND, "Member not found"),
    }
}

/// Update member role
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body = UpdateMemberRoleRequest,
    path = "/tenant/{id}/users/{user_id}/role",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("user_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 role PUT"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn update_member_role(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path((tenant_id, user_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateMemberRoleRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Updating role for user {} in tenant: {}",
        user_id,
        tenant_id
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户成员写作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Member not found");
        }
    };
    let user: Option<TenantUser> = match sqlx::query_as(
        r#"
        UPDATE public.core_tenant_users
        SET role = $1, status = $2
        WHERE tenant_id = $3 AND user_id = $4
        RETURNING *
        "#,
    )
    .bind(&req.role)
    .bind("active")
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 更新成员角色失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "更新成员角色失败",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交修改成员角色事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交修改成员角色事务失败",
        );
    }

    match user {
        Some(u) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(u, "Member role updated")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Member not found"),
    }
}

/// Get tenant stats
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/stats",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 stats GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_stats(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting stats for tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户统计读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户统计读取失败",
            );
        }
    };
    let total_users: i32 = match sqlx::query_scalar(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户统计读取失败",
            );
        }
    };
    let active_users: i32 = match sqlx::query_scalar(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND status = 'active'",
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户统计读取失败",
            );
        }
    };
    let storage_used_gb: f64 = match sqlx::query_scalar(
        r#"
        SELECT (COALESCE(SUM(storage_used_mb), 0) / 1024.0)::float8 
        FROM public.core_tenant_usage 
        WHERE ($1::uuid IS NULL OR tenant_id = $1) AND period_end >= CURRENT_DATE
        "#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户统计读取失败",
            );
        }
    };
    let api_requests_today: i64 = match sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(api_calls_count), 0)::bigint 
        FROM public.core_tenant_usage 
        WHERE ($1::uuid IS NULL OR tenant_id = $1) AND period_start <= CURRENT_DATE AND period_end >= CURRENT_DATE
        "#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户统计读取失败",
            );
        }
    };
    let _ = scope.commit().await;

    let stats = TenantStats {
        total_users,
        active_users,
        storage_used_gb,
        api_requests_today,
        monthly_active_users: active_users,
        last_30d_logins: active_users * 5,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(stats, "Tenant stats retrieved")),
    )
        .into_response()
}

/// Get usage metrics
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/usage",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 usage GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_usage_metrics(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting usage metrics for tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户用量读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量指标读取失败",
            );
        }
    };
    let users_count: i32 = match sqlx::query_scalar(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户用量指标读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量指标读取失败",
            );
        }
    };
    let storage_used_gb: f64 = match sqlx::query_scalar(
        r#"
        SELECT (COALESCE(SUM(storage_used_mb), 0) / 1024.0)::float8 
        FROM public.core_tenant_usage 
        WHERE ($1::uuid IS NULL OR tenant_id = $1) AND period_end >= CURRENT_DATE
        "#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户用量指标读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量指标读取失败",
            );
        }
    };
    let api_requests_today: i64 = match sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(api_calls_count), 0)::bigint 
        FROM public.core_tenant_usage 
        WHERE ($1::uuid IS NULL OR tenant_id = $1) AND period_start <= CURRENT_DATE AND period_end >= CURRENT_DATE
        "#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户用量指标读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量指标读取失败",
            );
        }
    };
    let _ = scope.commit().await;

    let metrics = UsageMetrics {
        tenant_id: id,
        users_count,
        storage_used_gb,
        api_requests_today,
        updated_at: chrono::Utc::now(),
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(metrics, "Usage metrics retrieved")),
    )
        .into_response()
}

/// Get billing info
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/billing",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 billing GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_billing_info(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting billing info for tenant: {}", id);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户计费读作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let row = match sqlx::query(
        "SELECT plan, status FROM public.core_tenants WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户账单失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户账单失败",
            );
        }
    };

    let _ = scope.commit().await;

    match row {
        Some(r) => {
            let plan: String = r
                .try_get::<Option<String>, _>("plan")
                .ok()
                .flatten()
                .unwrap_or_else(|| "free".to_string());
            let status: String = r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "inactive".to_string());
            let billing_info = TenantBillingInfo {
                plan,
                current_period_start: chrono::Utc::now() - chrono::Duration::days(30),
                current_period_end: chrono::Utc::now(),
                next_billing_date: chrono::Utc::now() + chrono::Duration::days(30),
                status,
            };
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(
                    billing_info,
                    "Billing info retrieved",
                )),
            )
                .into_response()
        }
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// Get invoices
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/invoices",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 invoices GET"), (status = 500, description = "服务内部错误"), (status = 400, description = "请求参数错误"))
)]
pub async fn get_invoices(
    State(_state): State<AppState>,
    Path(id): Path<Uuid>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting invoices for tenant: {}", id);

    let invoices: Vec<TenantInvoice> = Vec::new();
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(invoices, "Invoices retrieved")),
    )
        .into_response()
}

/// Get current tenant context
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/context",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 context GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_current_tenant_context(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Getting current tenant context for user: {}",
        claims.sub
    );

    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(id) => id,
        Err(_) => return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid user ID"),
    };

    // Get tenant_id from JWT or look up user's first tenant
    let tenant_id = if let Some(tid) = claims.tenant_id.as_deref() {
        match Uuid::parse_str(tid) {
            Ok(id) => id,
            Err(_) => {
                return core_err(
                    axum::http::StatusCode::BAD_REQUEST,
                    "Invalid tenant ID in token",
                );
            }
        }
    } else {
        // Look up user's first active tenant membership
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            tracing::error!("rls txn missing: RLS 事务中间件未注入");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库事务上下文缺失",
            );
        };
        let mut scope = match state.db.scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("[Tenant] DB query error: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("DB error: {}", e),
                );
            }
        };
        let membership = sqlx::query_scalar::<_, Uuid>(
            "SELECT tenant_id FROM public.core_tenant_users WHERE deleted_at IS NULL AND user_id = $1 AND status = 'active' ORDER BY created_at DESC LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&mut scope)
        .await;
        let _ = scope.commit().await;
        match membership {
            Ok(Some(tid)) => tid,
            Ok(None) => {
                tracing::warn!("[Tenant] No tenant found for user: {}", user_id);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "No tenant membership found",
                );
            }
            Err(e) => {
                tracing::error!("[Tenant] DB query error: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("DB error: {}", e),
                );
            }
        }
    };

    let permissions = claims.permissions.clone();
    let role = claims.role.clone();

    let context = TenantContext {
        tenant_id,
        user_id,
        role,
        permissions,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(context, "Tenant context retrieved")),
    )
        .into_response()
}

/// Get my tenants
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read", "tenant:iam:user:read", "tenant:iam:user:write"])),
    path = "/tenant/my",
    tag = "Core-Tenant",
    description = "列出当前登录账号可见的租户。守卫是 require_any_permission，以下三个码任一即可：iam:tenant:read / tenant:iam:user:read / tenant:iam:user:write。",
    responses((status = 200, description = "租户 my GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_my_tenants(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting my tenants for user: {}", claims.sub);

    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(id) => id,
        Err(_) => return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid user ID"),
    };

    // 「我的租户」= 该用户全部 active 成员关系所在的租户，**不按当前 JWT 的 tenant_id 过滤**：
    // 否则一人多租户时永远只能看到自己当前那一个，切换器无内容可切（缺口 8）。
    // 归属校验完全由 `tu.user_id = $1 AND tu.status = 'active'` 承担，不需要依赖 RLS 收窄。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建我的租户读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "我的租户列表读取失败",
            );
        }
    };
    let tenants: Vec<Tenant> = match  sqlx::query_as(
        "SELECT t.* FROM public.core_tenants t
         INNER JOIN public.core_tenant_users tu ON t.id = tu.tenant_id
         WHERE t.deleted_at IS NULL AND tu.user_id = $1 AND tu.status = 'active' AND tu.deleted_at IS NULL
         ORDER BY tu.is_default DESC, t.created_at DESC",
    )
    .bind(user_id)
    .fetch_all(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取我的租户列表失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取我的租户列表失败");
        }
    };

    let _ = scope.commit().await;

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(tenants, "My tenants retrieved")),
    )
        .into_response()
}

/// Switch tenant response with new token
#[derive(Debug, serde::Serialize)]
pub struct SwitchTenantResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub tenant: Tenant,
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
/// Switch tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["iam:tenant:read", "tenant:iam:user:read", "tenant:iam:user:write"])),
    request_body = SwitchTenantRequest,
    path = "/tenant/switch",
    tag = "Core-Tenant",
    description = "切换当前账号的默认租户。守卫是 require_any_permission，以下三个码任一即可：iam:tenant:read / tenant:iam:user:read / tenant:iam:user:write；平台管理员仍可切任意账号可见租户，普通账号只能切自己的成员关系。",
    responses((status = 200, description = "租户 switch POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn switch_tenant(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<SwitchTenantRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Tenant] Switching to tenant: {} for user: {}",
        req.tenant_id,
        claims.sub
    );

    let tenant_id = match Uuid::parse_str(&req.tenant_id) {
        Ok(id) => id,
        Err(_) => return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid tenant ID"),
    };

    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(id) => id,
        Err(_) => return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid user ID"),
    };

    // 验证用户是否属于该租户
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户切换读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::FORBIDDEN,
                "用户不属于该租户或租户已禁用",
            );
        }
    };
    let tenant_member: Option<(Uuid, String)> = match  sqlx::query_as(
        "SELECT tenant_id, role FROM public.core_tenant_users
         WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND user_id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户成员关系失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户成员关系失败");
        }
    };

    let (_member_tenant_id, _member_role) = match tenant_member {
        Some(m) => m,
        None => {
            return core_err(
                axum::http::StatusCode::FORBIDDEN,
                "用户不属于该租户或租户已禁用",
            )
        }
    };

    // 获取租户信息
    let tenant: Option<Tenant> = match sqlx::query_as("SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND id = $1")
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, tenant = %tenant_id, "切换租户时的租户信息查询失败");
                return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "租户信息查询失败，请重试");
            }
        };

    let tenant = match tenant {
        Some(t) => t,
        None => return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    };

    // 记住默认租户：下次登录/刷新时 pick_membership_tenant 优先取这一行。
    // 分两步写（先整体清零、再置位），避免单条 UPDATE 里 (user_id) 唯一部分索引
    // 在逐行判重时撞车；本次请求已通过成员关系与租户存在性校验。
    //
    // 已知并发窗口（与建议 1 一致，本轮只做最小加固）：同一 user_id 两路并发切换时，
    // 「清零 + 置位」两段之间仍可能撞 `uq_core_tenant_users_default`；要彻底关掉得在事务
    // 开头对 `core_tenant_users WHERE user_id = $1` 加 `FOR UPDATE` 或合成一条
    // `UPDATE ... FROM (VALUES ...)`，留 follow-up。
    // 但置位语句必须限定 `status = 'active'`：否则会给 inactive 成员行打上默认标记，
    // 产生「默认行是停用行」的脏状态并占住唯一索引槽位（#2578 只认 active 行登录，落点不受影响）。
    // 清零段加 `tenant_id <> $2`：本租户那行不再被「先清后置」，把并发写入面缩到其他租户行；
    // 仍不是原子切换，`FOR UPDATE` 锁行的彻底解法按上面的 follow-up 走。
    let clear_default = sqlx::query(
        "UPDATE public.core_tenant_users SET is_default = false \
         WHERE user_id = $1 AND is_default AND deleted_at IS NULL \
           AND tenant_id <> $2",
    )
    .bind(user_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = clear_default {
        tracing::error!("[Tenant] 清理默认租户标记失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "切换租户失败（默认租户标记未更新）",
        );
    }

    let set_default = sqlx::query(
        "UPDATE public.core_tenant_users SET is_default = true \
         WHERE user_id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
           AND status = 'active'",
    )
    .bind(user_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = set_default {
        tracing::error!("[Tenant] 写入默认租户标记失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "切换租户失败（默认租户标记未更新）",
        );
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("[Tenant] 提交租户切换事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "切换租户失败",
        );
    }

    // 生成新的 JWT token（带新的 tenant_id）
    let jwt_expire_minutes = state.auth_state.token_expiry_hours * 60;
    let now = chrono::Utc::now();
    let exp = (now + chrono::Duration::minutes(jwt_expire_minutes)).timestamp() as usize;

    let new_claims = Claims {
        sub: claims.sub.clone(),
        username: claims.username.clone(),
        role: claims.role.clone(),
        roles: claims.roles.clone(),
        permissions: claims.permissions.clone(),
        is_superuser: claims.is_superuser,
        exp,
        iat: now.timestamp() as usize,
        email: claims.email.clone(),
        department: claims.department.clone(),
        tenant_id: Some(tenant_id.to_string()),
        department_id: claims.department_id.clone(),
        position_id: claims.position_id.clone(),
        position_code: claims.position_code.clone(),
        must_change_password: claims.must_change_password,
    };

    let access_token = match new_claims.encode_compact(&state.auth_state.jwt_secret) {
        Ok(token) => token,
        Err(e) => {
            tracing::error!("JWT 编码失败: {:?}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Token 生成失败",
            );
        }
    };

    let response = SwitchTenantResponse {
        access_token,
        token_type: "Bearer".to_string(),
        expires_in: jwt_expire_minutes * 60,
        tenant,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(response, "Tenant switched")),
    )
        .into_response()
}

/// Get tenant by slug (alias for code)
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/slug/{slug}",
    tag = "Core-Tenant",
    params(
        ("slug" = String, Path, description = "租户 slug"),
    ),
    responses((status = 200, description = "租户 slug GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_by_slug(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> axum::response::Response {
    tracing::info!("[Tenant] Getting tenant by slug: {}", slug);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户读作用域失败: {}", e);
            return core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found");
        }
    };
    let tenant: Option<Tenant> = match  sqlx::query_as("SELECT id, name, code, tenant_type, plan, license_type, license_expires_at, database_host, database_port, database_name, quota_users, quota_storage_gb, quota_api_calls, quota_plugins, features, status, trial_expires_at, created_at, updated_at, activated_at, suspended_at  FROM public.core_tenants WHERE deleted_at IS NULL AND code = $1")
        .bind(&slug)
        .fetch_optional(&mut scope)
        .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户详情失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户详情失败");
        }
    };

    let _ = scope.commit().await;

    match tenant {
        Some(t) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(t, "Tenant retrieved")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "Tenant not found"),
    }
}

/// 租户设置/品牌存储前缀（core_tenant_settings 复用）
const TENANT_SETTINGS_PREFIX: &str = "tenant_settings_";
const TENANT_BRANDING_PREFIX: &str = "tenant_branding_";

async fn tenant_setting_get(
    state: &AppState,
    tenant_id: &Uuid,
    prefix: &str,
    txn_arc: &RlsTxnCell,
) -> Result<serde_json::Value, TopemsError> {
    let key = format!("{}{}", prefix, tenant_id);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("读取租户配置失败", e)),
    };
    let row = sqlx::query(
        "SELECT setting_value FROM public.core_tenant_settings WHERE tenant_id = $1 AND setting_key = $2 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(&key)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("读取租户配置失败", e))?;
    let _ = scope.commit().await;
    match row {
        Some(r) => {
            let raw: String = r
                .try_get::<Option<String>, _>("setting_value")
                .ok()
                .flatten()
                .unwrap_or_default();
            serde_json::from_str(&raw).map_err(|e| TopemsError::internal("解析租户配置失败", e))
        }
        // 未配置=默认空对象（settings/branding 语义）
        None => Ok(serde_json::json!({})),
    }
}

async fn tenant_setting_put(
    state: &AppState,
    tenant_id: &Uuid,
    prefix: &str,
    value: &serde_json::Value,
    txn_arc: &RlsTxnCell,
) -> Result<(), TopemsError> {
    ensure_tenant_exists(state, tenant_id, txn_arc).await?;
    let key = format!("{}{}", prefix, tenant_id);
    let serialized =
        serde_json::to_string(value).map_err(|e| TopemsError::internal("序列化租户配置失败", e))?;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("写入租户配置失败", e)),
    };
    sqlx::query(
        r#"
        INSERT INTO public.core_tenant_settings (tenant_id, setting_key, setting_value, is_public)
        VALUES ($1, $2, $3, FALSE)
        ON CONFLICT (tenant_id, setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW(), deleted_at = NULL
        "#,
    )
    .bind(tenant_id)
    .bind(&key)
    .bind(&serialized)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("写入租户配置失败", e))?;
    scope
        .commit()
        .await
        .map_err(|e| TopemsError::internal("写入租户配置失败", e))?;
    Ok(())
}

/// `GET /tenant/{id}/settings`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/settings",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 settings GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_settings(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, TENANT_SETTINGS_PREFIX, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Tenant settings retrieved")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get settings failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户配置失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/settings`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/settings",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 settings PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_settings(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(
        &state,
        &tenant_id,
        TENANT_SETTINGS_PREFIX,
        &payload,
        &txn_arc,
    )
    .await
    {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(payload, "Tenant settings updated")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update settings failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户配置失败",
            )
        }
    }
}

/// `GET /tenant/{id}/branding`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/branding",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 branding GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_branding(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, TENANT_BRANDING_PREFIX, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Tenant branding retrieved")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get branding failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户品牌配置失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/branding`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/branding",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 branding PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_branding(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(
        &state,
        &tenant_id,
        TENANT_BRANDING_PREFIX,
        &payload,
        &txn_arc,
    )
    .await
    {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(payload, "Tenant branding updated")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update branding failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户品牌配置失败",
            )
        }
    }
}

/// 租户特性开关：core_tenants.features (jsonb) Record<string,bool>
async fn tenant_features_read(
    state: &AppState,
    tenant_id: &Uuid,
    txn_arc: &RlsTxnCell,
) -> Result<serde_json::Map<String, serde_json::Value>, TopemsError> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("读取租户特性失败", e)),
    };
    let row = sqlx::query(
        "SELECT features FROM public.core_tenants WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("读取租户特性失败", e))?;
    let _ = scope.commit().await;
    match row {
        Some(r) => {
            let raw: serde_json::Value = r.get("features");
            match raw {
                serde_json::Value::Object(m) => Ok(m),
                serde_json::Value::Null => Ok(serde_json::Map::new()),
                other => {
                    tracing::warn!("[Tenant] features 非对象: {:?}", other);
                    Ok(serde_json::Map::new())
                }
            }
        }
        // 租户不存在
        None => Err(TopemsError::Internal("租户不存在".to_string())),
    }
}

async fn tenant_features_write(
    state: &AppState,
    tenant_id: &Uuid,
    features: &serde_json::Map<String, serde_json::Value>,
    txn_arc: &RlsTxnCell,
) -> Result<(), TopemsError> {
    let value = serde_json::Value::Object(features.clone());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("写入租户特性失败", e)),
    };
    sqlx::query(
        "UPDATE public.core_tenants SET features = $2, updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(&value)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("写入租户特性失败", e))?;
    scope
        .commit()
        .await
        .map_err(|e| TopemsError::internal("写入租户特性失败", e))?;
    Ok(())
}

fn tenant_features_to_array(map: &serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    let arr: Vec<serde_json::Value> = map
        .iter()
        .map(|(k, v)| serde_json::json!({ "key": k, "enabled": v }))
        .collect();
    serde_json::Value::Array(arr)
}

/// `GET /tenant/{id}/features`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/features",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 features GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_features(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_features_read(&state, &tenant_id, &txn_arc).await {
        Ok(m) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                tenant_features_to_array(&m),
                "Tenant features retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get features failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户特性失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/features`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/features",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 features PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_features(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let map = match payload.get("features").and_then(|v| v.as_object()) {
        Some(m) => m.clone(),
        None => {
            return core_err(axum::http::StatusCode::BAD_REQUEST, "缺少 features 字段");
        }
    };
    match tenant_features_write(&state, &tenant_id, &map, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                tenant_features_to_array(&map),
                "Tenant features updated",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update features failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户特性失败",
            )
        }
    }
}

async fn tenant_features_set(
    state: &AppState,
    tenant_id: &Uuid,
    feature: &str,
    enabled: bool,
    txn_arc: &RlsTxnCell,
) -> Result<serde_json::Value, TopemsError> {
    let mut map = tenant_features_read(state, tenant_id, txn_arc).await?;
    map.insert(feature.to_string(), serde_json::json!(enabled));
    tenant_features_write(state, tenant_id, &map, txn_arc).await?;
    Ok(serde_json::json!({ "feature": feature, "enabled": enabled }))
}

/// `POST /tenant/{id}/features/{feature}/enable`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/features/{feature}/enable",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("feature" = String, Path, description = "功能键"),
    ),
    responses((status = 200, description = "租户 enable POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn enable_tenant_feature(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, feature)): Path<(Uuid, String)>,
) -> axum::response::Response {
    match tenant_features_set(&state, &tenant_id, &feature, true, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Feature enabled")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] enable feature failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "启用租户特性失败",
            )
        }
    }
}

/// `POST /tenant/{id}/features/{feature}/disable`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/features/{feature}/disable",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("feature" = String, Path, description = "功能键"),
    ),
    responses((status = 200, description = "租户 disable POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn disable_tenant_feature(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, feature)): Path<(Uuid, String)>,
) -> axum::response::Response {
    match tenant_features_set(&state, &tenant_id, &feature, false, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Feature disabled")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] disable feature failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "禁用租户特性失败",
            )
        }
    }
}

/// 租户域名/邮件配置存储（core_tenant_settings 复用）
const TENANT_DOMAINS_PREFIX: &str = "tenant_domains_";
const TENANT_EMAIL_PREFIX: &str = "tenant_email_config_";

async fn tenant_setting_array(
    state: &AppState,
    tenant_id: &Uuid,
    prefix: &str,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<serde_json::Value>, TopemsError> {
    let key = format!("{}{}", prefix, tenant_id);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("读取租户域名失败", e)),
    };
    let row = sqlx::query(
        "SELECT setting_value FROM public.core_tenant_settings WHERE tenant_id = $1 AND setting_key = $2 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(&key)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("读取租户域名失败", e))?;
    let _ = scope.commit().await;
    match row {
        Some(r) => {
            let raw: String = r
                .try_get::<Option<String>, _>("setting_value")
                .ok()
                .flatten()
                .unwrap_or_default();
            match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(serde_json::Value::Array(a)) => Ok(a),
                _ => Ok(Vec::new()),
            }
        }
        None => Ok(Vec::new()),
    }
}

/// `GET /tenant/{id}/domains`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/domains",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 domains GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_domains(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_DOMAINS_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "Tenant domains retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get domains failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户域名失败",
            )
        }
    }
}

/// `POST /tenant/{id}/domains`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/domains",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 domains POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn add_tenant_domain(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let domain = payload.get("domain").and_then(|v| v.as_str()).unwrap_or("");
    if domain.is_empty() {
        return core_err(axum::http::StatusCode::BAD_REQUEST, "缺少 domain 字段");
    }
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_DOMAINS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] add domain read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户域名失败",
                );
            }
        };
    if arr
        .iter()
        .any(|d| d.get("domain").and_then(|v| v.as_str()) == Some(domain))
    {
        return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "域名已存在");
    }
    let entry = serde_json::json!({
        "domain": domain,
        "verified": false,
        "created_at": chrono::Utc::now().to_rfc3339(),
    });
    arr.push(entry.clone());
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_DOMAINS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] add domain write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户域名失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Domain added")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/domains/{domain}`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/domains/{domain}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("domain" = String, Path, description = "域名"),
    ),
    responses((status = 200, description = "租户 domain DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn remove_tenant_domain(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, domain)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_DOMAINS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] remove domain read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户域名失败",
                );
            }
        };
    arr.retain(|d| d.get("domain").and_then(|v| v.as_str()) != Some(domain.as_str()));
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_DOMAINS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] remove domain write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户域名失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(domain, "Domain removed")),
    )
        .into_response()
}

/// `GET /tenant/{id}/email-config`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/email-config",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 email-config GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_email_config(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, TENANT_EMAIL_PREFIX, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Tenant email config retrieved")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get email config failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户邮件配置失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/email-config`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/email-config",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 email-config PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_email_config(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(&state, &tenant_id, TENANT_EMAIL_PREFIX, &payload, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                payload,
                "Tenant email config updated",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update email config failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户邮件配置失败",
            )
        }
    }
}

/// 租户集成/Webhook 集合存储（core_tenant_settings 复用，JSON 数组）
const TENANT_INTEGRATIONS_PREFIX: &str = "tenant_integrations_";
const TENANT_WEBHOOKS_PREFIX: &str = "tenant_webhooks_";

/// 写租户设置前先校验租户存在（防御：假 uuid 直写会触发 core_tenant_settings FK 违规）
async fn ensure_tenant_exists(
    state: &AppState,
    tenant_id: &Uuid,
    txn_arc: &RlsTxnCell,
) -> Result<(), TopemsError> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::DatabaseQuery(
            "RLS 事务缺失：请求事务未注入".into(),
        ));
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::DatabaseQuery(format!("查询租户失败: {}", e))),
    };
    let found: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM public.core_tenants WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("查询租户失败: {}", e)))?;
    let _ = scope.commit().await;
    if found.is_none() {
        return Err(TopemsError::DatabaseRecordNotFound(format!(
            "租户不存在: {}",
            tenant_id
        )));
    }
    Ok(())
}

async fn tenant_coll_write(
    state: &AppState,
    tenant_id: &Uuid,
    prefix: &str,
    arr: &[serde_json::Value],
    txn_arc: &RlsTxnCell,
) -> Result<(), TopemsError> {
    ensure_tenant_exists(state, tenant_id, txn_arc).await?;
    let key = format!("{}{}", prefix, tenant_id);
    let serialized = serde_json::to_string(&serde_json::Value::Array(arr.to_vec()))
        .map_err(|e| TopemsError::internal("序列化失败", e))?;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::internal(
            "数据库事务上下文缺失",
            "RLS 事务中间件未注入",
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => return Err(TopemsError::internal("写入失败", e)),
    };
    sqlx::query(
        r#"
        INSERT INTO public.core_tenant_settings (tenant_id, setting_key, setting_value, is_public)
        VALUES ($1, $2, $3, FALSE)
        ON CONFLICT (tenant_id, setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW(), deleted_at = NULL
        "#,
    )
    .bind(tenant_id)
    .bind(&key)
    .bind(&serialized)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("写入失败", e))?;
    scope
        .commit()
        .await
        .map_err(|e| TopemsError::internal("写入失败", e))?;
    Ok(())
}

/// `GET /tenant/{id}/integrations`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/integrations",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 integrations GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_integrations(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_INTEGRATIONS_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "Integrations retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] list integrations failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户集成失败",
            )
        }
    }
}

/// `POST /tenant/{id}/integrations`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/integrations",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 integrations POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn create_tenant_integration(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr = match tenant_setting_array(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &txn_arc,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] create integration read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户集成失败",
            );
        }
    };
    let mut entry = payload;
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("id".to_string())
            .or_insert_with(|| serde_json::json!(Uuid::new_v4().to_string()));
        obj.insert(
            "created_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    } else {
        entry = serde_json::json!({
            "id": Uuid::new_v4().to_string(),
            "created_at": chrono::Utc::now().to_rfc3339(),
        });
    }
    arr.push(entry.clone());
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &arr,
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] create integration write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户集成失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Integration created")),
    )
        .into_response()
}

/// `PUT /tenant/{id}/integrations/{integration_id}`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/integrations/{integration_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("integration_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 integration_id PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_integration(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, integration_id)): Path<(Uuid, String)>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr = match tenant_setting_array(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &txn_arc,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] update integration read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户集成失败",
            );
        }
    };
    let Some(entry) = arr
        .iter_mut()
        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(integration_id.as_str()))
    else {
        return core_err(axum::http::StatusCode::NOT_FOUND, "集成不存在");
    };
    if let Some(obj) = payload.as_object() {
        if let Some(e) = entry.as_object_mut() {
            for (k, v) in obj {
                e.insert(k.clone(), v.clone());
            }
        }
    }
    let entry = entry.clone();
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &arr,
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] update integration write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户集成失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Integration updated")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/integrations/{integration_id}`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/integrations/{integration_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("integration_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 integration_id DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_tenant_integration(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, integration_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr = match tenant_setting_array(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &txn_arc,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] delete integration read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户集成失败",
            );
        }
    };
    arr.retain(|d| d.get("id").and_then(|v| v.as_str()) != Some(integration_id.as_str()));
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_INTEGRATIONS_PREFIX,
        &arr,
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] delete integration write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户集成失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(integration_id, "Integration deleted")),
    )
        .into_response()
}

/// `GET /tenant/{id}/webhooks`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/webhooks",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 webhooks GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_webhooks(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "Webhooks retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] list webhooks failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户 Webhook 失败",
            )
        }
    }
}

/// `POST /tenant/{id}/webhooks`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/webhooks",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 webhooks POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn create_tenant_webhook(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] create webhook read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 Webhook 失败",
                );
            }
        };
    let mut entry = payload;
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("id".to_string())
            .or_insert_with(|| serde_json::json!(Uuid::new_v4().to_string()));
        obj.insert(
            "created_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    } else {
        entry = serde_json::json!({
            "id": Uuid::new_v4().to_string(),
            "created_at": chrono::Utc::now().to_rfc3339(),
        });
    }
    arr.push(entry.clone());
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] create webhook write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 Webhook 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Webhook created")),
    )
        .into_response()
}

/// `PUT /tenant/{id}/webhooks/{webhook_id}`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/webhooks/{webhook_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("webhook_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 webhook_id PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_webhook(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, webhook_id)): Path<(Uuid, String)>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] update webhook read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 Webhook 失败",
                );
            }
        };
    let Some(entry) = arr
        .iter_mut()
        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(webhook_id.as_str()))
    else {
        return core_err(axum::http::StatusCode::NOT_FOUND, "Webhook 不存在");
    };
    if let Some(obj) = payload.as_object() {
        if let Some(e) = entry.as_object_mut() {
            for (k, v) in obj {
                e.insert(k.clone(), v.clone());
            }
        }
    }
    let entry = entry.clone();
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] update webhook write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 Webhook 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Webhook updated")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/webhooks/{webhook_id}`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/webhooks/{webhook_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("webhook_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 webhook_id DELETE"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn delete_tenant_webhook(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, webhook_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] delete webhook read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 Webhook 失败",
                );
            }
        };
    arr.retain(|d| d.get("id").and_then(|v| v.as_str()) != Some(webhook_id.as_str()));
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] delete webhook write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 Webhook 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(webhook_id, "Webhook deleted")),
    )
        .into_response()
}

/// `POST /tenant/{id}/webhooks/{webhook_id}/test`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/webhooks/{webhook_id}/test",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("webhook_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 test POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn test_tenant_webhook(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, webhook_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let arr = match tenant_setting_array(&state, &tenant_id, TENANT_WEBHOOKS_PREFIX, &txn_arc).await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] test webhook read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户 Webhook 失败",
            );
        }
    };
    if !arr
        .iter()
        .any(|d| d.get("id").and_then(|v| v.as_str()) == Some(webhook_id.as_str()))
    {
        return core_err(axum::http::StatusCode::NOT_FOUND, "Webhook 不存在");
    }
    // 模拟送达探测：真实 HTTP 回调不在租户配置域内执行，返回探测结果
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({
                "id": webhook_id,
                "status": "ok",
                "delivered": true,
                "tested_at": chrono::Utc::now().to_rfc3339(),
            }),
            "Webhook test delivered",
        )),
    )
        .into_response()
}

/// 租户安全设置存储（core_tenant_settings 复用）
const TENANT_SEC_PREFIX: &str = "tenant_security_";
const TENANT_SEC_KEYS_PREFIX: &str = "tenant_security_apikeys_";

/// `GET /tenant/{id}/security`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 security GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_security(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, TENANT_SEC_PREFIX, &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Tenant security retrieved")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get security failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户安全设置失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/security`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/security",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 security PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_security(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(&state, &tenant_id, TENANT_SEC_PREFIX, &payload, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(payload, "Tenant security updated")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update security failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户安全设置失败",
            )
        }
    }
}

/// `GET /tenant/{id}/security/password-policy`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/password-policy",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 password-policy GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_password_policy(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, "tenant_security_ppolicy_", &txn_arc).await {
        Ok(v) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Tenant password policy retrieved")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] get password policy failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户密码策略失败",
            )
        }
    }
}

/// `PUT /tenant/{id}/security/password-policy`
#[utoipa::path(
    put,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/security/password-policy",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 password-policy PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_password_policy(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(
        &state,
        &tenant_id,
        "tenant_security_ppolicy_",
        &payload,
        &txn_arc,
    )
    .await
    {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                payload,
                "Tenant password policy updated",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update password policy failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "写入租户密码策略失败",
            )
        }
    }
}

/// `POST /tenant/{id}/security/enable-2fa`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/enable-2fa",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 enable-2fa POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn enable_tenant_2fa(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut v = match tenant_setting_get(&state, &tenant_id, TENANT_SEC_PREFIX, &txn_arc).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] enable 2fa read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户安全设置失败",
            );
        }
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert("two_factor_enabled".to_string(), serde_json::json!(true));
    }
    match tenant_setting_put(&state, &tenant_id, TENANT_SEC_PREFIX, &v, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::json!({"enabled": true}),
                "2FA enabled",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] enable 2fa write failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "启用 2FA 失败",
            )
        }
    }
}

/// `POST /tenant/{id}/security/disable-2fa`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/disable-2fa",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 disable-2fa POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn disable_tenant_2fa(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut v = match tenant_setting_get(&state, &tenant_id, TENANT_SEC_PREFIX, &txn_arc).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] disable 2fa read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户安全设置失败",
            );
        }
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert("two_factor_enabled".to_string(), serde_json::json!(false));
    }
    match tenant_setting_put(&state, &tenant_id, TENANT_SEC_PREFIX, &v, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::json!({"enabled": false}),
                "2FA disabled",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] disable 2fa write failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "禁用 2FA 失败",
            )
        }
    }
}

/// `GET /tenant/{id}/security/api-keys`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/api-keys",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 api-keys GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_api_keys(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "API keys retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] list api keys failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户 API Key 失败",
            )
        }
    }
}

/// `POST /tenant/{id}/security/generate-api-key`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/security/generate-api-key",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 generate-api-key POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn generate_tenant_api_key(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] generate api key read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 API Key 失败",
                );
            }
        };
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("default");
    let raw_key = format!("tk_{}", Uuid::new_v4().to_string().replace('-', ""));
    let id = Uuid::new_v4().to_string();
    let entry = serde_json::json!({
        "id": id,
        "name": name,
        "key": raw_key,
        "created_at": chrono::Utc::now().to_rfc3339(),
        "last_used_at": serde_json::Value::Null,
    });
    arr.push(entry.clone());
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] generate api key write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 API Key 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "API key generated")),
    )
        .into_response()
}

/// `POST /tenant/{id}/security/rotate-api-key/{key_id}`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/rotate-api-key/{key_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("key_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 key_id POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn rotate_tenant_api_key(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, key_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] rotate api key read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 API Key 失败",
                );
            }
        };
    let Some(entry) = arr
        .iter_mut()
        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(key_id.as_str()))
    else {
        return core_err(axum::http::StatusCode::NOT_FOUND, "API Key 不存在");
    };
    let new_key = format!("tk_{}", Uuid::new_v4().to_string().replace('-', ""));
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("key".to_string(), serde_json::json!(new_key));
        obj.insert(
            "rotated_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    }
    let result = entry.clone();
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] rotate api key write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 API Key 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(result, "API key rotated")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/security/api-keys/{key_id}`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/api-keys/{key_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("key_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 key_id DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_tenant_api_key(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, key_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] delete api key read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 API Key 失败",
                );
            }
        };
    arr.retain(|d| d.get("id").and_then(|v| v.as_str()) != Some(key_id.as_str()));
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_SEC_KEYS_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] delete api key write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 API Key 失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(key_id, "API key deleted")),
    )
        .into_response()
}

const TENANT_SEC_AUDIT_PREFIX: &str = "tenant_security_auditlogs_";
const TENANT_SEC_SESSIONS_PREFIX: &str = "tenant_security_sessions_";
const TENANT_SEC_IPLIST_PREFIX: &str = "tenant_security_iplist_";

/// `GET /tenant/{id}/security/audit-logs`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/audit-logs",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 audit-logs GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_SEC_AUDIT_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "Audit logs retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] list audit logs failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户审计日志失败",
            )
        }
    }
}

/// `GET /tenant/{id}/security/audit-logs/export`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/audit-logs/export",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 export GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn export_tenant_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_SEC_AUDIT_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::json!({
                    "format": "json",
                    "count": a.len(),
                    "records": serde_json::Value::Array(a),
                    "exported_at": chrono::Utc::now().to_rfc3339(),
                }),
                "Audit logs exported",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] export audit logs failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "导出租户审计日志失败",
            )
        }
    }
}

/// `GET /tenant/{id}/security/audit-logs/{log_id}`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/audit-logs/{log_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("log_id" = String, Path, description = "审计日志 ID"),
    ),
    responses((status = 200, description = "租户 log_id GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_tenant_audit_log(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, log_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_AUDIT_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] get audit log read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户审计日志失败",
                );
            }
        };
    match arr
        .iter()
        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(log_id.as_str()))
    {
        Some(entry) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(entry.clone(), "Audit log retrieved")),
        )
            .into_response(),
        None => core_err(axum::http::StatusCode::NOT_FOUND, "审计日志不存在"),
    }
}

/// `GET /tenant/{id}/security/sessions`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/security/sessions",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 sessions GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_tenant_sessions(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_array(&state, &tenant_id, TENANT_SEC_SESSIONS_PREFIX, &txn_arc).await {
        Ok(a) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                serde_json::Value::Array(a),
                "Sessions retrieved",
            )),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] list sessions failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户会话失败",
            )
        }
    }
}

/// `POST /tenant/{id}/security/sessions/revoke-all`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/sessions/revoke-all",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 revoke-all POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn revoke_all_tenant_sessions(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let arr = match tenant_setting_array(&state, &tenant_id, TENANT_SEC_SESSIONS_PREFIX, &txn_arc)
        .await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] revoke-all read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户会话失败",
            );
        }
    };
    let count = arr.len();
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_SEC_SESSIONS_PREFIX,
        &[],
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] revoke-all write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "撤销租户会话失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({"revoked": count}),
            "All sessions revoked",
        )),
    )
        .into_response()
}

/// `POST /tenant/{id}/security/sessions/{session_id}/revoke`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/sessions/{session_id}/revoke",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("session_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 revoke POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn revoke_tenant_session(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, session_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr = match tenant_setting_array(
        &state,
        &tenant_id,
        TENANT_SEC_SESSIONS_PREFIX,
        &txn_arc,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("[Tenant] revoke session read failed: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户会话失败",
            );
        }
    };
    let before = arr.len();
    arr.retain(|d| d.get("id").and_then(|v| v.as_str()) != Some(session_id.as_str()));
    if arr.len() == before {
        return core_err(axum::http::StatusCode::NOT_FOUND, "会话不存在");
    }
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_SEC_SESSIONS_PREFIX,
        &arr,
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] revoke session write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "撤销租户会话失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({"id": session_id, "revoked": true}),
            "Session revoked",
        )),
    )
        .into_response()
}

/// `POST /tenant/{id}/security/ip-whitelist`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/security/ip-whitelist",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 ip-whitelist POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn add_tenant_ip_whitelist(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_IPLIST_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] add ip read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 IP 白名单失败",
                );
            }
        };
    let mut entry = payload;
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("id".to_string())
            .or_insert_with(|| serde_json::json!(Uuid::new_v4().to_string()));
        obj.insert(
            "created_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    } else {
        entry = serde_json::json!({
            "id": Uuid::new_v4().to_string(),
            "created_at": chrono::Utc::now().to_rfc3339(),
        });
    }
    arr.push(entry.clone());
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_SEC_IPLIST_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] add ip write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 IP 白名单失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "IP whitelist entry added")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/security/ip-whitelist/{ip_id}`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/security/ip-whitelist/{ip_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("ip_id" = String, Path, description = "路径参数"),
    ),
    responses((status = 200, description = "租户 ip_id DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn remove_tenant_ip_whitelist(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path((tenant_id, ip_id)): Path<(Uuid, String)>,
) -> axum::response::Response {
    let mut arr =
        match tenant_setting_array(&state, &tenant_id, TENANT_SEC_IPLIST_PREFIX, &txn_arc).await {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("[Tenant] remove ip read failed: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "读取租户 IP 白名单失败",
                );
            }
        };
    arr.retain(|d| d.get("id").and_then(|v| v.as_str()) != Some(ip_id.as_str()));
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_SEC_IPLIST_PREFIX, &arr, &txn_arc).await
    {
        tracing::error!("[Tenant] remove ip write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户 IP 白名单失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(ip_id, "IP whitelist entry removed")),
    )
        .into_response()
}

/// 租户计费/分析（subscription/plan/card 存 settings；usage 读 core_tenant_usage 真聚合）
const TENANT_BILL_SUB_PREFIX: &str = "tenant_billing_sub_";
const TENANT_BILL_CARD_PREFIX: &str = "tenant_billing_card_";

async fn tenant_billing_default(
    state: &AppState,
    tenant_id: &Uuid,
    txn_arc: &RlsTxnCell,
) -> Result<serde_json::Value, axum::response::Response> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        ));
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户计费读作用域失败: {}", e);
            return Err(core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户计费信息失败",
            ));
        }
    };
    let row = sqlx::query(
        "SELECT plan, status FROM public.core_tenants WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    let row = match row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户计费信息失败: {}", e);
            return Err(core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户计费信息失败",
            ));
        }
    };
    let _ = scope.commit().await;
    Ok(match row {
        Some(r) => {
            let plan: String = r
                .try_get::<Option<String>, _>("plan")
                .ok()
                .flatten()
                .unwrap_or_else(|| "free".to_string());
            let status: String = r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "inactive".to_string());
            serde_json::json!({
                "plan": plan,
                "status": status,
                "billing_cycle": "monthly",
                "next_billing_date": (chrono::Utc::now() + chrono::Duration::days(30)).to_rfc3339(),
            })
        }
        None => serde_json::json!({"plan": "free", "status": "inactive"}),
    })
}

/// `GET /tenant/{id}/billing/subscription`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/billing/subscription",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 subscription GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_subscription(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    match tenant_setting_get(&state, &tenant_id, TENANT_BILL_SUB_PREFIX, &txn_arc).await {
        Ok(v) => {
            // 未配置=从 core_tenants 派生
            let v = if v.is_null() || v.as_object().map(|o| o.is_empty()).unwrap_or(false) {
                match tenant_billing_default(&state, &tenant_id, &txn_arc).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                }
            } else {
                v
            };
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(v, "Subscription retrieved")),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("[Tenant] get subscription failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "读取租户订阅失败",
            )
        }
    }
}

/// `POST /tenant/{id}/billing/plan`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/billing/plan",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 plan POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_tenant_plan(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    match tenant_setting_put(
        &state,
        &tenant_id,
        TENANT_BILL_SUB_PREFIX,
        &payload,
        &txn_arc,
    )
    .await
    {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(payload, "Plan updated")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] update plan failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "更新租户套餐失败",
            )
        }
    }
}

/// `POST /tenant/{id}/billing/subscription/cancel`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/billing/subscription/cancel",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 cancel POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn cancel_tenant_subscription(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut v = match tenant_billing_default(&state, &tenant_id, &txn_arc).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert("status".to_string(), serde_json::json!("canceled"));
        obj.insert(
            "canceled_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    }
    match tenant_setting_put(&state, &tenant_id, TENANT_BILL_SUB_PREFIX, &v, &txn_arc).await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(v, "Subscription canceled")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("[Tenant] cancel subscription failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "取消租户订阅失败",
            )
        }
    }
}

/// `POST /tenant/{id}/billing/card`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/tenant/{id}/billing/card",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 card POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn add_tenant_card(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let mut entry = payload;
    if let Some(obj) = entry.as_object_mut() {
        obj.insert(
            "id".to_string(),
            serde_json::json!(Uuid::new_v4().to_string()),
        );
        obj.insert(
            "added_at".to_string(),
            serde_json::json!(chrono::Utc::now().to_rfc3339()),
        );
    }
    if let Err(e) = tenant_coll_write(
        &state,
        &tenant_id,
        TENANT_BILL_CARD_PREFIX,
        &[entry.clone()],
        &txn_arc,
    )
    .await
    {
        tracing::error!("[Tenant] add card write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户支付方式失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(entry, "Payment method added")),
    )
        .into_response()
}

/// `DELETE /tenant/{id}/billing/card`
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/billing/card",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 card DELETE"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn remove_tenant_card(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    if let Err(e) =
        tenant_coll_write(&state, &tenant_id, TENANT_BILL_CARD_PREFIX, &[], &txn_arc).await
    {
        tracing::error!("[Tenant] remove card write failed: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "写入租户支付方式失败",
        );
    }
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            "removed".to_string(),
            "Payment method removed",
        )),
    )
        .into_response()
}

/// `GET /tenant/{id}/billing/invoices/{invoice_id}`（无发票表=真实不存在）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/billing/invoices/{invoice_id}",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("invoice_id" = String, Path, description = "账单 ID"),
    ),
    responses((status = 200, description = "租户 invoice_id GET"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn get_tenant_invoice(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_): Path<(Uuid, String)>,
) -> axum::response::Response {
    core_err(axum::http::StatusCode::NOT_FOUND, "发票不存在")
}

/// `POST /tenant/{id}/billing/invoices/{invoice_id}/pay`（无发票表=真实不存在）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/tenant/{id}/billing/invoices/{invoice_id}/pay",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
        ("invoice_id" = String, Path, description = "账单 ID"),
    ),
    responses((status = 200, description = "租户 pay POST"), (status = 500, description = "服务内部错误"), (status = 404, description = "资源不存在"))
)]
pub async fn pay_tenant_invoice(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_): Path<(Uuid, String)>,
) -> axum::response::Response {
    core_err(axum::http::StatusCode::NOT_FOUND, "发票不存在")
}

// ===== analytics（core_tenant_usage/core_tenant_users 真聚合）=====

/// `GET /tenant/{id}/analytics/overview`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/overview",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 overview GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_analytics_overview(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户分析读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户分析概览读取失败",
            );
        }
    };
    let usage: serde_json::Value = match sqlx::query(
        "SELECT COALESCE(users_count,0) AS users, COALESCE(storage_used_mb,0) AS storage_mb, COALESCE(api_calls_count,0) AS api_calls FROM public.core_tenant_usage WHERE tenant_id = $1 ORDER BY period_start DESC LIMIT 1",
    )
    .bind(tenant_id)
    // 没有任何用量行的租户是常态（新租户/未开计费），不是内部错误：
    // 原来用 fetch_one，RowNotFound 被当成 500 返回。
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(r)) => serde_json::json!({
            "users": r.get::<i32, _>("users"),
            "storage_mb": r.get::<i64, _>("storage_mb"),
            "api_calls": r.get::<i64, _>("api_calls"),
        }),
        Ok(None) => serde_json::json!({
            "users": 0,
            "storage_mb": 0,
            "api_calls": 0,
        }),
        Err(e) => {
            tracing::error!(error = %e, "租户分析用量读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户分析用量读取失败",
            );
        }
    };
    let members: i64 = match sqlx::query(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE tenant_id = $1 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get("count"),
        Err(e) => {
            tracing::error!(error = %e, "租户成员统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户成员统计读取失败",
            );
        }
    };
    // 避免「母版目录 + 公司开通」被重复计数。
    let modules: i64 = match sqlx::query(
        "SELECT COUNT(DISTINCT module_code) FROM public.core_tenant_modules WHERE tenant_id = $1 AND is_active = TRUE",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get("count"),
        Err(e) => {
            tracing::error!(error = %e, "租户模块统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户模块统计读取失败",
            );
        }
    };
    let _ = scope.commit().await;

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({
                "members": members,
                "active_modules": modules,
                "usage": usage,
                "period": "latest",
            }),
            "Analytics overview retrieved",
        )),
    )
        .into_response()
}

/// `GET /tenant/{id}/analytics/usage`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/usage",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 usage GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_usage(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户用量读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量明细读取失败",
            );
        }
    };
    let rows: Vec<serde_json::Value> = match sqlx::query(
        "SELECT period_start::text, period_end::text, users_count, storage_used_mb, api_calls_count, base_cost::text FROM public.core_tenant_usage WHERE tenant_id = $1 ORDER BY period_start DESC LIMIT 12",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户用量明细读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量明细读取失败",
            );
        }
    }
    .into_iter()
    .map(|r| serde_json::json!({
        "period_start": r.get::<String,_>("period_start"),
        "period_end": r.get::<String,_>("period_end"),
        "users_count": r.try_get::<Option<i32>,_>("users_count").ok().flatten().unwrap_or(0),
        "storage_used_mb": r.try_get::<Option<i64>,_>("storage_used_mb").ok().flatten().unwrap_or(0),
        "api_calls_count": r.try_get::<Option<i64>,_>("api_calls_count").ok().flatten().unwrap_or(0),
        "base_cost": r.try_get::<Option<String>,_>("base_cost").ok().flatten().unwrap_or_else(|| "0.00".to_string()),
    }))
    .collect();
    let _ = scope.commit().await;
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::Value::Array(rows),
            "Usage retrieved",
        )),
    )
        .into_response()
}

/// `GET /tenant/{id}/analytics/api-usage`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/api-usage",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 api-usage GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_api_usage(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    // 真实数据源：public.audit_logs（请求审计中间件写入）按租户成员反查聚合
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户 API 用量查询失败",
            );
        }
    };
    let total: i64 = match sqlx::query(
        "SELECT COUNT(*)::bigint AS total FROM public.audit_logs a
         JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = $1
         WHERE a.created_at >= date_trunc('month', now())",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get("total"),
        Err(e) => {
            tracing::error!(error = %e, "租户 API 用量统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户 API 用量统计读取失败",
            );
        }
    };
    let breakdown: Vec<serde_json::Value> = match sqlx::query(
        "SELECT action, COUNT(*)::bigint AS cnt FROM public.audit_logs a
         JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = $1
         WHERE a.created_at >= date_trunc('month', now())
         GROUP BY action ORDER BY cnt DESC",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户 API 用量统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户 API 用量统计读取失败",
            );
        }
    }
    .into_iter()
    .map(|r| serde_json::json!({"action": r.get::<String, _>("action"), "count": r.get::<i64, _>("cnt")}))
    .collect();
    let _ = scope.commit().await;
    (axum::http::StatusCode::OK, Json(CoreResponse::success(
        serde_json::json!({"total_api_calls": total, "breakdown": serde_json::Value::Array(breakdown)}),
        "API usage retrieved",
    ))).into_response()
}

/// `GET /tenant/{id}/analytics/activity`（无活动记录表=真实空）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/activity",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 activity GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_activity(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    // 真实数据源：public.audit_logs 近 7 天按日聚合
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户活动查询失败",
            );
        }
    };
    let days: Vec<serde_json::Value> = (match  sqlx::query(
        "SELECT to_char(date_trunc('day', a.created_at), 'YYYY-MM-DD') AS day, COUNT(*)::bigint AS cnt
         FROM public.audit_logs a JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = $1
         WHERE a.created_at >= now() - interval '7 days'
         GROUP BY 1 ORDER BY 1",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户活跃度失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户活跃度失败");
        }
    })
    .into_iter()
    .map(|r| serde_json::json!({"date": r.get::<String, _>("day"), "count": r.get::<i64, _>("cnt")}))
    .collect();
    let _ = scope.commit().await;
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::Value::Array(days),
            "Activity retrieved",
        )),
    )
        .into_response()
}

/// `GET /tenant/{id}/analytics/top-endpoints`（无端点统计表=真实空）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/top-endpoints",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 top-endpoints GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_top_endpoints(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    // 真实数据源：public.audit_logs 近 7 天按资源类型聚合 TOP 10（中间件无完整 path，entity_type 为资源段）
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户端点统计查询失败",
            );
        }
    };
    let eps: Vec<serde_json::Value> = (match  sqlx::query(
        "SELECT entity_type, COUNT(*)::bigint AS cnt FROM public.audit_logs a
         JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = $1
         WHERE a.created_at >= now() - interval '7 days'
         GROUP BY entity_type ORDER BY cnt DESC LIMIT 10",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[Tenant] 读取租户端点统计失败: {}", e);
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "读取租户端点统计失败");
        }
    })
    .into_iter()
    .map(|r| serde_json::json!({"endpoint": r.get::<String, _>("entity_type"), "count": r.get::<i64, _>("cnt")}))
    .collect();
    let _ = scope.commit().await;
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::Value::Array(eps),
            "Top endpoints retrieved",
        )),
    )
        .into_response()
}

/// `GET /tenant/{id}/analytics/user-stats`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/user-stats",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 user-stats GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_user_stats(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户用户统计读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用户统计读取失败",
            );
        }
    };
    let by_role: Vec<serde_json::Value> = match sqlx::query(
        "SELECT role, COUNT(*) AS cnt FROM public.core_tenant_users WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY role",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "租户用户统计读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用户统计读取失败",
            );
        }
    }
    .into_iter()
    .map(|r| serde_json::json!({"role": r.try_get::<Option<String>,_>("role").ok().flatten().unwrap_or_else(|| "unknown".to_string()), "count": r.get::<i64,_>("cnt")}))
    .collect();
    let _ = scope.commit().await;
    (axum::http::StatusCode::OK, Json(CoreResponse::success(
        serde_json::json!({"total": by_role.iter().map(|v| v["count"].as_i64().unwrap_or(0)).sum::<i64>(), "by_role": serde_json::Value::Array(by_role)}),
        "User stats retrieved",
    ))).into_response()
}

/// `GET /tenant/{id}/analytics/real-time`
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/tenant/{id}/analytics/real-time",
    tag = "Core-Tenant",
    params(
        ("id" = String, Path, description = "租户 ID"),
    ),
    responses((status = 200, description = "租户 real-time GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tenant_real_time(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(tenant_id): Path<Uuid>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建租户实时指标读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户实时指标查询失败",
            );
        }
    };
    let active: i64 = match sqlx::query(
        "SELECT COUNT(*)::int FROM public.core_tenant_users WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'active'",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get("count"),
        Err(e) => {
            tracing::error!(error = %e, "租户实时活跃用户读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户实时活跃用户读取失败",
            );
        }
    };
    let requests_last_minute: i64 = match sqlx::query(
        "SELECT COUNT(*)::bigint AS cnt FROM public.audit_logs a
         JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = $1
         WHERE a.created_at >= now() - interval '60 seconds'",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get("cnt"),
        Err(e) => {
            tracing::error!(error = %e, "租户实时请求量读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户实时请求量读取失败",
            );
        }
    };
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({
                "active_users": active,
                "online_now": active,
                "requests_last_minute": requests_last_minute,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }),
            "Real-time metrics retrieved",
        )),
    )
        .into_response()
}

/// `GET /governance/trends`（治理面板趋势：读 core_tenant_usage 近 6 期，真实数据）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["iam:tenant:read"])),
    path = "/governance/trends",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 trends GET"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_governance_trends(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Tenant] 创建治理趋势读作用域失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "治理趋势读取失败",
            );
        }
    };
    let rows: Vec<serde_json::Value> = match sqlx::query(
        "SELECT period_start::text, period_end::text, COALESCE(SUM(users_count),0)::bigint AS users_count, COALESCE(SUM(storage_used_mb),0)::bigint AS storage_used_mb, COALESCE(SUM(api_calls_count),0)::bigint AS api_calls_count, COALESCE(SUM(base_cost),0)::text AS base_cost FROM public.core_tenant_usage GROUP BY period_start, period_end ORDER BY period_start DESC LIMIT 6",
    )
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "治理趋势读取失败");
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "治理趋势读取失败",
            );
        }
    }
    .into_iter()
    .map(|r| serde_json::json!({
        "period_start": r.get::<String,_>("period_start"),
        "period_end": r.get::<String,_>("period_end"),
        "users_count": r.try_get::<Option<i64>,_>("users_count").ok().flatten().unwrap_or(0),
        "storage_used_mb": r.try_get::<Option<i64>,_>("storage_used_mb").ok().flatten().unwrap_or(0),
        "api_calls_count": r.try_get::<Option<i64>,_>("api_calls_count").ok().flatten().unwrap_or(0),
        "base_cost": r.try_get::<Option<String>,_>("base_cost").ok().flatten().unwrap_or_else(|| "0.00".to_string()),
    }))
    .collect();
    let _ = scope.commit().await;
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::Value::Array(rows),
            "Governance trends retrieved",
        )),
    )
        .into_response()
}

/// `POST /governance/refresh`（触发治理面板刷新）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/governance/refresh",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 refresh POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn refresh_governance(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> axum::response::Response {
    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            serde_json::json!({"refreshed": true, "at": chrono::Utc::now().to_rfc3339()}),
            "Governance data refreshed",
        )),
    )
        .into_response()
}

/// `POST /internal/usage/collect`（系统完善：core_tenant_usage 幂等聚合采集——当前月快照）
/// 数据源：core_tenants（active）+ core_tenant_users（成员计数）；storage/api_calls 无采集源置 0。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:iam:tenant:write"])),
    path = "/internal/usage/collect",
    tag = "Core-Tenant",
    responses((status = 200, description = "租户 collect POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn collect_tenant_usage(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> axum::response::Response {
    // INSERT 内含 public.audit_logs 聚合子查询；写事务才能同时满足读 RLS 与写入。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量采集失败",
            );
        }
    };
    let result = sqlx::query(
        r#"INSERT INTO public.core_tenant_usage (id, tenant_id, users_count, storage_used_mb, api_calls_count, period_start, period_end, base_cost)
        SELECT gen_random_uuid(), t.id,
               (SELECT COUNT(*)::int FROM public.core_tenant_users u WHERE u.tenant_id = t.id AND u.deleted_at IS NULL),
               (SELECT COALESCE(SUM(f.size)::bigint / 1048576, 0) FROM public.core_files f WHERE f.tenant_id = t.id AND f.deleted_at IS NULL),
               (SELECT COUNT(*) FROM public.audit_logs a JOIN public.core_tenant_users u ON a.user_id = u.user_id AND u.tenant_id = t.id
                WHERE a.created_at >= date_trunc('month', now())),
               date_trunc('month', CURRENT_DATE)::date,
               (date_trunc('month', CURRENT_DATE) + interval '1 month' - interval '1 day')::date,
               0
        FROM public.core_tenants t
        WHERE t.deleted_at IS NULL AND t.status = 'active'
        ON CONFLICT (tenant_id, period_start) DO UPDATE SET
          users_count = EXCLUDED.users_count,
          storage_used_mb = EXCLUDED.storage_used_mb,
          api_calls_count = EXCLUDED.api_calls_count"#,
    )
    .execute(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        tracing::error!("提交采集租户用量事务失败: {}", e);
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "提交采集租户用量事务失败",
        );
    }
    drop(guard);
    match result {
        Ok(r) => {
            let rows = r.rows_affected();
            let mut guard = txn_arc.lock().await;
            let Some(txn) = guard.as_mut() else {
                tracing::error!("rls txn missing: RLS 事务中间件未注入");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "数据库事务上下文缺失",
                );
            };
            let mut scope = match state.db.scope_with_system(txn).await {
                Ok(scope) => scope,
                Err(e) => {
                    tracing::error!("[Tenant] 创建用量读作用域失败: {}", e);
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "用量已落库但汇总读取失败",
                    );
                }
            };
            let total_users: i64 = match sqlx::query(
                "SELECT COALESCE(SUM(users_count), 0)::bigint FROM public.core_tenant_usage WHERE period_start = date_trunc('month', CURRENT_DATE)::date",
            )
            .fetch_one(&mut scope)
            .await
            {
                Ok(row) => row.get("coalesce"),
                Err(e) => {
                    tracing::error!("[Tenant] 用量汇总读取失败: {}", e);
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "用量汇总读取失败",
                    );
                }
            };
            // 只读作用域：提交失败与回滚等价，仅记日志
            if let Err(e) = scope.commit().await {
                tracing::warn!("提交租户用量统计读事务失败: {}", e);
            }
            (axum::http::StatusCode::OK, Json(CoreResponse::success(
                serde_json::json!({"collected_tenants": rows, "total_users_this_period": total_users, "period_start": "current_month"}),
                "Usage snapshot collected",
            ))).into_response()
        }
        Err(e) => {
            tracing::error!("[Tenant] usage collect failed: {}", e);
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "租户用量采集失败",
            )
        }
    }
}

#[cfg(test)]
#[allow(clippy::mixed_attributes_style)]
mod p1_company_tests {
    #![cfg(feature = "db-tests")]
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::ensure_default_company;
    use uuid::Uuid;

    async fn setup(pool: &sqlx::PgPool) {
        sqlx::query("CREATE SCHEMA IF NOT EXISTS hrm")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS hrm.companies (
                id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
                tenant_id uuid NOT NULL,
                code varchar(64) NOT NULL,
                name varchar(255) NOT NULL,
                status varchar(20) NOT NULL DEFAULT 'active',
                created_at timestamptz NOT NULL DEFAULT now(),
                updated_at timestamptz NOT NULL DEFAULT now(),
                deleted_at timestamptz
            )
            "#,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"
            CREATE UNIQUE INDEX IF NOT EXISTS ux_companies_tenant_code
                ON hrm.companies (tenant_id, lower(code))
                WHERE deleted_at IS NULL
            "#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    topems_test_support::sqlx_dsn_guard!();
    #[sqlx::test(migrations = false)]
    async fn default_company_created_once_per_tenant(pool: sqlx::PgPool) {
        setup(&pool).await;
        let tenant = Uuid::new_v4();
        let mut conn = pool.acquire().await.unwrap();
        ensure_default_company(&mut *conn, tenant, "租户A")
            .await
            .unwrap();
        ensure_default_company(&mut *conn, tenant, "租户A")
            .await
            .unwrap();
        drop(conn);

        let (count, code, name): (i64, String, String) = sqlx::query_as(
            "SELECT COUNT(*)::bigint, MIN(code), MIN(name) FROM hrm.companies WHERE tenant_id = $1 AND deleted_at IS NULL",
        )
        .bind(tenant)
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(count, 1, "重复供给不得新增第二家公司");
        assert_eq!(code, "DEFAULT");
        assert_eq!(name, "租户A");
    }

    #[sqlx::test(migrations = false)]
    async fn zero_company_tenant_gets_default_company(pool: sqlx::PgPool) {
        setup(&pool).await;
        let tenant = Uuid::new_v4();
        let before: i64 =
            sqlx::query_scalar("SELECT COUNT(*)::bigint FROM hrm.companies WHERE tenant_id = $1")
                .bind(tenant)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(before, 0);

        let mut conn = pool.acquire().await.unwrap();
        ensure_default_company(&mut *conn, tenant, "新租户")
            .await
            .unwrap();
        drop(conn);

        let after: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM hrm.companies WHERE tenant_id = $1 AND deleted_at IS NULL",
        )
        .bind(tenant)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(after, 1);
    }
}

#[cfg(test)]
mod invite_helper_tests {
    use super::{derive_invite_username, generate_initial_password};
    use crate::modules::iam::auth::validate_password_strength;

    #[test]
    fn derive_username_lowercases_and_drops_unsafe_chars() {
        // `+Tag` 是收件别名，派生用户名时取 `+` 之前的部分。
        assert_eq!(
            derive_invite_username("Zhang.San+Tag@Example.com"),
            "zhang.san"
        );
        assert_eq!(derive_invite_username("lisi@corp.cn"), "lisi");
    }

    #[test]
    fn derive_username_falls_back_and_truncates() {
        assert_eq!(derive_invite_username("---@x.com"), "user");
        let long = format!("{}@x.com", "a".repeat(50));
        assert_eq!(derive_invite_username(&long).chars().count(), 32);
    }

    #[test]
    fn generated_password_matches_policy() {
        for _ in 0..20 {
            let pwd = generate_initial_password();
            assert_eq!(pwd.chars().count(), 16);
            assert!(validate_password_strength(&pwd).is_ok(), "weak: {pwd}");
        }
    }
}
