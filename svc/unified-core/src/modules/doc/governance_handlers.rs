//! 文档模板治理与工作区：HTTP 层。
//!
//! 与 `handlers.rs` 的 `*_stub` 一一对应替换：路由在 `handlers::create_routes()` 里改指向本模块，
//! 本模块只负责取租户、解析请求体、把服务层结果映射成统一响应。

use axum::{
    extract::{Path, State},
    Extension, Json,
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::services::{DecideOutcome, DocGovernanceService};
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::{response::ApiResponse, TopemsError};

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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:read"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
    security(("BearerAuth" = ["unified-core:doc:write"])),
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
