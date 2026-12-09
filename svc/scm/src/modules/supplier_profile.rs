//! 供应商 360 画像与下一步动作（T98）。
//!
//! T90–T97 一路下来，供应商身上散着六七块东西：冻结、黑名单、证照、在途订单、
//! 退货与扣款、换供候选、退出记录。每块都有自己的台账，问题是没人把它们拼起来看——
//! 采购点开一家供应商，仍然不知道该先动哪一件事。
//!
//! 这里把八块数据聚成一张画像，并按"先止血、再补账、后优化"的顺序给出动作建议。
//! 分数只做粗排，真正的判断在建议里：每条都说清为什么、去哪做。

use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::ratio_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/{id}/profile-360", get(profile))
}

// ===================== 判定 =====================

/// 打分要用的原始事实，抽出来是为了能单测。
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub blacklisted: bool,
    pub frozen: bool,
    pub certs_expired: i64,
    pub certs_expiring: i64,
    pub certs_total: i64,
    pub open_returns: i64,
    pub pending_claim: f64,
    pub on_time_rate: Option<f64>,
    pub delivered_orders: i64,
    pub inflight_count: i64,
    pub material_count: i64,
    /// T103：资质催办。证照总数为 0 只说明"没登记"，催了多久没回音才说明"催不动"
    pub open_requests: i64,
    pub overdue_requests: i64,
    pub max_overdue_days: i64,
    /// T111：近 30 天有人给这家下单被拦了几次——冻结不等于没人要
    pub blocked_last30: i64,
}

/// 健康度：100 起扣，扣到 0 为止。
#[must_use]
pub fn score_of(f: &Facts) -> i32 {
    let mut score = 100i32;
    if f.blacklisted {
        score -= 30;
    }
    if f.frozen {
        score -= 15;
    }
    if f.certs_expired > 0 {
        score -= 20;
    } else if f.certs_expiring > 0 {
        score -= 8;
    }
    if f.certs_total == 0 {
        score -= 5;
    }
    if f.open_returns > 0 {
        score -= 10;
    }
    if f.pending_claim > 0.0 {
        score -= 6;
    }
    if let Some(rate) = f.on_time_rate {
        if f.delivered_orders > 0 && rate < 80.0 {
            score -= 15;
        } else if f.delivered_orders > 0 && rate < 90.0 {
            score -= 6;
        }
    }
    if f.material_count == 0 {
        score -= 5;
    }
    if f.overdue_requests > 0 {
        // 催了还交不上，说明对方配合度有问题，比单纯"没登记"更值得警惕
        score -= 10;
    }
    score.clamp(0, 100)
}

/// 一条业务数据都没有的供应商，不该被算法判成"健康"——那只是没测出病。
#[must_use]
pub fn is_sparse(f: &Facts) -> bool {
    f.material_count == 0
        && f.certs_total == 0
        && f.delivered_orders == 0
        && f.inflight_count == 0
        && f.open_returns == 0
        && f.pending_claim <= 0.0
        // 在催资质说明已经打过交道，不该再判"数据不足"
        && f.open_requests == 0
        // 有人在给它下单被拦，同样是"有往来"
        && f.blocked_last30 == 0
}

/// 结论：空壳不算数、冻结中不给"健康"，其余按分数三档。
#[must_use]
pub fn grade_for(f: &Facts, score: i32) -> &'static str {
    if is_sparse(f) {
        "unknown"
    } else if f.frozen && score >= 80 {
        // 冻结说明已经出过事，别再用高分说它"健康"
        "watch"
    } else if f.overdue_requests > 0 && score >= 80 {
        // 催了 10 天没回音，分数还高也不能叫健康
        "watch"
    } else {
        grade_of(score)
    }
}

/// 三档：健康 / 观察 / 风险。
#[must_use]
pub fn grade_of(score: i32) -> &'static str {
    if score >= 80 {
        "healthy"
    } else if score >= 60 {
        "watch"
    } else {
        "risk"
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub key: String,
    pub title: String,
    pub why: String,
    pub severity: String,
    pub entry: String,
    /// 前端下一步能直接打开的面板：certificate / freeze / blacklist / returns /
    /// evaluation / products / orders。页面级跳转不再靠解析 entry 文案。
    pub target: String,
}

