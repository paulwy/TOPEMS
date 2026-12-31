use axum::{
    extract::{Extension, FromRef},
    http::HeaderMap,
    routing::get,
    Router,
};
use chrono::Utc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::{CreateWarehouseRequest, UpdateWarehouseRequest, Warehouse};
use crate::modules::audit::log_audit_event;
use crate::modules::warehouse_status::WarehouseStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use std::sync::Arc;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::mdm_publish::defer_master_data_event;
use topems_shared_auth::require_tenant;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;
use topems_shared_event::event::{
    commit_retry, CacheInvalidatedPayload, EventPublisher, EventType, MasterDataAction,
    MasterDataDomain,
};

/// D6：发布 CacheInvalidated（缓存失效）；失败入 Redis ZSET 重试队列。
/// 缓存失效为 best-effort（下游 TTL 自愈），但仍走统一重试兜底。
async fn publish_cache_invalidated_with_retry(
    publisher: &Arc<EventPublisher>,
    cache_key_pattern: String,
    invalidation_level: &str,
    reason: Option<String>,
) {
    if let Err(e) = publisher
        .publish_cache_invalidated(&cache_key_pattern, invalidation_level, reason.as_deref())
        .await
    {
        tracing::warn!("[wms] CacheInvalidated 发布失败: {}，入重试队列", e);
        let payload = CacheInvalidatedPayload {
            source_service: "wms".to_string(),
            source_instance: format!("retry-{}", std::process::id()),
            cache_key_pattern,
            invalidation_level: invalidation_level.to_string(),
            reason,
            invalidated_at: Utc::now(),
        };
        commit_retry::push_retry_typed("wms", EventType::CacheInvalidated, &payload).await;
    }
}

fn warehouse_cache_key(tenant_id: &Option<Uuid>, id: Uuid, locale: Option<&str>) -> String {
    let t = tenant_id.map_or("all".to_string(), |t| t.to_string());
    match locale {
        Some(l) => format!("wms:warehouse:get:{}:{}:{}", t, id, l),
        None => format!("wms:warehouse:get:{}:{}", t, id),
    }
}

