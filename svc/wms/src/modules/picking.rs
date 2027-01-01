//! 拣货管理（P2 更多模块业务 API）：拣货单列表 / 详情 / 统计 / 策略
//! 数据源：wms.wave_picks + wms.wave_pick_items（与 wave_pick 模块同源，只读聚合视图）
//! 权限：WavePickRead；走 RLS txn（tenant_middleware 注入）
//!
//! # 口径说明
//!
//! - `wave_picks.total_items / picked_items / total_quantity / picked_quantity` 只在
//!   `complete_wave_pick` 时回写一次：建单不写、行级拣货也不写，所以拣货过程中的值恒为 0。
//!   列表 / 详情 / 统计一律按 `wave_pick_items` 实时聚合，聚合公式与回写 SQL 完全一致，
//!   因此已完成单据的实时值与回写值相等，不会出现两套口径。
//! - `end_time` 是**实际完成时间**（只在 complete 时写入），不能当计划完成时间用。
//!   超期按「未完结 且 COALESCE(start_time, created_at) 早于 now() - OVERDUE_HOURS」判定。
//! - 旧初始态 `pending` 只在读侧映射为 `created`，筛选 `created` 时同时命中两值。

use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    routing::get,
    Router,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::wave_pick::{WavePick, WavePickItem};
use crate::modules::wave_pick_status::WavePickStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, PaginatedResponse};
use topems_shared_core::TopemsError;

/// 超期判定阈值（小时）。
/// 表上没有计划完成时间列，`end_time` 又是实际完成时间，只能用固定作业时限兜底；
/// 后续若补 `due_at` 列，应改为读该列。
const OVERDUE_HOURS: i64 = 24;

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/picking/lists", get(list_picking_lists))
        .route("/picking/lists/{id}", get(get_picking_list))
        .route("/picking/statistics", get(picking_statistics))
        .route("/picking/strategies", get(picking_strategies))
}

/// 拣货单查询参数。
/// 前端会带 `warehouse_id` / `assigned_to`，旧实现用 `PaginationParams` 接收，
/// 未知字段被 serde 直接丢弃 → 按仓库 / 拣货员筛选静默失效（返回全租户单据）。
#[derive(Debug, Deserialize)]
pub struct PickingQueryParams {
    pub page: Option<i64>,
    #[serde(alias = "pagesize")]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub assigned_to: Option<Uuid>,
    /// 统计口径：day / week / month，缺省为全部
    pub period: Option<String>,
}

impl PickingQueryParams {
    fn page(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }

    /// `page_size=0` 会退化成 `LIMIT 0`（空列表 + total_pages 恒 0），故下限取 1。
    fn page_size(&self) -> i64 {
        self.page_size.unwrap_or(20).clamp(1, 100)
    }

    fn search_pattern(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"))
    }
}

/// 查询串状态收敛为库内值：`pending` 只读映射为 `created`（SQL 侧同时命中两值）。
fn normalize_status_filter(raw: Option<&str>) -> Result<Option<String>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(value) => match WavePickStatus::from_read_str(value) {
            Ok(status) => Ok(Some(status.as_db_str().to_string())),
            Err(_) => Err(format!(
                "未知拣货单状态: {value}，可选值：{}",
                WavePickStatus::DB_VALUES.join(" / ")
            )),
        },
    }
}

/// `period` → (回显值, 统计起点)。未识别值报错，不静默退化成全期统计。
fn normalize_period(raw: Option<&str>) -> Result<(String, Option<DateTime<Utc>>), String> {
    let key = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let key = key.as_deref().unwrap_or("all");
    let now = Utc::now();
    let since = match key {
        "all" => None,
        "day" => Some(now - Duration::days(1)),
        "week" => Some(now - Duration::days(7)),
        "month" => Some(now - Duration::days(30)),
        other => {
            return Err(format!("未知统计周期: {other}，可选值：day / week / month"));
        }
    };
    Ok((key.to_string(), since))
}

