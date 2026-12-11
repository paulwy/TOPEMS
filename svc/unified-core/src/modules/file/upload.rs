//! Upload submodule - File upload handlers with multipart support

use axum::{
    extract::{Multipart, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::fs;
use std::path::Path;
use uuid::Uuid;

use crate::AppState;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

/// 错误分支必须带回真实 HTTP 状态，前端 axios 拦截器只按状态判错。
fn err_json(code: u16, message: &str) -> Response {
    (
        axum::http::StatusCode::from_u16(code)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        Json(topems_shared_core::response::error_value(code, message)),
    )
        .into_response()
}

#[derive(Debug, Clone, Serialize)]
struct FileUploadResponse {
    id: String,
    name: String,
    size: u64,
    mime_type: String,
    path: String,
    folder_id: Option<String>,
    created_at: DateTime<Utc>,
}

/// 上传单个文件
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
#[utoipa::path(
    post,
    security(("BearerAuth" = ["file:write"])),
    path = "/file/upload",
    tag = "Core-File",
    responses(
        (status = 200, description = "post /file/upload"),
        (status = 400, description = "请求参数错误或全部文件上传失败"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn upload_file(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    mut multipart: Multipart,
) -> Response {
    // 文件写操作必须携带有效租户：缺失或零租户时返回 400，禁止把文件写入零 UUID 区间。
    let tenant_bind = match claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .filter(|t| !t.is_nil())
    {
        Some(t) => t,
        None => return err_json(400, "缺少租户上下文：拒绝文件写操作"),
    };
    tracing::info!(
        "File upload upload_file called for user: {}",
        claims.username
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err_json(500, "缺少请求事务上下文");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("Failed to open request scope: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    let mut results: Vec<FileUploadResponse> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut folder_id: Option<Uuid> = None;

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("unknown").to_string();

        if name == "folder_id" {
            if let Ok(data) = field.bytes().await {
                let folder_id_str = String::from_utf8_lossy(&data);
                if let Ok(fid) = Uuid::parse_str(folder_id_str.trim()) {
                    folder_id = Some(fid);
                }
            }
            continue;
        }

        if name != "file" {
            continue;
        }

        let file_name = field.file_name().unwrap_or("unknown").to_string();
        let content_type = field
            .content_type()
            .map(|ct| ct.to_string())
            .unwrap_or("application/octet-stream".to_string());

        let data = match field.bytes().await {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("Failed to read file content: {}", e);
                failed.push(format!("{}: {}", file_name, e));
                continue;
            }
        };

        let file_size = data.len() as u64;

        // 检查文件大小限制（最大50MB）
        if file_size > 50 * 1024 * 1024 {
            failed.push(format!("{}: 文件大小超过限制（最大50MB）", file_name));
            continue;
        }

        // 检查文件类型（简单的白名单）
        let allowed_types = [
            "image/jpeg",
            "image/png",
            "image/gif",
            "application/pdf",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "text/plain",
            "application/json",
            "application/zip",
        ];
        if !allowed_types.contains(&content_type.as_str()) {
            failed.push(format!("{}: 不支持的文件类型", file_name));
            continue;
        }

        // 生成文件ID和存储路径
        let file_id = Uuid::new_v4();
        let storage_path = format!("uploads/{}/{:x}", claims.sub, file_id);

        // 创建存储目录
        let path = Path::new(&storage_path);
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                tracing::error!("Failed to create storage directory: {}", e);
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "success": false,
                        "message": "创建存储目录失败",
                        "data": null,
                        "code": 500
                    })),
                )
                    .into_response();
            }
        }

        // 保存文件
        if let Err(e) = fs::write(&storage_path, &data) {
            tracing::error!("Failed to save file: {}", e);
            failed.push(format!("{}: 保存失败", file_name));
            continue;
        }

        // 保存文件元数据到数据库
        let user_id = match Uuid::parse_str(&claims.sub) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("Invalid user ID: {}", e);
                return (
                    axum::http::StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "success": false,
                        "message": "无效的用户ID",
                        "data": null,
                        "code": 400
                    })),
                )
                    .into_response();
            }
        };

        // 单文件失败不能拖垮整批：每条写入前建保存点，失败回滚到保存点后继续。
        if let Err(e) = sqlx::query("SAVEPOINT file_upload")
            .execute(&mut scope)
            .await
        {
            tracing::error!("Failed to create savepoint: {}", e);
            failed.push(format!("{}: 数据库保存失败", file_name));
            continue;
        }

        match sqlx::query(
            r#"
            INSERT INTO public.core_files (id, name, size, mime_type, path, folder_id, uploader_id, tenant_id, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())
            "#,
        )
        .bind(file_id)
        .bind(&file_name)
        .bind(file_size as i64)
        .bind(&content_type)
        .bind(&storage_path)
        .bind(folder_id)
        .bind(user_id)
        .bind(tenant_bind)
        .execute(&mut scope)
        .await
        {
            Ok(_) => {
                tracing::info!("File uploaded successfully: {}", file_name);
                results.push(FileUploadResponse {
                    id: file_id.to_string(),
                    name: file_name,
                    size: file_size,
                    mime_type: content_type,
                    path: storage_path,
                    folder_id: folder_id.map(|id| id.to_string()),
                    created_at: chrono::Utc::now(),
                });
            }
            Err(e) => {
                tracing::error!("Failed to save file metadata: {}", e);
                if let Err(e) = sqlx::query("ROLLBACK TO SAVEPOINT file_upload")
                    .execute(&mut scope)
                    .await
                {
                    tracing::warn!(error = %e, "元数据保存失败后回滚 savepoint 也失败");
                }
                // 清理已保存的文件
                let _ = fs::remove_file(&storage_path);
                failed.push(format!("{}: 数据库保存失败", file_name));
            }
        }
    }

    if failed.is_empty() && !results.is_empty() {
        Json(serde_json::json!({
            "success": true,
            "message": "文件上传成功",
            "data": {
                "files": results,
                "failed": []
            },
            "code": 0
        }))
        .into_response()
    } else if !results.is_empty() && !failed.is_empty() {
        Json(serde_json::json!({
            "success": true,
            "message": format!("部分文件上传成功，{} 个成功，{} 个失败", results.len(), failed.len()),
            "data": {
                "files": results,
                "failed": failed
            },
            "code": 0
        }))
            .into_response()
    } else {
        (
            axum::http::StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "message": "文件上传失败",
                "data": {
                    "files": [],
                    "failed": failed
                },
                "code": 400
            })),
        )
            .into_response()
    }
}

