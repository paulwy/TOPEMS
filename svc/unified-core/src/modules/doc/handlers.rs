use axum::{
    extract::{Path, Query, State},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::governance_handlers as gov;
use super::models::*;
use super::services::{
    CheckoutOutcome, DocumentService, FolderService, LockOutcome, RestoreVersionResult,
    TemplateService,
};
use crate::middleware::permission::require_permission;
use crate::AppState;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::tenant_scope::TenantScope;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{
    response::{ApiResponse, PaginatedResponse},
    TopemsError,
};
use topems_shared_db::scope::ScopedTxn;

async fn count_table_with_tenant(
    scope: &mut ScopedTxn<'_>,
    table: &str,
) -> Result<i64, sqlx::Error> {
    let v: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {}",
        table
    )))
    .fetch_one(&mut *scope)
    .await?;
    Ok(v)
}

async fn count_table_with_tenant_and_status(
    scope: &mut ScopedTxn<'_>,
    table: &str,
    status: &str,
) -> Result<i64, sqlx::Error> {
    let v: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE status = $1",
        table
    )))
    .bind(status)
    .fetch_one(&mut *scope)
    .await?;
    Ok(v)
}

async fn count_table_with_tenant_and_enabled(
    scope: &mut ScopedTxn<'_>,
    table: &str,
    is_enabled: bool,
) -> Result<i64, sqlx::Error> {
    let v: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE is_enabled = $1",
        table
    )))
    .bind(is_enabled)
    .fetch_one(&mut *scope)
    .await?;
    Ok(v)
}

