//! 换供候选推荐（T93）。
//!
//! 复盘结论是「考虑换供」之后，下一步是「换成谁」。以前这步靠人翻聊天记录和经验，
//! 这里按物料把候选算出来：
//!
//! - 以被冻结供应商当前供货的物料清单为基准；
//! - 候选必须供同一物料，供应商状态正常、且不处于拦单冻结（caution 观察级可以用）；
//! - 按覆盖度（供得齐不齐）、价格（比原供应商贵还是便宜）、交期给一个 0-100 的分；
//! - 供不齐的物料单独列出来，别让人以为换一家就能全接。
//!
//! 选中候选后可以锁定（shortlist），后续真正转单按锁定结果走。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{clamp_i32, count_i64, ratio_i64, ratio_usize};
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/{id}/switch-candidates", get(candidates))
        .route(
            "/suppliers/{id}/switch-candidates/{target}/shortlist",
            post(shortlist),
        )
}

// ===================== 纯判定 =====================

/// 覆盖度：候选能供的物料数 / 目标供应商在供物料数。
#[must_use]
pub fn coverage_ratio(shared: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    (ratio_i64(shared) / ratio_i64(total)).clamp(0.0, 1.0)
}

/// 价差百分比：正数表示候选更便宜，负数表示更贵。以原供应商均价为基准。
#[must_use]
pub fn price_edge_pct(target_price: f64, candidate_price: f64) -> f64 {
    if target_price <= 0.0 || candidate_price <= 0.0 {
        return 0.0;
    }
    (((target_price - candidate_price) / target_price) * 1000.0).round() / 10.0
}

/// 交期优势百分比：正数表示候选交期更短。缺数据按 0（中性）处理。
#[must_use]
pub fn lead_edge_pct(target_lead: f64, candidate_lead: f64) -> f64 {
    if target_lead <= 0.0 || candidate_lead <= 0.0 {
        return 0.0;
    }
    (((target_lead - candidate_lead) / target_lead) * 1000.0).round() / 10.0
}

/// 综合分：覆盖 60 + 价格 30 + 交期 10，均按 ±50% 归一。
#[must_use]
pub fn score_of(coverage: f64, price_edge: f64, lead_edge: f64) -> f64 {
    let price_factor = ((price_edge + 50.0) / 100.0).clamp(0.0, 1.0);
    let lead_factor = ((lead_edge + 50.0) / 100.0).clamp(0.0, 1.0);
    ((coverage * 60.0 + price_factor * 30.0 + lead_factor * 10.0) * 10.0).round() / 10.0
}

/// 候选自己最近也被拦过，说明它同样在被业务硬压、或是刚被处理过，别让它排前面。
/// 按次数分档扣分：1-2 次扣 3，3-5 次扣 8，6 次以上扣 15。
#[must_use]
pub fn block_penalty(blocked_last30: i64) -> f64 {
    match blocked_last30 {
        i if i <= 0 => 0.0,
        1..=2 => 3.0,
        3..=5 => 8.0,
        _ => 15.0,
    }
}

/// 换供有多急：没人再给这家下单就不急，一直被拦说明需求堵在那儿。
#[must_use]
pub fn switch_pressure(blocked_last30: i64, inflight_amount: f64) -> &'static str {
    if blocked_last30 >= 3 || inflight_amount >= 10000.0 {
        "high"
    } else if blocked_last30 > 0 || inflight_amount > 0.0 {
        "watch"
    } else {
        "none"
    }
}

/// 金额带千分位，提示文案里 ¥29080.00 这种读起来费劲。
#[must_use]
pub fn money_cn(v: f64) -> String {
    let neg = v < 0.0;
    let text = format!("{:.2}", v.abs());
    let (int_part, dec) = text.split_once('.').unwrap_or((text.as_str(), "00"));
    let chars: Vec<char> = int_part.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c);
    }
    format!("{}{}.{}", if neg { "-" } else { "" }, out, dec)
}

