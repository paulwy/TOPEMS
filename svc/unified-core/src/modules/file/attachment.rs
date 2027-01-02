//! 业务附件：把 `core_files` 里的文件挂到业务实体上（2026-12-08）
//!
//! 前端 `apps/web/src/api/file/index.ts` 的 attachmentApi 调 `/attachments`
//! （列表 / 详情 / 删除 / 下载），后端此前只有 `/files`，没有附件层。
//! `core_files` 没有 entity_type/entity_id 列，因此新建 `core_file_attachments`
//! 做「文件 ↔ 业务实体」的关联，附件本身仍复用 core_files 的存储与元数据。

use axum::{
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::{api_success, ApiResponse};
use topems_shared_core::TopemsError;
use uuid::Uuid;

use crate::AppState;
use utoipa::ToSchema;

fn internal<T>(what: &str, e: impl std::fmt::Display) -> ApiResponse<T> {
    tracing::error!("{}: {}", what, e);
    ApiResponse::from(TopemsError::Internal(format!("{what}失败")))
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttachmentListQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateAttachmentRequest {
    pub file_id: String,
    pub entity_type: String,
    pub entity_id: String,
}

fn row_to_attachment(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.get::<Uuid, _>("id"),
        "file_id": r.get::<Uuid, _>("file_id"),
        "file_name": r.try_get::<Option<String>, _>("original_name").ok().flatten(),
        "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
        "size": r.try_get::<Option<i64>, _>("size").ok().flatten(),
        "mime_type": r.try_get::<Option<String>, _>("mime_type").ok().flatten(),
        "extension": r.try_get::<Option<String>, _>("extension").ok().flatten(),
        "entity_type": r.get::<String, _>("entity_type"),
        "entity_id": r.get::<String, _>("entity_id"),
        "uploader_id": r.try_get::<Option<Uuid>, _>("uploader_id").ok().flatten(),
        "created_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
    })
}