async fn count_table_with_tenant_and_condition(
    scope: &mut ScopedTxn<'_>,
    table: &str,
    condition: &str,
) -> Result<i64, sqlx::Error> {
    let v: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE {}",
        table, condition
    )))
    .fetch_one(&mut *scope)
    .await?;
    Ok(v)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents",
    tag = "Doc",
    params(
        ("folder_id" = Option<Uuid>, Query, description = "目录ID，不传=全部"),
        ("keyword" = Option<String>, Query, description = "标题关键字"),
        ("search" = Option<String>, Query, description = "标题关键字（移动端字段名，等价 keyword）"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
    ),
    responses(
        (status = 200, description = "查询成功，返回 { items, files, total, page, page_size }"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_documents(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ListDocumentsQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    // web 传 `folder_id`，移动端传 `search`，两个都收。
    let keyword = query
        .keyword
        .or(query.search)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化文档列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化文档列表事务作用域失败".to_string(),
            ));
        }
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .list_documents(
            &mut scope,
            query.folder_id,
            keyword.as_deref(),
            page,
            page_size,
        )
        .await
    {
        Ok((items, total)) => ApiResponse::success(
            // `items` 与 `files` 同内容：web 两处页面分别读这两个键，移动端只读 `items`。
            serde_json::json!({
                "items": items,
                "files": items,
                "total": total,
                "page": page,
                "page_size": page_size,
            }),
            "查询成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("list_documents", e)),
    }
}

/// 文档列表查询参数（web 的 `folder_id`、移动端的 `page` / `pageSize` / `search` 都兼容）。
#[derive(Debug, serde::Deserialize)]
pub struct ListDocumentsQuery {
    pub folder_id: Option<Uuid>,
    pub keyword: Option<String>,
    pub search: Option<String>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
    pub page: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/shared-with-me",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_shared_with_me(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let user_id = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("无效的用户标识"),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化共享文档事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化共享文档事务作用域失败".to_string(),
            ));
        }
    };

    // B2-2：定向授权落在 collaborators（不另建定向关系表）；定向成员长期有效，
    // 不绑 token / 短过期，expiresAt 恒为 NULL；回收靠移除成员或变更角色。
    let fetched = sqlx::query(only_own_schema_query!(
        "public",
        r#"
        SELECT jsonb_build_object(
                   'shareId', s.id,
                   'permission', s.role,
                   'sharedBy', s.created_by,
                   'sharedAt', s.created_at,
                   'expiresAt', NULL,
                   'documentId', d.id,
                   'title', d.title,
                   'contentType', d.content_type,
                   'status', d.status,
                   'version', d.version,
                   'folderId', d.folder_id,
                   'createdBy', d.created_by,
                   'updatedAt', d.updated_at
               ) AS item
        FROM public.core_doc_document_collaborators s
        JOIN public.core_doc_documents d ON d.id = s.document_id AND d.deleted_at IS NULL
        WHERE s.deleted_at IS NULL
          AND s.user_id = $1
        ORDER BY s.created_at DESC
        LIMIT 200
        "#
    ))
    .bind(user_id)
    .fetch_all(&mut scope)
    .await;

    match fetched {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .filter_map(|r| r.try_get::<serde_json::Value, _>("item").ok())
                .collect();
            ApiResponse::success(serde_json::Value::Array(items), "查询成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("list_shared_with_me", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/my-checkouts",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_my_checkouts(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let user_id = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("无效的用户标识"),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化签出文档事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化签出文档事务作用域失败".to_string(),
            ));
        }
    };

    let fetched = sqlx::query(only_own_schema_query!(
        "public",
        r#"
        SELECT jsonb_build_object(
                   'checkoutId', c.id,
                   'checkedOutAt', c.checked_out_at,
                   'expiresAt', c.expires_at,
                   'note', c.note,
                   'documentId', d.id,
                   'title', d.title,
                   'status', d.status,
                   'version', d.version,
                   'createdBy', d.created_by,
                   'updatedAt', d.updated_at
               ) AS item
        FROM public.core_doc_document_checkouts c
        JOIN public.core_doc_documents d ON d.id = c.document_id AND d.deleted_at IS NULL
        WHERE c.deleted_at IS NULL
          AND c.released_at IS NULL
          AND c.checked_out_by = $1
        ORDER BY c.checked_out_at DESC
        LIMIT 200
        "#
    ))
    .bind(user_id)
    .fetch_all(&mut scope)
    .await;

    match fetched {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .filter_map(|r| r.try_get::<serde_json::Value, _>("item").ok())
                .collect();
            ApiResponse::success(serde_json::Value::Array(items), "查询成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("list_my_checkouts", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/{document_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
    ),
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_document(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<Option<Document>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化文档详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化文档详情事务作用域失败".to_string(),
            ));
        }
    };
    let service = DocumentService::new(state.db.clone());
    match service.get_document(&mut scope, document_id).await {
        Ok(document) => ApiResponse::success(document, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("get_document", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents",
    tag = "Doc",
    request_body = serde_json::Value,
    responses(
        (status = 201, description = "创建成功"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_document(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateDocumentRequest>,
) -> ApiResponse<Document> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    let created_by = claims.username.clone();
    match service
        .create_document(txn, tenant_id, req, &created_by)
        .await
    {
        Ok(document) => ApiResponse::success(document, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("create_document", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_document(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(req): Json<UpdateDocumentRequest>,
) -> ApiResponse<Option<Document>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    let updated_by = claims.username.clone();
    match service
        .update_document(txn, tenant_id, document_id, req, &updated_by)
        .await
    {
        Ok(Some(document)) => ApiResponse::success(Some(document), "更新成功"),
        Ok(None) => ApiResponse::not_found("文档不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("update_document", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/documents/{document_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_document(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<bool> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.delete_document(txn, tenant_id, document_id).await {
        Ok(deleted) => ApiResponse::success(deleted, "删除成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("delete_document", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_templates(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<Template>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化模板列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化模板列表事务作用域失败".to_string(),
            ));
        }
    };
    let service = TemplateService::new();
    match service.list_templates(&mut scope).await {
        Ok(templates) => ApiResponse::success(templates, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("list_templates", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/categories",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_template_categories(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<String>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化模板分类事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化模板分类事务作用域失败".to_string(),
            ));
        }
    };
    let service = TemplateService::new();
    match service.list_categories(&mut scope).await {
        Ok(categories) => ApiResponse::success(categories, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("list_template_categories", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_template(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<Option<Template>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化模板详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化模板详情事务作用域失败".to_string(),
            ));
        }
    };
    let service = TemplateService::new();
    match service.get_template(&mut scope, template_id).await {
        Ok(template) => ApiResponse::success(template, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("get_template", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates",
    tag = "Doc",
    request_body = serde_json::Value,
    responses(
        (status = 201, description = "创建成功"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateTemplateRequest>,
) -> ApiResponse<Template> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = TemplateService::new();
    let created_by = claims.username.clone();
    match service
        .create_template(txn, tenant_id, req, &created_by)
        .await
    {
        Ok(template) => ApiResponse::success(template, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("create_template", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(req): Json<UpdateTemplateRequest>,
) -> ApiResponse<Option<Template>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = TemplateService::new();
    match service
        .update_template(txn, tenant_id, template_id, req)
        .await
    {
        Ok(Some(template)) => ApiResponse::success(Some(template), "更新成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("update_template", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/templates/{template_id}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<bool> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = TemplateService::new();
    match service.delete_template(txn, tenant_id, template_id).await {
        Ok(deleted) => ApiResponse::success(deleted, "删除成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("delete_template", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/folders",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_folders(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<Folder>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化文件夹列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化文件夹列表事务作用域失败".to_string(),
            ));
        }
    };
    let service = FolderService::new();
    match service.list_folders(&mut scope).await {
        Ok(folders) => ApiResponse::success(folders, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("list_folders", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/folders/{folder_id}",
    tag = "Doc",
    params(
        ("folder_id" = Uuid, Path, description = "文件夹ID"),
    ),
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_folder(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(folder_id): Path<Uuid>,
) -> ApiResponse<Option<Folder>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化文件夹详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化文件夹详情事务作用域失败".to_string(),
            ));
        }
    };
    let service = FolderService::new();
    match service.get_folder(&mut scope, folder_id).await {
        Ok(folder) => ApiResponse::success(folder, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("get_folder", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/folders",
    tag = "Doc",
    request_body = serde_json::Value,
    responses(
        (status = 201, description = "创建成功"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_folder(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateFolderRequest>,
) -> ApiResponse<Folder> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = FolderService::new();
    let created_by = claims.username.clone();
    match service
        .create_folder(txn, tenant_id, req, &created_by)
        .await
    {
        Ok(folder) => ApiResponse::success(folder, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("create_folder", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/folders/{folder_id}",
    tag = "Doc",
    params(
        ("folder_id" = Uuid, Path, description = "文件夹ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_folder(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(folder_id): Path<Uuid>,
    Json(req): Json<UpdateFolderRequest>,
) -> ApiResponse<Option<Folder>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = FolderService::new();
    match service.update_folder(txn, tenant_id, folder_id, req).await {
        Ok(Some(folder)) => ApiResponse::success(Some(folder), "更新成功"),
        Ok(None) => ApiResponse::not_found("文件夹不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("update_folder", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/folders/{folder_id}",
    tag = "Doc",
    params(
        ("folder_id" = Uuid, Path, description = "文件夹ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_folder(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(folder_id): Path<Uuid>,
) -> ApiResponse<bool> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = FolderService::new();
    match service.delete_folder(txn, tenant_id, folder_id).await {
        Ok(deleted) => ApiResponse::success(deleted, "删除成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("delete_folder", e)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocDashboardStats {
    pub total_documents: i64,
    pub published_documents: i64,
    pub draft_documents: i64,
    pub archived_documents: i64,
    pub total_folders: i64,
    pub total_templates: i64,
    pub active_templates: i64,
    pub this_month_created: i64,
    pub this_month_updated: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:dashboard:read"])),
    path = "/api/core/doc/dashboard",
    tag = "Doc",
    responses(
        (status = 200, description = "查询成功"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_dashboard_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DocDashboardStats> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化文档仪表盘事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化文档仪表盘事务作用域失败".to_string(),
            ));
        }
    };

    let total_documents = count_table_with_tenant(&mut scope, "public.core_doc_documents").await;
    let published_documents =
        count_table_with_tenant_and_status(&mut scope, "public.core_doc_documents", "published")
            .await;
    let draft_documents =
        count_table_with_tenant_and_status(&mut scope, "public.core_doc_documents", "draft").await;
    let archived_documents = count_table_with_tenant_and_condition(
        &mut scope,
        "public.core_doc_documents",
        "archived_at IS NOT NULL",
    )
    .await;

    let total_folders = count_table_with_tenant(&mut scope, "public.core_doc_folders").await;
    let total_templates = count_table_with_tenant(&mut scope, "public.core_doc_templates").await;
    let active_templates =
        count_table_with_tenant_and_enabled(&mut scope, "public.core_doc_templates", true).await;

    let this_month_created = count_table_with_tenant_and_condition(
        &mut scope,
        "public.core_doc_documents",
        "DATE_TRUNC('month', created_at) = DATE_TRUNC('month', NOW())",
    )
    .await;
    let this_month_updated = count_table_with_tenant_and_condition(
        &mut scope,
        "public.core_doc_documents",
        "DATE_TRUNC('month', updated_at) = DATE_TRUNC('month', NOW())",
    )
    .await;

    // 任一 count 失败都向上暴露（不再吞错伪装成 0），整事务回滚后返回 500。
    let (total_documents, published_documents, draft_documents, archived_documents) = match (
        total_documents,
        published_documents,
        draft_documents,
        archived_documents,
    ) {
        (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
        (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
            tracing::error!("get_dashboard_handler 统计查询失败: {}", e);
            return ApiResponse::server_error("仪表盘统计失败");
        }
    };
    let (total_folders, total_templates, active_templates) =
        match (total_folders, total_templates, active_templates) {
            (Ok(a), Ok(b), Ok(c)) => (a, b, c),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                tracing::error!("get_dashboard_handler 统计查询失败: {}", e);
                return ApiResponse::server_error("仪表盘统计失败");
            }
        };
    let (this_month_created, this_month_updated) = match (this_month_created, this_month_updated) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("get_dashboard_handler 统计查询失败: {}", e);
            return ApiResponse::server_error("仪表盘统计失败");
        }
    };

    let stats = DocDashboardStats {
        total_documents,
        published_documents,
        draft_documents,
        archived_documents,
        total_folders,
        total_templates,
        active_templates,
        this_month_created,
        this_month_updated,
    };

    ApiResponse::success(stats, "查询成功")
}

pub fn create_routes(state: &AppState) -> Router<AppState> {
    // Batch40: split flagged bare endpoints into permission-grouped sub-routers.
    // Read endpoints (doc:read)
    let read = Router::new()
        .route("/documents", axum::routing::get(list_documents))
        .route("/documents/{document_id}", axum::routing::get(get_document))
        .route(
            "/documents/shared-with-me",
            axum::routing::get(list_shared_with_me),
        )
        .route(
            "/documents/my-checkouts",
            axum::routing::get(list_my_checkouts),
        )
        .route("/folders", axum::routing::get(list_folders))
        .route("/folders/{folder_id}", axum::routing::get(get_folder))
        .route(
            "/templates/categories",
            axum::routing::get(list_template_categories),
        )
        .route(
            "/documents/{document_id}/versions",
            axum::routing::get(list_document_versions),
        )
        .route(
            "/documents/{document_id}/versions/{version}",
            axum::routing::get(get_document_version),
        )
        // batch41: rest 组读类路由补挂 doc:read
        .route("/templates", axum::routing::get(list_templates))
        .route(
            "/templates/approvals/pending",
            axum::routing::get(list_pending_approvals_stub),
        )
        .route(
            "/templates/approvals/my-pending",
            axum::routing::get(list_my_pending_stub),
        )
        .route(
            "/templates/approvals/my-submitted",
            axum::routing::get(list_my_submitted_stub),
        )
        .route(
            "/templates/approvals/my-history",
            axum::routing::get(list_my_history_stub),
        )
        .route(
            "/templates/approvals/{approval_id}",
            axum::routing::get(gov::get_approval),
        )
        .route(
            "/templates/usage/stats",
            axum::routing::get(get_usage_stats_stub),
        )
        .route(
            "/templates/usage/top",
            axum::routing::get(get_top_templates_stub),
        )
        .route("/templates/{template_id}", axum::routing::get(get_template))
        .route(
            "/templates/{template_id}/render",
            axum::routing::post(gov::render_template),
        )
        .route(
            "/templates/{template_id}/approvals",
            axum::routing::get(list_template_approvals_stub),
        )
        .route(
            "/templates/{template_id}/assignments",
            axum::routing::get(list_assignments_stub),
        )
        .route(
            "/templates/{template_id}/usage",
            axum::routing::get(gov::get_template_usage),
        )
        .route(
            "/templates/{template_id}/export",
            axum::routing::post(gov::export_template),
        )
        .route(
            "/templates/{template_id}/dependencies",
            axum::routing::get(list_dependencies_stub),
        )
        .route(
            "/templates/{template_id}/versions/history",
            axum::routing::get(get_version_history_stub),
        )
        .route(
            "/templates/{template_id}/versions/changelog",
            axum::routing::get(get_changelog_stub),
        )
        .route(
            "/templates/{template_id}/versions/compare",
            axum::routing::post(gov::compare_template_versions),
        )
        .route(
            "/templates/{template_id}/versions",
            axum::routing::get(gov::list_template_versions),
        )
        .route(
            "/templates/{template_id}/versions/{version}",
            axum::routing::get(gov::get_template_version),
        )
        .route(
            "/templates/{template_id}/versions/{version}/diff",
            axum::routing::get(gov::diff_template_version),
        )
        .route(
            "/documents/{document_id}/diff/{version_a}/{version_b}",
            axum::routing::get(diff_versions),
        )
        .route(
            "/documents/{document_id}/lock",
            axum::routing::get(get_lock),
        )
        .route(
            "/documents/{document_id}/collaborators",
            axum::routing::get(list_collaborators),
        )
        .route(
            "/documents/{document_id}/comments",
            axum::routing::get(list_comments),
        )
        .route(
            "/documents/{document_id}/activities",
            axum::routing::get(list_activities),
        )
        .route(
            "/documents/{document_id}/share",
            axum::routing::get(list_shares),
        )
        .route("/workspaces", axum::routing::get(gov::list_workspaces))
        .route(
            "/workspaces/{workspace_id}",
            axum::routing::get(gov::get_workspace),
        )
        .route(
            "/workspaces/{workspace_id}/tree",
            axum::routing::get(get_workspace_tree_stub),
        )
        .route(
            "/workspaces/{workspace_id}/trash",
            axum::routing::get(list_trash_stub),
        )
        .route(
            "/workspaces/{workspace_id}/search",
            axum::routing::get(search_workspace_stub),
        )
        .route(
            "/workspaces/{workspace_id}/stats",
            axum::routing::get(get_workspace_stats_stub),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("doc:read"),
        ));

    // Dashboard endpoint (doc:dashboard:read)
    let dashboard = Router::new()
        .route("/dashboard", axum::routing::get(get_dashboard_handler))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("doc:dashboard:read"),
        ));

    // Write endpoints (doc:write)
    let write = Router::new()
        .route("/documents", axum::routing::post(create_document))
        .route(
            "/documents/{document_id}",
            axum::routing::put(update_document),
        )
        .route("/folders", axum::routing::post(create_folder))
        .route("/folders/{folder_id}", axum::routing::put(update_folder))
        .route(
            "/documents/{document_id}/versions/{version}/restore",
            axum::routing::post(restore_document_version),
        )
        // batch41: rest 组写类路由补挂 doc:write
        .route("/templates", axum::routing::post(create_template))
        .route(
            "/templates/{template_id}",
            axum::routing::put(update_template),
        )
        .route(
            "/templates/{template_id}/duplicate",
            axum::routing::post(gov::duplicate_template),
        )
        .route(
            "/templates/{template_id}/toggle-status",
            axum::routing::put(gov::toggle_template_status),
        )
        .route(
            "/templates/{template_id}/approvals",
            axum::routing::post(gov::create_approval),
        )
        .route(
            "/templates/{template_id}/submit",
            axum::routing::post(gov::submit_template),
        )
        .route(
            "/templates/{template_id}/assignments",
            axum::routing::post(gov::create_assignment),
        )
        .route(
            "/templates/{template_id}/clone",
            axum::routing::post(gov::clone_template),
        )
        .route(
            "/templates/{template_id}/dependencies",
            axum::routing::post(gov::add_dependency),
        )
        .route(
            "/templates/{template_id}/versions",
            axum::routing::post(gov::create_template_version),
        )
        .route(
            "/templates/{template_id}/versions/{version}",
            axum::routing::put(gov::update_template_version),
        )
        .route(
            "/templates/{template_id}/versions/{version}/activate",
            axum::routing::post(gov::activate_template_version),
        )
        .route(
            "/templates/{template_id}/versions/{version}/rollback",
            axum::routing::post(gov::rollback_template_version),
        )
        .route(
            "/templates/{template_id}/versions/{version}/fork",
            axum::routing::post(gov::fork_template_version),
        )
        .route(
            "/templates/approvals/{approval_id}/approve",
            axum::routing::post(gov::approve_approval),
        )
        .route(
            "/templates/approvals/{approval_id}/reject",
            axum::routing::post(gov::reject_approval),
        )
        .route(
            "/templates/approvals/{approval_id}/cancel",
            axum::routing::post(gov::cancel_approval),
        )
        .route(
            "/documents/{document_id}/versions/{version}/publish",
            axum::routing::post(publish_version),
        )
        .route(
            "/documents/{document_id}/versions/{version}/unpublish",
            axum::routing::post(unpublish_version),
        )
        .route(
            "/documents/{document_id}/lock",
            axum::routing::post(acquire_lock),
        )
        .route(
            "/documents/{document_id}/checkout",
            axum::routing::post(checkout_document).delete(release_checkout),
        )
        .route(
            "/documents/{document_id}/collaborators",
            axum::routing::post(add_collaborators),
        )
        .route(
            "/documents/{document_id}/collaborators/{user_id}",
            axum::routing::put(update_collaborator),
        )
        .route(
            "/documents/{document_id}/comments",
            axum::routing::post(create_comment),
        )
        .route(
            "/documents/{document_id}/comments/{comment_id}",
            axum::routing::put(update_comment),
        )
        .route(
            "/documents/{document_id}/share",
            axum::routing::post(create_share),
        )
        .route("/workspaces", axum::routing::post(gov::create_workspace))
        .route(
            "/workspaces/{workspace_id}",
            axum::routing::put(gov::update_workspace),
        )
        .route(
            "/workspaces/{workspace_id}/move",
            axum::routing::post(move_items_stub),
        )
        .route(
            "/workspaces/{workspace_id}/copy",
            axum::routing::post(copy_items_stub),
        )
        .route(
            "/workspaces/{workspace_id}/sort",
            axum::routing::post(sort_items_stub),
        )
        .route(
            "/workspaces/{workspace_id}/restore/{item_id}",
            axum::routing::post(gov::restore_from_trash),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("doc:write"),
        ));

    // Admin/delete endpoints (doc:admin)
    let admin = Router::new()
        .route(
            "/documents/{document_id}",
            axum::routing::delete(delete_document),
        )
        .route("/folders/{folder_id}", axum::routing::delete(delete_folder))
        .route(
            "/templates/{template_id}",
            axum::routing::delete(delete_template),
        )
        // batch41: rest 组删除/管理类路由补挂 doc:admin
        .route(
            "/templates/{template_id}/assignments/{assignment_id}",
            axum::routing::delete(delete_assignment_stub),
        )
        .route(
            "/templates/{template_id}/dependencies/{dep_id}",
            axum::routing::delete(remove_dependency_stub),
        )
        .route(
            "/templates/{template_id}/versions/{version}",
            axum::routing::delete(delete_template_version_stub),
        )
        .route(
            "/documents/{document_id}/lock",
            axum::routing::delete(release_lock),
        )
        .route(
            "/documents/{document_id}/collaborators/{user_id}",
            axum::routing::delete(remove_collaborator),
        )
        .route(
            "/documents/{document_id}/comments/{comment_id}",
            axum::routing::delete(delete_comment),
        )
        .route(
            "/documents/{document_id}/share/{share_id}",
            axum::routing::delete(delete_share),
        )
        .route(
            "/workspaces/{workspace_id}",
            axum::routing::delete(delete_workspace_stub),
        )
        .route(
            "/workspaces/{workspace_id}/trash/{item_id}",
            axum::routing::delete(delete_from_trash_stub),
        )
        .route(
            "/workspaces/{workspace_id}/empty-trash",
            axum::routing::post(empty_trash_stub),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("doc:admin"),
        ));

    // batch41: rest 组业务路由已全部分类并入 read/write/admin 组，仅剩健康检查探针。
    // /health 保持 auth-only（不挂任何 doc:* 权限）：它是负载均衡/容器编排的存活探针，
    // 不应依赖业务权限码——探针失败会导致实例被摘除，与用户授权状态无关。
    let rest = Router::new().route("/health", axum::routing::get(doc_health));

    read.merge(dashboard).merge(write).merge(admin).merge(rest)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/{document_id}/versions",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
    ),
    responses(
        (status = 200, description = "版本列表", body = ApiResponse<Vec<DocumentVersion>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_document_versions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<Vec<DocumentVersion>> {
    // A/B 类读路径：普通用户按 Claims 租户过滤；超管/服务令牌走显式系统通道。
    // 版本表本身没有 tenant_id 与 RLS，归属校验由 JOIN 文档表的谓词完成。
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.doc.list_document_versions",
        "public.core_doc_document_versions",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::from(TopemsError::ValidationFailed(message)),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.list_versions(txn, &scope, document_id).await {
        Ok(versions) => ApiResponse::success(versions, "查询成功"),
        Err(e) => {
            tracing::error!("查询文档版本失败: {}", e);
            ApiResponse::server_error("查询文档版本失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/{document_id}/versions/{version}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "版本详情", body = ApiResponse<DocumentVersion>),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_document_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<DocumentVersion> {
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.doc.get_document_version",
        "public.core_doc_document_versions",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::from(TopemsError::ValidationFailed(message)),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.get_version(txn, &scope, document_id, version).await {
        Ok(Some(v)) => ApiResponse::success(v, "查询成功"),
        Ok(None) => ApiResponse::not_found("文档版本不存在"),
        Err(e) => {
            tracing::error!("查询文档版本失败: {}", e);
            ApiResponse::server_error("查询文档版本失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/versions/{version}/restore",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "恢复成功", body = ApiResponse<Document>),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "恢复失败"),
    ),
)]
pub async fn restore_document_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<Document> {
    // C 类写路径：只允许租户内用户，缺失/非法租户直接 400，不做全量降级。
    let tenant_id = match TenantScope::require_tenant(&claims) {
        Ok(scope) => match scope.tenant_id() {
            Some(tenant_id) => tenant_id,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "缺少租户上下文".to_string(),
                ))
            }
        },
        Err((_, message)) => return ApiResponse::from(TopemsError::ValidationFailed(message)),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .restore_version(
            txn,
            tenant_id,
            document_id,
            version,
            Some(claims.sub.as_str()),
            claims.username.as_str(),
        )
        .await
    {
        Ok(RestoreVersionResult::Restored(doc)) => ApiResponse::success(*doc, "恢复成功"),
        Ok(RestoreVersionResult::DocumentNotFound) => ApiResponse::not_found("文档不存在"),
        Ok(RestoreVersionResult::VersionNotFound) => ApiResponse::not_found("文档版本不存在"),
        Err(e) => {
            tracing::error!("恢复文档版本失败: {}", e);
            ApiResponse::server_error("恢复文档版本失败")
        }
    }
}

// =============================================================================
// V290 doc 前端契约收口 stub handlers —— 待上游支持
// 集合类 → 空列表；详情类 → HTTP200+内层404；写操作 → ack 成功
// =============================================================================

/// 空分页响应快捷构造
fn empty_paged() -> PaginatedResponse<serde_json::Value> {
    PaginatedResponse::new(vec![], 0, 1, 20)
}

// ---------- health ----------

#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/health",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn doc_health() -> ApiResponse<String> {
    ApiResponse::success("ok".to_string(), "服务正常")
}

// ---------- 协作：协作者 ----------

/// 协作者列表。
///
/// 这里原来是 stub，恒返回空数组；而同一张表的 PUT（upsert_collaborator）
/// 是真写。结果是「加进去的协作者永远读不出来」，写读不一致。改为真实查询。
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/documents/{document_id}/collaborators",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    responses((status = 200, description = "ok")),
)]
pub async fn list_collaborators(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .list_collaborators(txn, tenant_id, document_id)
        .await
    {
        Ok(items) => ApiResponse::success(items, "查询成功"),
        Err(e) => {
            tracing::error!("查询协作者失败: {}", e);
            ApiResponse::server_error("查询协作者失败")
        }
    }
}

/// 批量添加协作者。
///
/// 请求体与前端 `AddCollaboratorRequest` 对齐：`{ user_ids: [...], permission }`。
/// 逐条走 upsert（表唯一键是 (document_id, user_id)，重复添加只改权限，
/// 不产生重复行）；文档不存在时 upsert 返回 None，此处明确 404 而不是假成功。
///
/// 此前这里是 stub：返回 200 + 空数组「操作成功」，什么都没写。前端接上后
/// 会表现为「提示添加成功、列表里没有」，是最难查的一类缺陷。
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/documents/{document_id}/collaborators",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "ok"),
        (status = 404, description = "文档不存在"),
    ),
)]
pub async fn add_collaborators(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 前端用 permission，历史调用方可能用 role；两者都认。
    let role = body
        .get("permission")
        .or_else(|| body.get("role"))
        .and_then(|v| v.as_str())
        .unwrap_or("viewer")
        .to_string();
    let user_ids: Vec<Uuid> = body
        .get("user_ids")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter_map(|s| Uuid::parse_str(s).ok())
                .collect()
        })
        .unwrap_or_default();
    if user_ids.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "user_ids 不能为空".to_string(),
        ));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    let mut added = Vec::with_capacity(user_ids.len());
    for user_id in user_ids {
        match service
            .upsert_collaborator(
                txn,
                tenant_id,
                document_id,
                user_id,
                None,
                &role,
                Some(claims.username.as_str()),
            )
            .await
        {
            Ok(Some(value)) => added.push(value),
            Ok(None) => return ApiResponse::not_found("文档不存在"),
            Err(e) => {
                tracing::error!("添加协作者失败: {}", e);
                return ApiResponse::server_error("添加协作者失败");
            }
        }
    }
    ApiResponse::success(added, "操作成功")
}

/// 更新协作者权限（upsert：不存在的协作者会被授予该角色）。
///
/// 表 public.core_doc_document_collaborators 的唯一键是 (document_id, user_id)，
/// 因此同一用户重复 PUT 只改权限，不产生重复行。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/collaborators/{user_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("user_id" = Uuid, Path, description = "用户ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 404, description = "文档不存在"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_collaborator(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, user_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 前端 UpdateCollaboratorRequest 发的是 { permission }，历史调用方发 { role }。
    // 此前只读 role：前端传 permission 时静默落到默认 viewer —— 改权限看似成功、
    // 实际被降级，是最难察觉的一类「假成功」。
    let role = body
        .get("permission")
        .or_else(|| body.get("role"))
        .and_then(|v| v.as_str())
        .unwrap_or("viewer")
        .to_string();
    let user_name = body
        .get("user_name")
        .or_else(|| body.get("username"))
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .upsert_collaborator(
            txn,
            tenant_id,
            document_id,
            user_id,
            user_name,
            &role,
            Some(claims.username.as_str()),
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "更新成功"),
        Ok(None) => ApiResponse::not_found("文档不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("update_collaborator", e)),
    }
}

/// 移除协作者（软删）。
///
/// 此前是 stub：返回 200「删除成功」，行还在表里，列表刷新协作者仍在。
#[utoipa::path(
    security(("BearerAuth" = ["doc:admin"])),
    delete,
    path = "/api/core/doc/documents/{document_id}/collaborators/{user_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("user_id" = Uuid, Path, description = "用户ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "协作者不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn remove_collaborator(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((document_id, user_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.remove_collaborator(txn, document_id, user_id).await {
        Ok(true) => ApiResponse::success_no_data("删除成功"),
        Ok(false) => ApiResponse::not_found("协作者不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("remove_collaborator", e)),
    }
}

// ---------- 协作：评论 ----------

/// 评论列表（分页，可按 resolved 过滤）。
///
/// 此前是 stub，恒返回空页：`create_comment` 写进去的评论在列表里永远看不到。
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/documents/{document_id}/comments",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("resolved" = Option<bool>, Query, description = "按已解决状态过滤"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
    ),
    responses((status = 200, description = "ok")),
)]
pub async fn list_comments(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(document_id): Path<Uuid>,
    Query(query): Query<CommentListQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .list_comments(txn, document_id, query.resolved, page, page_size)
        .await
    {
        Ok((items, total)) => ApiResponse::success(
            PaginatedResponse::new(items, total, page, page_size),
            "查询成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("list_comments", e)),
    }
}

/// 评论列表查询参数（与前端 `listComments` 的 params 对齐）。
#[derive(Debug, serde::Deserialize)]
pub struct CommentListQuery {
    pub resolved: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

/// 创建评论：`{ content, parent_id? }`，parent_id 必须在同文档内。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/comments",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功"),
        (status = 400, description = "评论内容不能为空 / 父评论不存在"),
        (status = 404, description = "文档不存在"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_comment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let content = body
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if content.is_empty() {
        return ApiResponse::bad_request("评论内容不能为空");
    }
    let parent_id = body
        .get("parent_id")
        .and_then(|v| v.as_str())
        .and_then(|v| Uuid::parse_str(v).ok());
    let author_id = Uuid::parse_str(&claims.sub).ok();
    let author_name = body
        .get("author_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&claims.username)
        .to_string();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .create_comment(
            txn,
            tenant_id,
            document_id,
            author_id,
            &author_name,
            parent_id,
            &content,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "创建成功"),
        Ok(None) => ApiResponse::not_found("文档或父评论不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("create_comment", e)),
    }
}

/// 更新评论：`{ content?, resolved? }`，两个字段都可缺省。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/comments/{comment_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("comment_id" = Uuid, Path, description = "评论ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 404, description = "评论不存在"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_comment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, comment_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let content = body
        .get("content")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    let resolved = body.get("resolved").and_then(|v| v.as_bool());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .update_comment(txn, tenant_id, document_id, comment_id, content, resolved)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "更新成功"),
        Ok(None) => ApiResponse::not_found("评论不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("update_comment", e)),
    }
}

/// 删除评论（软删）。此前是 stub：返回 200，评论仍在。
#[utoipa::path(
    security(("BearerAuth" = ["doc:admin"])),
    delete,
    path = "/api/core/doc/documents/{document_id}/comments/{comment_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("comment_id" = Uuid, Path, description = "评论ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "评论不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_comment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((document_id, comment_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.delete_comment(txn, document_id, comment_id).await {
        Ok(true) => ApiResponse::success_no_data("删除成功"),
        Ok(false) => ApiResponse::not_found("评论不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("delete_comment", e)),
    }
}

// ---------- 协作：活动记录 ----------

/// 文档活动记录：由版本 / 评论 / 分享 / 协作者四张真实表派生。
///
/// 支持 `action`（edit/comment/share）、`user_id`、`start_date`、`end_date` 过滤与分页；
/// `view`、`download` 无埋点表，不会出现在结果里。
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/documents/{document_id}/activities",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("action" = Option<String>, Query, description = "事件类型：edit/comment/share"),
        ("user_id" = Option<String>, Query, description = "操作人 username"),
        ("start_date" = Option<String>, Query, description = "起始时间（RFC3339）"),
        ("end_date" = Option<String>, Query, description = "结束时间（RFC3339）"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
    ),
    responses(
        (status = 200, description = "查询成功"),
        (status = 400, description = "时间格式不合法"),
        (status = 404, description = "文档不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_activities(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(document_id): Path<Uuid>,
    Query(query): Query<ActivityListQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let parse = |v: &Option<String>| -> Result<Option<chrono::DateTime<chrono::Utc>>, String> {
        match v {
            None => Ok(None),
            Some(s) if s.trim().is_empty() => Ok(None),
            Some(s) => chrono::DateTime::parse_from_rfc3339(s)
                .map(|d| Some(d.with_timezone(&chrono::Utc)))
                .map_err(|_| format!("时间格式不合法：{s}（应为 RFC3339）")),
        }
    };
    let start = match parse(&query.start_date) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let end = match parse(&query.end_date) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .list_activities(
            txn,
            document_id,
            query.action.as_deref(),
            query.user_id.as_deref(),
            start,
            end,
            page,
            page_size,
        )
        .await
    {
        Ok(Some((items, total))) => ApiResponse::success(
            PaginatedResponse::new(items, total, page, page_size),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("文档不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("list_activities", e)),
    }
}

/// 活动流查询参数（与前端 `listActivities` 的 params 对齐）。
#[derive(Debug, serde::Deserialize)]
pub struct ActivityListQuery {
    pub action: Option<String>,
    pub user_id: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------- 协作：分享 ----------

/// 创建分享链接：`{ share_type?, permission?, target_id?, expires_in_days? }`。
/// token 由后端生成（UUID 去横线），返回体里带可直接打开的 `url`。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/share",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功"),
        (status = 404, description = "文档不存在"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_share(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let share_type = body
        .get("share_type")
        .and_then(|v| v.as_str())
        .unwrap_or("link")
        .to_string();
    let permission = body
        .get("permission")
        .and_then(|v| v.as_str())
        .unwrap_or("read")
        .to_string();
    let target_id = body
        .get("target_id")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    let expires_at = body
        .get("expires_in_days")
        .and_then(|v| v.as_i64())
        .map(|days| chrono::Utc::now() + chrono::Duration::days(days.clamp(1, 365)));
    let token = Uuid::new_v4().simple().to_string();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .create_share(
            txn,
            tenant_id,
            document_id,
            &claims.username,
            &share_type,
            &permission,
            target_id,
            &token,
            expires_at,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "创建成功"),
        Ok(None) => ApiResponse::not_found("文档不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("create_share", e)),
    }
}

/// 分享链接列表（未删、未过期）。
///
/// 此前是 stub：`create_share` 每次都能生成 token，列表却恒为空。
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/documents/{document_id}/share",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    responses((status = 200, description = "查询成功")),
)]
pub async fn list_shares(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.list_shares(txn, document_id).await {
        Ok(items) => ApiResponse::success(items, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("list_shares", e)),
    }
}

/// 删除分享链接（软删）。此前是 stub：ack 200，token 依旧可用。
#[utoipa::path(
    security(("BearerAuth" = ["doc:admin"])),
    delete,
    path = "/api/core/doc/documents/{document_id}/share/{share_id}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("share_id" = Uuid, Path, description = "分享ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "分享不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_share(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((document_id, share_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.delete_share(txn, document_id, share_id).await {
        Ok(true) => ApiResponse::success_no_data("删除成功"),
        Ok(false) => ApiResponse::not_found("分享不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("delete_share", e)),
    }
}

// ---------- 版本控制扩展 ----------

/// 发布版本：发布态写在版本行上，同时回写文档的 published_at/published_by。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/versions/{version}/publish",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "发布成功"),
        (status = 404, description = "文档或版本不存在"),
        (status = 500, description = "发布失败"),
    ),
)]
pub async fn publish_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .publish_version(txn, tenant_id, document_id, version, &claims.username)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "发布成功"),
        Ok(None) => ApiResponse::not_found("文档或版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("publish_version", e)),
    }
}

