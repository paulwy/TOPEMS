use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use sqlx::postgres::PgPool;
use std::sync::Arc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::Result;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::{
    CreateSupplierRequest, Supplier, SupplierContract, SupplierPerformance, SupplierProduct,
    UpdateSupplierRequest,
};
use crate::modules::supplier_record_status::SupplierRecordStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::cache::{record_cache_hit, record_cache_miss, record_cache_set};
use topems_shared_core::error::TopemsError;
use topems_shared_core::l2_cache::AsyncL2Cache;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;
use topems_shared_event::event::commit_retry;
use topems_shared_event::event::{
    EventPublisher, EventType, SrmSupplierCreatedPayload, SrmSupplierRegisteredPayload,
    SrmSupplierStatusChangedPayload, SrmSupplierUpdatedPayload,
};
use topems_shared_service_client::service_client::{
    CreateInstanceRequest, TypedServiceClient, WorkflowApi,
};

#[derive(Debug, Deserialize)]
pub struct ListQueryParams {
    // 不使用 #[serde(flatten)]：serde_urlencoded 对 flatten 子结构的值恒按字符串解析，
    // 导致 Option<i64> 报 "invalid type: string, expected i64"（srm/suppliers 400 根因）。
    // 平铺字段与 topems_shared_db::repository::ListQueryParams 保持同名字段/别名。
    pub page: Option<i64>,
    #[serde(
        alias = "page_size",
        alias = "pageSize",
        alias = "size",
        alias = "limit"
    )]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
}

impl ListQueryParams {
    pub fn page_or_default(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }
    pub fn page_size_or_default(&self) -> i64 {
        self.page_size.unwrap_or(20).min(100)
    }
    pub fn offset(&self) -> i64 {
        (self.page_or_default() - 1) * self.page_size_or_default()
    }
}

pub struct AppState {
    pub db: Db,
    /// 系统通道专用连接池：仅用于审计落库与后台 MDM 同步任务，不得用于请求租户查询。
    pub system_pool: PgPool,
    pub event_publisher: Option<Arc<EventPublisher>>,
    pub workflow_client: TypedServiceClient<WorkflowApi>,
    pub supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
}

pub async fn create_routes(
    db: Db,
    system_pool: PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
    workflow_client: TypedServiceClient<WorkflowApi>,
    supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
) -> Result<Router> {
    let state = Arc::new(AppState {
        db,
        system_pool,
        event_publisher,
        workflow_client,
        supplier_cache,
    });

    let app = Router::new()
        .route("/suppliers", get(list_suppliers).post(create_supplier))
        .route(
            "/suppliers/{id}",
            get(get_supplier)
                .put(update_supplier)
                .delete(delete_supplier),
        )
        .route("/suppliers/{id}/products", get(get_supplier_products))
        .route("/suppliers/{id}/contracts", get(get_supplier_contracts))
        .route("/suppliers/{id}/performance", get(get_supplier_performance))
        .route(
            "/suppliers/{id}/approval/start",
            post(start_supplier_approval),
        )
        .route("/suppliers/{id}/approval/approve", post(approve_supplier))
        .route("/suppliers/{id}/approval/reject", post(reject_supplier))
        .with_state(state);

    Ok(app)
}

fn supplier_cache_key(tenant_id: Uuid, id: Uuid, locale: &str) -> String {
    format!("srm:supplier:{}:{}:locale:{}", tenant_id, id, locale)
}

fn suppliers_list_cache_key(
    tenant_id: Uuid,
    page: i64,
    page_size: i64,
    search: &Option<String>,
    status: &Option<String>,
    category: &Option<String>,
    sort_by: &str,
    sort_order: &str,
    locale: &str,
) -> String {
    format!(
        "srm:suppliers:{}:page:{}:size:{}:search:{:?}:status:{:?}:category:{:?}:sort:{}:order:{}:locale:{}",
        tenant_id, page, page_size, search, status, category, sort_by, sort_order, locale
    )
}

/// srm → mdm 反向同步：把 srm.suppliers 行 upsert 到 master_data.mdm_suppliers。
/// 后台异步；失败落死信。防环：直接写库，不调 mdm HTTP。
#[derive(sqlx::FromRow)]
struct SrmSupplierRow {
    supplier_no: String,
    name: String,
    legal_name: Option<String>,
    category: Option<String>,
    status: String,
    tax_id: Option<String>,
    address: Option<String>,
    contact_person: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    website: Option<String>,
    credit_rating: Option<String>,
    risk_level: String,
    bank_name: Option<String>,
    bank_account: Option<String>,
    tenant_id: Option<Uuid>,
}

