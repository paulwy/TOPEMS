//! MES Analytics 聚合 API 模块
//!
//! 提供产能利用率、能源成本、设备MTBF、交付分析、OEE仪表盘、质量帕累托等聚合分析接口。
//!
//! ## 响应契约
//! 本模块 6 个端点均直接返回业务对象（不包 `ApiResponse`），前端
//! `apps/web/src/api/mes/analytics.ts` 依赖该形状。因此错误路径返回
//! `ApiResponse` 错误体（非 2xx），成功路径仍返回裸业务对象。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Json, Router,
};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use sqlx::types::{BigDecimal, Uuid};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use tracing::{error, info};
use utoipa::ToSchema;

use topems_shared_db::decimal::big_decimal_to_f64;

use crate::shared::permission::check_subdomain_permission;
use crate::shared::AppState;

/// 分析窗口上限：超过一年的聚合会让全表扫描失去意义，同时防止 `days` 被当成扫描开关。
const MAX_WINDOW_DAYS: i64 = 365;

/// 趋势序列的返回条数上限（按「最近 N 条」截取，而不是「最早 N 条」）。
const TREND_LIMIT: i32 = 30;

/// 故障维修类型判据。`mes.equipment_maintenance_records.maintenance_type` 是前端自由
/// 字符串（varchar(50)，无 CHECK），单写 `'故障维修'` 会漏掉别名写法。
const FAULT_TYPE_FILTER: &str =
    "m.maintenance_type IN ('故障维修', '故障', 'breakdown', 'corrective')";

type AnalyticsResult<T> = Result<Json<T>, ApiResponse<serde_json::Value>>;

/// 取租户上下文。缺租户时 RLS 恒返回 0 行，若继续查询会把配置问题伪装成「暂无数据」。
fn require_tenant_id(claims: &Claims) -> Result<Uuid, ApiResponse<serde_json::Value>> {
    match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) if !t.is_nil() => Ok(t),
        _ => Err(ApiResponse::bad_request("缺少租户上下文")),
    }
}

/// 窗口天数归一：原实现直接取 `days`，负值会把起点推到未来（返回空数据），
/// 超大值等于开放全表扫描。
fn window_days(days: Option<i64>, default_days: i64) -> i64 {
    days.unwrap_or(default_days).clamp(1, MAX_WINDOW_DAYS)
}

