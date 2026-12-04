//! 闭环复核（T173）。
//!
//! T171 的「已闭环」只是一个状态标记：点一下就闭环，没人复核整改到底做没做。
//! 「未挂合同」的单标了闭环，合同可能压根没补——闭环率于是变成自说自话。
//!
//! 本模块拿**当前体检结果**反查已闭环的单，给出三种结论：
//! - `pass`：当前体检已无此单，问题确实消除；
//! - `suspect`：同类命中项仍在（与登记时快照有交集），疑似未整改 → 复核时打回「待处置」；
//! - `changed`：命中项变了但不再重叠，情况变了，需要人工看一眼。
//!
//! 口径：
//! - 判定只认命中项交集，不看处置备注——备注可以写得很漂亮，问题没消失就是没消失；
//! - 每次复核都留痕（`scm.po_health_closure_audits`），被打回的单重新进整改跟踪；
//! - `verdict_of` 是纯函数，看板与执行复核共用同一套判定，避免两边结论不一致。

use axum::{
    extract::{Extension, State},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::po_health_check::{collect, flag_label};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/health-actions/closure-audit",
        get(board).post(run),
    )
}

/// 快照里命中项以 `|` 分隔，空串视为无。
#[must_use]
pub fn split_flags(raw: &str) -> Vec<String> {
    raw.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// 复核结论：当前已无此单 → pass；同类问题仍在 → suspect；命中项变了 → changed。
#[must_use]
pub fn verdict_of(now: Option<&[String]>, before: &[String]) -> &'static str {
    let Some(now) = now else {
        return "pass";
    };
    if now.iter().any(|f| before.contains(f)) {
        "suspect"
    } else {
        "changed"
    }
}

