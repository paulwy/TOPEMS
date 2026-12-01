//! 供应商质量预警与考核回写（T78）。
//!
//! T77 把"因来料不合格损失多少、谁在拖后腿"算出来了，但结论停在只读页面：
//! 建议质量分没人用，评估单里还躺着上次的旧分，采购照旧下单。
//!
//! 本模块做两件事，把结论接进流程：
//! 1. `GET /api/scm/supplier-quality-alerts` 按周期统计供应商质量表现，
//!    与最新一条评估单的质量分对比，算出预警等级与建议动作（只读，不写库）。
//! 2. `POST /api/scm/supplier-quality-alerts/{supplier_id}/sync-quality-score`
//!    把建议质量分写回该供应商最新评估单，并按 40/30/20/10 权重重算总分，
//!    在 comments 里留下"由质量损失台账回写"的痕迹，便于审计与复盘。
//!
//! 回写是显式动作，不自动覆盖历史评分：质量分只影响最新一张评估单，
//! 且重复点击幂等（分差小于 0.05 视为已一致，不写库）。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::quality_loss_ledger::suggested_quality_score;
use super::settings_policy::classify_tier;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 默认预警阈值：质量分低于 70 视为需要干预（与台账 watch 档下沿一致）。
const DEFAULT_THRESHOLD: f64 = 70.0;
/// 低于阈值这么多分算严重，建议暂停新单。
const CRITICAL_GAP: f64 = 15.0;
/// 建议分与评估单记录的差小于该值视为已一致，不做无意义写库。
const EPSILON: f64 = 0.05;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/supplier-quality-alerts", get(alert_overview))
        .route(
            "/supplier-quality-alerts/{supplier_id}/sync-quality-score",
            post(sync_quality_score),
        )
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

// ---------------------------------------------------------------------------
// 纯函数（可单测）
// ---------------------------------------------------------------------------

/// 预警等级：`unknown`（无样本）/ `critical`（低于阈值 15 分以上）/ `warning` / `ok`。
#[must_use]
pub fn alert_level(score: Option<f64>, threshold: f64) -> &'static str {
    match score {
        None => "unknown",
        Some(v) if v <= threshold - CRITICAL_GAP => "critical",
        Some(v) if v < threshold => "warning",
        Some(_) => "ok",
    }
}

/// 建议动作：把"这分意味着该怎么办"说成人话，避免只给一个红黄标记。
#[must_use]
pub fn recommended_action(level: &str) -> &'static str {
    match level {
        "critical" => "暂停新单并约谈，存量订单全检",
        "warning" => "限制下单比例并加严来料检验",
        "ok" => "",
        _ => "补足检验样本后再评估",
    }
}

/// 评估总分：质量 40% + 交付 30% + 价格 20% + 服务 10%（与自动评估同口径）。
#[must_use]
pub fn recalc_overall(quality: f64, delivery: f64, price: f64, service: f64) -> f64 {
    round1(quality * 0.4 + delivery * 0.3 + price * 0.2 + service * 0.1)
}

/// 建议分与已记录分的差距；任一侧无值时返回 `None`（无法比较，不要造一个差值）。
pub fn score_gap(suggested: Option<f64>, recorded: Option<f64>) -> Option<f64> {
    match (suggested, recorded) {
        (Some(s), Some(r)) => Some(round1(s - r)),
        _ => None,
    }
}

/// 是否需要写回：有建议分、有可写的评估单，且分差超过容差。
#[must_use]
pub fn needs_sync(suggested: Option<f64>, recorded: Option<f64>, can_write: bool) -> bool {
    if !can_write {
        return false;
    }
    match score_gap(suggested, recorded) {
        Some(gap) => gap.abs() > EPSILON,
        None => false,
    }
}

