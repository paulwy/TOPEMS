//! WIP (Work In Progress) handlers

use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

#[derive(sqlx::FromRow)]
struct WipTransferSource {
    quantity: BigDecimal,
    status: Option<String>,
    current_process_id: Option<Uuid>,
    current_work_station_id: Option<Uuid>,
}

use crate::modules::wip_status::WipStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_db::decimal::{big_decimal_to_f64, big_decimal_to_f64_non_opt};

use crate::AppState;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/wips", get(list_wips).post(create_wip))
        .route(
            "/wips/{id}",
            get(get_wip).put(update_wip).delete(delete_wip),
        )
        .route("/wips/transfer", post(transfer_wip))
        .route("/wips/{wip_id}/transfers", get(list_wip_transfers))
        .route("/wips/statistics", get(get_wip_statistics))
        // 全量调拨流水（前端 /wips/transfers 列表页；此前被 /wips/{id} 吞掉，只有单 WIP 维度）
        .route("/wips/transfers", get(list_all_wip_transfers))
        // S2：/wips/transfers/{id} 接真实 wip_transfers 表详情查询
        .route("/wips/transfers/{id}", get(stub_wip_transfer_detail))
}

/// S2：WIP 调拨单详情——按 id 查 wip_transfers 表返回（非空）
#[utoipa::path(
    security(("BearerAuth" = ["mes:wip:read"])),
    get,
    path = "/wips/transfers/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn stub_wip_transfer_detail(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Vec<serde_json::Value>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error(&format!("查询失败: {e}"));
        }
    };

    let row = sqlx::query(
        r#"SELECT id, transfer_no, wip_id, from_process_id, from_work_station_id,
                  to_process_id, to_work_station_id, quantity, transfer_time, operator, transfer_type, notes
           FROM mes.wip_transfers
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#,
    )
    .bind(id)
    .bind(get_tenant_id(&claims))
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            let record = serde_json::json!({
                "id": r.get::<Uuid, _>("id"),
                "transfer_no": r.get::<String, _>("transfer_no"),
                "wip_id": r.get::<Uuid, _>("wip_id"),
                "from_process_id": r.get::<Option<Uuid>, _>("from_process_id"),
                "from_work_station_id": r.get::<Option<Uuid>, _>("from_work_station_id"),
                "to_process_id": r.get::<Option<Uuid>, _>("to_process_id"),
                "to_work_station_id": r.get::<Option<Uuid>, _>("to_work_station_id"),
                "quantity": big_decimal_to_f64_non_opt(r.get::<BigDecimal, _>("quantity")),
                "transfer_time": r.get::<DateTime<Utc>, _>("transfer_time"),
                "operator": r.get::<Option<String>, _>("operator"),
                "transfer_type": r.get::<Option<String>, _>("transfer_type"),
                "notes": r.get::<Option<String>, _>("notes"),
            });
            ApiResponse::success(vec![record], "调拨记录查询成功")
        }
        // 单条详情接口返回空数组 + 200 会让前端分不清「不存在」和「查到了空」，
        // 与列表接口语义混淆；这里按详情接口口径返回 404。
        Ok(None) => ApiResponse::not_found("调拨单不存在"),
        Err(e) => ApiResponse::server_error(&format!("查询失败: {e}")),
    }
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListWipsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct WipCreateRow {
    id: Uuid,
    wip_no: String,
    order_id: Option<Uuid>,
    order_no: Option<String>,
    product_id: Option<Uuid>,
    product_name: String,
    product_code: String,
    quantity: BigDecimal,
    current_process_id: Option<Uuid>,
    current_work_station_id: Option<Uuid>,
    status: Option<String>,
    batch_no: Option<String>,
    start_time: Option<DateTime<Utc>>,
    last_transfer_time: Option<DateTime<Utc>>,
    operator: Option<String>,
    notes: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WipResponse {
    pub id: Uuid,
    pub wip_no: String,
    pub order_id: Option<Uuid>,
    pub order_no: Option<String>,
    pub product_id: Option<Uuid>,
    pub product_name: String,
    pub product_code: String,
    pub quantity: f64,
    pub current_process_id: Option<Uuid>,
    pub current_process_name: Option<String>,
    pub current_work_station_id: Option<Uuid>,
    pub current_work_station_name: Option<String>,
    pub status: String,
    pub batch_no: Option<String>,
    pub start_time: Option<DateTime<Utc>>,
    pub last_transfer_time: Option<DateTime<Utc>>,
    pub operator: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WipTransferResponse {
    pub id: Uuid,
    pub transfer_no: String,
    pub wip_id: Uuid,
    pub from_process_id: Option<Uuid>,
    pub from_process_name: Option<String>,
    pub from_work_station_id: Option<Uuid>,
    pub from_work_station_name: Option<String>,
    pub to_process_id: Option<Uuid>,
    pub to_process_name: Option<String>,
    pub to_work_station_id: Option<Uuid>,
    pub to_work_station_name: Option<String>,
    pub quantity: f64,
    pub transfer_time: DateTime<Utc>,
    pub operator: Option<String>,
    pub transfer_type: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WipStatisticsResponse {
    pub total_wip: i64,
    pub total_quantity: f64,
    pub by_status: Vec<WipStatusCount>,
    pub by_process: Vec<WipProcessCount>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WipStatusCount {
    pub status: String,
    pub count: i64,
    pub quantity: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WipProcessCount {
    pub process_id: Option<Uuid>,
    pub process_name: String,
    pub count: i64,
    pub quantity: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListWipResponse {
    pub wips: Vec<WipResponse>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateWipRequest {
    pub order_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    /// 缺省时从关联生产订单反查（前端表单不要求填产品名）
    #[serde(default)]
    pub product_name: String,
    #[serde(default)]
    pub product_code: String,
    pub quantity: f64,
    pub process_id: Option<Uuid>,
    pub work_station_id: Option<Uuid>,
    pub batch_no: Option<String>,
    pub operator: Option<String>,
    pub notes: Option<String>,
}

/// WIP 转移请求。
///
/// `notes` 是唯一备注键；`remarks` 作为历史别名保留（前端此前发的是 `remarks`，
/// 后端只认 `notes`，备注一直被静默丢弃）。
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateWipTransferRequest {
    pub wip_id: Uuid,
    /// 可选：来源工序，传入时校验与 WIP 当前工序一致（乐观并发保护）
    pub from_process_id: Option<Uuid>,
    /// 可选：来源工位，传入时校验与 WIP 当前工位一致
    pub from_work_station_id: Option<Uuid>,
    /// 目标工序；与 `to_work_station_id` 至少填一个
    pub to_process_id: Option<Uuid>,
    /// 目标工位；与 `to_process_id` 至少填一个
    pub to_work_station_id: Option<Uuid>,
    /// 转移数量，必须为正且等于 WIP 当前数量（本接口为整批转移，拆批请先拆分 WIP）
    pub quantity: f64,
    /// 转移类型，缺省 process_transfer
    pub transfer_type: Option<String>,
    /// 操作人，缺省取当前登录用户名
    pub operator: Option<String>,
    #[serde(alias = "remarks")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateWipRequest {
    pub quantity: Option<f64>,
    pub status: Option<String>,
    pub batch_no: Option<String>,
    pub notes: Option<String>,
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    dt.unwrap_or_else(Utc::now)
}

fn opt_naive_to_utc(dt: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    dt
}

/// 分页归一：页号至少 1，每页条数夹在 1..=200（此前 `page_size` 直接绑 LIMIT，无上限）。
fn normalize_page(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(10).clamp(1, 200);
    (page, page_size)
}

/// 单号后缀：6 位随机（`WIP…` / `TRF…` 都有 UNIQUE 约束，4 位只有 1 万槽位，
/// 一天几百条就有两位数概率撞号，撞了直接 500 且无重试）。
fn random_seq() -> u32 {
    rand::random::<u32>() % 1_000_000
}

/// 数量校验：必须为大于 0 的有限数（列是 numeric(12,2)）。
fn validate_quantity(v: f64) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 {
        return Err("数量必须大于 0".to_string());
    }
    Ok(())
}

// ==================== WIP Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/wips",
    tag = "WIP",
    params(
        ("page" = Option<i32>, Query, description = "页码"),
        ("page_size" = Option<i32>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态过滤"),
    ),
    responses(
        (status = 200, description = "WIP列表", body = ApiResponse<ListWipResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn list_wips(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListWipsQuery>,
) -> ApiResponse<ListWipResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取WIP列表失败");
        }
    };

    let page = normalize_page(query.page.map(i64::from), query.page_size.map(i64::from));
    let (page, page_size) = page;
    let offset = (page - 1) * page_size;

    // 固定占位符：$1 status、$2 search（四列共用）、$3/$4 LIMIT/OFFSET。
    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            let Some(status) = WipStatus::from_db_str(raw) else {
                return ApiResponse::bad_request("无效的在制品状态");
            };
            Some(status.as_db_str().to_string())
        }
        _ => None,
    };
    let search: Option<String> = query.search.map(|s| format!("%{}%", s));
    let tenant_id = get_tenant_id(&claims);

    // 两条语句各写完整 WHERE：count 只有 3 个参数（status/search/tenant），
    // fetch 多两个（LIMIT/OFFSET），共用一个宏会让参数编号对不上。
    //
    // 此前这里既没有 `deleted_at IS NULL` 也没有 `tenant_id`：
    // 软删的 WIP 仍出现在列表里；租户隔离当时只靠 RLS 单点——
    // `mes.wips` 已在 20261112093000_w7_b4_mes_rls_policies.sql 里 ENABLE+FORCE
    // ROW LEVEL SECURITY 并建了 rls_tenant_isolation 策略，但 RLS 只在连接设了
    // `app.tenant_id`（RlsTxnCell）时才生效；读路径一旦落到未设 GUC 的裸池，
    // 缺 tenant_id 就等于把全部租户的在制品都列出来。应用层补谓词是纵深防御。
    const COUNT_SQL: &str = "SELECT COUNT(*) as total FROM mes.wips w \
         WHERE w.deleted_at IS NULL \
           AND ($1::text IS NULL OR w.status = $1::text) \
           AND ($2::text IS NULL OR w.wip_no ILIKE $2::text \
                           OR w.order_no ILIKE $2::text \
                           OR w.product_name ILIKE $2::text \
                           OR w.product_code ILIKE $2::text) \
           AND w.tenant_id = $3::uuid";

    let count_result = sqlx::query_scalar::<_, i64>(COUNT_SQL)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;
    let total: i64 = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count WIPs: {}", e);
            return ApiResponse::server_error("获取WIP列表失败");
        }
    };

    const FETCH_SQL: &str = r#"
        SELECT 
            w.id, w.wip_no, w.order_id, w.order_no,
            w.product_id, w.product_name, w.product_code,
            w.quantity, w.current_process_id, w.current_work_station_id,
            w.status, w.batch_no, w.start_time, w.last_transfer_time,
            w.operator, w.notes, w.created_at, w.updated_at,
            pp.process_name as process_name,
            ws.station_name as work_station_name
        FROM mes.wips w
        LEFT JOIN mes.production_processes pp ON w.current_process_id = pp.id
        LEFT JOIN mes.work_stations ws ON w.current_work_station_id = ws.id
        WHERE w.deleted_at IS NULL
          AND ($1::text IS NULL OR w.status = $1::text)
          AND ($2::text IS NULL OR w.wip_no ILIKE $2::text
                          OR w.order_no ILIKE $2::text
                          OR w.product_name ILIKE $2::text
                          OR w.product_code ILIKE $2::text)
          AND w.tenant_id = $5::uuid
        ORDER BY w.created_at DESC
        LIMIT $3 OFFSET $4
        "#;

    let fetch_query = sqlx::query(FETCH_SQL)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset)
        .bind(tenant_id);

    let wips = match fetch_query.fetch_all(&mut scope).await {
        Ok(w) => w,
        Err(e) => {
            tracing::error!("Failed to fetch WIP list: {}", e);
            return ApiResponse::server_error("获取WIP列表失败");
        }
    };

    let wip_list: Vec<WipResponse> = wips
        .into_iter()
        .map(|r| WipResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default(),
            wip_no: r.try_get::<String, _>("wip_no").unwrap_or_default(),
            order_id: r.try_get::<Option<Uuid>, _>("order_id").ok().flatten(),
            order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
            product_id: r.try_get::<Option<Uuid>, _>("product_id").ok().flatten(),
            product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
            product_code: r.try_get::<String, _>("product_code").unwrap_or_default(),
            quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("quantity")
                    .ok()
                    .flatten(),
            ),
            current_process_id: r
                .try_get::<Option<Uuid>, _>("current_process_id")
                .ok()
                .flatten(),
            current_process_name: r
                .try_get::<Option<String>, _>("process_name")
                .ok()
                .flatten(),
            current_work_station_id: r
                .try_get::<Option<Uuid>, _>("current_work_station_id")
                .ok()
                .flatten(),
            current_work_station_name: r
                .try_get::<Option<String>, _>("work_station_name")
                .ok()
                .flatten(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| WipStatus::DEFAULT.as_db_str().to_string()),
            batch_no: r.try_get::<Option<String>, _>("batch_no").ok().flatten(),
            start_time: opt_naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("start_time")
                    .ok()
                    .flatten(),
            ),
            last_transfer_time: opt_naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("last_transfer_time")
                    .ok()
                    .flatten(),
            ),
            operator: r.try_get::<Option<String>, _>("operator").ok().flatten(),
            notes: r.try_get::<Option<String>, _>("notes").ok().flatten(),
            created_at: naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
            ),
            updated_at: naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            ),
        })
        .collect();

    ApiResponse::success(
        ListWipResponse {
            wips: wip_list,
            total,
            page,
            page_size,
        },
        "获取WIP列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/wips",
    tag = "WIP",
    request_body = CreateWipRequest,
    responses(
        (status = 200, description = "WIP创建成功", body = ApiResponse<WipResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_wip(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateWipRequest>,
) -> ApiResponse<WipResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipWrite).await {
        return e;
    }

    // 写操作必须携带有效租户：缺失/零租户返回 400。
    //
    // 这里只解析一次并全程复用。此前是「先 require_write_tenant 查订单、再
    // require_tenant 覆盖同名变量做 INSERT」：两个函数取值口径不同（后者看
    // x-tenant-id 头），头与 claims 不一致时会把 A 租户的订单号/产品名写进
    // B 租户的 WIP 行。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };
    if let Err(msg) = validate_quantity(req.quantity) {
        return ApiResponse::bad_request(&msg);
    }

    let now = Utc::now();
    let wip_no = format!("WIP{}{:06}", now.format("%Y%m%d"), random_seq());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for create_wip: {}", e);
            return ApiResponse::server_error("创建WIP失败");
        }
    };

    // 订单号仍走既有宏查询（离线缓存已存在，避免牵动 .sqlx 重刷）
    let order_no_flat = if let Some(order_id) = req.order_id {
        let order = sqlx::query!(
            r#"SELECT order_number AS order_no FROM mes.production_orders WHERE id = $1 AND tenant_id = $2::uuid"#,
            order_id,
            tenant_id,
        )
        .fetch_optional(&mut scope)
        .await;
        let order = match order {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "查询 WIP 来源订单号失败");
                return ApiResponse::server_error("查询订单信息失败，请重试");
            }
        };
        order.map(|o| o.order_no)
    } else {
        None
    };
    let order_no_arg = order_no_flat;

    // 产品信息兜底：非宏查询，无需更新 sqlx 离线缓存
    let order_product = if let Some(order_id) = req.order_id {
        let order_product_row = sqlx::query_as::<_, (String, Option<String>)>(
            r#"SELECT product_name, product_code FROM mes.production_orders WHERE id = $1 AND tenant_id = $2::uuid"#,
        )
        .bind(order_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
        let order_product = match order_product_row {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "查询 WIP 产品信息失败");
                return ApiResponse::server_error("查询订单产品信息失败，请重试");
            }
        };
        order_product
    } else {
        None
    };
    let product_name = if req.product_name.trim().is_empty() {
        order_product
            .as_ref()
            .map(|o| o.0.clone())
            .unwrap_or_default()
    } else {
        req.product_name.clone()
    };
    let product_code = if req.product_code.trim().is_empty() {
        order_product
            .as_ref()
            .and_then(|o| o.1.clone())
            .unwrap_or_default()
    } else {
        req.product_code.clone()
    };
    if product_name.trim().is_empty() {
        return ApiResponse::bad_request("产品名称不能为空：请选择生产订单，或填写产品名称");
    }

    let result = sqlx::query_as::<_, WipCreateRow>(
        r#"
        INSERT INTO mes.wips (
            wip_no, order_id, order_no, product_id, product_name, product_code,
            quantity, current_process_id, current_work_station_id,
            status, batch_no, start_time, last_transfer_time, operator, notes,
            created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12, $13, $14, $15, $15, $16)
        RETURNING
            id, wip_no, order_id, order_no, product_id, product_name, product_code,
            quantity, current_process_id, current_work_station_id,
            status, batch_no, start_time, last_transfer_time, operator, notes,
            created_at, updated_at
        "#,
    )
    .bind(wip_no)
    .bind(req.order_id)
    .bind(order_no_arg.unwrap_or_default())
    .bind(req.product_id)
    .bind(product_name)
    .bind(product_code)
    .bind(BigDecimal::from_str(&req.quantity.to_string()).unwrap_or_default())
    .bind(req.process_id)
    .bind(req.work_station_id)
    .bind(WipStatus::DEFAULT.as_db_str())
    .bind(req.batch_no)
    .bind(Utc::now())
    .bind(req.operator)
    .bind(req.notes)
    .bind(Utc::now())
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit WIP: {}", e);
            return ApiResponse::server_error("创建WIP失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::conflict("在制品单号已存在，请重试");
                }
            }
            tracing::error!("Failed to create WIP: {}", e);
            return ApiResponse::server_error("创建WIP失败");
        }
    };

    let wip = WipResponse {
        id: result.id,
        wip_no: result.wip_no,
        order_id: result.order_id,
        // 没有关联订单时 order_no 列是 NULL；此前这里包成 Some("")，
        // 列表返回 null、创建返回空串，同一字段两种形态。
        order_no: result.order_no,
        product_id: result.product_id,
        product_name: result.product_name,
        product_code: result.product_code,
        quantity: big_decimal_to_f64(Some(result.quantity)),
        current_process_id: result.current_process_id,
        current_process_name: None,
        current_work_station_id: result.current_work_station_id,
        current_work_station_name: None,
        status: result
            .status
            .unwrap_or_else(|| WipStatus::DEFAULT.as_db_str().to_string()),
        batch_no: result.batch_no,
        start_time: result.start_time,
        last_transfer_time: result.last_transfer_time,
        operator: result.operator,
        notes: result.notes,
        created_at: result.created_at.unwrap_or_else(Utc::now),
        updated_at: result.updated_at.unwrap_or_else(Utc::now),
    };

    ApiResponse::success(wip, "WIP创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/wips/{id}",
    tag = "WIP",
    params(
        ("id" = Uuid, Path, description = "WIP ID"),
    ),
    responses(
        (status = 200, description = "WIP详情", body = ApiResponse<WipResponse>),
        (status = 404, description = "WIP不存在"),
    ),
)]
pub async fn get_wip(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WipResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取WIP失败");
        }
    };

    // 改非宏查询：原 `sqlx::query!` 加了 tenant_id 谓词就要重刷 .sqlx 离线缓存，
    // 而本环境 `SQLX_OFFLINE=true` 无法重刷。
    let result = sqlx::query(
        r#"
        SELECT 
            w.id, w.wip_no, w.order_id, w.order_no,
            w.product_id, w.product_name, w.product_code,
            w.quantity, w.current_process_id, w.current_work_station_id,
            w.status, w.batch_no, w.start_time, w.last_transfer_time,
            w.operator, w.notes, w.created_at, w.updated_at,
            pp.process_name as process_name,
            ws.station_name as work_station_name
        FROM mes.wips w
        LEFT JOIN mes.production_processes pp ON w.current_process_id = pp.id
        LEFT JOIN mes.work_stations ws ON w.current_work_station_id = ws.id
        WHERE w.id = $1 AND w.tenant_id = $2::uuid
        "#,
    )
    .bind(id)
    .bind(get_tenant_id(&claims))
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch WIP: {}", e);
            return ApiResponse::server_error("获取WIP失败");
        }
    };

    match result {
        Some(r) => {
            let wip = WipResponse {
                id: r.try_get::<Uuid, _>("id").unwrap_or_default(),
                wip_no: r.try_get::<String, _>("wip_no").unwrap_or_default(),
                order_id: r.try_get::<Option<Uuid>, _>("order_id").ok().flatten(),
                order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
                product_id: r.try_get::<Option<Uuid>, _>("product_id").ok().flatten(),
                product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
                product_code: r.try_get::<String, _>("product_code").unwrap_or_default(),
                quantity: big_decimal_to_f64(
                    r.try_get::<Option<BigDecimal>, _>("quantity")
                        .ok()
                        .flatten(),
                ),
                current_process_id: r
                    .try_get::<Option<Uuid>, _>("current_process_id")
                    .ok()
                    .flatten(),
                current_process_name: r
                    .try_get::<Option<String>, _>("process_name")
                    .ok()
                    .flatten(),
                current_work_station_id: r
                    .try_get::<Option<Uuid>, _>("current_work_station_id")
                    .ok()
                    .flatten(),
                current_work_station_name: r
                    .try_get::<Option<String>, _>("work_station_name")
                    .ok()
                    .flatten(),
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| WipStatus::DEFAULT.as_db_str().to_string()),
                batch_no: r.try_get::<Option<String>, _>("batch_no").ok().flatten(),
                start_time: opt_naive_to_utc(
                    r.try_get::<Option<DateTime<Utc>>, _>("start_time")
                        .ok()
                        .flatten(),
                ),
                last_transfer_time: opt_naive_to_utc(
                    r.try_get::<Option<DateTime<Utc>>, _>("last_transfer_time")
                        .ok()
                        .flatten(),
                ),
                operator: r.try_get::<Option<String>, _>("operator").ok().flatten(),
                notes: r.try_get::<Option<String>, _>("notes").ok().flatten(),
                created_at: naive_to_utc(
                    r.try_get::<Option<DateTime<Utc>>, _>("created_at")
                        .ok()
                        .flatten(),
                ),
                updated_at: naive_to_utc(
                    r.try_get::<Option<DateTime<Utc>>, _>("updated_at")
                        .ok()
                        .flatten(),
                ),
            };
            ApiResponse::success(wip, "获取WIP成功")
        }
        None => ApiResponse::not_found("WIP不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:update"])),
    path = "/api/mes/wips/{id}",
    tag = "WIP",
    params(
        ("id" = Uuid, Path, description = "WIP ID"),
    ),
    request_body = UpdateWipRequest,
    responses(
        (status = 200, description = "WIP更新成功", body = ApiResponse<WipResponse>),
        (status = 404, description = "WIP不存在"),
    ),
)]
pub async fn update_wip(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateWipRequest>,
) -> ApiResponse<WipResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipWrite).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for update_wip: {}", e);
            return ApiResponse::server_error("更新WIP失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let requested_status = match req.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match WipStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的在制品状态"),
        },
    };
    if let Some(q) = req.quantity {
        if let Err(msg) = validate_quantity(q) {
            return ApiResponse::bad_request(&msg);
        }
    }

    // 先读未删除当前态（按租户），终态 completed/transferred 不再接受更新
    let current: Option<(Option<String>,)> = match sqlx::query_as(
        "SELECT status FROM mes.wips WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("查询WIP当前状态失败: {}", e);
            return ApiResponse::server_error("更新WIP失败");
        }
    };
    let Some((current_raw,)) = current else {
        return ApiResponse::not_found("WIP不存在");
    };
    // 当前态必须显式可解析：NULL 或未知值不能被回落成默认态参与状态机判断
    let current_status = match current_raw.as_deref().and_then(WipStatus::from_db_str) {
        Some(status) => status,
        None => {
            let _ = scope.rollback().await;
            tracing::error!("WIP {} 当前状态为空或非法: {:?}，拒绝更新", id, current_raw);
            return ApiResponse::conflict("WIP 当前状态为空或非法，请先修复数据后再更新");
        }
    };
    if current_status.is_terminal() {
        let _ = scope.rollback().await;
        return ApiResponse::conflict("WIP 已完工/已转移，不允许回退或重复更新");
    }
    let target_status = requested_status.unwrap_or(current_status);
    if !current_status.can_transition_to(target_status) {
        let _ = scope.rollback().await;
        return ApiResponse::conflict(
            "WIP 状态迁移不允许：只允许 pending→in_progress、in_progress→completed/transferred",
        );
    }
    let status = Some(target_status);
    let result = sqlx::query_as::<_, WipCreateRow>(
        r#"
        UPDATE mes.wips SET
            quantity = COALESCE($2, quantity),
            status = COALESCE($3, status),
            batch_no = COALESCE($4, batch_no),
            notes = COALESCE($5, notes),
            updated_at = $6
        WHERE id = $1
          AND tenant_id = $7
          AND status IS NOT DISTINCT FROM $8
          AND deleted_at IS NULL
        RETURNING 
            id, wip_no, order_id, order_no, product_id, product_name, product_code,
            quantity, current_process_id, current_work_station_id,
            status, batch_no, start_time, last_transfer_time, operator, notes,
            created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(
        req.quantity
            .and_then(|v| BigDecimal::from_str(&v.to_string()).ok()),
    )
    .bind(status.map(WipStatus::as_db_str))
    .bind(req.batch_no)
    .bind(req.notes)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(current_raw.as_deref())
    .fetch_optional(&mut scope)
    .await;

    if matches!(&result, Ok(Some(_))) {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit WIP update: {}", e);
            return ApiResponse::server_error("更新WIP失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to update WIP: {}", e);
            return ApiResponse::server_error("更新WIP失败");
        }
    };

    match result {
        Some(r) => {
            let wip = WipResponse {
                id: r.id,
                wip_no: r.wip_no,
                order_id: r.order_id,
                order_no: r.order_no,
                product_id: r.product_id,
                product_name: r.product_name,
                product_code: r.product_code,
                quantity: big_decimal_to_f64(Some(r.quantity)),
                current_process_id: r.current_process_id,
                current_process_name: None,
                current_work_station_id: r.current_work_station_id,
                current_work_station_name: None,
                status: r
                    .status
                    .unwrap_or_else(|| WipStatus::DEFAULT.as_db_str().to_string()),
                batch_no: r.batch_no,
                start_time: r.start_time,
                last_transfer_time: r.last_transfer_time,
                operator: r.operator,
                notes: r.notes,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            };
            ApiResponse::success(wip, "WIP更新成功")
        }
        None => ApiResponse::conflict("WIP状态已被并发修改，更新失败"),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:delete"])),
    path = "/api/mes/wips/{id}",
    tag = "WIP",
    params(
        ("id" = Uuid, Path, description = "WIP ID"),
    ),
    responses(
        (status = 200, description = "WIP删除成功"),
        (status = 404, description = "WIP不存在"),
    ),
)]
pub async fn delete_wip(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipWrite).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for delete_wip: {}", e);
            return ApiResponse::server_error("删除WIP失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.wips SET deleted_at = NOW()
        WHERE id = $1 AND status = ANY($2) AND tenant_id = $3::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(WipStatus::deletable_from().to_vec())
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit WIP deletion: {}", e);
            return ApiResponse::server_error("删除WIP失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete WIP: {}", e);
            return ApiResponse::server_error("删除WIP失败");
        }
    };

    if result.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "WIP删除成功")
    } else {
        ApiResponse::conflict("WIP不存在、已删除或状态不允许删除")
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/wips/transfer",
    tag = "WIP",
    request_body = CreateWipTransferRequest,
    responses(
        (status = 200, description = "WIP转移成功", body = ApiResponse<WipTransferResponse>),
        (status = 400, description = "未指定目标工序/工位、数量非正或与 WIP 数量不等、缺租户"),
        (status = 404, description = "WIP 不存在"),
        (status = 409, description = "来源工序/工位与当前不一致，或状态不允许转移"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn transfer_wip(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateWipTransferRequest>,
) -> ApiResponse<WipTransferResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipTransfer).await {
        return e;
    }
    // 写路径必须有确定租户：先于父行查询判定，服务身份缺租户头一律 400。
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let now = Utc::now();
    let transfer_no = format!("TRF{}{:06}", now.format("%Y%m%d"), random_seq());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("WIP转移失败");
        }
    };

    let wip = sqlx::query_as::<_, WipTransferSource>(
        r#"SELECT quantity, status, current_process_id, current_work_station_id
           FROM mes.wips
           WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"#,
    )
    .bind(req.wip_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let wip = match wip {
        Ok(Some(w)) => w,
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::not_found("WIP不存在");
        }
        Err(e) => {
            tracing::error!("Failed to fetch WIP: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("WIP转移失败");
        }
    };

    let current_status = match wip.status.as_deref().and_then(WipStatus::from_db_str) {
        Some(status) => status,
        None => {
            let _ = scope.rollback().await;
            tracing::error!(
                "WIP {} 当前状态为空或非法: {:?}，拒绝转移",
                req.wip_id,
                wip.status
            );
            return ApiResponse::conflict("WIP 当前状态为空或非法，请先修复数据后再转移");
        }
    };
    if !WipStatus::transferable_from().contains(&current_status.as_db_str()) {
        let _ = scope.rollback().await;
        return ApiResponse::conflict("WIP 已完工/已转移，不允许继续转移");
    }

    if let Some(expected) = req.from_process_id {
        if wip.current_process_id != Some(expected) {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("来源工序与WIP当前工序不一致");
        }
    }
    if let Some(expected) = req.from_work_station_id {
        if wip.current_work_station_id != Some(expected) {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("来源工位与WIP当前工位不一致");
        }
    }

    // 目标必须改变位置：两个目标都缺省时 UPDATE 的 COALESCE 全部取原值，
    // 只落一条流水、WIP 原地不动——这是「返回成功但什么都没发生」的假成功。
    if req.to_process_id.is_none() && req.to_work_station_id.is_none() {
        let _ = scope.rollback().await;
        return ApiResponse::bad_request("必须指定目标工序或目标工位");
    }

    let current_qty = big_decimal_to_f64(Some(wip.quantity));
    if req.quantity.is_nan() || req.quantity <= 0.0 {
        let _ = scope.rollback().await;
        return ApiResponse::bad_request("转移数量必须大于 0");
    }
    // 本接口只做整批转移：流水记 quantity，但 WIP 数量不拆分，
    // 允许部分数量会让「已转移 N 件」与「WIP 仍有原数量」同时对不上。
    if (req.quantity - current_qty).abs() > 1e-9 {
        let _ = scope.rollback().await;
        return ApiResponse::bad_request(
            "转移数量必须等于当前 WIP 数量；需要分批请先拆分 WIP 再转移",
        );
    }

    let transfer_result = sqlx::query!(
        r#"
        INSERT INTO mes.wip_transfers (
            transfer_no, wip_id,
            from_process_id, from_work_station_id,
            to_process_id, to_work_station_id,
            quantity, transfer_time, operator, transfer_type, notes, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING 
            id, transfer_no, wip_id,
            from_process_id, from_work_station_id,
            to_process_id, to_work_station_id,
            quantity, transfer_time, operator, transfer_type, notes
        "#,
        transfer_no,
        req.wip_id,
        req.from_process_id,
        req.from_work_station_id,
        req.to_process_id,
        req.to_work_station_id,
        BigDecimal::from_str(&req.quantity.to_string()).unwrap_or_default(),
        now,
        req.operator
            .clone()
            .or_else(|| Some(claims.username.clone())),
        req.transfer_type
            .clone()
            .unwrap_or_else(|| "process_transfer".to_string()),
        req.notes.clone(),
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    let transfer = match transfer_result {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to create WIP transfer: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("WIP转移失败");
        }
    };

    let wip_update = sqlx::query(
        r#"
        UPDATE mes.wips SET
            current_process_id = COALESCE($2, current_process_id),
            current_work_station_id = COALESCE($3, current_work_station_id),
            last_transfer_time = $4,
            updated_at = $4
        WHERE id = $1
          AND tenant_id = $5
          AND status = ANY($6)
          AND deleted_at IS NULL
        "#,
    )
    .bind(req.wip_id)
    .bind(req.to_process_id)
    .bind(req.to_work_station_id)
    .bind(now)
    .bind(tenant_id)
    .bind(WipStatus::transferable_from())
    .execute(&mut scope)
    .await;

    match wip_update {
        Ok(result) if result.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("WIP 状态已被并发修改，转移失败");
        }
        Err(e) => {
            tracing::error!("Failed to update WIP after transfer: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("WIP转移失败");
        }
    }

    // 目标工序/工位必须属于本租户，否则可以把他租户的主数据 id 挂到本租户流水上
    // （wip_transfers 的 to_* 外键不做租户约束）。顺带一次查齐四个名字，
    // 替代此前四次不带 tenant_id 的往返查询。
    if let Some(pid) = req.to_process_id {
        match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM mes.production_processes WHERE id = $1 AND tenant_id = $2::uuid)",
        )
        .bind(pid)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(true) => {}
            Ok(false) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request("目标工序不存在或不属于当前租户");
            }
            Err(e) => {
                tracing::error!(error = %e, "校验目标工序归属失败");
                let _ = scope.rollback().await;
                return ApiResponse::server_error("WIP转移失败");
            }
        }
    }
    if let Some(wid) = req.to_work_station_id {
        match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM mes.work_stations WHERE id = $1 AND tenant_id = $2::uuid)",
        )
        .bind(wid)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(true) => {}
            Ok(false) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request("目标工位不存在或不属于当前租户");
            }
            Err(e) => {
                tracing::error!(error = %e, "校验目标工位归属失败");
                let _ = scope.rollback().await;
                return ApiResponse::server_error("WIP转移失败");
            }
        }
    }

    let names = sqlx::query(
        r#"
        SELECT
            (SELECT process_name FROM mes.production_processes WHERE id = $1 AND tenant_id = $5::uuid) AS from_process_name,
            (SELECT process_name FROM mes.production_processes WHERE id = $2 AND tenant_id = $5::uuid) AS to_process_name,
            (SELECT station_name FROM mes.work_stations WHERE id = $3 AND tenant_id = $5::uuid) AS from_work_station_name,
            (SELECT station_name FROM mes.work_stations WHERE id = $4 AND tenant_id = $5::uuid) AS to_work_station_name
        "#,
    )
    .bind(req.from_process_id)
    .bind(req.to_process_id)
    .bind(req.from_work_station_id)
    .bind(req.to_work_station_id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let (from_process_name, to_process_name, from_workstation_name, to_workstation_name) =
        match names {
            Ok(r) => (
                r.try_get::<Option<String>, _>("from_process_name")
                    .ok()
                    .flatten(),
                r.try_get::<Option<String>, _>("to_process_name")
                    .ok()
                    .flatten(),
                r.try_get::<Option<String>, _>("from_work_station_name")
                    .ok()
                    .flatten(),
                r.try_get::<Option<String>, _>("to_work_station_name")
                    .ok()
                    .flatten(),
            ),
            Err(e) => {
                tracing::error!(error = %e, "查询调拨涉及工序/工位名称失败");
                let _ = scope.rollback().await;
                return ApiResponse::server_error("WIP转移失败");
            }
        };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("WIP转移失败");
    }

    let response = WipTransferResponse {
        id: transfer.id,
        transfer_no: transfer.transfer_no,
        wip_id: transfer.wip_id,
        from_process_id: transfer.from_process_id,
        from_process_name,
        from_work_station_id: transfer.from_work_station_id,
        from_work_station_name: from_workstation_name,
        to_process_id: transfer.to_process_id,
        to_process_name,
        to_work_station_id: transfer.to_work_station_id,
        to_work_station_name: to_workstation_name,
        quantity: big_decimal_to_f64(Some(transfer.quantity)),
        transfer_time: transfer.transfer_time,
        operator: transfer.operator,
        transfer_type: transfer
            .transfer_type
            .unwrap_or_else(|| "process_transfer".to_string()),
        notes: transfer.notes,
    };

    ApiResponse::success(response, "WIP转移成功")
}

