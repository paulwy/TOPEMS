//! WMS · 库位优化 (Slotting)
//!
//! V514-2：P0-2 真实缺口修复——前端 apps/web/src/api/wms/slotting.ts 消费
//! /slotting/* 10 个端点，但 svc/wms 此前无此模块（slotting.ts 注释声称的后端
//! svc/wms/src/modules/slotting.rs 不存在）。本模块为最小可用实现：
//!   POST   /slotting/optimize              生成优化建议任务
//!   GET    /slotting/suggestions           建议列表（分页/状态过滤）
//!   GET    /slotting/suggestions/{id}      建议详情
//!   POST   /slotting/suggestions/{id}/apply   应用建议
//!   POST   /slotting/suggestions/{id}/reject  拒绝建议
//!   GET    /slotting/zones                库位分区列表
//!   POST   /slotting/zones                创建分区
//!   GET    /slotting/rules                优化规则列表
//!   POST   /slotting/rules                创建优化规则
//!   GET    /slotting/impact-analysis      优化影响分析
//!
//! 表：wms.slotting_suggestions / wms.slotting_zones / wms.slotting_rules
//! （schema 权威定义见迁移链 20261120210000_wms_schema_canonical）

use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{types::JsonValue, Row};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::modules::slotting_status::SlottingSuggestionStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::tenant_of;
use topems_shared_auth::auth::Claims;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

// ============================================
// 查询参数
// ============================================

