use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use topems_shared_core::TopemsError;
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::api_success;
use topems_shared_core::response::ApiResponse;

use super::cache::DbMenuRow;
use super::menu_status::MenuStatus;
use super::models::{
    CreateMenuGroupRequest, CreateMenuRequest, Menu, MenuGroup, MenuGroupListResponse,
    MenuGroupQuery, MenuListResponse, MenuNode, MenuQuery, MenuTreeResponse,
    UpdateMenuGroupRequest, UpdateMenuRequest,
};

// 菜单权威表固定在 public schema。嵌入部署的连接池 search_path 为 `flow, public`，
// 裸表名会优先命中 flow 下的同名空副本（历史生产「菜单读不到」根因），故此处必须显式限定。
const MENU_GROUP_COLUMNS: &str =
    "id, tenant_id, name, code, icon, sort_order, status, created_at, updated_at";

/// 唯一约束冲突（SQLSTATE 23505）。
///
/// `core_menus` 上有两个相关约束：
/// - `core_menus_tenant_id_code_key`：UNIQUE(tenant_id, code)
/// - `uq_core_menus_global_code`：全局行（tenant_id IS NULL）的 code 唯一
///
/// 全局行口径自 2026-12 起由库层兜底（迁移 20261202000001），撞约束只会在写入时
/// 暴露为 23505，必须映射为 409 而不是 500。
fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