/// 给换供弹窗的一句话说明，别让人只看候选分就决定。
#[must_use]
pub fn demand_hint(
    blocked_last30: i64,
    blocked_amount: f64,
    inflight_count: i64,
    inflight_amount: f64,
) -> String {
    match switch_pressure(blocked_last30, inflight_amount) {
        "high" => format!(
            "近 30 天有 {blocked_last30} 次下单被拦（¥{}），另有 {inflight_count} 单在途 ¥{}：先把在途转出去，再谈解冻",
            money_cn(blocked_amount),
            money_cn(inflight_amount)
        ),
        "watch" if blocked_last30 == 0 => format!(
            "近 30 天没人给这家下单，但还有 {inflight_count} 单在途 ¥{}：换供可以排期，先把在途走完",
            money_cn(inflight_amount)
        ),
        "watch" if inflight_count == 0 => format!(
            "近 30 天有 {blocked_last30} 次下单被拦（¥{}），已无在途单：换供可以排期",
            money_cn(blocked_amount)
        ),
        "watch" => format!(
            "近 30 天有 {blocked_last30} 次下单被拦（¥{}），{inflight_count} 单在途 ¥{}：换供可以排期，不用抢",
            money_cn(blocked_amount),
            money_cn(inflight_amount)
        ),
        _ => "近 30 天没有下单被拦，也没在途单，换供不着急".to_string(),
    }
}

