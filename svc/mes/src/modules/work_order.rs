use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    http::HeaderMap,
    routing::{get, put},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use utoipa::ToSchema;

use crate::modules::work_order_status::WorkOrderStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_db::decimal::big_decimal_to_f64;

use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/work-orders",
            get(list_work_orders).post(create_work_order),
        )
        // 静态段必须排在 {id} 之前，否则会被动态段当成 id 匹配
        .route("/work-orders/work-stations", get(list_work_stations))
        .route(
            "/work-orders/{id}",
            get(get_work_order)
                .put(update_work_order)
                .delete(delete_work_order),
        )
        .route("/work-orders/{id}/start", put(start_work_order))
        .route("/work-orders/{id}/complete", put(complete_work_order))
        .route("/work-orders/{id}/cancel", put(cancel_work_order))
        .route("/work-orders/{id}/pause", put(pause_work_order))
        .route("/work-orders/{id}/resume", put(resume_work_order))
}

// ==================== Request / Response Types ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListWorkOrdersQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
    /// 工位名精确匹配（值域与 mes.production_processes.work_station_name 同源）
    work_station: Option<String>,
    /// 计划开始日期下界（YYYY-MM-DD，含当天 00:00，业务时区 Asia/Shanghai，显式 AT TIME ZONE 不依赖会话时区）
    planned_from: Option<String>,
    /// 计划开始日期上界（YYYY-MM-DD，含当天，即 `< 次日 00:00`）
    planned_to: Option<String>,
    /// keyset 分页游标，形如 `<created_at 微秒时间戳>:<uuid>`，取自上一页响应的 next_cursor。
    /// 传入后忽略 page，按 (created_at DESC, id DESC) 续页，避免深翻页 OFFSET 全量跳过。
    cursor: Option<String>,
    /// 是否重算总数。缺省时：首页/offset 分页为 true，cursor 续页为 false（跳过 COUNT，
    /// 响应里的 total 为 null，前端沿用上一页已知值）。显式 true 可强制续页也精确计数。
    with_total: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateWorkOrderRequest {
    pub work_order_no: String,
    pub order_id: Option<String>,
    pub order_no: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub work_station_id: Option<String>,
    pub process_id: Option<String>,
    pub planned_quantity: f64,
    pub plan_start_date: Option<String>,
    pub plan_end_date: Option<String>,
    pub team_id: Option<String>,
    pub operator: Option<String>,
    pub priority: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateWorkOrderRequest {
    pub work_order_no: Option<String>,
    pub order_id: Option<String>,
    pub order_no: Option<String>,
    pub product_code: Option<String>,
    pub product_name: Option<String>,
    pub work_station_id: Option<String>,
    pub process_id: Option<String>,
    pub planned_quantity: Option<f64>,
    pub completed_quantity: Option<f64>,
    pub plan_start_date: Option<String>,
    pub plan_end_date: Option<String>,
    pub team_id: Option<String>,
    pub operator: Option<String>,
    pub priority: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkOrderResponse {
    pub id: String,
    pub work_order_no: String,
    pub order_id: Option<String>,
    #[serde(alias = "order_no", rename = "order_number")]
    pub order_no: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub work_station_id: Option<String>,
    pub process_id: Option<String>,
    #[serde(alias = "planned_quantity", rename = "quantity")]
    pub planned_quantity: f64,
    pub completed_quantity: f64,
    #[serde(alias = "plan_start_date", rename = "planned_start_time")]
    pub plan_start_date: Option<String>,
    #[serde(alias = "plan_end_date", rename = "planned_end_time")]
    pub plan_end_date: Option<String>,
    #[serde(alias = "actual_start_date", rename = "actual_start_time")]
    pub actual_start_date: Option<String>,
    #[serde(alias = "actual_end_date", rename = "actual_end_time")]
    pub actual_end_date: Option<String>,
    pub team_id: Option<String>,
    pub operator: Option<String>,
    pub process_name: Option<String>,
    pub work_station_name: Option<String>,
    pub team_name: Option<String>,
    pub status: String,
    pub priority: Option<String>,
    pub remark: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ==================== Helper Functions ====================

fn row_to_work_order(r: &sqlx::postgres::PgRow) -> WorkOrderResponse {
    WorkOrderResponse {
        id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
        work_order_no: r.try_get::<String, _>("work_order_no").unwrap_or_default(),
        order_id: r
            .try_get::<Option<Uuid>, _>("order_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
        product_code: r
            .try_get::<Option<String>, _>("product_code")
            .ok()
            .flatten()
            .unwrap_or_default(),
        product_name: r
            .try_get::<Option<String>, _>("product_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        work_station_id: r
            .try_get::<Option<Uuid>, _>("work_station_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        process_id: r
            .try_get::<Option<Uuid>, _>("process_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        planned_quantity: big_decimal_to_f64(
            r.try_get::<Option<BigDecimal>, _>("planned_quantity")
                .ok()
                .flatten(),
        ),
        completed_quantity: big_decimal_to_f64(
            r.try_get::<Option<BigDecimal>, _>("completed_quantity")
                .ok()
                .flatten(),
        ),
        plan_start_date: opt_datetime_to_string(
            r.try_get::<Option<DateTime<Utc>>, _>("plan_start_date")
                .ok()
                .flatten(),
        ),
        plan_end_date: opt_datetime_to_string(
            r.try_get::<Option<DateTime<Utc>>, _>("plan_end_date")
                .ok()
                .flatten(),
        ),
        actual_start_date: opt_datetime_to_string(
            r.try_get::<Option<DateTime<Utc>>, _>("actual_start_date")
                .ok()
                .flatten(),
        ),
        actual_end_date: opt_datetime_to_string(
            r.try_get::<Option<DateTime<Utc>>, _>("actual_end_date")
                .ok()
                .flatten(),
        ),
        team_id: r
            .try_get::<Option<Uuid>, _>("team_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        operator: r.try_get::<Option<String>, _>("operator").ok().flatten(),
        // 工序名 / 工位名 / 班组名由调用方 SQL LEFT JOIN 带出；没带的查询
        // （各状态动作的 RETURNING）取不到这三列，try_get 出错退化为 None，
        // 不会被误报成某个值。
        process_name: r
            .try_get::<Option<String>, _>("process_name")
            .ok()
            .flatten(),
        work_station_name: r
            .try_get::<Option<String>, _>("work_station_name")
            .ok()
            .flatten(),
        team_name: r.try_get::<Option<String>, _>("team_name").ok().flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_default(),
        priority: r
            .try_get::<Option<i32>, _>("priority")
            .ok()
            .flatten()
            .map(|v| v.to_string()),
        remark: r.try_get::<Option<String>, _>("remark").ok().flatten(),
        created_at: (r
            .try_get::<Option<DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten())
        .unwrap_or_else(Utc::now),
        updated_at: (r
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten())
        .unwrap_or_else(Utc::now),
    }
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    match dt {
        Some(d) => d,
        None => Utc::now(),
    }
}

fn datetime_to_string(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.to_rfc3339()).unwrap_or_default()
}

fn opt_datetime_to_string(dt: Option<DateTime<Utc>>) -> Option<String> {
    dt.map(|d| d.to_rfc3339())
}

fn parse_datetime(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|dt| dt.and_utc())
                .ok()
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .map(|dt| dt.and_utc())
                .ok()
        })
}

fn parse_opt_uuid(s: &Option<String>) -> Option<Uuid> {
    s.as_ref().and_then(|id| Uuid::parse_str(id).ok())
}

fn parse_opt_datetime(s: &Option<String>) -> Option<DateTime<Utc>> {
    s.as_ref().and_then(|d| parse_datetime(d))
}

fn parse_opt_big_decimal(v: &Option<f64>) -> Option<BigDecimal> {
    v.and_then(|x| BigDecimal::from_str(&x.to_string()).ok())
}

/// 解析 `priority`（integer 列，请求体为字符串）。
///
/// 返回 `Ok(None)` 表示调用方未传该字段；空串等同未传。**非整数字符串必须报错**：
/// 此前 `parse::<i32>().ok().unwrap_or(0)` 会把非法值静默写成 0，把用户设置的
/// 优先级悄悄清成最低。
fn parse_opt_priority(raw: Option<&str>) -> Result<Option<i32>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => s
            .parse::<i32>()
            .map(Some)
            .map_err(|_| format!("优先级需为整数（当前值：{s}）")),
    }
}

/// 计划数量必须为大于 0 的有限数（`plannable_quantity` 列是 numeric(12,2)）。
fn validate_planned_quantity(v: f64) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 {
        return Err("计划数量必须大于 0".to_string());
    }
    Ok(())
}

