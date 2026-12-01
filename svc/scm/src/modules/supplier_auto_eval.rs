#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions
)]
//! 供应商自动评估（T64）。
//!
//! 分级配置里有 `autoEvaluate` 与 `evaluationPeriodDays`，但全仓没有任何地方按周期
//! 生成评估记录：`scm.supplier_evaluations` 只有 2 条手工草稿，分级页的档位因此
//! 长期停在「未评级」。
//!
//! 本模块按现有业务数据算一份可解释的评分并落库：
//! - 质量 40%：该供应商所供物料在 `incoming_inspections` 的合格率
//! - 交付 30%：`supplier_delivery_appointments` 近一个评估周期的准时到货率
//! - 价格 20%：该供应商标价与同物料均价的比较（越低越高）
//! - 服务 10%：近一个周期的采购订单数量
//!
//! 没有样本的维度按中性分 70 处理，并在 `basis` 里如实标注样本量，避免把「没数据」
//! 算成「满分」。
//!
//! 端点：
//! - `GET  /api/scm/supplier-eval/overview` 周期 / 到期家数 / 上次评估概况
//! - `POST /api/scm/supplier-eval/run`      执行一轮评估（可指定供应商或全部到期）

use axum::{
    extract::{Extension, State},
    routing::{get, post},
    Router,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::settings_policy::{classify_tier, TierPolicy};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/supplier-eval/overview", get(eval_overview))
        .route("/supplier-eval/run", post(run_evaluation))
}

// ---------------------------------------------------------------------------
// 评分模型（纯函数，可单测）
// ---------------------------------------------------------------------------

/// 某个维度的样本，`None` 表示该维度没有业务数据。
#[derive(Debug, Clone, Copy, Default)]
pub struct EvalSamples {
    pub passed_qty: f64,
    pub failed_qty: f64,
    /// T77：周期内因不合格真退回去的数量（退货单口径）
    pub returned_qty: f64,
    /// T77：周期内让步接收的数量（隐性质量风险）
    pub concession_qty: f64,
    pub deliveries: i64,
    pub on_time_deliveries: i64,
    pub own_price: Option<f64>,
    pub market_price: Option<f64>,
    pub order_count: i64,
}

/// 没有样本时的中性分：既不加分也不扣分。
pub const NEUTRAL: f64 = 70.0;

/// 各维度得分。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalScores {
    pub quality: f64,
    pub delivery: f64,
    pub price: f64,
    pub service: f64,
    pub total: f64,
}