/// 取消发布版本。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/versions/{version}/unpublish",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "取消发布成功"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "取消失败"),
    ),
)]
pub async fn unpublish_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .unpublish_version(txn, tenant_id, document_id, version)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "取消发布成功"),
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("unpublish_version", e)),
    }
}

/// 版本对比：返回行级多重集差异（added/removed 明细 + 计数）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/documents/{document_id}/diff/{version_a}/{version_b}",
    tag = "Doc",
    params(
        ("document_id" = Uuid, Path, description = "文档ID"),
        ("version_a" = i32, Path, description = "基线版本号"),
        ("version_b" = i32, Path, description = "对比版本号"),
    ),
    responses(
        (status = 200, description = "对比结果"),
        (status = 404, description = "文档或任一版本不存在"),
        (status = 500, description = "对比失败"),
    ),
)]
pub async fn diff_versions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((document_id, version_a, version_b)): Path<(Uuid, i32, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .diff_versions(txn, tenant_id, document_id, version_a, version_b)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "对比成功"),
        Ok(None) => ApiResponse::not_found("文档或版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("diff_versions", e)),
    }
}

/// 查询文档当前编辑锁。无活锁返回 `data: null`，文档不存在返回 404。
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/documents/{document_id}/lock",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    responses(
        (status = 200, description = "查询成功，无锁时 data 为 null"),
        (status = 404, description = "文档不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_lock(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<Option<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.get_lock(txn, document_id).await {
        Ok(Some(lock)) => ApiResponse::success(lock, "查询成功"),
        Ok(None) => ApiResponse::not_found("文档不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("get_lock", e)),
    }
}