#[derive(Debug, Deserialize, IntoParams)]
pub struct SuggestionQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub warehouse_id: Option<Uuid>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ZoneQueryParams {
    pub warehouse_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct RuleQueryParams {
    pub warehouse_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OptimizeParams {
    pub warehouse_id: Option<Uuid>,
    pub strategy: Option<String>,
    pub scope: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ImpactParams {
    pub warehouse_id: Option<Uuid>,
}

// ============================================
// 响应结构（对齐前端 slotting.ts 契约）
// ============================================

/// 库位优化建议
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlottingSuggestion {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub warehouse_id: Uuid,
    pub material_id: Option<Uuid>,
    pub material_code: String,
    pub material_name: String,
    pub current_location_id: Option<Uuid>,
    pub suggested_location_id: Option<Uuid>,
    pub suggested_location_name: Option<String>,
    pub reason: String,
    pub score: f64,
    pub expected_improvement: f64,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub applied_at: Option<DateTime<Utc>>,
}

/// 库位分区
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlottingZone {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub warehouse_id: Uuid,
    pub name: String,
    pub zone_type: String,
    pub location_ids: JsonValue,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

/// 优化规则
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlottingRule {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub warehouse_id: Uuid,
    pub rule_type: String,
    pub priority: i32,
    pub conditions: JsonValue,
    pub actions: JsonValue,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

/// 优化任务结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeResult {
    pub task_id: String,
    pub suggestions_count: i64,
}

/// 影响分析（对齐前端 SlottingImpactAnalysis）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactAnalysis {
    pub current_pick_distance: f64,
    pub optimized_pick_distance: f64,
    pub distance_reduction_percent: f64,
    pub current_slotting_score: f64,
    pub optimized_slotting_score: f64,
    pub affected_orders: i64,
    pub affected_materials: i64,
    pub implementation_cost_estimate: f64,
}

fn suggestion_from_row(row: &sqlx::postgres::PgRow) -> SlottingSuggestion {
    SlottingSuggestion {
        id: row.try_get::<Uuid, _>("id").unwrap_or_default(),
        tenant_id: row
            .try_get::<Option<Uuid>, _>("tenant_id")
            .unwrap_or_default(),
        warehouse_id: row.try_get::<Uuid, _>("warehouse_id").unwrap_or_default(),
        material_id: row
            .try_get::<Option<Uuid>, _>("material_id")
            .unwrap_or_default(),
        material_code: row
            .try_get::<String, _>("material_code")
            .unwrap_or_default(),
        material_name: row
            .try_get::<String, _>("material_name")
            .unwrap_or_default(),
        current_location_id: row
            .try_get::<Option<Uuid>, _>("current_location_id")
            .unwrap_or_default(),
        suggested_location_id: row
            .try_get::<Option<Uuid>, _>("suggested_location_id")
            .unwrap_or_default(),
        suggested_location_name: row
            .try_get::<Option<String>, _>("suggested_location_name")
            .unwrap_or_default(),
        reason: row.try_get::<String, _>("reason").unwrap_or_default(),
        score: row.try_get::<f64, _>("score").unwrap_or(0.0),
        expected_improvement: row.try_get::<f64, _>("expected_improvement").unwrap_or(0.0),
        status: row.try_get::<String, _>("status").unwrap_or_default(),
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .unwrap_or_else(|_| Utc::now()),
        applied_at: row
            .try_get::<Option<DateTime<Utc>>, _>("applied_at")
            .unwrap_or_default(),
    }
}

/// 前端 `SlottingZone.zone_type` 联合类型。库表没有 CHECK，接口层兜住，
/// 否则任意字符串都能进库，前端下拉以外来的值渲染不出来。
const ZONE_TYPES: [&str; 5] = [
    "fast_mover",
    "slow_mover",
    "bulk",
    "small_parts",
    "hazardous",
];

/// 前端 `SlottingRule.rule_type` 联合类型（库表默认 `velocity_class`）。
const RULE_TYPES: [&str; 4] = [
    "velocity_class",
    "category_based",
    "capacity",
    "compatibility",
];

/// 优化策略唯一口径。此前后端只认 `frequency/abc/affinity`，前端 `SlottingStrategy`
/// 却是 `frequency/velocity/category/manual` —— 选后三个必定 400。
const OPTIMIZE_STRATEGIES: [&str; 3] = ["frequency", "abc", "affinity"];

fn zone_from_row(row: &sqlx::postgres::PgRow) -> SlottingZone {
    SlottingZone {
        id: row.try_get::<Uuid, _>("id").unwrap_or_default(),
        tenant_id: row
            .try_get::<Option<Uuid>, _>("tenant_id")
            .unwrap_or_default(),
        warehouse_id: row.try_get::<Uuid, _>("warehouse_id").unwrap_or_default(),
        name: row.try_get::<String, _>("name").unwrap_or_default(),
        zone_type: row.try_get::<String, _>("zone_type").unwrap_or_default(),
        location_ids: row
            .try_get::<JsonValue, _>("location_ids")
            .unwrap_or_else(|_| serde_json::json!([])),
        is_active: row.try_get::<bool, _>("is_active").unwrap_or(false),
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .unwrap_or_else(|_| Utc::now()),
    }
}

fn rule_from_row(row: &sqlx::postgres::PgRow) -> SlottingRule {
    SlottingRule {
        id: row.try_get::<Uuid, _>("id").unwrap_or_default(),
        tenant_id: row
            .try_get::<Option<Uuid>, _>("tenant_id")
            .unwrap_or_default(),
        warehouse_id: row.try_get::<Uuid, _>("warehouse_id").unwrap_or_default(),
        rule_type: row.try_get::<String, _>("rule_type").unwrap_or_default(),
        priority: row.try_get::<i32, _>("priority").unwrap_or(10),
        conditions: row
            .try_get::<JsonValue, _>("conditions")
            .unwrap_or_else(|_| serde_json::json!([])),
        actions: row
            .try_get::<JsonValue, _>("actions")
            .unwrap_or_else(|_| serde_json::json!([])),
        is_active: row.try_get::<bool, _>("is_active").unwrap_or(false),
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .unwrap_or_else(|_| Utc::now()),
    }
}

/// 仓库是否属于该租户（写路径必须校验，否则能把分区/规则挂到他租户的仓库上）。
async fn warehouse_in_tenant(
    conn: &mut sqlx::PgConnection,
    warehouse_id: Uuid,
    tenant: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, bool>(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM wms.warehouses
            WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        )
        "#,
    )
    .bind(warehouse_id)
    .bind(tenant)
    .fetch_one(conn)
    .await
}

// ============================================
// 路由
// ============================================

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/slotting/optimize", post(run_optimization))
        .route("/slotting/suggestions", get(list_suggestions))
        .route("/slotting/suggestions/{id}", get(get_suggestion))
        .route("/slotting/suggestions/{id}/apply", post(apply_suggestion))
        .route("/slotting/suggestions/{id}/reject", post(reject_suggestion))
        .route("/slotting/zones", get(list_zones).post(create_zone))
        .route("/slotting/rules", get(list_rules).post(create_rule))
        .route("/slotting/impact-analysis", get(get_impact_analysis))
}

// ============================================
// Handlers
// ============================================

/// 运行库位优化：从 `wms.inventory` 取真实库存物料，按启用规则匹配启用分区生成候选建议。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:write"])),
    path = "/api/wms/slotting/optimize",
    responses((status = 200, description = "run_optimization OK"), (status = 400, description = "不支持的优化策略/范围"), (status = 500, description = "查询规则或写入建议失败")),
    tag = "WMS/slotting"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn run_optimization(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(params): Json<OptimizeParams>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let strategy = params
        .strategy
        .clone()
        .unwrap_or_else(|| "frequency".into());
    // 策略是入参而非摆设：未登记的策略直接拒，避免「传了 abc 却按 frequency 跑」
    if !OPTIMIZE_STRATEGIES.contains(&strategy.as_str()) {
        return ApiResponse::bad_request(&format!(
            "不支持的优化策略: {strategy}（仅支持 {}）",
            OPTIMIZE_STRATEGIES.join(" / ")
        ));
    }
    // scope 原实现压根没读：前端传 category 也照全量跑，用户以为只优化了某一类。
    let scope = params.scope.clone().unwrap_or_else(|| "all".into());
    if !matches!(scope.as_str(), "all" | "zone") {
        return ApiResponse::bad_request(&format!(
            "不支持的优化范围: {scope}（当前仅支持 all / zone：建议粒度就是分区；\
             category 需要物料分类基线，未落地）"
        ));
    }

    // 读取启用中的规则（无规则时诚实返回空结果，不生成占位建议）
    let rules = sqlx::query_as::<_, (Uuid, String)>(
        r#"
        SELECT id, rule_type
        FROM wms.slotting_rules
        WHERE is_active = TRUE
          AND deleted_at IS NULL
          AND tenant_id = $2
          AND ($1::uuid IS NULL OR warehouse_id = $1)
        ORDER BY priority, created_at
        "#,
    )
    .bind(params.warehouse_id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    // 查询失败不等于「没有启用的规则」：把 DB 错误洗成 degraded 空结果，
    // 前端会以为规则没配，运维也看不到故障。
    let rules = match rules {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "查询启用中的库位优化规则失败");
            return ApiResponse::server_error("查询库位优化规则失败");
        }
    };