fn clamp(v: f64) -> f64 {
    v.clamp(0.0, 100.0)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// 按 40/30/20/10 加权，缺样本的维度取中性分。
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 计数→比率，量级远小于 2^53
pub fn compute_scores(s: &EvalSamples) -> EvalScores {
    // 质量：合格率打底，退货再扣运输与交期损失，让步扣隐性风险（T77）
    // 退货/让步本身就是不合格的去向，所以不再重复扣"不合格"，只扣额外损失。
    let quality = if s.passed_qty + s.failed_qty > 0.0 {
        let inspected = s.passed_qty + s.failed_qty;
        let base = s.passed_qty / inspected * 100.0;
        let extra = (s.returned_qty.clamp(0.0, inspected) / inspected) * 20.0
            + (s.concession_qty.clamp(0.0, inspected) / inspected) * 8.0;
        clamp(base - extra)
    } else {
        NEUTRAL
    };

    // 交付：准时率
    let delivery = if s.deliveries > 0 {
        clamp(s.on_time_deliveries as f64 / s.deliveries as f64 * 100.0)
    } else {
        NEUTRAL
    };

    // 价格：均价 / 本家价 * 100（比均价便宜就 >100，截断到 0–100 的 60–100 区间）
    let price = match (s.own_price, s.market_price) {
        (Some(own), Some(market)) if own > 0.0 && market > 0.0 => {
            // 用 60 作为下限：贵一倍也还有 60 分，避免一个维度把总分压死
            clamp((market / own * 100.0).min(100.0)).max(60.0)
        }
        _ => NEUTRAL,
    };

    // 服务：近周期 5 单以上记满分
    let service = if s.order_count > 0 {
        clamp(s.order_count as f64 / 5.0 * 100.0)
    } else {
        NEUTRAL
    };

    let total = quality * 0.4 + delivery * 0.3 + price * 0.2 + service * 0.1;

    EvalScores {
        quality: round1(quality),
        delivery: round1(delivery),
        price: round1(price),
        service: round1(service),
        total: round1(total),
    }
}

/// 评分依据说明：告诉用户这分是怎么来的、样本够不够。
#[must_use]
pub fn score_basis(s: &EvalSamples) -> String {
    let mut parts: Vec<String> = Vec::new();
    if s.passed_qty + s.failed_qty > 0.0 {
        parts.push(format!(
            "来料检验合格率 {:.1}%（合格 {:.0} / 不合格 {:.0}）",
            s.passed_qty / (s.passed_qty + s.failed_qty) * 100.0,
            s.passed_qty,
            s.failed_qty
        ));
    } else {
        parts.push("无来料检验样本，质量按中性分 70".to_string());
    }
    if s.returned_qty > 0.0 || s.concession_qty > 0.0 {
        parts.push(format!(
            "其中退货 {:.0}、让步接收 {:.0}（退货扣运输与交期、让步扣隐性风险）",
            s.returned_qty, s.concession_qty
        ));
    }
    if s.deliveries > 0 {
        parts.push(format!(
            "准时到货 {}/{}",
            s.on_time_deliveries, s.deliveries
        ));
    } else {
        parts.push("无送货预约记录，交付按中性分 70".to_string());
    }
    if let (Some(own), Some(market)) = (s.own_price, s.market_price) {
        parts.push(format!("报价均值 {:.2}，同物料市场均价 {:.2}", own, market));
    } else {
        parts.push("无报价记录，价格按中性分 70".to_string());
    }
    parts.push(format!("近周期采购订单 {} 单", s.order_count));
    parts.join("；")
}

/// 是否到期需要评估：没有评估记录，或距上次评估已超过评估周期。
#[must_use]
pub fn is_due(last_eval_days: Option<i64>, period_days: i64) -> bool {
    match last_eval_days {
        None => true,
        Some(days) => days >= period_days.max(1),
    }
}

// ---------------------------------------------------------------------------
// 视图结构
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalOverview {
    pub auto_evaluate: bool,
    pub evaluation_period_days: i64,
    pub suppliers_total: i64,
    pub evaluated_total: i64,
    pub due_total: i64,
    pub never_evaluated: i64,
    pub avg_score: Option<f64>,
    pub tier_a: i64,
    pub tier_b: i64,
    pub tier_c: i64,
    pub tier_d: i64,
    pub tier_unrated: i64,
    pub last_run: Option<LastRun>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    pub evaluation_date: Option<String>,
    pub count: i64,
    pub avg_score: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunRequest {
    /// 指定供应商；为空表示所有到期供应商
    #[serde(default)]
    pub supplier_ids: Option<Vec<String>>,
    /// 忽略周期与开关，强制执行（用于演示/补数）
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalResultRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub evaluation_no: String,
    pub scores: EvalScores,
    pub tier: String,
    pub basis: String,
    pub skipped_reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub evaluated: i64,
    pub skipped: i64,
    pub avg_score: Option<f64>,
    pub rows: Vec<EvalResultRow>,
    pub period_days: i64,
}

// ---------------------------------------------------------------------------
// 处理器
// ---------------------------------------------------------------------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/supplier-eval/overview",
    responses(
        (status = 200, description = "供应商自动评估概况", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 评分汇总：计数→比率
pub async fn eval_overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<EvalOverview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:evaluation:read",
        &ModulePermission::SupplierRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let policy = super::settings_policy::load_tier_policy(txn, tenant).await;

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id::text AS id,
               COALESCE(
                   (SELECT max(e.evaluation_date) FROM scm.supplier_evaluations e
                    WHERE e.supplier_id = s.id AND e.deleted_at IS NULL),
                   NULL
               ) AS last_eval,
               (SELECT COALESCE(max(e.total_score), max(e.overall_score::float8))
                FROM scm.supplier_evaluations e
                WHERE e.supplier_id = s.id AND e.deleted_at IS NULL) AS last_score
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.status = 'active'
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取供应商评估概况失败: {}", e);
            return ApiResponse::server_error("读取供应商评估概况失败");
        }
    };

    let now = Utc::now();
    let mut out = EvalOverview {
        auto_evaluate: policy.auto_evaluate,
        evaluation_period_days: policy.evaluation_period_days,
        suppliers_total: 0,
        evaluated_total: 0,
        due_total: 0,
        never_evaluated: 0,
        avg_score: None,
        tier_a: 0,
        tier_b: 0,
        tier_c: 0,
        tier_d: 0,
        tier_unrated: 0,
        last_run: None,
    };
    let mut score_sum = 0.0;
    let mut score_n = 0i64;
    for row in &rows {
        out.suppliers_total += 1;
        let last: Option<chrono::DateTime<Utc>> = row.try_get("last_eval").ok().flatten();
        let last_score: Option<f64> = row.try_get("last_score").ok().flatten();
        match last {
            Some(t) => {
                out.evaluated_total += 1;
                let days = (now - t).num_days();
                if is_due(Some(days), policy.evaluation_period_days) {
                    out.due_total += 1;
                }
            }
            None => {
                out.never_evaluated += 1;
                out.due_total += 1;
            }
        }
        if let Some(s) = last_score {
            score_sum += s;
            score_n += 1;
        }
        match classify_tier(last_score, &policy) {
            "A" => out.tier_a += 1,
            "B" => out.tier_b += 1,
            "C" => out.tier_c += 1,
            "D" => out.tier_d += 1,
            _ => out.tier_unrated += 1,
        }
    }
    if score_n > 0 {
        out.avg_score = Some(round1(score_sum / score_n as f64));
    }

    // 最近一次评估（按 evaluation_date 最新的一批）
    let last_run = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT max(evaluation_date) AS latest,
               count(*) AS cnt,
               avg(COALESCE(total_score, overall_score::float8))::float8 AS avg_score
        FROM scm.supplier_evaluations
        WHERE deleted_at IS NULL
          AND evaluation_date = (SELECT max(evaluation_date) FROM scm.supplier_evaluations WHERE deleted_at IS NULL)
        "#
    ))
    .fetch_optional(&mut **txn)
    .await;
    if let Ok(Some(row)) = last_run {
        let latest: Option<chrono::DateTime<Utc>> = row.try_get("latest").ok().flatten();
        let cnt: i64 = row.try_get("cnt").unwrap_or(0);
        if latest.is_some() && cnt > 0 {
            out.last_run = Some(LastRun {
                evaluation_date: latest.map(|t| t.to_rfc3339()),
                count: cnt,
                avg_score: row
                    .try_get::<Option<f64>, _>("avg_score")
                    .ok()
                    .flatten()
                    .map(round1),
            });
        }
    }

    ApiResponse::success(out, "供应商评估概况")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-eval/run",
    responses(
        (status = 200, description = "执行一轮供应商评估", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 评分汇总：计数→比率
pub async fn run_evaluation(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::Json(req): axum::Json<RunRequest>,
) -> ApiResponse<RunResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:evaluation:write",
        &ModulePermission::SupplierWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let policy = super::settings_policy::load_tier_policy(txn, tenant).await;
    let force = req.force.unwrap_or(false);
    if !policy.auto_evaluate && !force {
        return ApiResponse::bad_request("自动评估未开启，请先在供应商分级中开启，或选择强制执行");
    }

    let now = Utc::now();
    let period_days = policy.evaluation_period_days.max(1);
    let since = now - Duration::days(period_days);
    let since_date = since.date_naive();

    // 候选供应商 + 上次评估时间
    let suppliers = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id::text AS id, s.name,
               (SELECT max(e.evaluation_date) FROM scm.supplier_evaluations e
                WHERE e.supplier_id = s.id AND e.deleted_at IS NULL) AS last_eval,
               ((SELECT count(*) FROM scm.supplier_delivery_appointments d
                 WHERE d.supplier_id = s.id AND d.deleted_at IS NULL)
                + (SELECT count(*) FROM scm.purchase_orders po
                   WHERE po.supplier_id = s.id AND po.deleted_at IS NULL)) AS sample_cnt
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.status = 'active'
        ORDER BY sample_cnt DESC, s.name
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取待评估供应商失败: {}", e);
            return ApiResponse::server_error("读取待评估供应商失败");
        }
    };

    // 各维度样本（一次查全，避免 N+1）
    let mut delivery: HashMap<String, (i64, i64)> = HashMap::new();
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_id::text AS sid,
               count(*) AS total,
               count(*) FILTER (
                   WHERE actual_arrival_time IS NOT NULL
                     AND actual_arrival_time::date <= delivery_date
               ) AS on_time
        FROM scm.supplier_delivery_appointments
        WHERE deleted_at IS NULL AND delivery_date >= $1::date
        GROUP BY supplier_id
        "#
    ))
    .bind(since_date)
    .fetch_all(&mut **txn)
    .await
    {
        Err(e) => {
            tracing::error!("读取送货准时率失败: {}", e);
            return ApiResponse::server_error("读取送货准时率失败");
        }
        Ok(rows) => {
            for row in rows {
                let sid: String = row.try_get("sid").unwrap_or_default();
                delivery.insert(
                    sid,
                    (
                        row.try_get::<i64, _>("total").unwrap_or(0),
                        row.try_get::<i64, _>("on_time").unwrap_or(0),
                    ),
                );
            }
        }
    }

    let mut quality: HashMap<String, (f64, f64)> = HashMap::new();
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.supplier_id::text AS sid,
               COALESCE(sum(ii.passed_quantity), 0)::float8 AS passed,
               COALESCE(sum(ii.failed_quantity), 0)::float8 AS failed
        FROM scm.incoming_inspections ii
        JOIN scm.supplier_products sp
          ON sp.material_code = ii.material_code AND sp.deleted_at IS NULL
        WHERE ii.deleted_at IS NULL
        GROUP BY sp.supplier_id
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Err(e) => {
            tracing::error!("读取来料检验合格率失败: {}", e);
            return ApiResponse::server_error("读取来料检验合格率失败");
        }
        Ok(rows) => {
            for row in rows {
                let sid: String = row.try_get("sid").unwrap_or_default();
                quality.insert(
                    sid,
                    (
                        row.try_get::<f64, _>("passed").unwrap_or(0.0),
                        row.try_get::<f64, _>("failed").unwrap_or(0.0),
                    ),
                );
            }
        }
    }

    // T77：处置数量（退货真退回去的量、让步接收量）按供应商汇总
    let mut disposition: HashMap<String, (f64, f64)> = HashMap::new();
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.supplier_id::text AS sid,
               COALESCE(sum(CASE WHEN ii.disposition_type = 'return' THEN ii.failed_quantity ELSE 0 END), 0)::float8 AS returned,
               COALESCE(sum(CASE WHEN ii.disposition_type = 'accept' THEN ii.failed_quantity ELSE 0 END), 0)::float8 AS concession
        FROM scm.incoming_inspections ii
        JOIN scm.supplier_products sp
          ON sp.material_code = ii.material_code AND sp.deleted_at IS NULL
        WHERE ii.deleted_at IS NULL
        GROUP BY sp.supplier_id
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Err(e) => {
            tracing::warn!("读取处置数量失败，质量分按纯合格率计算: {}", e);
        }
        Ok(rows) => {
            for row in rows {
                let sid: String = row.try_get("sid").unwrap_or_default();
                disposition.insert(
                    sid,
                    (
                        row.try_get::<f64, _>("returned").unwrap_or(0.0),
                        row.try_get::<f64, _>("concession").unwrap_or(0.0),
                    ),
                );
            }
        }
    }

    let mut price: HashMap<String, (f64, f64)> = HashMap::new();
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH base AS (
            SELECT material_code, avg(unit_price)::float8 AS avg_price
            FROM scm.supplier_products
            WHERE deleted_at IS NULL AND unit_price IS NOT NULL AND material_code IS NOT NULL
            GROUP BY material_code
        )
        SELECT sp.supplier_id::text AS sid,
               avg(sp.unit_price)::float8 AS own_price,
               avg(b.avg_price)::float8 AS market_price
        FROM scm.supplier_products sp
        JOIN base b ON b.material_code = sp.material_code
        WHERE sp.deleted_at IS NULL AND sp.unit_price IS NOT NULL
        GROUP BY sp.supplier_id
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Err(e) => {
            tracing::error!("读取报价对比失败: {}", e);
            return ApiResponse::server_error("读取报价对比失败");
        }
        Ok(rows) => {
            for row in rows {
                let sid: String = row.try_get("sid").unwrap_or_default();
                if let (Ok(Some(own)), Ok(Some(market))) = (
                    row.try_get::<Option<f64>, _>("own_price"),
                    row.try_get::<Option<f64>, _>("market_price"),
                ) {
                    price.insert(sid, (own, market));
                }
            }
        }
    }

    let mut orders: HashMap<String, i64> = HashMap::new();
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_id::text AS sid, count(*) AS cnt
        FROM scm.purchase_orders
        WHERE deleted_at IS NULL AND created_at >= $1 AND supplier_id IS NOT NULL
        GROUP BY supplier_id
        "#
    ))
    .bind(since.clone())
    .fetch_all(&mut **txn)
    .await
    {
        Err(e) => {
            tracing::error!("读取近周期订单数失败: {}", e);
            return ApiResponse::server_error("读取近周期订单数失败");
        }
        Ok(rows) => {
            for row in rows {
                let sid: String = row.try_get("sid").unwrap_or_default();
                orders.insert(sid, row.try_get::<i64, _>("cnt").unwrap_or(0));
            }
        }
    }

    let wanted: Option<std::collections::HashSet<String>> = req
        .supplier_ids
        .as_ref()
        .map(|v| v.iter().cloned().collect());

    // 单轮上限：供应商数量可能上百，一轮全评估会把演示库刷成几百条 70 分记录，
    // 也让接口变慢。有业务样本的排前面，超出上限的供应商留到下一轮。
    const MAX_PER_RUN: i64 = 50;
    let mut rows_out: Vec<EvalResultRow> = Vec::new();
    let mut evaluated = 0i64;
    let mut skipped = 0i64;
    let mut score_sum = 0.0;

    for row in suppliers {
        let sid: String = row.try_get("id").unwrap_or_default();
        let name: String = row.try_get("name").unwrap_or_default();
        if let Some(w) = &wanted {
            if !w.contains(&sid) {
                continue;
            }
        }
        let last: Option<chrono::DateTime<Utc>> = row.try_get("last_eval").ok().flatten();
        let days = last.map(|t| (now - t).num_days());
        if !force && !is_due(days, policy.evaluation_period_days) {
            skipped += 1;
            continue;
        }
        if evaluated >= MAX_PER_RUN {
            skipped += 1;
            continue;
        }

        let (d_total, d_on_time) = delivery.get(&sid).copied().unwrap_or((0, 0));
        let (q_passed, q_failed) = quality.get(&sid).copied().unwrap_or((0.0, 0.0));
        let (own_price, market_price) = match price.get(&sid) {
            Some((o, m)) => (Some(*o), Some(*m)),
            None => (None, None),
        };
        let samples = EvalSamples {
            passed_qty: q_passed,
            failed_qty: q_failed,
            deliveries: d_total,
            on_time_deliveries: d_on_time,
            returned_qty: disposition.get(&sid).map(|v| v.0).unwrap_or(0.0),
            concession_qty: disposition.get(&sid).map(|v| v.1).unwrap_or(0.0),
            own_price,
            market_price,
            order_count: orders.get(&sid).copied().unwrap_or(0),
        };
        let scores = compute_scores(&samples);
        let basis = score_basis(&samples);
        let tier = classify_tier(Some(scores.total), &policy);

        let evaluation_no = format!(
            "EVAL-AUTO-{}-{}",
            sid.chars().take(6).collect::<String>(),
            now.format("%Y%m%d%H%M")
        );
        let insert = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.supplier_evaluations (
                supplier_id, evaluation_no, evaluation_date, evaluator,
                overall_score, total_score, quality_score, delivery_score,
                service_score, price_score, comments, status, tenant_id,
                created_at, updated_at
            )
            VALUES ($1::uuid, $2, $3, 'auto',
                    $4::numeric, $4::numeric, $5::numeric, $6::numeric, $7::numeric, $8::numeric,
                    $9, 'completed', $10::uuid, $3, $3)
            "#
        ))
        .bind(&sid)
        .bind(&evaluation_no)
        .bind(now)
        .bind(scores.total)
        .bind(scores.quality)
        .bind(scores.delivery)
        .bind(scores.service)
        .bind(scores.price)
        .bind(&basis)
        .bind(tenant)
        .execute(&mut **txn)
        .await;

        if let Err(e) = insert {
            tracing::error!("写入自动评估失败 {}: {}", sid, e);
            rows_out.push(EvalResultRow {
                supplier_id: sid.clone(),
                supplier_name: name,
                evaluation_no,
                scores,
                tier: tier.to_string(),
                basis,
                skipped_reason: Some(format!("写入失败: {}", e)),
            });
            skipped += 1;
            continue;
        }

        evaluated += 1;
        score_sum += scores.total;
        rows_out.push(EvalResultRow {
            supplier_id: sid,
            supplier_name: name,
            evaluation_no,
            scores,
            tier: tier.to_string(),
            basis,
            skipped_reason: None,
        });
    }

    if evaluated > 0 {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("rls commit failed: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
        }
    }

    let avg = if evaluated > 0 {
        Some(round1(score_sum / evaluated as f64))
    } else {
        None
    };
    rows_out.sort_by(|a, b| b.scores.total.total_cmp(&a.scores.total));
    ApiResponse::success(
        RunResult {
            evaluated,
            skipped,
            avg_score: avg,
            rows: rows_out,
            period_days,
        },
        if evaluated > 0 {
            "本轮自动评估已完成"
        } else {
            "没有到期的供应商需要评估"
        },
    )
}