/// 加锁：`{ ttl_minutes? }`。他人持锁未过期时返回 409，并在 message 里带持锁人。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/documents/{document_id}/lock",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "加锁成功"),
        (status = 404, description = "文档不存在"),
        (status = 409, description = "文档已被他人锁定"),
        (status = 500, description = "加锁失败"),
    ),
)]
pub async fn acquire_lock(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let ttl_minutes = body
        .get("ttl_minutes")
        .and_then(|v| v.as_i64())
        .unwrap_or(15);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .acquire_lock(txn, tenant_id, document_id, &claims.username, ttl_minutes)
        .await
    {
        Ok(LockOutcome::Granted(value)) => ApiResponse::success(value, "加锁成功"),
        Ok(LockOutcome::DocumentNotFound) => ApiResponse::not_found("文档不存在"),
        Ok(LockOutcome::LockedBy(who)) => {
            ApiResponse::conflict(&format!("文档已被 {} 锁定，请稍后重试或联系其解锁", who))
        }
        Err(e) => ApiResponse::from(TopemsError::internal("acquire_lock", e)),
    }
}

/// 解锁。只允许持锁人解；他人持锁返回 409。无活锁时幂等返回成功。
///
/// 此前是 stub：ack 200 但 `locked_by` 一直留着，别人永远抢不到锁。
#[utoipa::path(
    security(("BearerAuth" = ["doc:admin"])),
    delete,
    path = "/api/core/doc/documents/{document_id}/lock",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    responses(
        (status = 200, description = "解锁成功"),
        (status = 404, description = "文档不存在"),
        (status = 409, description = "锁被他人持有"),
        (status = 500, description = "解锁失败"),
    ),
)]
pub async fn release_lock(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .release_lock(txn, document_id, &claims.username)
        .await
    {
        Ok(LockOutcome::Granted(_)) => ApiResponse::success_no_data("解锁成功"),
        Ok(LockOutcome::DocumentNotFound) => ApiResponse::not_found("文档不存在"),
        Ok(LockOutcome::LockedBy(who)) => {
            ApiResponse::conflict(&format!("文档当前由 {} 锁定，无法代为解锁", who))
        }
        Err(e) => ApiResponse::from(TopemsError::internal("release_lock", e)),
    }
}