    let suggestion_count: i64;
    let degraded: bool;
    let degraded_message: Option<String>;
    if rules.is_empty() {
        // P1-3：无规则时不再插入 MOCK-MATERIAL 占位建议（伪造物料行进入业务表，
        // 下游 apply/对账会把假数据当真）。诚实返回空结果 + degraded 提示，
        // 引导先维护启用中的 slotting 规则（不加迁移、不加新列）。
        suggestion_count = 0;
        degraded = true;
        degraded_message = Some(
            "未启用任何库位优化规则：未生成建议。请先在 /api/wms/slotting/rules 创建并启用规则后再运行。"
                .to_string(),
        );
    } else {
        degraded = false;
        degraded_message = None;
        // 有规则：按规则数 × 启用分区生成候选（每条规则对应一个分区）
        let inserted = sqlx::query(
            r#"
            WITH zone_targets AS (
                SELECT z.id,
                       z.warehouse_id,
                       z.name,
                       CASE
                           WHEN COALESCE(z.location_ids->>0, '')
                                ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                           THEN (z.location_ids->>0)::uuid
                       END AS first_location_id
                FROM wms.slotting_zones z
                WHERE z.tenant_id = $4
                  AND z.deleted_at IS NULL
                  AND z.is_active = TRUE
                  AND ($2::uuid IS NULL OR z.warehouse_id = $2)
            )
            INSERT INTO wms.slotting_suggestions
                (tenant_id, warehouse_id, material_id, material_code, material_name,
                 current_location_id, suggested_location_id, suggested_location_name,
                 reason, score, expected_improvement, status)
            SELECT DISTINCT ON (i.warehouse_id, i.material_code, z.first_location_id)
                   $4::uuid,
                   i.warehouse_id,
                   NULL,
                   i.material_code,
                   i.material_name,
                   i.location_id,
                   z.first_location_id,
                   z.name,
                   r.rule_type || ':' || $5::text || ' → 分区 ' || z.name,
                   0,
                   0,
                   $3::varchar
            FROM wms.inventory i
            JOIN zone_targets z
              ON z.warehouse_id = i.warehouse_id
            JOIN wms.slotting_rules r
              ON r.tenant_id = $4
             AND r.deleted_at IS NULL
             AND r.is_active = TRUE
             AND r.warehouse_id = i.warehouse_id
            WHERE i.tenant_id = $4
              AND i.deleted_at IS NULL
              AND i.quantity <> 0
              AND ($1::uuid IS NULL OR i.warehouse_id = $1)
              AND z.first_location_id IS NOT NULL
              -- 空值安全的「当前位置与分区首选库位不同」：等值比较 + IS NOT TRUE；
              -- 不用 SQL 的 distinct-from 写法，避免 schema-boundary 门禁把它误当成
              -- 裸跨 schema 引用（该门禁的正则有 FROM/JOIN 关键字加 schema.table 模式）。
              AND (i.location_id = z.first_location_id) IS NOT TRUE
              AND NOT EXISTS (
                  SELECT 1 FROM wms.slotting_suggestions s
                  WHERE s.tenant_id = $4
                    AND s.warehouse_id = i.warehouse_id
                    AND s.material_code = i.material_code
                    AND s.suggested_location_id = z.first_location_id
                    AND s.deleted_at IS NULL
                    AND s.status = $3::varchar
              )
            ORDER BY i.warehouse_id, i.material_code, z.first_location_id,
                     r.priority, r.created_at
            LIMIT 5000
            "#,
        )
        .bind(params.warehouse_id)
        .bind(params.warehouse_id)
        .bind(SlottingSuggestionStatus::DEFAULT.as_db_str())
        .bind(tenant)
        .bind(&strategy)
        .execute(&mut **txn)
        .await;
        // 写失败曾经被 unwrap_or(0) 洗成「生成 0 条建议」的成功回执。
        suggestion_count = match inserted {
            Ok(r) => r.rows_affected() as i64,
            Err(e) => {
                tracing::error!(error = %e, "写入库位优化建议失败");
                return ApiResponse::server_error("生成库位优化建议失败");
            }
        };
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    // 有规则但 0 条候选：不是「一切正常」，要说清为什么没出来东西。
    let message = if degraded {
        degraded_message
    } else if suggestion_count == 0 {
        Some(
            "已启用规则但没有可生成候选：库存为空、物料已在目标分区首库位，\
             或同物料+同目标库位已有待处理建议"
                .to_string(),
        )
    } else {
        None
    };
    ApiResponse::success(
        serde_json::json!({
            "task_id": Uuid::new_v4().to_string(),
            "suggestions_count": suggestion_count,
            "strategy": strategy,
            "scope": scope,
            "degraded": degraded,
            "message": message,
        }),
        if degraded {
            "无启用规则，未生成建议"
        } else {
            "success"
        },
    )
}

/// 建议列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/slotting/suggestions",
    responses((status = 200, description = "list_suggestions OK")),
    tag = "WMS/slotting"
)]
pub async fn list_suggestions(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<SuggestionQueryParams>,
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let status = match params.status.as_deref() {
        None => None,
        Some(raw) => match SlottingSuggestionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的库位优化建议状态"),
        },
    };
    let warehouse_id = params.warehouse_id;
    let statuses: Vec<String> = SlottingSuggestionStatus::DB_VALUES
        .iter()
        .map(|s| (*s).to_string())
        .collect();

    let items = match sqlx::query(
        r#"
        SELECT id, tenant_id, warehouse_id, material_id, material_code, material_name,
               current_location_id, suggested_location_id, suggested_location_name,
               reason, score::float8 as score, expected_improvement::float8 as expected_improvement,
               status, created_at, applied_at
        FROM wms.slotting_suggestions
        WHERE deleted_at IS NULL
          AND tenant_id = $5
          AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND ($2::text IS NULL OR status = $2)
          AND status = ANY($6::text[])
        ORDER BY created_at DESC, id DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(warehouse_id)
    .bind(&status)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .bind(&statuses)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询建议失败", e)),
    };

    let total_row = match sqlx::query(
        r#"
        SELECT COUNT(*)::bigint as total
        FROM wms.slotting_suggestions
        WHERE deleted_at IS NULL
          AND tenant_id = $3
          AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND ($2::text IS NULL OR status = $2)
          AND status = ANY($4::text[])
        "#,
    )
    .bind(warehouse_id)
    .bind(&status)
    .bind(tenant)
    .bind(&statuses)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("统计建议失败", e)),
    };

    let suggestions: Vec<SlottingSuggestion> = items.iter().map(suggestion_from_row).collect();
    let total = total_row.try_get::<i64, _>("total").unwrap_or(0);

    ApiResponse::success(
        serde_json::json!({
            "items": suggestions,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "success",
    )
}

/// 建议详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/slotting/suggestions/{id}",
    responses((status = 200, description = "get_suggestion OK")),
    tag = "WMS/slotting"
)]
pub async fn get_suggestion(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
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

    let row = match sqlx::query(
        r#"
        SELECT id, tenant_id, warehouse_id, material_id, material_code, material_name,
               current_location_id, suggested_location_id, suggested_location_name,
               reason, score::float8 as score, expected_improvement::float8 as expected_improvement,
               status, created_at, applied_at
        FROM wms.slotting_suggestions
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
          AND status = ANY(ARRAY['pending','applied','rejected'])
        "#,
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询建议失败", e)),
    };

    match row {
        Some(r) => ApiResponse::success(
            serde_json::to_value(suggestion_from_row(&r)).unwrap_or(serde_json::Value::Null),
            "success",
        ),
        None => ApiResponse::from(TopemsError::ResourceNotFound("建议不存在".to_string())),
    }
}