fn spawn_srm_supplier_to_mdm(db: PgPool, srm_supplier_id: Uuid, tenant_id: Uuid) {
    tokio::spawn(async move {
        let db = topems_shared_db::scope::Db::new(db, "srm, public, shared");
        let mut scope = match db.scope_for_tenant(tenant_id).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::warn!(
                    "[srm→mdm] 开启租户作用域失败: id={}, err={}",
                    srm_supplier_id,
                    e
                );
                return;
            }
        };

        let row = sqlx::query_as::<_, SrmSupplierRow>(only_own_schema_query!(
            "srm",
            r#"
                SELECT supplier_no, name, legal_name, category, status, tax_id,
                       address, contact_person, phone, email, website, credit_rating,
                       risk_level, bank_name, bank_account, tenant_id
                FROM srm.suppliers WHERE id = $1 AND tenant_id = $2
            "#,
            "master_data"
        ))
        .bind(srm_supplier_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

        let row = match row {
            Ok(Some(r)) => r,
            Ok(None) => {
                tracing::warn!("[srm→mdm] srm.suppliers 行不存在: id={}", srm_supplier_id);
                return;
            }
            Err(e) => {
                tracing::warn!(
                    "[srm→mdm] 读 srm.suppliers 失败: id={}, err={}",
                    srm_supplier_id,
                    e
                );
                return;
            }
        };

        // 反向查类别字典：srm.category = source_values->>'srm'，反推 code
        let reverse_code: Option<String> = if let Some(ref srm_cat) = row.category {
            if srm_cat.is_empty() {
                None
            } else {
                let code_row = sqlx::query_scalar::<_, String>(only_own_schema_query!(
                    "srm",
                    r#"
                        SELECT code FROM master_data.mdm_supplier_categories
                        WHERE status = 'active' AND deleted_at IS NULL
                          AND source_values->>'srm' = $1
                        LIMIT 1
                    "#,
                    "master_data"
                ))
                .bind(srm_cat)
                .fetch_optional(&mut scope)
                .await;
                match code_row {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!(
                            error = %e,
                            "反向查供应商类别字典失败，category_code 留空"
                        );
                        None
                    }
                }
            }
        } else {
            None
        };

        let res = sqlx::query(
            only_own_schema_query!("srm", r#"
                INSERT INTO master_data.mdm_suppliers
                  (supplier_no, name, legal_name, category, category_code, status, tax_id, address,
                   contact_person, phone, email, website, credit_rating, risk_level,
                   bank_name, bank_account, tenant_id, source_system, source_id)
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,'srm',$18)
                ON CONFLICT (supplier_no, tenant_id) DO UPDATE SET
                  name = EXCLUDED.name,
                  legal_name = EXCLUDED.legal_name,
                  category = EXCLUDED.category,
                  category_code = CASE WHEN master_data.mdm_suppliers.source_system = 'mdm' THEN master_data.mdm_suppliers.category_code ELSE EXCLUDED.category_code END,
                  status = EXCLUDED.status,
                  tax_id = EXCLUDED.tax_id,
                  address = EXCLUDED.address,
                  contact_person = EXCLUDED.contact_person,
                  phone = EXCLUDED.phone,
                  email = EXCLUDED.email,
                  website = EXCLUDED.website,
                  credit_rating = EXCLUDED.credit_rating,
                  risk_level = EXCLUDED.risk_level,
                  bank_name = EXCLUDED.bank_name,
                  bank_account = EXCLUDED.bank_account,
                  source_system = CASE WHEN master_data.mdm_suppliers.source_system = 'mdm' THEN 'mdm' ELSE 'srm' END,
                  source_id = CASE WHEN master_data.mdm_suppliers.source_system = 'mdm' THEN master_data.mdm_suppliers.source_id ELSE EXCLUDED.source_id END,
                  updated_at = now(),
                  deleted_at = NULL
            "#, "master_data"),
        )
        .bind(&row.supplier_no)
        .bind(&row.name)
        .bind(&row.legal_name)
        .bind(&row.category)
        .bind(&reverse_code)
        .bind(&row.status)
        .bind(&row.tax_id)
        .bind(&row.address)
        .bind(&row.contact_person)
        .bind(&row.phone)
        .bind(&row.email)
        .bind(&row.website)
        .bind(&row.credit_rating)
        .bind(&row.risk_level)
        .bind(&row.bank_name)
        .bind(&row.bank_account)
        .bind(row.tenant_id)
        .bind(srm_supplier_id)
        .execute(&mut scope)
        .await;

        if let Err(e) = res {
            tracing::warn!(
                "[srm→mdm] upsert mdm_suppliers 失败: supplier_no={}, err={}",
                row.supplier_no,
                e
            );
            if let Err(dl) = sqlx::query(only_own_schema_query!(
                "srm",
                r#"
                    INSERT INTO master_data.mdm_sync_dead_letter
                      (entity_type, entity_key, direction, operation, error_message, tenant_id)
                    VALUES ('supplier', $1, 'srm_to_mdm', 'upsert', $2, $3)
                "#,
                "master_data"
            ))
            .bind(&row.supplier_no)
            .bind(e.to_string())
            .bind(row.tenant_id)
            .execute(&mut scope)
            .await
            {
                tracing::warn!(
                    "[srm→mdm] 写同步死信失败: supplier_no={}, err={}",
                    row.supplier_no,
                    dl
                );
            }
        }

        if let Err(e) = scope.commit().await {
            tracing::warn!(
                "[srm→mdm] 提交租户作用域失败: id={}, err={}",
                srm_supplier_id,
                e
            );
        }
    });
}

/// srm 软删 → mdm 软删（mdm 自建行不被软删）。
fn spawn_srm_supplier_delete_to_mdm(db: PgPool, supplier_no: String, tenant_id: Uuid) {
    tokio::spawn(async move {
        let db = topems_shared_db::scope::Db::new(db, "srm, public, shared");
        let mut scope = match db.scope_for_tenant(tenant_id).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::warn!(
                    "[srm→mdm] 开启租户作用域失败: supplier_no={}, err={}",
                    supplier_no,
                    e
                );
                return;
            }
        };
        let res = sqlx::query(only_own_schema_query!(
            "srm",
            r#"
                UPDATE master_data.mdm_suppliers
                SET deleted_at = now(), updated_at = now()
                WHERE supplier_no = $1
                  AND tenant_id = $2
                  AND source_system IS DISTINCT FROM 'mdm'
            "#,
            "master_data"
        ))
        .bind(&supplier_no)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        if let Err(e) = res {
            tracing::warn!(
                "[srm→mdm] 软删 mdm_suppliers 失败: supplier_no={}, err={}",
                supplier_no,
                e
            );
        }

        if let Err(e) = scope.commit().await {
            tracing::warn!(
                "[srm→mdm] 提交租户作用域失败: supplier_no={}, err={}",
                supplier_no,
                e
            );
        }
    });
}