// ---------------------------------------------------------------------------
// 视图结构
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct AlertQuery {
    /// 统计窗口（天），默认 90
    pub days: Option<i64>,
    /// 质量分预警阈值，默认 70
    pub threshold: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertSummary {
    pub days: i64,
    pub threshold: f64,
    /// 窗口内有检验样本的供应商家数
    pub suppliers: i64,
    pub critical: i64,
    pub warning: i64,
    pub ok: i64,
    /// 建议分与评估单记录的差（负值代表现有评分虚高）
    pub avg_gap: Option<f64>,
    /// 建议分与记录不一致、可回写的家数
    pub pending_sync: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertRow {
    pub supplier_id: Option<String>,
    pub supplier_name: String,
    pub batches: i64,
    pub failed_batches: i64,
    pub inspected_quantity: f64,
    pub failed_quantity: f64,
    pub returned_quantity: f64,
    pub concession_quantity: f64,
    pub defect_rate: Option<f64>,
    pub return_rate: Option<f64>,
    pub suggested_quality_score: Option<f64>,
    /// 最新评估单里的质量分
    pub recorded_quality_score: Option<f64>,
    pub recorded_overall_score: Option<f64>,
    pub evaluation_no: Option<String>,
    pub evaluation_id: Option<String>,
    pub tier: String,
    /// 建议分 − 记录分；负值说明现有评分偏高
    pub gap: Option<f64>,
    pub level: String,
    pub action: String,
    pub needs_sync: bool,
    /// 无法回写的原因（未关联供应商、没有评估单等）
    pub sync_blocker: Option<String>,
    /// 检验单没写 supplier_id，按供应商名称唯一匹配上的（前端提示"按名称匹配"）
    pub matched_by_name: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertOverview {
    pub summary: AlertSummary,
    pub rows: Vec<AlertRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub supplier_id: String,
    pub supplier_name: String,
    pub evaluation_no: String,
    /// 是否真的写了库（分差在容差内时 false）
    pub changed: bool,
    pub before_quality: Option<f64>,
    pub after_quality: f64,
    pub before_overall: Option<f64>,
    pub after_overall: f64,
    pub tier: String,
}

// ---------------------------------------------------------------------------
// 查询
// ---------------------------------------------------------------------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/supplier-quality-alerts",
    responses(
        (status = 200, description = "供应商质量预警总览", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn alert_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<AlertQuery>,
) -> ApiResponse<AlertOverview> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立质量预警作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let days = query.days.unwrap_or(90).clamp(1, 3650);
    let threshold = query
        .threshold
        .filter(|v| (0.0..=100.0).contains(v))
        .unwrap_or(DEFAULT_THRESHOLD);

    let quality_rows = match load_supplier_quality(&mut scope, tenant, days).await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("质量预警按供应商聚合失败: {}", e);
            return ApiResponse::from(TopemsError::internal("质量预警统计失败", e));
        }
    };

    let recorded = match load_latest_evaluations(&mut scope, tenant).await {
        Ok(map) => map,
        Err(e) => {
            tracing::error!("读取最新评估单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("读取评估单失败", e));
        }
    };

    // 历史检验单的到货通知常没写 supplier_id，只有 supplier_name。
    // 名称在有效供应商里唯一时用它兜底匹配，避免这些历史数据永远无法回写；
    // 同名多家则不猜，留给人工。
    let by_name = load_suppliers_by_name(&mut scope, tenant)
        .await
        .unwrap_or_default();

    let mut summary = AlertSummary {
        days,
        threshold,
        suppliers: i64::try_from(quality_rows.len()).unwrap_or(i64::MAX),
        critical: 0,
        warning: 0,
        ok: 0,
        avg_gap: None,
        pending_sync: 0,
    };

    let mut rows = Vec::with_capacity(quality_rows.len());
    let mut gap_sum = 0.0;
    let mut gap_count = 0u32;

    for q in quality_rows {
        let (supplier_id, matched_by_name) = match q.supplier_id.clone() {
            Some(id) => (Some(id), false),
            None => match by_name.get(&q.supplier_name) {
                Some(id) => (Some(id.clone()), true),
                None => (None, false),
            },
        };
        let score = suggested_quality_score(q.inspected, q.failed, q.returned, q.concession);
        let level = alert_level(score, threshold);
        match level {
            "critical" => summary.critical += 1,
            "warning" => summary.warning += 1,
            "ok" => summary.ok += 1,
            _ => {}
        }

        let eval = supplier_id.as_ref().and_then(|id| recorded.get(id));
        let recorded_quality = eval.map(|e| e.quality);
        let recorded_overall = eval.map(|e| e.overall);
        let gap = score_gap(score, recorded_quality);
        if let Some(g) = gap {
            gap_sum += g;
            gap_count += 1;
        }

        let can_write = supplier_id.is_some() && eval.is_some();
        let sync = needs_sync(score, recorded_quality, can_write);
        if sync {
            summary.pending_sync += 1;
        }

        let blocker = if supplier_id.is_none() {
            Some("检验单未关联供应商".to_string())
        } else if eval.is_none() {
            Some("该供应商还没有评估单".to_string())
        } else {
            None
        };

        let tier = classify_tier(recorded_overall, &TierPolicyDefault::value()).to_string();

        rows.push(AlertRow {
            supplier_id,
            supplier_name: q.supplier_name,
            batches: q.batches,
            failed_batches: q.failed_batches,
            inspected_quantity: q.inspected,
            failed_quantity: q.failed,
            returned_quantity: q.returned,
            concession_quantity: q.concession,
            defect_rate: ratio(q.failed, q.inspected),
            return_rate: ratio(q.returned, q.inspected),
            suggested_quality_score: score,
            recorded_quality_score: recorded_quality,
            recorded_overall_score: recorded_overall,
            evaluation_no: eval.map(|e| e.evaluation_no.clone()),
            evaluation_id: eval.map(|e| e.id.clone()),
            tier,
            gap,
            level: level.to_string(),
            action: recommended_action(level).to_string(),
            needs_sync: sync,
            sync_blocker: blocker,
            matched_by_name,
        });
    }

    // 最该处理的排前面：严重 → 预警 → 未知 → 正常，同级按不合格数量降序
    rows.sort_by(|a, b| {
        let rank = |l: &str| match l {
            "critical" => 0,
            "warning" => 1,
            "unknown" => 2,
            _ => 3,
        };
        rank(&a.level)
            .cmp(&rank(&b.level))
            .then(b.failed_quantity.total_cmp(&a.failed_quantity))
    });

    if gap_count > 0 {
        summary.avg_gap = Some(round1(gap_sum / f64::from(gap_count)));
    }

    ApiResponse::success(AlertOverview { summary, rows }, "查询成功")
}

struct QualityAgg {
    supplier_id: Option<String>,
    supplier_name: String,
    batches: i64,
    failed_batches: i64,
    inspected: f64,
    failed: f64,
    returned: f64,
    concession: f64,
}

async fn load_supplier_quality(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    days: i64,
) -> Result<Vec<QualityAgg>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT n.supplier_id::text AS supplier_id, \
                COALESCE(n.supplier_name, '未关联供应商') AS supplier_name, \
                count(*)::bigint AS batches, \
                count(*) FILTER (WHERE i.status = 'failed')::bigint AS failed_batches, \
                COALESCE(sum(i.inspected_quantity), 0)::float8 AS inspected, \
                COALESCE(sum(i.failed_quantity), 0)::float8 AS failed, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'return' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS returned, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'accept' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS concession \
         FROM scm.incoming_inspections i \
         LEFT JOIN scm.incoming_notices n \
                ON n.id = i.notice_id AND n.deleted_at IS NULL \
         WHERE i.tenant_id = $1::uuid AND i.deleted_at IS NULL \
           AND i.created_at >= now() - ($2::int * interval '1 day') \
         GROUP BY n.supplier_id, n.supplier_name"
    ))
    .bind(tenant)
    .bind(i32::try_from(days).unwrap_or(i32::MAX))
    .fetch_all(&mut *scope)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| QualityAgg {
            supplier_id: row
                .try_get::<Option<String>, _>("supplier_id")
                .unwrap_or(None),
            supplier_name: row.try_get("supplier_name").unwrap_or_default(),
            batches: row.try_get("batches").unwrap_or(0),
            failed_batches: row.try_get("failed_batches").unwrap_or(0),
            inspected: row.try_get("inspected").unwrap_or(0.0),
            failed: row.try_get("failed").unwrap_or(0.0),
            returned: row.try_get("returned").unwrap_or(0.0),
            concession: row.try_get("concession").unwrap_or(0.0),
        })
        .collect())
}