const MENU_COLUMNS: &str =
    "id, tenant_id, group_id, parent_id, name, code, path, icon, sort_order, status, permissions, created_at, updated_at";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/menu/groups",
    tag = "Core-Menu",
    params(
        ("search" = Option<String>, Query, description = "按名称/编码搜索"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
    ),
    responses(
        (status = 200, description = "菜单分组列表 items/total/page/page_size"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_groups(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Query(query): Query<MenuGroupQuery>,
) -> ApiResponse<MenuGroupListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search = query.search.clone();
    let status = query.status.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单分组读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单分组总数失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.core_menu_groups
           WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR code ILIKE '%' || $1 || '%')
             AND ($2::text IS NULL OR status = $2)"#,
    )
    .bind(search.clone())
    .bind(status.clone())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单分组总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单分组总数失败".to_string()));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM public.core_menu_groups
           WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR code ILIKE '%' || $1 || '%')
             AND ($2::text IS NULL OR status = $2)
           ORDER BY sort_order ASC, created_at DESC
           LIMIT $3 OFFSET $4"#,
        MENU_GROUP_COLUMNS
    );

    let items: Vec<MenuGroup> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(search)
        .bind(status)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单分组列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单分组列表失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("查询菜单分组列表失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "查询菜单分组列表失败（提交事务失败）: {}",
            e
        )));
    }

    api_success(MenuGroupListResponse {
        items,
        total,
        page,
        page_size,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/menu/groups/{id}",
    tag = "Core-Menu",
    params(("id" = Uuid, Path, description = "菜单分组 ID")),
    responses(
        (status = 200, description = "菜单分组详情"),
        (status = 404, description = "分组不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_group(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResponse<MenuGroup> {
    let sql = format!(
        r#"SELECT {} FROM public.core_menu_groups WHERE deleted_at IS NULL AND id = $1"#,
        MENU_GROUP_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单分组读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单分组详情失败".to_string()));
        }
    };

    let group: Option<MenuGroup> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单分组详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单分组详情失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("查询菜单分组失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "查询菜单分组失败（提交事务失败）: {}",
            e
        )));
    }

    match group {
        Some(g) => api_success(g),
        None => ApiResponse::from(TopemsError::ResourceNotFound("菜单分组不存在".to_string())),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    request_body = CreateMenuGroupRequest,
    path = "/menu/groups",
    tag = "Core-Menu",
    responses((status = 200, description = "Core menu/groups POST"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_group(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMenuGroupRequest>,
) -> ApiResponse<MenuGroup> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    if req.code.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单分组编码不能为空".to_string(),
        ));
    }
    if req.name.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单分组名称不能为空".to_string(),
        ));
    }

    let sql = format!(
        r#"INSERT INTO public.core_menu_groups (tenant_id, name, code, icon, sort_order, status)
           VALUES ($1, $2, $3, $4, $5, 'active')
           RETURNING {}"#,
        MENU_GROUP_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单分组写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建菜单分组失败".to_string()));
        }
    };

    let group: MenuGroup = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(tenant_id)
        .bind(req.name)
        .bind(req.code)
        .bind(req.icon)
        .bind(req.sort_order.unwrap_or(0))
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("创建菜单分组失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建菜单分组失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("创建菜单分组失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "创建菜单分组失败（提交事务失败）: {}",
            e
        )));
    }

    api_success(group)
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["system:write"])),
    request_body = UpdateMenuGroupRequest,
    path = "/menu/groups/{id}",
    tag = "Core-Menu",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "Core menu/groups/{id} PUT"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_group(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMenuGroupRequest>,
) -> ApiResponse<MenuGroup> {
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let requested_status = match req.status.as_deref() {
        None => None,
        Some(raw) => match MenuStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "菜单分组状态仅支持 active/inactive/archived".to_string(),
                ))
            }
        },
    };
    let sql = format!(
        r#"UPDATE public.core_menu_groups
           SET name = COALESCE($1, name),
               code = COALESCE($2, code),
               icon = COALESCE($3, icon),
               sort_order = COALESCE($4, sort_order),
               status = COALESCE($5, status),
               updated_at = $6
           WHERE id = $7 AND ($8::uuid IS NULL OR tenant_id = $8)
             AND status = $9 AND deleted_at IS NULL
           RETURNING {}"#,
        MENU_GROUP_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单分组写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单分组失败".to_string()));
        }
    };

    let current_raw: String = match sqlx::query_scalar(
        "SELECT status FROM public.core_menu_groups \
         WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_opt)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("菜单分组不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("读取菜单分组状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单分组失败".to_string()));
        }
    };
    let Some(current_status) = MenuStatus::from_db_str(&current_raw) else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单分组当前状态不在规范集合内".to_string(),
        ));
    };
    if current_status == MenuStatus::Archived {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已归档菜单分组不可编辑".to_string(),
        ));
    }
    if let Some(target) = requested_status {
        if !current_status.can_transition_to(target) {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "菜单分组状态不允许从当前态流转到目标态".to_string(),
            ));
        }
    }

    let group: Option<MenuGroup> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(req.name)
        .bind(req.code)
        .bind(req.icon)
        .bind(req.sort_order)
        .bind(requested_status.map(MenuStatus::as_str))
        .bind(chrono::Utc::now())
        .bind(id)
        .bind(tenant_opt)
        .bind(current_status.as_str())
        .fetch_optional(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("更新菜单分组失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单分组失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("更新菜单分组失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "更新菜单分组失败（提交事务失败）: {}",
            e
        )));
    }

    match group {
        Some(g) => api_success(g),
        None => ApiResponse::from(TopemsError::ValidationFailed(
            "菜单分组状态已变化或已被删除，请刷新后重试".to_string(),
        )),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["system:write"])),
    path = "/menu/groups/{id}",
    tag = "Core-Menu",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "Core menu/groups/{id} DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_group(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单分组写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("删除菜单分组失败".to_string()));
        }
    };

    let result = sqlx::query(r#"UPDATE public.core_menu_groups SET deleted_at = NOW() WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"#)
        .bind(id)
        .bind(tenant_opt)
        .execute(&mut scope)
        .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("删除菜单分组失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "删除菜单分组失败（提交事务失败）: {}",
            e
        )));
    }

    match result {
        Ok(r) if r.rows_affected() > 0 => api_success("菜单分组删除成功".to_string()),
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("菜单分组不存在".to_string())),
        Err(e) => {
            tracing::error!("删除菜单分组失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除菜单分组失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/menu/menus",
    tag = "Core-Menu",
    params(
        ("group_id" = Option<Uuid>, Query, description = "按分组过滤"),
        ("parent_id" = Option<Uuid>, Query, description = "按父菜单过滤"),
        ("search" = Option<String>, Query, description = "按名称/编码搜索"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
    ),
    responses(
        (status = 200, description = "菜单项列表 items/total/page/page_size"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_menus(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Query(query): Query<MenuQuery>,
) -> ApiResponse<MenuListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let group_id = query.group_id;
    let parent_id = query.parent_id;
    let search = query.search.clone();
    let status = query.status.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单项读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单项总数失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.core_menus
           WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR group_id = $1)
             AND ($2::uuid IS NULL OR parent_id = $2)
             AND ($3::text IS NULL OR name ILIKE '%' || $3 || '%' OR code ILIKE '%' || $3 || '%')
             AND ($4::text IS NULL OR status = $4)"#,
    )
    .bind(group_id)
    .bind(parent_id)
    .bind(search.clone())
    .bind(status.clone())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单项总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单项总数失败".to_string()));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM public.core_menus
           WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR group_id = $1)
             AND ($2::uuid IS NULL OR parent_id = $2)
             AND ($3::text IS NULL OR name ILIKE '%' || $3 || '%' OR code ILIKE '%' || $3 || '%')
             AND ($4::text IS NULL OR status = $4)
           ORDER BY sort_order ASC, created_at DESC
           LIMIT $5 OFFSET $6"#,
        MENU_COLUMNS
    );

    let items: Vec<Menu> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(group_id)
        .bind(parent_id)
        .bind(search)
        .bind(status)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单项列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单项列表失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("查询菜单列表失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "查询菜单列表失败（提交事务失败）: {}",
            e
        )));
    }

    api_success(MenuListResponse {
        items,
        total,
        page,
        page_size,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/menu/menus/{id}",
    tag = "Core-Menu",
    params(("id" = Uuid, Path, description = "菜单项 ID")),
    responses(
        (status = 200, description = "菜单项详情"),
        (status = 404, description = "菜单不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_menu(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Menu> {
    let sql = format!(
        r#"SELECT {} FROM public.core_menus WHERE deleted_at IS NULL AND id = $1"#,
        MENU_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单项读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单项详情失败".to_string()));
        }
    };

    let menu: Option<Menu> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询菜单项详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询菜单项详情失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("查询菜单失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "查询菜单失败（提交事务失败）: {}",
            e
        )));
    }

    match menu {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::ResourceNotFound("菜单项不存在".to_string())),
    }
}

