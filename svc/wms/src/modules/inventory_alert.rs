use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::modules::audit::log_audit_event;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{tenant_of, wms_db};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::decimal::{big_decimal_to_f64, big_decimal_to_f64_non_opt};

#[derive(Debug, Deserialize, IntoParams)]
pub struct AlertQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub alert_type: Option<String>,
    pub severity: Option<String>,
    pub status: Option<String>,
    pub warehouse_id: Option<Uuid>,
}

/// 把「已确认」标记回写到按 `wms.inventory` 现算出来的派生行上。
///
/// 预警列表 / 详情 / 仓库维度三个查询都是从 `wms.inventory` 现算的派生视图，
/// `status` 在 SQL 里写死 `'pending'`（派生视图没有自己的行）；确认动作落的是
/// `wms.inventory_alert_records`。两边此前没有任何连接，于是「点确认 → 插一行 →
/// 刷新回到 pending」。这里按 `(inventory_id, alert_type)` 反查已确认记录，
/// 覆盖派生行的 `status`，取值与 `acknowledge_alert` 写入的 `'confirmed'` 对齐。
async fn apply_confirmed_status(alerts: &mut [InventoryAlert], conn: &mut sqlx::PgConnection) {
    if alerts.is_empty() {
        return;
    }
    let inventory_ids: Vec<Uuid> = alerts.iter().map(|a| a.inventory_id).collect();
    let confirmed = sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
        "wms",
        r#"
        SELECT DISTINCT inventory_id, alert_type
        FROM wms.inventory_alert_records
        WHERE inventory_id = ANY($1)
          AND status = 'confirmed'
          AND deleted_at IS NULL
          AND tenant_id = (NULLIF(current_setting('app.tenant_id'::text, true), ''::text))::uuid
        "#
    ))
    .bind(&inventory_ids)
    .fetch_all(&mut *conn)
    .await;

    let rows = match confirmed {
        Ok(rows) => rows,
        Err(e) => {
            // 反查失败不让列表整体失败：降级为 pending，并留日志定位。
            tracing::warn!("回查已确认预警失败，状态按 pending 返回: {}", e);
            return;
        }
    };
    for alert in alerts.iter_mut() {
        let hit = rows.iter().any(|(inventory_id, alert_type)| {
            *inventory_id == alert.inventory_id && alert_type == &alert.alert_type
        });
        if hit {
            alert.status = "confirmed".to_string();
        }
    }
}

/// 库存预警记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryAlert {
    pub id: Uuid,
    pub inventory_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub location_id: Option<Uuid>,
    pub location_code: Option<String>,
    pub alert_type: String,
    pub current_quantity: f64,
    pub threshold_value: Option<f64>,
    pub deviation_quantity: Option<f64>,
    pub severity: String,
    pub status: String,
    pub remarks: Option<String>,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

/// 预警汇总
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertSummary {
    pub total_alerts: i64,
    pub critical_count: i64,
    pub warning_count: i64,
    pub info_count: i64,
    pub below_min_count: i64,
    pub above_max_count: i64,
    pub reorder_count: i64,
    pub expiry_count: i64,
    pub out_of_stock_count: i64,
}

/// 按仓库统计预警
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseAlertCount {
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub alert_count: i64,
}

/// 按物料统计预警
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialAlertCount {
    pub material_code: String,
    pub material_name: String,
    pub alert_count: i64,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/alerts", get(list_alerts_short_alias))
        .route("/alerts/{id}", get(get_alert_short_alias))
        .route(
            "/alerts/{id}/acknowledge",
            post(acknowledge_alert_short_alias),
        )
        .route("/alerts/statistics", get(alert_statistics_short_alias))
        .route("/alerts/summary", get(get_alert_summary))
        .route("/alerts/by-warehouse", get(get_alerts_by_warehouse))
        .route("/inventory-alerts", get(list_alerts))
        .route("/inventory-alerts/statistics", get(get_alert_statistics))
        .route("/inventory-alerts/{id}", get(get_alert))
        .route(
            "/inventory-alerts/{id}/acknowledge",
            post(acknowledge_alert),
        )
        .route(
            "/inventory-alerts/rules",
            get(list_alert_rules).post(create_alert_rule),
        )
        .route(
            "/inventory-alerts/rules/{id}",
            get(get_alert_rule)
                .put(update_alert_rule)
                .delete(delete_alert_rule),
        )
        .route("/inventory-alerts/records", get(list_alert_records))
        .route("/inventory-alerts/records/{id}", get(get_alert_record))
        .route(
            "/inventory-alerts/records/{id}/confirm",
            post(confirm_alert_record),
        )
}

// ===== 预警计算口径 =====
//
// 预警不是一张表，而是按 wms.inventory 实时算出来的虚拟对象：
// 类型 / 阈值 / 偏差 / 严重度四段 CASE 在列表、详情、汇总里必须完全一致，改动需同步。
// 注：sqlx 0.9 的 query() 只接受 &'static str（SqlSafeStr），无法用 format! 拼装模板，
// 因此每条语句保留完整字面量。

/// ILIKE 元字符转义：搜索词里的 % / _ / \ 会被当成通配符。
fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 搜索词 → ILIKE 模式串：trim + 转义；空串返回 None，表示不过滤。
fn like_pattern(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(format!("%{}%", escape_like(trimmed)))
    }
}

/// 页码下界固定为 1。
fn normalize_page(raw: Option<i64>) -> i64 {
    raw.unwrap_or(1).max(1)
}

/// 每页条数夹在 1..=100：0 会退化成 LIMIT 0，负数会被 PG 直接拒绝成 500。
fn normalize_page_size(raw: Option<i64>) -> i64 {
    raw.unwrap_or(20).clamp(1, 100)
}

/// 预警规则与记录表允许的 alert_type（与实时计算口径保持一致）。
pub(crate) const ALERT_TYPES: [&str; 5] = [
    "below_min",
    "above_max",
    "reorder_needed",
    "out_of_stock",
    "expiry",
];

/// 严重度枚举。
pub(crate) const SEVERITIES: [&str; 3] = ["critical", "warning", "info"];

/// 枚举字段归一：trim + 小写后必须落在允许集合内，否则给出可读的 400 文案。
pub(crate) fn normalize_choice(raw: &str, allowed: &[&str], field: &str) -> Result<String, String> {
    let value = raw.trim().to_ascii_lowercase();
    if allowed.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(format!(
            "{field} 取值非法：{}，可选 {}",
            raw,
            allowed.join("/")
        ))
    }
}