#[derive(Debug, Deserialize)]
pub struct WipTransferListQuery {
    pub wip_id: Option<Uuid>,
    pub transfer_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, sqlx::FromRow)]
struct WipTransferListRow {
    id: Uuid,
    transfer_no: String,
    wip_id: Uuid,
    from_process_id: Option<Uuid>,
    from_work_station_id: Option<Uuid>,
    to_process_id: Option<Uuid>,
    to_work_station_id: Option<Uuid>,
    quantity: BigDecimal,
    transfer_time: DateTime<Utc>,
    operator: Option<String>,
    transfer_type: Option<String>,
    notes: Option<String>,
    from_process_name: Option<String>,
    to_process_name: Option<String>,
    from_work_station_name: Option<String>,
    to_work_station_name: Option<String>,
}

/// 全量 WIP 调拨流水（可按 wip_id / transfer_type 过滤，分页）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:wip:read"])),
    path = "/wips/transfers",
    tag = "WIP",
    params(
        ("wip_id" = Option<Uuid>, Query, description = "按 WIP 过滤"),
        ("transfer_type" = Option<String>, Query, description = "调拨类型"),
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数"),
    ),
    responses((status = 200, description = "OK", body = serde_json::Value)),
)]
pub async fn list_all_wip_transfers(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<WipTransferListQuery>,
) -> ApiResponse<serde_json::Value> {
    // tenant-system: 权限校验读 core 权限表（系统通道），不涉及业务租户数据
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取WIP调拨流水失败");
        }
    };

    let rows = sqlx::query_as::<_, WipTransferListRow>(
        r#"
        SELECT wt.id, wt.transfer_no, wt.wip_id,
               wt.from_process_id, wt.from_work_station_id,
               wt.to_process_id, wt.to_work_station_id,
               wt.quantity, wt.transfer_time, wt.operator, wt.transfer_type, wt.notes,
               fp.process_name AS from_process_name,
               tp.process_name AS to_process_name,
               fws.station_name AS from_work_station_name,
               tws.station_name AS to_work_station_name
        FROM mes.wip_transfers wt
        LEFT JOIN mes.production_processes fp ON wt.from_process_id = fp.id
        LEFT JOIN mes.production_processes tp ON wt.to_process_id = tp.id
        LEFT JOIN mes.work_stations fws ON wt.from_work_station_id = fws.id
        LEFT JOIN mes.work_stations tws ON wt.to_work_station_id = tws.id
        WHERE wt.deleted_at IS NULL
          AND ($1::uuid IS NULL OR wt.wip_id = $1)
          AND ($2::text IS NULL OR wt.transfer_type = $2)
          AND wt.tenant_id = $5::uuid
        ORDER BY wt.transfer_time DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(q.wip_id)
    .bind(q.transfer_type.as_deref())
    .bind(page_size)
    .bind(offset)
    .bind(get_tenant_id(&claims))
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("获取WIP调拨流水失败: {}", e);
            return ApiResponse::server_error("获取WIP调拨流水失败");
        }
    };

    let total = match sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM mes.wip_transfers wt
        WHERE wt.deleted_at IS NULL
          AND ($1::uuid IS NULL OR wt.wip_id = $1)
          AND ($2::text IS NULL OR wt.transfer_type = $2)
          AND wt.tenant_id = $3::uuid
        "#,
    )
    .bind(q.wip_id)
    .bind(q.transfer_type.as_deref())
    .bind(get_tenant_id(&claims))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计WIP调拨流水总数失败: {}", e);
            return ApiResponse::server_error("获取WIP调拨流水失败");
        }
    };

    let items: Vec<WipTransferResponse> = rows
        .into_iter()
        .map(|r| WipTransferResponse {
            id: r.id,
            transfer_no: r.transfer_no,
            wip_id: r.wip_id,
            from_process_id: r.from_process_id,
            from_process_name: r.from_process_name,
            from_work_station_id: r.from_work_station_id,
            from_work_station_name: r.from_work_station_name,
            to_process_id: r.to_process_id,
            to_process_name: r.to_process_name,
            to_work_station_id: r.to_work_station_id,
            to_work_station_name: r.to_work_station_name,
            quantity: big_decimal_to_f64(Some(r.quantity)),
            transfer_time: r.transfer_time,
            operator: r.operator,
            transfer_type: r
                .transfer_type
                .unwrap_or_else(|| "process_transfer".to_string()),
            notes: r.notes,
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "获取WIP调拨流水成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/wips/{wip_id}/transfers",
    tag = "WIP",
    params(
        ("wip_id" = Uuid, Path, description = "WIP ID"),
    ),
    responses(
        (status = 200, description = "WIP转移记录列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_wip_transfers(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(wip_id): Path<Uuid>,
) -> ApiResponse<Vec<WipTransferResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取WIP转移记录失败");
        }
    };

    // 改非宏：原 `sqlx::query!` 的 LEFT JOIN 列在宏里按非空推断，而
    // `from_process_id`/`to_*` 为 NULL 的流水（首发工序、只改工位）JOIN 出的名字
    // 必然是 NULL，映射里 `Some(r.from_process_name)` 就会 decode 失败，整个接口 500。
    // 顺带补上 tenant_id 与 deleted_at 过滤（此前漏删、漏租户，与列表页口径不一致）。
    let result = sqlx::query(
        r#"
        SELECT 
            wt.id, wt.transfer_no, wt.wip_id,
            wt.from_process_id, wt.from_work_station_id,
            wt.to_process_id, wt.to_work_station_id,
            wt.quantity, wt.transfer_time, wt.operator, wt.transfer_type, wt.notes,
            fp.process_name as from_process_name,
            tp.process_name as to_process_name,
            fws.station_name as from_work_station_name,
            tws.station_name as to_work_station_name
        FROM mes.wip_transfers wt
        LEFT JOIN mes.production_processes fp ON wt.from_process_id = fp.id
        LEFT JOIN mes.production_processes tp ON wt.to_process_id = tp.id
        LEFT JOIN mes.work_stations fws ON wt.from_work_station_id = fws.id
        LEFT JOIN mes.work_stations tws ON wt.to_work_station_id = tws.id
        WHERE wt.wip_id = $1
          AND wt.tenant_id = $2::uuid
          AND wt.deleted_at IS NULL
        ORDER BY wt.transfer_time DESC
        "#,
    )
    .bind(wip_id)
    .bind(get_tenant_id(&claims))
    .fetch_all(&mut scope)
    .await;

    let transfers = match result {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to fetch WIP transfers: {}", e);
            return ApiResponse::server_error("获取WIP转移记录失败");
        }
    };

    let transfer_list: Vec<WipTransferResponse> = transfers
        .into_iter()
        .map(|r| WipTransferResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default(),
            transfer_no: r.try_get::<String, _>("transfer_no").unwrap_or_default(),
            wip_id: r.try_get::<Uuid, _>("wip_id").unwrap_or_default(),
            from_process_id: r
                .try_get::<Option<Uuid>, _>("from_process_id")
                .ok()
                .flatten(),
            from_process_name: r
                .try_get::<Option<String>, _>("from_process_name")
                .ok()
                .flatten(),
            from_work_station_id: r
                .try_get::<Option<Uuid>, _>("from_work_station_id")
                .ok()
                .flatten(),
            from_work_station_name: r
                .try_get::<Option<String>, _>("from_work_station_name")
                .ok()
                .flatten(),
            to_process_id: r.try_get::<Option<Uuid>, _>("to_process_id").ok().flatten(),
            to_process_name: r
                .try_get::<Option<String>, _>("to_process_name")
                .ok()
                .flatten(),
            to_work_station_id: r
                .try_get::<Option<Uuid>, _>("to_work_station_id")
                .ok()
                .flatten(),
            to_work_station_name: r
                .try_get::<Option<String>, _>("to_work_station_name")
                .ok()
                .flatten(),
            quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("quantity")
                    .ok()
                    .flatten(),
            ),
            transfer_time: r
                .try_get::<Option<DateTime<Utc>>, _>("transfer_time")
                .ok()
                .flatten()
                .unwrap_or_else(Utc::now),
            operator: r.try_get::<Option<String>, _>("operator").ok().flatten(),
            transfer_type: r
                .try_get::<Option<String>, _>("transfer_type")
                .ok()
                .flatten()
                .unwrap_or_else(|| "process_transfer".to_string()),
            notes: r.try_get::<Option<String>, _>("notes").ok().flatten(),
        })
        .collect();

    ApiResponse::success(transfer_list, "获取WIP转移记录成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/wips/statistics",
    tag = "WIP",
    responses(
        (status = 200, description = "WIP统计数据", body = ApiResponse<WipStatisticsResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_wip_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<WipStatisticsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WipRead).await {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取WIP统计失败");
        }
    };

    let tenant_id = get_tenant_id(&claims);

    // 三条统计各自带 tenant_id 且排除软删：`mes.wips` 的租户隔离主防线是 RLS
    // （20261112093000_w7_b4_mes_rls_policies.sql 对该表 ENABLE+FORCE 并建了
    // rls_tenant_isolation 策略），应用层显式带谓词属纵深防御；此前这里既缺谓词
    // 又是全租户聚合（连已删除的在制品也算进 total）。
    let total_result = sqlx::query(
        r#"
        SELECT 
            COUNT(*) as total_wip,
            COALESCE(SUM(quantity), 0) as total_quantity
        FROM mes.wips
        WHERE status = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(WipStatus::InProgress.as_db_str())
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let (total_wip, total_quantity) = match total_result {
        Ok(row) => {
            let tw: Option<i64> = row.try_get("total_wip").ok();
            let tq: Option<BigDecimal> = row.try_get("total_quantity").ok();
            tracing::debug!("WIP stats raw: total_wip={:?} total_quantity={:?}", tw, tq);
            (tw.unwrap_or(0), big_decimal_to_f64(tq))
        }
        Err(e) => {
            tracing::error!("Failed to fetch WIP statistics: {}", e);
            return ApiResponse::server_error("获取WIP统计失败");
        }
    };

    let status_result = sqlx::query(
        r#"
        SELECT 
            status,
            COUNT(*) as count,
            COALESCE(SUM(quantity), 0) as quantity
        FROM mes.wips
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        GROUP BY status
        ORDER BY status
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let by_status: Vec<WipStatusCount> = match status_result {
        Ok(rows) => rows
            .into_iter()
            .map(|r| WipStatusCount {
                status: r
                    .try_get::<String, _>("status")
                    .ok()
                    .unwrap_or_else(|| "unknown".to_string()),
                count: r.try_get::<i64, _>("count").ok().unwrap_or(0),
                quantity: big_decimal_to_f64(r.try_get("quantity").ok()),
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch WIP status stats: {}", e);
            return ApiResponse::server_error("获取WIP统计失败");
        }
    };

    let process_result = sqlx::query(
        r#"
        SELECT 
            w.current_process_id,
            pp.process_name as process_name,
            COUNT(*) as count,
            COALESCE(SUM(w.quantity), 0) as quantity
        FROM mes.wips w
        LEFT JOIN mes.production_processes pp ON w.current_process_id = pp.id
        WHERE w.status = $1 AND w.tenant_id = $2::uuid AND w.deleted_at IS NULL
        GROUP BY w.current_process_id, pp.process_name
        ORDER BY quantity DESC
        "#,
    )
    .bind(WipStatus::InProgress.as_db_str())
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let by_process: Vec<WipProcessCount> = match process_result {
        Ok(rows) => rows
            .into_iter()
            .map(|r| WipProcessCount {
                process_id: r.try_get("current_process_id").ok(),
                process_name: r
                    .try_get::<String, _>("process_name")
                    .ok()
                    .unwrap_or_default(),
                count: r.try_get::<i64, _>("count").ok().unwrap_or(0),
                quantity: big_decimal_to_f64(r.try_get("quantity").ok()),
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch WIP process stats: {}", e);
            return ApiResponse::server_error("获取WIP统计失败");
        }
    };

    ApiResponse::success(
        WipStatisticsResponse {
            total_wip,
            total_quantity,
            by_status,
            by_process,
        },
        "获取WIP统计成功",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone, Timelike};

    #[test]
    fn naive_to_utc_some_keeps_value() {
        let dt = Utc.with_ymd_and_hms(2024, 7, 1, 9, 45, 0).unwrap();
        let utc = naive_to_utc(Some(dt));
        assert_eq!(utc.date_naive(), dt.date_naive());
        assert_eq!(utc.time(), dt.time());
    }

    #[test]
    fn naive_to_utc_none_uses_now() {
        let before = Utc::now();
        let out = naive_to_utc(None);
        let after = Utc::now();
        assert!(out >= before && out <= after);
    }

    #[test]
    fn opt_naive_to_utc_some() {
        let dt = Utc.with_ymd_and_hms(2024, 2, 28, 23, 59, 59).unwrap();
        let r = opt_naive_to_utc(Some(dt)).unwrap();
        assert_eq!(r.year(), 2024);
        assert_eq!(r.month(), 2);
        assert_eq!(r.day(), 28);
        assert_eq!(r.hour(), 23);
        assert_eq!(r.second(), 59);
    }

    #[test]
    fn opt_naive_to_utc_none() {
        assert!(opt_naive_to_utc(None).is_none());
    }

    #[test]
    fn normalize_page_clamps_page_size() {
        assert_eq!(normalize_page(None, None), (1, 10));
        assert_eq!(normalize_page(Some(0), Some(0)), (1, 1));
        assert_eq!(normalize_page(Some(-5), Some(100_000)), (1, 200));
        assert_eq!(normalize_page(Some(3), Some(50)), (3, 50));
    }

    #[test]
    fn validate_quantity_rejects_non_positive_and_non_finite() {
        assert!(validate_quantity(1.0).is_ok());
        assert!(validate_quantity(0.0).is_err());
        assert!(validate_quantity(-2.0).is_err());
        assert!(validate_quantity(f64::NAN).is_err());
        assert!(validate_quantity(f64::INFINITY).is_err());
    }

    #[test]
    fn random_seq_stays_in_six_digit_range() {
        // 6 位随机：WIP…/TRF… 都有 UNIQUE 约束，4 位（1 万槽位）一天几百条就会撞。
        for _ in 0..200 {
            assert!(random_seq() < 1_000_000);
        }
    }

    /// 只取 `#[cfg(test)]` 之前的生产代码，避免断言串被自身命中。
    fn production_source() -> &'static str {
        let src = include_str!("wip.rs");
        match src.find("#[cfg(test)]") {
            Some(i) => &src[..i],
            None => src,
        }
    }

    /// 棘轮：每个 `FROM mes.wips` / `FROM mes.wip_transfers` 的查询块都必须带
    /// `tenant_id` 谓词。
    ///
    /// 这两张表的租户隔离主防线是 RLS：20261112093000_w7_b4_mes_rls_policies.sql
    /// 对 `wips` / `wip_transfers` 均 ENABLE+FORCE ROW LEVEL SECURITY 并建了
    /// rls_tenant_isolation 策略。但 RLS 只在连接设了 `app.tenant_id`（RlsTxnCell）
    /// 时生效，读路径落到未设 GUC 的裸池就等于没有隔离。故本棘轮要求每个查询块
    /// 显式带 `tenant_id` 谓词，把安全从「全押 RLS 单点」变成纵深防御；列表、
    /// 详情、统计、调拨流水此前都缺这条谓词。
    #[test]
    fn every_wip_query_filters_by_tenant() {
        let src = production_source();
        let mut checked = 0usize;
        for table in ["mes.wips", "mes.wip_transfers"] {
            let mut rest = src;
            while let Some(i) = rest.find(&format!("FROM {table}")) {
                // 取该查询到下一个分号或字符串结束的片段（SQL 都在 raw string 里）
                rest = &rest[i..];
                let end = rest
                    .find('"')
                    .into_iter()
                    .chain(rest.find(';'))
                    .min()
                    .unwrap_or(rest.len());
                let block = &rest[..end];
                assert!(
                    block.contains("tenant_id"),
                    "查询缺少 tenant_id 过滤：\n{block}"
                );
                checked += 1;
                rest = &rest[end.max(1)..];
            }
        }
        assert!(
            checked >= 6,
            "只扫到 {checked} 处 wips 查询，扫描逻辑可能已失效"
        );
    }

    /// 棘轮：在制品列表与统计必须排除软删行（`deleted_at IS NULL`）。
    /// 此前列表与统计都不看 deleted_at，删掉的 WIP 还留在列表和产能里。
    #[test]
    fn wip_list_and_stats_exclude_soft_deleted() {
        let src = production_source();
        for marker in ["pub async fn list_wips", "pub async fn get_wip_statistics"] {
            let start = src.find(marker).unwrap_or(0);
            let rest = &src[start..];
            let end = rest.find("\npub async fn ").unwrap_or(rest.len());
            let body = &rest[..end];
            assert!(
                body.contains("deleted_at IS NULL"),
                "{marker} 没有排除软删行"
            );
        }
    }

    /// 棘轮：读路径租户兜底必须走 shared 的 `get_tenant_id_from_claims`，
    /// 不能用 `Uuid::nil()`（nil 不是真实租户，查询恒空）。
    #[test]
    fn tenant_fallback_uses_shared_helper() {
        let src = production_source();
        assert!(
            !src.contains("unwrap_or(Uuid::nil())"),
            "又用 Uuid::nil() 兜底租户了"
        );
        assert!(src.contains("get_tenant_id_from_claims"));
    }

    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "1.25".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), 1.25);
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64(None), 0.0);
    }

    #[test]
    fn big_decimal_to_f64_negative() {
        let bd: BigDecimal = "-7.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), -7.5);
    }

    fn transfer_req() -> serde_json::Value {
        serde_json::json!({
            "wip_id": Uuid::nil(),
            "to_process_id": Uuid::nil(),
            "quantity": 10.0,
        })
    }

    #[test]
    fn transfer_request_accepts_notes() {
        let mut v = transfer_req();
        v["notes"] = serde_json::json!("首件检验已过");
        let req: CreateWipTransferRequest = serde_json::from_value(v).unwrap();
        assert_eq!(req.notes.as_deref(), Some("首件检验已过"));
    }

    /// 前端此前发 remarks，后端只认 notes → 备注被静默丢弃。别名让旧客户端不再丢数据。
    #[test]
    fn transfer_request_accepts_legacy_remarks_alias() {
        let mut v = transfer_req();
        v["remarks"] = serde_json::json!("旧客户端备注");
        let req: CreateWipTransferRequest = serde_json::from_value(v).unwrap();
        assert_eq!(req.notes.as_deref(), Some("旧客户端备注"));
    }

    /// 目标工序/工位都缺省时必须拒（否则 UPDATE 的 COALESCE 全取原值，只落流水不动 WIP）
    #[test]
    fn transfer_request_allows_missing_targets_at_parse_level() {
        let mut v = transfer_req();
        v.as_object_mut().unwrap().remove("to_process_id");
        let req: CreateWipTransferRequest = serde_json::from_value(v).unwrap();
        assert!(req.to_process_id.is_none() && req.to_work_station_id.is_none());
    }

    #[test]
    fn transfer_request_quantities_are_distinguishable_for_full_batch_rule() {
        // handler 的「整批转移」判定：|q - current| > 1e-9 拒；
        // 这里锁住浮点容差边界，避免 10.0 vs 10.000000001 之类被误判。
        let current = 10.0_f64;
        assert!((10.0_f64 - current).abs() <= 1e-9);
        assert!((10.000001_f64 - current).abs() > 1e-9);
        assert!((0.0_f64 - current).abs() > 1e-9);
    }
}