/// 菜单 code 撞全局唯一索引时的响应（409）。
fn menu_code_conflict() -> ApiResponse<Menu> {
    ApiResponse::from(TopemsError::ResourceAlreadyExists(
        "菜单编码已存在（全局菜单的 code 唯一；租户菜单与已删除项不受此约束）".to_string(),
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    request_body = CreateMenuRequest,
    path = "/menu/menus",
    tag = "Core-Menu",
    responses((status = 200, description = "Core menu/menus POST"), (status = 409, description = "菜单 code 全局唯一冲突"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_menu(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMenuRequest>,
) -> ApiResponse<Menu> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    if req.code.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单项编码不能为空".to_string(),
        ));
    }
    if req.name.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单项名称不能为空".to_string(),
        ));
    }

    let sql = format!(
        r#"INSERT INTO public.core_menus (tenant_id, group_id, parent_id, name, code, path, icon, sort_order, permissions, status)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'active')
           RETURNING {}"#,
        MENU_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单项写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建菜单项失败".to_string()));
        }
    };

    let menu: Menu = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(tenant_id)
        .bind(req.group_id)
        .bind(req.parent_id)
        .bind(req.name)
        .bind(req.code)
        .bind(req.path)
        .bind(req.icon)
        .bind(req.sort_order.unwrap_or(0))
        .bind(req.permissions)
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e) => {
            tracing::warn!("创建菜单项命中唯一约束（code 重复）: {}", e);
            return menu_code_conflict();
        }
        Err(e) => {
            tracing::error!("创建菜单项失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建菜单项失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        if is_unique_violation(&e) {
            tracing::warn!("创建菜单提交时命中唯一约束（code 重复）: {}", e);
            return menu_code_conflict();
        }
        tracing::error!("创建菜单失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "创建菜单失败（提交事务失败）: {}",
            e
        )));
    }

    api_success(menu)
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["system:write"])),
    request_body = UpdateMenuRequest,
    path = "/menu/menus/{id}",
    tag = "Core-Menu",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "Core menu/menus/{id} PUT"), (status = 409, description = "菜单 code 全局唯一冲突"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_menu(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMenuRequest>,
) -> ApiResponse<Menu> {
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let requested_status = match req.status.as_deref() {
        None => None,
        Some(raw) => match MenuStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "菜单状态仅支持 active/inactive/archived".to_string(),
                ))
            }
        },
    };
    let sql = format!(
        r#"UPDATE public.core_menus
           SET group_id = COALESCE($1, group_id),
               parent_id = COALESCE($2, parent_id),
               name = COALESCE($3, name),
               code = COALESCE($4, code),
               path = COALESCE($5, path),
               icon = COALESCE($6, icon),
               sort_order = COALESCE($7, sort_order),
               permissions = COALESCE($8, permissions),
               status = COALESCE($9, status),
               updated_at = $10
           WHERE id = $11 AND ($12::uuid IS NULL OR tenant_id = $12)
             AND status = $13 AND deleted_at IS NULL
           RETURNING {}"#,
        MENU_COLUMNS
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单项写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单项失败".to_string()));
        }
    };

    let current_raw: String = match sqlx::query_scalar(
        "SELECT status FROM public.core_menus \
         WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_opt)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("菜单项不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("读取菜单项状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单项失败".to_string()));
        }
    };
    let Some(current_status) = MenuStatus::from_db_str(&current_raw) else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "菜单项当前状态不在规范集合内".to_string(),
        ));
    };
    if current_status == MenuStatus::Archived {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已归档菜单不可编辑".to_string(),
        ));
    }
    if let Some(target) = requested_status {
        if !current_status.can_transition_to(target) {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "菜单状态不允许从当前态流转到目标态".to_string(),
            ));
        }
    }

    let menu: Option<Menu> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(req.group_id)
        .bind(req.parent_id)
        .bind(req.name)
        .bind(req.code)
        .bind(req.path)
        .bind(req.icon)
        .bind(req.sort_order)
        .bind(req.permissions)
        .bind(requested_status.map(MenuStatus::as_str))
        .bind(chrono::Utc::now())
        .bind(id)
        .bind(tenant_opt)
        .bind(current_status.as_str())
        .fetch_optional(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e) => {
            tracing::warn!("更新菜单项命中唯一约束（改成已存在的 code）: {}", e);
            return menu_code_conflict();
        }
        Err(e) => {
            tracing::error!("更新菜单项失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新菜单项失败".to_string()));
        }
    };

    if let Err(e) = scope.commit().await {
        if is_unique_violation(&e) {
            tracing::warn!("更新菜单提交时命中唯一约束（code 重复）: {}", e);
            return menu_code_conflict();
        }
        tracing::error!("更新菜单失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "更新菜单失败（提交事务失败）: {}",
            e
        )));
    }

    match menu {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::ValidationFailed(
            "菜单状态已变化或已被删除，请刷新后重试".to_string(),
        )),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["system:write"])),
    path = "/menu/menus/{id}",
    tag = "Core-Menu",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "Core menu/menus/{id} DELETE"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_menu(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建菜单项写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("删除菜单项失败".to_string()));
        }
    };

    let result = sqlx::query(r#"UPDATE public.core_menus SET deleted_at = NOW() WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"#)
        .bind(id)
        .bind(tenant_opt)
        .execute(&mut scope)
        .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("删除菜单失败（提交事务失败）: {}", e);
        return ApiResponse::from(TopemsError::Internal(format!(
            "删除菜单失败（提交事务失败）: {}",
            e
        )));
    }

    match result {
        Ok(r) if r.rows_affected() > 0 => api_success("菜单项删除成功".to_string()),
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("菜单项不存在".to_string())),
        Err(e) => {
            tracing::error!("删除菜单项失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除菜单项失败".to_string()))
        }
    }
}