/// 可选文本归一：trim 后空串视为未填，避免 "" 与 NULL 混用。
fn normalize_optional_text(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 阈值校验：必须是有限数值且非负（NaN 参与比较恒假，负数阈值无业务含义）。
fn validate_threshold(value: f64) -> Result<f64, String> {
    if !value.is_finite() {
        Err("阈值必须是有限数值".to_string())
    } else if value < 0.0 {
        Err("阈值不能为负数".to_string())
    } else {
        Ok(value)
    }
}
/// NUMERIC 列 → Option<f64>：列缺失或为 NULL 都返回 None，不 panic。
fn opt_decimal(row: &sqlx::postgres::PgRow, col: &str) -> Option<f64> {
    row.try_get::<Option<bigdecimal::BigDecimal>, _>(col)
        .ok()
        .flatten()
        .map(big_decimal_to_f64_non_opt)
}

/// 预警行 → 响应对象。id 取 inventory_id：预警是实时算出来的虚拟对象，没有独立主键，
/// 原实现每次请求 Uuid::new_v4()，前端拿返回的 id 调详情 / 确认必然 404。
fn alert_row_to_alert(row: &sqlx::postgres::PgRow) -> InventoryAlert {
    let now = Utc::now();
    let inventory_id = row
        .try_get::<Uuid, _>("inventory_id")
        .unwrap_or_else(|_| Uuid::nil());
    InventoryAlert {
        id: inventory_id,
        inventory_id,
        material_code: row
            .try_get::<String, _>("material_code")
            .unwrap_or_default(),
        material_name: row
            .try_get::<String, _>("material_name")
            .unwrap_or_default(),
        warehouse_id: row
            .try_get::<Option<Uuid>, _>("warehouse_id")
            .ok()
            .flatten(),
        warehouse_name: row
            .try_get::<Option<String>, _>("warehouse_name")
            .ok()
            .flatten()
            .filter(|s| !s.is_empty()),
        location_id: row.try_get::<Option<Uuid>, _>("location_id").ok().flatten(),
        location_code: row
            .try_get::<Option<String>, _>("location_code")
            .ok()
            .flatten()
            .filter(|s| !s.is_empty()),
        alert_type: row
            .try_get::<Option<String>, _>("alert_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        current_quantity: big_decimal_to_f64(
            row.try_get::<Option<bigdecimal::BigDecimal>, _>("current_quantity")
                .ok()
                .flatten(),
        ),
        threshold_value: opt_decimal(row, "threshold_value"),
        deviation_quantity: opt_decimal(row, "deviation_quantity"),
        severity: row
            .try_get::<Option<String>, _>("severity")
            .ok()
            .flatten()
            .unwrap_or_default(),
        // 实时预警没有可写的确认位，状态恒为 pending（确认只落审计日志）。
        status: "pending".to_string(),
        remarks: None,
        created_at: now,
        updated_at: now,
    }
}

/// 预警汇总的唯一口径：统计接口与汇总接口都走这里，避免同一个数在两处不一致。
async fn load_alert_summary(
    txn: &mut sqlx::PgConnection,
    tenant_id: Uuid,
) -> Result<AlertSummary, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT
            COUNT(*)::bigint AS total_alerts,
            COUNT(*) FILTER (WHERE i.quantity <= 0 OR (i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5))::bigint AS critical_count,
            COUNT(*) FILTER (WHERE i.quantity > 0 AND (i.min_quantity IS NULL OR i.quantity >= i.min_quantity * 0.5) AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity)))::bigint AS warning_count,
            COUNT(*) FILTER (WHERE i.quantity > 0 AND (i.min_quantity IS NULL OR i.quantity >= i.min_quantity) AND (i.max_quantity IS NULL OR i.quantity <= i.max_quantity) AND (i.reorder_point IS NULL OR i.quantity > i.reorder_point))::bigint AS info_count,
            COUNT(*) FILTER (WHERE i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity)::bigint AS below_min_count,
            COUNT(*) FILTER (WHERE i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity)::bigint AS above_max_count,
            COUNT(*) FILTER (WHERE i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point AND (i.min_quantity IS NULL OR i.quantity >= i.min_quantity))::bigint AS reorder_count,
            COUNT(*) FILTER (WHERE i.expiry_date IS NOT NULL AND i.expiry_date <= CURRENT_DATE + 30)::bigint AS expiry_count,
            COUNT(*) FILTER (WHERE i.quantity <= 0)::bigint AS out_of_stock_count
        FROM wms.inventory i
        WHERE i.deleted_at IS NULL
          AND i.tenant_id = $1::uuid
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)"#
    ))
    .bind(tenant_id)
    .fetch_one(txn)
    .await?;
    Ok(AlertSummary {
        total_alerts: row.try_get::<i64, _>("total_alerts")?,
        critical_count: row.try_get::<i64, _>("critical_count")?,
        warning_count: row.try_get::<i64, _>("warning_count")?,
        info_count: row.try_get::<i64, _>("info_count")?,
        below_min_count: row.try_get::<i64, _>("below_min_count")?,
        above_max_count: row.try_get::<i64, _>("above_max_count")?,
        reorder_count: row.try_get::<i64, _>("reorder_count")?,
        expiry_count: row.try_get::<i64, _>("expiry_count")?,
        out_of_stock_count: row.try_get::<i64, _>("out_of_stock_count")?,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts",
    responses(
        (status = 200, description = "list_alerts OK")
    ),
    tag = "WMS/inventory-alerts"
)]
/// 获取库存预警列表
pub async fn list_alerts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().and_then(like_pattern);
    let alert_type = params
        .alert_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let severity = params
        .severity
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let warehouse_id = params.warehouse_id;
    let status = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");

    // 实时预警没有状态位，只有 pending：要求其他状态时如实返回空页，
    // 而不是无视参数把 pending 全量返回（原实现完全忽略 status）。
    if let Some(status) = status {
        if status != "pending" {
            return ApiResponse::success(
                serde_json::json!({
                    "alerts": Vec::<InventoryAlert>::new(),
                    "total": 0,
                    "page": page,
                    "page_size": page_size
                }),
                "获取库存预警列表成功",
            );
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT i.id AS inventory_id,
               i.material_code AS material_code,
               i.material_name AS material_name,
               i.warehouse_id AS warehouse_id,
               COALESCE(w.warehouse_name, '') AS warehouse_name,
               i.location_id AS location_id,
               COALESCE(l.location_code, '') AS location_code,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max' WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed' WHEN i.quantity <= 0 THEN 'out_of_stock' ELSE NULL END AS alert_type,
               i.quantity AS current_quantity,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.max_quantity WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN i.reorder_point ELSE NULL END AS threshold_value,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity - i.quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.quantity - i.max_quantity ELSE NULL END AS deviation_quantity,
               CASE WHEN i.quantity <= 0 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning' ELSE 'info' END AS severity
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id AND w.deleted_at IS NULL
        LEFT JOIN wms.locations l ON i.location_id = l.id AND l.deleted_at IS NULL
        WHERE i.deleted_at IS NULL
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)
          AND ($1::text IS NULL OR i.material_name ILIKE $1 OR i.material_code ILIKE $1)
          AND ($2::text IS NULL OR (CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max' WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed' WHEN i.quantity <= 0 THEN 'out_of_stock' ELSE NULL END) = $2)
          AND ($3::text IS NULL OR (CASE WHEN i.quantity <= 0 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning' ELSE 'info' END) = $3)
          AND ($4::uuid IS NULL OR i.warehouse_id = $4)
          AND i.tenant_id = $7::uuid
        ORDER BY CASE WHEN i.quantity <= 0 THEN 0 WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 1 WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 2 ELSE 3 END, i.material_name, i.id
        LIMIT $5 OFFSET $6"#
    ))
    .bind(&search_pattern)
    .bind(alert_type)
    .bind(severity)
    .bind(warehouse_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            // 预警是按 wms.inventory 现算出来的视图，没有独立主键；
            // id 必须等于 inventory_id，否则拿列表里的 id 调详情接口必 404。
            let mut alerts: Vec<InventoryAlert> = rows.iter().map(alert_row_to_alert).collect();

            // 派生行的 status 在 SQL 里恒为 pending，确认结果落在
            // wms.inventory_alert_records，这里按 (inventory_id, alert_type) 回写。
            apply_confirmed_status(&mut alerts, &mut **txn).await;

            // total 必须是过滤后的真实行数：原实现取 alerts.len()，分页时恒等于当页条数。
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"SELECT COUNT(*)
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id AND w.deleted_at IS NULL
        LEFT JOIN wms.locations l ON i.location_id = l.id AND l.deleted_at IS NULL
        WHERE i.deleted_at IS NULL
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)
          AND ($1::text IS NULL OR i.material_name ILIKE $1 OR i.material_code ILIKE $1)
          AND ($2::text IS NULL OR (CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max' WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed' WHEN i.quantity <= 0 THEN 'out_of_stock' ELSE NULL END) = $2)
          AND ($3::text IS NULL OR (CASE WHEN i.quantity <= 0 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning' ELSE 'info' END) = $3)
          AND ($4::uuid IS NULL OR i.warehouse_id = $4)
          AND i.tenant_id = $5::uuid"#
            ))
            .bind(&search_pattern)
            .bind(alert_type)
            .bind(severity)
            .bind(warehouse_id)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计库存预警总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取库存预警列表失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "alerts": alerts,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取库存预警列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库存预警列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存预警列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_alert OK")
    ),
    tag = "WMS/inventory-alerts"
)]
/// 获取单个预警详情（id 为 inventory_id）
pub async fn get_alert(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<InventoryAlert> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 原实现既不判 deleted_at，也不判是否真的处于预警状态：任何库存 id 都能拿到一条「预警」。
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT i.id AS inventory_id,
               i.material_code AS material_code,
               i.material_name AS material_name,
               i.warehouse_id AS warehouse_id,
               COALESCE(w.warehouse_name, '') AS warehouse_name,
               i.location_id AS location_id,
               COALESCE(l.location_code, '') AS location_code,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max' WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed' WHEN i.quantity <= 0 THEN 'out_of_stock' ELSE NULL END AS alert_type,
               i.quantity AS current_quantity,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.max_quantity WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN i.reorder_point ELSE NULL END AS threshold_value,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity - i.quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.quantity - i.max_quantity ELSE NULL END AS deviation_quantity,
               CASE WHEN i.quantity <= 0 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning' ELSE 'info' END AS severity
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id AND w.deleted_at IS NULL
        LEFT JOIN wms.locations l ON i.location_id = l.id AND l.deleted_at IS NULL
        WHERE i.deleted_at IS NULL AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0) AND i.id = $1 AND i.tenant_id = $2::uuid"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => {
            let mut alert = alert_row_to_alert(&row);
            apply_confirmed_status(std::slice::from_mut(&mut alert), &mut **txn).await;
            ApiResponse::success(alert, "获取预警详情成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("预警不存在".to_string())),
        Err(e) => {
            tracing::error!("获取预警详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取预警详情失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/{id}/acknowledge",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "acknowledge_alert OK")
    ),
    tag = "WMS/inventory-alerts"
)]
/// 确认预警（id 为 inventory_id；实时预警没有状态位，确认只落审计）
pub async fn acknowledge_alert(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let operator_id = Uuid::parse_str(&claims.sub).ok();
    let now = Utc::now();

    // 确认预警必须真的落库：此前只 `SELECT COUNT(*) FROM wms.inventory` 看一眼
    // 库存存不存在就返回「预警已确认」，全仓没有任何 INSERT 到
    // wms.inventory_alert_records，刷新后预警回到 pending。
    let inserted = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inventory_alert_records (
            id, tenant_id, organization_id, org_id, inventory_id,
            material_code, material_name, warehouse_id, warehouse_name,
            location_id, location_code, alert_type, severity,
            current_quantity, threshold_value, deviation_quantity,
            status, remarks, created_by, updated_by, created_at, updated_at
        )
        SELECT gen_random_uuid(), i.tenant_id,
               COALESCE(i.organization_id, i.org_id, $2::uuid),
               COALESCE(i.org_id, i.organization_id, $2::uuid),
               i.id, i.material_code::varchar(100), i.material_name::varchar(255),
               i.warehouse_id, w.warehouse_name, i.location_id, l.location_code,
               CASE
                   WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min'
                   WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max'
                   WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed'
                   WHEN i.quantity <= 0 THEN 'out_of_stock'
                   ELSE 'below_min'
               END,
               CASE
                   WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical'
                   WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning'
                   WHEN i.quantity <= 0 THEN 'critical'
                   WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning'
                   ELSE 'info'
               END,
               i.quantity,
               CASE
                   WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity
                   WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.max_quantity
                   WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN i.reorder_point
                   ELSE NULL
               END,
               CASE
                   WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity - i.quantity
                   WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.quantity - i.max_quantity
                   ELSE NULL
               END,
               'confirmed', $3, $4, $4, $5, $5
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON w.id = i.warehouse_id
        LEFT JOIN wms.locations l ON l.id = i.location_id
        WHERE i.id = $1 AND i.tenant_id = $2 AND i.deleted_at IS NULL
          -- 幂等：同一库存 + 同一预警类型已经确认过一次就不再插新行，
          -- 否则每点一次「确认」都会在 inventory_alert_records 里多一行无界累积。
          AND NOT EXISTS (
              SELECT 1 FROM wms.inventory_alert_records r
              WHERE r.tenant_id = i.tenant_id
                AND r.inventory_id = i.id
                AND r.deleted_at IS NULL
                AND r.alert_type = CASE
                        WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min'
                        WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max'
                        WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed'
                        WHEN i.quantity <= 0 THEN 'out_of_stock'
                        ELSE 'below_min'
                    END
          )
        RETURNING id
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind("人工确认预警")
    .bind(operator_id)
    .bind(now)
    .fetch_optional(&mut **txn)
    .await;

    match inserted {
        Ok(Some(record_id)) => {
            log_audit_event(
                &state.db,
                "acknowledge".to_string(),
                "inventory_alert".to_string(),
                Some(id),
                None,
                None,
                None,
                None,
                None,
                "success".to_string(),
                None,
                &headers,
            )
            .await;

            ApiResponse::success(
                serde_json::json!({"id": id, "record_id": record_id}),
                "预警已确认",
            )
        }
        // 走到 None 有两种可能：库存不存在（404），或同一库存同一预警类型此前已确认过
        // （幂等命中，应回成功而不是 404）。补一次存在性判定把两者分开。
        Ok(None) => {
            let exists = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
                "wms",
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM wms.inventory
                    WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
                )
                "#
            ))
            .bind(id)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;

            match exists {
                Ok(true) => ApiResponse::success(
                    serde_json::json!({"id": id, "record_id": null, "deduplicated": true}),
                    "预警此前已确认，本次未重复记录",
                ),
                Ok(false) => {
                    ApiResponse::from(TopemsError::ResourceNotFound("预警不存在".to_string()))
                }
                Err(e) => {
                    tracing::error!("确认预警存在性判定失败: {}", e);
                    ApiResponse::from(TopemsError::Internal("确认预警失败".to_string()))
                }
            }
        }
        Err(e) => {
            tracing::error!("确认预警失败: {}", e);
            ApiResponse::from(TopemsError::Internal("确认预警失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/statistics",
    responses(
        (status = 200, description = "get_alert_statistics OK")
    ),
    tag = "WMS/inventory-alerts"
)]
/// 获取预警统计信息
pub async fn get_alert_statistics(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 原实现把 critical/warning/info/above_max/reorder/expiry/out_of_stock 在 SQL 里写死 0，
    // 且 total 取的是 below_min_count；现在与 /alerts/summary 共用同一份口径。
    let summary = match load_alert_summary(&mut **txn, tenant_id).await {
        Ok(summary) => summary,
        Err(e) => {
            tracing::error!("获取预警汇总失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取预警统计失败".to_string()));
        }
    };

    let alerts_by_warehouse: Vec<WarehouseAlertCount> = match sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT i.warehouse_id AS warehouse_id,
                  COALESCE(w.warehouse_name, '') AS warehouse_name,
                  COUNT(*)::bigint AS alert_count
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id AND w.deleted_at IS NULL
        LEFT JOIN wms.locations l ON i.location_id = l.id AND l.deleted_at IS NULL
        WHERE i.deleted_at IS NULL
          AND i.tenant_id = $1::uuid
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)
        GROUP BY i.warehouse_id, w.warehouse_name
        ORDER BY COUNT(*) DESC, i.warehouse_id"#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| WarehouseAlertCount {
                warehouse_id: r.try_get::<Option<Uuid>, _>("warehouse_id").ok().flatten(),
                warehouse_name: r
                    .try_get::<Option<String>, _>("warehouse_name")
                    .ok()
                    .flatten()
                    .filter(|s| !s.is_empty()),
                alert_count: r.try_get::<i64, _>("alert_count").unwrap_or(0),
            })
            .collect(),
        Err(e) => {
            tracing::warn!("预警按仓库统计失败，降级为空列表: {}", e);
            vec![]
        }
    };

    let alerts_by_material: Vec<MaterialAlertCount> = match sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT i.material_code AS material_code,
                  i.material_name AS material_name,
                  COUNT(*)::bigint AS alert_count
        FROM wms.inventory i
        WHERE i.deleted_at IS NULL
          AND i.tenant_id = $1::uuid
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)
        GROUP BY i.material_code, i.material_name
        ORDER BY COUNT(*) DESC, i.material_code
        LIMIT 10"#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| MaterialAlertCount {
                material_code: r.try_get::<String, _>("material_code").unwrap_or_default(),
                material_name: r.try_get::<String, _>("material_name").unwrap_or_default(),
                alert_count: r.try_get::<i64, _>("alert_count").unwrap_or(0),
            })
            .collect(),
        Err(e) => {
            tracing::warn!("预警按物料统计失败，降级为空列表: {}", e);
            vec![]
        }
    };

    ApiResponse::success(
        serde_json::json!({
            "summary": summary,
            "alerts_by_warehouse": alerts_by_warehouse,
            "alerts_by_material": alerts_by_material
        }),
        "获取预警统计成功",
    )
}