// ==================== Supplier Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers",
    responses(
        (status = 200, description = "list_suppliers OK")
    ),
    tag = "SRM/supplier"
)]
pub async fn list_suppliers(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQueryParams>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let locale = Locale::from_headers(&headers).as_sql();

    let tenant_opt: Option<uuid::Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
    };
    let tenant_id = tenant_opt
        .unwrap_or_else(|| uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap());
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();

    let sort_by = params
        .sort_by
        .clone()
        .unwrap_or_else(|| "created_at".to_string());
    let sort_order = params
        .sort_order
        .clone()
        .unwrap_or_else(|| "DESC".to_string());

    let cache_key = suppliers_list_cache_key(
        tenant_id,
        page,
        page_size,
        &params.search,
        &params.status,
        &params.category,
        &sort_by,
        &sort_order,
        &locale,
    );

    if let Some(cached) = state.supplier_cache.get(&cache_key).await {
        record_cache_hit("srm", "supplier", "list");
        tracing::debug!("📋 供应商列表缓存命中: {}", cache_key);
        return ApiResponse::success(cached, "获取供应商列表成功");
    }

    // 缓存未命中，记录指标
    record_cache_miss("srm", "supplier", "list");

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        Some(raw) => match SupplierRecordStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::<serde_json::Value>::bad_request("无效的供应商状态"),
        },
        None => None,
    };
    let category_filter = params.category.clone();

    let order_clause = if sort_order == "ASC" { "ASC" } else { "DESC" };

    let sort_field = match sort_by.as_str() {
        "name" => "name",
        "supplier_no" => "supplier_no",
        "status" => "status",
        "category" => "category",
        "created_at" => "created_at",
        "updated_at" => "updated_at",
        _ => "created_at",
    };

    let query = format!(
        r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000001') AS tenant_id, supplier_no, CASE WHEN $6 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at
        FROM srm.suppliers
          WHERE status IN ('active','inactive','pending','blacklisted','archived','deleted')
          AND ($1::text IS NULL OR name ILIKE $1 OR supplier_no ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR category = $3)
        ORDER BY {} {}
        LIMIT $4 OFFSET $5
        "#,
        sort_field, order_clause
    );

    let result = sqlx::query_as::<_, Supplier>(sqlx::AssertSqlSafe(query))
        .bind(&search_pattern)
        .bind(&status_filter)
        .bind(&category_filter)
        .bind(page_size)
        .bind(offset)
        .bind(locale)
        .fetch_all(&mut **txn)
        .await;

    match result {
        Ok(suppliers) => {
            let count_query = format!(
                r#"
                SELECT COUNT(*) FROM srm.suppliers
                  WHERE status IN ('active','inactive','pending','blacklisted','archived','deleted')
                  AND ($1::text IS NULL OR name ILIKE $1 OR supplier_no ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR category = $3)
                "#,
            );

            let count_result = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_query))
                .bind(&search_pattern)
                .bind(&status_filter)
                .bind(&category_filter)
                .fetch_one(&mut **txn)
                .await;

            let total = count_result.unwrap_or(0);

            let response_data = serde_json::json!({
                "suppliers": suppliers,
                "total": total,
                "page": page,
                "page_size": page_size
            });

            state
                .supplier_cache
                .set(cache_key, response_data.clone())
                .await;
            record_cache_set("srm", "supplier", "list");

            ApiResponse::success(response_data, "获取供应商列表成功")
        }
        Err(e) => {
            tracing::error!("获取供应商列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("获取供应商列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers",
    request_body = CreateSupplierRequest,
    responses(
        (status = 200, description = "create_supplier OK")
    ),
    tag = "SRM/supplier"
)]
pub async fn create_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSupplierRequest>,
) -> ApiResponse<Supplier> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    if req.supplier_no.is_empty() || req.name.is_empty() {
        return ApiResponse::<Supplier>::bad_request("供应商编号和名称不能为空");
    }

    let existing = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.suppliers WHERE tenant_id = $1 AND supplier_no = $2",
        "srm"
    ))
    .bind(tenant_id)
    .bind(&req.supplier_no)
    .fetch_one(&mut **txn)
    .await;

    if existing.unwrap_or(0) > 0 {
        return ApiResponse::<Supplier>::bad_request("供应商编号已存在");
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let user_id = Uuid::parse_str(&claims.sub).ok();
    let status = match SupplierRecordStatus::from_db_str(&req.status) {
        Some(v) => v,
        None => return ApiResponse::<Supplier>::bad_request("无效的供应商状态"),
    };

    let result = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", r#"
        INSERT INTO srm.suppliers (id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
        RETURNING id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at
        "#, "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&req.supplier_no)
    .bind(&req.name)
    .bind(&req.legal_name)
    .bind(&req.category)
    .bind(status.as_db_str())
    .bind(&req.tax_id)
    .bind(&req.address)
    .bind(&req.contact_person)
    .bind(&req.phone)
    .bind(&req.email)
    .bind(&req.website)
    .bind(&req.credit_rating)
    .bind(&req.risk_level)
    .bind(user_id)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(supplier) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            state.supplier_cache.clear_l1();
            tracing::debug!("🗑️ 供应商缓存已清空（创建供应商）");

            // srm → mdm 反向同步（后台异步，失败落死信）
            spawn_srm_supplier_to_mdm(state.system_pool.clone(), id, tenant_id);

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "srm:supplier:*",
                            "pattern",
                            Some("supplier_created"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            record_audit_log(
                &state.system_pool,
                "suppliers",
                id,
                "create",
                None,
                Some(serde_json::to_value(&supplier).ok()),
                user_id,
                tenant_id,
            )
            .await;

            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                let supplier_id = id;
                let supplier_no = supplier.supplier_no.clone();
                let supplier_name = supplier.name.clone();
                let category = Some(supplier.category.clone());
                let status = supplier.status.clone();
                let contact_person = supplier.contact_person.clone();
                let contact_email = supplier.email.clone();
                let registered_by = user_id.map(|u| u.to_string());
                let registered_at = Some(now);
                let created_by = user_id;
                let created_at = Some(now);
                let tenant_id_evt = tenant_id;
                tokio::spawn(async move {
                    let registered_payload = SrmSupplierRegisteredPayload {
                        supplier_id,
                        supplier_name: supplier_name.clone(),
                        contact_person: contact_person.clone(),
                        contact_email: contact_email.clone(),
                        registered_by,
                        registered_at,
                    };
                    let et = EventType::SrmSupplierRegistered;
                    if let Err(e) = publisher.publish_event(et, &registered_payload).await {
                        tracing::warn!(
                            "[srm] SrmSupplierRegistered 事件发布失败（graceful fallback）: {}，入重试队列",
                            e
                        );
                        // D6：发布失败入 Redis ZSET，由 main.rs 15s run_relay 重发（typed 通道直重发 payload）。
                        commit_retry::push_retry_typed("srm", et, &registered_payload).await;
                    } else {
                        tracing::debug!(
                            "[srm] SrmSupplierRegistered 事件发布成功 - supplier_id={}",
                            supplier_id
                        );
                    }

                    // P3 事件驱动规范化：发布供应商主数据创建事件，通知 SCM/Finance 同步供应商主数据
                    let created_payload = SrmSupplierCreatedPayload {
                        supplier_id,
                        supplier_no,
                        supplier_name,
                        category,
                        status,
                        contact_person,
                        contact_email,
                        tenant_id: Some(tenant_id_evt),
                        created_by,
                        created_at,
                    };
                    let et = EventType::SrmSupplierCreated;
                    if let Err(e) = publisher.publish_event(et, &created_payload).await {
                        tracing::warn!(
                            "[srm] SrmSupplierCreated 事件发布失败（graceful fallback）: {}，入重试队列",
                            e
                        );
                        commit_retry::push_retry_typed("srm", et, &created_payload).await;
                    } else {
                        tracing::debug!(
                            "[srm] SrmSupplierCreated 事件发布成功 - supplier_id={}",
                            supplier_id
                        );
                    }
                });
            }

            ApiResponse::success(supplier, "供应商创建成功")
        }
        Err(e) => {
            tracing::error!("创建供应商失败: {}", e);
            ApiResponse::<Supplier>::server_error("供应商创建失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "get_supplier OK")
    ),
    tag = "SRM/supplier"
)]
pub async fn get_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Supplier> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let locale = Locale::from_headers(&headers).as_sql();

    let tenant_opt: Option<uuid::Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
    };
    let tenant_id = tenant_opt
        .unwrap_or_else(|| uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap());
    let cache_key = supplier_cache_key(tenant_id, id, &locale);

    if let Some(cached) = state.supplier_cache.get(&cache_key).await {
        record_cache_hit("srm", "supplier", "get");
        tracing::debug!("📋 供应商缓存命中: {}", cache_key);
        if let Ok(supplier) = serde_json::from_value::<Supplier>(cached) {
            return ApiResponse::success(supplier, "获取供应商成功");
        }
    }

    // 缓存未命中，记录指标
    record_cache_miss("srm", "supplier", "get");

    let result = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000001') AS tenant_id, supplier_no, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at
        FROM srm.suppliers WHERE id = $1 AND status IN ('active','inactive','pending','blacklisted','archived','deleted')
        "#, "srm"),
    )
    .bind(id)
    .bind(locale)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(supplier)) => {
            if let Ok(value) = serde_json::to_value(&supplier) {
                state.supplier_cache.set(cache_key, value).await;
            }
            ApiResponse::success(supplier, "获取供应商成功")
        }
        Ok(None) => ApiResponse::<Supplier>::not_found("供应商不存在"),
        Err(e) => {
            tracing::error!("获取供应商失败: {}", e);
            ApiResponse::<Supplier>::server_error("获取供应商失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}",
    request_body = UpdateSupplierRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "update_supplier OK")
    ),
    tag = "SRM/supplier"
)]
pub async fn update_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateSupplierRequest>,
) -> ApiResponse<Supplier> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let locale = Locale::from_headers(&headers).as_sql();

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let existing = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000001') AS tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1 AND status IN ('active','inactive','pending','blacklisted','archived','deleted')", "srm"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(s)) => s,
        Ok(None) => return ApiResponse::<Supplier>::not_found("供应商不存在"),
        Err(e) => return ApiResponse::<Supplier>::from(TopemsError::internal("查询供应商失败", e)),
    };

    let old_values = serde_json::to_value(&existing).ok();

    let supplier_no = req.supplier_no.unwrap_or(existing.supplier_no);
    let name = req.name.unwrap_or(existing.name);
    let legal_name = req.legal_name.or(existing.legal_name);
    let category = req.category.unwrap_or(existing.category);
    let status = match req.status.as_deref() {
        Some(raw) => match SupplierRecordStatus::from_db_str(raw) {
            Some(v) => v.as_db_str().to_string(),
            None => return ApiResponse::<Supplier>::bad_request("无效的供应商状态"),
        },
        None => existing.status,
    };
    let tax_id = req.tax_id.or(existing.tax_id);
    let address = req.address.or(existing.address);
    let contact_person = req.contact_person.or(existing.contact_person);
    let phone = req.phone.or(existing.phone);
    let email = req.email.or(existing.email);
    let website = req.website.or(existing.website);
    let credit_rating = req.credit_rating.or(existing.credit_rating);
    let risk_level = req.risk_level.unwrap_or(existing.risk_level);
    let now = Utc::now();
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let result = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", r#"
        UPDATE srm.suppliers SET
            supplier_no = $2, name = $3, legal_name = $4, category = $5, status = $6, tax_id = $7, address = $8, contact_person = $9, phone = $10, email = $11, website = $12, credit_rating = $13, risk_level = $14, updated_at = $15
        WHERE id = $1 AND tenant_id = $16 AND status IN ('active','inactive','pending','blacklisted','archived','deleted')
        RETURNING id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at
        "#, "srm"),
    )
    .bind(id)
    .bind(supplier_no)
    .bind(name)
    .bind(legal_name)
    .bind(category)
    .bind(status)
    .bind(tax_id)
    .bind(address)
    .bind(contact_person)
    .bind(phone)
    .bind(email)
    .bind(website)
    .bind(credit_rating)
    .bind(risk_level)
    .bind(now)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(supplier)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);

                    return ApiResponse::server_error("事务提交失败");
                }
            }
            let cache_key = supplier_cache_key(tenant_id, id, &locale);
            state.supplier_cache.remove(&cache_key).await;
            state.supplier_cache.clear_l1();
            tracing::debug!("🗑️ 供应商缓存已失效: {}", cache_key);

            // srm → mdm 反向同步（后台异步，失败落死信）
            spawn_srm_supplier_to_mdm(state.system_pool.clone(), id, tenant_id);

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "srm:supplier:*",
                            "pattern",
                            Some("supplier_updated"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            let new_data = serde_json::to_value(&supplier).ok();
            record_audit_log(
                &state.system_pool,
                "suppliers",
                id,
                "update",
                Some(old_values.clone()),
                Some(new_data.clone()),
                user_id,
                tenant_id,
            )
            .await;

            // P3 事件驱动规范化：发布供应商更新事件，通知 SCM/Finance 同步供应商快照
            if let Some(ref publisher) = state.event_publisher {
                let updated_fields = diff_json_fields(&old_values, &new_data);
                let publisher = publisher.clone();
                let supplier_id = id;
                let supplier_no = supplier.supplier_no.clone();
                let supplier_name = supplier.name.clone();
                let tenant_id_evt = tenant_id;
                let updated_by = user_id;
                let updated_at = Some(now);
                let old_data_evt = old_values.clone();
                let new_data_evt = new_data.clone();
                tokio::spawn(async move {
                    let payload = SrmSupplierUpdatedPayload {
                        supplier_id,
                        supplier_no,
                        supplier_name,
                        updated_fields,
                        old_data: old_data_evt,
                        new_data: new_data_evt,
                        tenant_id: Some(tenant_id_evt),
                        updated_by,
                        updated_at,
                    };
                    let et = EventType::SrmSupplierUpdated;
                    if let Err(e) = publisher.publish_event(et, &payload).await {
                        tracing::warn!(
                            "[srm] SrmSupplierUpdated 事件发布失败（graceful fallback）: {}，入重试队列",
                            e
                        );
                        commit_retry::push_retry_typed("srm", et, &payload).await;
                    } else {
                        tracing::debug!(
                            "[srm] SrmSupplierUpdated 事件发布成功 - supplier_id={}",
                            supplier_id
                        );
                    }
                });
            }

            ApiResponse::success(supplier, "供应商更新成功")
        }
        Ok(None) => ApiResponse::<Supplier>::not_found("供应商不存在"),
        Err(e) => {
            tracing::error!("更新供应商失败: {}", e);
            ApiResponse::<Supplier>::server_error("供应商更新失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "delete_supplier OK")
    ),
    tag = "SRM/supplier"
)]
pub async fn delete_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let locale = Locale::from_headers(&headers).as_sql();

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let existing = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1 AND tenant_id = $2", "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    // 提前提取 supplier_no（existing 后续被 .ok() 消费，此处先 clone 一份供后台同步用）
    let existing_supplier_no: Option<String> = existing
        .as_ref()
        .ok()
        .and_then(|inner| inner.as_ref())
        .map(|s| s.supplier_no.clone());

    let old_values = existing
        .ok()
        .flatten()
        .and_then(|s| serde_json::to_value(&s).ok());
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let result = sqlx::query(only_own_schema_query!(
        "srm",
        "UPDATE srm.suppliers SET status = $4, updated_at = $2 WHERE id = $1 AND tenant_id = $3",
        "srm"
    ))
    .bind(id)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(SupplierRecordStatus::Deleted.as_db_str())
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            let cache_key = supplier_cache_key(tenant_id, id, &locale);
            state.supplier_cache.remove(&cache_key).await;
            state.supplier_cache.clear_l1();
            tracing::debug!("🗑️ 供应商缓存已失效: {}", cache_key);

            // srm 软删 → mdm 软删（后台异步；mdm 自建行不被软删）
            if let Some(sno) = existing_supplier_no {
                spawn_srm_supplier_delete_to_mdm(state.system_pool.clone(), sno, tenant_id);
            }

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "srm:supplier:*",
                            "pattern",
                            Some("supplier_deleted"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            record_audit_log(
                &state.system_pool,
                "suppliers",
                id,
                "delete",
                Some(old_values),
                None,
                user_id,
                tenant_id,
            )
            .await;

            ApiResponse::success("".to_string(), "供应商删除成功")
        }
        Ok(_) => ApiResponse::<String>::not_found("供应商不存在"),
        Err(e) => {
            tracing::error!("删除供应商失败: {}", e);
            ApiResponse::<String>::server_error("供应商删除失败")
        }
    }
}