// ============================================================================
// Phase 1：角色化菜单读取（DB 运行时权威，前端可回退 config）
// GET /api/core/menus
// 任意已登录用户可访问；不绑定 system:read，返回内容按当前用户权限裁剪。
// 缓存：租户级 60s TTL（AppState.menu_cache）；HTTP：ETag + If-None-Match → 304。
// ============================================================================

const MENU_READ_COLUMNS: &str = "m.id, m.code, m.name, m.path, m.icon, m.sort_order, m.status, \
    m.parent_id, m.permissions, g.code AS group_code, g.name AS group_name, \
    g.sort_order AS group_sort_order";

fn menu_visible_to_claims(permissions: &Option<serde_json::Value>, claims: &Claims) -> bool {
    if claims.is_superuser {
        return true;
    }
    let Some(value) = permissions else {
        return true;
    };
    // 租户域菜单（2026-12-30）：permissions 数组任一命中即可见。
    // 迁移 20261230092258 给 iam-user / iam-role 同时写了平台码（permission）与
    // [平台码, tenant:iam:*]（permissions）；数组优先，旧数据只有 permission 时行为不变。
    if let Some(list) = value.get("permissions").and_then(|v| v.as_array()) {
        let codes: Vec<&str> = list.iter().filter_map(|v| v.as_str()).collect();
        if !codes.is_empty() {
            return codes.into_iter().any(|code| claims.has_permission(code));
        }
    }
    if let Some(permission) = value.get("permission").and_then(|v| v.as_str()) {
        return claims.has_permission(permission);
    }
    if let Some(roles) = value.get("roles").and_then(|v| v.as_array()) {
        return roles
            .iter()
            .filter_map(|r| r.as_str())
            .any(|role| claims.has_role(role));
    }
    if let Some(role) = value.get("role").and_then(|v| v.as_str()) {
        return claims.has_role(role);
    }
    // 未声明权限点视为登录即可见
    true
}