// ==================== 拣货单列表 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:picking:read"])),
    path = "/api/wms/picking/lists",
    responses((status = 200, description = "List picking lists")),
    tag = "wms"
)]
pub async fn list_picking_lists(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PickingQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<WavePick>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::WavePickRead).await {
        return e.0;
    }
    let page = params.page();
    let page_size = params.page_size();
    let offset = (page - 1) * page_size;

    let status_filter = match normalize_status_filter(params.status.as_deref()) {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let search_pattern = params.search_pattern();

    let picks = sqlx::query_as::<_, WavePick>(only_own_schema_query!(
        "wms",
        r#"
        SELECT w.id, w.wave_pick_number, w.wave_pick_type, w.warehouse_id, w.warehouse_name,
               CASE WHEN w.status = 'pending' THEN 'created' ELSE w.status END AS status,
               w.priority, w.assigned_to, w.assigned_user_name, w.batch_id,
               w.start_time, w.end_time,
               agg.total_items, agg.picked_items,
               agg.total_quantity, agg.picked_quantity,
               w.remarks, w.created_at, w.updated_at
        FROM wms.wave_picks w
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS total_items,
                   COUNT(*) FILTER (WHERE i.status IN ('picked', 'short_picked')) AS picked_items,
                   COUNT(*) FILTER (WHERE i.status = 'short_picked') AS short_picked_items,
                   COALESCE(SUM(i.planned_quantity), 0)::float8 AS total_quantity,
                   COALESCE(SUM(i.picked_quantity), 0)::float8 AS picked_quantity
            FROM wms.wave_pick_items i
            WHERE i.wave_pick_id = w.id AND i.deleted_at IS NULL
        ) agg ON TRUE
        WHERE w.deleted_at IS NULL
          AND ($1::text IS NULL
               OR w.wave_pick_number ILIKE $1
               OR w.warehouse_name ILIKE $1
               OR w.assigned_user_name ILIKE $1)
          AND ($2::text IS NULL
               OR w.status = $2
               OR ($2 = 'created' AND w.status = 'pending'))
          AND ($3::uuid IS NULL OR w.warehouse_id = $3)
          AND ($4::uuid IS NULL OR w.assigned_to = $4)
        ORDER BY w.created_at DESC, w.id DESC
        LIMIT $5 OFFSET $6
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(params.warehouse_id)
    .bind(params.assigned_to)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    let picks = match picks {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, "拣货单列表查询失败");
            return ApiResponse::from(TopemsError::Internal("获取拣货单列表失败".to_string()));
        }
    };

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        r#"
        SELECT COUNT(*) FROM wms.wave_picks w
        WHERE w.deleted_at IS NULL
          AND ($1::text IS NULL
               OR w.wave_pick_number ILIKE $1
               OR w.warehouse_name ILIKE $1
               OR w.assigned_user_name ILIKE $1)
          AND ($2::text IS NULL
               OR w.status = $2
               OR ($2 = 'created' AND w.status = 'pending'))
          AND ($3::uuid IS NULL OR w.warehouse_id = $3)
          AND ($4::uuid IS NULL OR w.assigned_to = $4)
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(params.warehouse_id)
    .bind(params.assigned_to)
    .fetch_one(&mut **txn)
    .await;

    // 总数算不出来时不能返回 total=0：前端会渲染成「没有数据」，把库错误伪装成空列表。
    let total = match total {
        Ok(value) => value,
        Err(e) => {
            tracing::error!(error = %e, "拣货单总数统计失败");
            return ApiResponse::from(TopemsError::Internal("获取拣货单总数失败".to_string()));
        }
    };

    ApiResponse::success(
        PaginatedResponse {
            items: picks,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "拣货单列表获取成功",
    )
}

// ==================== 拣货单详情（含明细） ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:picking:read"])),
    path = "/api/wms/picking/lists/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn get_picking_list(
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
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::WavePickRead).await {
        return e.0;
    }

    let pick = sqlx::query_as::<_, WavePick>(only_own_schema_query!(
        "wms",
        r#"
        SELECT w.id, w.wave_pick_number, w.wave_pick_type, w.warehouse_id, w.warehouse_name,
               CASE WHEN w.status = 'pending' THEN 'created' ELSE w.status END AS status,
               w.priority, w.assigned_to, w.assigned_user_name, w.batch_id,
               w.start_time, w.end_time,
               agg.total_items, agg.picked_items,
               agg.total_quantity, agg.picked_quantity,
               w.remarks, w.created_at, w.updated_at
        FROM wms.wave_picks w
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS total_items,
                   COUNT(*) FILTER (WHERE i.status IN ('picked', 'short_picked')) AS picked_items,
                   COUNT(*) FILTER (WHERE i.status = 'short_picked') AS short_picked_items,
                   COALESCE(SUM(i.planned_quantity), 0)::float8 AS total_quantity,
                   COALESCE(SUM(i.picked_quantity), 0)::float8 AS picked_quantity
            FROM wms.wave_pick_items i
            WHERE i.wave_pick_id = w.id AND i.deleted_at IS NULL
        ) agg ON TRUE
        WHERE w.id = $1 AND w.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let pick = match pick {
        Ok(Some(pick)) => pick,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("拣货单不存在".to_string()));
        }
        Err(e) => {
            tracing::error!(error = %e, %id, "拣货单详情查询失败");
            return ApiResponse::from(TopemsError::Internal("获取拣货单详情失败".to_string()));
        }
    };

    // 明细不再按状态白名单过滤：新增 / 历史状态的行会被静默吞掉，导致详情条数与
    // 列表 total_items 对不上。范围收敛只靠软删标记。
    let items = sqlx::query_as::<_, WavePickItem>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, wave_pick_id, outbound_order_id, outbound_order_number,
               material_code, material_name, location_id, location_code,
               planned_quantity::float8, picked_quantity::float8, status, remarks,
               created_at, updated_at
        FROM wms.wave_pick_items
        WHERE deleted_at IS NULL
          AND wave_pick_id = $1
        ORDER BY material_code, id
        "#
    ))
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    let items = match items {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, %id, "拣货明细查询失败");
            return ApiResponse::from(TopemsError::Internal("items 查询失败".to_string()));
        }
    };

    ApiResponse::success(json!({"pick": pick, "items": items}), "拣货单详情获取成功")
}