/// 登记文档签出（持久登记表）。
///
/// 与短时编辑锁 `/lock` 不同：签出落 `core_doc_document_checkouts` 持久表，
/// 留备注与归还留痕；同一文档同一时刻只允许一个有效签出。
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/documents/{document_id}/checkout",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "签出成功"),
        (status = 404, description = "文档不存在"),
        (status = 409, description = "文档已被他人签出"),
        (status = 500, description = "签出失败"),
    ),
)]
pub async fn checkout_document(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Ok(checked_out_by) = Uuid::parse_str(claims.sub.trim()) else {
        return ApiResponse::bad_request("无效的用户标识");
    };
    let note = body
        .get("note")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let expires_at = body
        .get("expires_in_days")
        .and_then(|v| v.as_i64())
        .map(|days| chrono::Utc::now() + chrono::Duration::days(days.clamp(1, 365)));
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service
        .checkout_document(
            txn,
            tenant_id,
            document_id,
            checked_out_by,
            note,
            expires_at,
        )
        .await
    {
        Ok(CheckoutOutcome::CheckedOut(value)) => ApiResponse::success(value, "签出成功"),
        Ok(CheckoutOutcome::DocumentNotFound) => ApiResponse::not_found("文档不存在"),
        Ok(CheckoutOutcome::AlreadyCheckedOut(_)) => {
            ApiResponse::conflict("文档已被他人签出，请先释放")
        }
        Ok(CheckoutOutcome::NotCheckedOut) => ApiResponse::not_found("无有效签出"),
        Err(e) => ApiResponse::from(TopemsError::internal("checkout_document", e)),
    }
}