fn menu_title_key(code: &str) -> String {
    let module = code.split('-').next().unwrap_or(code);
    format!("{module}.nav.{code}")
}

fn build_menu_tree(rows: &[DbMenuRow]) -> Vec<MenuNode> {
    let code_by_id: HashMap<Uuid, String> =
        rows.iter().map(|row| (row.id, row.code.clone())).collect();

    let mut nodes: HashMap<usize, MenuNode> = HashMap::with_capacity(rows.len());
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();

    for (idx, row) in rows.iter().enumerate() {
        let parent_code = row.parent_id.and_then(|pid| code_by_id.get(&pid).cloned());
        nodes.insert(
            idx,
            MenuNode {
                code: row.code.clone(),
                title_key: menu_title_key(&row.code),
                title: row.name.clone(),
                path: row.path.clone(),
                order: row.sort_order,
                visible: row.status == "active",
                parent_code,
                icon: row.icon.clone(),
                group_code: row.group_code.clone(),
                group_name: row.group_name.clone(),
                group_order: row.group_sort_order,
                children: Vec::new(),
            },
        );
    }

    for (idx, row) in rows.iter().enumerate() {
        match row.parent_id.and_then(|pid| {
            code_by_id.get(&pid).and_then(|code| {
                rows.iter()
                    .position(|candidate| candidate.id == pid && candidate.code == *code)
            })
        }) {
            Some(parent_idx) if parent_idx != idx => {
                children.entry(parent_idx).or_default().push(idx);
            }
            _ => roots.push(idx),
        }
    }

    fn build_node(
        idx: usize,
        nodes: &mut HashMap<usize, MenuNode>,
        children: &HashMap<usize, Vec<usize>>,
    ) -> Option<MenuNode> {
        let mut node = nodes.remove(&idx)?;
        let mut child_indexes = children.get(&idx).cloned().unwrap_or_default();
        child_indexes.sort_by_key(|child_idx| {
            nodes
                .get(child_idx)
                .map(|n| (n.order, n.code.clone()))
                .unwrap_or((i32::MAX, String::new()))
        });
        node.children = child_indexes
            .into_iter()
            .filter_map(|child_idx| build_node(child_idx, nodes, children))
            .collect();
        Some(node)
    }

    roots.sort_by_key(|idx| {
        nodes
            .get(idx)
            .map(|n| (n.order, n.code.clone()))
            .unwrap_or((i32::MAX, String::new()))
    });

    roots
        .into_iter()
        .filter_map(|idx| build_node(idx, &mut nodes, &children))
        .collect()
}