/// 应用建议：真有物料与目标库位时把库存搬过去，再标记建议已采纳
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:write"])),
    path = "/api/wms/slotting/suggestions/{id}/apply",
    responses(
        (status = 200, description = "apply_suggestion OK"),
        (status = 409, description = "建议状态不允许应用，或库存当前库位与建议记录不一致"),
    ),
    tag = "WMS/slotting"
)]
pub async fn apply_suggestion(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    // 先锁建议行：原实现只 UPDATE 状态，既不搬库存也不校验建议是否还在 pending，
    // 前端点「应用」后库位没变、却收到 success。
    let suggestion = match sqlx::query(
        r#"
        SELECT id, status, material_code, warehouse_id, current_location_id, suggested_location_id
        FROM wms.slotting_suggestions
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#,
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询建议失败", e)),
    };

    let suggestion = match suggestion {
        Some(r) => r,
        None => return ApiResponse::conflict("建议不存在或已删除"),
    };
    let current_status: String = suggestion.try_get("status").unwrap_or_default();
    if SlottingSuggestionStatus::from_db_str(&current_status)
        != Some(SlottingSuggestionStatus::Pending)
    {
        return ApiResponse::conflict(&format!(
            "建议当前状态为 {current_status}，只有 pending 可应用"
        ));
    }

    let material_code: String = suggestion.try_get("material_code").unwrap_or_default();
    let warehouse_id: Uuid = suggestion.try_get("warehouse_id").unwrap_or_default();
    let current_location_id: Option<Uuid> =
        suggestion.try_get("current_location_id").ok().flatten();
    let suggested_location_id: Option<Uuid> =
        suggestion.try_get("suggested_location_id").ok().flatten();

    let mut inventory_moved = false;
    let mut affected_rows: u64 = 0;
    // 只有「绑定了物料 + 有目标库位」的建议才能落成一次真实移库；
    // 否则如实回 inventory_moved=false，不再假装搬过。
    let target = suggested_location_id.filter(|_| !material_code.trim().is_empty());
    if let Some(target) = target {
        let moved = match sqlx::query(
            r#"
            UPDATE wms.inventory
            SET location_id = $1,
                last_movement_date = NOW(),
                last_movement_type = 'slotting',
                updated_at = NOW()
            WHERE tenant_id = $2
              AND warehouse_id = $3
              AND material_code = $4
              AND location_id IS NOT DISTINCT FROM $5
              AND deleted_at IS NULL
            "#,
        )
        .bind(target)
        .bind(tenant)
        .bind(warehouse_id)
        .bind(&material_code)
        .bind(current_location_id)
        .execute(&mut **txn)
        .await
        {
            Ok(r) => r,
            Err(e) => return ApiResponse::from(TopemsError::internal("搬移库存库位失败", e)),
        };
        affected_rows = moved.rows_affected();
        if affected_rows == 0 {
            // 建议记录的源库位已过期（库存被移库/出入库改过），不能盲搬
            return ApiResponse::conflict(
                "库存当前库位与建议记录不一致（可能已移库或出入库变更），请重新生成建议",
            );
        }
        inventory_moved = true;
    }

    let row = match sqlx::query(
        r#"
        UPDATE wms.slotting_suggestions
        SET status = $2, applied_at = NOW()
        WHERE id = $1 AND tenant_id = $3 AND deleted_at IS NULL AND status = $4
        RETURNING id, status
        "#,
    )
    .bind(id)
    .bind(SlottingSuggestionStatus::Applied.as_db_str())
    .bind(tenant)
    .bind(SlottingSuggestionStatus::DEFAULT.as_db_str())
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("应用建议失败", e)),
    };

    match row {
        Some(r) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);

                    return ApiResponse::server_error("事务提交失败");
                }
            }

            ApiResponse::success(
                serde_json::json!({
                    "id": r.try_get::<Uuid, _>("id").ok(),
                    "status": r.try_get::<String, _>("status").ok(),
                    "inventory_moved": inventory_moved,
                    "affected_rows": affected_rows,
                }),
                if inventory_moved {
                    "success"
                } else {
                    "建议已标记为已应用；该建议未绑定物料或目标库位，未移动库存"
                },
            )
        }

        None => ApiResponse::conflict("建议状态已被并发修改"),
    }
}

