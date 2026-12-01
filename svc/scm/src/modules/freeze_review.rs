//! 冻结供应商的历史订单复盘（T92）。
//!
//! 冻结解不解、要不要换供，不能只凭一条冻结原因拍。这里把这家供应商在冻结日前后
//! 两段窗口的表现拉成同一张表来比：
//!
//! - 交付：订单数、金额、已交单数、逾期单数、准时率、平均逾期天数；
//! - 退货：退货单数、退货数量；
//! - 扣款：退货后续处置里登记的质量扣款金额；
//! - 检验：来料检验批次数、检验数量、不合格数量、合格率。
//!
//! 汇总直接给出一个判定（insufficient / no_activity / release_suggested / worsened /
//! stable），业务可以在此基础上落一条正式结论（解冻 / 继续冻结 / 考虑换供）并留痕。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::supplier_freeze::INFLIGHT_STATUSES;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/{id}/freeze-review", get(review))
        .route("/suppliers/{id}/freeze-review/conclude", post(conclude))
}

// ===================== 纯判定 =====================

/// 百分比：分母为 0 时返回 0，避免前端出现 NaN。
#[must_use]
pub fn rate(part: f64, total: f64) -> f64 {
    if total <= 0.0 {
        0.0
    } else {
        (part / total * 100.0 * 10.0).round() / 10.0
    }
}

/// 准时率：已交单里没逾期的那部分。
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 计数→比率，量级远小于 2^53
pub fn on_time_rate(delivered: i64, overdue: i64) -> f64 {
    if delivered <= 0 {
        return 0.0;
    }
    rate((delivered - overdue).max(0) as f64, delivered as f64)
}

/// 判定：
/// - insufficient：冻结不足 14 天，样本不够；
/// - no_activity：冻结后既没有新订单也没有在途单，看不出好坏；
/// - release_suggested：准时率提升 >=5pt，或退货单数下降；
/// - worsened：准时率退 5pt 以上，或退货单数增加；
/// - stable：其余情况。
#[must_use]
pub fn verdict(
    before_on_time: f64,
    after_on_time: f64,
    before_returns: i64,
    after_returns: i64,
    after_days: i64,
    after_orders: i64,
    still_inflight: i64,
) -> &'static str {
    if after_days < 14 {
        return "insufficient";
    }
    if after_orders == 0 && still_inflight == 0 {
        return "no_activity";
    }
    // 先判恶化：准时率退 5pt 以上、或退货变多，任一成立都不算改善
    if after_on_time + 5.0 < before_on_time || after_returns > before_returns {
        return "worsened";
    }
    if after_on_time >= before_on_time + 5.0 || (after_orders > 0 && after_returns < before_returns)
    {
        return "release_suggested";
    }
    "stable"
}

/// 复盘结论归一：只允许三种正式结论。
#[must_use]
pub fn normalize_decision(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(|v| v.trim().to_ascii_lowercase()) {
        Some(ref v) if v == "release" => Some("release"),
        Some(ref v) if v == "continue" => Some("continue"),
        Some(ref v) if v == "replace" => Some("replace"),
        _ => None,
    }
}

/// 窗口左端：冻结日往前推 window 天。
#[must_use]
pub fn window_start(frozen_on: NaiveDate, window_days: i64) -> NaiveDate {
    frozen_on - chrono::Duration::days(window_days.max(1))
}

// ===================== 数据 =====================