fn menu_cache_key(claims: &Claims) -> String {
    if claims.is_superuser {
        return "menus:global".to_string();
    }
    match claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
    {
        Some(tenant) => format!("menus:tenant:{tenant}"),
        None => "menus:global".to_string(),
    }
}

fn menu_etag(payload: &[u8]) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    payload.hash(&mut hasher);
    format!("W/\"{:016x}\"", hasher.finish())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/menus",
    tag = "Core-Menu",
    responses((status = 200, description = "当前用户菜单树"), (status = 500, description = "服务内部错误")),
)]
pub async fn my_menu_tree(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
) -> axum::response::Response {
    use axum::http::{header, HeaderValue, StatusCode};
    use axum::response::IntoResponse;

    let cache_key = menu_cache_key(&claims);
    let rows = match state.menu_cache.get(&cache_key) {
        Some(rows) => rows,
        None => {
            let sql = format!(
                r#"SELECT {}
                   FROM public.core_menus m
                   LEFT JOIN public.core_menu_groups g
                     ON g.id = m.group_id AND g.deleted_at IS NULL
                   WHERE m.deleted_at IS NULL
                   ORDER BY g.sort_order ASC, m.sort_order ASC, m.code ASC"#,
                MENU_READ_COLUMNS
            );
            let mut guard = txn_arc.lock().await;
            let Some(txn) = guard.as_mut() else {
                tracing::error!("rls txn missing: RLS 事务中间件未注入");
                return ApiResponse::<MenuTreeResponse>::from(TopemsError::Internal(
                    "数据库事务上下文缺失".to_string(),
                ))
                .into_response();
            };
            let mut scope = match state.db.scope_with(txn).await {
                Ok(scope) => scope,
                Err(e) => {
                    tracing::error!("创建角色化菜单读作用域失败: {}", e);
                    return ApiResponse::<MenuTreeResponse>::from(TopemsError::Internal(
                        "查询角色化菜单失败".to_string(),
                    ))
                    .into_response();
                }
            };
            match sqlx::query_as::<_, DbMenuRow>(sqlx::AssertSqlSafe(sql))
                .fetch_all(&mut scope)
                .await
            {
                Ok(rows) => {
                    if let Err(e) = scope.commit().await {
                        tracing::error!("查询我的菜单失败（提交事务失败）: {}", e);
                        return ApiResponse::<MenuTreeResponse>::from(TopemsError::Internal(
                            format!("查询我的菜单失败（提交事务失败）: {}", e),
                        ))
                        .into_response();
                    }
                    let rows = std::sync::Arc::new(rows);
                    state.menu_cache.put(cache_key, rows.as_ref().clone());
                    rows
                }
                Err(e) => {
                    tracing::error!("查询角色化菜单失败: {}", e);
                    return ApiResponse::<MenuTreeResponse>::from(TopemsError::Internal(
                        "查询角色化菜单失败".to_string(),
                    ))
                    .into_response();
                }
            }
        }
    };

    let visible_rows: Vec<DbMenuRow> = rows
        .iter()
        .filter(|row| menu_visible_to_claims(&row.permissions, &claims))
        .cloned()
        .collect();
    let total = visible_rows.len();
    let items = build_menu_tree(&visible_rows);
    let data = MenuTreeResponse { items, total };

    let payload = serde_json::to_vec(&data).unwrap_or_default();
    let etag = menu_etag(&payload);
    if let Some(if_none_match) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if if_none_match == etag || if_none_match == "*" {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(value) = HeaderValue::from_str(&etag) {
                response.headers_mut().insert(header::ETAG, value);
            }
            return response;
        }
    }

    let mut response = api_success(data).into_response();
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    response
}