/// 释放（归还）文档签出。
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/documents/{document_id}/checkout",
    tag = "Doc",
    params(("document_id" = Uuid, Path, description = "文档ID")),
    responses(
        (status = 200, description = "释放成功"),
        (status = 404, description = "无有效签出"),
        (status = 500, description = "释放失败"),
    ),
)]
pub async fn release_checkout(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(document_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let service = DocumentService::new(state.db.clone());
    match service.release_checkout(txn, tenant_id, document_id).await {
        Ok(CheckoutOutcome::CheckedOut(value)) => ApiResponse::success(value, "已释放签出"),
        Ok(CheckoutOutcome::NotCheckedOut) => ApiResponse::not_found("无有效签出"),
        Ok(CheckoutOutcome::DocumentNotFound) => ApiResponse::not_found("文档不存在"),
        Ok(CheckoutOutcome::AlreadyCheckedOut(_)) => ApiResponse::conflict("文档签出状态异常"),
        Err(e) => ApiResponse::from(TopemsError::internal("release_checkout", e)),
    }
}

// ---------- 工作区 ----------

/// 待上游支持：工作区列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/workspaces",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_workspaces_stub() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(vec![], "查询成功")
}

/// 待上游支持：工作区详情
pub async fn get_workspace_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("工作区不存在或待上游支持")
}