/// 候选是否可用：状态必须是 active，且不在拦单冻结里。
#[must_use]
pub fn eligible(status: Option<&str>, freeze_level: Option<&str>) -> bool {
    let status_ok = matches!(
        status.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("active")
    );
    let not_blocked = freeze_level
        .map(|l| !super::supplier_freeze::blocks_order(l))
        .unwrap_or(true);
    status_ok && not_blocked
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetMaterial {
    pub material_code: String,
    pub material_name: Option<String>,
    pub unit_price: Option<f64>,
    pub lead_time_days: Option<i32>,
    pub quota_percentage: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub supplier_no: Option<String>,
    pub supplier_status: Option<String>,
    pub freeze_level: Option<String>,
    pub enabled: bool,
    pub shared_materials: i64,
    pub coverage_pct: f64,
    pub avg_price: Option<f64>,
    pub avg_lead_days: Option<f64>,
    pub quota_total: Option<f64>,
    pub price_edge_pct: f64,
    pub lead_edge_pct: f64,
    /// T112：候选自己近 30 天被拦几次，扣分用
    pub blocked_last30: i64,
    /// T210：该候选被复评定级为「引入备选」，进池时加分。
    pub review_verdict: Option<String>,
    pub score: f64,
    pub shared_codes: Vec<String>,
}

/// 被换掉的那家现在的处境：需求是不是还堵在它这儿。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchDemand {
    pub blocked_last30: i64,
    pub blocked_amount30: f64,
    pub inflight_count: i64,
    pub inflight_amount: f64,
    pub pressure: String,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    pub material_code: String,
    pub material_name: Option<String>,
    pub reason: String,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Shortlist {
    pub id: String,
    pub target_supplier_id: String,
    pub target_supplier_name: Option<String>,
    pub shared_materials: i64,
    pub coverage_pct: f64,
    pub score: f64,
    pub note: Option<String>,
    pub owner: Option<String>,
    pub status: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateBoard {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub materials: Vec<TargetMaterial>,
    pub candidates: Vec<Candidate>,
    /// T112：原供应商的需求压力，决定换供急不急
    pub demand: SwitchDemand,
    pub gaps: Vec<Gap>,
    pub shortlists: Vec<Shortlist>,
}

#[derive(Debug, Deserialize, Default, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShortlistRequest {
    pub note: Option<String>,
    pub owner: Option<String>,
    pub shared_materials: Option<i64>,
    pub coverage_pct: Option<f64>,
    pub score: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortlistResult {
    pub shortlist: Shortlist,
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/switch-candidates",
    tag = "scm",
    responses((status = 200, description = "OK"), (status = 500, description = "加载供应商冻结状态或拦截记录失败"))
)]
pub async fn candidates(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<CandidateBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:read") {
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

    let supplier = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };
    let supplier_name: Option<String> = supplier.try_get("name").ok();

    let material_rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT material_code, name, unit_price::float8 AS unit_price, lead_time_days,
               quota_percentage::float8 AS quota_percentage
        FROM scm.supplier_products
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND material_code IS NOT NULL AND btrim(material_code) <> ''
        ORDER BY material_code
        "#
    ))
    .bind(supplier_uuid)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load target materials", e)),
    };

    let materials: Vec<TargetMaterial> = material_rows
        .iter()
        .map(|r| TargetMaterial {
            material_code: r.try_get("material_code").unwrap_or_default(),
            material_name: r.try_get("name").ok(),
            unit_price: r.try_get("unit_price").ok(),
            lead_time_days: r.try_get("lead_time_days").ok(),
            quota_percentage: r.try_get("quota_percentage").ok(),
        })
        .collect();
    let codes: Vec<String> = materials.iter().map(|m| m.material_code.clone()).collect();
    let target_total = count_i64(materials.len());
    let target_price = if target_total == 0 {
        0.0
    } else {
        materials.iter().filter_map(|m| m.unit_price).sum::<f64>()
            / ratio_usize(
                materials
                    .iter()
                    .filter(|m| m.unit_price.is_some())
                    .count()
                    .max(1),
            )
    };
    let target_lead = {
        let leads: Vec<f64> = materials
            .iter()
            .filter_map(|m| m.lead_time_days)
            .map(f64::from)
            .collect();
        if leads.is_empty() {
            0.0
        } else {
            leads.iter().sum::<f64>() / ratio_usize(leads.len())
        }
    };

    // 冻结/被拦状态查不到 ≠ 这些候选都干净：降级成空表会让被冻、被拦的供应商
    // 在推荐排序里排到前面，直接换来一个不能用的接管方。
    let frozen_map = match load_frozen_map(txn).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "加载供应商冻结状态失败");
            return ApiResponse::server_error("加载供应商冻结状态失败");
        }
    };
    let blocked_map = match load_blocked_map(txn).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "加载供应商拦截记录失败");
            return ApiResponse::server_error("加载供应商拦截记录失败");
        }
    };

    let rows = if codes.is_empty() {
        Vec::new()
    } else {
        match sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT sp.supplier_id::text AS supplier_id, s.name, s.supplier_no, s.status,
                   COUNT(*)::bigint AS shared,
                   AVG(sp.unit_price)::float8 AS avg_price,
                   AVG(NULLIF(sp.lead_time_days, 0))::float8 AS avg_lead,
                   COALESCE(SUM(sp.quota_percentage), 0)::float8 AS quota_total,
                   array_agg(sp.material_code ORDER BY sp.material_code) AS codes
            FROM scm.supplier_products sp
            JOIN scm.suppliers s ON s.id = sp.supplier_id
            WHERE sp.deleted_at IS NULL AND s.deleted_at IS NULL
              AND sp.material_code = ANY($2::text[])
              AND sp.supplier_id <> $1::uuid
            GROUP BY 1, 2, 3, 4
            "#
        ))
        .bind(supplier_uuid)
        .bind(codes.clone())
        .fetch_all(&mut **txn)
        .await
        {
            Ok(rows) => rows,
            Err(e) => return ApiResponse::from(TopemsError::internal("load candidates", e)),
        }
    };

    let verdict_rows = sqlx::query(
        r#"
        SELECT DISTINCT ON (supplier_name) supplier_name, verdict
        FROM scm.po_health_supplier_reviews
        WHERE tenant_id = $1::uuid
        ORDER BY supplier_name, created_at DESC
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let verdict_map: HashMap<String, String> = match verdict_rows {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                let n: String = r.try_get("supplier_name").ok()?;
                let v: String = r.try_get("verdict").ok()?;
                Some((n, v))
            })
            .collect(),
        Err(e) => {
            tracing::error!("读取供应商复评定级失败: {}", e);
            HashMap::new()
        }
    };

    let mut covered: HashMap<String, i64> = HashMap::new();
    let mut candidates: Vec<Candidate> = Vec::with_capacity(rows.len());
    for r in &rows {
        let sid: Option<String> = r.try_get("supplier_id").ok().flatten();
        let Some(sid) = sid else { continue };
        let status: Option<String> = r.try_get("status").ok();
        let level = frozen_map.get(&sid).cloned();
        let shared: i64 = r.try_get("shared").unwrap_or(0);
        let avg_price: Option<f64> = r.try_get("avg_price").ok().flatten();
        let avg_lead: Option<f64> = r.try_get("avg_lead").ok().flatten();
        let shared_codes: Vec<String> = r.try_get("codes").ok().unwrap_or_default();
        for c in &shared_codes {
            *covered.entry(c.clone()).or_insert(0) += 1;
        }
        let blocked_last30 = blocked_map.get(&sid).copied().unwrap_or(0);
        let name: Option<String> = r.try_get("name").ok();
        let review_verdict = name.as_ref().and_then(|n| verdict_map.get(n).cloned());
        let backup_bonus = if review_verdict.as_deref() == Some("backup") {
            8.0
        } else {
            0.0
        };
        let coverage = coverage_ratio(shared, target_total);
        let pe = price_edge_pct(target_price, avg_price.unwrap_or(0.0));
        let le = lead_edge_pct(target_lead, avg_lead.unwrap_or(0.0));
        candidates.push(Candidate {
            supplier_id: sid,
            supplier_name: name.clone(),
            supplier_no: r.try_get("supplier_no").ok(),
            supplier_status: status.clone(),
            freeze_level: level.clone(),
            enabled: eligible(status.as_deref(), level.as_deref()),
            shared_materials: shared,
            coverage_pct: (coverage * 1000.0).round() / 10.0,
            avg_price,
            avg_lead_days: avg_lead,
            quota_total: r.try_get("quota_total").ok(),
            price_edge_pct: pe,
            lead_edge_pct: le,
            blocked_last30,
            review_verdict,
            // 自己也刚被拦过的候选，分要往下压，不能只看覆盖和价格
            score: ((score_of(coverage, pe, le) - block_penalty(blocked_last30) + backup_bonus)
                .clamp(0.0, 100.0)
                * 10.0)
                .round()
                / 10.0,
            shared_codes,
        });
    }
    candidates.sort_by(|a, b| {
        b.enabled.cmp(&a.enabled).then(
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });

    let demand_row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
          COALESCE((SELECT COUNT(*) FROM scm.supplier_block_events e
                    WHERE e.supplier_id = $1::uuid AND e.deleted_at IS NULL
                      AND e.occurred_at >= now() - interval '30 days'), 0)::bigint AS blocked_cnt,
          COALESCE((SELECT SUM(e.total_amount) FROM scm.supplier_block_events e
                    WHERE e.supplier_id = $1::uuid AND e.deleted_at IS NULL
                      AND e.occurred_at >= now() - interval '30 days'), 0)::float8 AS blocked_amount,
          COALESCE((SELECT COUNT(*) FROM scm.purchase_orders po
                    WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
                      AND po.status = ANY($2::text[])), 0)::bigint AS inflight_cnt,
          COALESCE((SELECT SUM(po.total_amount) FROM scm.purchase_orders po
                    WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
                      AND po.status = ANY($2::text[])), 0)::float8 AS inflight_amount
        "#
    ))
    .bind(supplier_uuid)
    .bind(vec!["approved", "confirmed", "pending"])
    .fetch_one(&mut **txn)
    .await
    {
        Ok(r) => r,
        Err(e) => return ApiResponse::from(TopemsError::internal("load switch demand", e)),
    };
    let blocked_last30: i64 = demand_row.try_get("blocked_cnt").unwrap_or(0);
    let blocked_amount30: f64 = demand_row.try_get("blocked_amount").unwrap_or(0.0);
    let inflight_count: i64 = demand_row.try_get("inflight_cnt").unwrap_or(0);
    let inflight_amount: f64 = demand_row.try_get("inflight_amount").unwrap_or(0.0);
    let demand = SwitchDemand {
        blocked_last30,
        blocked_amount30,
        inflight_count,
        inflight_amount,
        pressure: switch_pressure(blocked_last30, inflight_amount).to_string(),
        hint: demand_hint(
            blocked_last30,
            blocked_amount30,
            inflight_count,
            inflight_amount,
        ),
    };

    let gaps: Vec<Gap> = materials
        .iter()
        .filter(|m| !covered.contains_key(&m.material_code))
        .map(|m| Gap {
            material_code: m.material_code.clone(),
            material_name: m.material_name.clone(),
            reason: "没有其他供应商供这个物料".to_string(),
        })
        .collect();

    let shortlist_rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, target_supplier_id::text AS target_supplier_id,
               target_supplier_name, shared_materials::bigint AS shared_materials,
               coverage_pct::float8 AS coverage_pct, score::float8 AS score,
               note, owner, status,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_switch_shortlists
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        "#
    ))
    .bind(supplier_uuid)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load shortlists", e)),
    };
    let shortlists: Vec<Shortlist> = shortlist_rows
        .iter()
        .map(|r| Shortlist {
            id: r.try_get("id").unwrap_or_default(),
            target_supplier_id: r.try_get("target_supplier_id").unwrap_or_default(),
            target_supplier_name: r.try_get("target_supplier_name").ok(),
            shared_materials: r.try_get("shared_materials").unwrap_or(0),
            coverage_pct: r.try_get("coverage_pct").unwrap_or(0.0),
            score: r.try_get("score").unwrap_or(0.0),
            note: r.try_get("note").ok(),
            owner: r.try_get("owner").ok(),
            status: r
                .try_get("status")
                .unwrap_or_else(|_| "shortlisted".to_string()),
            created_at: r.try_get("created_at").ok(),
        })
        .collect();

    ApiResponse::success(
        CandidateBoard {
            supplier_id: supplier_uuid.to_string(),
            supplier_name,
            materials,
            candidates,
            demand,
            gaps,
            shortlists,
        },
        "ok",
    )
}

