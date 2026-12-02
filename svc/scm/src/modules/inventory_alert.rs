//! 库存预警：滞销 / 超储 / 缺货三类风险的识别与汇总。
//!
//! 与 `inventory_turnover` 共用同一套库存口径（`scm.wms_inventory_snapshots` 的
//! 现存 + `scm.wms_inventory_movement_snapshots` 的期间出库），差别在于这里不做
//! 「周转率排行榜」，而是按覆盖天数给出**要不要处理**的判断：
//!
//! - `slow_moving`：有库存但期间内没有任何出库，或出库慢到覆盖天数超过滞销阈值；
//! - `overstock`：覆盖天数超过超储阈值（默认是滞销阈值的 2 倍），即压货；
//! - `stockout`：现存为 0（含负库存）但期间内确有出库需求，说明该补货了。
//!
//! 覆盖天数 = 现存数量 / 日均出库量，其中日均出库量 = 期间出库量 / 期间天数。
//! 期间内零出库时覆盖天数无意义，直接按「零动销」归入滞销。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginationParams;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 预警类型常量：滞销
pub const ALERT_SLOW_MOVING: &str = "slow_moving";
/// 预警类型常量：超储
pub const ALERT_OVERSTOCK: &str = "overstock";
/// 预警类型常量：缺货
pub const ALERT_STOCKOUT: &str = "stockout";

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/inventory-alerts", get(list_alerts))
}