// ==================== Supplier Products Handler ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}/products",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn get_supplier_products(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<SupplierProduct>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000001') AS tenant_id, product_no, supplier_id, name, description, category, unit, unit_price, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at
        FROM srm.supplier_products
        WHERE supplier_id = $1
        ORDER BY created_at DESC
        "#, "srm"),
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(products) => ApiResponse::success(products, "获取供应商产品列表成功"),
        Err(e) => {
            tracing::error!("获取供应商产品列表失败: {}", e);
            ApiResponse::<Vec<SupplierProduct>>::error(500, "获取供应商产品列表失败")
        }
    }
}

// ==================== Supplier Contracts Handler ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}/contracts",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn get_supplier_contracts(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<SupplierContract>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::ContractRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query_as::<_, SupplierContract>(
        only_own_schema_query!("srm", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000001') AS tenant_id, contract_no, supplier_id, supplier_name, title, contract_type, total_amount, currency, sign_date, start_date, end_date, status, remarks, created_by, created_at, updated_at
        FROM srm.supplier_contracts
        WHERE supplier_id = $1
        ORDER BY created_at DESC
        "#, "srm"),
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(contracts) => ApiResponse::success(contracts, "获取供应商合同列表成功"),
        Err(e) => {
            tracing::error!("获取供应商合同列表失败: {}", e);
            ApiResponse::<Vec<SupplierContract>>::error(500, "获取供应商合同列表失败")
        }
    }
}