/// 名称 → 供应商 id（只收同名唯一且有效的，同名多家不参与匹配）。
async fn load_suppliers_by_name(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
) -> Result<std::collections::HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, id::text AS sid FROM scm.suppliers          WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND name IS NOT NULL"
    ))
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    let mut seen: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    for row in rows {
        let name: String = row.try_get("name").unwrap_or_default();
        let sid: String = row.try_get("sid").unwrap_or_default();
        match seen.get_mut(&name) {
            Some(slot) => *slot = None, // 同名多家：标记为不可匹配
            None => {
                seen.insert(name, Some(sid));
            }
        }
    }
    Ok(seen
        .into_iter()
        .filter_map(|(k, v)| v.map(|id| (k, id)))
        .collect())
}

#[derive(Clone)]
struct EvalRecord {
    id: String,
    evaluation_no: String,
    quality: f64,
    delivery: f64,
    price: f64,
    service: f64,
    overall: f64,
}

async fn load_latest_evaluations(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
) -> Result<std::collections::HashMap<String, EvalRecord>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT DISTINCT ON (supplier_id) \
                supplier_id::text AS sid, id::text AS eid, evaluation_no, \
                COALESCE(quality_score, 0)::float8 AS quality, \
                COALESCE(delivery_score, 0)::float8 AS delivery, \
                COALESCE(price_score, 0)::float8 AS price, \
                COALESCE(service_score, 0)::float8 AS service, \
                COALESCE(overall_score, 0)::float8 AS overall \
         FROM scm.supplier_evaluations \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND supplier_id IS NOT NULL \
         ORDER BY supplier_id, evaluation_date DESC, created_at DESC"
    ))
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    let mut map = std::collections::HashMap::new();
    for row in rows {
        let sid: String = row.try_get("sid").unwrap_or_default();
        if sid.is_empty() {
            continue;
        }
        map.insert(
            sid,
            EvalRecord {
                id: row.try_get("eid").unwrap_or_default(),
                evaluation_no: row.try_get("evaluation_no").unwrap_or_default(),
                quality: row.try_get("quality").unwrap_or(0.0),
                delivery: row.try_get("delivery").unwrap_or(0.0),
                price: row.try_get("price").unwrap_or(0.0),
                service: row.try_get("service").unwrap_or(0.0),
                overall: row.try_get("overall").unwrap_or(0.0),
            },
        );
    }
    Ok(map)
}