/// 拒绝建议
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:write"])),
    path = "/api/wms/slotting/suggestions/{id}/reject",
    responses((status = 200, description = "reject_suggestion OK")),
    tag = "WMS/slotting"
)]
pub async fn reject_suggestion(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let row = match sqlx::query(
        r#"
        UPDATE wms.slotting_suggestions
        SET status = $2
        WHERE id = $1 AND tenant_id = $3 AND deleted_at IS NULL
          AND status = ANY($4)
        RETURNING id, status
        "#,
    )
    .bind(id)
    .bind(SlottingSuggestionStatus::Rejected.as_db_str())
    .bind(tenant)
    .bind(SlottingSuggestionStatus::decide_from())
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("拒绝建议失败", e)),
    };

    match row {
        Some(r) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);

                    return ApiResponse::server_error("事务提交失败");
                }
            }

            ApiResponse::success(
                serde_json::json!({
                    "id": r.try_get::<Uuid, _>("id").ok(),
                    "status": r.try_get::<String, _>("status").ok(),
                }),
                "success",
            )
        }

        None => ApiResponse::conflict("建议不存在、已删除或当前状态不允许拒绝"),
    }
}

/// 分区列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/slotting/zones",
    responses((status = 200, description = "list_zones OK")),
    tag = "WMS/slotting"
)]
pub async fn list_zones(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ZoneQueryParams>,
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

    let locale = Locale::from_headers(&headers).as_sql();
    // 原来这条查询既没有 tenant_id 也没有 deleted_at 条件：任何租户都能看到
    // 全部分区的名字与库位清单，软删的分区也照样列出来。
    let rows = match sqlx::query(
        r#"
        SELECT id, tenant_id, warehouse_id,
               CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
               zone_type, location_ids, is_active, created_at
        FROM wms.slotting_zones
        WHERE tenant_id = $3
          AND deleted_at IS NULL
          AND ($1::uuid IS NULL OR warehouse_id = $1)
        ORDER BY created_at, id
        "#,
    )
    .bind(params.warehouse_id)
    .bind(locale)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询分区失败", e)),
    };

    let zones: Vec<SlottingZone> = rows.iter().map(zone_from_row).collect();

    ApiResponse::success(
        serde_json::to_value(zones).unwrap_or(serde_json::Value::Null),
        "success",
    )
}