// ==================== 拣货统计 ====================

#[derive(Debug, Serialize)]
pub struct PickingStats {
    /// 实际生效的统计口径：all / day / week / month
    period: String,
    /// 实际生效的仓库过滤（None 表示全仓）
    warehouse_id: Option<Uuid>,
    total_lists: i64,
    pending: i64,
    in_progress: i64,
    completed: i64,
    overdue: i64,
    total_items: i64,
    picked_items: i64,
    /// 缺量拣货行数（`short_picked`），`picked_items` 里含这部分
    short_picked_items: i64,
    total_quantity: f64,
    picked_quantity: f64,
    /// 数量口径完成率：picked_quantity / total_quantity。
    /// 行口径会把缺量行算成已完成（缺 8 件也 100%），故不用行口径。
    completion_rate: f64,
    /// 超期判定阈值（小时），回显给前端说明口径
    overdue_threshold_hours: i64,
}

#[derive(Debug, FromRow)]
struct PickingStatsRow {
    total_lists: i64,
    pending: i64,
    in_progress: i64,
    completed: i64,
    overdue: i64,
    total_items: i64,
    picked_items: i64,
    short_picked_items: i64,
    total_quantity: f64,
    picked_quantity: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:picking:read"])),
    path = "/api/wms/picking/statistics",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn picking_statistics(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PickingQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PickingStats> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::WavePickRead).await {
        return e.0;
    }

    let (period, since) = match normalize_period(params.period.as_deref()) {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let overdue_before = Utc::now() - Duration::hours(OVERDUE_HOURS);

    // 单条 FILTER 聚合替代原先 6 次独立 COUNT：任一处失败都会让整页指标出错，
    // 旧代码 5 处 `unwrap_or(0)` 把库错误静默渲染成全零看板。
    let row = sqlx::query_as::<_, PickingStatsRow>(only_own_schema_query!(
        "wms",
        r#"
        SELECT COUNT(*) AS total_lists,
               COUNT(*) FILTER (WHERE w.status IN ('created', 'assigned', 'pending')) AS pending,
               COUNT(*) FILTER (WHERE w.status = 'picking') AS in_progress,
               COUNT(*) FILTER (WHERE w.status = 'completed') AS completed,
               COUNT(*) FILTER (WHERE w.status IN ('created', 'assigned', 'picking', 'pending')
                                  AND COALESCE(w.start_time, w.created_at) < $3::timestamptz) AS overdue,
               COALESCE(SUM(agg.total_items), 0)::bigint AS total_items,
               COALESCE(SUM(agg.picked_items), 0)::bigint AS picked_items,
               COALESCE(SUM(agg.short_picked_items), 0)::bigint AS short_picked_items,
               COALESCE(SUM(agg.total_quantity), 0)::float8 AS total_quantity,
               COALESCE(SUM(agg.picked_quantity), 0)::float8 AS picked_quantity
        FROM wms.wave_picks w
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS total_items,
                   COUNT(*) FILTER (WHERE i.status IN ('picked', 'short_picked')) AS picked_items,
                   COUNT(*) FILTER (WHERE i.status = 'short_picked') AS short_picked_items,
                   COALESCE(SUM(i.planned_quantity), 0)::float8 AS total_quantity,
                   COALESCE(SUM(i.picked_quantity), 0)::float8 AS picked_quantity
            FROM wms.wave_pick_items i
            WHERE i.wave_pick_id = w.id AND i.deleted_at IS NULL
        ) agg ON TRUE
        WHERE w.deleted_at IS NULL
          AND ($1::uuid IS NULL OR w.warehouse_id = $1)
          AND ($2::timestamptz IS NULL OR w.created_at >= $2::timestamptz)
        "#
    ))
    .bind(params.warehouse_id)
    .bind(since)
    .bind(overdue_before)
    .fetch_one(&mut **txn)
    .await;

    let row = match row {
        Ok(row) => row,
        Err(e) => {
            tracing::error!(error = %e, "拣货统计查询失败");
            return ApiResponse::from(TopemsError::Internal("获取拣货统计失败".to_string()));
        }
    };