fn act(key: &str, title: &str, why: String, severity: &str, entry: &str, target: &str) -> Action {
    Action {
        key: key.to_string(),
        title: title.to_string(),
        why,
        severity: severity.to_string(),
        entry: entry.to_string(),
        target: target.to_string(),
    }
}

/// 动作建议：先止血（黑名单/冻结/过期证照），再补账（退货/扣款），最后优化（交付/物料）。
#[must_use]
pub fn build_actions(f: &Facts) -> Vec<Action> {
    let mut high: Vec<Action> = Vec::new();
    let mut mid: Vec<Action> = Vec::new();
    let mut low: Vec<Action> = Vec::new();

    if f.blacklisted {
        high.push(act(
            "blacklist",
            "先处理黑名单",
            "这家在生效黑名单里，新订单下不出去，先确认是否解除".into(),
            "high",
            "供应商页 · 供应商黑名单",
            "blacklist",
        ));
    }
    if f.certs_expired > 0 {
        high.push(act(
            "cert_expired",
            "补已过期资质",
            format!("{} 项资质已过期，合规上不该继续接单", f.certs_expired),
            "high",
            "供应商页 · 资质到期预警",
            "certificate",
        ));
    } else if f.certs_expiring > 0 {
        mid.push(act(
            "cert_expiring",
            "安排续证",
            format!("{} 项资质 30 天内到期，续不上会转成过期", f.certs_expiring),
            "medium",
            "供应商页 · 资质到期预警",
            "certificate",
        ));
    }
    if f.certs_total == 0 {
        mid.push(act(
            "cert_missing",
            "补录基础资质",
            "一家资质都没登记，后续无法做证照体检".into(),
            "medium",
            "供应商页 · 资质到期预警",
            "certificate",
        ));
    }
    if f.overdue_requests > 0 {
        mid.push(act(
            "cert_request_overdue",
            "催不动的资质要升级",
            format!(
                "{} 条资质催办已超期，最长拖了 {} 天，光在系统里催不够",
                f.overdue_requests, f.max_overdue_days
            ),
            "medium",
            "供应商页 · 资质催办台账",
            "certificate",
        ));
    } else if f.open_requests > 0 {
        low.push(act(
            "cert_request_open",
            "跟进资质催办",
            format!("{} 条资质催办在等对方回传，到期会转超期", f.open_requests),
            "low",
            "供应商页 · 资质催办台账",
            "certificate",
        ));
    }
    if f.frozen {
        high.push(act(
            "frozen",
            "解除或复盘冻结",
            "这家还在冻结中，订单入口处于拦截状态".into(),
            "high",
            "供应商页 · 供应商冻结管控",
            "freeze",
        ));
    }
    if f.blocked_last30 > 0 {
        // 冻着还有人一直想下单：说明需求没走掉，要么解冻要么把需求导去备选
        let why = format!(
            "近 30 天有 {} 次下单被拦，业务还在往这家走：要么排期解冻，要么把需求正式转给备选",
            f.blocked_last30
        );
        if f.frozen || f.blacklisted {
            mid.push(act(
                "blocked_demand",
                "被拦的下单要有着落",
                why,
                "medium",
                "供应商页 · 下单拦截记录",
                "block_audit",
            ));
        } else {
            low.push(act(
                "blocked_demand",
                "被拦的下单要有着落",
                why,
                "low",
                "供应商页 · 下单拦截记录",
                "block_audit",
            ));
        }
    }
    if f.open_returns > 0 {
        mid.push(act(
            "open_returns",
            "闭环未结退货",
            format!("{} 张退货单没收尾，货和钱都还悬着", f.open_returns),
            "medium",
            "采购质量 · 退货管理",
            "returns",
        ));
    }
    if f.pending_claim > 0.0 {
        mid.push(act(
            "pending_claim",
            "登记扣款或补发",
            format!("待处置金额 ¥{:.2}，不结掉会影响后续结算", f.pending_claim),
            "medium",
            "采购质量 · 退货后续处置",
            "returns",
        ));
    }
    if let Some(rate) = f.on_time_rate {
        if f.delivered_orders > 0 && rate < 80.0 {
            mid.push(act(
                "otd_low",
                "复盘交付准时率",
                format!(
                    "近 180 天准时率 {:.1}%（{} 张已到货单），低于 80% 已经影响排产",
                    rate, f.delivered_orders
                ),
                "medium",
                "供应商评估 · 交付绩效",
                "evaluation",
            ));
        }
    }
    if f.material_count == 0 {
        low.push(act(
            "no_material",
            "补供应商物料与配额",
            "没有在建物料，无法参与配额分单和换供".into(),
            "low",
            "供应商页 · 供应商物料",
            "products",
        ));
    }
    if f.inflight_count > 0 {
        low.push(act(
            "inflight",
            "盯住在途订单",
            format!("{} 张在途单还没到货，注意交期", f.inflight_count),
            "low",
            "采购管理 · 采购订单",
            "orders",
        ));
    }

    high.extend(mid);
    high.extend(low);
    high
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScaleBlock {
    pub material_count: i64,
    pub total_quota: f64,
    pub avg_price: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryBlock {
    pub orders_180d: i64,
    pub amount_180d: f64,
    pub delivered_orders: i64,
    pub on_time_rate: Option<f64>,
    pub avg_delay_days: Option<f64>,
    pub inflight_count: i64,
    pub inflight_amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityBlock {
    pub inspections_180d: i64,
    pub failed_batches: i64,
    pub defect_rate: Option<f64>,
    pub returns_180d: i64,
    pub open_returns: i64,
    pub pending_claim: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskBlock {
    pub blacklisted: bool,
    pub blacklist_severity: Option<String>,
    pub frozen: bool,
    pub certs_total: i64,
    pub certs_valid: i64,
    pub certs_expiring: i64,
    pub certs_expired: i64,
    pub shortlisted_switch: i64,
    pub exit_records: i64,
    /// T103：资质催办口径，超期是"催不动"的直接证据
    pub open_requests: i64,
    pub overdue_requests: i64,
    pub max_overdue_days: i64,
    /// T111：冻结/拉黑期间被拦下的下单次数，说明需求还在
    pub blocked_last30: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile360 {
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub level: Option<String>,
    pub credit_rating: Option<String>,
    pub risk_level: Option<String>,
    pub lead_time_days: Option<i32>,
    pub joined_at: Option<String>,
    pub score: i32,
    pub grade: String,
    pub verdict: String,
    pub scale: ScaleBlock,
    pub delivery: DeliveryBlock,
    pub quality: QualityBlock,
    pub risk: RiskBlock,
    pub actions: Vec<Action>,
}

pub(crate) async fn resolve_supplier(
    txn: &mut sqlx::PgConnection,
    raw: &str,
) -> Result<Uuid, TopemsError> {
    let key = raw.trim();
    if let Ok(uuid) = Uuid::parse_str(key) {
        let found = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT 1 AS ok FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
        ))
        .bind(uuid)
        .fetch_optional(&mut *txn)
        .await;
        if let Ok(Some(_)) = found {
            return Ok(uuid);
        }
    }
    match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id FROM scm.suppliers WHERE supplier_no = $1 AND deleted_at IS NULL LIMIT 1"
    ))
    .bind(key)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => Ok(r.try_get("id").unwrap_or_else(|_| Uuid::nil())),
        Ok(None) => Err(TopemsError::ResourceNotFound(
            "SCM 里没有这家供应商的业务档案，先在供应商准入里建档或等主数据同步后再看".into(),
        )),
        Err(e) => Err(TopemsError::internal("resolve supplier", e)),
    }
}

