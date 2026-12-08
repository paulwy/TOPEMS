//! 宿主侧服务：微前端模块注册表 + 报表（2026-12-08）
//!
//! 前端两处调用长期没有服务端实现：
//! - `apps/web/src/microfrontend/registry/registry-api.ts`：`GET/POST /api/mf/registry`
//!   （整体拉取 / 整体推送模块清单，响应是**裸数组**，不是 ApiResponse）
//! - `apps/desktop/src/api/reports.ts`：`GET /reports`、`GET /reports/{id}`、
//!   `POST /reports/{id}/refresh`
//!
//! 这两个前缀在网关层是空的；本模块先在 core 前缀下提供实现
//! （`/api/core/mf/registry`、`/api/core/reports`），网关别名由 server 侧转发。

use axum::{
    extract::{Path, Query},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::{api_success, ApiResponse};
use topems_shared_core::TopemsError;
use topems_shared_db::scope::Db;
use uuid::Uuid;

fn internal<T>(what: &str, e: impl std::fmt::Display) -> ApiResponse<T> {
    tracing::error!("{}: {}", what, e);
    ApiResponse::from(TopemsError::Internal(format!("{what}失败")))
}

// ============================ 微前端注册表 ============================

use axum::response::IntoResponse;

/// 拉取注册表：返回**裸数组**（前端直接 `JSON.parse` 当 ModuleRegistration[]）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/core/mf/registry",
    tag = "MF-Registry",
    responses((status = 200, description = "模块清单数组"))
)]
pub async fn get_registry(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        )
            .into_response();
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => {
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "初始化事务作用域失败",
            )
                .into_response()
        }
    };
    let rows =
        sqlx::query("SELECT payload FROM public.core_mf_registry_modules ORDER BY module_id")
            .fetch_all(&mut scope)
            .await;
    drop(scope);
    drop(guard);
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .iter()
                .filter_map(|r| r.try_get::<Option<Value>, _>("payload").ok().flatten())
                .collect();
            Json(items).into_response()
        }
        Err(e) => {
            tracing::error!("拉取微前端注册表失败: {}", e);
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": "拉取注册表失败" })),
            )
                .into_response()
        }
    }
}

/// 推送注册表：body 是模块数组，整体 upsert；返回 `{success:true}`
#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    path = "/api/core/mf/registry",
    tag = "MF-Registry",
    responses((status = 200, description = "推送结果"), (status = 400, description = "请求体必须是数组"))
)]
pub async fn push_registry(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let Some(items) = body.as_array() else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "请求体必须是模块数组" })),
        )
            .into_response();
    };
    if items.is_empty() {
        // 空数组是合法的「当前没有任何模块」，不清库，直接成功。
        return Json(json!({ "success": true, "count": 0 })).into_response();
    }
    let mut prepared: Vec<(String, Value)> = Vec::new();
    for item in items {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "每个模块必须带 id" })),
            )
                .into_response();
        };
        if id.trim().is_empty() {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "模块 id 不能为空" })),
            )
                .into_response();
        }
        prepared.push((id.trim().to_string(), item.clone()));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": "数据库事务上下文缺失" })),
        )
            .into_response();
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => {
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": "初始化事务作用域失败" })),
            )
                .into_response()
        }
    };
    let mut failed: Option<sqlx::Error> = None;
    for (module_id, payload) in &prepared {
        let res = sqlx::query(
            "INSERT INTO public.core_mf_registry_modules (module_id, payload) VALUES ($1, $2) \
             ON CONFLICT (module_id) DO UPDATE SET payload = EXCLUDED.payload, updated_at = now()",
        )
        .bind(module_id)
        .bind(payload)
        .execute(&mut scope)
        .await;
        if let Err(e) = res {
            failed = Some(e);
            break;
        }
    }
    drop(scope);
    drop(guard);
    match failed {
        None => Json(json!({ "success": true, "count": prepared.len() })).into_response(),
        Some(e) => {
            tracing::error!("推送微前端注册表失败: {}", e);
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": "推送注册表失败" })),
            )
                .into_response()
        }
    }
}

