//! 供应商冻结与解冻管控（T90）。
//!
//! 供应商评估分、质量预警都算出来了，但「这家先别下单」一直没有一个能执行的动作：
//! 结论停在报告里，业务照样下采购订单。这里把它补成闭环：
//!
//! 1. 冻结：按等级 caution（观察，只提示）/ suspended（暂停下单）/ blacklist（拉黑）
//!    落一条记录，供应商状态同时置为 inactive；
//! 2. 拦截：冻结生效期间，新建采购订单会被后端直接拒掉（suspended / blacklist），
//!    caution 只放行不拦——观察期还要供货；
//! 3. 解冻：登记解冻原因后恢复供应商原状态，冻结记录转 released，历史可查；
//! 4. 影响面：台账上直接给出该供应商的在途订单数与在途金额，冻结前先看清代价。
//!
//! 口径：
//! - 「在途订单」= 未收尾的采购订单：approved / confirmed / pending；
//! - 同一供应商同时只能有一条生效中的冻结记录，要换等级先解冻再冻。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 在途订单口径：还没收尾、还可能继续收货的订单。
pub const INFLIGHT_STATUSES: [&str; 3] = ["approved", "confirmed", "pending"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/freeze-board", get(freeze_board))
        .route("/suppliers/{id}/freeze", post(freeze))
        .route("/suppliers/{id}/unfreeze", post(unfreeze))
        .route("/suppliers/{id}/unfreeze-check", get(unfreeze_check))
        .route("/suppliers/{id}/freeze-history", get(freeze_history))
}

// ===================== 纯判定 =====================

/// 等级归一：非法值一律按 suspended 处理（宁可拦，不可放过）。
#[must_use]
pub fn normalize_level(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()) {
        Some(ref v) if v == "caution" => "caution",
        Some(ref v) if v == "blacklist" => "blacklist",
        _ => "suspended",
    }
}

/// 等级权重，用于排序与「不允许降级」校验。
#[must_use]
pub fn level_rank(level: &str) -> i32 {
    match level {
        "blacklist" => 3,
        "suspended" => 2,
        "caution" => 1,
        _ => 0,
    }
}

/// 是否拦截下单：观察级（caution）只提示，不拦单；暂停与拉黑都拦。
#[must_use]
pub fn blocks_order(level: &str) -> bool {
    level_rank(level) >= 2
}

/// 解冻倒计时：正数=距离预计解冻还有几天，负数=已经超过预计解冻日几天，None=没设预计日。
#[must_use]
pub fn release_countdown(expected: Option<NaiveDate>, today: NaiveDate) -> Option<i64> {
    expected.map(|d| (d - today).num_days())
}

/// T109：预计解冻日的关系。没设日期就 unset，过了是 overdue，当天是 today，
/// 一周内 soon，其余 later——台账上一眼能分出"该放还没放的"。
#[must_use]
pub fn due_state(days_to_release: Option<i64>) -> &'static str {
    match days_to_release {
        None => "unset",
        Some(d) if d < 0 => "overdue",
        Some(0) => "today",
        Some(d) if d <= 7 => "soon",
        Some(_) => "later",
    }
}

/// 冻结是否可以覆盖：不允许用低等级去覆盖高等级（拉黑不能偷偷降成观察）。
#[must_use]
pub fn can_override(current: Option<&str>, next: &str) -> bool {
    match current {
        None => true,
        Some(cur) => level_rank(next) >= level_rank(cur),
    }
}

/// 冻结时长分级：超过 90 天还没解冻的，提示该重新评估这家供应商。
#[must_use]
pub fn long_frozen(frozen_at: NaiveDate, today: NaiveDate) -> bool {
    (today - frozen_at).num_days() > 90
}