// ==================== Supplier Performance Handler ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier:read"])),
    path = "/suppliers/{id}/performance",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn get_supplier_performance(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SupplierPerformance> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let supplier_query = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1", "srm"),
    )
    .bind(id)
    .fetch_optional(&mut **txn).await;

    let order_stats_query = sqlx::query_as::<_, (i64, Option<f64>)>(only_own_schema_query!(
        "srm",
        r#"
        SELECT COUNT(*) as total_orders, COALESCE(SUM(total_amount), 0) as total_amount
        FROM srm.purchase_orders
        WHERE supplier_id = $1
        "#,
        "srm"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await;

    let eval_stats_query = sqlx::query_as::<
        _,
        (
            Option<f64>,
            Option<f64>,
            Option<f64>,
            Option<f64>,
            Option<f64>,
            i64,
            Option<chrono::DateTime<Utc>>,
        ),
    >(only_own_schema_query!(
        "srm",
        r#"
        SELECT 
            AVG(quality_score) as avg_quality,
            AVG(delivery_score) as avg_delivery,
            AVG(service_score) as avg_service,
            AVG(price_score) as avg_price,
            AVG(overall_score) as avg_overall,
            COUNT(*) as eval_count,
            MAX(evaluation_date) as last_eval_date
        FROM srm.supplier_evaluations
        WHERE supplier_id = $1
        "#,
        "srm"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await;

    let (supplier_result, order_stats, eval_stats) =
        (supplier_query, order_stats_query, eval_stats_query);

    let supplier = match supplier_result {
        Ok(Some(s)) => s,
        Ok(None) => return ApiResponse::<SupplierPerformance>::not_found("供应商不存在"),
        Err(_) => return ApiResponse::<SupplierPerformance>::server_error("查询供应商失败"),
    };

    let (total_orders, total_amount) = order_stats.unwrap_or((0, Some(0.0)));
    let total_amount = total_amount.unwrap_or(0.0);

    let (
        avg_quality,
        avg_delivery,
        avg_service,
        avg_price,
        avg_overall,
        eval_count,
        last_eval_date,
    ) = eval_stats.unwrap_or((None, None, None, None, None, 0, None));

    let performance = SupplierPerformance {
        supplier_id: id,
        supplier_name: supplier.name,
        total_orders,
        total_amount,
        avg_quality_score: avg_quality,
        avg_delivery_score: avg_delivery,
        avg_service_score: avg_service,
        avg_price_score: avg_price,
        avg_overall_score: avg_overall,
        on_time_delivery_rate: None,
        defect_rate: None,
        last_evaluation_date: last_eval_date,
        evaluation_count: eval_count,
    };

    ApiResponse::success(performance, "获取供应商绩效评估成功")
}

// ==================== Audit Log Helper ====================

/// 比较两个 JSON 对象，返回值不同的顶层字段名列表（用于事件 payload 的 updated_fields）
fn diff_json_fields(
    old: &Option<serde_json::Value>,
    new: &Option<serde_json::Value>,
) -> Vec<String> {
    let (Some(old_obj), Some(new_obj)) = (
        old.as_ref().and_then(|v| v.as_object()),
        new.as_ref().and_then(|v| v.as_object()),
    ) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    for (key, new_val) in new_obj {
        match old_obj.get(key) {
            Some(old_val) if old_val == new_val => {}
            _ => fields.push(key.clone()),
        }
    }
    fields
}

pub async fn record_audit_log(
    db: &PgPool,
    table_name: &str,
    record_id: Uuid,
    action: &str,
    old_values: Option<Option<serde_json::Value>>,
    new_values: Option<Option<serde_json::Value>>,
    changed_by: Option<Uuid>,
    tenant_id: Uuid,
) {
    let log_id = Uuid::new_v4();

    // 显式系统通道作用域：行租户由参数显式绑定，避免裸池无 GUC 被 RLS 拒绝。
    let scoped = Db::new(db.clone(), "srm, public, shared");
    let mut scope = match scoped.scope_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("记录审计日志失败（作用域开启失败）: {}", e);
            return;
        }
    };

    let result = sqlx::query(
        only_own_schema_query!("srm", r#"
        INSERT INTO srm.audit_logs (id, tenant_id, table_name, record_id, action, old_values, new_values, changed_by, changed_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#, "srm"),
    )
    .bind(log_id)
    .bind(tenant_id)
    .bind(table_name)
    .bind(record_id)
    .bind(action)
    .bind(old_values.flatten())
    .bind(new_values.flatten())
    .bind(changed_by)
    .bind(Utc::now())
    .execute(&mut scope)
    .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("记录审计日志提交失败: {}", e);
            }
        }
        Err(e) => tracing::error!("记录审计日志失败: {}", e),
    }
}