const SELECT_ATTACHMENT: &str =
    "SELECT a.id, a.file_id, a.entity_type, a.entity_id, a.uploader_id, a.created_at, \
     f.name, f.original_name, f.size, f.mime_type, f.extension \
     FROM public.core_file_attachments a JOIN public.core_files f ON f.id = a.file_id \
     WHERE a.deleted_at IS NULL";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["file:read"])),
    path = "/api/core/file/attachments",
    tag = "File-Attachment",
    responses((status = 200, description = "附件列表"), (status = 500, description = "服务内部错误"))
)]
pub async fn list_attachments(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Query(q): Query<AttachmentListQuery>,
) -> ApiResponse<Vec<Value>> {
    let size = q.page_size.or(q.limit).unwrap_or(20).clamp(1, 200);
    let offset = q
        .offset
        .unwrap_or_else(|| {
            let page = q.page.unwrap_or(1).max(1);
            (page - 1) * size
        })
        .max(0);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开附件作用域", e),
    };
    match sqlx::query(
        "SELECT a.id, a.file_id, a.entity_type, a.entity_id, a.uploader_id, a.created_at, \
                f.name, f.original_name, f.size, f.mime_type, f.extension \
         FROM public.core_file_attachments a JOIN public.core_files f ON f.id = a.file_id \
         WHERE a.deleted_at IS NULL \
           AND ($1::text IS NULL OR a.entity_type = $1) \
           AND ($2::text IS NULL OR a.entity_id = $2) \
         ORDER BY a.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.entity_type.as_deref())
    .bind(q.entity_id.as_deref())
    .bind(size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_attachment).collect();
            api_success(items)
        }
        Err(e) => internal("查询附件列表", e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["file:read"])),
    path = "/api/core/file/attachments/{id}",
    tag = "File-Attachment",
    params(("id" = String, Path, description = "附件 ID")),
    responses((status = 200, description = "附件详情"), (status = 404, description = "不存在"))
)]
pub async fn get_attachment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let aid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的附件 ID".to_string()))
        }
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开附件作用域", e),
    };
    match sqlx::query(
        "SELECT a.id, a.file_id, a.entity_type, a.entity_id, a.uploader_id, a.created_at, \
                f.name, f.original_name, f.size, f.mime_type, f.extension \
         FROM public.core_file_attachments a JOIN public.core_files f ON f.id = a.file_id \
         WHERE a.deleted_at IS NULL AND a.id = $1",
    )
    .bind(aid)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(r)) => api_success(row_to_attachment(&r)),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("附件不存在".to_string())),
        Err(e) => internal("查询附件", e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["file:write"])),
    request_body = CreateAttachmentRequest,
    path = "/api/core/file/attachments",
    tag = "File-Attachment",
    responses((status = 200, description = "绑定附件"), (status = 404, description = "文件不存在"))
)]
pub async fn create_attachment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateAttachmentRequest>,
) -> ApiResponse<Value> {
    let fid = match Uuid::parse_str(&body.file_id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的 file_id".to_string()))
        }
    };
    if body.entity_type.trim().is_empty() || body.entity_id.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "entity_type / entity_id 不能为空".to_string(),
        ));
    }
    let uploader = Uuid::parse_str(&claims.sub).ok();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开附件作用域", e),
    };
    // 文件必须存在；租户取文件自身的 tenant_id，避免跨租户挂附件。
    let tenant: Option<Uuid> = match sqlx::query(
        "SELECT tenant_id FROM public.core_files WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(fid)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(r)) => r.try_get("tenant_id").ok().flatten(),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("文件不存在".to_string()))
        }
        Err(e) => return internal("查询文件", e),
    };
    let inserted = sqlx::query(
        "INSERT INTO public.core_file_attachments (file_id, entity_type, entity_id, tenant_id, uploader_id) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(fid)
    .bind(body.entity_type.trim())
    .bind(body.entity_id.trim())
    .bind(tenant)
    .bind(uploader)
    .fetch_one(&mut scope)
    .await;
    match inserted {
        Ok(r) => api_success(json!({
            "id": r.get::<Uuid, _>("id"),
            "file_id": fid,
            "entity_type": body.entity_type,
            "entity_id": body.entity_id,
        })),
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "该文件已挂在此实体上".to_string(),
                    ));
                }
            }
            internal("创建附件", e)
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["file:write"])),
    path = "/api/core/file/attachments/{id}",
    tag = "File-Attachment",
    params(("id" = String, Path, description = "附件 ID")),
    responses((status = 200, description = "删除附件"), (status = 404, description = "不存在"))
)]
pub async fn delete_attachment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    let aid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的附件 ID".to_string()))
        }
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => {
            return ApiResponse::from(TopemsError::Internal("打开附件作用域失败".to_string()))
        }
    };
    // 只解绑（软删关联），不删 core_files 里的物理文件——同一文件可能挂多个实体。
    match sqlx::query(
        "UPDATE public.core_file_attachments SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(aid)
    .execute(&mut scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success("ok".to_string(), "删除成功"),
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("附件不存在".to_string())),
        Err(e) => {
            tracing::error!("删除附件失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除附件失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["file:read"])),
    path = "/api/core/file/attachments/{id}/download",
    tag = "File-Attachment",
    params(("id" = String, Path, description = "附件 ID")),
    responses((status = 200, description = "附件二进制"), (status = 404, description = "不存在"))
)]
pub async fn download_attachment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let aid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return (
                [(header::CONTENT_TYPE, "text/plain")],
                b"invalid id".to_vec(),
            )
                .into_response()
        }
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ([(header::CONTENT_TYPE, "text/plain")], b"no txn".to_vec()).into_response();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => {
            return (
                [(header::CONTENT_TYPE, "text/plain")],
                b"scope error".to_vec(),
            )
                .into_response()
        }
    };
    let row = sqlx::query(
        "SELECT f.path, f.mime_type, f.original_name FROM public.core_file_attachments a \
         JOIN public.core_files f ON f.id = a.file_id \
         WHERE a.id = $1 AND a.deleted_at IS NULL",
    )
    .bind(aid)
    .fetch_optional(&mut scope)
    .await;
    let (path, mime, name) = match row {
        Ok(Some(r)) => (
            r.get::<String, _>("path"),
            r.try_get::<Option<String>, _>("mime_type").ok().flatten(),
            r.try_get::<Option<String>, _>("original_name")
                .ok()
                .flatten(),
        ),
        _ => {
            return (
                [(header::CONTENT_TYPE, "text/plain")],
                b"not found".to_vec(),
            )
                .into_response()
        }
    };
    // 先把事务释放再读盘，避免读大文件时长时间占着连接。
    drop(scope);
    drop(guard);
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("读取附件文件失败 {}: {}", path, e);
            return (
                [(header::CONTENT_TYPE, "text/plain")],
                b"read error".to_vec(),
            )
                .into_response();
        }
    };
    let mime = mime.unwrap_or_else(|| "application/octet-stream".to_string());
    let disposition = name
        .map(|n| format!("attachment; filename=\"{}\"", n.replace('"', "")))
        .unwrap_or_else(|| "attachment".to_string());
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response()
}