#[derive(Debug, Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub orders: i64,
    pub amount: f64,
    pub delivered: i64,
    pub overdue: i64,
    pub on_time_rate: f64,
    pub avg_overdue_days: f64,
    pub returns: i64,
    pub return_quantity: f64,
    pub deduction_amount: f64,
    pub inspections: i64,
    pub inspected_quantity: f64,
    pub failed_quantity: f64,
    pub pass_rate: f64,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRecord {
    pub id: String,
    pub decision: String,
    pub verdict: Option<String>,
    pub note: Option<String>,
    pub owner: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewBoard {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub level: Option<String>,
    pub reason: Option<String>,
    pub frozen_on: Option<String>,
    pub frozen_days: i64,
    pub window_days: i64,
    pub before: Segment,
    pub after: Segment,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub verdict: String,
    pub on_time_delta: f64,
    pub reviews: Vec<ReviewRecord>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConcludeRequest {
    pub decision: Option<String>,
    #[serde(alias = "note")]
    pub note: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcludeResult {
    pub review: ReviewRecord,
    pub decision: String,
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/freeze-review",
    params(("id" = String, Path, description = "主键 id")),
    responses(
        (status = 200, description = "冻结期复盘：冻结前后交付对比"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-freeze"
)]
pub async fn review(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<ReviewBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 freeze_review 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let supplier = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };
    let supplier_name: Option<String> = supplier.try_get("name").ok();

    let frozen = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, COALESCE(level, 'suspended') AS level, reason,
               created_at::date AS frozen_on, status
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND action = 'freeze'
        ORDER BY (status = 'frozen') DESC, created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze record", e)),
    };

    let today = chrono::Utc::now().date_naive();
    let window_days = 90i64;
    let (frozen_on, frozen_days, level, reason) = match &frozen {
        Some(r) => {
            let d: NaiveDate = r
                .try_get("frozen_on")
                .unwrap_or_else(|_| today - chrono::Duration::days(30));
            (
                d,
                (today - d).num_days(),
                Some(r.try_get::<String, _>("level").unwrap_or_default()),
                r.try_get::<Option<String>, _>("reason").ok().flatten(),
            )
        }
        None => (
            today - chrono::Duration::days(30),
            30,
            None,
            Some("该供应商没有冻结记录，以下为近 30 天对比".to_string()),
        ),
    };

    let before_start = window_start(frozen_on, window_days);
    let before = match segment(&mut *scope, supplier_uuid, before_start, frozen_on).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load before segment", e)),
    };
    let after = match segment(
        &mut *scope,
        supplier_uuid,
        frozen_on,
        today + chrono::Duration::days(1),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load after segment", e)),
    };

    let (inflight_orders, inflight_amount) = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = ANY($2::text[])
        "#
    ))
    .bind(supplier_uuid)
    .bind(INFLIGHT_STATUSES.to_vec())
    .fetch_one(&mut *scope)
    .await
    {
        Ok(r) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<f64, _>("amount").unwrap_or(0.0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("inflight stats", e)),
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, decision, verdict, note, owner,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_freeze_reviews
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 10
        "#
    ))
    .bind(supplier_uuid)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load reviews", e)),
    };
    let reviews: Vec<ReviewRecord> = rows
        .iter()
        .map(|r| ReviewRecord {
            id: r.try_get("id").unwrap_or_default(),
            decision: r.try_get("decision").unwrap_or_default(),
            verdict: r.try_get("verdict").ok(),
            note: r.try_get("note").ok(),
            owner: r.try_get("owner").ok(),
            created_at: r.try_get("created_at").ok(),
        })
        .collect();

    let v = verdict(
        before.on_time_rate,
        after.on_time_rate,
        before.returns,
        after.returns,
        frozen_days,
        after.orders,
        inflight_orders,
    );

    ApiResponse::success(
        ReviewBoard {
            supplier_id: supplier_uuid.to_string(),
            supplier_name,
            level,
            reason,
            frozen_on: Some(frozen_on.format("%Y-%m-%d").to_string()),
            frozen_days,
            window_days,
            on_time_delta: ((after.on_time_rate - before.on_time_rate) * 10.0).round() / 10.0,
            before,
            after,
            inflight_orders,
            inflight_amount,
            verdict: v.to_string(),
            reviews,
        },
        "ok",
    )
}