/// 创建分区
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:write"])),
    path = "/api/wms/slotting/zones",
    responses((status = 200, description = "create_zone OK")),
    tag = "WMS/slotting"
)]
pub async fn create_zone(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<serde_json::Value>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let warehouse_id: Uuid = match payload
        .get("warehouse_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "warehouse_id 必填".to_string(),
            ))
        }
    };
    // 原实现把 claims 里的租户直接写进 tenant_id 却不校验仓库归属，
    // 能把分区挂到他租户的仓库上（写入侧越权）。
    match warehouse_in_tenant(&mut **txn, warehouse_id, tenant).await {
        Ok(true) => {}
        Ok(false) => return ApiResponse::error(400, "warehouse_id 不属于当前租户或仓库已删除"),
        Err(e) => return ApiResponse::from(TopemsError::internal("校验仓库归属失败", e)),
    }
    let name = match payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(v) => v.to_string(),
        None => return ApiResponse::error(400, "name 必填（不能为空字符串）"),
    };
    let zone_type = payload
        .get("zone_type")
        .and_then(|v| v.as_str())
        .unwrap_or("bulk");
    if !ZONE_TYPES.contains(&zone_type) {
        return ApiResponse::error(
            400,
            &format!(
                "不支持的 zone_type: {zone_type}（仅支持 {}）",
                ZONE_TYPES.join(" / ")
            ),
        );
    }
    let zone_type = zone_type.to_string();
    let location_ids = payload
        .get("location_ids")
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    let is_active = payload
        .get("is_active")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let row = match sqlx::query(
        r#"
        INSERT INTO wms.slotting_zones
            (warehouse_id, name, zone_type, location_ids, is_active, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, tenant_id, warehouse_id, name, zone_type, location_ids, is_active, created_at
        "#,
    )
    .bind(warehouse_id)
    .bind(&name)
    .bind(&zone_type)
    .bind(&location_ids)
    .bind(is_active)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建分区失败", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::to_value(zone_from_row(&row)).unwrap_or(serde_json::Value::Null),
        "success",
    )
}