// ============================ 报表 ============================

#[derive(Debug, Clone, Deserialize)]
pub struct ReportQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub category: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl ReportQuery {
    fn bounds(&self) -> (i64, i64) {
        let size = self.page_size.or(self.limit).unwrap_or(20).clamp(1, 200);
        let offset = self
            .offset
            .unwrap_or_else(|| {
                let page = self.page.unwrap_or(1).max(1);
                (page - 1) * size
            })
            .max(0);
        (size, offset)
    }
}

fn report_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.get::<Uuid, _>("id"),
        "name": r.get::<String, _>("name"),
        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
        "type": r.try_get::<Option<String>, _>("type").ok().flatten(),
        "category": r.try_get::<Option<String>, _>("category").ok().flatten(),
        "lastGenerated": r
            .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_generated_at")
            .ok()
            .flatten()
            .map(|t| t.to_rfc3339()),
        "owner_id": r.try_get::<Option<Uuid>, _>("owner_id").ok().flatten(),
        "created_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/core/reports",
    tag = "Report",
    responses((status = 200, description = "报表列表"))
)]
pub async fn list_reports(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Query(q): Query<ReportQuery>,
) -> ApiResponse<Value> {
    let (size, offset) = q.bounds();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开报表作用域", e),
    };
    match sqlx::query(
        "SELECT id, name, description, type, category, last_generated_at, owner_id, created_at \
         FROM public.core_reports WHERE deleted_at IS NULL \
           AND ($1::text IS NULL OR category = $1) \
         ORDER BY created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(q.category.as_deref())
    .bind(size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(report_json).collect();
            api_success(
                json!({ "items": items, "total": items.len(), "page": 1, "pageSize": size }),
            )
        }
        Err(e) => internal("查询报表列表", e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/core/reports/{id}",
    tag = "Report",
    params(("id" = String, Path, description = "报表 ID")),
    responses((status = 200, description = "报表详情"), (status = 404, description = "不存在"))
)]
pub async fn get_report(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let rid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的报表 ID".to_string()))
        }
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开报表作用域", e),
    };
    match sqlx::query(
        "SELECT id, name, description, type, category, last_generated_at, owner_id, created_at \
         FROM public.core_reports WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(rid)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(r)) => api_success(report_json(&r)),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("报表不存在".to_string())),
        Err(e) => internal("查询报表", e),
    }
}

/// 刷新报表：只更新 `last_generated_at` 并返回报表对象。
///
/// 真正的取数/渲染不在本批范围——desktop 端调它是一个「生成一次」的动作，
/// 这里如实只推进生成时间，不做假数据的报表计算。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    path = "/api/core/reports/{id}/refresh",
    tag = "Report",
    params(("id" = String, Path, description = "报表 ID")),
    responses((status = 200, description = "刷新后的报表"), (status = 404, description = "不存在"))
)]
pub async fn refresh_report(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let rid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的报表 ID".to_string()))
        }
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return internal("打开报表作用域", e),
    };
    match sqlx::query(
        "UPDATE public.core_reports SET last_generated_at = now(), updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL \
         RETURNING id, name, description, type, category, last_generated_at, owner_id, created_at",
    )
    .bind(rid)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(r)) => api_success(report_json(&r)),
        // 0 行命中（报表被并发删除）：显式回滚后再返回 404，避免「写入后非 2xx」被静默丢弃
        Ok(None) => {
            drop(scope);
            if let Some(tx) = guard.take() {
                let _ = tx.rollback().await;
            }
            ApiResponse::from(TopemsError::ResourceNotFound("报表不存在".to_string()))
        }
        Err(e) => {
            drop(scope);
            if let Some(tx) = guard.take() {
                let _ = tx.rollback().await;
            }
            internal("刷新报表", e)
        }
    }
}