#[cfg(test)]
mod menu_visible_tests {
    use super::menu_visible_to_claims;
    use serde_json::json;
    use topems_shared_auth::auth::Claims;

    fn claims_with(permissions: &[&str]) -> Claims {
        Claims {
            sub: "00000000-0000-0000-0000-0000000000aa".to_string(),
            username: "tester".to_string(),
            role: "member".to_string(),
            roles: vec!["member".to_string()],
            permissions: permissions.iter().map(|p| (*p).to_string()).collect(),
            is_superuser: false,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: Some("00000000-0000-0000-0000-000000000001".to_string()),
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    #[test]
    fn legacy_single_permission_unchanged() {
        let value = Some(json!({"permission": "iam:user:read"}));
        assert!(menu_visible_to_claims(
            &value,
            &claims_with(&["iam:user:read"])
        ));
        // 旧数据不认租户域码：迁移落库但二进制未升级时，租户管理员仍看不到（安全侧）
        assert!(!menu_visible_to_claims(
            &value,
            &claims_with(&["tenant:iam:user:read"])
        ));
    }

    #[test]
    fn permissions_array_hits_either_side() {
        let value = Some(json!({
            "permission": "iam:user:read",
            "permissions": ["iam:user:read", "tenant:iam:user:read"]
        }));
        assert!(menu_visible_to_claims(
            &value,
            &claims_with(&["iam:user:read"])
        ));
        assert!(menu_visible_to_claims(
            &value,
            &claims_with(&["tenant:iam:user:read"])
        ));
        assert!(!menu_visible_to_claims(
            &value,
            &claims_with(&["tenant:iam:role:read"])
        ));
    }

    #[test]
    fn empty_or_malformed_array_falls_back_to_permission() {
        let empty = Some(json!({"permission": "iam:role:read", "permissions": []}));
        assert!(menu_visible_to_claims(
            &empty,
            &claims_with(&["iam:role:read"])
        ));

        let malformed = Some(json!({"permission": "iam:role:read", "permissions": [1, null]}));
        assert!(menu_visible_to_claims(
            &malformed,
            &claims_with(&["iam:role:read"])
        ));
        assert!(!menu_visible_to_claims(
            &malformed,
            &claims_with(&["tenant:iam:role:read"])
        ));
    }

    #[test]
    fn no_permission_declared_is_visible_and_superuser_wins() {
        assert!(menu_visible_to_claims(&Some(json!({})), &claims_with(&[])));
        assert!(menu_visible_to_claims(&None, &claims_with(&[])));

        let mut superuser = claims_with(&[]);
        superuser.is_superuser = true;
        assert!(menu_visible_to_claims(
            &Some(json!({"permissions": ["tenant:iam:user:read"]})),
            &superuser
        ));
    }
}