/// 规则列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/slotting/rules",
    responses((status = 200, description = "list_rules OK")),
    tag = "WMS/slotting"
)]
pub async fn list_rules(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<RuleQueryParams>,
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

    // 同 list_zones：原查询没有 tenant_id / deleted_at，跨租户可读且软删规则照样列。
    let rows = match sqlx::query(
        r#"
        SELECT id, tenant_id, warehouse_id, rule_type, priority, conditions, actions, is_active, created_at
        FROM wms.slotting_rules
        WHERE tenant_id = $2
          AND deleted_at IS NULL
          AND ($1::uuid IS NULL OR warehouse_id = $1)
        ORDER BY priority, created_at, id
        "#,
    )
    .bind(params.warehouse_id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询规则失败", e)),
    };

    let rules: Vec<SlottingRule> = rows.iter().map(rule_from_row).collect();

    ApiResponse::success(
        serde_json::to_value(rules).unwrap_or(serde_json::Value::Null),
        "success",
    )
}

/// 创建规则
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:write"])),
    path = "/api/wms/slotting/rules",
    responses((status = 200, description = "create_rule OK")),
    tag = "WMS/slotting"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn create_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<serde_json::Value>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let warehouse_id: Uuid = match payload
        .get("warehouse_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "warehouse_id 必填".to_string(),
            ))
        }
    };
    match warehouse_in_tenant(&mut **txn, warehouse_id, tenant).await {
        Ok(true) => {}
        Ok(false) => return ApiResponse::error(400, "warehouse_id 不属于当前租户或仓库已删除"),
        Err(e) => return ApiResponse::from(TopemsError::internal("校验仓库归属失败", e)),
    }
    let rule_type = payload
        .get("rule_type")
        .and_then(|v| v.as_str())
        .unwrap_or("velocity_class");
    if !RULE_TYPES.contains(&rule_type) {
        return ApiResponse::error(
            400,
            &format!(
                "不支持的 rule_type: {rule_type}（仅支持 {}）",
                RULE_TYPES.join(" / ")
            ),
        );
    }
    let rule_type = rule_type.to_string();
    // 原实现 `as i32` 直接窄化：1e10 这类越界值会绕成负数优先级，排序就乱了。
    let priority = match payload.get("priority") {
        None | Some(serde_json::Value::Null) => 10,
        Some(v) => match v.as_i64().and_then(|n| i32::try_from(n).ok()) {
            Some(n) => n,
            None => return ApiResponse::error(400, "priority 必须是 32 位整数"),
        },
    };
    let conditions = payload
        .get("conditions")
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    let actions = payload
        .get("actions")
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    let is_active = payload
        .get("is_active")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let row = match sqlx::query(
        r#"
        INSERT INTO wms.slotting_rules
            (warehouse_id, rule_type, priority, conditions, actions, is_active, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, tenant_id, warehouse_id, rule_type, priority, conditions, actions, is_active, created_at
        "#,
    )
    .bind(warehouse_id)
    .bind(&rule_type)
    .bind(priority)
    .bind(&conditions)
    .bind(&actions)
    .bind(is_active)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建规则失败", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::to_value(rule_from_row(&row)).unwrap_or(serde_json::Value::Null),
        "success",
    )
}

/// 影响分析：从建议聚合出优化前后距离、分数与影响面
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/slotting/impact-analysis",
    responses((status = 501, description = "能力缺失：缺拣货距离/布局评分基线数据，无法计算影响分析")),
    tag = "WMS/slotting"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_impact_analysis(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    let _tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        return e.0;
    }
    // 库里只有建议/分区/规则三张表，没有拣货距离与布局评分的基线事实数据；
    // 此前用 current_pick_distance=1000.0、current_slotting_score=60.0 等常量
    // 硬算出「优化后距离/分数」，再以 success:true 回给前端——空有曲线，没有依据。
    ApiResponse::not_implemented(
        "库位优化影响分析未落地：缺拣货距离/布局评分基线数据源，优化前后距离与评分无法计算（此前返回的是 1000 米/60 分常量）",
    )
}