#[derive(Debug, Clone, Deserialize)]
pub struct InventoryAlertQueryParams {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub category: Option<String>,
    /// 只看某一类预警；缺省或 `all` 表示全部
    pub alert_type: Option<String>,
    /// 滞销阈值（天），默认 90
    pub slow_days: Option<f64>,
    /// 超储阈值（天），默认 180，必须大于 slow_days
    pub overstock_days: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventoryAlertItem {
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub category: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub inventory_qty: f64,
    pub inventory_value: f64,
    pub outbound_qty: f64,
    pub outbound_value: f64,
    /// 库存可支撑天数；期间零出库时为 null
    pub coverage_days: Option<f64>,
    /// 按金额口径的周转天数；期间零出库时为 null
    pub turnover_days: Option<f64>,
    pub alert_type: String,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InventoryAlertStats {
    pub slow_moving: i64,
    pub overstock: i64,
    pub stockout: i64,
    pub slow_moving_value: f64,
    pub overstock_value: f64,
    pub total_risk_value: f64,
}

/// 归一化预警类型过滤值：`all` / 空 → None，未识别 → Err
pub fn normalize_alert_type(raw: Option<&str>) -> Result<Option<String>, String> {
    match raw.map(str::trim) {
        None | Some("") | Some("all") => Ok(None),
        Some(v) if v == ALERT_SLOW_MOVING || v == ALERT_OVERSTOCK || v == ALERT_STOCKOUT => {
            Ok(Some(v.to_string()))
        }
        Some(v) => Err(format!(
            "不支持的预警类型：{v}（可选 slow_moving / overstock / stockout / all）"
        )),
    }
}

/// 校验并归一化两个阈值：滞销 1..=3650，超储必须大于滞销
pub fn resolve_thresholds(
    slow_days: Option<f64>,
    overstock_days: Option<f64>,
) -> Result<(f64, f64), String> {
    let slow = slow_days.unwrap_or(90.0);
    if !(1.0..=3650.0).contains(&slow) {
        return Err("滞销阈值需在 1～3650 天之间".to_string());
    }
    let overstock = overstock_days.unwrap_or(slow * 2.0);
    if !(1.0..=3650.0).contains(&overstock) {
        return Err("超储阈值需在 1～3650 天之间".to_string());
    }
    if overstock <= slow {
        return Err("超储阈值必须大于滞销阈值".to_string());
    }
    Ok((slow, overstock))
}

/// 按覆盖天数判定预警类型；返回 None 表示该项健康。
///
/// 判定顺序即优先级：缺货 > 超储 > 滞销，避免压货 300 天的被降级成「滞销」。
pub fn classify_alert(
    inventory_qty: f64,
    outbound_qty: f64,
    coverage_days: Option<f64>,
    slow_days: f64,
    overstock_days: f64,
) -> Option<&'static str> {
    if inventory_qty <= 0.0 && outbound_qty > 0.0 {
        return Some(ALERT_STOCKOUT);
    }
    if inventory_qty <= 0.0 {
        return None;
    }
    match coverage_days {
        // 零动销：库存压着但期间一件没出
        None => Some(ALERT_SLOW_MOVING),
        Some(days) if days >= overstock_days => Some(ALERT_OVERSTOCK),
        Some(days) if days >= slow_days => Some(ALERT_SLOW_MOVING),
        _ => None,
    }
}

/// 严重度：缺货与超储影响面更大，滞销属于待优化。
pub fn alert_severity(alert_type: &str) -> &'static str {
    match alert_type {
        ALERT_STOCKOUT | ALERT_OVERSTOCK => "high",
        _ => "medium",
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:inventory-turnover:read"])),
    path = "/inventory-alerts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数错误"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inventory-alert"
)]
pub async fn list_alerts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<InventoryAlertQueryParams>,
    Query(pagination): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    match check_scm_code(
        &claims,
        "scm:inventory-turnover:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let alert_filter = match normalize_alert_type(params.alert_type.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let (slow_days, overstock_days) =
        match resolve_thresholds(params.slow_days, params.overstock_days) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        };

    let end_date = params
        .end_date
        .clone()
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());
    let start_date = params.start_date.clone().unwrap_or_else(|| {
        let now = chrono::Utc::now();
        let start = now - chrono::Duration::days(90);
        start.format("%Y-%m-%d").to_string()
    });

    // 期间天数用于把「期间出库量」折算成日均；至少按 1 天算，避免除零。
    let period_days = match (
        chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d"),
        chrono::NaiveDate::parse_from_str(&end_date, "%Y-%m-%d"),
    ) {
        (Ok(s), Ok(e)) => {
            let days = (e - s).num_days();
            if days < 0 {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "开始日期不能晚于结束日期".to_string(),
                ));
            }
            f64::from(i32::try_from((days + 1).max(1)).unwrap_or(i32::MAX))
        }
        _ => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "日期格式需为 YYYY-MM-DD".to_string(),
            ))
        }
    };

    let page = pagination.page.unwrap_or(1).max(1);
    let page_size = pagination.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let search_pattern = pagination
        .search
        .as_ref()
        .map(|s| format!("%{}%", s.trim()))
        .filter(|s| s != "%%");

    // 一条 SQL 出全量：WHERE 后的窗口函数作用于整个过滤集，因此 stats 与 total
    // 在任意分页下都是全量口径，不受 LIMIT/OFFSET 影响。
    let rows = sqlx::query(
        only_own_schema_query!("scm", r#"
        WITH current_inventory AS (
            SELECT
                i.item_code AS material_code,
                COALESCE(i.item_name, '') AS material_name,
                i.specification,
                i.unit,
                i.category,
                i.warehouse_id,
                i.warehouse_name,
                COALESCE(i.quantity, 0)::float8 AS inventory_qty,
                COALESCE(i.total_value, 0)::float8 AS inventory_value
            FROM scm.wms_inventory_snapshots i
            WHERE ($3::uuid IS NULL OR i.warehouse_id = $3)
              AND ($4::text IS NULL OR i.category = $4)
              AND i.tenant_id = $1::uuid
        ),
        movement_summary AS (
            SELECT
                item_code AS material_code,
                warehouse_id,
                SUM(CASE WHEN movement_type = 'outbound' THEN quantity ELSE 0 END)::float8 AS outbound_qty,
                SUM(CASE WHEN movement_type = 'outbound' THEN total_value ELSE 0 END)::float8 AS outbound_value
            FROM scm.wms_inventory_movement_snapshots
            WHERE movement_date >= $5::timestamptz
              AND movement_date < ($6::timestamptz + INTERVAL '1 day')
              AND ($3::uuid IS NULL OR warehouse_id = $3)
              AND tenant_id = $1::uuid
            GROUP BY item_code, warehouse_id
        ),
        scored AS (
            SELECT
                ci.*,
                COALESCE(ms.outbound_qty, 0)::float8 AS outbound_qty,
                COALESCE(ms.outbound_value, 0)::float8 AS outbound_value,
                CASE
                    WHEN COALESCE(ms.outbound_qty, 0) > 0
                    THEN (ci.inventory_qty / (COALESCE(ms.outbound_qty, 0) / $7::float8))::float8
                    ELSE NULL
                END AS coverage_days,
                CASE
                    WHEN COALESCE(ms.outbound_value, 0) > 0 AND ci.inventory_qty > 0
                    THEN (ci.inventory_value * $7::float8 / COALESCE(ms.outbound_value, 1))::float8
                    ELSE NULL
                END AS turnover_days
            FROM current_inventory ci
            LEFT JOIN movement_summary ms
                ON ci.material_code = ms.material_code
                AND ci.warehouse_id = ms.warehouse_id
        ),
        classified AS (
            SELECT
                s.*,
                CASE
                    WHEN s.inventory_qty <= 0 AND s.outbound_qty > 0 THEN 'stockout'
                    WHEN s.inventory_qty > 0 AND s.coverage_days IS NULL THEN 'slow_moving'
                    WHEN s.inventory_qty > 0 AND s.coverage_days >= $9::float8 THEN 'overstock'
                    WHEN s.inventory_qty > 0 AND s.coverage_days >= $8::float8 THEN 'slow_moving'
                    ELSE NULL
                END AS alert_type
            FROM scored s
        )
        SELECT
            c.material_code,
            c.material_name,
            c.specification,
            c.unit,
            c.category,
            c.warehouse_id,
            c.warehouse_name,
            c.inventory_qty,
            c.inventory_value,
            c.outbound_qty,
            c.outbound_value,
            c.coverage_days,
            c.turnover_days,
            c.alert_type,
            COUNT(*) OVER () AS total_count,
            COUNT(*) FILTER (WHERE c.alert_type = 'slow_moving') OVER () AS stat_slow_moving,
            COUNT(*) FILTER (WHERE c.alert_type = 'overstock') OVER () AS stat_overstock,
            COUNT(*) FILTER (WHERE c.alert_type = 'stockout') OVER () AS stat_stockout,
            COALESCE(SUM(c.inventory_value) FILTER (WHERE c.alert_type = 'slow_moving') OVER (), 0)::float8 AS stat_slow_moving_value,
            COALESCE(SUM(c.inventory_value) FILTER (WHERE c.alert_type = 'overstock') OVER (), 0)::float8 AS stat_overstock_value,
            COALESCE(SUM(c.inventory_value) OVER (), 0)::float8 AS stat_total_risk_value
        FROM classified c
        WHERE c.alert_type IS NOT NULL
          AND ($2::text IS NULL OR c.alert_type = $2)
          AND ($10::text IS NULL OR c.material_name ILIKE $10 OR c.material_code ILIKE $10)
        ORDER BY
            CASE c.alert_type
                WHEN 'stockout' THEN 0
                WHEN 'overstock' THEN 1
                ELSE 2
            END,
            c.inventory_value DESC
        LIMIT $11 OFFSET $12
        "#),
    )
    .bind(tenant_bind)
    .bind(&alert_filter)
    .bind(params.warehouse_id)
    .bind(&params.category)
    .bind(&start_date)
    .bind(&end_date)
    .bind(period_days)
    .bind(slow_days)
    .bind(overstock_days)
    .bind(&search_pattern)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询库存预警失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询库存预警失败".to_string()));
        }
    };

    let mut items: Vec<InventoryAlertItem> = Vec::with_capacity(rows.len());
    let mut total: i64 = 0;
    let mut stats = InventoryAlertStats::default();
    for row in rows.iter() {
        total = row.try_get::<i64, _>("total_count").unwrap_or(0);
        stats.slow_moving = row.try_get("stat_slow_moving").unwrap_or(0);
        stats.overstock = row.try_get("stat_overstock").unwrap_or(0);
        stats.stockout = row.try_get("stat_stockout").unwrap_or(0);
        stats.slow_moving_value = row.try_get("stat_slow_moving_value").unwrap_or(0.0);
        stats.overstock_value = row.try_get("stat_overstock_value").unwrap_or(0.0);
        stats.total_risk_value = row.try_get("stat_total_risk_value").unwrap_or(0.0);

        let alert_type: String = match row.try_get::<Option<String>, _>("alert_type") {
            Ok(Some(v)) => v,
            _ => continue,
        };
        items.push(InventoryAlertItem {
            material_code: row
                .try_get::<Option<String>, _>("material_code")
                .ok()
                .flatten()
                .unwrap_or_default(),
            material_name: row
                .try_get::<Option<String>, _>("material_name")
                .ok()
                .flatten()
                .unwrap_or_default(),
            specification: row.try_get("specification").ok().flatten(),
            unit: row.try_get("unit").ok().flatten(),
            category: row.try_get("category").ok().flatten(),
            warehouse_id: row.try_get("warehouse_id").ok().flatten(),
            warehouse_name: row.try_get("warehouse_name").ok().flatten(),
            inventory_qty: row.try_get("inventory_qty").unwrap_or(0.0),
            inventory_value: row.try_get("inventory_value").unwrap_or(0.0),
            outbound_qty: row.try_get("outbound_qty").unwrap_or(0.0),
            outbound_value: row.try_get("outbound_value").unwrap_or(0.0),
            coverage_days: row.try_get("coverage_days").ok().flatten(),
            turnover_days: row.try_get("turnover_days").ok().flatten(),
            severity: alert_severity(&alert_type).to_string(),
            alert_type,
        });
    }

    ApiResponse::success(
        serde_json::json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "start_date": start_date,
            "end_date": end_date,
            "slow_days": slow_days,
            "overstock_days": overstock_days,
            "stats": stats,
        }),
        "库存预警查询成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_stockout_when_empty_but_demanded() {
        assert_eq!(
            classify_alert(0.0, 10.0, Some(0.0), 90.0, 180.0),
            Some(ALERT_STOCKOUT)
        );
    }

    #[test]
    fn classify_none_when_empty_and_no_demand() {
        assert_eq!(classify_alert(0.0, 0.0, None, 90.0, 180.0), None);
    }

    #[test]
    fn classify_overstock_takes_precedence_over_slow_moving() {
        assert_eq!(
            classify_alert(100.0, 30.0, Some(300.0), 90.0, 180.0),
            Some(ALERT_OVERSTOCK)
        );
    }

    #[test]
    fn classify_slow_moving_on_zero_movement() {
        assert_eq!(
            classify_alert(50.0, 0.0, None, 90.0, 180.0),
            Some(ALERT_SLOW_MOVING)
        );
    }

    #[test]
    fn classify_healthy_within_thresholds() {
        assert_eq!(classify_alert(50.0, 300.0, Some(30.0), 90.0, 180.0), None);
    }

    #[test]
    fn normalize_alert_type_accepts_known_and_rejects_unknown() {
        assert_eq!(normalize_alert_type(None).unwrap(), None);
        assert_eq!(normalize_alert_type(Some("all")).unwrap(), None);
        assert_eq!(
            normalize_alert_type(Some("overstock")).unwrap(),
            Some(ALERT_OVERSTOCK.to_string())
        );
        assert!(normalize_alert_type(Some("expired")).is_err());
    }

    #[test]
    fn thresholds_reject_overstock_not_greater_than_slow() {
        assert!(resolve_thresholds(Some(90.0), Some(90.0)).is_err());
        assert!(resolve_thresholds(Some(0.0), None).is_err());
        assert_eq!(resolve_thresholds(None, None).unwrap(), (90.0, 180.0));
    }
}