fn warehouse_list_cache_key(
    tenant_id: &Option<Uuid>,
    page: i64,
    page_size: i64,
    search: &Option<String>,
    status: &Option<String>,
    locale: Option<&str>,
) -> String {
    let t = tenant_id.map_or("all".to_string(), |t| t.to_string());
    match locale {
        Some(l) => format!(
            "wms:warehouse:list:{}:page:{}:size:{}:search:{:?}:status:{:?}:{}",
            t, page, page_size, search, status, l
        ),
        None => format!(
            "wms:warehouse:list:{}:page:{}:size:{}:search:{:?}:status:{:?}",
            t, page, page_size, search, status
        ),
    }
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/warehouses", get(list_warehouses).post(create_warehouse))
        .route(
            "/warehouses/{id}",
            get(get_warehouse)
                .put(update_warehouse)
                .delete(delete_warehouse),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/warehouses",
    responses(
        (status = 200, description = "list_warehouses OK")
    ),
    tag = "WMS/warehouse"
)]
pub async fn list_warehouses(
    axum::extract::State(state): axum::extract::State<ApiState>,
    axum::extract::Extension(claims): axum::extract::Extension<Claims>,
    axum::extract::Query(params): axum::extract::Query<PaginationParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> = match params.status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match WarehouseStatus::from_db_str(raw) {
                Ok(status) => Some(status.as_db_str().to_string()),
                Err(msg) => return ApiResponse::bad_request(&msg),
            }
        }
        _ => None,
    };
    let canonical_statuses: Vec<String> = WarehouseStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let tenant_id: Option<Uuid> = match require_tenant(&claims, &headers) {
        Ok(t) => Some(t),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let cache_key = warehouse_list_cache_key(
        &tenant_id,
        page,
        page_size,
        &params.search,
        &status_filter,
        Some(Locale::from_headers(&headers).as_sql()),
    );

    if let Some(cached) = state.warehouse_cache.get(&cache_key).await {
        tracing::debug!("📋 仓库列表缓存命中: {}", cache_key);
        return ApiResponse::success(cached, "获取仓库列表成功");
    }

    let result = sqlx::query_as::<_, Warehouse>(
        only_own_schema_query!("wms", r#"
        SELECT id, tenant_id, CASE WHEN $5 = 'en' THEN COALESCE(warehouse_name_en, warehouse_name) ELSE warehouse_name END AS name, warehouse_code as code, address, manager, contact_phone as phone, status, created_at, updated_at
        FROM wms.warehouses
          WHERE ($1::text IS NULL OR warehouse_name ILIKE $1 OR warehouse_code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND status = ANY($6::text[])
          AND ($7::uuid IS NULL OR tenant_id = $7::uuid)
          AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#),
    )
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(Locale::from_headers(&headers).as_sql())
    .bind(&canonical_statuses)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(warehouses) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.warehouses
                  WHERE ($1::text IS NULL OR warehouse_name ILIKE $1 OR warehouse_code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND status = ANY($3::text[])
                  AND ($4::uuid IS NULL OR tenant_id = $4::uuid)
                  AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(&canonical_statuses)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await;

            // 计数失败不能当 0：否则前端会拿到「有数据但 total=0」的分页，翻页直接空。
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计仓库数量失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计仓库数量失败".to_string(),
                    ));
                }
            };

            let response_data = serde_json::json!({
                "warehouses": warehouses,
                "items": warehouses,
                "total": total,
                "page": page,
                "page_size": page_size
            });

            state
                .warehouse_cache
                .set(cache_key, response_data.clone())
                .await;

            ApiResponse::success(response_data, "获取仓库列表成功")
        }
        Err(e) => {
            tracing::error!("获取仓库列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取仓库列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/warehouses",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/warehouse"
)]
pub async fn create_warehouse(
    axum::extract::State(state): axum::extract::State<ApiState>,
    axum::extract::Extension(claims): axum::extract::Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Json(req): axum::extract::Json<CreateWarehouseRequest>,
) -> ApiResponse<Warehouse> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();
    // 租户绑定对齐新惯例（与 mobile sync-policy v3 同款）：超管→SQL NULL（公共行，
    // 命中 RLS `tenant_id IS NULL` 分支），普通用户→claims.tenant_id。organization_id
    // 为业务 NOT NULL 列，保持单租户默认值不动。
    let tenant_id: Option<Uuid> = match require_tenant(&claims, &headers) {
        Ok(t) => Some(t),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    if req.name.trim().is_empty() {
        return ApiResponse::bad_request("仓库名称不能为空");
    }
    // 表上没有 (tenant_id, warehouse_code) 唯一约束，只能写入前显式判重，
    // 否则同一租户可建出多条同编号仓库，下游按 code 引用会串。
    if let Some(code) = req.code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        let dup = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "wms",
            r#"SELECT COUNT(*) FROM wms.warehouses WHERE warehouse_code = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR tenant_id = $2::uuid)"#
        ))
        .bind(code)
        .bind(tenant_id)
        .fetch_one(&mut **txn)
        .await;
        match dup {
            Ok(0) => {}
            Ok(_) => return ApiResponse::conflict("仓库编号已存在"),
            Err(e) => {
                tracing::error!("校验仓库编号唯一性失败: {}", e);
                return ApiResponse::server_error("校验仓库编号失败");
            }
        }
    }

    let create_status = match req.status.as_deref() {
        None => WarehouseStatus::DEFAULT.as_db_str().to_string(),
        Some(raw) => match WarehouseStatus::from_db_str(raw) {
            Ok(status) => status.as_db_str().to_string(),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let result = sqlx::query_as::<_, Warehouse>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.warehouses (id, tenant_id, org_id, organization_id, warehouse_name, name, warehouse_code, address, manager, contact_phone, status, created_at, updated_at, warehouse_name_en)
        VALUES ($1, $2, $2, $2, $3::text, $3::text, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, tenant_id, CASE WHEN $12 = 'en' THEN COALESCE(warehouse_name_en, warehouse_name) ELSE warehouse_name END AS name, warehouse_code as code, address, manager, contact_phone as phone, status, created_at, updated_at
        "#),
    )

    .bind(id)
    .bind(tenant_id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(&req.address)
    .bind(&req.manager)
    .bind(&req.phone)
    .bind(&create_status)
    .bind(now)
    .bind(now)
    .bind(&req.warehouse_name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(warehouse) => (
            ApiResponse::success(warehouse.clone(), "仓库创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建仓库失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("仓库创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(warehouse) = &result {
        serde_json::to_value(warehouse).ok()
    } else {
        None
    };

    if status == "success" {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
        state.warehouse_cache.clear_l1();
        tracing::debug!("🗑️ 仓库列表缓存已清空（创建仓库）");
        if let Ok(created) = &result {
            // 仓库是主数据域之一：写入成功后向总线发布变更，供 ERP/BI 收敛引用。
            // 走 defer_post_commit，事务未提交（上面 commit 失败会早退）不会投出事件。
            defer_master_data_event(
                MasterDataDomain::Warehouse,
                MasterDataAction::Created,
                "wms",
                &created.id.to_string(),
                created.code.as_deref().unwrap_or_default(),
                &created.name,
                &created.status,
                created.tenant_id,
                vec!["name".to_string(), "code".to_string(), "status".to_string()],
            );
        }
        if let Some(publisher) = &state.event_publisher {
            publish_cache_invalidated_with_retry(
                publisher,
                "wms:warehouse:*".to_string(),
                "pattern",
                Some("warehouse_created".to_string()),
            )
            .await;
        }
    }

    log_audit_event(
        &state.db,
        "create".to_string(),
        "warehouse".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/warehouses/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "查询成功", body = Warehouse, content_type = "application/json"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/warehouse"
)]
pub async fn get_warehouse(
    axum::extract::State(state): axum::extract::State<ApiState>,
    axum::extract::Extension(claims): axum::extract::Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Warehouse> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 租户严格取自请求上下文（超管的 x-tenant-id 已由中间件写入 claims）。
    // 不再对超管降级成 NULL，也不再用行内 tenant 兜底掩盖缺少租户。
    let tenant_id: Option<Uuid> = match require_tenant(&claims, &headers) {
        Ok(tenant) => Some(tenant),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let cache_key = warehouse_cache_key(
        &tenant_id,
        id,
        Some(Locale::from_headers(&headers).as_sql()),
    );

    if let Some(cached) = state.warehouse_cache.get(&cache_key).await {
        tracing::debug!("📋 仓库缓存命中: {}", cache_key);
        if let Ok(warehouse) = serde_json::from_value::<Warehouse>(cached) {
            return ApiResponse::success(warehouse, "获取仓库成功");
        }
    }

    // 按 id 读不再用规范状态集过滤：否则 status 为 NULL 或历史值（如曾被放宽 CHECK 写入的 pending/approved）
    // 的仓库在详情页 404，用户既看不到也改不掉。
    let result = sqlx::query_as::<_, Warehouse>(
        only_own_schema_query!("wms", r#"
        SELECT id, tenant_id, CASE WHEN $2 = 'en' THEN COALESCE(warehouse_name_en, warehouse_name) ELSE warehouse_name END AS name, warehouse_code as code, address, manager, contact_phone as phone, status, created_at, updated_at
        FROM wms.warehouses WHERE id = $1 AND deleted_at IS NULL AND ($3::uuid IS NULL OR tenant_id = $3::uuid)
        "#),
    )
    .bind(id)
    .bind(Locale::from_headers(&headers).as_sql())
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(warehouse)) => {
            if let Ok(value) = serde_json::to_value(&warehouse) {
                state.warehouse_cache.set(cache_key, value).await;
            }
            ApiResponse::success(warehouse, "获取仓库成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("仓库不存在".to_string())),
        Err(e) => {
            tracing::error!("获取仓库失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取仓库失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/warehouses/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "更新成功", body = Warehouse, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/warehouse"
)]
pub async fn update_warehouse(
    axum::extract::State(state): axum::extract::State<ApiState>,
    axum::extract::Extension(claims): axum::extract::Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Json(req): axum::extract::Json<UpdateWarehouseRequest>,
) -> ApiResponse<Warehouse> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    // 超管→None（SQL NULL，匹配 RLS 公共行）；普通用户→claims.tenant_id，与 get/list 对齐
    let tenant_id: Option<Uuid> = match require_tenant(&claims, &headers) {
        Ok(t) => Some(t),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let existing = sqlx::query_as::<_, Warehouse>(
        only_own_schema_query!("wms", r#"
        SELECT id, tenant_id, COALESCE(warehouse_name_en, warehouse_name) as name, warehouse_code as code, address, manager, contact_phone as phone, status, created_at, updated_at
        FROM wms.warehouses WHERE id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR tenant_id = $2::uuid)
        "#),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(w)) => w,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("仓库不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询仓库失败", e)),
    };

    if req.name.as_deref().is_some_and(|raw| raw.trim().is_empty()) {
        return ApiResponse::bad_request("仓库名称不能为空");
    }
    let locale_sql = Locale::from_headers(&headers).as_sql();
    let is_en = locale_sql == "en";
    let submitted_name = req.name.clone();
    // en 客户端拿到的 name 是 COALESCE(warehouse_name_en, warehouse_name) 的显示值（英文），
    // 直接回写 warehouse_name 会把中文主名覆盖掉，所以按 locale 分流到对应列。
    let zh_name = if is_en { None } else { submitted_name.clone() };
    let en_name = if is_en {
        req.warehouse_name_en
            .clone()
            .or_else(|| submitted_name.clone())
    } else {
        req.warehouse_name_en.clone()
    };
    let code = req.code.or(existing.code);
    let address = req.address.or(existing.address);
    let manager = req.manager.or(existing.manager);
    let phone = req.phone.or(existing.phone);
    // 库里状态可能不在规范集内（历史值/曾放宽 CHECK 写入），此时不允许静默改写，
    // 要求调用方显式给出 status 才能修正。
    let requested_status = match req.status.as_deref() {
        Some(raw) => match WarehouseStatus::from_db_str(raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => match WarehouseStatus::from_db_str(&existing.status) {
            Ok(status) => status,
            Err(_) => {
                let msg = format!(
                    "仓库当前状态 `{}` 不在规范值内，请显式指定 status（{}）后再提交",
                    existing.status,
                    WarehouseStatus::DB_VALUES.join("/")
                );
                return ApiResponse::bad_request(&msg);
            }
        },
    };
    let status = requested_status.as_db_str().to_string();
    // 乐观锁比对的必须是库里原始值，而不是规范化后的值，否则历史状态行永远更新不到。
    let previous_status = existing.status.clone();
    let now = Utc::now();

    let result = sqlx::query_as::<_, Warehouse>(
        only_own_schema_query!("wms", r#"
        UPDATE wms.warehouses SET
            warehouse_name = COALESCE($2::text, warehouse_name),
            name = COALESCE($2::text, name),
            warehouse_code = $3,
            address = $4,
            manager = $5,
            contact_phone = $6,
            status = $7,
            updated_at = $8,
            warehouse_name_en = COALESCE($9::text, warehouse_name_en)
        WHERE id = $1 AND status = $10 AND deleted_at IS NULL AND ($12::uuid IS NULL OR tenant_id = $12::uuid)
        RETURNING id, tenant_id, CASE WHEN $11 = 'en' THEN COALESCE(warehouse_name_en, warehouse_name) ELSE warehouse_name END AS name, warehouse_code as code, address, manager, contact_phone as phone, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&zh_name)
    .bind(&code)
    .bind(&address)
    .bind(&manager)
    .bind(&phone)
    .bind(&status)
    .bind(now)
    .bind(&en_name)
    .bind(&previous_status)
    .bind(locale_sql)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(warehouse) => (
            ApiResponse::success(warehouse.clone(), "仓库更新成功"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("仓库状态已变化，请刷新后重试"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("更新仓库失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("仓库更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(warehouse) = &result {
        serde_json::to_value(warehouse).ok()
    } else {
        None
    };

    if status_str == "success" {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
        let cache_key = warehouse_cache_key(&tenant_id, id, None);
        state.warehouse_cache.remove(&cache_key).await;
        state.warehouse_cache.clear_l1();
        tracing::debug!("🗑️ 仓库缓存已失效: {}", cache_key);
        if let Ok(updated) = &result {
            defer_master_data_event(
                MasterDataDomain::Warehouse,
                MasterDataAction::Updated,
                "wms",
                &updated.id.to_string(),
                updated.code.as_deref().unwrap_or_default(),
                &updated.name,
                &updated.status,
                updated.tenant_id,
                vec!["name".to_string(), "code".to_string(), "status".to_string()],
            );
        }
        if let Some(publisher) = &state.event_publisher {
            publish_cache_invalidated_with_retry(
                publisher,
                "wms:warehouse:*".to_string(),
                "pattern",
                Some("warehouse_updated".to_string()),
            )
            .await;
        }
    }

    log_audit_event(
        &state.db,
        "update".to_string(),
        "warehouse".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/warehouses/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 409, description = "仓库仍被引用：其下库位 > 0 或仍有库存 > 0，需先清空或转移"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/warehouse"
)]
pub async fn delete_warehouse(
    axum::extract::State(state): axum::extract::State<ApiState>,
    axum::extract::Extension(claims): axum::extract::Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 超管→None（SQL NULL，匹配 RLS 公共行）；普通用户→claims.tenant_id，与 get/list 对齐
    let tenant_id: Option<Uuid> = match require_tenant(&claims, &headers) {
        Ok(t) => Some(t),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    // 先取主数据要素（code/name/tenant），删除成功后随事件投给下游收敛引用。
    let mdm_snapshot = match sqlx::query_as::<_, (Option<String>, String, Option<Uuid>)>(
        only_own_schema_query!(
            "wms",
            r#"SELECT warehouse_code, warehouse_name, tenant_id FROM wms.warehouses WHERE id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR tenant_id = $2::uuid)"#
        ),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取仓库主数据快照失败: {}", e);
            return ApiResponse::server_error("读取仓库主数据快照失败");
        }
    };

    // 引用校验：仓库下还有库位或仍有实物库存时不允许删，否则会留下孤立库位与孤儿库存。
    let refs = sqlx::query_as::<_, (i64, i64)>(
        only_own_schema_query!(
            "wms",
            r#"
            SELECT
              (SELECT COUNT(*) FROM wms.locations WHERE warehouse_id = $1 AND deleted_at IS NULL),
              (SELECT COUNT(*) FROM wms.inventory WHERE warehouse_id = $1 AND deleted_at IS NULL AND quantity > 0)
            "#
        ),
    )
    .bind(id)
    .fetch_one(&mut **txn)
    .await;

    match refs {
        Ok((0, 0)) => {}
        Ok((locations, stocked)) => {
            let msg = format!(
                "仓库仍被引用：库位 {} 条、有库存物料 {} 条，请先清空或转移后再删除",
                locations, stocked
            );
            return ApiResponse::conflict(&msg);
        }
        Err(e) => {
            tracing::error!("校验仓库引用失败: {}", e);
            return ApiResponse::server_error("校验仓库引用失败");
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.warehouses SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR tenant_id = $2::uuid)"#
    ))
    .bind(id)
    .bind(tenant_id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "仓库删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("仓库不存在".to_string())),
            "error",
            Some("仓库不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除仓库失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("仓库删除失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    if status_str == "success" {
        let cache_key = warehouse_cache_key(&tenant_id, id, None);
        state.warehouse_cache.remove(&cache_key).await;
        state.warehouse_cache.clear_l1();
        tracing::debug!("🗑️ 仓库缓存已失效: {}", cache_key);
        if let Some((code, name, row_tenant)) = &mdm_snapshot {
            defer_master_data_event(
                MasterDataDomain::Warehouse,
                MasterDataAction::Deleted,
                "wms",
                &id.to_string(),
                code.as_deref().unwrap_or_default(),
                name,
                // 与 scm/supplier 删除口径一致：Deleted 事件的 status 统一投 "deleted"，
                // 下游无需再判断软删行快照里的历史状态。
                "deleted",
                *row_tenant,
                vec!["status".to_string()],
            );
        }
        if let Some(publisher) = &state.event_publisher {
            publish_cache_invalidated_with_retry(
                publisher,
                "wms:warehouse:*".to_string(),
                "pattern",
                Some("warehouse_deleted".to_string()),
            )
            .await;
        }
    }

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "warehouse".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_warehouse_cache_key() {
        let tenant_id = Uuid::nil();
        let id = Uuid::nil();
        let key = warehouse_cache_key(&Some(tenant_id), id, None);
        assert_eq!(key, format!("wms:warehouse:get:{}:{}", tenant_id, id));
        assert!(key.starts_with("wms:warehouse:get:"));
    }

    #[test]
    fn test_warehouse_cache_key_different_ids() {
        let tenant_id = Uuid::nil();
        let id1 = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
        let id2 = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
        let key1 = warehouse_cache_key(&Some(tenant_id), id1, None);
        let key2 = warehouse_cache_key(&Some(tenant_id), id2, None);
        assert_ne!(key1, key2);
    }

    #[test]
    fn test_warehouse_list_cache_key() {
        let tenant_id = Uuid::nil();
        let key = warehouse_list_cache_key(
            &Some(tenant_id),
            1,
            20,
            &Some("test".to_string()),
            &Some("active".to_string()),
            None,
        );
        assert!(key.starts_with("wms:warehouse:list:"));
        assert!(key.contains("page:1"));
        assert!(key.contains("size:20"));
        assert!(key.contains("search:"));
        assert!(key.contains("status:"));
    }

    #[test]
    fn test_warehouse_list_cache_key_default() {
        let tenant_id = Uuid::nil();
        let key = warehouse_list_cache_key(&Some(tenant_id), 1, 10, &None, &None, None);
        assert!(key.starts_with("wms:warehouse:list:"));
        assert!(key.contains("page:1"));
        assert!(key.contains("size:10"));
    }

    #[test]
    fn test_warehouse_list_cache_key_different_pages() {
        let tenant_id = Uuid::nil();
        let key1 = warehouse_list_cache_key(&Some(tenant_id), 1, 10, &None, &None, None);
        let key2 = warehouse_list_cache_key(&Some(tenant_id), 2, 10, &None, &None, None);
        assert_ne!(key1, key2);
    }
}