// ===================== 台账 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FreezeRow {
    pub record_id: String,
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: String,
    pub level: String,
    pub reason: Option<String>,
    pub owner: Option<String>,
    pub frozen_at: String,
    pub frozen_days: i64,
    pub expected_release: Option<String>,
    pub days_to_release: Option<i64>,
    pub long_frozen: bool,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub last_order_date: Option<String>,
    pub risk_level: Option<String>,
    pub supplier_status: Option<String>,
    /// T105：manual 人工 / cert_escalation 资质催办超期升级
    pub source: Option<String>,
    pub source_ref: Option<String>,
    /// T107：解冻条件——ready 可解冻 / waiting 有在催未超期 / overdue 有超期
    pub open_cert_requests: i64,
    pub overdue_cert_requests: i64,
    pub release_state: String,
    /// T109：预计解冻日关系 unset/overdue/today/soon/later
    pub due_state: String,
    /// T110：近 30 天这家被拦下的下单次数
    pub blocked_last30: i64,
    /// T114：换供回执——最近一次执行把单转给了谁、转了几单
    pub switched_to: Option<String>,
    pub switched_orders: i64,
    pub switched_at: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FreezeSummary {
    pub frozen: i64,
    pub caution: i64,
    pub suspended: i64,
    pub blacklist: i64,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub long_frozen: i64,
    pub released_this_month: i64,
    /// T107：这几家里资质已收口、随时可解冻的户数
    pub ready_to_release: i64,
    /// T107：被资质催办卡住、解冻要写豁免理由的户数
    pub blocked_by_cert: i64,
    /// T109：过了预计解冻日还没解冻的户数
    pub due_overdue: i64,
    /// T109：今天就到预计解冻日的户数
    pub due_today: i64,
    /// T109：过期未解里最长超了几天
    pub longest_overdue_days: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeBoard {
    pub summary: FreezeSummary,
    pub items: Vec<FreezeRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/freeze-board",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /suppliers/freeze-board"), (status = 500, description = "服务内部错误")),
)]
pub async fn freeze_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<FreezeBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (r.supplier_id)
               r.id::text AS record_id,
               r.supplier_id::text AS supplier_id,
               r.supplier_no,
               COALESCE(r.supplier_name, s.name, r.supplier_id::text) AS supplier_name,
               COALESCE(r.level, 'suspended') AS level,
               r.reason,
               r.owner,
               to_char(r.created_at, 'YYYY-MM-DD') AS frozen_at,
               (CURRENT_DATE - r.created_at::date)::bigint AS frozen_days,
               to_char(r.expected_release_date, 'YYYY-MM-DD') AS expected_release,
               s.risk_level,
               s.status AS supplier_status,
               COALESCE(r.source, 'manual') AS source,
               r.source_ref::text AS source_ref,
               (SELECT COUNT(*) FROM scm.purchase_orders po
                WHERE po.supplier_id = r.supplier_id AND po.deleted_at IS NULL
                  AND po.status = ANY($2::text[])) AS inflight_orders,
               (SELECT COALESCE(SUM(po.total_amount), 0) FROM scm.purchase_orders po
                WHERE po.supplier_id = r.supplier_id AND po.deleted_at IS NULL
                  AND po.status = ANY($2::text[]))::float8 AS inflight_amount,
               (SELECT to_char(MAX(po.order_date), 'YYYY-MM-DD') FROM scm.purchase_orders po
                WHERE po.supplier_id = r.supplier_id AND po.deleted_at IS NULL) AS last_order_date,
               (SELECT COUNT(*)::bigint FROM scm.supplier_certificate_requests cr
                WHERE cr.supplier_id = r.supplier_id AND cr.deleted_at IS NULL
                  AND cr.status = 'open') AS open_cert_requests,
               (SELECT COUNT(*)::bigint FROM scm.supplier_certificate_requests cr
                WHERE cr.supplier_id = r.supplier_id AND cr.deleted_at IS NULL
                  AND cr.status = 'open' AND cr.due_date < CURRENT_DATE) AS overdue_cert_requests,
               (SELECT COUNT(*)::bigint FROM scm.supplier_block_events be
                WHERE be.supplier_id = r.supplier_id AND be.deleted_at IS NULL
                  AND be.occurred_at >= now() - interval '30 days') AS blocked_last30,
               sw.target_supplier_name AS switched_to,
               COALESCE(sw.transferred_orders, 0) AS switched_orders,
               sw.at AS switched_at
        FROM scm.supplier_freeze_records r
        LEFT JOIN scm.suppliers s ON s.id = r.supplier_id
        LEFT JOIN LATERAL (
            SELECT e.target_supplier_name, e.transferred_orders::bigint AS transferred_orders,
                   to_char(e.created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS at
            FROM scm.supplier_switch_executions e
            WHERE e.supplier_id = r.supplier_id AND e.deleted_at IS NULL
              AND e.status = 'done'
            ORDER BY e.created_at DESC
            LIMIT 1
        ) sw ON TRUE
        WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL AND r.status = 'frozen'
        ORDER BY r.supplier_id, r.created_at DESC
        "#
    ))
    .bind(tenant)
    .bind(INFLIGHT_STATUSES.to_vec())
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取供应商冻结台账失败: {}", e);
            return ApiResponse::server_error("读取供应商冻结台账失败");
        }
    };

    let released_this_month: i64 = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) AS c FROM scm.supplier_freeze_records
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND action = 'release'
          AND created_at >= date_trunc('month', CURRENT_DATE)
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(r) => r.try_get("c").unwrap_or(0),
        Err(e) => {
            tracing::error!("统计本月解冻失败: {}", e);
            0
        }
    };

    let today = Utc::now().date_naive();
    let mut out = FreezeBoard {
        summary: FreezeSummary {
            released_this_month,
            ..Default::default()
        },
        items: Vec::new(),
    };

    for row in rows {
        let level = normalize_level(Some(&row.try_get::<String, _>("level").unwrap_or_default()))
            .to_string();
        let frozen_raw: String = row.try_get("frozen_at").unwrap_or_default();
        let frozen_date = NaiveDate::parse_from_str(&frozen_raw, "%Y-%m-%d").ok();
        let frozen_days: i64 = row.try_get("frozen_days").unwrap_or(0);
        let expected_release: Option<String> = row.try_get("expected_release").ok().flatten();
        let expected_date = expected_release
            .as_ref()
            .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
        let days_to_release = release_countdown(expected_date, today);
        let long = frozen_date.map(|d| long_frozen(d, today)).unwrap_or(false);
        let inflight_orders: i64 = row.try_get("inflight_orders").unwrap_or(0);
        let inflight_amount: f64 = row.try_get("inflight_amount").unwrap_or(0.0);
        let blocked_last30: i64 = row.try_get("blocked_last30").unwrap_or(0);
        let open_cert_requests: i64 = row.try_get("open_cert_requests").unwrap_or(0);
        let overdue_cert_requests: i64 = row.try_get("overdue_cert_requests").unwrap_or(0);
        let state = release_state(open_cert_requests, overdue_cert_requests).to_string();

        out.summary.frozen += 1;
        match level.as_str() {
            "caution" => out.summary.caution += 1,
            "blacklist" => out.summary.blacklist += 1,
            _ => out.summary.suspended += 1,
        }
        if long {
            out.summary.long_frozen += 1;
        }
        out.summary.inflight_orders += inflight_orders;
        out.summary.inflight_amount += inflight_amount;
        match state.as_str() {
            "ready" => out.summary.ready_to_release += 1,
            _ => out.summary.blocked_by_cert += 1,
        }
        match due_state(days_to_release) {
            "overdue" => {
                out.summary.due_overdue += 1;
                let late = -(days_to_release.unwrap_or(0));
                out.summary.longest_overdue_days = out.summary.longest_overdue_days.max(late);
            }
            "today" => out.summary.due_today += 1,
            _ => {}
        }

        out.items.push(FreezeRow {
            record_id: row.try_get("record_id").unwrap_or_default(),
            supplier_id: row.try_get("supplier_id").unwrap_or_default(),
            supplier_no: row.try_get("supplier_no").ok().flatten(),
            supplier_name: row.try_get("supplier_name").unwrap_or_default(),
            level,
            reason: row.try_get("reason").ok().flatten(),
            owner: row.try_get("owner").ok().flatten(),
            frozen_at: frozen_raw,
            frozen_days,
            expected_release,
            days_to_release,
            long_frozen: long,
            inflight_orders,
            inflight_amount: (inflight_amount * 100.0).round() / 100.0,
            last_order_date: row.try_get("last_order_date").ok().flatten(),
            risk_level: row.try_get("risk_level").ok().flatten(),
            supplier_status: row.try_get("supplier_status").ok().flatten(),
            source: row.try_get("source").ok().flatten(),
            source_ref: row.try_get("source_ref").ok().flatten(),
            open_cert_requests,
            overdue_cert_requests,
            release_state: state,
            due_state: due_state(days_to_release).to_string(),
            blocked_last30,
            switched_to: row.try_get("switched_to").ok().flatten(),
            switched_orders: row.try_get("switched_orders").unwrap_or(0),
            switched_at: row.try_get("switched_at").ok().flatten(),
        });
    }

    // 拉黑在前，其次在途金额大的
    out.items.sort_by(|a, b| {
        level_rank(&b.level)
            .cmp(&level_rank(&a.level))
            .then_with(|| {
                b.inflight_amount
                    .partial_cmp(&a.inflight_amount)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    out.summary.inflight_amount = (out.summary.inflight_amount * 100.0).round() / 100.0;

    ApiResponse::success(out, "供应商冻结台账")
}

/// T107：台账上直接看出这家能不能解冻。
/// 有超期催办最扎眼（overdue），只有未超期的在催是 waiting，全收口才 ready。
pub fn release_state(open: i64, overdue: i64) -> &'static str {
    if open <= 0 {
        "ready"
    } else if overdue > 0 {
        "overdue"
    } else {
        "waiting"
    }
}

// ===================== 冻结 / 解冻 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FreezeRecord {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub action: String,
    pub level: Option<String>,
    pub reason: Option<String>,
    pub owner: Option<String>,
    pub expected_release: Option<String>,
    pub release_reason: Option<String>,
    pub status: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeRequest {
    pub level: Option<String>,
    pub reason: Option<String>,
    pub owner: Option<String>,
    pub expected_release: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfreezeRequest {
    pub reason: Option<String>,
    pub owner: Option<String>,
    /// T106：还有资质催办没收口时，必须写豁免理由才允许解冻
    pub waive_reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeResult {
    pub record: FreezeRecord,
    pub supplier_status: String,
    pub blocks_order: bool,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfreezeResult {
    pub record: FreezeRecord,
    pub supplier_status: String,
    pub frozen_days: i64,
}

fn parse_record(row: &sqlx::postgres::PgRow) -> FreezeRecord {
    FreezeRecord {
        id: row.try_get("id").unwrap_or_default(),
        supplier_id: row.try_get("supplier_id").unwrap_or_default(),
        supplier_name: row.try_get("supplier_name").ok().flatten(),
        action: row.try_get("action").unwrap_or_default(),
        level: row.try_get("level").ok().flatten(),
        reason: row.try_get("reason").ok().flatten(),
        owner: row.try_get("owner").ok().flatten(),
        expected_release: row.try_get("expected_release").ok().flatten(),
        release_reason: row.try_get("release_reason").ok().flatten(),
        status: row.try_get("status").unwrap_or_default(),
        created_at: row.try_get("created_at").ok().flatten(),
    }
}

async fn load_record(
    txn: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Option<FreezeRecord>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_name,
               action, level, reason, owner,
               to_char(expected_release_date, 'YYYY-MM-DD') AS expected_release,
               release_reason, status,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_freeze_records
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.as_ref().map(parse_record))
}

/// 当前生效中的冻结记录（同一供应商最多一条）。
async fn load_active_freeze(
    txn: &mut sqlx::PgConnection,
    supplier_id: Uuid,
) -> Result<Option<(Uuid, String, Option<String>, NaiveDate)>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, COALESCE(level, 'suspended') AS level, reason,
               created_at::date AS frozen_on
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'frozen'
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_id)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.map(|r| {
        (
            r.try_get::<Uuid, _>("id").unwrap_or_else(|_| Uuid::nil()),
            r.try_get::<String, _>("level")
                .unwrap_or_else(|_| "suspended".to_string()),
            r.try_get::<Option<String>, _>("reason").unwrap_or(None),
            r.try_get::<NaiveDate, _>("frozen_on")
                .unwrap_or_else(|_| Utc::now().date_naive()),
        )
    }))
}

#[derive(Debug, Clone)]
pub struct FreezeBlock {
    pub level: String,
    pub reason: Option<String>,
    pub frozen_on: NaiveDate,
}

/// 下单前置校验：供应商是否处于「会拦单」的冻结状态。
/// 供 create_order 等写入口复用，返回 Err 即表示 sqlx 异常，Ok(Some) 表示被冻结。
pub async fn active_block(
    txn: &mut sqlx::PgConnection,
    supplier_id: Uuid,
) -> Result<Option<FreezeBlock>, sqlx::Error> {
    match load_active_freeze(txn, supplier_id).await? {
        Some((_, level, reason, frozen_on)) if blocks_order(&level) => Ok(Some(FreezeBlock {
            level,
            reason,
            frozen_on,
        })),
        _ => Ok(None),
    }
}

async fn inflight_stats(
    txn: &mut sqlx::PgConnection,
    supplier_id: Uuid,
) -> Result<(i64, f64), sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) AS c, COALESCE(SUM(po.total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders po
        WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
          AND po.status = ANY($2::text[])
        "#
    ))
    .bind(supplier_id)
    .bind(INFLIGHT_STATUSES.to_vec())
    .fetch_one(&mut *txn)
    .await?;
    Ok((
        row.try_get("c").unwrap_or(0),
        (row.try_get::<f64, _>("amount").unwrap_or(0.0) * 100.0).round() / 100.0,
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/freeze",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /suppliers/{id}/freeze"), (status = 500, description = "服务内部错误")),
)]
pub async fn freeze(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<FreezeRequest>>,
) -> ApiResponse<FreezeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let req = body.map(|b| b.0).unwrap_or(FreezeRequest {
        level: None,
        reason: None,
        owner: None,
        expected_release: None,
    });
    let level = normalize_level(req.level.as_deref()).to_string();
    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let Some(reason) = reason else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "冻结必须写明原因，否则半年后没人知道为什么停这家".into(),
        ));
    };
    let expected_release = match req
        .expected_release
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(raw) => match NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "预计解冻日格式应为 YYYY-MM-DD".into(),
                ))
            }
        },
        None => None,
    };

    let supplier = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, name, supplier_no, status
        FROM scm.suppliers
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };
    let supplier_name: String = supplier.try_get("name").unwrap_or_default();
    let supplier_no: Option<String> = supplier.try_get("supplier_no").ok().flatten();
    let current_status: String = supplier
        .try_get("status")
        .unwrap_or_else(|_| "active".to_string());

    let active = match load_active_freeze(txn, supplier_uuid).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze failed", e)),
    };
    if let Some((record_id, current_level, _, _)) = &active {
        if !can_override(Some(current_level), &level) {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "该供应商当前是「{current_level}」，不能直接降成「{level}」，请先解冻再重新冻结"
            )));
        }
        // 同级或升级：把旧记录收掉，避免同一供应商两条 frozen
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.supplier_freeze_records
            SET status = 'released', updated_at = now(),
                release_reason = COALESCE(release_reason, '冻结等级调整，记录自动关闭')
            WHERE id = $1::uuid
            "#
        ))
        .bind(*record_id)
        .execute(&mut **txn)
        .await
        {
            return ApiResponse::from(TopemsError::internal("close previous freeze", e));
        }
    }

    let record_id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_freeze_records
            (id, tenant_id, supplier_id, supplier_no, supplier_name, action, level,
             previous_status, reason, owner, expected_release_date, status, created_by,
             created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, 'freeze', $6, $7, $8, $9, $10, 'frozen',
                $11, now(), now())
        "#
    ))
    .bind(record_id)
    .bind(tenant)
    .bind(supplier_uuid)
    .bind(&supplier_no)
    .bind(&supplier_name)
    .bind(&level)
    .bind(&current_status)
    .bind(&reason)
    .bind(&req.owner)
    .bind(expected_release)
    .bind(created_by)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert freeze record", e));
    }

    // scm.suppliers.status 被标准值约束卡在 active/inactive/archived，
    // 冻结一律落 inactive（等级差异由冻结记录的 level 表达），解冻时按 previous_status 还原
    let frozen_status = "inactive";
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.suppliers SET status = $2, updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(supplier_uuid)
    .bind(frozen_status)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("update supplier status", e));
    }

    let (inflight_orders, inflight_amount) = match inflight_stats(txn, supplier_uuid).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("inflight stats", e)),
    };
    let record = match load_record(txn, record_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::server_error("冻结记录写入后读不到"),
        Err(e) => return ApiResponse::from(TopemsError::internal("reload freeze record", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        FreezeResult {
            record,
            supplier_status: frozen_status.to_string(),
            blocks_order: blocks_order(&level),
            inflight_orders,
            inflight_amount,
        },
        "供应商已冻结",
    )
}

// ===================== 解冻体检（T106） =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfreezeCheck {
    pub frozen: bool,
    pub can_release: bool,
    pub open_requests: i64,
    pub overdue_requests: i64,
    pub earliest_due: Option<String>,
    pub blockers: Vec<String>,
    pub hint: String,
}