/// MF 模块注册表路由（`/registry`）。挂载方负责前缀：core 挂 `/mf`，网关挂 `/api/mf`。
pub fn mf_routes<S>(db: Db) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/registry", get(get_registry).post(push_registry))
        .layer(Extension(db))
}

/// 报表路由（`/`、`/{id}`、`/{id}/refresh`）。挂载方负责前缀：core 挂 `/reports`，网关挂 `/api/reports`。
pub fn reports_routes<S>(db: Db) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/", get(list_reports))
        // api-dup-exempt: 单段资源详情，归一化后与 integration /{entity} 同形，语义与路径都不同
        .route("/{id}", get(get_report))
        .route("/{id}/refresh", post(refresh_report))
        .layer(Extension(db))
}

// ============================ 网关根前缀别名（/api/mf、/api/reports） ============================
//
// 前端 baseURL 直连根前缀（apps/web registry-api.ts、apps/desktop reports.ts），
// server 单体模式把同一组 handler 额外 nest 到 /api/mf、/api/reports（见
// svc/server/src/modules/unified_core_real_module.rs）。utoipa 单函数单 path，
// 原 handler 注解的是 /api/core/*，故这里为网关别名提供薄包装（独立注解、同参透传），
// 与 flow monitor 别名（instance_extra.rs）同一范式。

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/mf/registry",
    tag = "MF-Registry",
    responses((status = 200, description = "模块清单数组"))
)]
pub async fn get_registry_gateway(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> impl IntoResponse {
    get_registry(Extension(db), Extension(txn_arc), Extension(claims)).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    path = "/api/mf/registry",
    tag = "MF-Registry",
    responses((status = 200, description = "推送结果"), (status = 400, description = "请求体必须是数组"))
)]
pub async fn push_registry_gateway(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    push_registry(
        Extension(db),
        Extension(txn_arc),
        Extension(claims),
        Json(body),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/reports",
    tag = "Report",
    responses((status = 200, description = "报表列表"))
)]
pub async fn list_reports_gateway(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<ReportQuery>,
) -> ApiResponse<Value> {
    list_reports(
        Extension(db),
        Extension(txn_arc),
        Extension(claims),
        Query(q),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/reports/{id}",
    tag = "Report",
    params(("id" = String, Path, description = "报表 ID")),
    responses((status = 200, description = "报表详情"), (status = 404, description = "不存在"))
)]
pub async fn get_report_gateway(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    get_report(
        Extension(db),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    path = "/api/reports/{id}/refresh",
    tag = "Report",
    params(("id" = String, Path, description = "报表 ID")),
    responses((status = 200, description = "刷新后的报表"), (status = 404, description = "不存在"))
)]
pub async fn refresh_report_gateway(
    Extension(db): Extension<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    refresh_report(
        Extension(db),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

/// 网关根前缀别名路由（`/api/mf`）：绑定带 `/api/mf` 注解的薄包装。
pub fn mf_gateway_routes<S>(db: Db) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        // api-dup-exempt: 网关别名，挂载前缀 /api/mf 与 core 的 /mf 不同，不是同一路径
        .route(
            "/registry",
            get(get_registry_gateway).post(push_registry_gateway),
        )
        .layer(Extension(db))
}

/// 网关根前缀别名路由（`/api/reports`）：绑定带 `/api/reports` 注解的薄包装。
pub fn reports_gateway_routes<S>(db: Db) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/", get(list_reports_gateway))
        // api-dup-exempt: 网关别名，挂载前缀 /api/reports 与 core 的 /reports 不同
        .route("/{id}", get(get_report_gateway))
        // api-dup-exempt: 同上，别名前缀不同；单段参数归一化后与 integration /{entity} 同形但语义不同
        .route("/{id}/refresh", post(refresh_report_gateway))
        .layer(Extension(db))
}