/// 待上游支持：创建工作区
pub async fn create_workspace_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("待上游支持")
}

/// 待上游支持：更新工作区
pub async fn update_workspace_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("工作区不存在或待上游支持")
}

/// 待上游支持：删除工作区
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/workspaces/{workspace_id}",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn delete_workspace_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("删除成功")
}

/// 待上游支持：工作区目录树
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/workspaces/{workspace_id}/tree",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_workspace_tree_stub() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(vec![], "查询成功")
}

/// 待上游支持：移动项目
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/workspaces/{workspace_id}/move",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn move_items_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({"moved": 0}), "操作成功")
}

/// 待上游支持：复制项目
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/workspaces/{workspace_id}/copy",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn copy_items_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({"copied": 0}), "操作成功")
}

/// 待上游支持：排序
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/workspaces/{workspace_id}/sort",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn sort_items_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("排序成功")
}

/// 待上游支持：回收站列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/workspaces/{workspace_id}/trash",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_trash_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：从回收站恢复
pub async fn restore_from_trash_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("项目不存在或待上游支持")
}

/// 待上游支持：彻底删除回收站项目
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/workspaces/{workspace_id}/trash/{item_id}",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn delete_from_trash_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("删除成功")
}

/// 待上游支持：清空回收站
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    post,
    path = "/api/core/doc/workspaces/{workspace_id}/empty-trash",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn empty_trash_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({"deleted": 0}), "操作成功")
}