    let completion_rate = if row.total_quantity > 0.0 {
        (row.picked_quantity / row.total_quantity * 100.0 * 100.0).round() / 100.0
    } else {
        0.0
    };

    ApiResponse::success(
        PickingStats {
            period,
            warehouse_id: params.warehouse_id,
            total_lists: row.total_lists,
            pending: row.pending,
            in_progress: row.in_progress,
            completed: row.completed,
            overdue: row.overdue,
            total_items: row.total_items,
            picked_items: row.picked_items,
            short_picked_items: row.short_picked_items,
            total_quantity: row.total_quantity,
            picked_quantity: row.picked_quantity,
            completion_rate,
            overdue_threshold_hours: OVERDUE_HOURS,
        },
        "拣货统计获取成功",
    )
}

// ==================== 拣货策略（内置静态清单） ====================

/// 内置拣货策略。`editable=false`：策略没有独立数据表，改不动也不该让前端当配置项改。
#[derive(Debug, Serialize)]
pub struct PickingStrategy {
    code: String,
    name: String,
    description: String,
    enabled: bool,
    editable: bool,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:picking:read"])),
    path = "/api/wms/picking/strategies",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn picking_strategies(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<PickingStrategy>> {
    // 原实现只取了 `_claims` 没做任何校验：只要拿到有效 token 就能读，
    // 与其余三个接口的 WavePickRead 不一致。
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::WavePickRead).await {
        return e.0;
    }

    // 静态默认策略（无独立数据表；后续可扩展为 wms.picking_strategies 持久化）
    let strategies = vec![
        PickingStrategy {
            code: "fifo".into(),
            name: "先进先出 (FIFO)".into(),
            description: "按入库时间优先拣取最早批次".into(),
            enabled: true,
            editable: false,
        },
        PickingStrategy {
            code: "batch".into(),
            name: "波次合并".into(),
            description: "多订单合并拣货，减少往返".into(),
            enabled: true,
            editable: false,
        },
        PickingStrategy {
            code: "zone".into(),
            name: "分区拣货".into(),
            description: "按库区分区并行拣货".into(),
            enabled: false,
            editable: false,
        },
        PickingStrategy {
            code: "wave".into(),
            name: "波次排序优化".into(),
            description: "按路径距离优化拣货顺序".into(),
            enabled: true,
            editable: false,
        },
    ];
    ApiResponse::success(strategies, "拣货策略获取成功")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn status_filter_accepts_legacy_pending_as_created() {
        assert_eq!(
            normalize_status_filter(Some("pending")).unwrap(),
            Some("created".to_string())
        );
        assert_eq!(
            normalize_status_filter(Some("picking")).unwrap(),
            Some("picking".to_string())
        );
        assert_eq!(normalize_status_filter(Some("  ")).unwrap(), None);
        assert_eq!(normalize_status_filter(None).unwrap(), None);
    }

    #[test]
    fn status_filter_rejects_unknown_with_choices() {
        // 前端旧枚举 draft / confirmed / in_progress 会走到这里，必须给可选值而不是裸 400
        let err = normalize_status_filter(Some("in_progress")).unwrap_err();
        assert!(err.contains("in_progress"));
        assert!(err.contains("created"));
        assert!(err.contains("picking"));
    }

    #[test]
    fn period_maps_to_since_and_echoes_key() {
        let (key, since) = normalize_period(None).unwrap();
        assert_eq!(key, "all");
        assert!(since.is_none());

        let (key, since) = normalize_period(Some("WEEK")).unwrap();
        assert_eq!(key, "week");
        assert!(since.is_some());

        assert!(normalize_period(Some("quarter")).is_err());
    }

    #[test]
    fn page_size_is_clamped_so_limit_never_zero() {
        let params = PickingQueryParams {
            page: Some(0),
            page_size: Some(0),
            search: None,
            status: None,
            warehouse_id: None,
            assigned_to: None,
            period: None,
        };
        assert_eq!(params.page(), 1);
        assert_eq!(params.page_size(), 1);

        let params = PickingQueryParams {
            page_size: Some(500),
            ..params
        };
        assert_eq!(params.page_size(), 100);
    }

    #[test]
    fn search_pattern_ignores_blank() {
        let params = PickingQueryParams {
            page: None,
            page_size: None,
            search: Some("   ".into()),
            status: None,
            warehouse_id: None,
            assigned_to: None,
            period: None,
        };
        assert!(params.search_pattern().is_none());

        let params = PickingQueryParams {
            search: Some(" WP-001 ".into()),
            ..params
        };
        assert_eq!(params.search_pattern().as_deref(), Some("%WP-001%"));
    }
}