/// 供测试与外部使用：把分数映射到档位（复用分级策略）。
#[must_use]
pub fn tier_of(total: f64, policy: &TierPolicy) -> &'static str {
    classify_tier(Some(total), policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_samples_fall_back_to_neutral() {
        let s = compute_scores(&EvalSamples::default());
        assert_eq!(s.quality, NEUTRAL);
        assert_eq!(s.delivery, NEUTRAL);
        assert_eq!(s.price, NEUTRAL);
        assert_eq!(s.total, NEUTRAL);
        assert!(score_basis(&EvalSamples::default()).contains("无来料检验样本"));
    }

    #[test]
    fn perfect_quality_and_delivery_reach_full_marks() {
        let s = EvalSamples {
            passed_qty: 100.0,
            failed_qty: 0.0,
            deliveries: 10,
            on_time_deliveries: 10,
            own_price: Some(10.0),
            market_price: Some(10.0),
            order_count: 5,
            ..Default::default()
        };
        let r = compute_scores(&s);
        assert_eq!(r.quality, 100.0);
        assert_eq!(r.delivery, 100.0);
        assert_eq!(r.price, 100.0);
        assert_eq!(r.service, 100.0);
        assert_eq!(r.total, 100.0);
    }

    #[test]
    fn expensive_supplier_scores_lower_on_price_but_not_zero() {
        let s = EvalSamples {
            own_price: Some(20.0),
            market_price: Some(10.0),
            ..Default::default()
        };
        let r = compute_scores(&s);
        assert_eq!(r.price, 60.0, "贵一倍仍保留 60 分下限");
    }

    #[test]
    fn quality_ratio_drives_quality_score() {
        let s = EvalSamples {
            passed_qty: 95.0,
            failed_qty: 5.0,
            ..Default::default()
        };
        assert_eq!(compute_scores(&s).quality, 95.0);
    }

    #[test]
    fn returns_and_concessions_cost_extra_quality_points() {
        // 同样 90 合格 10 不合格：全报废退不回去 vs 退货 10 件
        let plain = EvalSamples {
            passed_qty: 90.0,
            failed_qty: 10.0,
            ..Default::default()
        };
        let returned = EvalSamples {
            passed_qty: 90.0,
            failed_qty: 10.0,
            returned_qty: 10.0,
            ..Default::default()
        };
        let concession = EvalSamples {
            passed_qty: 90.0,
            failed_qty: 10.0,
            concession_qty: 10.0,
            ..Default::default()
        };
        assert_eq!(compute_scores(&plain).quality, 90.0);
        assert_eq!(compute_scores(&returned).quality, 88.0);
        let c = compute_scores(&concession).quality;
        assert!(c < 90.0 && c > 88.0, "让步扣分应介于不扣与退货之间");
        assert!(score_basis(&returned).contains("退货"));
    }

    #[test]
    fn due_check_respects_period() {
        assert!(is_due(None, 90));
        assert!(is_due(Some(120), 90));
        assert!(!is_due(Some(30), 90));
    }

    #[test]
    fn tier_mapping_matches_settings_policy() {
        let p = TierPolicy::default();
        assert_eq!(tier_of(95.0, &p), "A");
        assert_eq!(tier_of(80.0, &p), "B");
        assert_eq!(tier_of(65.0, &p), "C");
        assert_eq!(tier_of(50.0, &p), "D");
    }
}