/// 上传多个文件
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
#[utoipa::path(
    post,
    security(("BearerAuth" = ["file:write"])),
    path = "/file/upload/multiple",
    tag = "Core-File",
    responses(
        (status = 200, description = "post /file/upload/multiple"),
        (status = 400, description = "请求参数错误或全部文件上传失败"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn upload_multiple(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    mut multipart: Multipart,
) -> Response {
    // 文件写操作必须携带有效租户：缺失或零租户时返回 400，禁止把文件写入零 UUID 区间。
    let tenant_bind = match claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .filter(|t| !t.is_nil())
    {
        Some(t) => t,
        None => return err_json(400, "缺少租户上下文：拒绝文件写操作"),
    };
    tracing::info!(
        "File upload upload_multiple called for user: {}",
        claims.username
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return err_json(500, "缺少请求事务上下文");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("Failed to open request scope: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    let mut results: Vec<FileUploadResponse> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut folder_id: Option<Uuid> = None;

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("unknown").to_string();

        if name == "folder_id" {
            if let Ok(data) = field.bytes().await {
                let folder_id_str = String::from_utf8_lossy(&data);
                if let Ok(fid) = Uuid::parse_str(folder_id_str.trim()) {
                    folder_id = Some(fid);
                }
            }
            continue;
        }

        if name != "files" && name != "file" {
            continue;
        }

        let file_name = field.file_name().unwrap_or("unknown").to_string();
        let content_type = field
            .content_type()
            .map(|ct| ct.to_string())
            .unwrap_or("application/octet-stream".to_string());

        let data = match field.bytes().await {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("Failed to read file content: {}", e);
                failed.push(format!("{}: {}", file_name, e));
                continue;
            }
        };

        let file_size = data.len() as u64;

        // 检查文件大小限制（最大50MB）
        if file_size > 50 * 1024 * 1024 {
            failed.push(format!("{}: 文件大小超过限制（最大50MB）", file_name));
            continue;
        }

        // 生成文件ID和存储路径
        let file_id = Uuid::new_v4();
        let storage_path = format!("uploads/{}/{:x}", claims.sub, file_id);

        // 创建存储目录
        let path = Path::new(&storage_path);
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                tracing::error!("Failed to create storage directory: {}", e);
                continue;
            }
        }

        // 保存文件
        if let Err(e) = fs::write(&storage_path, &data) {
            tracing::error!("Failed to save file: {}", e);
            failed.push(format!("{}: 保存失败", file_name));
            continue;
        }

        // 保存文件元数据到数据库
        let user_id = match Uuid::parse_str(&claims.sub) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("Invalid user ID: {}", e);
                continue;
            }
        };

        // 单文件失败不能拖垮整批：每条写入前建保存点，失败回滚到保存点后继续。
        if let Err(e) = sqlx::query("SAVEPOINT file_upload")
            .execute(&mut scope)
            .await
        {
            tracing::error!("Failed to create savepoint: {}", e);
            failed.push(format!("{}: 数据库保存失败", file_name));
            continue;
        }

        match sqlx::query(
            r#"
            INSERT INTO public.core_files (id, name, size, mime_type, path, folder_id, uploader_id, tenant_id, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())
            "#,
        )
        .bind(file_id)
        .bind(&file_name)
        .bind(file_size as i64)
        .bind(&content_type)
        .bind(&storage_path)
        .bind(folder_id)
        .bind(user_id)
        .bind(tenant_bind)
        .execute(&mut scope)
        .await
        {
            Ok(_) => {
                tracing::info!("File uploaded successfully: {}", file_name);
                results.push(FileUploadResponse {
                    id: file_id.to_string(),
                    name: file_name,
                    size: file_size,
                    mime_type: content_type,
                    path: storage_path,
                    folder_id: folder_id.map(|id| id.to_string()),
                    created_at: chrono::Utc::now(),
                });
            }
            Err(e) => {
                tracing::error!("Failed to save file metadata: {}", e);
                if let Err(e) = sqlx::query("ROLLBACK TO SAVEPOINT file_upload")
                    .execute(&mut scope)
                    .await
                {
                    tracing::warn!(error = %e, "元数据保存失败后回滚 savepoint 也失败");
                }
                let _ = fs::remove_file(&storage_path);
                failed.push(format!("{}: 数据库保存失败", file_name));
            }
        }
    }

    let body = serde_json::json!({
        "success": !results.is_empty(),
        "message": if failed.is_empty() {
            "所有文件上传成功".to_string()
        } else if results.is_empty() {
            "所有文件上传失败".to_string()
        } else {
            format!("部分文件上传成功，{} 个成功，{} 个失败", results.len(), failed.len())
        },
        "data": {
            "files": results,
            "failed": failed,
            "success_count": results.len(),
            "failed_count": failed.len()
        },
        "code": if results.is_empty() { 400 } else { 0 }
    });
    if results.is_empty() {
        (axum::http::StatusCode::BAD_REQUEST, Json(body)).into_response()
    } else {
        Json(body).into_response()
    }
}
