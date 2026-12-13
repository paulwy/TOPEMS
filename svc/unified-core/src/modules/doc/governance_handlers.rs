//! 文档模板治理与工作区：HTTP 层。
//!
//! 与 `handlers.rs` 的 `*_stub` 一一对应替换：路由在 `handlers::create_routes()` 里改指向本模块，
//! 本模块只负责取租户、解析请求体、把服务层结果映射成统一响应。

use axum::{
    extract::{Path, Query, State},
    Extension, Json,
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::services::{
    ApprovalFilter, CopyOutcome, DecideOutcome, DocGovernanceService, MoveOutcome, PurgeOutcome,
    SortOutcome, WriteOutcome,
};
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::{ApiResponse, PaginatedResponse};
use topems_shared_core::TopemsError;

fn service() -> DocGovernanceService {
    DocGovernanceService::new()
}

fn str_field(body: &serde_json::Value, key: &str) -> Option<String> {
    body.get(key)
        .and_then(|v| v.as_str())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

// ---------------- 工作区 ----------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces",
    tag = "Doc",
    responses(
        (status = 200, description = "工作区列表"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_workspaces(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().list_workspaces(txn, tenant_id).await {
        Ok(rows) => ApiResponse::success(rows, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_workspaces", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces",
    tag = "Doc",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功"),
        (status = 400, description = "名称不能为空"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_workspace(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Some(name) = str_field(&body, "name") else {
        return ApiResponse::bad_request("工作区名称不能为空");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .create_workspace(
            txn,
            tenant_id,
            &name,
            str_field(&body, "description"),
            str_field(&body, "color"),
            &claims.username,
        )
        .await
    {
        Ok(value) => ApiResponse::success(value, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.create_workspace", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces/{workspace_id}",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    responses(
        (status = 200, description = "工作区详情"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_workspace(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().get_workspace(txn, tenant_id, workspace_id).await {
        Ok(Some(value)) => ApiResponse::success(value, "查询成功"),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_workspace", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_workspace(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .update_workspace(
            txn,
            tenant_id,
            workspace_id,
            str_field(&body, "name"),
            str_field(&body, "description"),
            str_field(&body, "color"),
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "更新成功"),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.update_workspace", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/restore/{item_id}",
    tag = "Doc",
    params(
        ("workspace_id" = Uuid, Path, description = "工作区ID"),
        ("item_id" = Uuid, Path, description = "条目ID"),
    ),
    responses(
        (status = 200, description = "恢复成功"),
        (status = 404, description = "回收站中找不到该条目"),
        (status = 500, description = "恢复失败"),
    ),
)]
pub async fn restore_from_trash(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((workspace_id, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .restore_workspace_item(txn, tenant_id, workspace_id, item_id)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "恢复成功"),
        Ok(None) => ApiResponse::not_found("该条目不在回收站中"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.restore_from_trash", e)),
    }
}

// ---------------- 模板版本 ----------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "版本列表"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_template_versions(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .list_template_versions(txn, tenant_id, template_id)
        .await
    {
        Ok(Some(rows)) => ApiResponse::success(rows, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_template_versions", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/versions",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "创建失败"),
    ),
)]
pub async fn create_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .create_template_version(
            txn,
            tenant_id,
            template_id,
            str_field(&body, "content"),
            str_field(&body, "content_type"),
            body.get("fields").cloned(),
            str_field(&body, "changelog"),
            str_field(&body, "name"),
            &claims.username,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "创建成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.create_template_version", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "版本详情"),
        (status = 404, description = "模板或版本不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .get_template_version(txn, tenant_id, template_id, version)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板或版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_template_version", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功"),
        (status = 404, description = "版本不存在"),
        (status = 400, description = "生效版本不允许原地修改"),
        (status = 500, description = "更新失败"),
    ),
)]
pub async fn update_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .update_template_version(
            txn,
            tenant_id,
            template_id,
            version,
            str_field(&body, "content"),
            body.get("fields").cloned(),
            str_field(&body, "changelog"),
        )
        .await
    {
        Ok(Ok(Some(value))) => ApiResponse::success(value, "更新成功"),
        Ok(Ok(None)) => ApiResponse::not_found("版本不存在"),
        Ok(Err(message)) => ApiResponse::bad_request(&message),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.update_template_version", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}/activate",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "激活成功"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "激活失败"),
    ),
)]
pub async fn activate_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .activate_template_version(txn, tenant_id, template_id, version)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "激活成功"),
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.activate_template_version", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}/rollback",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "回滚目标版本号"),
    ),
    responses(
        (status = 200, description = "回滚成功"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "回滚失败"),
    ),
)]
pub async fn rollback_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .activate_template_version(txn, tenant_id, template_id, version)
        .await
    {
        Ok(Some(mut value)) => {
            if let Some(obj) = value.as_object_mut() {
                obj.insert("rolled_back".to_string(), serde_json::json!(true));
            }
            ApiResponse::success(value, "回滚成功")
        }
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.rollback_template_version", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}/fork",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "源版本号"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "fork 成功"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "fork 失败"),
    ),
)]
pub async fn fork_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .fork_template_version(
            txn,
            tenant_id,
            template_id,
            version,
            str_field(&body, "name"),
            &claims.username,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "fork 成功"),
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.fork_template_version", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}/diff",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "版本号"),
        ("against" = Option<i32>, Query, description = "对比版本号（缺省取另一个最新版本）"),
    ),
    responses(
        (status = 200, description = "差异结果"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "对比失败"),
    ),
)]
pub async fn diff_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let against = params.get("against").and_then(|v| v.parse::<i32>().ok());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .diff_template_versions(txn, tenant_id, template_id, version, against)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "对比成功"),
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.diff_template_version", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions/compare",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "对比结果"),
        (status = 400, description = "缺少 version_a / version_b"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "对比失败"),
    ),
)]
pub async fn compare_template_versions(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let version_a = body.get("version_a").and_then(|v| v.as_i64());
    let version_b = body.get("version_b").and_then(|v| v.as_i64());
    let (Some(a), Some(b)) = (version_a, version_b) else {
        return ApiResponse::bad_request("需要 version_a 与 version_b");
    };
    let (Ok(a), Ok(b)) = (i32::try_from(a), i32::try_from(b)) else {
        return ApiResponse::bad_request("版本号超出范围");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .diff_template_versions(txn, tenant_id, template_id, b, Some(a))
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "对比成功"),
        Ok(None) => ApiResponse::not_found("版本不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.compare_template_versions", e)),
    }
}