/// 近 30 天各供应商被拦次数，一次查完再按 id 取，避免在分组查询里做相关子查询。
async fn load_blocked_map(
    txn: &mut sqlx::PgConnection,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_id::text AS supplier_id, COUNT(*)::bigint AS c
        FROM scm.supplier_block_events
        WHERE deleted_at IS NULL AND occurred_at >= now() - interval '30 days'
        GROUP BY 1
        "#
    ))
    .fetch_all(&mut *txn)
    .await?;
    let mut map = HashMap::new();
    for r in rows {
        let id: String = r.try_get("supplier_id").unwrap_or_default();
        let c: i64 = r.try_get("c").unwrap_or(0);
        map.insert(id, c);
    }
    Ok(map)
}

async fn load_frozen_map(
    txn: &mut sqlx::PgConnection,
) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_id::text AS supplier_id, COALESCE(level, 'suspended') AS level
        FROM scm.supplier_freeze_records
        WHERE deleted_at IS NULL AND status = 'frozen'
        "#
    ))
    .fetch_all(&mut *txn)
    .await?;
    let mut map = HashMap::new();
    for r in rows {
        let id: String = r.try_get("supplier_id").unwrap_or_default();
        let level: String = r
            .try_get("level")
            .unwrap_or_else(|_| "suspended".to_string());
        map.insert(id, level);
    }
    Ok(map)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    request_body = ShortlistRequest,
    path = "/suppliers/{id}/switch-candidates/{target}/shortlist",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