/// 完成数量必须为不小于 0 的有限数。是否允许超产属业务口径，这里不拦上限。
fn validate_completed_quantity(v: f64) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 {
        return Err("完成数量不能为负数".to_string());
    }
    Ok(())
}

/// 可选字符串字段的写入口径：未传（`None`）表示不改；传了就必须 trim 后非空。
fn optional_trimmed_non_empty(raw: Option<&str>, field: &str) -> Result<Option<String>, String> {
    match raw {
        None => Ok(None),
        Some(v) => {
            let trimmed = v.trim();
            if trimmed.is_empty() {
                return Err(format!("{field}不能为空"));
            }
            Ok(Some(trimmed.to_string()))
        }
    }
}

/// 分页参数归一：页号至少 1；每页条数夹在 1..=200。
///
/// `page_size` 此前直接绑进 `LIMIT`，没有任何上限 —— 传 `page_size=1000000`
/// 就是一次全表拉取（numeric/timestamptz 全量物化 + 序列化）。
fn normalize_page_params(page: Option<i32>, page_size: Option<i32>) -> (i64, i64) {
    let page = i64::from(page.unwrap_or(1)).max(1);
    let page_size = i64::from(page_size.unwrap_or(10)).clamp(1, 200);
    (page, page_size)
}

// ==================== Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:work_station:read"])),
    path = "/api/mes/work-orders/work-stations",
    tag = "WorkOrder",
    responses(
        (status = 200, description = "工位值域（列表筛选下拉）", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_work_stations(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工位列表失败");
        }
    };
    let tenant_id = get_tenant_id(&claims);
    let names = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT pp.work_station_name FROM mes.production_processes pp \
         WHERE pp.work_station_name IS NOT NULL AND pp.work_station_name <> '' \
           AND pp.tenant_id = $1::uuid ORDER BY 1",
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;
    match names {
        Ok(names) => ApiResponse::success(
            serde_json::json!({ "work_stations": names }),
            "获取工位列表成功",
        ),
        Err(e) => {
            tracing::error!("Failed to list work stations: {}", e);
            ApiResponse::server_error("获取工位列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:work_order:read"])),
    path = "/api/mes/work-orders",
    tag = "WorkOrder",
    params(
        ("page" = Option<i32>, Query, description = "页码"),
        ("page_size" = Option<i32>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("work_station" = Option<String>, Query, description = "工位名精确匹配"),
        ("planned_from" = Option<String>, Query, description = "计划开始日期下界 YYYY-MM-DD"),
        ("planned_to" = Option<String>, Query, description = "计划开始日期上界 YYYY-MM-DD"),
        ("cursor" = Option<String>, Query, description = "keyset 游标（上一页 next_cursor：时间戳:uuid），传入后忽略 page"),
        ("with_total" = Option<bool>, Query, description = "是否重算总数；缺省时续页不计数，total 为 null"),
    ),
    responses(
        (status = 200, description = "工单列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn list_work_orders(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListWorkOrdersQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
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
            return ApiResponse::server_error("获取工单列表失败");
        }
    };

    let (page, page_size) = normalize_page_params(query.page, query.page_size);
    let offset = (page - 1) * page_size;

    // 过滤条件改为「固定占位符 + 条件表达式」，SQL 文本不再随条件组合变化：
    // 此前按启用条件动态拼 $1..$n，5 个可选条件最多产生 2^5 种语句文本，sqlx
    // 预编译缓存与 PG 计划缓存都基本无法复用（pg_stat_statements 里同一查询分裂多条）。
    // 未启用的条件统一传 NULL，由 `$n IS NULL OR …` 短路。
    // 2026-12-07 生产 EXPLAIN 校验：区间筛选 generic plan 9.3 ms（custom 3.0 ms）、
    // 深页 offset 99900 为 63 ms，仍走 idx_work_orders_tenant_created_id，无数量级回退。
    macro_rules! wo_list_where {
        () => {
            " WHERE wo.deleted_at IS NULL \
             AND wo.status IN ('pending','in_progress','paused','completed','cancelled') \
             AND ($1::text IS NULL OR (wo.status)::text = $1::text) \
             AND ($2::text IS NULL OR (wo.work_order_no ILIKE $2 OR wo.order_no ILIKE $2 OR wo.product_code ILIKE $2 OR wo.product_name ILIKE $2)) \
             AND ($3::text IS NULL OR pp.work_station_name = $3::text) \
             AND ($4::text IS NULL OR wo.plan_start_date >= ((($4::date)::timestamp) AT TIME ZONE 'Asia/Shanghai')) \
             AND ($5::text IS NULL OR wo.plan_start_date < (((($5::date) + 1)::timestamp) AT TIME ZONE 'Asia/Shanghai')) \
             AND wo.tenant_id = $6::uuid"
        };
    }

    let status_param: Option<String> = match query.status {
        Some(raw) => match WorkOrderStatus::from_db_str(&raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的工单状态"),
        },
        None => None,
    };
    let search_param: Option<String> = query.search.map(|s| format!("%{s}%"));
    let station_param: Option<String> = query
        .work_station
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    // 计划开始日期区间：先解析校验，避免非法值落到 PG cast 变成 500
    let from_param: Option<String> = match query
        .planned_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => match NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            Ok(d) => Some(d.format("%Y-%m-%d").to_string()),
            Err(_) => return ApiResponse::bad_request("planned_from 需为 YYYY-MM-DD"),
        },
        None => None,
    };
    let to_param: Option<String> = match query
        .planned_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => match NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            Ok(d) => Some(d.format("%Y-%m-%d").to_string()),
            Err(_) => return ApiResponse::bad_request("planned_to 需为 YYYY-MM-DD"),
        },
        None => None,
    };

    let tenant_id = get_tenant_id(&claims);

    const COUNT_SQL: &str = concat!(
        "SELECT COUNT(*) as total FROM mes.work_orders wo \
         LEFT JOIN mes.production_processes pp ON pp.id = wo.process_id",
        wo_list_where!()
    );

    // keyset 分页：cursor = "<created_at 微秒时间戳>:<uuid>"。
    // 有 cursor 时忽略 page/offset，按 (created_at, id) 行比较续页，避免深翻页 OFFSET 全量跳过。
    let cursor_state: Option<(i64, Uuid)> = match query
        .cursor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => match raw
            .split_once(':')
            .and_then(|(ts, id)| Some((ts.parse::<i64>().ok()?, Uuid::parse_str(id).ok()?)))
        {
            Some(v) => Some(v),
            None => return ApiResponse::bad_request("cursor 格式非法（应为 时间戳:uuid）"),
        },
        None => None,
    };

    // 续页默认不重算 total：COUNT 是每页固定成本（10 万行租户实测 14–37ms），而顺序翻页时
    // 总数只会因新工单插入而微变，前端也不需要每页刷新它。首页与 offset 分页照旧算全量；
    // 需要精确总数时显式传 with_total=true。
    let need_total = cursor_state.is_none() || query.with_total.unwrap_or(false);
    let total: Option<i64> = if need_total {
        let count_query = sqlx::query_scalar::<_, i64>(COUNT_SQL)
            .bind(status_param.as_deref())
            .bind(search_param.as_deref())
            .bind(station_param.as_deref())
            .bind(from_param.as_deref())
            .bind(to_param.as_deref())
            .bind(tenant_id);

        match count_query.fetch_one(&mut scope).await {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::error!("Failed to count work orders: {}", e);
                return ApiResponse::server_error("获取工单列表失败");
            }
        }
    } else {
        None
    };

    const FETCH_SQL: &str = concat!(
        r#"
        SELECT 
            wo.id, wo.work_order_no, wo.order_id, wo.order_no,
            wo.product_code, wo.product_name,
            wo.work_station_id, wo.process_id,
            wo.planned_quantity, wo.completed_quantity,
            wo.plan_start_date, wo.plan_end_date,
            wo.actual_start_date, wo.actual_end_date,
            wo.team_id, wo.operator,
            wo.status, wo.priority::text, wo.remark,
            wo.created_at, wo.updated_at,
            pp.process_name, pp.work_station_name, tm.team_name
        FROM mes.work_orders wo
        LEFT JOIN mes.production_processes pp ON pp.id = wo.process_id
        LEFT JOIN mes.teams tm ON tm.id = wo.team_id
        "#,
        wo_list_where!(),
        r#"
         AND ($7::bigint IS NULL OR (wo.created_at, wo.id) < (to_timestamp(($7::bigint)::double precision / 1000000.0), $8::uuid))
        ORDER BY wo.created_at DESC, wo.id DESC
        LIMIT $9 OFFSET $10
        "#
    );

    let cursor_ts: Option<i64> = cursor_state.map(|(ts, _)| ts);
    let cursor_id: Option<Uuid> = cursor_state.map(|(_, id)| id);
    // 续页形态下游标已定位，OFFSET 恒为 0；offset 分页形态下游标参数为 NULL
    let offset_bind: i64 = if cursor_state.is_some() { 0 } else { offset };

    let fetch_query = sqlx::query(FETCH_SQL)
        .bind(status_param.as_deref())
        .bind(search_param.as_deref())
        .bind(station_param.as_deref())
        .bind(from_param.as_deref())
        .bind(to_param.as_deref())
        .bind(tenant_id)
        .bind(cursor_ts)
        .bind(cursor_id)
        .bind(page_size)
        .bind(offset_bind);

    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch work orders: {}", e);
            return ApiResponse::server_error("获取工单列表失败");
        }
    };

    // 满页才下发 next_cursor；不满页即末页，避免前端多发一次空请求
    let next_cursor = if rows.len() == usize::try_from(page_size).unwrap_or(0) {
        rows.last().map(|r| {
            let ts = r
                .try_get::<Option<DateTime<Utc>>, _>("created_at")
                .ok()
                .flatten()
                .map(|d| d.timestamp_micros())
                .unwrap_or(0);
            let id = r.try_get::<Uuid, _>("id").unwrap_or_default();
            format!("{ts}:{id}")
        })
    } else {
        None
    };

    let orders: Vec<WorkOrderResponse> = rows
        .into_iter()
        .map(|r| WorkOrderResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
            work_order_no: r.try_get::<String, _>("work_order_no").unwrap_or_default(),
            order_id: r
                .try_get::<Option<Uuid>, _>("order_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
            product_code: r
                .try_get::<Option<String>, _>("product_code")
                .ok()
                .flatten()
                .unwrap_or_default(),
            product_name: r
                .try_get::<Option<String>, _>("product_name")
                .ok()
                .flatten()
                .unwrap_or_default(),
            work_station_id: r
                .try_get::<Option<Uuid>, _>("work_station_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            process_id: r
                .try_get::<Option<Uuid>, _>("process_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            planned_quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("planned_quantity")
                    .ok()
                    .flatten(),
            ),
            completed_quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("completed_quantity")
                    .ok()
                    .flatten(),
            ),
            plan_start_date: opt_datetime_to_string(
                r.try_get::<Option<DateTime<Utc>>, _>("plan_start_date")
                    .ok()
                    .flatten(),
            ),
            plan_end_date: opt_datetime_to_string(
                r.try_get::<Option<DateTime<Utc>>, _>("plan_end_date")
                    .ok()
                    .flatten(),
            ),
            actual_start_date: opt_datetime_to_string(
                r.try_get::<Option<DateTime<Utc>>, _>("actual_start_date")
                    .ok()
                    .flatten(),
            ),
            actual_end_date: opt_datetime_to_string(
                r.try_get::<Option<DateTime<Utc>>, _>("actual_end_date")
                    .ok()
                    .flatten(),
            ),
            team_id: r
                .try_get::<Option<Uuid>, _>("team_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            operator: r.try_get::<Option<String>, _>("operator").ok().flatten(),
            process_name: r
                .try_get::<Option<String>, _>("process_name")
                .ok()
                .flatten(),
            work_station_name: r
                .try_get::<Option<String>, _>("work_station_name")
                .ok()
                .flatten(),
            team_name: r.try_get::<Option<String>, _>("team_name").ok().flatten(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "pending".to_string()),
            priority: r.try_get::<Option<String>, _>("priority").ok().flatten(),
            remark: r.try_get::<Option<String>, _>("remark").ok().flatten(),
            created_at: (r
                .try_get::<Option<DateTime<Utc>>, _>("created_at")
                .ok()
                .flatten())
            .unwrap_or_default(),
            updated_at: (r
                .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                .ok()
                .flatten())
            .unwrap_or_default(),
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "work_orders": orders,
            "total": total,
            "page": page,
            "page_size": page_size,
            "next_cursor": next_cursor,
        }),
        "获取工单列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:work_order:read"])),
    path = "/api/mes/work-orders/{id}",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单详情", body = ApiResponse<WorkOrderResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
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
            return ApiResponse::server_error("获取工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);

    let result = sqlx::query(
        r#"
        SELECT 
            wo.id, wo.work_order_no, wo.order_id, wo.order_no,
            wo.product_code, wo.product_name,
            wo.work_station_id, wo.process_id,
            wo.planned_quantity, wo.completed_quantity,
            wo.plan_start_date, wo.plan_end_date,
            wo.actual_start_date, wo.actual_end_date,
            wo.team_id, wo.operator,
            wo.status, wo.priority, wo.remark,
            wo.created_at, wo.updated_at,
            pp.process_name, pp.work_station_name, tm.team_name
        FROM mes.work_orders wo
        LEFT JOIN mes.production_processes pp ON pp.id = wo.process_id
        LEFT JOIN mes.teams tm ON tm.id = wo.team_id
        WHERE wo.id = $1 AND wo.status IN ('pending','in_progress','paused','completed','cancelled')
          AND wo.tenant_id = $2::uuid
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "获取工单成功"),
        Ok(None) => ApiResponse::not_found("工单不存在"),
        Err(e) => {
            tracing::error!("Failed to get work order: {}", e);
            ApiResponse::server_error("获取工单失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders",
    tag = "WorkOrder",
    request_body = CreateWorkOrderRequest,
    responses(
        (status = 200, description = "工单创建成功", body = ApiResponse<WorkOrderResponse>),
        (status = 400, description = "必填项缺失或数量非法"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(body): Json<CreateWorkOrderRequest>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // work_orders 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };
    // 必填项在服务端兜底校验：库里 work_order_no 只有 UNIQUE，空串照样能落库，
    // 前端校验可被绕过，所以这里先拦住「空工单号 / 空产品 / 非正数量」。
    let work_order_no = body.work_order_no.trim();
    if work_order_no.is_empty() {
        return ApiResponse::bad_request("工单号不能为空");
    }
    let product_code = body.product_code.trim();
    if product_code.is_empty() {
        return ApiResponse::bad_request("产品编码不能为空");
    }
    let product_name = body.product_name.trim();
    if product_name.is_empty() {
        return ApiResponse::bad_request("产品名称不能为空");
    }
    if let Err(msg) = validate_planned_quantity(body.planned_quantity) {
        return ApiResponse::bad_request(&msg);
    }
    // priority 是 integer 列，请求体却是字符串：此前 `parse::<i32>().ok().unwrap_or(0)`
    // 会把「高/普通」之类非法值静默写成 0（最低优先级）。
    let priority = match parse_opt_priority(body.priority.as_deref()) {
        Ok(p) => p.unwrap_or(0),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for create_work_order: {}", e);
            return ApiResponse::server_error("创建工单失败");
        }
    };
    let order_id = parse_opt_uuid(&body.order_id);
    let work_station_id = parse_opt_uuid(&body.work_station_id);
    let process_id = parse_opt_uuid(&body.process_id);
    let team_id = parse_opt_uuid(&body.team_id);
    let plan_start_date = parse_opt_datetime(&body.plan_start_date);
    let plan_end_date = parse_opt_datetime(&body.plan_end_date);
    let planned_quantity =
        BigDecimal::from_str(&body.planned_quantity.to_string()).unwrap_or_default();

    let result = sqlx::query(
        r#"
        INSERT INTO mes.work_orders (
            work_order_no, order_id, order_no, product_code, product_name,
            work_station_id, process_id,
            planned_quantity,
            plan_start_date, plan_end_date,
            team_id, operator,
            status, priority, remark, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(work_order_no)
    .bind(order_id)
    .bind(&body.order_no)
    .bind(product_code)
    .bind(product_name)
    .bind(work_station_id)
    .bind(process_id)
    .bind(planned_quantity)
    .bind(plan_start_date)
    .bind(plan_end_date)
    .bind(team_id)
    .bind(&body.operator)
    .bind(WorkOrderStatus::DEFAULT.as_db_str())
    .bind(priority)
    .bind(&body.remark)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order: {}", e);
            return ApiResponse::server_error("创建工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(r) => {
            let id: Uuid = r.get("id");
            let work_order_no: String = r.get("work_order_no");
            let order_id: Option<Uuid> = r.get("order_id");
            let order_no: Option<String> = r.get("order_no");
            let product_code: Option<String> = r.get("product_code");
            let product_name: Option<String> = r.get("product_name");
            let work_station_id: Option<Uuid> = r.get("work_station_id");
            let process_id: Option<Uuid> = r.get("process_id");
            let planned_quantity: Option<BigDecimal> = r.get("planned_quantity");
            let completed_quantity: Option<BigDecimal> = r.get("completed_quantity");
            let plan_start_date: Option<DateTime<Utc>> = r.get("plan_start_date");
            let plan_end_date: Option<DateTime<Utc>> = r.get("plan_end_date");
            let actual_start_date: Option<DateTime<Utc>> = r.get("actual_start_date");
            let actual_end_date: Option<DateTime<Utc>> = r.get("actual_end_date");
            let team_id: Option<Uuid> = r.get("team_id");
            let operator: Option<String> = r.get("operator");
            let status: Option<String> = r.get("status");
            let priority: Option<i32> = r.get("priority");
            let remark: Option<String> = r.get("remark");
            let created_at: Option<DateTime<Utc>> = r.get("created_at");
            let updated_at: Option<DateTime<Utc>> = r.get("updated_at");
            ApiResponse::success(
                WorkOrderResponse {
                    id: id.to_string(),
                    work_order_no,
                    order_id: order_id.map(|u| u.to_string()),
                    order_no,
                    product_code: product_code.unwrap_or_default(),
                    product_name: product_name.unwrap_or_default(),
                    work_station_id: work_station_id.map(|u| u.to_string()),
                    process_id: process_id.map(|u| u.to_string()),
                    planned_quantity: big_decimal_to_f64(planned_quantity),
                    completed_quantity: big_decimal_to_f64(completed_quantity),
                    plan_start_date: opt_datetime_to_string(plan_start_date),
                    plan_end_date: opt_datetime_to_string(plan_end_date),
                    actual_start_date: opt_datetime_to_string(actual_start_date),
                    actual_end_date: opt_datetime_to_string(actual_end_date),
                    team_id: team_id.map(|u| u.to_string()),
                    operator,
                    process_name: None,
                    work_station_name: None,
                    team_name: None,
                    status: status.unwrap_or_default(),
                    priority: priority.map(|v| v.to_string()),
                    remark,
                    created_at: created_at.unwrap_or_else(Utc::now),
                    updated_at: updated_at.unwrap_or_else(Utc::now),
                },
                "创建工单成功",
            )
        }
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::conflict("工单号已存在");
                }
            }
            tracing::error!("Failed to create work order: {}", e);
            ApiResponse::server_error("创建工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    request_body = UpdateWorkOrderRequest,
    responses(
        (status = 200, description = "工单更新成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn update_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateWorkOrderRequest>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for update_work_order: {}", e);
            return ApiResponse::server_error("更新工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    // 与 create 同口径的必填校验：create 拦了空串与非正数量，update 此前一条都不校验，
    // 于是可以把工单号/产品编码/产品名称改成空串、把计划数量改成 0 或负数，
    // 绕过前端校验直接落到同一张表。
    let work_order_no = match optional_trimmed_non_empty(body.work_order_no.as_deref(), "工单号")
    {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let product_code = match optional_trimmed_non_empty(body.product_code.as_deref(), "产品编码")
    {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let product_name = match optional_trimmed_non_empty(body.product_name.as_deref(), "产品名称")
    {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let order_id = parse_opt_uuid(&body.order_id);
    let work_station_id = parse_opt_uuid(&body.work_station_id);
    let process_id = parse_opt_uuid(&body.process_id);
    let team_id = parse_opt_uuid(&body.team_id);
    let plan_start_date = parse_opt_datetime(&body.plan_start_date);
    let plan_end_date = parse_opt_datetime(&body.plan_end_date);
    let planned_quantity = match body.planned_quantity {
        Some(v) => {
            if let Err(msg) = validate_planned_quantity(v) {
                return ApiResponse::bad_request(&msg);
            }
            parse_opt_big_decimal(&Some(v))
        }
        None => None,
    };
    let completed_quantity = match body.completed_quantity {
        Some(v) => {
            if let Err(msg) = validate_completed_quantity(v) {
                return ApiResponse::bad_request(&msg);
            }
            parse_opt_big_decimal(&Some(v))
        }
        None => None,
    };
    let priority: Option<i32> = match parse_opt_priority(body.priority.as_deref()) {
        Ok(p) => p,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let current_status = match sqlx::query_scalar::<_, String>(
        "SELECT status FROM mes.work_orders WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(status)) => status,
        Ok(None) => return ApiResponse::not_found("工单不存在或已删除"),
        Err(e) => {
            tracing::error!("Failed to read work order status: {}", e);
            return ApiResponse::server_error("读取工单状态失败");
        }
    };
    if !WorkOrderStatus::EDITABLE.contains(&current_status.as_str()) {
        return ApiResponse::conflict("工单已完工或已取消，不可再编辑");
    }

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET 
            work_order_no = COALESCE($1, work_order_no),
            order_id = COALESCE($2, order_id),
            order_no = COALESCE($3, order_no),
            product_code = COALESCE($4, product_code),
            product_name = COALESCE($5, product_name),
            work_station_id = COALESCE($6, work_station_id),
            process_id = COALESCE($7, process_id),
            planned_quantity = COALESCE($8, planned_quantity),
            completed_quantity = COALESCE($9, completed_quantity),
            plan_start_date = COALESCE($10, plan_start_date),
            plan_end_date = COALESCE($11, plan_end_date),
            team_id = COALESCE($12, team_id),
            operator = COALESCE($13, operator),
            priority = COALESCE($14, priority),
            remark = COALESCE($15, remark),
            updated_at = NOW()
        WHERE wo.id = $16
          AND wo.tenant_id = $17::uuid
          AND wo.status = $18 AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(work_order_no.as_deref())
    .bind(order_id)
    .bind(body.order_no)
    .bind(product_code.as_deref())
    .bind(product_name.as_deref())
    .bind(work_station_id)
    .bind(process_id)
    .bind(planned_quantity)
    .bind(completed_quantity)
    .bind(plan_start_date)
    .bind(plan_end_date)
    .bind(team_id)
    .bind(body.operator)
    .bind(priority)
    .bind(body.remark)
    .bind(uuid)
    .bind(tenant_id)
    .bind(current_status)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order update: {}", e);
            return ApiResponse::server_error("更新工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "更新工单成功"),
        Ok(None) => ApiResponse::not_found("工单不存在"),
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::conflict("工单号已存在");
                }
            }
            tracing::error!("Failed to update work order: {}", e);
            ApiResponse::server_error("更新工单失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单删除成功"),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn delete_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for delete_work_order: {}", e);
            return ApiResponse::server_error("删除工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo SET deleted_at = NOW()
        WHERE wo.id = $1 AND wo.status = ANY($2)
          AND wo.tenant_id = $3::uuid AND wo.deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(WorkOrderStatus::DELETABLE.as_slice())
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order deletion: {}", e);
            return ApiResponse::server_error("删除工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(r) => {
            if r.rows_affected() > 0 {
                ApiResponse::success(id, "删除工单成功")
            } else {
                ApiResponse::not_found("工单不存在或状态不允许删除")
            }
        }
        Err(e) => {
            tracing::error!("Failed to delete work order: {}", e);
            ApiResponse::server_error("删除工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}/start",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单开始成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn start_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for start_work_order: {}", e);
            return ApiResponse::server_error("开始工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET status = $1, actual_start_date = NOW(), updated_at = NOW()
        WHERE wo.id = $2 AND wo.status = ANY($3)
          AND wo.tenant_id = $4::uuid
          AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(WorkOrderStatus::InProgress.as_db_str())
    .bind(uuid)
    .bind(WorkOrderStatus::start_from())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order start: {}", e);
            return ApiResponse::server_error("开始工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "开始工单成功"),
        Ok(None) => {
            ApiResponse::conflict("工单不存在、已删除或状态不允许开始（仅 pending 状态可开始）")
        }
        Err(e) => {
            tracing::error!("Failed to start work order: {}", e);
            ApiResponse::server_error("开始工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}/complete",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单完成成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn complete_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for complete_work_order: {}", e);
            return ApiResponse::server_error("完成工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET status = $1, actual_end_date = NOW(), updated_at = NOW()
        WHERE wo.id = $2 AND wo.status = ANY($3)
          AND wo.tenant_id = $4::uuid
          AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(WorkOrderStatus::Completed.as_db_str())
    .bind(uuid)
    .bind(WorkOrderStatus::complete_from())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order completion: {}", e);
            return ApiResponse::server_error("完成工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "完成工单成功"),
        Ok(None) => {
            ApiResponse::conflict("工单不存在、已删除或状态不允许完成（仅 in_progress 状态可完成）")
        }
        Err(e) => {
            tracing::error!("Failed to complete work order: {}", e);
            ApiResponse::server_error("完成工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}/cancel",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单取消成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn cancel_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for cancel_work_order: {}", e);
            return ApiResponse::server_error("取消工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET status = $1, updated_at = NOW()
        WHERE wo.id = $2 AND wo.status = ANY($3)
          AND wo.tenant_id = $4::uuid
          AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(WorkOrderStatus::Cancelled.as_db_str())
    .bind(uuid)
    .bind(WorkOrderStatus::cancel_from())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order cancellation: {}", e);
            return ApiResponse::server_error("取消工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "取消工单成功"),
        Ok(None) => ApiResponse::conflict(
            "工单不存在、已删除或状态不允许取消（已完成/已取消的工单不可取消）",
        ),
        Err(e) => {
            tracing::error!("Failed to cancel work order: {}", e);
            ApiResponse::server_error("取消工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}/pause",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单暂停成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn pause_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for pause_work_order: {}", e);
            return ApiResponse::server_error("暂停工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET status = $1, updated_at = NOW()
        WHERE wo.id = $2 AND wo.status = ANY($3)
          AND wo.tenant_id = $4::uuid
          AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(WorkOrderStatus::Paused.as_db_str())
    .bind(uuid)
    .bind(WorkOrderStatus::pause_from())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order pause: {}", e);
            return ApiResponse::server_error("暂停工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "暂停工单成功"),
        Ok(None) => {
            ApiResponse::conflict("工单不存在、已删除或状态不允许暂停（仅 in_progress 状态可暂停）")
        }
        Err(e) => {
            tracing::error!("Failed to pause work order: {}", e);
            ApiResponse::server_error("暂停工单失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:work_order:write"])),
    path = "/api/mes/work-orders/{id}/resume",
    tag = "WorkOrder",
    params(
        ("id" = String, Path, description = "工单ID"),
    ),
    responses(
        (status = 200, description = "工单恢复成功", body = ApiResponse<WorkOrderResponse>),
        (status = 404, description = "工单不存在"),
    ),
)]
pub async fn resume_work_order(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<WorkOrderResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            tracing::error!("Failed to begin scope for resume_work_order: {}", e);
            return ApiResponse::server_error("恢复工单失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工单ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_orders wo
        SET status = $1, updated_at = NOW()
        WHERE wo.id = $2 AND wo.status = ANY($3)
          AND wo.tenant_id = $4::uuid
          AND wo.deleted_at IS NULL
        RETURNING 
            id, work_order_no, order_id, order_no,
            product_code, product_name,
            work_station_id, process_id,
            planned_quantity, completed_quantity,
            plan_start_date, plan_end_date,
            actual_start_date, actual_end_date,
            team_id, operator,
            status, priority, remark,
            created_at, updated_at
        "#,
    )
    .bind(WorkOrderStatus::InProgress.as_db_str())
    .bind(uuid)
    .bind(WorkOrderStatus::resume_from())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit work order resume: {}", e);
            return ApiResponse::server_error("恢复工单失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(r)) => ApiResponse::success(row_to_work_order(&r), "恢复工单成功"),
        Ok(None) => {
            ApiResponse::conflict("工单不存在、已删除或状态不允许恢复（仅 paused 状态可恢复）")
        }
        Err(e) => {
            tracing::error!("Failed to resume work order: {}", e);
            ApiResponse::server_error("恢复工单失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{Datelike, Timelike};

    #[test]
    fn test_parse_datetime_rfc3339() {
        let s = "2024-01-15T10:30:00Z";
        let result = parse_datetime(s);
        assert!(result.is_some());
        let dt = result.unwrap();
        assert_eq!(dt.year(), 2024);
        assert_eq!(dt.month(), 1);
        assert_eq!(dt.day(), 15);
    }

    #[test]
    fn test_parse_datetime_alternative_format() {
        let s = "2024-01-15 10:30:00";
        let result = parse_datetime(s);
        assert!(result.is_some());
        let dt = result.unwrap();
        assert_eq!(dt.year(), 2024);
        assert_eq!(dt.hour(), 10);
    }

    #[test]
    fn test_parse_datetime_invalid_returns_none() {
        assert!(parse_datetime("not-a-date").is_none());
        assert!(parse_datetime("").is_none());
        assert!(parse_datetime("2024/13/01").is_none());
    }

    #[test]
    fn test_parse_opt_uuid_valid() {
        let valid_id = Uuid::new_v4();
        let s = Some(valid_id.to_string());
        let result = parse_opt_uuid(&s);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), valid_id);
    }

    #[test]
    fn test_parse_opt_uuid_invalid() {
        let s = Some("not-a-uuid".to_string());
        assert!(parse_opt_uuid(&s).is_none());

        let none: Option<String> = None;
        assert!(parse_opt_uuid(&none).is_none());
    }

    #[test]
    fn test_parse_opt_datetime_some() {
        let s = Some("2024-06-20T14:00:00Z".to_string());
        let result = parse_opt_datetime(&s);
        assert!(result.is_some());
    }

    #[test]
    fn test_parse_opt_datetime_none() {
        let none: Option<String> = None;
        assert!(parse_opt_datetime(&none).is_none());
    }

    #[test]
    fn test_big_decimal_to_f64_some() {
        let bd = Some(BigDecimal::from_str("123.45").unwrap());
        let result = big_decimal_to_f64(bd);
        assert!((result - 123.45).abs() < 0.001);
    }

    #[test]
    fn test_big_decimal_to_f64_none() {
        let result = big_decimal_to_f64(None);
        assert_eq!(result, 0.0);
    }

    #[test]
    fn test_big_decimal_to_f64_integer() {
        let bd = Some(BigDecimal::from(100));
        let result = big_decimal_to_f64(bd);
        assert_eq!(result, 100.0);
    }

    #[test]
    fn test_parse_opt_big_decimal_some() {
        let v = Some(123.45);
        let result = parse_opt_big_decimal(&v);
        assert!(result.is_some());
        let f = result.unwrap().to_string().parse::<f64>().unwrap();
        assert!((f - 123.45).abs() < 0.001);
    }

    #[test]
    fn test_parse_opt_big_decimal_none() {
        let v: Option<f64> = None;
        assert!(parse_opt_big_decimal(&v).is_none());
    }

    #[test]
    fn test_naive_to_utc_some() {
        let naive = NaiveDateTime::parse_from_str("2024-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").ok();
        let result = naive_to_utc(naive.map(|d| d.and_utc()));
        assert_eq!(result.year(), 2024);
    }

    #[test]
    fn test_naive_to_utc_none() {
        let result = naive_to_utc(None);
        assert!(result <= Utc::now());
    }

    #[test]
    fn test_datetime_to_string_returns_nonempty() {
        let naive = NaiveDateTime::parse_from_str("2024-01-01 12:00:00", "%Y-%m-%d %H:%M:%S").ok();
        let s = datetime_to_string(naive.map(|d| d.and_utc()));
        assert!(!s.is_empty());
        assert!(s.contains("2024"));
    }

    #[test]
    fn test_opt_datetime_to_string_some_and_none() {
        let naive = NaiveDateTime::parse_from_str("2024-03-15 08:30:00", "%Y-%m-%d %H:%M:%S").ok();
        let some_result = opt_datetime_to_string(naive.map(|d| d.and_utc()));
        assert!(some_result.is_some());
        assert!(some_result.unwrap().contains("2024"));

        let none_result = opt_datetime_to_string(None);
        assert!(none_result.is_none());
    }

    #[test]
    fn test_parse_opt_priority_accepts_integer_and_rejects_slugs() {
        assert_eq!(parse_opt_priority(None), Ok(None));
        assert_eq!(parse_opt_priority(Some("")), Ok(None));
        assert_eq!(parse_opt_priority(Some("   ")), Ok(None));
        assert_eq!(parse_opt_priority(Some("3")), Ok(Some(3)));
        assert_eq!(parse_opt_priority(Some(" 0 ")), Ok(Some(0)));
        // 非整数字符串必须报错，而不是静默写成 0（会清掉用户设置的优先级）
        assert!(parse_opt_priority(Some("high")).is_err());
        assert!(parse_opt_priority(Some("1.5")).is_err());
    }

    #[test]
    fn test_validate_quantities() {
        assert!(validate_planned_quantity(1.0).is_ok());
        assert!(validate_planned_quantity(0.0).is_err());
        assert!(validate_planned_quantity(-1.0).is_err());
        assert!(validate_planned_quantity(f64::NAN).is_err());
        assert!(validate_planned_quantity(f64::INFINITY).is_err());

        assert!(validate_completed_quantity(0.0).is_ok());
        assert!(validate_completed_quantity(-0.01).is_err());
        assert!(validate_completed_quantity(f64::NAN).is_err());
    }

    #[test]
    fn test_optional_trimmed_non_empty() {
        assert_eq!(optional_trimmed_non_empty(None, "工单号"), Ok(None));
        assert_eq!(
            optional_trimmed_non_empty(Some("  MO-1  "), "工单号"),
            Ok(Some("MO-1".to_string()))
        );
        // 空串 / 纯空格必须报错：create 拦了，update 以前不拦
        assert!(optional_trimmed_non_empty(Some(""), "工单号").is_err());
        assert!(optional_trimmed_non_empty(Some("   "), "工单号").is_err());
    }

    #[test]
    fn test_normalize_page_params_clamps_page_size() {
        assert_eq!(normalize_page_params(None, None), (1, 10));
        assert_eq!(normalize_page_params(Some(0), Some(0)), (1, 1));
        assert_eq!(normalize_page_params(Some(-3), Some(-1)), (1, 1));
        // 上限 200：此前 page_size 直绑 LIMIT，传多大就拉多大
        assert_eq!(normalize_page_params(Some(2), Some(100_000)), (2, 200));
        assert_eq!(normalize_page_params(Some(1), Some(20)), (1, 20));
    }

    /// 取源文件里所有 `status IN (...)` 的括号内容。
    ///
    /// 只扫生产代码：`#[cfg(test)]` 之后的测试块本身就含 `status IN (` 与
    /// `unwrap_or(Uuid::nil())` 这些字面量，一起扫会把断言串当成缺陷命中。
    fn production_source() -> &'static str {
        let src = include_str!("work_order.rs");
        match src.find("#[cfg(test)]") {
            Some(i) => &src[..i],
            None => src,
        }
    }

    fn status_in_lists(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(i) = rest.find("status IN (") {
            rest = &rest[i + "status IN (".len()..];
            let Some(end) = rest.find(')') else { break };
            out.push(rest[..end].to_string());
            rest = &rest[end..];
        }
        out
    }

    /// 棘轮：列表/详情里的 `status IN (...)` 是手写字面量，必须覆盖
    /// `WorkOrderStatus::DB_VALUES` 全集 —— 漏一个不会报错，只会让该状态的行
    /// 在列表和详情里静默消失（库里 status 已 NOT NULL + 五态 CHECK）。
    #[test]
    fn every_status_in_filter_covers_all_db_values() {
        let src = production_source();
        let lists = status_in_lists(src);
        assert!(
            !lists.is_empty(),
            "没扫到任何 status IN (...) 过滤，扫描逻辑可能已失效"
        );
        for list in &lists {
            for v in WorkOrderStatus::DB_VALUES {
                assert!(
                    list.contains(&format!("'{v}'")),
                    "status IN ({list}) 漏了 {v}"
                );
            }
        }
    }

    /// 棘轮：工序名 / 工位名 / 班组名必须从 JOIN 结果读，不能硬写 None。
    /// 详情接口曾把这三个字段恒置 None（SQL 也没 JOIN），列表页有名字、
    /// 详情页三列空白。
    #[test]
    fn row_mapping_reads_joined_names() {
        let src = production_source();
        let start = src.find("fn row_to_work_order").unwrap_or(0);
        let end = src.find("fn naive_to_utc").unwrap_or(src.len());
        let mapper = &src[start..end];
        for field in ["process_name", "work_station_name", "team_name"] {
            assert!(
                !mapper.contains(&format!("{field}: None")),
                "row_to_work_order 里 `{field}: None` 又出现了：JOIN 出来的名字被丢掉"
            );
        }
        // 详情查询必须 JOIN 出这三列，否则映射读不到
        let detail_start = src.find("pub async fn get_work_order").unwrap_or(0);
        let detail = &src[detail_start..];
        for col in ["pp.process_name", "pp.work_station_name", "tm.team_name"] {
            assert!(detail.contains(col), "get_work_order 的 SQL 缺少 {col}");
        }
    }

    /// 棘轮：读路径租户兜底必须走 shared 的 `get_tenant_id_from_claims`
    /// （缺租户回落平台租户），不能用 `Uuid::nil()` —— nil 不是任何真实租户，
    /// 平台管理员打开列表会看到「暂无数据」、点详情 404。
    #[test]
    fn tenant_fallback_uses_shared_helper() {
        let src = production_source();
        assert!(
            !src.contains("unwrap_or(Uuid::nil())"),
            "又用 Uuid::nil() 兜底租户了"
        );
        assert!(src.contains("get_tenant_id_from_claims"));
    }
}