/// 获取预警汇总（简化版）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/alerts/summary",
    tag = "inventory_alert",
    operation_id = "get_alert_summary",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alert_summary(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AlertSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let summary = match load_alert_summary(&mut **txn, tenant_id).await {
        Ok(summary) => summary,
        Err(e) => {
            tracing::error!("获取预警汇总失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取预警汇总失败".to_string()));
        }
    };

    // P3 事件驱动规范化：查询预警汇总时异步触发低库存事件发布，
    // 通知 SCM（补货计划）/Portal（用户提醒）。事件消费者需做幂等处理。
    if summary.total_alerts > 0 {
        let db = state.db.clone();
        let publisher = state.event_publisher.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::event_handlers::emit_low_stock_alerts(&db, &publisher).await {
                tracing::warn!("[wms] 触发 WmsInventoryLowStock 事件发布失败: {}", e);
            }
        });
    }

    ApiResponse::success(summary, "获取预警汇总成功")
}

/// 按仓库获取预警列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/alerts/by-warehouse",
    tag = "inventory_alert",
    operation_id = "get_alerts_by_warehouse",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alerts_by_warehouse(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let warehouse_id = params.warehouse_id;
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT i.id AS inventory_id,
               i.material_code AS material_code,
               i.material_name AS material_name,
               i.warehouse_id AS warehouse_id,
               COALESCE(w.warehouse_name, '') AS warehouse_name,
               i.location_id AS location_id,
               COALESCE(l.location_code, '') AS location_code,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'above_max' WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed' WHEN i.quantity <= 0 THEN 'out_of_stock' ELSE NULL END AS alert_type,
               i.quantity AS current_quantity,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.max_quantity WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN i.reorder_point ELSE NULL END AS threshold_value,
               CASE WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN i.min_quantity - i.quantity WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN i.quantity - i.max_quantity ELSE NULL END AS deviation_quantity,
               CASE WHEN i.quantity <= 0 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical' WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning' WHEN i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity THEN 'warning' ELSE 'info' END AS severity
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id AND w.deleted_at IS NULL
        LEFT JOIN wms.locations l ON i.location_id = l.id AND l.deleted_at IS NULL
        WHERE i.deleted_at IS NULL
          AND ((i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity) OR (i.max_quantity IS NOT NULL AND i.quantity > i.max_quantity) OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point) OR i.quantity <= 0)
          AND ($1::uuid IS NULL OR i.warehouse_id = $1)
          AND i.tenant_id = $2::uuid
        ORDER BY CASE WHEN i.quantity <= 0 THEN 0 WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 1 WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 2 ELSE 3 END, i.material_name, i.id"#
    ))
    .bind(warehouse_id)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let mut alerts: Vec<InventoryAlert> = rows.iter().map(alert_row_to_alert).collect();

            apply_confirmed_status(&mut alerts, &mut **txn).await;

            let total = i64::try_from(alerts.len()).unwrap_or(i64::MAX);

            ApiResponse::success(
                serde_json::json!({
                    "alerts": alerts,
                    "total": total
                }),
                "获取仓库预警列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取仓库预警列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取仓库预警列表失败".to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InventoryAlertRule {
    pub id: Uuid,
    pub rule_name: String,
    pub alert_type: String,
    pub warehouse_id: Option<Uuid>,
    pub material_code: Option<String>,
    pub threshold_value: f64,
    pub severity: String,
    pub enabled: bool,
    pub remarks: Option<String>,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateAlertRuleRequest {
    pub rule_name: String,
    pub alert_type: String,
    pub warehouse_id: Option<Uuid>,
    pub material_code: Option<String>,
    pub threshold_value: f64,
    pub severity: String,
    pub enabled: Option<bool>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateAlertRuleRequest {
    pub rule_name: Option<String>,
    pub alert_type: Option<String>,
    pub threshold_value: Option<f64>,
    pub severity: Option<String>,
    pub enabled: Option<bool>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/rules",
    responses(
        (status = 200, description = "list_alert_rules OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn list_alert_rules(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1) * page_size;
    // 搜索词 trim + 转义：原实现直接 format!("%{}%")，% / _ 会被当通配符。
    let search_pattern = params.search.as_deref().and_then(like_pattern);
    let alert_type = params
        .alert_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, rule_name, alert_type, warehouse_id, material_code,
               threshold_value::float8, severity, enabled, remarks, created_at, updated_at
        FROM wms.inventory_alert_rules
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR rule_name ILIKE $1)
          AND ($2::text IS NULL OR alert_type = $2)
          AND tenant_id = $5::uuid
        ORDER BY created_at DESC, id
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(alert_type)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rules) => {
            // COUNT 失败必须报错：原实现 unwrap_or_else(|_| 0) 会把「查不到」伪装成「没有数据」。
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inventory_alert_rules
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR rule_name ILIKE $1)
                  AND ($2::text IS NULL OR alert_type = $2)
                  AND tenant_id = $3::uuid
                "#
            ))
            .bind(&search_pattern)
            .bind(alert_type)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计预警规则总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取预警规则列表失败".to_string(),
                    ));
                }
            };

            let rules_json: Vec<serde_json::Value> = rules
                .iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.try_get::<Uuid, _>("id").ok(),
                        "rule_name": row.try_get::<String, _>("rule_name").ok(),
                        "alert_type": row.try_get::<String, _>("alert_type").ok(),
                        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                        "material_code": row.try_get::<Option<String>, _>("material_code").ok(),
                        "threshold_value": row.try_get::<f64, _>("threshold_value").ok(),
                        "severity": row.try_get::<String, _>("severity").ok(),
                        "enabled": row.try_get::<bool, _>("enabled").ok(),
                        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
                    })
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "rules": rules_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取预警规则列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取预警规则列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取预警规则列表失败".to_string()))
        }
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/rules",
    responses(
        (status = 200, description = "create_alert_rule OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn create_alert_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateAlertRuleRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 入参校验：原实现不校验任何字段，空规则名 / 非法枚举 / NaN 阈值会直接落库。
    let rule_name = match normalize_optional_text(Some(req.rule_name.as_str())) {
        Some(name) => name,
        None => return ApiResponse::bad_request("规则名称不能为空"),
    };
    let alert_type = match normalize_choice(&req.alert_type, &ALERT_TYPES, "alert_type") {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let severity = match normalize_choice(&req.severity, &SEVERITIES, "severity") {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let threshold_value = match validate_threshold(req.threshold_value) {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let material_code = normalize_optional_text(req.material_code.as_deref());
    let remarks = normalize_optional_text(req.remarks.as_deref());

    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Uuid = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    // 规则组织：指定仓库取仓库组织，未指定仓库回落租户；仓库不存在 409。
    let org_id = match req.warehouse_id {
        Some(warehouse_id) => {
            let lookup = {
                let mut scope = match wms_db(&state.db).scope_with(txn).await {
                    Ok(scope) => scope,
                    Err(e) => {
                        tracing::error!("建立 RLS 事务作用域失败: {}", e);
                        return ApiResponse::from(TopemsError::Internal(
                            "创建预警规则失败".to_string(),
                        ));
                    }
                };
                sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
                    "wms",
                    r#"SELECT org_id FROM wms.warehouses
                       WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
                ))
                .bind(warehouse_id)
                .bind(tenant_id)
                .fetch_optional(&mut scope)
                .await
            };
            match lookup {
                Ok(Some(Some(v))) => v,
                Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法创建预警规则"),
                Ok(None) => return ApiResponse::conflict("仓库不存在，无法创建预警规则"),
                Err(e) => {
                    tracing::error!("查询仓库组织失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "创建预警规则失败".to_string(),
                    ));
                }
            }
        }
        None => tenant_id,
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inventory_alert_rules (id, rule_name, alert_type, warehouse_id,
                                               material_code, threshold_value, severity,
                                               enabled, remarks, created_at, updated_at, tenant_id,
                                               organization_id, org_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12, $13)
        RETURNING id, rule_name, alert_type, warehouse_id, material_code,
                  threshold_value::float8, severity, enabled, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&rule_name)
    .bind(&alert_type)
    .bind(req.warehouse_id)
    .bind(&material_code)
    .bind(threshold_value)
    .bind(&severity)
    .bind(req.enabled.unwrap_or(true))
    .bind(&remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => {
            let rule_json = serde_json::json!({
                "id": row.try_get::<Uuid, _>("id").ok(),
                "rule_name": row.try_get::<String, _>("rule_name").ok(),
                "alert_type": row.try_get::<String, _>("alert_type").ok(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "material_code": row.try_get::<Option<String>, _>("material_code").ok(),
                "threshold_value": row.try_get::<f64, _>("threshold_value").ok(),
                "severity": row.try_get::<String, _>("severity").ok(),
                "enabled": row.try_get::<bool, _>("enabled").ok(),
                "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
            });
            (
                ApiResponse::success(rule_json.clone(), "预警规则创建成功"),
                "success",
                None,
                Some(rule_json),
            )
        }
        Err(e) => {
            tracing::error!("创建预警规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建预警规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "inventory_alert_rule".to_string(),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/rules/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_alert_rule OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn get_alert_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result =
        sqlx::query(only_own_schema_query!("wms", "SELECT id, tenant_id, warehouse_id, rule_name, alert_type, material_code, threshold_value::float8, severity, enabled, remarks, created_at, updated_at FROM wms.inventory_alert_rules WHERE deleted_at IS NULL AND id = $1"))
            .bind(id)
            .fetch_optional(&mut **txn)
            .await;

    match result {
        Ok(Some(row)) => {
            let rule_json = serde_json::json!({
                "id": row.try_get::<Uuid, _>("id").ok(),
                "rule_name": row.try_get::<String, _>("rule_name").ok(),
                "alert_type": row.try_get::<String, _>("alert_type").ok(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "material_code": row.try_get::<Option<String>, _>("material_code").ok(),
                "threshold_value": row.try_get::<f64, _>("threshold_value").ok(),
                "severity": row.try_get::<String, _>("severity").ok(),
                "enabled": row.try_get::<bool, _>("enabled").ok(),
                "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
            });
            ApiResponse::success(rule_json, "获取预警规则成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("预警规则不存在".to_string())),
        Err(e) => {
            tracing::error!("获取预警规则失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取预警规则失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/rules/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "update_alert_rule OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn update_alert_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateAlertRuleRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 部分更新同样要校验：空串不能把规则名 / 枚举写成 ""，阈值不能是 NaN 或负数。
    let rule_name = match normalize_optional_text(req.rule_name.as_deref()) {
        Some(name) => Some(name),
        None if req.rule_name.is_some() => return ApiResponse::bad_request("规则名称不能为空"),
        None => None,
    };
    let alert_type = match req.alert_type.as_deref() {
        Some(raw) => match normalize_choice(raw, &ALERT_TYPES, "alert_type") {
            Ok(value) => Some(value),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let severity = match req.severity.as_deref() {
        Some(raw) => match normalize_choice(raw, &SEVERITIES, "severity") {
            Ok(value) => Some(value),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let threshold_value = match req.threshold_value {
        Some(raw) => match validate_threshold(raw) {
            Ok(value) => Some(value),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    // 备注传空串表示清空（对应 SQL 的 NULLIF），传 null / 不传表示保持原值。
    let remarks = req.remarks.as_deref().map(str::trim).map(str::to_string);

    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inventory_alert_rules SET
            rule_name = COALESCE($2, rule_name),
            alert_type = COALESCE($3, alert_type),
            threshold_value = COALESCE($4, threshold_value),
            severity = COALESCE($5, severity),
            enabled = COALESCE($6, enabled),
            remarks = CASE WHEN $7::text IS NULL THEN remarks ELSE NULLIF($7, '') END,
            updated_at = $8
        WHERE id = $1 AND deleted_at IS NULL
        RETURNING id, rule_name, alert_type, warehouse_id, material_code,
                  threshold_value::float8, severity, enabled, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(rule_name)
    .bind(alert_type)
    .bind(threshold_value)
    .bind(severity)
    .bind(req.enabled)
    .bind(remarks)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => {
            let rule_json = serde_json::json!({
                "id": row.try_get::<Uuid, _>("id").ok(),
                "rule_name": row.try_get::<String, _>("rule_name").ok(),
                "alert_type": row.try_get::<String, _>("alert_type").ok(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "material_code": row.try_get::<Option<String>, _>("material_code").ok(),
                "threshold_value": row.try_get::<f64, _>("threshold_value").ok(),
                "severity": row.try_get::<String, _>("severity").ok(),
                "enabled": row.try_get::<bool, _>("enabled").ok(),
                "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
            });
            (
                ApiResponse::success(rule_json.clone(), "预警规则更新成功"),
                "success",
                None,
                Some(rule_json),
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::from(TopemsError::ResourceNotFound("预警规则不存在".to_string())),
            "error",
            Some("预警规则不存在".to_string()),
            None,
        ),
        Err(e) => {
            tracing::error!("更新预警规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("更新预警规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "inventory_alert_rule".to_string(),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/rules/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "delete_alert_rule OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn delete_alert_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.inventory_alert_rules SET deleted_at = NOW()
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "预警规则删除成功"),
                "success",
                None,
                Some(serde_json::json!({ "rows_affected": r.rows_affected() })),
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("预警规则不存在".to_string())),
            "error",
            Some("预警规则不存在".to_string()),
            None,
        ),
        Err(e) => {
            tracing::error!("删除预警规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除预警规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "inventory_alert_rule".to_string(),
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

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/records",
    responses(
        (status = 200, description = "list_alert_records OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn list_alert_records(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1) * page_size;
    // 过滤值统一 trim；"all" 视为不过滤（前端「全部」选项会原样传上来）。
    let alert_type = params
        .alert_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let severity = params
        .severity
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let status = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, inventory_id, material_code, material_name, warehouse_id, warehouse_name,
               location_id, location_code, alert_type, current_quantity::float8,
               threshold_value::float8, deviation_quantity::float8, severity, status, remarks,
               created_at, updated_at
        FROM wms.inventory_alert_records
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR alert_type = $1)
          AND ($2::text IS NULL OR severity = $2)
          AND ($3::text IS NULL OR status = $3)
          AND ($4::uuid IS NULL OR warehouse_id = $4)
          AND tenant_id = $7::uuid
        ORDER BY created_at DESC, id
        LIMIT $5 OFFSET $6
        "#
    ))
    .bind(alert_type)
    .bind(severity)
    .bind(status)
    .bind(params.warehouse_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(records) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inventory_alert_records
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR alert_type = $1)
                  AND ($2::text IS NULL OR severity = $2)
                  AND ($3::text IS NULL OR status = $3)
                  AND ($4::uuid IS NULL OR warehouse_id = $4)
                  AND tenant_id = $5::uuid
                "#
            ))
            .bind(alert_type)
            .bind(severity)
            .bind(status)
            .bind(params.warehouse_id)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计预警记录总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取预警记录列表失败".to_string(),
                    ));
                }
            };

            let records_json: Vec<serde_json::Value> = records
                .iter()
                .map(|row| serde_json::json!({
                    "id": row.try_get::<Uuid, _>("id").ok(),
                    "inventory_id": row.try_get::<Option<Uuid>, _>("inventory_id").ok(),
                    "material_code": row.try_get::<String, _>("material_code").ok(),
                    "material_name": row.try_get::<String, _>("material_name").ok(),
                    "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                    "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
                    "location_id": row.try_get::<Option<Uuid>, _>("location_id").ok(),
                    "location_code": row.try_get::<Option<String>, _>("location_code").ok(),
                    "alert_type": row.try_get::<String, _>("alert_type").ok(),
                    "current_quantity": row.try_get::<Option<f64>, _>("current_quantity").ok().flatten(),
                    "threshold_value": row.try_get::<Option<f64>, _>("threshold_value").ok(),
                    "deviation_quantity": row.try_get::<Option<f64>, _>("deviation_quantity").ok(),
                    "severity": row.try_get::<String, _>("severity").ok(),
                    "status": row.try_get::<String, _>("status").ok(),
                    "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                    "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                    "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
                }))
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "records": records_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取预警记录列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取预警记录列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取预警记录列表失败".to_string()))
        }
    }
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/records/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_alert_record OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn get_alert_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query(only_own_schema_query!("wms", "SELECT id, inventory_id, material_code, material_name, warehouse_id, warehouse_name, location_id, location_code, alert_type, current_quantity::float8, threshold_value::float8, deviation_quantity::float8, severity, status, remarks, created_at, updated_at FROM wms.inventory_alert_records WHERE id = $1 AND deleted_at IS NULL"))
        .bind(id)
        .fetch_optional(&mut **txn)
        .await;

    match result {
        Ok(Some(row)) => {
            let record_json = serde_json::json!({
                "id": row.try_get::<Uuid, _>("id").ok(),
                "inventory_id": row.try_get::<Option<Uuid>, _>("inventory_id").ok(),
                "material_code": row.try_get::<String, _>("material_code").ok(),
                "material_name": row.try_get::<String, _>("material_name").ok(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
                "location_id": row.try_get::<Option<Uuid>, _>("location_id").ok(),
                "location_code": row.try_get::<Option<String>, _>("location_code").ok(),
                "alert_type": row.try_get::<String, _>("alert_type").ok(),
                "current_quantity": row.try_get::<Option<f64>, _>("current_quantity").ok().flatten(),
                "threshold_value": row.try_get::<Option<f64>, _>("threshold_value").ok(),
                "deviation_quantity": row.try_get::<Option<f64>, _>("deviation_quantity").ok(),
                "severity": row.try_get::<String, _>("severity").ok(),
                "status": row.try_get::<String, _>("status").ok(),
                "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
            });
            ApiResponse::success(record_json, "获取预警记录成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("预警记录不存在".to_string())),
        Err(e) => {
            tracing::error!("获取预警记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取预警记录失败".to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ConfirmAlertRecordRequest {
    pub notes: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:alert:read"])),
    path = "/api/wms/inventory-alerts/records/{id}/confirm",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "confirm_alert_record OK")
    ),
    tag = "WMS/inventory-alerts"
)]
pub async fn confirm_alert_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ConfirmAlertRecordRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inventory_alert_records SET
            status = 'confirmed',
            remarks = COALESCE(remarks || ' | ' || $2, $2),
            updated_at = $3
        WHERE id = $1 AND deleted_at IS NULL AND status <> 'confirmed'
        RETURNING *
        "#
    ))
    .bind(id)
    // 备注归一：空白备注落成 "已确认"，避免写出 " | " 这样的空尾巴。
    .bind(match normalize_optional_text(req.notes.as_deref()) {
        Some(notes) => notes,
        None => "已确认".to_string(),
    })
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => {
            let record_json = serde_json::json!({
                "id": row.try_get::<Uuid, _>("id").ok(),
                "status": row.try_get::<String, _>("status").ok(),
                "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
            });
            (
                ApiResponse::success(record_json.clone(), "预警记录已确认"),
                "success",
                None,
                Some(record_json),
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "预警记录不存在或已确认".to_string(),
            )),
            "error",
            Some("预警记录不存在或已确认".to_string()),
            None,
        ),
        Err(e) => {
            tracing::error!("确认预警记录失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("确认预警记录失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "confirm".to_string(),
        "inventory_alert_record".to_string(),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_choice_rejects_unknown_values() {
        assert_eq!(
            normalize_choice("  Critical ", &SEVERITIES, "severity").unwrap(),
            "critical"
        );
        assert_eq!(
            normalize_choice("below_min", &ALERT_TYPES, "alert_type").unwrap(),
            "below_min"
        );
        assert!(normalize_choice("", &SEVERITIES, "severity").is_err());
        assert!(normalize_choice("urgent", &SEVERITIES, "severity").is_err());
        assert!(normalize_choice("low_stock", &ALERT_TYPES, "alert_type").is_err());
    }

    #[test]
    fn test_normalize_optional_text_treats_blank_as_none() {
        assert_eq!(normalize_optional_text(None), None);
        assert_eq!(normalize_optional_text(Some("   ")), None);
        assert_eq!(
            normalize_optional_text(Some("  物料A  ")),
            Some("物料A".to_string())
        );
    }

    #[test]
    fn test_validate_threshold_rejects_nan_and_negative() {
        assert_eq!(validate_threshold(0.0).unwrap(), 0.0);
        assert_eq!(validate_threshold(12.5).unwrap(), 12.5);
        assert!(validate_threshold(f64::NAN).is_err());
        assert!(validate_threshold(f64::INFINITY).is_err());
        assert!(validate_threshold(-1.0).is_err());
    }

    #[test]
    fn test_escape_like_escapes_wildcards() {
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("c:\\temp"), "c:\\\\temp");
    }

    #[test]
    fn test_like_pattern_trims_and_ignores_blank() {
        assert_eq!(like_pattern(""), None);
        assert_eq!(like_pattern("   "), None);
        assert_eq!(like_pattern("  abc  "), Some("%abc%".to_string()));
        assert_eq!(like_pattern("a_b%"), Some("%a\\_b\\%%".to_string()));
    }

    #[test]
    fn test_normalize_page_and_page_size_bounds() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(-5)), 1);
        assert_eq!(normalize_page(Some(3)), 3);
        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(-1)), 1);
        assert_eq!(normalize_page_size(Some(1000)), 100);
    }

    #[test]
    fn test_alert_query_params_deserialize() {
        let query = "search=test&alert_type=low_stock&severity=critical&status=open";
        let params: AlertQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.search.as_deref(), Some("test"));
        assert_eq!(params.alert_type.as_deref(), Some("low_stock"));
        assert_eq!(params.severity.as_deref(), Some("critical"));
        assert_eq!(params.status.as_deref(), Some("open"));
    }

    #[test]
    fn test_alert_query_params_default() {
        let query = "";
        let params: AlertQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.search.is_none());
        assert!(params.alert_type.is_none());
        assert!(params.severity.is_none());
        assert!(params.status.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_inventory_alert_serialization() {
        let alert = InventoryAlert {
            id: Uuid::nil(),
            inventory_id: Uuid::nil(),
            material_code: "MAT001".to_string(),
            material_name: "测试物料".to_string(),
            warehouse_id: None,
            warehouse_name: None,
            location_id: None,
            location_code: None,
            alert_type: "low_stock".to_string(),
            current_quantity: 5.0,
            threshold_value: Some(10.0),
            deviation_quantity: Some(-5.0),
            severity: "critical".to_string(),
            status: "open".to_string(),
            remarks: Some("库存不足".to_string()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let json = serde_json::to_value(&alert).unwrap();
        assert_eq!(json["material_code"], "MAT001");
        assert_eq!(json["alert_type"], "low_stock");
        assert_eq!(json["severity"], "critical");
        assert_eq!(json["status"], "open");
        assert_eq!(json["current_quantity"], 5.0);
    }

    #[test]
    fn test_alert_summary_serialization() {
        let summary = AlertSummary {
            total_alerts: 100,
            critical_count: 20,
            warning_count: 30,
            info_count: 50,
            below_min_count: 40,
            above_max_count: 10,
            reorder_count: 25,
            expiry_count: 5,
            out_of_stock_count: 15,
        };
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["total_alerts"], 100);
        assert_eq!(json["critical_count"], 20);
        assert_eq!(json["warning_count"], 30);
        assert_eq!(json["info_count"], 50);
        assert_eq!(json["out_of_stock_count"], 15);
    }

    #[test]
    fn test_warehouse_alert_count_serialization() {
        let count = WarehouseAlertCount {
            warehouse_id: Some(Uuid::nil()),
            warehouse_name: Some("主仓库".to_string()),
            alert_count: 25,
        };
        let json = serde_json::to_value(&count).unwrap();
        assert_eq!(json["warehouse_name"], "主仓库");
        assert_eq!(json["alert_count"], 25);
    }

    #[test]
    fn test_material_alert_count_serialization() {
        let count = MaterialAlertCount {
            material_code: "MAT001".to_string(),
            material_name: "测试物料".to_string(),
            alert_count: 10,
        };
        let json = serde_json::to_value(&count).unwrap();
        assert_eq!(json["material_code"], "MAT001");
        assert_eq!(json["material_name"], "测试物料");
        assert_eq!(json["alert_count"], 10);
    }

    #[test]
    fn test_inventory_alert_clone() {
        let alert = InventoryAlert {
            id: Uuid::nil(),
            inventory_id: Uuid::nil(),
            material_code: "MAT001".to_string(),
            material_name: "测试物料".to_string(),
            warehouse_id: None,
            warehouse_name: None,
            location_id: None,
            location_code: None,
            alert_type: "low_stock".to_string(),
            current_quantity: 5.0,
            threshold_value: None,
            deviation_quantity: None,
            severity: "warning".to_string(),
            status: "open".to_string(),
            remarks: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let cloned = alert.clone();
        assert_eq!(alert.material_code, cloned.material_code);
        assert_eq!(alert.alert_type, cloned.alert_type);
        assert_eq!(alert.severity, cloned.severity);
    }

    #[test]
    fn test_alert_summary_clone() {
        let summary = AlertSummary {
            total_alerts: 50,
            critical_count: 10,
            warning_count: 20,
            info_count: 20,
            below_min_count: 15,
            above_max_count: 5,
            reorder_count: 10,
            expiry_count: 0,
            out_of_stock_count: 5,
        };
        let cloned = summary.clone();
        assert_eq!(summary.total_alerts, cloned.total_alerts);
        assert_eq!(summary.critical_count, cloned.critical_count);
    }
}

// ===== 前端 `/alerts*` 契约别名（与 `/inventory-alerts*` 同 handler，独立注解承载契约） =====

/// 前端别名：GET /api/wms/alerts
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/alerts",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_alerts_short_alias(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    list_alerts(
        State(state),
        Extension(claims),
        Query(params),
        headers,
        Extension(txn_arc),
    )
    .await
}

/// 前端别名：GET /api/wms/alerts/statistics
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/alerts/statistics",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn alert_statistics_short_alias(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    get_alert_statistics(State(state), Extension(claims), headers, Extension(txn_arc)).await
}

/// 前端别名：GET /api/wms/alerts/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/alerts/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_alert_short_alias(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<InventoryAlert> {
    get_alert(
        State(state),
        Extension(claims),
        Path(id),
        headers,
        Extension(txn_arc),
    )
    .await
}

/// 前端别名：POST /api/wms/alerts/{id}/acknowledge
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/alerts/{id}/acknowledge",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn acknowledge_alert_short_alias(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    acknowledge_alert(
        State(state),
        Extension(claims),
        Path(id),
        headers,
        Extension(txn_arc),
    )
    .await
}