/// 待上游支持：搜索工作区
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/workspaces/{workspace_id}/search",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn search_workspace_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：工作区统计
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/workspaces/{workspace_id}/stats",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_workspace_stats_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::success(
        serde_json::json!({
            "total_documents": 0,
            "total_folders": 0,
            "total_size": 0,
            "total_members": 0,
            "recently_modified": 0,
            "storage_percentage": 0,
            "by_type": []
        }),
        "查询成功",
    )
}

// ---------- 模板审批 ----------

/// 待上游支持：模板审批列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/approvals",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_template_approvals_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：创建审批
pub async fn create_approval_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：提交模板审批
pub async fn submit_template_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：审批详情
pub async fn get_approval_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("审批不存在或待上游支持")
}

/// 待上游支持：审批通过
pub async fn approve_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("审批不存在或待上游支持")
}

/// 待上游支持：审批拒绝
pub async fn reject_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("审批不存在或待上游支持")
}

/// 待上游支持：取消审批
pub async fn cancel_approval_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("审批不存在或待上游支持")
}

/// 待上游支持：待审批列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/approvals/pending",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_pending_approvals_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：我的待审批
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/approvals/my-pending",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_my_pending_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：我提交的
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/approvals/my-submitted",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_my_submitted_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：我的历史
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/approvals/my-history",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_my_history_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

// ---------- 模板分配与统计 ----------

/// 待上游支持：模板分配列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/assignments",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_assignments_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：创建分配
pub async fn create_assignment_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：删除分配
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/templates/{template_id}/assignments/{assignment_id}",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn delete_assignment_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("删除成功")
}

/// 待上游支持：模板使用统计
pub async fn get_template_usage_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：全局使用统计
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/usage/stats",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_usage_stats_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::success(
        serde_json::json!({
            "total_templates": 0,
            "total_uses": 0,
            "avg_uses_per_template": 0,
            "active_users": 0
        }),
        "查询成功",
    )
}

/// 待上游支持：热门模板
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/usage/top",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_top_templates_stub() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(vec![], "查询成功")
}

/// 待上游支持：克隆模板
pub async fn clone_template_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：导出模板
pub async fn export_template_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：依赖列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/dependencies",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_dependencies_stub() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(vec![], "查询成功")
}

/// 待上游支持：添加依赖
pub async fn add_dependency_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：移除依赖
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/templates/{template_id}/dependencies/{dep_id}",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn remove_dependency_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("删除成功")
}

// ---------- 模板扩展操作 ----------

/// 待上游支持：渲染模板
pub async fn render_template_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：复制模板
pub async fn duplicate_template_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：切换模板状态
pub async fn toggle_template_status_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

// ---------- 模板版本 ----------

/// 待上游支持：模板版本列表
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/versions",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn list_template_versions_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：模板版本详情
pub async fn get_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：创建模板版本
pub async fn create_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("模板不存在或待上游支持")
}

/// 待上游支持：更新模板版本
pub async fn update_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：删除模板版本
#[utoipa::path(
    security(("BearerAuth" = ["doc:write"])),
    delete,
    path = "/api/core/doc/templates/{template_id}/versions/{version}",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn delete_template_version_stub() -> ApiResponse<()> {
    ApiResponse::success_no_data("删除成功")
}

/// 待上游支持：激活模板版本
pub async fn activate_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：回滚模板版本
pub async fn rollback_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：分叉模板版本
pub async fn fork_template_version_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：版本差异
pub async fn get_version_diff_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：版本对比
pub async fn compare_versions_stub() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_found("版本不存在或待上游支持")
}

/// 待上游支持：版本历史
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/versions/history",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_version_history_stub() -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(empty_paged(), "查询成功")
}

/// 待上游支持：更新日志
#[utoipa::path(
    security(("BearerAuth" = ["doc:read"])),
    get,
    path = "/api/core/doc/templates/{template_id}/versions/changelog",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_changelog_stub() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(vec![], "查询成功")
}