/// 豁免理由至少 6 个字：要让人真的想一下，而不是敲个"急"。
#[must_use]
pub fn waive_ok(raw: Option<&str>) -> bool {
    raw.map(|v| v.trim().chars().count() >= 6).unwrap_or(false)
}

/// 解冻被拦时给出的说明，带上最早一条的到期日。
#[must_use]
pub fn waiting_message(open: i64, overdue: i64, earliest_due: Option<&str>) -> String {
    let due = earliest_due.unwrap_or("-");
    if overdue > 0 {
        format!(
            "这家还有 {open} 条资质催办没收口，其中 {overdue} 条已超期（最早 {due} 到期）：先补齐再解冻，或写清豁免理由（至少 6 个字）强制解冻"
        )
    } else {
        format!(
            "这家还有 {open} 条资质催办没收口（最早 {due} 到期）：先补齐再解冻，或写清豁免理由（至少 6 个字）强制解冻"
        )
    }
}

/// 返回（在催条数，超期条数，最早到期日）。
type OpenRequests = (i64, i64, Option<String>);

async fn load_open_cert_requests(
    txn: &mut sqlx::PgConnection,
    supplier_uuid: Uuid,
) -> Result<OpenRequests, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS open_cnt,
               COUNT(*) FILTER (WHERE due_date < CURRENT_DATE)::bigint AS overdue_cnt,
               to_char(MIN(due_date), 'YYYY-MM-DD') AS earliest_due
        FROM scm.supplier_certificate_requests
        WHERE supplier_id = $1::uuid AND status = 'open' AND deleted_at IS NULL
        "#
    ))
    .bind(supplier_uuid)
    .fetch_one(&mut *txn)
    .await?;
    Ok((
        row.try_get("open_cnt").unwrap_or(0),
        row.try_get("overdue_cnt").unwrap_or(0),
        row.try_get("earliest_due").ok().flatten(),
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/unfreeze-check",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /suppliers/{id}/unfreeze-check"), (status = 500, description = "服务内部错误")),
)]
pub async fn unfreeze_check(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<UnfreezeCheck> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier_uuid = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let frozen = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND tenant_id = $2::uuid
          AND deleted_at IS NULL AND status = 'frozen'
        "#
    ))
    .bind(supplier_uuid)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0) > 0,
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze", e)),
    };

    let (open_requests, overdue_requests, earliest_due) =
        match load_open_cert_requests(&mut **txn, supplier_uuid).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("load cert requests", e)),
        };

    let mut blockers = Vec::new();
    // 没冻结就没有"解冻前置"问题，别拿催办去吓人
    if frozen && open_requests > 0 {
        blockers.push(waiting_message(
            open_requests,
            overdue_requests,
            earliest_due.as_deref(),
        ));
    }
    let can_release = frozen && blockers.is_empty();
    let hint = if !frozen {
        "这家当前没有生效中的冻结".to_string()
    } else if can_release {
        "资质都收口了，可以直接解冻".to_string()
    } else {
        "资质没补齐，解冻要写豁免理由".to_string()
    };

    ApiResponse::success(
        UnfreezeCheck {
            frozen,
            can_release,
            open_requests,
            overdue_requests,
            earliest_due,
            blockers,
            hint,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/unfreeze",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /suppliers/{id}/unfreeze"), (status = 500, description = "服务内部错误")),
)]
pub async fn unfreeze(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<UnfreezeRequest>>,
) -> ApiResponse<UnfreezeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let mut req = body.map(|b| b.0).unwrap_or(UnfreezeRequest {
        reason: None,
        owner: None,
        waive_reason: None,
    });

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, COALESCE(level, 'suspended') AS level, reason,
               previous_status, supplier_no, supplier_name,
               created_at::date AS frozen_on
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND tenant_id = $2::uuid
          AND deleted_at IS NULL AND status = 'frozen'
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_uuid)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "这家供应商当前没有生效中的冻结记录".into(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze failed", e)),
    };

    let old_id: Uuid = row
        .try_get::<String, _>("id")
        .ok()
        .and_then(|v| Uuid::parse_str(&v).ok())
        .unwrap_or_else(Uuid::nil);
    let level: String = row.try_get("level").unwrap_or_else(|_| "suspended".into());
    let supplier_no: Option<String> = row.try_get("supplier_no").ok().flatten();
    let supplier_name: Option<String> = row.try_get("supplier_name").ok().flatten();
    let previous_status: String = row
        .try_get::<Option<String>, _>("previous_status")
        .ok()
        .flatten()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "active".to_string());
    let frozen_on = row
        .try_get::<NaiveDate, _>("frozen_on")
        .unwrap_or_else(|_| Utc::now().date_naive());
    let frozen_days = (Utc::now().date_naive() - frozen_on).num_days();

    // T106：资质催办没补齐就解冻，等于把当初冻结的理由又留了一遍
    let (open_requests, overdue_requests, earliest_due) =
        match load_open_cert_requests(&mut **txn, supplier_uuid).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("load cert requests", e)),
        };
    let waive = req
        .waive_reason
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if open_requests > 0 && !waive_ok(waive) {
        return ApiResponse::from(TopemsError::ValidationFailed(waiting_message(
            open_requests,
            overdue_requests,
            earliest_due.as_deref(),
        )));
    }
    if open_requests > 0 {
        // 强制解冻也要留痕：以后复盘能看出这次是破例放行的
        let extra = format!("｜强制解冻：{}", waive.unwrap_or_default());
        req.reason = Some(match req.reason.as_deref().map(str::trim) {
            Some(r) if !r.is_empty() => format!("{r}{extra}"),
            _ => format!("解冻{extra}"),
        });
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_freeze_records
        SET status = 'released', release_reason = $2, updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(old_id)
    .bind(&req.reason)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("release freeze record", e));
    }

    let new_id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_freeze_records
            (id, tenant_id, supplier_id, supplier_no, supplier_name, action, level,
             previous_status, reason, release_reason, owner, status, created_by,
             created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, 'release', $6, $7, $8, $8, $9, 'released',
                $10, now(), now())
        "#
    ))
    .bind(new_id)
    .bind(tenant)
    .bind(supplier_uuid)
    .bind(&supplier_no)
    .bind(&supplier_name)
    .bind(&level)
    .bind(&previous_status)
    .bind(
        req.reason
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("解冻"),
    )
    .bind(&req.owner)
    .bind(created_by)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert release record", e));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.suppliers SET status = $2, updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(supplier_uuid)
    .bind(&previous_status)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("restore supplier status", e));
    }

    let record = match load_record(txn, new_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::server_error("解冻记录写入后读不到"),
        Err(e) => return ApiResponse::from(TopemsError::internal("reload release record", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        UnfreezeResult {
            record,
            supplier_status: previous_status,
            frozen_days,
        },
        "供应商已解冻",
    )
}

// ===================== 历史 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeHistory {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub current_level: Option<String>,
    pub frozen: bool,
    pub items: Vec<FreezeRecord>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/freeze-history",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /suppliers/{id}/freeze-history"), (status = 500, description = "服务内部错误")),
)]
pub async fn freeze_history(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<FreezeHistory> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let _tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_name,
               action, level, reason, owner,
               to_char(expected_release_date, 'YYYY-MM-DD') AS expected_release,
               release_reason, status,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 100
        "#
    ))
    .bind(supplier_uuid)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取冻结历史失败: {}", e);
            return ApiResponse::server_error("读取冻结历史失败");
        }
    };

    let items: Vec<FreezeRecord> = rows.iter().map(parse_record).collect();
    let active = items.iter().find(|r| r.status == "frozen");
    let out = FreezeHistory {
        supplier_id: supplier_uuid.to_string(),
        supplier_name: items.first().and_then(|r| r.supplier_name.clone()),
        current_level: active.and_then(|r| r.level.clone()),
        frozen: active.is_some(),
        items,
    };
    ApiResponse::success(out, "供应商冻结历史")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_state_prefers_overdue() {
        assert_eq!(release_state(0, 0), "ready");
        assert_eq!(release_state(2, 0), "waiting");
        assert_eq!(release_state(2, 1), "overdue");
        assert_eq!(release_state(1, 0), "waiting");
    }

    #[test]
    fn waive_reason_needs_real_words() {
        assert!(!waive_ok(None));
        assert!(!waive_ok(Some("   ")));
        assert!(!waive_ok(Some("急")));
        // 6 个字是下限：逼人写清楚为什么可以破例
        assert!(!waive_ok(Some("先放行一次")));
        assert!(waive_ok(Some("客户急单先放行一次")));
    }

    #[test]
    fn waiting_message_mentions_overdue_and_due_date() {
        let blocked = waiting_message(2, 1, Some("2026-11-20"));
        assert!(blocked.contains("2 条资质催办"));
        assert!(blocked.contains("1 条已超期"));
        assert!(blocked.contains("2026-11-20"));

        let waiting = waiting_message(1, 0, Some("2026-12-15"));
        assert!(waiting.contains("1 条资质催办没收口"));
        assert!(!waiting.contains("已超期"));
    }

    #[test]
    fn level_normalization_falls_back_to_suspended() {
        assert_eq!(normalize_level(Some("caution")), "caution");
        assert_eq!(normalize_level(Some(" BLACKLIST ")), "blacklist");
        assert_eq!(normalize_level(Some("whatever")), "suspended");
        assert_eq!(normalize_level(None), "suspended");
    }

    #[test]
    fn caution_does_not_block_orders() {
        assert!(!blocks_order("caution"));
        assert!(blocks_order("suspended"));
        assert!(blocks_order("blacklist"));
    }

    #[test]
    fn release_countdown_counts_both_directions() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let future = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let past = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
        assert_eq!(release_countdown(Some(future), today), Some(10));
        assert_eq!(release_countdown(Some(past), today), Some(-10));
        assert_eq!(release_countdown(None, today), None);
    }

    #[test]
    fn due_state_splits_overdue_today_soon() {
        assert_eq!(due_state(None), "unset");
        assert_eq!(due_state(Some(-3)), "overdue");
        assert_eq!(due_state(Some(0)), "today");
        assert_eq!(due_state(Some(1)), "soon");
        assert_eq!(due_state(Some(7)), "soon");
        assert_eq!(due_state(Some(8)), "later");
    }

    #[test]
    fn cannot_downgrade_freeze_level() {
        assert!(can_override(None, "caution"));
        assert!(can_override(Some("caution"), "suspended"));
        assert!(can_override(Some("suspended"), "suspended"));
        assert!(!can_override(Some("blacklist"), "caution"));
        assert!(!can_override(Some("suspended"), "caution"));
    }

    #[test]
    fn long_frozen_after_ninety_days() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert!(!long_frozen(
            NaiveDate::from_ymd_opt(2026, 9, 2).unwrap(),
            today
        ));
        assert!(long_frozen(
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            today
        ));
    }
}