fn verdict_of(grade: &str, score: i32, actions: &[Action]) -> String {
    match grade {
        "unknown" => "还没有业务数据，这个分数不作数：先补资质、补物料再看。".to_string(),
        "healthy" => {
            if actions.is_empty() {
                "这块数据干净，暂时不用做什么。".to_string()
            } else {
                "整体健康，只有一些小事可以顺带收掉。".to_string()
            }
        }
        "watch" if score >= 80 => {
            // 分数还行但结论仍降级，通常是冻结这类"状态性"问题，说清楚别让人误以为质量差
            "分数还行，但手上有没收尾的事，按下面的顺序处理掉就能回到健康。".to_string()
        }
        "watch" => "有几处要盯，先按下面的顺序处理。".to_string(),
        _ => "风险偏多，建议先把高危项清掉再谈合作。".to_string(),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/profile-360",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
pub async fn profile(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Profile360> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:read") {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier = match resolve_supplier(txn, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    let base = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_no, name, status, category, level, credit_rating, risk_level,
               lead_time_days, to_char(created_at, 'YYYY-MM-DD') AS joined_at
        FROM scm.suppliers
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "SCM 里没有这家供应商的业务档案，先在供应商准入里建档或等主数据同步后再看".into(),
            ));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
    };

    let scale_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c,
               COALESCE(SUM(quota_percentage), 0)::float8 AS quota,
               COALESCE(AVG(unit_price), 0)::float8 AS price
        FROM scm.supplier_products
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (material_count, total_quota, avg_price) = match scale_row {
        Ok(r) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<Option<f64>, _>("quota")
                .ok()
                .flatten()
                .unwrap_or(0.0),
            r.try_get::<Option<f64>, _>("price")
                .ok()
                .flatten()
                .unwrap_or(0.0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load scale", e)),
    };

    let delivery_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS orders,
               COALESCE(SUM(total_amount), 0)::float8 AS amount,
               COUNT(*) FILTER (WHERE delivery_date IS NOT NULL AND expected_date IS NOT NULL)::bigint AS delivered,
               COUNT(*) FILTER (WHERE delivery_date IS NOT NULL AND expected_date IS NOT NULL
                                AND delivery_date::date <= expected_date::date)::bigint AS ontime,
               AVG(EXTRACT(EPOCH FROM (delivery_date - expected_date)) / 86400.0)
                   FILTER (WHERE delivery_date IS NOT NULL AND expected_date IS NOT NULL)::float8 AS avg_delay
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND order_date >= now() - interval '180 days'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (orders_180d, amount_180d, delivered, ontime, avg_delay) = match delivery_row {
        Ok(r) => (
            r.try_get::<i64, _>("orders").unwrap_or(0),
            r.try_get::<Option<f64>, _>("amount")
                .ok()
                .flatten()
                .unwrap_or(0.0),
            r.try_get::<i64, _>("delivered").unwrap_or(0),
            r.try_get::<i64, _>("ontime").unwrap_or(0),
            r.try_get::<Option<f64>, _>("avg_delay").ok().flatten(),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load delivery", e)),
    };

    let inflight_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('draft', 'pending', 'approved', 'confirmed')
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (inflight_count, inflight_amount) = match inflight_row {
        Ok(r) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<Option<f64>, _>("amount")
                .ok()
                .flatten()
                .unwrap_or(0.0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load inflight", e)),
    };

    let quality_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c,
               COUNT(*) FILTER (WHERE COALESCE(i.failed_quantity, 0) > 0
                                OR COALESCE(i.inspection_result, '') IN ('fail', 'failed', 'unqualified', 'rejected'))::bigint AS failed,
               COALESCE(SUM(i.inspected_quantity), 0)::float8 AS inspected,
               COALESCE(SUM(i.failed_quantity), 0)::float8 AS failed_qty
        FROM scm.incoming_inspections i
        JOIN scm.incoming_notices n ON n.id = i.notice_id
        WHERE n.supplier_id = $1::uuid AND i.deleted_at IS NULL AND n.deleted_at IS NULL
          AND i.created_at >= now() - interval '180 days'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (inspections_180d, failed_batches, inspected_qty, failed_qty) = match quality_row {
        Ok(r) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<i64, _>("failed").unwrap_or(0),
            r.try_get::<f64, _>("inspected").unwrap_or(0.0),
            r.try_get::<f64, _>("failed_qty").unwrap_or(0.0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load inspections", e)),
    };

    let returns_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c,
               COUNT(*) FILTER (WHERE COALESCE(status, '') NOT IN ('completed', 'cancelled', 'closed'))::bigint AS open
        FROM scm.incoming_return_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND created_at >= now() - interval '180 days'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (returns_180d, open_returns) = match returns_row {
        Ok(r) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<i64, _>("open").unwrap_or(0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load returns", e)),
    };

    let claim_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(f.amount), 0)::float8 AS amount
        FROM scm.incoming_return_followups f
        JOIN scm.incoming_return_orders o ON o.id = f.return_order_id
        WHERE o.supplier_id = $1::uuid AND f.deleted_at IS NULL AND o.deleted_at IS NULL
          AND COALESCE(f.status, '') NOT IN ('done', 'waived', 'closed', 'completed')
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let pending_claim = match claim_row {
        Ok(r) => r
            .try_get::<Option<f64>, _>("amount")
            .ok()
            .flatten()
            .unwrap_or(0.0),
        Err(e) => return ApiResponse::from(TopemsError::internal("load claim", e)),
    };

    let cert_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE COALESCE(status, '') <> 'expired' AND valid_to >= CURRENT_DATE + 30)::bigint AS valid,
               COUNT(*) FILTER (WHERE COALESCE(status, '') <> 'expired'
                                AND valid_to >= CURRENT_DATE AND valid_to < CURRENT_DATE + 30)::bigint AS expiring,
               COUNT(*) FILTER (WHERE COALESCE(status, '') = 'expired' OR valid_to < CURRENT_DATE)::bigint AS expired
        FROM scm.supplier_certificates
        -- renewed 是续证后的归档旧证，不参与体检，否则续过证也会算成过期
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND COALESCE(status, '') <> 'renewed'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let (certs_total, certs_valid, certs_expiring, certs_expired) = match cert_row {
        Ok(r) => (
            r.try_get::<i64, _>("total").unwrap_or(0),
            r.try_get::<i64, _>("valid").unwrap_or(0),
            r.try_get::<i64, _>("expiring").unwrap_or(0),
            r.try_get::<i64, _>("expired").unwrap_or(0),
        ),
        Err(e) => return ApiResponse::from(TopemsError::internal("load certs", e)),
    };

    let freeze_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'frozen'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let frozen = match freeze_row {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0) > 0,
        Err(e) => return ApiResponse::from(TopemsError::internal("load freeze", e)),
    };

    let blacklist = super::supplier_blacklist::active_block(&mut **txn, supplier)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
            None
        });
    let (blacklisted, blacklist_severity) = match blacklist {
        Some(b) => (true, Some(b.severity)),
        None => (false, None),
    };

    let switch_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c FROM scm.supplier_switch_shortlists
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'shortlisted'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let shortlisted_switch = match switch_row {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0),
        Err(e) => return ApiResponse::from(TopemsError::internal("load shortlist", e)),
    };

    let exit_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c FROM scm.supplier_exits
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;

    let exit_records = match exit_row {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0),
        Err(e) => return ApiResponse::from(TopemsError::internal("load exits", e)),
    };

    let req_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FILTER (WHERE status = 'open')::bigint AS open_cnt,
               COUNT(*) FILTER (WHERE status = 'open' AND due_date < CURRENT_DATE)::bigint AS overdue_cnt,
               COALESCE(MAX(CASE WHEN status = 'open'
                                 THEN GREATEST(CURRENT_DATE - due_date, 0) END), 0)::bigint AS max_overdue
        FROM scm.supplier_certificate_requests
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await;
    let (open_requests, overdue_requests, max_overdue_days) = match req_row {
        Ok(r) => (
            r.try_get::<i64, _>("open_cnt").unwrap_or(0),
            r.try_get::<i64, _>("overdue_cnt").unwrap_or(0),
            r.try_get::<i64, _>("max_overdue").unwrap_or(0),
        ),
        Err(e) => {
            return ApiResponse::from(TopemsError::internal("load certificate requests", e));
        }
    };

    let blocked_last30 = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c
        FROM scm.supplier_block_events
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND occurred_at >= now() - interval '30 days'
        "#
    ))
    .bind(supplier)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0),
        Err(e) => return ApiResponse::from(TopemsError::internal("load block events", e)),
    };

    let on_time_rate = if delivered > 0 {
        Some(ratio_i64(ontime) * 100.0 / ratio_i64(delivered))
    } else {
        None
    };
    let defect_rate = if inspected_qty > 0.0 {
        Some(failed_qty * 100.0 / inspected_qty)
    } else {
        None
    };

    let facts = Facts {
        blacklisted,
        frozen,
        certs_expired,
        certs_expiring,
        certs_total,
        open_returns,
        pending_claim,
        on_time_rate,
        delivered_orders: delivered,
        inflight_count,
        material_count,
        open_requests,
        overdue_requests,
        max_overdue_days,
        blocked_last30,
    };
    let score = score_of(&facts);
    let grade = grade_for(&facts, score).to_string();
    let actions = build_actions(&facts);
    let verdict = verdict_of(&grade, score, &actions);

    let body = Profile360 {
        supplier_id: supplier.to_string(),
        supplier_no: base.try_get("supplier_no").ok(),
        supplier_name: base.try_get("name").ok(),
        status: base.try_get("status").ok(),
        category: base.try_get("category").ok(),
        level: base.try_get("level").ok(),
        credit_rating: base.try_get("credit_rating").ok(),
        risk_level: base.try_get("risk_level").ok(),
        lead_time_days: base.try_get("lead_time_days").ok(),
        joined_at: base.try_get("joined_at").ok(),
        score,
        grade,
        verdict,
        scale: ScaleBlock {
            material_count,
            total_quota,
            avg_price,
        },
        delivery: DeliveryBlock {
            orders_180d,
            amount_180d,
            delivered_orders: delivered,
            on_time_rate,
            avg_delay_days: avg_delay,
            inflight_count,
            inflight_amount,
        },
        quality: QualityBlock {
            inspections_180d,
            failed_batches,
            defect_rate,
            returns_180d,
            open_returns,
            pending_claim,
        },
        risk: RiskBlock {
            blacklisted,
            blacklist_severity,
            frozen,
            certs_total,
            certs_valid,
            certs_expiring,
            certs_expired,
            shortlisted_switch,
            exit_records,
            open_requests,
            overdue_requests,
            max_overdue_days,
            blocked_last30,
        },
        actions,
    };

    ApiResponse::success(body, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean() -> Facts {
        Facts {
            blacklisted: false,
            frozen: false,
            certs_expired: 0,
            certs_expiring: 0,
            certs_total: 3,
            open_returns: 0,
            pending_claim: 0.0,
            on_time_rate: Some(95.0),
            delivered_orders: 10,
            inflight_count: 2,
            material_count: 4,
            ..Default::default()
        }
    }

    #[test]
    fn blocked_traffic_counts_as_activity() {
        // 从没合作过、也没有任何数据，但一直有人给它下单被拦：不算"数据不足"
        let mut f = Facts::default();
        assert!(is_sparse(&f));
        f.blocked_last30 = 2;
        assert!(!is_sparse(&f));
    }

    #[test]
    fn blocked_demand_action_sits_in_middle() {
        let mut f = clean();
        f.frozen = true;
        f.blocked_last30 = 4;
        let acts = build_actions(&f);
        let act = acts
            .iter()
            .find(|a| a.key == "blocked_demand")
            .expect("should suggest handling blocked demand");
        assert_eq!(act.severity, "medium");
        assert_eq!(act.target, "block_audit");
        assert!(act.why.contains("4 次"));

        // 没冻结也没拉黑还在被拦，属于历史遗留，放低一档
        let mut odd = clean();
        odd.blocked_last30 = 1;
        let low = build_actions(&odd)
            .into_iter()
            .find(|a| a.key == "blocked_demand")
            .expect("still surfaces");
        assert_eq!(low.severity, "low");
    }

    #[test]
    fn frozen_supplier_is_never_healthy() {
        let f = clean();
        assert_eq!(grade_for(&f, score_of(&f)), "healthy");
        // 冻结只扣 15 分，分数仍是 85，但结论必须降级
        let mut frozen = clean();
        frozen.frozen = true;
        assert_eq!(score_of(&frozen), 85);
        assert_eq!(grade_for(&frozen, score_of(&frozen)), "watch");
    }

    #[test]
    fn every_action_carries_a_target() {
        // T99 前端靠 target 决定打开哪个面板，空值会让"去处理"点下去没反应
        let mut worst = clean();
        worst.blacklisted = true;
        worst.frozen = true;
        worst.certs_expired = 2;
        worst.open_returns = 1;
        worst.pending_claim = 500.0;
        worst.on_time_rate = Some(50.0);
        worst.material_count = 0;
        let acts = build_actions(&worst);
        assert!(!acts.is_empty());
        for a in &acts {
            assert!(!a.target.is_empty(), "action {} has empty target", a.key);
            assert!(
                matches!(
                    a.target.as_str(),
                    "certificate"
                        | "freeze"
                        | "blacklist"
                        | "returns"
                        | "evaluation"
                        | "products"
                        | "orders"
                ),
                "unexpected target {}",
                a.target
            );
        }
    }

    #[test]
    fn scoring_deductions() {
        let f = clean();
        assert_eq!(score_of(&f), 100);
        assert_eq!(grade_of(100), "healthy");

        let mut bl = f.clone();
        bl.blacklisted = true;
        assert_eq!(score_of(&bl), 70);
        assert_eq!(grade_of(70), "watch");

        let mut bad = f.clone();
        bad.blacklisted = true;
        bad.frozen = true;
        bad.certs_expired = 2;
        bad.open_returns = 1;
        bad.on_time_rate = Some(60.0);
        assert_eq!(score_of(&bad), 10);
        assert_eq!(grade_of(10), "risk");
    }

    #[test]
    fn score_clamps_at_zero() {
        let mut f = clean();
        f.blacklisted = true;
        f.frozen = true;
        f.certs_expired = 3;
        f.open_returns = 2;
        f.pending_claim = 500.0;
        f.on_time_rate = Some(10.0);
        f.material_count = 0;
        assert_eq!(score_of(&f), 0);
    }

    #[test]
    fn actions_ordered_by_urgency() {
        let mut f = clean();
        f.blacklisted = true;
        f.open_returns = 2;
        f.inflight_count = 3;
        let acts = build_actions(&f);
        assert_eq!(acts.first().map(|a| a.key.as_str()), Some("blacklist"));
        assert_eq!(acts.first().map(|a| a.severity.as_str()), Some("high"));
        assert!(acts.iter().any(|a| a.key == "open_returns"));
        assert_eq!(acts.last().map(|a| a.severity.as_str()), Some("low"));
    }

    #[test]
    fn sparse_supplier_is_not_healthy() {
        let f = Facts {
            material_count: 0,
            ..clean()
        };
        assert!(!is_sparse(&f), "有证照和订单就不算空壳");

        let empty = Facts::default();
        assert!(is_sparse(&empty));
    }

    #[test]
    fn overdue_cert_request_costs_ten_points() {
        let f = clean();
        assert_eq!(score_of(&f), 100);

        let mut waiting = clean();
        waiting.open_requests = 1;
        assert_eq!(score_of(&waiting), 100, "只是还在等，不扣分");

        let mut stuck = clean();
        stuck.open_requests = 2;
        stuck.overdue_requests = 1;
        stuck.max_overdue_days = 11;
        assert_eq!(score_of(&stuck), 90, "催了没回音才扣");
        assert_eq!(grade_for(&stuck, 90), "watch", "还有分也不能说它健康");
    }

    #[test]
    fn overdue_request_outranks_waiting_one() {
        let mut stuck = clean();
        stuck.overdue_requests = 1;
        stuck.max_overdue_days = 11;
        let acts = build_actions(&stuck);
        let a = acts
            .iter()
            .find(|a| a.key == "cert_request_overdue")
            .expect("超期要出现在建议里");
        assert_eq!(a.severity, "medium");
        assert!(a.why.contains("11"));

        let mut waiting = clean();
        waiting.open_requests = 1;
        let acts2 = build_actions(&waiting);
        let b = acts2
            .iter()
            .find(|a| a.key == "cert_request_open")
            .expect("在等回传也要提醒");
        assert_eq!(b.severity, "low");
        // 超期的不能再冒出一条"在等"的
        assert!(!acts.iter().any(|x| x.key == "cert_request_open"));
    }

    #[test]
    fn clean_supplier_has_no_urgent_actions() {
        let f = clean();
        let acts = build_actions(&f);
        assert!(acts.iter().all(|a| a.severity != "high"));
        // 有在途单时仍会给一条低优提醒
        assert!(acts.iter().any(|a| a.key == "inflight"));
    }
}