// ---------------- 审批 ----------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/approvals",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "提交成功"),
        (status = 400, description = "无可提交版本 / 已有待审批单"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "提交失败"),
    ),
)]
pub async fn create_approval(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let version = match body.get("version").and_then(|v| v.as_i64()) {
        Some(raw) => match i32::try_from(raw) {
            Ok(v) => Some(v),
            Err(_) => return ApiResponse::bad_request("version 超出范围"),
        },
        None => None,
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .create_approval(
            txn,
            tenant_id,
            template_id,
            version,
            str_field(&body, "comment"),
            &claims.username,
            &claims.username,
        )
        .await
    {
        Ok(Ok(Some(value))) => ApiResponse::success(value, "提交成功"),
        Ok(Ok(None)) => ApiResponse::not_found("模板不存在"),
        Ok(Err(message)) => ApiResponse::bad_request(&message),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.create_approval", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/submit",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "提交成功"),
        (status = 400, description = "无可提交版本 / 已有待审批单"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "提交失败"),
    ),
)]
pub async fn submit_template(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    create_approval(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(template_id),
        Json(body),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/approvals/{approval_id}",
    tag = "Doc",
    params(("approval_id" = Uuid, Path, description = "审批单ID")),
    responses(
        (status = 200, description = "审批单详情"),
        (status = 404, description = "审批单不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_approval(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(approval_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().get_approval(txn, tenant_id, approval_id).await {
        Ok(Some(value)) => ApiResponse::success(value, "查询成功"),
        Ok(None) => ApiResponse::not_found("审批单不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_approval", e)),
    }
}

async fn decide(
    _state: AppState,
    claims: Claims,
    txn: &mut Transaction<'static, Postgres>,
    approval_id: Uuid,
    approve: bool,
    comment: Option<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    match service()
        .decide_approval(
            txn,
            tenant_id,
            approval_id,
            approve,
            comment,
            &claims.username,
            &claims.username,
        )
        .await
    {
        Ok(DecideOutcome::Decided(value)) => {
            ApiResponse::success(value, if approve { "审批通过" } else { "已驳回" })
        }
        Ok(DecideOutcome::NotFound) => ApiResponse::not_found("审批单不存在"),
        Ok(DecideOutcome::NotPending(status)) => {
            ApiResponse::bad_request(&format!("审批单已是 {status} 状态，不能重复处理"))
        }
        Ok(DecideOutcome::Forbidden) => ApiResponse::forbidden("不能审批自己提交的模板"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.decide_approval", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/approvals/{approval_id}/approve",
    tag = "Doc",
    params(("approval_id" = Uuid, Path, description = "审批单ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "审批通过"),
        (status = 400, description = "审批单不在待审批状态"),
        (status = 403, description = "不能审批自己提交的模板"),
        (status = 404, description = "审批单不存在"),
        (status = 500, description = "处理失败"),
    ),
)]
pub async fn approve_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(approval_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    decide(
        state,
        claims,
        txn,
        approval_id,
        true,
        str_field(&body, "comment"),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/approvals/{approval_id}/reject",
    tag = "Doc",
    params(("approval_id" = Uuid, Path, description = "审批单ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "已驳回"),
        (status = 400, description = "审批单不在待审批状态"),
        (status = 403, description = "不能审批自己提交的模板"),
        (status = 404, description = "审批单不存在"),
        (status = 500, description = "处理失败"),
    ),
)]
pub async fn reject_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(approval_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    decide(
        state,
        claims,
        txn,
        approval_id,
        false,
        str_field(&body, "comment"),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/approvals/{approval_id}/cancel",
    tag = "Doc",
    params(("approval_id" = Uuid, Path, description = "审批单ID")),
    responses(
        (status = 200, description = "已撤销"),
        (status = 400, description = "审批单不在待审批状态"),
        (status = 403, description = "只有提交人能撤销"),
        (status = 404, description = "审批单不存在"),
        (status = 500, description = "处理失败"),
    ),
)]
pub async fn cancel_approval(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(approval_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .cancel_approval(txn, tenant_id, approval_id, &claims.username)
        .await
    {
        Ok(DecideOutcome::Decided(value)) => ApiResponse::success(value, "已撤销"),
        Ok(DecideOutcome::NotFound) => ApiResponse::not_found("审批单不存在"),
        Ok(DecideOutcome::NotPending(status)) => {
            ApiResponse::bad_request(&format!("审批单已是 {status} 状态，不能撤销"))
        }
        Ok(DecideOutcome::Forbidden) => ApiResponse::forbidden("只有提交人能撤销审批单"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.cancel_approval", e)),
    }
}

// ---------------- 分配 / 用量 ----------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/assignments",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "分配成功"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "分配失败"),
    ),
)]
pub async fn create_assignment(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let assignee_type = str_field(&body, "assignee_type").unwrap_or_else(|| "user".to_string());
    let assignee_id = str_field(&body, "assignee_id").or_else(|| str_field(&body, "user_id"));
    let role = str_field(&body, "role").unwrap_or_else(|| "user".to_string());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .create_assignment(
            txn,
            tenant_id,
            template_id,
            &assignee_type,
            assignee_id,
            str_field(&body, "assignee_name"),
            &role,
            &claims.username,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "分配成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.create_assignment", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/usage",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "用量统计"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_template_usage(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().template_usage(txn, tenant_id, template_id).await {
        Ok(Some(value)) => ApiResponse::success(value, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_template_usage", e)),
    }
}

// ---------------- 模板操作 ----------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/clone",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "源模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "克隆成功"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "克隆失败"),
    ),
)]
pub async fn clone_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .clone_template(
            txn,
            tenant_id,
            template_id,
            str_field(&body, "name"),
            &claims.username,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "克隆成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.clone_template", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/duplicate",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "源模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "复制成功"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "复制失败"),
    ),
)]
pub async fn duplicate_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .clone_template(
            txn,
            tenant_id,
            template_id,
            str_field(&body, "name"),
            &claims.username,
        )
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "复制成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.duplicate_template", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/export",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "导出内容"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "导出失败"),
    ),
)]
pub async fn export_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().export_template(txn, tenant_id, template_id).await {
        Ok(Some(value)) => ApiResponse::success(value, "导出成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.export_template", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/render",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "渲染结果"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "渲染失败"),
    ),
)]
pub async fn render_template(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let data = body
        .get("data")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .render_template(txn, tenant_id, template_id, data)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "渲染成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.render_template", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/dependencies",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "登记成功"),
        (status = 400, description = "自依赖或循环依赖"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "登记失败"),
    ),
)]
pub async fn add_dependency(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Some(dep) = str_field(&body, "depends_on_template_id")
        .or_else(|| str_field(&body, "dependency_id"))
        .and_then(|v| Uuid::parse_str(&v).ok())
    else {
        return ApiResponse::bad_request("需要 depends_on_template_id");
    };
    let dependency_type =
        str_field(&body, "dependency_type").unwrap_or_else(|| "requires".to_string());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .add_dependency(
            txn,
            tenant_id,
            template_id,
            dep,
            &dependency_type,
            &claims.username,
        )
        .await
    {
        Ok(Ok(Some(value))) => ApiResponse::success(value, "登记成功"),
        Ok(Ok(None)) => ApiResponse::not_found("模板不存在"),
        Ok(Err(message)) => ApiResponse::bad_request(&message),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.add_dependency", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/templates/{template_id}/toggle-status",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "状态已切换"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "切换失败"),
    ),
)]
pub async fn toggle_template_status(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let is_enabled = body.get("is_enabled").and_then(|v| v.as_bool());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .toggle_template_status(txn, tenant_id, template_id, is_enabled)
        .await
    {
        Ok(Some(value)) => ApiResponse::success(value, "状态已切换"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.toggle_template_status", e)),
    }
}

// ---------------- 工作区：删除 / 目录树 / 移动 / 复制 / 排序 / 回收站 / 搜索 / 统计 ----------------

/// 目录树参数：`depth` 限制返回层级（1..=10，默认 5）。
#[derive(Debug, serde::Deserialize)]
pub struct TreeQuery {
    pub depth: Option<i32>,
    pub include_trashed: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub struct MoveCopyRequest {
    #[serde(default)]
    pub item_ids: Vec<Uuid>,
    /// 空 = 根目录
    #[serde(default)]
    pub target_folder_id: Option<Uuid>,
}

#[derive(Debug, serde::Deserialize)]
pub struct SortRequest {
    pub sort_by: String,
    pub order: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct TrashQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    #[serde(rename = "type")]
    pub item_type: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct WorkspaceSearchQuery {
    pub q: Option<String>,
    #[serde(rename = "type")]
    pub item_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 100);
    (page, page_size)
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_workspace(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .delete_workspace(txn, tenant_id, workspace_id)
        .await
    {
        Ok(true) => ApiResponse::success(workspace_id.to_string(), "删除成功"),
        Ok(false) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.delete_workspace", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces/{workspace_id}/tree",
    tag = "Doc",
    params(
        ("workspace_id" = Uuid, Path, description = "工作区ID"),
        ("depth" = Option<i32>, Query, description = "返回层级深度 1-10，默认 5"),
        ("include_trashed" = Option<bool>, Query, description = "是否包含回收站条目"),
    ),
    responses(
        (status = 200, description = "目录树"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_workspace_tree(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<TreeQuery>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .workspace_tree(
            txn,
            workspace_id,
            query.depth.unwrap_or(5),
            query.include_trashed.unwrap_or(false),
        )
        .await
    {
        Ok(Some(tree)) => ApiResponse::success(tree, "查询成功"),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_workspace_tree", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/move",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "移动成功"),
        (status = 400, description = "目标文件夹是自身子目录"),
        (status = 404, description = "工作区或目标文件夹不存在"),
        (status = 500, description = "移动失败"),
    ),
)]
pub async fn move_items(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Json(body): Json<MoveCopyRequest>,
) -> ApiResponse<serde_json::Value> {
    if body.item_ids.is_empty() {
        return ApiResponse::bad_request("item_ids 不能为空");
    }
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .move_items(
            txn,
            tenant_id,
            workspace_id,
            &body.item_ids,
            body.target_folder_id,
        )
        .await
    {
        Ok(MoveOutcome::Moved(n)) => {
            ApiResponse::success(serde_json::json!({ "moved": n }), "移动成功")
        }
        Ok(MoveOutcome::WorkspaceNotFound) => ApiResponse::not_found("工作区不存在"),
        Ok(MoveOutcome::TargetNotFound) => ApiResponse::not_found("目标文件夹不存在"),
        Ok(MoveOutcome::Cycle) => ApiResponse::from(TopemsError::ValidationFailed(
            "目标文件夹是被移动条目的子目录".to_string(),
        )),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.move_items", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/copy",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "复制成功"),
        (status = 404, description = "工作区或目标文件夹不存在"),
        (status = 500, description = "复制失败"),
    ),
)]
pub async fn copy_items(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Json(body): Json<MoveCopyRequest>,
) -> ApiResponse<serde_json::Value> {
    if body.item_ids.is_empty() {
        return ApiResponse::bad_request("item_ids 不能为空");
    }
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .copy_items(
            txn,
            tenant_id,
            workspace_id,
            &body.item_ids,
            body.target_folder_id,
        )
        .await
    {
        Ok(CopyOutcome::Copied(n)) => {
            ApiResponse::success(serde_json::json!({ "copied": n }), "复制成功")
        }
        Ok(CopyOutcome::WorkspaceNotFound) => ApiResponse::not_found("工作区不存在"),
        Ok(CopyOutcome::TargetNotFound) => ApiResponse::not_found("目标文件夹不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.copy_items", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/sort",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "排序已写回"),
        (status = 400, description = "sort_by/order 取值不支持"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "排序失败"),
    ),
)]
pub async fn sort_items(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Json(body): Json<SortRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .sort_items(txn, workspace_id, &body.sort_by, &body.order)
        .await
    {
        Ok(SortOutcome::Sorted(n)) => {
            ApiResponse::success(serde_json::json!({ "sorted": n }), "排序已写回")
        }
        Ok(SortOutcome::InvalidParam(field)) => ApiResponse::from(TopemsError::ValidationFailed(
            format!("{field} 取值不支持：sort_by ∈ name|date|size|type，order ∈ asc|desc"),
        )),
        Ok(SortOutcome::WorkspaceNotFound) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.sort_items", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces/{workspace_id}/trash",
    tag = "Doc",
    params(
        ("workspace_id" = Uuid, Path, description = "工作区ID"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 100"),
        ("type" = Option<String>, Query, description = "document | folder"),
    ),
    responses(
        (status = 200, description = "回收站列表"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_trash(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<TrashQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .list_trash(
            txn,
            workspace_id,
            query.item_type.as_deref(),
            page,
            page_size,
        )
        .await
    {
        Ok(Some((items, total))) => ApiResponse::success(
            PaginatedResponse::new(items, total, page, page_size),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_trash", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/trash/{item_id}",
    tag = "Doc",
    params(
        ("workspace_id" = Uuid, Path, description = "工作区ID"),
        ("item_id" = Uuid, Path, description = "条目ID"),
    ),
    responses(
        (status = 200, description = "已彻底删除"),
        (status = 404, description = "条目不在回收站"),
        (status = 409, description = "文件夹非空，拒绝删除"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_from_trash(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path((workspace_id, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().purge_trash_item(txn, workspace_id, item_id).await {
        Ok(PurgeOutcome::Purged) => ApiResponse::success(item_id.to_string(), "已彻底删除"),
        Ok(PurgeOutcome::NotFound) => ApiResponse::not_found("条目不在回收站"),
        Ok(PurgeOutcome::FolderNotEmpty) => ApiResponse::from(TopemsError::BusinessLogic(
            "文件夹内仍有未删除的文档，先清空再删除文件夹".to_string(),
        )),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.delete_from_trash", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["doc:write"])),
    path = "/api/core/doc/workspaces/{workspace_id}/empty-trash",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    responses(
        (status = 200, description = "清空完成"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "清空失败"),
    ),
)]
pub async fn empty_trash(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().empty_trash(txn, workspace_id).await {
        Ok(Some(deleted)) => {
            ApiResponse::success(serde_json::json!({ "deleted": deleted }), "清空完成")
        }
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.empty_trash", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces/{workspace_id}/search",
    tag = "Doc",
    params(
        ("workspace_id" = Uuid, Path, description = "工作区ID"),
        ("q" = Option<String>, Query, description = "标题关键字"),
        ("type" = Option<String>, Query, description = "document | folder"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20"),
    ),
    responses(
        (status = 200, description = "搜索结果"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn search_workspace(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<WorkspaceSearchQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let (page, page_size) = page_params(query.page, query.page_size);
    let keyword = query.q.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .search_workspace(
            txn,
            workspace_id,
            keyword,
            query.item_type.as_deref(),
            page,
            page_size,
        )
        .await
    {
        Ok(Some((items, total))) => ApiResponse::success(
            PaginatedResponse::new(items, total, page, page_size),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.search_workspace", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/workspaces/{workspace_id}/stats",
    tag = "Doc",
    params(("workspace_id" = Uuid, Path, description = "工作区ID")),
    responses(
        (status = 200, description = "统计"),
        (status = 404, description = "工作区不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_workspace_stats(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().workspace_stats(txn, workspace_id).await {
        Ok(Some(value)) => ApiResponse::success(value, "查询成功"),
        Ok(None) => ApiResponse::not_found("工作区不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_workspace_stats", e)),
    }
}

// ---------------- 模板治理：审批列表 / 分配 / 统计 / 依赖 / 版本时间线 ----------------

/// 分页参数（这几个列表端点只按时间倒序，不需要额外排序键）。
#[derive(Debug, serde::Deserialize)]
pub struct PageQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ApprovalListQuery {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct AssignmentListQuery {
    pub assignee_type: Option<String>,
    pub role: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct UsageQuery {
    pub period: Option<String>,
    pub template_type: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct TopTemplateQuery {
    pub period: Option<String>,
    pub limit: Option<i64>,
    pub template_type: Option<String>,
}

/// `period` → 天数。未知值按 `month` 处理（前端只有 week/month/quarter/year 四个取值）。
fn period_days(period: Option<&str>) -> i32 {
    match period {
        Some("week") => 7,
        Some("quarter") => 90,
        Some("year") => 365,
        _ => 30,
    }
}

fn approval_page(
    items: Vec<serde_json::Value>,
    total: i64,
    page: i64,
    page_size: i64,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

fn write_response(outcome: WriteOutcome, ok_message: &str) -> ApiResponse<serde_json::Value> {
    match outcome {
        WriteOutcome::Done(value) => ApiResponse::success(value, ok_message),
        WriteOutcome::NotFound => ApiResponse::not_found("目标不存在或已处理"),
        WriteOutcome::BadRequest(msg) => ApiResponse::bad_request(&msg),
        WriteOutcome::Conflict(msg) => ApiResponse::conflict(&msg),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/approvals",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("status" = Option<String>, Query, description = "审批状态 pending/approved/rejected/cancelled"),
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "审批单列表"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_template_approvals(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Query(query): Query<ApprovalListQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let filter = ApprovalFilter {
        template_id: Some(template_id),
        status: query.status.as_deref(),
        ..Default::default()
    };
    match service()
        .list_approvals(txn, tenant_id, filter, page, page_size)
        .await
    {
        Ok((items, total)) => approval_page(items, total, page, page_size),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_template_approvals", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/approvals/pending",
    tag = "Doc",
    params(
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "全部待审批单"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_pending_approvals(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<PageQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let filter = ApprovalFilter {
        status: Some("pending"),
        ..Default::default()
    };
    match service()
        .list_approvals(txn, tenant_id, filter, page, page_size)
        .await
    {
        Ok((items, total)) => approval_page(items, total, page, page_size),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_pending_approvals", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/approvals/my-pending",
    tag = "Doc",
    params(
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "待我审批的审批单（不含本人提交的）"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_my_pending(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<PageQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    // 审批路由没有独立的审批人表：待办 = 全部 pending 里排除本人提交的（自己不能审自己的单）。
    let filter = ApprovalFilter {
        status: Some("pending"),
        exclude_submitter: Some(claims.username.as_str()),
        ..Default::default()
    };
    match service()
        .list_approvals(txn, tenant_id, filter, page, page_size)
        .await
    {
        Ok((items, total)) => approval_page(items, total, page, page_size),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_my_pending", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/approvals/my-submitted",
    tag = "Doc",
    params(
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "我提交的审批单"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_my_submitted(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<PageQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let filter = ApprovalFilter {
        submitter: Some(claims.username.as_str()),
        ..Default::default()
    };
    match service()
        .list_approvals(txn, tenant_id, filter, page, page_size)
        .await
    {
        Ok((items, total)) => approval_page(items, total, page, page_size),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_my_submitted", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/approvals/my-history",
    tag = "Doc",
    params(
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "我提交或审批过的审批单（含已决）"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_my_history(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<PageQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let filter = ApprovalFilter {
        participant: Some(claims.username.as_str()),
        ..Default::default()
    };
    match service()
        .list_approvals(txn, tenant_id, filter, page, page_size)
        .await
    {
        Ok((items, total)) => approval_page(items, total, page, page_size),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_my_history", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/assignments",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("assignee_type" = Option<String>, Query, description = "分配对象类型"),
        ("role" = Option<String>, Query, description = "使用角色"),
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "分配列表"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_assignments(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
    Query(query): Query<AssignmentListQuery>,
) -> ApiResponse<PaginatedResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let (page, page_size) = page_params(query.page, query.page_size);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .list_assignments(
            txn,
            tenant_id,
            template_id,
            query.assignee_type.as_deref(),
            query.role.as_deref(),
            page,
            page_size,
        )
        .await
    {
        Ok(Some((items, total))) => approval_page(items, total, page, page_size),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_assignments", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/templates/{template_id}/assignments/{assignment_id}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("assignment_id" = Uuid, Path, description = "分配ID"),
    ),
    responses(
        (status = 200, description = "撤销成功"),
        (status = 404, description = "分配不存在"),
        (status = 500, description = "撤销失败"),
    ),
)]
pub async fn delete_assignment(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, assignment_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .delete_assignment(txn, tenant_id, template_id, assignment_id)
        .await
    {
        Ok(outcome) => write_response(outcome, "撤销成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.delete_assignment", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/usage/stats",
    tag = "Doc",
    params(
        ("period" = Option<String>, Query, description = "统计窗口 week/month/quarter/year"),
        ("template_type" = Option<String>, Query, description = "模板分类"),
    ),
    responses(
        (status = 200, description = "租户模板用量概览"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_usage_stats(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<UsageQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let days = query.period.as_deref().map(|p| period_days(Some(p)));
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .usage_stats(txn, tenant_id, days, query.template_type.as_deref())
        .await
    {
        Ok(value) => ApiResponse::success(value, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_usage_stats", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/usage/top",
    tag = "Doc",
    params(
        ("period" = Option<String>, Query, description = "统计窗口 week/month/quarter/year"),
        ("limit" = Option<i64>, Query, description = "返回条数，1-100，默认 10"),
        ("template_type" = Option<String>, Query, description = "模板分类"),
    ),
    responses(
        (status = 200, description = "模板使用排行"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_top_templates(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<TopTemplateQuery>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let days = period_days(query.period.as_deref());
    let limit = query.limit.unwrap_or(10);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .top_templates(txn, tenant_id, limit, days, query.template_type.as_deref())
        .await
    {
        Ok(rows) => ApiResponse::success(rows, "查询成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_top_templates", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/dependencies",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "依赖列表"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_dependencies(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .list_dependencies(txn, tenant_id, template_id)
        .await
    {
        Ok(Some(rows)) => ApiResponse::success(rows, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.list_dependencies", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/templates/{template_id}/dependencies/{dep_id}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("dep_id" = Uuid, Path, description = "依赖ID"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "依赖不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn remove_dependency(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, dep_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .remove_dependency(txn, tenant_id, template_id, dep_id)
        .await
    {
        Ok(outcome) => write_response(outcome, "删除成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.remove_dependency", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions/history",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "版本时间线"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_version_history(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service().version_history(txn, tenant_id, template_id).await {
        Ok(Some(rows)) => ApiResponse::success(rows, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_version_history", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/doc/templates/{template_id}/versions/changelog",
    tag = "Doc",
    params(("template_id" = Uuid, Path, description = "模板ID")),
    responses(
        (status = 200, description = "变更记录（只含填写了 changelog 的版本）"),
        (status = 404, description = "模板不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_changelog(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(template_id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .template_changelog(txn, tenant_id, template_id)
        .await
    {
        Ok(Some(rows)) => ApiResponse::success(rows, "查询成功"),
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.get_changelog", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/doc/templates/{template_id}/versions/{version}",
    tag = "Doc",
    params(
        ("template_id" = Uuid, Path, description = "模板ID"),
        ("version" = i32, Path, description = "版本号"),
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 400, description = "当前激活版本不能删除"),
        (status = 404, description = "版本不存在"),
        (status = 500, description = "删除失败"),
    ),
)]
pub async fn delete_template_version(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((template_id, version)): Path<(Uuid, i32)>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    match service()
        .delete_template_version(txn, tenant_id, template_id, version)
        .await
    {
        Ok(outcome) => write_response(outcome, "删除成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("doc.delete_template_version", e)),
    }
}