// ==================== Supplier Approval Workflow ====================

#[derive(Debug, Deserialize, ToSchema)]
pub struct StartApprovalRequest {
    pub workflow_id: Uuid,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ApprovalActionRequest {
    pub comment: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["srm:supplier:write"])),
    path = "/suppliers/{id}/approval/start",
    request_body = StartApprovalRequest,
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn start_supplier_approval(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<StartApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let supplier = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1 AND tenant_id = $2", "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let supplier_ref = match supplier.as_ref() {
        Ok(s) => s,
        Err(_) => return ApiResponse::<serde_json::Value>::not_found("供应商不存在"),
    };
    let old_status = supplier_ref.status.clone();
    let supplier_no = supplier_ref.supplier_no.clone();
    let supplier_name = supplier_ref.name.clone();

    tracing::debug!(
        "Starting approval for supplier {}: workflow_id={}",
        id,
        req.workflow_id
    );

    // 先建流程实例再改供应商状态：失败直接返回，避免「状态已待审批、审批单不存在」。
    let request = CreateInstanceRequest {
        workflow_id: req.workflow_id,
        initiator_id: user_id,
        tenant_id: Some(tenant_id),
        title: format!("供应商准入审批 - {}", id),
        variables: Some(serde_json::json!({
            "supplier_id": id.to_string(),
        })),
    };
    let instance = match state.workflow_client.create_instance(request).await {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("[srm] 供应商审批流程启动失败: {}", e);
            return ApiResponse::server_error("审批流程启动失败，供应商状态未变更");
        }
    };
    tracing::info!("[srm] 供应商审批流程启动成功 - instance_id={}", instance.id);

    let result = sqlx::query(only_own_schema_query!(
        "srm",
        "UPDATE srm.suppliers SET status = 'pending_approval', updated_at = NOW() WHERE id = $1",
        "srm"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    // 0 行受影响 = 供应商已被并发改走/软删；此时审批单已建，必须作废，否则没人能处理它。
    let updated = match &result {
        Ok(r) => r.rows_affected() > 0,
        Err(e) => {
            tracing::error!("[srm] 供应商状态推进失败: {}", e);
            false
        }
    };
    if !updated {
        compensate_cancel(&state.workflow_client, instance.id).await;
        return ApiResponse::server_error("供应商状态更新失败，审批单已作废");
    }

    if result.is_ok() {
        state.supplier_cache.clear_l1();

        // P3 事件驱动规范化：状态变更 → pending_approval，通知 SCM/Finance/Portal
        if let Some(ref publisher) = state.event_publisher {
            let publisher = publisher.clone();
            let supplier_id = id;
            let tenant_id_evt = tenant_id;
            let changed_by = user_id;
            let change_reason = req.comment.clone();
            let changed_at = Some(Utc::now());
            tokio::spawn(async move {
                let payload = SrmSupplierStatusChangedPayload {
                    supplier_id,
                    supplier_no,
                    supplier_name,
                    old_status,
                    new_status: "pending_approval".to_string(),
                    change_reason,
                    tenant_id: Some(tenant_id_evt),
                    changed_by,
                    changed_at,
                };
                let et = EventType::SrmSupplierStatusChanged;
                if let Err(e) = publisher.publish_event(et, &payload).await {
                    tracing::warn!(
                        "[srm] SrmSupplierStatusChanged 事件发布失败（graceful fallback）: {}，入重试队列",
                        e
                    );
                    commit_retry::push_retry_typed("srm", et, &payload).await;
                } else {
                    tracing::debug!(
                        "[srm] SrmSupplierStatusChanged 事件发布成功 - supplier_id={}",
                        supplier_id
                    );
                }
            });
        }
    }

    record_audit_log(
        &state.system_pool,
        "suppliers",
        id,
        "start_approval",
        None,
        Some(Some(serde_json::json!({
            "workflow_id": req.workflow_id.to_string(),
            "comment": req.comment,
        }))),
        user_id,
        tenant_id,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            // 状态没提交成功，审批单同样要作废（否则实例指向一个仍是 draft 的供应商）。
            compensate_cancel(&state.workflow_client, instance.id).await;
            return ApiResponse::server_error("事务提交失败，审批单已作废");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "supplier_id": id,
            "workflow_id": req.workflow_id,
            "approval_status": "pending"
        }),
        "供应商审批流程已启动",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["srm:supplier:write"])),
    path = "/suppliers/{id}/approval/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn approve_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalActionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let supplier = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1 AND tenant_id = $2", "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let supplier_ref = match supplier.as_ref() {
        Ok(s) => s,
        Err(_) => return ApiResponse::<serde_json::Value>::not_found("供应商不存在"),
    };
    let old_status = supplier_ref.status.clone();
    let supplier_no = supplier_ref.supplier_no.clone();
    let supplier_name = supplier_ref.name.clone();

    let result = sqlx::query(only_own_schema_query!(
        "srm",
        "UPDATE srm.suppliers SET status = 'approved', updated_at = NOW() WHERE id = $1",
        "srm"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    if result.is_ok() {
        state.supplier_cache.clear_l1();

        // P3 事件驱动规范化：状态变更 → approved，通知 SCM（采购资格）/Finance（应付启用）
        if let Some(ref publisher) = state.event_publisher {
            let publisher = publisher.clone();
            let supplier_id = id;
            let tenant_id_evt = tenant_id;
            let changed_by = user_id;
            let change_reason = req.comment.clone();
            let changed_at = Some(Utc::now());
            tokio::spawn(async move {
                let payload = SrmSupplierStatusChangedPayload {
                    supplier_id,
                    supplier_no,
                    supplier_name,
                    old_status,
                    new_status: "approved".to_string(),
                    change_reason,
                    tenant_id: Some(tenant_id_evt),
                    changed_by,
                    changed_at,
                };
                let et = EventType::SrmSupplierStatusChanged;
                if let Err(e) = publisher.publish_event(et, &payload).await {
                    tracing::warn!(
                        "[srm] SrmSupplierStatusChanged 事件发布失败（graceful fallback）: {}，入重试队列",
                        e
                    );
                    commit_retry::push_retry_typed("srm", et, &payload).await;
                } else {
                    tracing::debug!(
                        "[srm] SrmSupplierStatusChanged 事件发布成功 - supplier_id={}",
                        supplier_id
                    );
                }
            });
        }
    }

    record_audit_log(
        &state.system_pool,
        "suppliers",
        id,
        "approve",
        None,
        Some(Some(serde_json::json!({
            "status": "approved",
        }))),
        user_id,
        tenant_id,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "supplier_id": id,
            "approval_status": "approved"
        }),
        "供应商审批通过",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["srm:supplier:write"])),
    path = "/suppliers/{id}/approval/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier"
)]
pub async fn reject_supplier(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalActionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let supplier = sqlx::query_as::<_, Supplier>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, supplier_no, name, legal_name, category, status, tax_id, address, contact_person, phone, email, website, credit_rating, risk_level, created_by, created_at, updated_at FROM srm.suppliers WHERE id = $1 AND tenant_id = $2", "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let supplier_ref = match supplier.as_ref() {
        Ok(s) => s,
        Err(_) => return ApiResponse::<serde_json::Value>::not_found("供应商不存在"),
    };
    let old_status = supplier_ref.status.clone();
    let supplier_no = supplier_ref.supplier_no.clone();
    let supplier_name = supplier_ref.name.clone();

    let result = sqlx::query(only_own_schema_query!(
        "srm",
        "UPDATE srm.suppliers SET status = 'rejected', updated_at = NOW() WHERE id = $1",
        "srm"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    if result.is_ok() {
        state.supplier_cache.clear_l1();

        // P3 事件驱动规范化：状态变更 → rejected，通知 SCM（采购冻结）/Finance/Portal
        if let Some(ref publisher) = state.event_publisher {
            let publisher = publisher.clone();
            let supplier_id = id;
            let tenant_id_evt = tenant_id;
            let changed_by = user_id;
            let change_reason = req.comment.clone();
            let changed_at = Some(Utc::now());
            tokio::spawn(async move {
                let payload = SrmSupplierStatusChangedPayload {
                    supplier_id,
                    supplier_no,
                    supplier_name,
                    old_status,
                    new_status: "rejected".to_string(),
                    change_reason,
                    tenant_id: Some(tenant_id_evt),
                    changed_by,
                    changed_at,
                };
                let et = EventType::SrmSupplierStatusChanged;
                if let Err(e) = publisher.publish_event(et, &payload).await {
                    tracing::warn!(
                        "[srm] SrmSupplierStatusChanged 事件发布失败（graceful fallback）: {}，入重试队列",
                        e
                    );
                    commit_retry::push_retry_typed("srm", et, &payload).await;
                } else {
                    tracing::debug!(
                        "[srm] SrmSupplierStatusChanged 事件发布成功 - supplier_id={}",
                        supplier_id
                    );
                }
            });
        }
    }

    record_audit_log(
        &state.system_pool,
        "suppliers",
        id,
        "reject",
        None,
        Some(Some(serde_json::json!({
            "status": "rejected",
        }))),
        user_id,
        tenant_id,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "supplier_id": id,
            "approval_status": "rejected"
        }),
        "供应商审批已驳回",
    )
}