async fn segment(
    txn: &mut sqlx::PgConnection,
    supplier_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Segment, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS orders,
               COALESCE(SUM(total_amount), 0)::float8 AS amount,
               COUNT(*) FILTER (
                   WHERE delivery_date IS NOT NULL OR status IN ('completed', 'closed')
               )::bigint AS delivered,
               COUNT(*) FILTER (
                   WHERE status NOT IN ('draft', 'cancelled', 'rejected')
                     AND COALESCE(delivery_date::date, CURRENT_DATE)
                         > COALESCE(expected_date::date, delivery_date::date, order_date::date)
               )::bigint AS overdue,
               COALESCE(AVG(
                   CASE WHEN status NOT IN ('draft', 'cancelled', 'rejected')
                          AND COALESCE(delivery_date::date, CURRENT_DATE)
                              > COALESCE(expected_date::date, delivery_date::date, order_date::date)
                        THEN (COALESCE(delivery_date::date, CURRENT_DATE)
                              - COALESCE(expected_date::date, delivery_date::date, order_date::date))
                   END
               ), 0)::float8 AS avg_overdue_days
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND order_date >= $2::date AND order_date < $3::date
        "#
    ))
    .bind(supplier_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *txn)
    .await?;

    let ret = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(return_quantity), 0)::float8 AS qty
        FROM scm.incoming_return_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND created_at >= $2::date AND created_at < $3::date
        "#
    ))
    .bind(supplier_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *txn)
    .await?;

    let deduct = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(f.amount), 0)::float8 AS amount
        FROM scm.incoming_return_followups f
        JOIN scm.incoming_return_orders r ON r.id = f.return_order_id
        WHERE r.supplier_id = $1::uuid AND f.deleted_at IS NULL
          AND f.created_at >= $2::date AND f.created_at < $3::date
        "#
    ))
    .bind(supplier_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *txn)
    .await?;

    let insp = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c,
               COALESCE(SUM(i.inspected_quantity), 0)::float8 AS inspected,
               COALESCE(SUM(i.failed_quantity), 0)::float8 AS failed
        FROM scm.incoming_inspections i
        JOIN scm.incoming_notices n ON n.id = i.notice_id
        WHERE n.supplier_id = $1::uuid AND i.deleted_at IS NULL
          AND i.created_at >= $2::date AND i.created_at < $3::date
        "#
    ))
    .bind(supplier_id)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *txn)
    .await?;

    let orders: i64 = row.try_get("orders").unwrap_or(0);
    let delivered: i64 = row.try_get("delivered").unwrap_or(0);
    let overdue: i64 = row.try_get("overdue").unwrap_or(0);
    let inspected: f64 = insp.try_get("inspected").unwrap_or(0.0);
    let failed: f64 = insp.try_get("failed").unwrap_or(0.0);

    Ok(Segment {
        orders,
        amount: row.try_get("amount").unwrap_or(0.0),
        delivered,
        overdue,
        on_time_rate: on_time_rate(delivered, overdue),
        avg_overdue_days: ((row.try_get::<f64, _>("avg_overdue_days").unwrap_or(0.0)) * 10.0)
            .round()
            / 10.0,
        returns: ret.try_get("c").unwrap_or(0),
        return_quantity: ret.try_get("qty").unwrap_or(0.0),
        deduction_amount: deduct.try_get("amount").unwrap_or(0.0),
        inspections: insp.try_get("c").unwrap_or(0),
        inspected_quantity: inspected,
        failed_quantity: failed,
        pass_rate: rate((inspected - failed).max(0.0), inspected),
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/freeze-review/conclude",
    params(("id" = String, Path, description = "主键 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "复盘结论：解冻/继续冻结/换供"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-freeze"
)]
pub async fn conclude(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<ConcludeRequest>>,
) -> ApiResponse<ConcludeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 freeze_review 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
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
    let req = body.map(|b| b.0).unwrap_or_default();
    let Some(decision) = normalize_decision(req.decision.as_deref()) else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "结论只能是：解冻（release）/ 继续冻结（continue）/ 考虑换供（replace）".into(),
        ));
    };
    let note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    if decision != "continue" && note.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "解冻或换供要写明依据，否则下次复盘看不到理由".into(),
        ));
    }

    let supplier_name: Option<String> = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r.try_get("name").ok(),
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };

    let frozen = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, created_at::date AS frozen_on
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND action = 'freeze'
        ORDER BY (status = 'frozen') DESC, created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze record", e)),
    };
    let freeze_record_id = frozen
        .as_ref()
        .and_then(|r| r.try_get::<String, _>("id").ok())
        .and_then(|v| Uuid::parse_str(&v).ok());
    let frozen_on: Option<NaiveDate> = frozen
        .as_ref()
        .and_then(|r| r.try_get::<NaiveDate, _>("frozen_on").ok());

    let snapshot = serde_json::json!({
        "frozenOn": frozen_on.map(|d| d.format("%Y-%m-%d").to_string()),
        "note": note,
    });

    let review_id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_freeze_reviews
            (id, tenant_id, supplier_id, supplier_name, freeze_record_id, frozen_on,
             decision, verdict, note, owner, snapshot, created_by, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5::uuid, $6::date,
                $7, $8, $9, $10, $11::jsonb, $12, now(), now())
        "#
    ))
    .bind(review_id)
    .bind(tenant)
    .bind(supplier_uuid)
    .bind(&supplier_name)
    .bind(freeze_record_id)
    .bind(frozen_on)
    .bind(decision)
    .bind(None::<String>)
    .bind(&note)
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(snapshot.to_string())
    .bind(created_by)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert review", e));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ConcludeResult {
            review: ReviewRecord {
                id: review_id.to_string(),
                decision: decision.to_string(),
                verdict: None,
                note,
                owner: req.owner,
                created_at: Some(chrono::Utc::now().format("%Y-%m-%d %H:%M").to_string()),
            },
            decision: decision.to_string(),
        },
        "复盘结论已记录",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_guards_zero_denominator() {
        assert_eq!(rate(3.0, 0.0), 0.0);
        assert_eq!(rate(3.0, 4.0), 75.0);
        assert_eq!(rate(1.0, 3.0), 33.3);
    }

    #[test]
    fn on_time_rate_counts_delivered_only() {
        assert_eq!(on_time_rate(0, 0), 0.0);
        assert_eq!(on_time_rate(10, 2), 80.0);
        assert_eq!(on_time_rate(4, 5), 0.0);
    }

    #[test]
    fn verdict_needs_enough_days() {
        assert_eq!(verdict(80.0, 95.0, 3, 0, 5, 2, 0), "insufficient");
        assert_eq!(verdict(80.0, 95.0, 3, 0, 30, 2, 0), "release_suggested");
        assert_eq!(verdict(80.0, 60.0, 3, 0, 30, 2, 0), "worsened");
        assert_eq!(verdict(80.0, 81.0, 3, 3, 30, 2, 0), "stable");
    }

    #[test]
    fn verdict_no_activity_when_nothing_to_judge() {
        assert_eq!(verdict(0.0, 0.0, 0, 0, 40, 0, 0), "no_activity");
        assert_eq!(verdict(0.0, 0.0, 0, 0, 40, 0, 2), "stable");
    }

    #[test]
    fn decision_and_window() {
        assert_eq!(normalize_decision(Some("RELEASE")), Some("release"));
        assert_eq!(normalize_decision(Some(" replace ")), Some("replace"));
        assert_eq!(normalize_decision(Some("continue")), Some("continue"));
        assert_eq!(normalize_decision(Some("whatever")), None);
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(
            window_start(d, 90),
            NaiveDate::from_ymd_opt(2026, 9, 2).unwrap()
        );
    }
}