fn ratio(numerator: f64, denominator: f64) -> Option<f64> {
    if denominator <= 0.0 {
        None
    } else {
        Some(numerator / denominator)
    }
}

/// 档位阈值取默认策略（与分级设置页默认值一致），用于给行上显示 A/B/C/D。
struct TierPolicyDefault;

impl TierPolicyDefault {
    fn value() -> super::settings_policy::TierPolicy {
        super::settings_policy::TierPolicy::default()
    }
}

// ---------------------------------------------------------------------------
// 回写
// ---------------------------------------------------------------------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/supplier-quality-alerts/{supplier_id}/sync-quality-score",
    params(("supplier_id" = String, Path, description = "供应商 ID")),
    responses(
        (status = 200, description = "把建议质量分回写到评估单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn sync_quality_score(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(supplier_id): Path<String>,
) -> ApiResponse<SyncResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    if Uuid::parse_str(&supplier_id).is_err() {
        return ApiResponse::from(TopemsError::ValidationFailed("供应商 ID 不合法".into()));
    }

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立回写作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 建议分统一按 90 天窗口算，与台账默认窗口一致，避免两次点击得到不同结论
    let quality_rows = match load_supplier_quality(&mut scope, tenant, 90).await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("回写前统计质量失败: {}", e);
            return ApiResponse::from(TopemsError::internal("质量统计失败", e));
        }
    };
    let target = quality_rows
        .into_iter()
        .find(|q| q.supplier_id.as_deref() == Some(&supplier_id));
    let agg = match target {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该供应商近 90 天没有来料检验记录，无法计算建议质量分".into(),
            ))
        }
    };
    let suggested =
        match suggested_quality_score(agg.inspected, agg.failed, agg.returned, agg.concession) {
            Some(v) => v,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "检验数量为 0，无法计算建议质量分".into(),
                ))
            }
        };

    let latest = match load_latest_evaluations(&mut scope, tenant).await {
        Ok(map) => map.get(&supplier_id).cloned(),
        Err(e) => {
            tracing::error!("回写前读取评估单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("读取评估单失败", e));
        }
    };
    let eval = match latest {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该供应商还没有评估单，请先执行自动评估".into(),
            ))
        }
    };
    let eval_id = match Uuid::parse_str(&eval.id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::internal("评估单 ID 异常", "invalid uuid"))
        }
    };

    let after_overall = recalc_overall(suggested, eval.delivery, eval.price, eval.service);
    let changed = (suggested - eval.quality).abs() > EPSILON;

    // 幂等：分差在容差内只回结果，不写库、不刷更新时间
    if changed {
        let note = format!(
            "质量分由质量损失台账回写（{:.1} → {:.1}，近 90 天检验 {:.0}、不合格 {:.0}、退货 {:.0}、让步 {:.0}）",
            eval.quality, suggested, agg.inspected, agg.failed, agg.returned, agg.concession
        );
        let updated = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.supplier_evaluations \
             SET quality_score = $3, overall_score = $4, total_score = $4, \
                 comments = CASE WHEN comments IS NULL OR comments = '' THEN $5 \
                                 ELSE comments || '；' || $5 END, \
                 updated_at = now() \
             WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(eval_id)
        .bind(tenant)
        .bind(suggested)
        .bind(after_overall)
        .bind(note)
        .execute(&mut scope)
        .await;

        match updated {
            Ok(res) if res.rows_affected() > 0 => {}
            Ok(_) => {
                return ApiResponse::from(TopemsError::ResourceNotFound("评估单不存在".into()));
            }
            Err(e) => {
                tracing::error!("回写质量分失败: {}", e);
                return ApiResponse::from(TopemsError::internal("回写质量分失败", e));
            }
        }
    }

    let tier = classify_tier(Some(after_overall), &TierPolicyDefault::value()).to_string();
    ApiResponse::success(
        SyncResult {
            supplier_id,
            supplier_name: agg.supplier_name,
            evaluation_no: eval.evaluation_no,
            changed,
            before_quality: Some(round1(eval.quality)),
            after_quality: suggested,
            before_overall: Some(round1(eval.overall)),
            after_overall,
            tier,
        },
        if changed {
            "质量分已回写"
        } else {
            "质量分与建议值一致，无需回写"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_split_at_threshold_and_critical_gap() {
        assert_eq!(alert_level(None, 70.0), "unknown");
        assert_eq!(alert_level(Some(69.9), 70.0), "warning");
        assert_eq!(alert_level(Some(55.0), 70.0), "critical");
        assert_eq!(alert_level(Some(70.0), 70.0), "ok");
        assert_eq!(alert_level(Some(95.0), 70.0), "ok");
    }

    #[test]
    fn actions_explain_what_to_do() {
        assert!(recommended_action("critical").contains("暂停"));
        assert!(recommended_action("warning").contains("加严"));
        assert_eq!(recommended_action("ok"), "");
        assert!(recommended_action("unknown").contains("样本"));
    }

    #[test]
    fn overall_uses_same_weights_as_auto_eval() {
        assert_eq!(recalc_overall(100.0, 100.0, 100.0, 100.0), 100.0);
        assert_eq!(recalc_overall(90.0, 80.0, 70.0, 60.0), 80.0);
        // 质量权重最高：只降质量 10 分，总分应降 4 分
        assert_eq!(recalc_overall(80.0, 90.0, 90.0, 90.0), 86.0);
    }

    #[test]
    fn gap_needs_both_sides() {
        assert_eq!(score_gap(Some(50.0), Some(80.0)), Some(-30.0));
        assert_eq!(score_gap(None, Some(80.0)), None);
        assert_eq!(score_gap(Some(50.0), None), None);
    }

    #[test]
    fn sync_only_when_gap_meaningful() {
        assert!(needs_sync(Some(50.0), Some(80.0), true));
        assert!(!needs_sync(Some(50.0), Some(50.02), true), "容差内视为一致");
        assert!(!needs_sync(Some(50.0), Some(80.0), false), "不可写时不提示");
        assert!(!needs_sync(None, Some(80.0), true), "无建议分不回写");
    }
}