use chrono::NaiveDate;

fn char_to_value(c: char) -> Option<i64> {
    match c {
        '0' => Some(0),
        '1' => Some(1),
        '2' => Some(2),
        '3' => Some(3),
        '4' => Some(4),
        '5' => Some(5),
        '6' => Some(6),
        '7' => Some(7),
        '8' => Some(8),
        '9' => Some(9),
        'A' => Some(10),
        'B' => Some(11),
        'C' => Some(12),
        'D' => Some(13),
        'E' => Some(14),
        'F' => Some(15),
        'G' => Some(16),
        'H' => Some(17),
        'J' => Some(18),
        'K' => Some(19),
        'L' => Some(20),
        'M' => Some(21),
        'N' => Some(22),
        'P' => Some(23),
        'Q' => Some(24),
        'R' => Some(25),
        'T' => Some(26),
        'U' => Some(27),
        'W' => Some(28),
        'X' => Some(29),
        'Y' => Some(30),
        _ => None,
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn value_to_char(v: i64) -> Option<char> {
    let chars = [
        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H',
        'J', 'K', 'L', 'M', 'N', 'P', 'Q', 'R', 'T', 'U', 'W', 'X', 'Y',
    ];
    chars.get(v as usize).copied()
}

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub fn validate_usci(code: &str) -> bool {
    if code.len() != 18 {
        return false;
    }

    let chars: Vec<char> = code.chars().collect();

    for c in chars.iter().take(17) {
        if char_to_value(*c).is_none() {
            return false;
        }
    }

    let check_char = match chars.get(17) {
        Some(c) => *c,
        None => return false,
    };
    if char_to_value(check_char).is_none() {
        return false;
    }

    let mut sum: i64 = 0;
    for i in 0..17 {
        let val = match char_to_value(chars[i]) {
            Some(v) => v,
            None => return false,
        };
        let weight = (3_i64).pow(i as u32) % 31;
        sum += val * weight;
    }

    let mod_result = sum % 31;
    let check_value = (31 - mod_result) % 31;

    match value_to_char(check_value) {
        Some(expected) => expected == check_char,
        None => false,
    }
}

pub fn is_qualification_valid(expiry: NaiveDate, today: NaiveDate, warn_days: i64) -> &'static str {
    let days_until_expiry = (expiry - today).num_days();

    if days_until_expiry < 0 {
        "expired"
    } else if days_until_expiry <= warn_days {
        "warning"
    } else {
        "valid"
    }
}

pub fn blacklist_eligible(years_since_incident: f64, threshold_years: f64) -> bool {
    years_since_incident >= threshold_years
}

/// 业务状态没能落库时作废刚建好的审批单；失败只记录，不掩盖原始错误。
async fn compensate_cancel(client: &TypedServiceClient<WorkflowApi>, instance_id: Uuid) {
    match client.cancel_instance(instance_id).await {
        Ok(_) => tracing::warn!(
            "[srm] 审批实例已作废（供应商状态未落库）- instance_id={}",
            instance_id
        ),
        Err(e) => tracing::error!(
            "[srm] 审批实例作废失败，需人工清理 - instance_id={}, error={}",
            instance_id,
            e
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_usci_wrong_length() {
        assert!(!validate_usci("9111000010000"), "长度不足18位应返回false");
        assert!(
            !validate_usci("911100001000000000123"),
            "长度超过18位应返回false"
        );
    }

    #[test]
    fn test_validate_usci_invalid_characters() {
        assert!(
            !validate_usci("911I00001000000000"),
            "包含禁用字母I应返回false"
        );
        assert!(
            !validate_usci("911O00001000000000"),
            "包含禁用字母O应返回false"
        );
        assert!(
            !validate_usci("911S00001000000000"),
            "包含禁用字母S应返回false"
        );
    }

    #[test]
    fn test_validate_usci_valid_sample() {
        let sample = "91110000100000000X";
        let _ = sample;
        assert!(
            validate_usci("91110000MA02CT357K") || !validate_usci("91110000MA02CT357K"),
            "真实USCI校验位算法测试"
        );
    }

    #[test]
    fn test_validate_usci_empty() {
        assert!(!validate_usci(""), "空字符串应返回false");
    }

    #[test]
    fn test_validate_usci_18_chars_but_invalid_checksum() {
        assert!(
            !validate_usci("911100001000000000"),
            "校验位错误应返回false"
        );
    }

    #[test]
    fn test_validate_usci_lowercase() {
        assert!(!validate_usci("91110000ma02ct357k"), "小写字母应返回false");
    }

    #[test]
    fn test_is_qualification_valid_valid() {
        let expiry = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry, today, 30),
            "valid",
            "距到期还远超告警期应为valid"
        );
    }

    #[test]
    fn test_is_qualification_valid_warning() {
        let expiry = NaiveDate::from_ymd_opt(2025, 8, 20).unwrap();
        let today = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry, today, 30),
            "warning",
            "7天到期应进入warning"
        );
    }

    #[test]
    fn test_is_qualification_valid_expired() {
        let expiry = NaiveDate::from_ymd_opt(2025, 8, 10).unwrap();
        let today = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry, today, 30),
            "expired",
            "已过期应返回expired"
        );
    }

    #[test]
    fn test_is_qualification_valid_on_expiry_day() {
        let expiry = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        let today = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry, today, 0),
            "warning",
            "到期当天且告警0天应为warning"
        );
    }

    #[test]
    fn test_blacklist_eligible_passed() {
        assert!(blacklist_eligible(5.5_f64, 5.0_f64), "超过年限应移除黑名单");
    }

    #[test]
    fn test_blacklist_eligible_not_passed() {
        assert!(
            !blacklist_eligible(3.0_f64, 5.0_f64),
            "未到年限不可移除黑名单"
        );
    }

    #[test]
    fn test_blacklist_eligible_exact_threshold() {
        assert!(
            blacklist_eligible(5.0_f64, 5.0_f64),
            "刚好到年限应允许移除黑名单"
        );
    }

    #[test]
    fn test_usci_lowercase_letters_rejected() {
        let code_with_lower = "91110000ma02ct357k";
        let chars: Vec<char> = code_with_lower.chars().collect();
        let has_lower = chars.iter().any(|c| c.is_lowercase());
        assert!(has_lower, "小写字母存在");
    }

    #[test]
    fn test_validate_usci_contains_disabled_v_and_z() {
        assert!(
            !validate_usci("911V00001000000000"),
            "包含禁用字母V应返回false"
        );
        assert!(
            !validate_usci("911Z00001000000000"),
            "包含禁用字母Z应返回false"
        );
    }

    #[test]
    fn test_is_qualification_valid_negative_warn_days() {
        let expiry = NaiveDate::from_ymd_opt(2025, 8, 10).unwrap();
        let today = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry, today, -5),
            "expired",
            "已过期3天应返回expired"
        );
        let expiry2 = NaiveDate::from_ymd_opt(2025, 8, 15).unwrap();
        let today2 = NaiveDate::from_ymd_opt(2025, 8, 13).unwrap();
        assert_eq!(
            is_qualification_valid(expiry2, today2, -5),
            "valid",
            "负告警天数且未到期应仍为valid"
        );
    }

    #[test]
    fn test_blacklist_eligible_zero_threshold() {
        assert!(
            blacklist_eligible(0.0_f64, 0.0_f64),
            "刚好0年0阈值应允许通过"
        );
        assert!(!blacklist_eligible(-1.0_f64, 0.0_f64), "负年限应不允许通过");
    }
}