/// 车间过滤：空白串等同未指定，避免 `workshop=''` 精确匹配空值。
fn workshop_filter(query: &AnalyticsQuery) -> Option<String> {
    query
        .workshop
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// 建立只读作用域；同时把 `guard` 与 `scope` 绑到当前作用域，供后续查询使用。
macro_rules! open_read_scope {
    ($state:expr, $txn_arc:expr, $guard:ident, $scope:ident) => {
        let mut $guard = $txn_arc.lock().await;
        let Some(txn) = $guard.as_mut() else {
            error!("rls txn missing: RLS 事务中间件未注入");
            return Err(ApiResponse::server_error("数据库事务上下文缺失"));
        };
        let Ok(mut $scope) = $state.db.scope_with(txn).await else {
            error!("建立只读作用域失败");
            return Err(ApiResponse::server_error("分析数据查询失败"));
        };
    };
}

// ==================== 数据结构 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CapacityUtilizationItem {
    pub equipment: String,
    pub date: String,
    pub shift: String,
    /// 列 `mes.capacities.utilization_rate numeric(5,2)`、刻度 0–100；
    /// 按 §2「列类型优先」以 `Decimal` 读、出网 JSON 字符串。
    pub utilization: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CapacityUtilizationResponse {
    pub heatmap: Vec<CapacityUtilizationItem>,
    /// 窗口内 `capacities.utilization_rate` 的算术平均（独立聚合，不受热力图 LIMIT 500 截断影响），
    /// `Decimal` 域算完 `round_dp(2)`（MidpointAwayFromZero）；刻度 0–100。
    pub avg_utilization: Decimal,
    pub total_equipment: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EnergyMixItem {
    pub energy_type: String,
    /// 占比（无量纲，允许 f64）。
    pub percentage: f64,
    /// 金额：出参统一 JSON 字符串（金额一律 Decimal 计算、字符串出网，前端经 parseMoney 取数）。
    pub cost: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EnergyTrendItem {
    pub date: String,
    /// 单位能耗金额（元/单位）：同样是金额，出参 JSON 字符串。
    pub kwh_per_unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorkshopCostItem {
    pub workshop: String,
    /// 金额：出参 JSON 字符串。
    pub cost: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EnergyCostResponse {
    pub per_unit_trend: Vec<EnergyTrendItem>,
    pub energy_mix: Vec<EnergyMixItem>,
    pub workshop_top_n: Vec<WorkshopCostItem>,
    /// 合计金额：出参 JSON 字符串。
    pub total_cost: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EquipmentMtbfItem {
    pub equipment_type: String,
    pub mtbf_hours: f64,
    pub mttr_hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FaultReasonItem {
    pub reason: String,
    pub frequency: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MtbfScatterItem {
    pub mtbf: f64,
    pub oee: f64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EquipmentMtbfResponse {
    pub by_equipment_type: Vec<EquipmentMtbfItem>,
    pub fault_reasons: Vec<FaultReasonItem>,
    pub scatter: Vec<MtbfScatterItem>,
    pub avg_mtbf: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeliveryTrendItem {
    pub date: String,
    pub planned: i64,
    pub delivered: i64,
    pub on_time_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeliveryAnalyticsResponse {
    pub trend: Vec<DeliveryTrendItem>,
    pub on_time_rate: f64,
    pub total_orders: i64,
    pub delayed_orders: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OeeDashboardItem {
    pub equipment_name: String,
    pub oee: f64,
    pub availability: f64,
    pub performance: f64,
    pub quality_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OeeTrendItem {
    pub date: String,
    pub oee: f64,
    pub availability: f64,
    pub performance: f64,
    pub quality_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OeeDashboardResponse {
    pub avg_oee: f64,
    pub avg_availability: f64,
    pub avg_performance: f64,
    pub avg_quality_rate: f64,
    pub by_equipment: Vec<OeeDashboardItem>,
    pub trend: Vec<OeeTrendItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QualityParetoItem {
    pub defect_type: String,
    pub count: i64,
    pub percentage: f64,
    pub cumulative_percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QualityParetoResponse {
    pub pareto: Vec<QualityParetoItem>,
    pub total_defects: i64,
    pub pass_rate: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnalyticsQuery {
    pub days: Option<i64>,
    pub workshop: Option<String>,
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/analytics/capacity-utilization",
            get(get_capacity_utilization),
        )
        .route("/analytics/energy-cost", get(get_energy_cost))
        .route("/analytics/equipment-mtbf", get(get_equipment_mtbf))
        .route("/analytics/delivery-analytics", get(get_delivery_analytics))
        .route("/analytics/oee-dashboard", get(get_oee_dashboard))
        .route("/analytics/quality-pareto", get(get_quality_pareto))
        // 前端契约兜底：模板带可选路径段 {id}，实际无路径参数 — 待上游支持
        .route(
            "/analytics/capacity-utilization/{_id}",
            get(get_capacity_utilization_alias),
        )
        .route("/analytics/energy-cost/{_id}", get(get_energy_cost_alias))
        .route(
            "/analytics/equipment-mtbf/{_id}",
            get(get_equipment_mtbf_alias),
        )
        .route(
            "/analytics/delivery-analytics/{_id}",
            get(get_delivery_analytics_alias),
        )
        .route(
            "/analytics/oee-dashboard/{_id}",
            get(get_oee_dashboard_alias),
        )
        .route(
            "/analytics/quality-pareto/{_id}",
            get(get_quality_pareto_alias),
        )
}

// ==================== Handler 实现 ====================

/// 产能利用率热力图
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/capacity-utilization",
    params(
        ("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 7）"),
        ("workshop" = Option<String>, Query, description = "车间名称过滤")
    ),
    responses(
        (status = 200, description = "产能利用率热力图", body = CapacityUtilizationResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss
)]
pub async fn get_capacity_utilization(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<CapacityUtilizationResponse> {
    info!("获取产能利用率数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 7);
    let workshop = workshop_filter(&query);

    open_read_scope!(state, txn_arc, guard, scope);

    // 先按日期倒序截断到最近 500 条，再升序输出：原实现 ORDER BY 升序 + LIMIT 500
    // 在窗口较长时保留的是最早的一段，热力图看不到最新数据。
    let result = sqlx::query_as::<_, (String, String, String, Option<Decimal>)>(
        r#"
        SELECT t.equipment, t.date, t.shift, t.utilization
        FROM (
            SELECT
                COALESCE(NULLIF(TRIM(c.work_center_name), ''), '未命名工作中心') AS equipment,
                c.capacity_date::text AS date,
                COALESCE(NULLIF(TRIM(c.shift), ''), '未分班') AS shift,
                c.utilization_rate AS utilization
            FROM mes.capacities c
            WHERE c.capacity_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
              AND c.deleted_at IS NULL
              AND c.tenant_id = $2::uuid
              AND ($3::text IS NULL OR c.workshop = $3)
            ORDER BY c.capacity_date DESC, c.work_center_name
            LIMIT 500
        ) t
        ORDER BY t.date, t.equipment
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .bind(workshop.clone())
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            error!(error = %e, "获取产能利用率失败");
            return Err(ApiResponse::server_error("获取产能利用率失败"));
        }
    };

    let heatmap: Vec<CapacityUtilizationItem> = rows
        .into_iter()
        .map(
            |(equipment, date, shift, utilization)| CapacityUtilizationItem {
                equipment,
                date,
                shift,
                utilization: utilization.unwrap_or(Decimal::ZERO),
            },
        )
        .collect();

    // KPI 必须另起一条聚合查询：热力图为了「保留最新一段」被 LIMIT 500 截断，
    // 用截断后的行求平均/数设备台数，会把窗口平均利用率与 days 语义对不上
    // （7 天 × 20 工作中心 × 3 班 ≈ 420 行，30 天 ≈ 1800 行，远超 500）。
    let kpi = sqlx::query_as::<_, (Option<Decimal>, i64)>(
        r#"
        SELECT
            AVG(c.utilization_rate)::numeric AS avg_utilization,
            COUNT(DISTINCT COALESCE(NULLIF(TRIM(c.work_center_name), ''), '未命名工作中心')) AS total_equipment
        FROM mes.capacities c
        WHERE c.capacity_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND c.deleted_at IS NULL
          AND c.tenant_id = $2::uuid
          AND ($3::text IS NULL OR c.workshop = $3)
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .bind(workshop)
    .fetch_one(&mut scope)
    .await;

    let (avg_raw, total_equipment) = match kpi {
        Ok(v) => v,
        Err(e) => {
            error!(error = %e, "获取产能 KPI 失败");
            return Err(ApiResponse::server_error("获取产能利用率失败"));
        }
    };

    let avg_utilization = avg_raw
        .unwrap_or(Decimal::ZERO)
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);

    Ok(Json(CapacityUtilizationResponse {
        heatmap,
        avg_utilization,
        total_equipment,
    }))
}

/// 能源成本分析
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/energy-cost",
    params(
        ("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 30）"),
        ("workshop" = Option<String>, Query, description = "车间名称过滤（作用于能源构成与趋势）")
    ),
    responses(
        (status = 200, description = "能源成本分析", body = EnergyCostResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
pub async fn get_energy_cost(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<EnergyCostResponse> {
    info!("获取能源成本数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 30);
    let workshop = workshop_filter(&query);

    open_read_scope!(state, txn_arc, guard, scope);

    // 从生产成本表聚合能源相关成本
    let cost_result = sqlx::query_as::<_, (String, Option<BigDecimal>)>(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(cost_category), ''), '其他') AS category,
            SUM(total_cost) AS total
        FROM mes.production_costs
        WHERE cost_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND cost_category IN ('能源', '电力', '燃气', '水', '压缩空气')
          AND deleted_at IS NULL
          AND tenant_id = $2::uuid
          AND ($3::text IS NULL OR workshop = $3)
        GROUP BY COALESCE(NULLIF(TRIM(cost_category), ''), '其他')
        ORDER BY total DESC
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .bind(workshop.as_deref())
    .fetch_all(&mut scope)
    .await;

    let (energy_mix, total_cost) = match cost_result {
        Ok(rows) => {
            // 金额在 Decimal 上求和（不经 float8），只在算占比时降级成 f64。
            let total: BigDecimal = rows
                .iter()
                .filter_map(|(_, c)| c.clone())
                .fold(BigDecimal::from(0), |acc, v| acc + v);
            let total_f64 = big_decimal_to_f64(Some(total.clone()));
            let mix: Vec<EnergyMixItem> = rows
                .into_iter()
                .map(|(category, cost)| {
                    let c = cost.unwrap_or_else(|| BigDecimal::from(0));
                    let c_f64 = big_decimal_to_f64(Some(c.clone()));
                    EnergyMixItem {
                        energy_type: category,
                        percentage: if total_f64 > 0.0 {
                            (c_f64 / total_f64) * 100.0
                        } else {
                            0.0
                        },
                        cost: c.to_string(),
                    }
                })
                .collect();
            (mix, total.to_string())
        }
        Err(e) => {
            error!(error = %e, "获取能源成本失败");
            return Err(ApiResponse::server_error("获取能源成本失败"));
        }
    };

    // 单位能耗趋势：取最近 TREND_LIMIT 天再升序输出
    let trend_result = sqlx::query_as::<_, (String, Option<BigDecimal>)>(
        r#"
        SELECT t.date, t.kwh_per_unit
        FROM (
            SELECT
                cost_date::text AS date,
                -- 两参 round 只接受 numeric：total_cost 是 NUMERIC、quantity 是 double precision，
                -- 相除得 float8，必须先转 numeric（仓内其余 7 处两参 ROUND 同口径），
                -- 否则 round(float8, int) 解析不了，且该列解码进 BigDecimal 会失败。
                ROUND(AVG(total_cost / NULLIF(quantity, 0)::numeric)::numeric, 2) AS kwh_per_unit
            FROM mes.production_costs
            WHERE cost_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
              AND cost_category IN ('能源', '电力', '燃气')
              AND deleted_at IS NULL
              AND tenant_id = $2::uuid
              AND ($3::text IS NULL OR workshop = $3)
            GROUP BY cost_date
            ORDER BY cost_date DESC
            LIMIT 30
        ) t
        ORDER BY t.date
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .bind(workshop.as_deref())
    .fetch_all(&mut scope)
    .await;

    let per_unit_trend: Vec<EnergyTrendItem> = match trend_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(date, kwh)| EnergyTrendItem {
                date,
                kwh_per_unit: kwh.unwrap_or_else(|| BigDecimal::from(0)).to_string(),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取能源趋势失败");
            return Err(ApiResponse::server_error("获取能源趋势失败"));
        }
    };

    // 车间成本排名：横向对比，故意不叠加 workshop 过滤，否则排名只剩一行
    let workshop_result = sqlx::query_as::<_, (String, Option<BigDecimal>)>(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(workshop), ''), '未分车间') AS workshop,
            SUM(total_cost) AS cost
        FROM mes.production_costs
        WHERE cost_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        GROUP BY COALESCE(NULLIF(TRIM(workshop), ''), '未分车间')
        ORDER BY cost DESC
        LIMIT 10
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let workshop_top_n: Vec<WorkshopCostItem> = match workshop_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(workshop, cost)| WorkshopCostItem {
                workshop,
                cost: cost.unwrap_or_else(|| BigDecimal::from(0)).to_string(),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取车间成本失败");
            return Err(ApiResponse::server_error("获取车间成本失败"));
        }
    };

    Ok(Json(EnergyCostResponse {
        per_unit_trend,
        energy_mix,
        workshop_top_n,
        total_cost,
    }))
}

/// 设备 MTBF 分析
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/equipment-mtbf",
    params(("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 90）")),
    responses(
        (status = 200, description = "设备 MTBF 分析", body = EquipmentMtbfResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_equipment_mtbf(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<EquipmentMtbfResponse> {
    info!("获取设备MTBF数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 90);

    open_read_scope!(state, txn_arc, guard, scope);

    // 按设备类型统计 MTTR 与故障次数（MTBF 在内存里按窗口时长/次数换算）
    let mtbf_sql = format!(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(e.equipment_type), ''), '其他') AS equipment_type,
            COUNT(*) AS fault_count,
            AVG(EXTRACT(EPOCH FROM (m.completed_at - m.started_at)) / 3600.0)::float8 AS mttr_hours
        FROM mes.equipment_maintenance_records m
        LEFT JOIN mes.equipment e ON m.equipment_id = e.id AND e.deleted_at IS NULL
        WHERE m.started_at >= CURRENT_TIMESTAMP - $1 * INTERVAL '1 day'
          AND {FAULT_TYPE_FILTER}
          AND m.deleted_at IS NULL
          AND m.tenant_id = $2::uuid
        GROUP BY COALESCE(NULLIF(TRIM(e.equipment_type), ''), '其他')
        ORDER BY fault_count DESC
        LIMIT 50
        "#
    );

    let mtbf_result =
        sqlx::query_as::<_, (String, Option<i64>, Option<f64>)>(sqlx::AssertSqlSafe(mtbf_sql))
            .bind(days)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await;

    // MTBF = 观测窗口可用时长 / 故障次数；原实现用 `720 - MTTR*10` 反推，纯属编造。
    let window_hours = days as f64 * 24.0;
    let by_equipment_type: Vec<EquipmentMtbfItem> = match mtbf_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(eq_type, fault_count, mttr)| {
                let count = fault_count.unwrap_or(0);
                EquipmentMtbfItem {
                    equipment_type: eq_type,
                    mtbf_hours: if count > 0 {
                        window_hours / count as f64
                    } else {
                        0.0
                    },
                    mttr_hours: mttr.unwrap_or(0.0),
                }
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取MTBF数据失败");
            return Err(ApiResponse::server_error("获取设备MTBF失败"));
        }
    };

    // 故障原因统计
    let fault_sql = format!(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(m.fault_reason), ''), '未填写') AS reason,
            COUNT(*) AS frequency
        FROM mes.equipment_maintenance_records m
        WHERE m.started_at >= CURRENT_TIMESTAMP - $1 * INTERVAL '1 day'
          AND {FAULT_TYPE_FILTER}
          AND m.deleted_at IS NULL
          AND m.tenant_id = $2::uuid
        GROUP BY COALESCE(NULLIF(TRIM(m.fault_reason), ''), '未填写')
        ORDER BY frequency DESC
        LIMIT 10
        "#
    );

    let fault_result = sqlx::query_as::<_, (String, Option<i64>)>(sqlx::AssertSqlSafe(fault_sql))
        .bind(days)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;

    let fault_reasons: Vec<FaultReasonItem> = match fault_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(reason, freq)| FaultReasonItem {
                reason,
                frequency: freq.unwrap_or(0),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取故障原因失败");
            return Err(ApiResponse::server_error("获取故障原因失败"));
        }
    };

    // MTBF vs OEE 散点：MTBF 由故障次数推出，OEE 由同设备同窗口均值给出。
    // 原实现 `500 + RANDOM() * 300` 每次请求都给不同 MTBF，散点无法解读。
    let scatter_sql = format!(
        r#"
        SELECT x.label, x.oee, x.mtbf
        FROM (
            SELECT
                COALESCE(NULLIF(TRIM(e.equipment_name), ''), '未命名设备') AS label,
                COALESCE((
                    SELECT AVG(o.oee)::float8 * 100
                    FROM mes.equipment_oee o
                    WHERE o.equipment_id = e.id
                      AND o.deleted_at IS NULL
                      AND o.tenant_id = $2::uuid
                      AND o.record_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
                ), 0) AS oee,
                (($1 * 24)::float8 / GREATEST(COUNT(*), 1)::float8) AS mtbf
            FROM mes.equipment_maintenance_records m
            JOIN mes.equipment e ON m.equipment_id = e.id AND e.deleted_at IS NULL
            WHERE m.started_at >= CURRENT_TIMESTAMP - $1 * INTERVAL '1 day'
              AND {FAULT_TYPE_FILTER}
              AND m.deleted_at IS NULL
              AND m.tenant_id = $2::uuid
            GROUP BY e.id, e.equipment_name
        ) x
        ORDER BY x.mtbf ASC
        LIMIT 20
        "#
    );

    let scatter_result =
        sqlx::query_as::<_, (String, Option<f64>, Option<f64>)>(sqlx::AssertSqlSafe(scatter_sql))
            .bind(days)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await;

    let scatter: Vec<MtbfScatterItem> = match scatter_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(label, oee, mtbf)| MtbfScatterItem {
                label,
                oee: oee.unwrap_or(0.0),
                mtbf: mtbf.unwrap_or(0.0),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取散点数据失败");
            return Err(ApiResponse::server_error("获取 MTBF 散点失败"));
        }
    };

    let avg_mtbf = if by_equipment_type.is_empty() {
        0.0
    } else {
        by_equipment_type.iter().map(|b| b.mtbf_hours).sum::<f64>() / by_equipment_type.len() as f64
    };

    Ok(Json(EquipmentMtbfResponse {
        by_equipment_type,
        fault_reasons,
        scatter,
        avg_mtbf,
    }))
}

/// 交付分析
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/delivery-analytics",
    params(("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 30）")),
    responses(
        (status = 200, description = "交付分析", body = DeliveryAnalyticsResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_delivery_analytics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<DeliveryAnalyticsResponse> {
    info!("获取交付分析数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 30);

    open_read_scope!(state, txn_arc, guard, scope);

    let result = sqlx::query_as::<_, (String, Option<i64>, Option<i64>, Option<f64>, Option<i64>, Option<i64>)>(
        r#"
        SELECT t.date, t.planned, t.delivered, t.on_time_rate, t.on_time_count, t.overdue
        FROM (
            SELECT
                planned_end_date::text AS date,
                COUNT(*) AS planned,
                COUNT(*) FILTER (WHERE status IN ('completed', 'closed')) AS delivered,
                CASE
                    WHEN COUNT(*) > 0 THEN
                        (COUNT(*) FILTER (
                            WHERE status IN ('completed', 'closed') AND actual_end_date <= planned_end_date
                        ))::float8 / COUNT(*)::float8 * 100
                    ELSE 0
                END AS on_time_rate,
                COUNT(*) FILTER (
                    WHERE status IN ('completed', 'closed') AND actual_end_date <= planned_end_date
                ) AS on_time_count,
                COUNT(*) FILTER (
                    WHERE status NOT IN ('completed', 'closed') AND planned_end_date < CURRENT_DATE
                ) AS overdue
            FROM mes.production_orders
            WHERE planned_end_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
              AND deleted_at IS NULL
              AND tenant_id = $2::uuid
            GROUP BY planned_end_date
            ORDER BY planned_end_date DESC
            LIMIT 30
        ) t
        ORDER BY t.date
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            error!(error = %e, "获取交付分析失败");
            return Err(ApiResponse::server_error("获取交付分析失败"));
        }
    };

    let trend: Vec<DeliveryTrendItem> = rows
        .iter()
        .map(|(date, planned, delivered, rate, _, _)| DeliveryTrendItem {
            date: date.clone(),
            planned: planned.unwrap_or(0),
            delivered: delivered.unwrap_or(0),
            on_time_rate: rate.unwrap_or(0.0),
        })
        .collect();

    let total_orders: i64 = trend.iter().map(|t| t.planned).sum();
    // 延期订单 = 计划日期已过且仍未完成；原实现用 `planned - delivered`，
    // 把「还没到期的在制订单」也算成延期，且可能为负数。
    let delayed_orders: i64 = rows.iter().map(|(_, _, _, _, _, on)| on.unwrap_or(0)).sum();
    let total_on_time: i64 = rows.iter().map(|(_, _, _, _, n, _)| n.unwrap_or(0)).sum();
    let total_delivered: i64 = trend.iter().map(|t| t.delivered).sum();
    let on_time_rate = if total_delivered > 0 {
        (total_on_time as f64 / total_delivered as f64) * 100.0
    } else {
        0.0
    };

    Ok(Json(DeliveryAnalyticsResponse {
        trend,
        on_time_rate,
        total_orders,
        delayed_orders,
    }))
}

/// OEE 仪表盘
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/oee-dashboard",
    params(("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 7）")),
    responses(
        (status = 200, description = "OEE 仪表盘", body = OeeDashboardResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_oee_dashboard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<OeeDashboardResponse> {
    info!("获取OEE仪表盘数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 7);

    open_read_scope!(state, txn_arc, guard, scope);

    // mes.equipment_oee 的 oee / availability / performance 是 numeric(5,4)，
    // 物理上只能存 0-1 小数，故读侧乘 100 得百分比。
    // quality_rate 已被 20261221205000 放宽为 numeric(18,4)，历史数据里可能混有
    // 0-100 的写法，这里用阈值兜住两种口径，避免出现 9500%。
    let equipment_result =
        sqlx::query_as::<_, (String, Option<f64>, Option<f64>, Option<f64>, Option<f64>)>(
            r#"
        SELECT
            COALESCE(NULLIF(TRIM(e.equipment_name), ''), '未命名设备') AS equipment_name,
            AVG(o.oee)::float8 * 100 AS oee,
            AVG(o.availability)::float8 * 100 AS availability,
            AVG(o.performance)::float8 * 100 AS performance,
            CASE
                WHEN AVG(o.quality_rate) > 1.5 THEN AVG(o.quality_rate)::float8
                ELSE AVG(o.quality_rate)::float8 * 100
            END AS quality_rate
        FROM mes.equipment_oee o
        LEFT JOIN mes.equipment e ON o.equipment_id = e.id AND e.deleted_at IS NULL
        WHERE o.record_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND o.deleted_at IS NULL
          AND o.tenant_id = $2::uuid
        GROUP BY e.equipment_name
        ORDER BY oee DESC
        LIMIT 20
        "#,
        )
        .bind(days)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;

    let by_equipment: Vec<OeeDashboardItem> = match equipment_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(name, oee, avail, perf, qual)| OeeDashboardItem {
                equipment_name: name,
                oee: oee.unwrap_or(0.0),
                availability: avail.unwrap_or(0.0),
                performance: perf.unwrap_or(0.0),
                quality_rate: qual.unwrap_or(0.0),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取设备OEE失败");
            return Err(ApiResponse::server_error("获取 OEE 设备排行失败"));
        }
    };

    // OEE 趋势：取最近 TREND_LIMIT 天再升序输出
    let trend_result =
        sqlx::query_as::<_, (String, Option<f64>, Option<f64>, Option<f64>, Option<f64>)>(
            r#"
        SELECT t.date, t.oee, t.availability, t.performance, t.quality_rate
        FROM (
            SELECT
                record_date::text AS date,
                AVG(oee)::float8 * 100 AS oee,
                AVG(availability)::float8 * 100 AS availability,
                AVG(performance)::float8 * 100 AS performance,
                CASE
                    WHEN AVG(quality_rate) > 1.5 THEN AVG(quality_rate)::float8
                    ELSE AVG(quality_rate)::float8 * 100
                END AS quality_rate
            FROM mes.equipment_oee
            WHERE record_date >= CURRENT_DATE - $1 * INTERVAL '1 day'
              AND deleted_at IS NULL
              AND tenant_id = $2::uuid
            GROUP BY record_date
            ORDER BY record_date DESC
            LIMIT 30
        ) t
        ORDER BY t.date
        "#,
        )
        .bind(days)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;

    let trend: Vec<OeeTrendItem> = match trend_result {
        Ok(rows) => rows
            .into_iter()
            .map(|(date, oee, avail, perf, qual)| OeeTrendItem {
                date,
                oee: oee.unwrap_or(0.0),
                availability: avail.unwrap_or(0.0),
                performance: perf.unwrap_or(0.0),
                quality_rate: qual.unwrap_or(0.0),
            })
            .collect(),
        Err(e) => {
            error!(error = %e, "获取OEE趋势失败");
            return Err(ApiResponse::server_error("获取 OEE 趋势失败"));
        }
    };

    let avg_of = |f: fn(&OeeDashboardItem) -> f64| -> f64 {
        if by_equipment.is_empty() {
            0.0
        } else {
            by_equipment.iter().map(f).sum::<f64>() / by_equipment.len() as f64
        }
    };

    Ok(Json(OeeDashboardResponse {
        avg_oee: avg_of(|b| b.oee),
        avg_availability: avg_of(|b| b.availability),
        avg_performance: avg_of(|b| b.performance),
        avg_quality_rate: avg_of(|b| b.quality_rate),
        by_equipment,
        trend,
    }))
}

/// 质量帕累托
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/quality-pareto",
    params(("days" = Option<i64>, Query, description = "统计窗口天数（1-365，默认 30）")),
    responses(
        (status = 200, description = "质量帕累托", body = QualityParetoResponse),
        (status = 400, description = "缺少租户上下文"),
        (status = 403, description = "无 mes:read 权限"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "mes"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_quality_pareto(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<QualityParetoResponse> {
    info!("获取质量帕累托数据");
    check_subdomain_permission(&claims, "mes:analytics:read").await?;
    let tenant_id = require_tenant_id(&claims)?;
    let days = window_days(query.days, 30);

    open_read_scope!(state, txn_arc, guard, scope);

    // mes.quality_inspections.inspection_time 在 20261007140000 被改成 TEXT，
    // 空串直接 ::timestamp 会抛 22007 让整条查询失败，这里先 NULLIF 掉空串。
    // 缺陷判据兼容两种落库方式：result 文案，或不合格数量 > 0。
    let result = sqlx::query_as::<_, (String, Option<i64>)>(
        r#"
        SELECT t.defect_type, t.cnt
        FROM (
            SELECT
                COALESCE(NULLIF(TRIM(memo), ''), '未分类') AS defect_type,
                COUNT(*) AS cnt
            FROM mes.quality_inspections
            WHERE NULLIF(TRIM(inspection_time), '')::timestamp >= CURRENT_DATE - $1 * INTERVAL '1 day'
              AND (result = '不合格' OR COALESCE(unqualified_quantity, 0) > 0)
              AND deleted_at IS NULL
              AND tenant_id = $2::uuid
            GROUP BY COALESCE(NULLIF(TRIM(memo), ''), '未分类')
            ORDER BY cnt DESC
            LIMIT 20
        ) t
        ORDER BY t.cnt DESC
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let items: Vec<(String, i64)> = match result {
        Ok(rows) => rows
            .into_iter()
            .map(|(defect_type, count)| (defect_type, count.unwrap_or(0)))
            .collect(),
        Err(e) => {
            error!(error = %e, "获取质量帕累托失败");
            return Err(ApiResponse::server_error("获取质量帕累托失败"));
        }
    };

    // 真实缺陷总数：原实现只累加 TOP20 截断后的行数，百分比被人为抬高。
    let total_defects: i64 = sqlx::query_scalar::<_, Option<i64>>(
        r#"
        SELECT COUNT(*)
        FROM mes.quality_inspections
        WHERE NULLIF(TRIM(inspection_time), '')::timestamp >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND (result = '不合格' OR COALESCE(unqualified_quantity, 0) > 0)
          AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| {
        error!(error = %e, "获取缺陷总数失败");
        ApiResponse::server_error("获取质量帕累托失败")
    })?
    .unwrap_or(0);

    let mut cumulative = 0.0;
    let pareto: Vec<QualityParetoItem> = items
        .into_iter()
        .map(|(defect_type, count)| {
            let percentage = if total_defects > 0 {
                (count as f64 / total_defects as f64) * 100.0
            } else {
                0.0
            };
            cumulative += percentage;
            QualityParetoItem {
                defect_type,
                count,
                percentage,
                cumulative_percentage: cumulative,
            }
        })
        .collect();

    // 合格率优先用数量口径（quantity / qualified_quantity 是本模块写入的权威字段），
    // 数量全空时退化到 result = '合格' 的单据张数口径。
    let pass_result = sqlx::query_as::<_, (Option<f64>, Option<f64>, Option<i64>, Option<i64>)>(
        r#"
        SELECT
            COALESCE(SUM(qualified_quantity), 0)::float8 AS passed_qty,
            COALESCE(SUM(quantity), 0)::float8 AS total_qty,
            COUNT(*) FILTER (WHERE result = '合格') AS passed_cnt,
            COUNT(*) AS total_cnt
        FROM mes.quality_inspections
        WHERE NULLIF(TRIM(inspection_time), '')::timestamp >= CURRENT_DATE - $1 * INTERVAL '1 day'
          AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        "#,
    )
    .bind(days)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| {
        error!(error = %e, "获取合格率失败");
        ApiResponse::server_error("获取合格率失败")
    })?;

    let passed_qty = pass_result.0.unwrap_or(0.0);
    let total_qty = pass_result.1.unwrap_or(0.0);
    let passed_cnt = pass_result.2.unwrap_or(0);
    let total_cnt = pass_result.3.unwrap_or(0);
    let pass_rate = if total_qty > 0.0 {
        (passed_qty / total_qty) * 100.0
    } else if total_cnt > 0 {
        (passed_cnt as f64 / total_cnt as f64) * 100.0
    } else {
        0.0
    };

    Ok(Json(QualityParetoResponse {
        pareto,
        total_defects,
        pass_rate,
    }))
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/capacity-utilization/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/capacity-utilization", body = CapacityUtilizationResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_capacity_utilization_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<CapacityUtilizationResponse> {
    get_capacity_utilization(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/delivery-analytics/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/delivery-analytics", body = DeliveryAnalyticsResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_delivery_analytics_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<DeliveryAnalyticsResponse> {
    get_delivery_analytics(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/energy-cost/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/energy-cost", body = EnergyCostResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_energy_cost_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<EnergyCostResponse> {
    get_energy_cost(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/equipment-mtbf/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/equipment-mtbf", body = EquipmentMtbfResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_equipment_mtbf_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<EquipmentMtbfResponse> {
    get_equipment_mtbf(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/oee-dashboard/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/oee-dashboard", body = OeeDashboardResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_oee_dashboard_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<OeeDashboardResponse> {
    get_oee_dashboard(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/quality-pareto/{_id}",
    tag = "mes",
    params(("_id" = String, Path, description = "占位段，忽略")),
    responses((status = 200, description = "同 /api/mes/analytics/quality-pareto", body = QualityParetoResponse), (status = 500, description = "服务内部错误")),
)]
pub async fn get_quality_pareto_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AnalyticsResult<QualityParetoResponse> {
    get_quality_pareto(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn claims_with_tenant(tenant: Option<&str>) -> Claims {
        serde_json::from_value(serde_json::json!({
            "sub": "00000000-0000-0000-0000-0000000000ff",
            "username": "analytics-tester",
            "role": "user",
            "roles": [],
            "permissions": [],
            "is_superuser": false,
            "exp": 0,
            "iat": 0,
            "email": null,
            "department": null,
            "tenant_id": tenant,
            "department_id": null,
            "position_id": null,
            "position_code": null,
            "must_change_password": false
        }))
        .unwrap()
    }

    #[test]
    fn window_days_clamps_into_supported_range() {
        // 负值会把起点推到未来，超大值等于开放全表扫描。
        assert_eq!(window_days(Some(-30), 7), 1);
        assert_eq!(window_days(Some(0), 7), 1);
        assert_eq!(window_days(None, 7), 7);
        assert_eq!(window_days(Some(90), 30), 90);
        assert_eq!(window_days(Some(10_000), 30), MAX_WINDOW_DAYS);
    }

    #[test]
    fn workshop_filter_treats_blank_as_unset() {
        assert_eq!(
            workshop_filter(&AnalyticsQuery {
                days: None,
                workshop: None
            }),
            None
        );
        assert_eq!(
            workshop_filter(&AnalyticsQuery {
                days: None,
                workshop: Some("   ".to_string())
            }),
            None
        );
        assert_eq!(
            workshop_filter(&AnalyticsQuery {
                days: None,
                workshop: Some(" 一号车间 ".to_string())
            }),
            Some("一号车间".to_string())
        );
    }

    #[test]
    fn require_tenant_id_rejects_missing_and_nil() {
        // 缺租户时 RLS 恒返回 0 行，必须显式 400 而不是装作「暂无数据」。
        assert!(require_tenant_id(&claims_with_tenant(None)).is_err());
        assert!(require_tenant_id(&claims_with_tenant(Some("not-a-uuid"))).is_err());
        assert!(require_tenant_id(&claims_with_tenant(Some(
            "00000000-0000-0000-0000-000000000000"
        )))
        .is_err());
        assert_eq!(
            require_tenant_id(&claims_with_tenant(Some(
                "3f1a6f2e-0f3d-4a5b-8c7d-9e0f1a2b3c4d"
            )))
            .unwrap(),
            Uuid::parse_str("3f1a6f2e-0f3d-4a5b-8c7d-9e0f1a2b3c4d").unwrap()
        );
    }

    #[test]
    fn fault_type_filter_covers_legacy_and_alias_values() {
        // maintenance_type 是自由字符串，判据必须同时覆盖中文主值与常见别名。
        assert!(FAULT_TYPE_FILTER.contains("故障维修"));
        assert!(FAULT_TYPE_FILTER.contains("breakdown"));
        assert!(FAULT_TYPE_FILTER.contains("corrective"));
    }

    #[test]
    fn trend_limit_is_bounded() {
        // 常量断言放进 const 块：运行期 assert! 对纯常量会被 clippy 判
        // `assertions_on_constants`（-D warnings 下直接红，2027-01-01 CI 实证），
        // 改成编译期断言后语义不变（越界即编译失败），测试体保留占位。
        const { assert!(TREND_LIMIT > 0 && TREND_LIMIT <= 60) };
    }
}