#[must_use]
pub fn verdict_label(verdict: &str) -> &'static str {
    match verdict {
        "pass" => "复核通过",
        "suspect" => "疑似未整改",
        "changed" => "命中项变化",
        _ => "未复核",
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditRow {
    pub po_no: String,
    pub supplier_name: Option<String>,
    /// 订单金额：已结案的单不在体检结果里，取不到金额时给 None（前端显示 '-'）。
    pub total_amount: Option<f64>,
    pub risk_score: i64,
    pub closed_at: Option<String>,
    pub flags_before: Vec<String>,
    pub flag_labels_before: Vec<String>,
    pub flags_now: Vec<String>,
    pub flag_labels_now: Vec<String>,
    pub verdict: String,
    pub verdict_label: String,
    pub last_audited_at: Option<String>,
    pub last_verdict: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBoard {
    pub rows: Vec<AuditRow>,
    pub total: i64,
    pub pass: i64,
    pub suspect: i64,
    pub changed: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/closure-audit",
    operation_id = "scm_purchase_orders_health_closure_audit",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AuditBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("复核时查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               supplier_name,
               risk_score,
               flags,
               to_char(updated_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS closed_at
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'closed'
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let audit_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               verdict,
               to_char(MAX(created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS last_at
        FROM scm.po_health_closure_audits
        WHERE tenant_id = $1::uuid
        GROUP BY po_no, verdict
        LIMIT 4000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (action_rows, audit_rows) = match (action_rows, audit_rows) {
        (Ok(a), Ok(u)) => (a, u),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("复核看板查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("复核看板查询失败", e));
        }
    };

    let mut now_flags: HashMap<&str, &super::po_health_check::HealthRow> = HashMap::new();
    for h in &health.rows {
        now_flags.insert(h.po_no.as_str(), h);
    }

    // 同一单可能复核过多次，取最近一条（按时间字符串取最大即可，格式有序）。
    let mut last_audit: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for r in &audit_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let verdict: String = r.try_get("verdict").unwrap_or_default();
        let last_at: Option<String> = r.try_get("last_at").ok();
        let entry = last_audit.entry(po_no).or_insert((None, None));
        if entry
            .0
            .as_deref()
            .map(|s| s < last_at.as_deref().unwrap_or(""))
            .unwrap_or(true)
        {
            *entry = (last_at, Some(verdict));
        }
    }

    let mut rows: Vec<AuditRow> = Vec::new();
    let (mut pass, mut suspect, mut changed) = (0_i64, 0_i64, 0_i64);

    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let before = split_flags(&r.try_get::<String, _>("flags").unwrap_or_default());
        let labels_before: Vec<String> = before.iter().map(|c| flag_label(c).to_string()).collect();
        let now = now_flags.get(po_no.as_str());
        let verdict = verdict_of(now.map(|n| n.flags.as_slice()), &before);
        match verdict {
            "pass" => pass += 1,
            "suspect" => suspect += 1,
            _ => changed += 1,
        }

        let now_flags_vec: Vec<String> = now.map(|n| n.flags.clone()).unwrap_or_default();
        let now_labels: Vec<String> = now.map(|n| n.flag_labels.clone()).unwrap_or_default();
        let (last_at, last_verdict) = last_audit.get(&po_no).cloned().unwrap_or((None, None));

        let hint = match verdict {
            "pass" => "当前体检已无此单，问题已消除".to_string(),
            "suspect" => format!(
                "仍有同类问题：{}，建议打回重新处置",
                overlap_labels(&before, &now_flags_vec, &now_labels)
            ),
            _ => format!(
                "命中项已变为：{}，需人工确认是否算整改完成",
                now_labels.join("、")
            ),
        };

        rows.push(AuditRow {
            po_no: po_no.clone(),
            supplier_name: now
                .and_then(|n| n.supplier_name.clone())
                .or_else(|| r.try_get("supplier_name").ok()),
            total_amount: now.map(|n| n.total_amount),
            risk_score: now
                .map(|n| n.score)
                .unwrap_or_else(|| r.try_get("risk_score").unwrap_or(0)),
            closed_at: r.try_get("closed_at").ok(),
            flags_before: before,
            flag_labels_before: labels_before,
            flags_now: now_flags_vec,
            flag_labels_now: now_labels,
            verdict: verdict.to_string(),
            verdict_label: verdict_label(verdict).to_string(),
            last_audited_at: last_at,
            last_verdict,
            hint,
        });
    }

    // 疑似未整改排最前，其次命中项变化。
    rows.sort_by(|a, b| {
        let rank = |r: &AuditRow| match r.verdict.as_str() {
            "suspect" => 0,
            "changed" => 1,
            _ => 2,
        };
        rank(a).cmp(&rank(b)).then(b.risk_score.cmp(&a.risk_score))
    });

    let total = rows.len() as i64;
    let hint =
        format!("{total} 张已闭环：复核通过 {pass}、疑似未整改 {suspect}、命中项变化 {changed}");

    ApiResponse::success(
        AuditBoard {
            rows,
            total,
            pass,
            suspect,
            changed,
            hint,
        },
        "ok",
    )
}

/// 交集项的标签，用于提示「仍在的是哪几项」。
fn overlap_labels(before: &[String], now_codes: &[String], now_labels: &[String]) -> String {
    let mut hit: Vec<String> = Vec::new();
    for code in before {
        if !now_codes.contains(code) {
            continue;
        }
        let label = now_codes
            .iter()
            .position(|x| x == code)
            .and_then(|i| now_labels.get(i).cloned())
            .unwrap_or_else(|| flag_label(code).to_string());
        if !hit.contains(&label) {
            hit.push(label);
        }
    }
    hit.join("、")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRequest {
    /// 不传则复核全部已闭环的单。
    pub po_nos: Option<Vec<String>>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub batch_no: String,
    pub audited: i64,
    pub pass: i64,
    pub suspect: i64,
    pub changed: i64,
    pub reopened: Vec<String>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-actions/closure-audit",
    operation_id = "scm_purchase_orders_health_closure_audit_run",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn run(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RunRequest>,
) -> ApiResponse<RunResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let note = req
        .note
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let changed_by = Uuid::parse_str(&claims.sub).ok();
    let batch_no = Uuid::new_v4();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("复核时查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };
    let mut now_flags: HashMap<String, Vec<String>> = HashMap::new();
    for h in &health.rows {
        now_flags.insert(h.po_no.clone(), h.flags.clone());
    }

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no, flags
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'closed'
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let action_rows = match action_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("复核查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("复核查询处置记录失败", e));
        }
    };

    let targets: Vec<String> = match req.po_nos.as_ref().filter(|v| !v.is_empty()) {
        Some(v) => v
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .collect(),
        None => action_rows
            .iter()
            .map(|r| r.try_get::<String, _>("po_no").unwrap_or_default())
            .filter(|s| !s.is_empty())
            .collect(),
    };

    let mut before_map: HashMap<String, Vec<String>> = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        before_map.insert(
            po_no,
            split_flags(&r.try_get::<String, _>("flags").unwrap_or_default()),
        );
    }

    let mut audited = 0_i64;
    let (mut pass, mut suspect, mut changed) = (0_i64, 0_i64, 0_i64);
    let mut reopened: Vec<String> = Vec::new();

    for po_no in &targets {
        let Some(before) = before_map.get(po_no) else {
            continue;
        };
        let now = now_flags.get(po_no);
        let verdict = verdict_of(now.map(|v| v.as_slice()), before);

        let insert = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_closure_audits
                (tenant_id, po_no, verdict, flags_before, flags_now, note, created_by)
            VALUES ($1::uuid, $2, $3, $4, $5, $6, $7::uuid)
            "#
        ))
        .bind(tenant)
        .bind(po_no)
        .bind(verdict)
        .bind(before.join("|"))
        .bind(now.map(|v| v.join("|")).unwrap_or_default())
        .bind(&note)
        .bind(changed_by.map(|u| u.to_string()))
        .execute(&mut **txn)
        .await;

        if let Err(e) = insert {
            tracing::error!("写复核记录失败({}): {}", po_no, e);
            continue;
        }

        audited += 1;
        match verdict {
            "pass" => pass += 1,
            "suspect" => {
                suspect += 1;
                let upd = sqlx::query(only_own_schema_query!(
                    "scm",
                    r#"
                    UPDATE scm.po_health_actions
                       SET status = 'open',
                           updated_by = $2::uuid,
                           updated_at = now()
                     WHERE tenant_id = $1::uuid AND po_no = $3 AND deleted_at IS NULL
                       AND status = 'closed'
                    "#
                ))
                .bind(tenant)
                .bind(changed_by.map(|u| u.to_string()))
                .bind(po_no)
                .execute(&mut **txn)
                .await;
                match upd {
                    Ok(_) => reopened.push(po_no.clone()),
                    Err(e) => tracing::warn!("打回失败({}): {}", po_no, e),
                }
            }
            _ => changed += 1,
        }
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let hint = format!(
        "复核 {audited} 张：通过 {pass}、命中项变化 {changed}、打回 {suspect} 张{}",
        if reopened.is_empty() {
            String::new()
        } else {
            format!("（{}）", reopened.join("、"))
        }
    );

    ApiResponse::success(
        RunResult {
            batch_no: batch_no.to_string(),
            audited,
            pass,
            suspect,
            changed,
            reopened,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_flags_ignores_empty_segments() {
        assert_eq!(
            split_flags("no_contract||no_requisition"),
            vec!["no_contract", "no_requisition"]
        );
        assert!(split_flags("").is_empty());
    }

    #[test]
    fn verdict_needs_a_real_overlap() {
        let before = vec!["no_contract".to_string(), "no_requisition".to_string()];
        // 单已不在体检范围 → 通过
        assert_eq!(verdict_of(None, &before), "pass");
        // 同类问题还在 → 打回
        let now = vec!["no_requisition".to_string(), "over_quota".to_string()];
        assert_eq!(verdict_of(Some(&now), &before), "suspect");
        // 命中项全变了 → 人工确认
        let now = vec!["over_quota".to_string()];
        assert_eq!(verdict_of(Some(&now), &before), "changed");
        // 体检里还在但已经没有命中项
        let now: Vec<String> = Vec::new();
        assert_eq!(verdict_of(Some(&now), &before), "changed");
    }
}