pub async fn shortlist(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, target)): Path<(String, String)>,
    body: Option<axum::Json<ShortlistRequest>>,
) -> ApiResponse<ShortlistResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:write") {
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
    let target_uuid = match Uuid::parse_str(&target) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("候选供应商 id 非法".into()))
        }
    };
    if supplier_uuid == target_uuid {
        return ApiResponse::from(TopemsError::ValidationFailed("候选不能是原供应商".into()));
    }
    let req = body.map(|b| b.0).unwrap_or_default();

    let source = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };
    let target_row = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(target_uuid)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("候选供应商不存在".into()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load target failed", e)),
    };
    let target_status: Option<String> = target_row.try_get("status").ok();
    let target_name: Option<String> = target_row.try_get("name").ok();
    let frozen_map = match load_frozen_map(txn).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "加载供应商冻结状态失败，拒绝锁定候选");
            return ApiResponse::from(TopemsError::internal("加载供应商冻结状态失败", e));
        }
    };
    let level = frozen_map.get(&target_uuid.to_string()).cloned();
    if !eligible(target_status.as_deref(), level.as_deref()) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "候选供应商当前不可用（已停用或处于拦单冻结），换一家".into(),
        ));
    }

    let existing: Option<String> = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id FROM scm.supplier_switch_shortlists
        WHERE supplier_id = $1::uuid AND target_supplier_id = $2::uuid AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(supplier_uuid)
    .bind(target_uuid)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v.and_then(|r| r.try_get::<String, _>("id").ok()),
        Err(e) => return ApiResponse::from(TopemsError::internal("check shortlist", e)),
    };
    if existing.is_some() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "这个候选已经锁定过，不用重复锁".into(),
        ));
    }

    let id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_switch_shortlists
            (id, tenant_id, supplier_id, supplier_name, target_supplier_id, target_supplier_name,
             shared_materials, coverage_pct, score, note, owner, status, created_by,
             created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8, $9, $10, $11, 'shortlisted',
                $12, now(), now())
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(supplier_uuid)
    .bind(source.try_get::<Option<String>, _>("name").ok().flatten())
    .bind(target_uuid)
    .bind(&target_name)
    .bind(clamp_i32(req.shared_materials.unwrap_or(0)))
    .bind(req.coverage_pct.unwrap_or(0.0))
    .bind(req.score.unwrap_or(0.0))
    .bind(req.note.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(created_by)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert shortlist", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ShortlistResult {
            shortlist: Shortlist {
                id: id.to_string(),
                target_supplier_id: target_uuid.to_string(),
                target_supplier_name: target_name,
                shared_materials: req.shared_materials.unwrap_or(0),
                coverage_pct: req.coverage_pct.unwrap_or(0.0),
                score: req.score.unwrap_or(0.0),
                note: req.note,
                owner: req.owner,
                status: "shortlisted".to_string(),
                created_at: Some(chrono::Utc::now().format("%Y-%m-%d %H:%M").to_string()),
            },
        },
        "候选已锁定",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_clamps() {
        assert_eq!(coverage_ratio(0, 0), 0.0);
        assert_eq!(coverage_ratio(3, 3), 1.0);
        assert_eq!(coverage_ratio(1, 2), 0.5);
        assert_eq!(coverage_ratio(5, 2), 1.0);
    }

    #[test]
    fn price_edge_direction() {
        assert_eq!(price_edge_pct(10.0, 9.0), 10.0);
        assert_eq!(price_edge_pct(10.0, 12.0), -20.0);
        assert_eq!(price_edge_pct(0.0, 9.0), 0.0);
    }

    #[test]
    fn lead_edge_direction() {
        assert_eq!(lead_edge_pct(10.0, 5.0), 50.0);
        assert_eq!(lead_edge_pct(10.0, 20.0), -100.0);
        assert_eq!(lead_edge_pct(0.0, 5.0), 0.0);
    }

    #[test]
    fn score_rewards_coverage_and_price() {
        let full_cheap = score_of(1.0, 50.0, 50.0);
        let partial_expensive = score_of(0.5, -50.0, -50.0);
        assert!(full_cheap > partial_expensive);
        assert_eq!(full_cheap, 100.0);
        assert_eq!(partial_expensive, 30.0);
    }

    #[test]
    fn blocked_candidate_is_penalised() {
        assert_eq!(block_penalty(0), 0.0);
        assert_eq!(block_penalty(2), 3.0);
        assert_eq!(block_penalty(5), 8.0);
        assert_eq!(block_penalty(9), 15.0);
        // 同样覆盖与价差，自己被拦过的候选分更低
        let clean = score_of(1.0, 0.0, 0.0) - block_penalty(0);
        let dirty = score_of(1.0, 0.0, 0.0) - block_penalty(4);
        assert!(dirty < clean);
    }

    #[test]
    fn money_reads_with_thousands() {
        assert_eq!(money_cn(29080.0), "29,080.00");
        assert_eq!(money_cn(999.5), "999.50");
        assert_eq!(money_cn(1234567.0), "1,234,567.00");
        assert_eq!(money_cn(0.0), "0.00");
    }

    #[test]
    fn pressure_follows_blocked_and_inflight() {
        assert_eq!(switch_pressure(0, 0.0), "none");
        assert_eq!(switch_pressure(1, 0.0), "watch");
        assert_eq!(switch_pressure(0, 500.0), "watch");
        assert_eq!(switch_pressure(3, 0.0), "high");
        assert_eq!(switch_pressure(0, 12000.0), "high");
    }

    #[test]
    fn demand_hint_mentions_numbers() {
        let high = demand_hint(5, 29080.0, 2, 4200.0);
        assert!(high.contains("5 次"));
        assert!(high.contains("29,080.00"));
        assert!(high.contains("2 单在途"));
        let none = demand_hint(0, 0.0, 0, 0.0);
        assert!(none.contains("不着急"));
        // 没人下单、只剩在途：别写成"0 次被拦"，读起来像报错
        let only_inflight = demand_hint(0, 0.0, 2, 7590.0);
        assert!(only_inflight.contains("没人给这家下单"));
        assert!(!only_inflight.contains("0 次"));
    }

    #[test]
    fn eligibility_rules() {
        assert!(eligible(Some("active"), None));
        assert!(eligible(Some("active"), Some("caution")));
        assert!(!eligible(Some("active"), Some("suspended")));
        assert!(!eligible(Some("active"), Some("blacklist")));
        assert!(!eligible(Some("inactive"), None));
        assert!(!eligible(None, None));
    }
}
