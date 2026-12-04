//! 整改逾期预警分级（T176）。
//!
//! T171 起「逾期未闭环」只是一个布尔值：逾期 1 天和逾期 20 天在表里长得一模一样，
//! 采购主管按单号顺序看下去，最该先处理的反而排在后面。
//!
//! 本模块按逾期天数分档，并给每张单算出「失控红线日」（承诺日 + 14 天）：
//!
//! | 档位 | 条件 | 含义 |
//! |------|------|------|
//! | 红 | 逾期 ≥ 8 天 | 已接近红线，需主管直接介入 |
//! | 黄 | 逾期 1–7 天 | 首次预警，责任人自处理 |
//! | 蓝 | 未逾期但剩余 ≤ 3 天 | 临期盯办 |
//! | 正常 | 剩余 > 3 天 | 暂不需要动作 |
//! | 无承诺 | 没有承诺日期 | 先补承诺日 |
//!
//! 口径：
//! - 只研判未闭环（待处置 / 已通知）的单，已闭环不进预警；
//! - 问题单仍取自 `po_health_check::collect` 的在途体检结果，与整改跟踪同源；
//! - 红线日 = 承诺日 + 14 天，距红线的天数可以为负（已越线），用于排优先级而不是精确预测。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::po_health_check::{collect, flag_label};
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 逾期满这个天数算「红」，同时是失控红线的宽限天数。
pub const RED_AFTER_DAYS: i64 = 8;
/// 失控红线：承诺日之后这么多天仍未闭环，视为失控。
pub const REDLINE_GRACE_DAYS: i64 = 14;
/// 未逾期但剩余天数不大于这个值，算「临期」。
pub const WATCH_WITHIN_DAYS: i64 = 3;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/health-actions/escalation",
        get(escalation),
    )
}

/// 分档：只认天数和是否有承诺日，纯函数便于单测与前端对齐。
#[must_use]
pub fn tier_of(days_past: Option<i64>) -> &'static str {
    match days_past {
        None => "none",
        Some(d) if d >= RED_AFTER_DAYS => "red",
        Some(d) if d >= 1 => "yellow",
        Some(d) if d >= -WATCH_WITHIN_DAYS => "blue",
        Some(_) => "normal",
    }
}

#[must_use]
pub fn tier_label(tier: &str) -> &'static str {
    match tier {
        "red" => "红色预警",
        "yellow" => "黄色预警",
        "blue" => "临期盯办",
        "none" => "无承诺日",
        _ => "正常",
    }
}

/// 红线日与「距红线天数」：没有承诺日的单两者都为空。
#[must_use]
pub fn redline(days_past: Option<i64>) -> (Option<i64>, Option<i64>) {
    match days_past {
        None => (None, None),
        Some(d) => {
            let to_redline = REDLINE_GRACE_DAYS - d;
            (Some(REDLINE_GRACE_DAYS), Some(to_redline))
        }
    }
}

/// 一句话动作建议，前端直接展示，避免各人自己解读档位。
#[must_use]
pub fn advice_of(tier: &str) -> String {
    match tier {
        "red" => "已越过预警区，请主管直接对接责任人并给出关闭方案".to_string(),
        "yellow" => "发首次预警，要求责任人当天更新进展".to_string(),
        "blue" => "临期盯办，提前确认能否按承诺日关闭".to_string(),
        "none" => "先补承诺关闭日期，否则无法预警".to_string(),
        _ => "暂不需要动作".to_string(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationRow {
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub risk_score: i64,
    pub risk: String,
    pub owner_name: Option<String>,
    pub status: String,
    pub status_label: String,
    pub due_date: Option<String>,
    /// 逾期天数：正数为已逾期，负数为还剩几天，无承诺日为 None。
    pub days_past: Option<i64>,
    pub tier: String,
    pub tier_label: String,
    pub flag_labels: Vec<String>,
    /// 红线日 = 承诺日 + 14 天（YYYY-MM-DD）。
    pub redline_date: Option<String>,
    /// 距红线天数：负数为已越线。
    pub days_to_redline: Option<i64>,
    pub advice: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationBoard {
    pub rows: Vec<EscalationRow>,
    pub total: i64,
    pub red: i64,
    pub yellow: i64,
    pub blue: i64,
    pub none: i64,
    /// 只看预警档（红/黄/蓝）时为 true。
    pub alerted_only: bool,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct EscalationQuery {
    /// 只看需要动作的档位（红/黄/蓝），默认 true。
    pub alerted_only: Option<bool>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/escalation",
    operation_id = "scm_purchase_orders_health_actions_escalation",
    params(("alertedOnly" = Option<bool>, Query, description = "只看红/黄/蓝库存")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn escalation(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<EscalationQuery>,
) -> ApiResponse<EscalationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let alerted_only = q.alerted_only.unwrap_or(true);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("逾期预警查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               status,
               owner_name,
               to_char(due_date, 'YYYY-MM-DD') AS due_date,
               to_char(due_date + 14, 'YYYY-MM-DD') AS redline_date,
               ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - due_date)::bigint AS days_past
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status <> 'closed'
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let action_rows = match action_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("逾期预警查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检处置记录失败", e));
        }
    };

    let mut by_po: HashMap<
        String,
        (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
        ),
    > = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_else(|_| "open".to_string());
        let owner: Option<String> = r.try_get("owner_name").ok();
        let due: Option<String> = r.try_get("due_date").ok();
        let redline_date: Option<String> = r.try_get("redline_date").ok();
        let days_past: Option<i64> = r.try_get("days_past").ok();
        by_po.insert(po_no, (status, owner, due, redline_date, days_past));
    }

    let mut rows: Vec<EscalationRow> = Vec::new();
    for h in &health.rows {
        let (status, owner, due, redline_date, days_past) = by_po
            .get(&h.po_no)
            .cloned()
            .unwrap_or_else(|| ("open".to_string(), None, None, None, None));
        let tier = tier_of(days_past);
        let (_, days_to_redline) = redline(days_past);

        rows.push(EscalationRow {
            po_no: h.po_no.clone(),
            supplier_name: h.supplier_name.clone(),
            total_amount: h.total_amount,
            risk_score: h.score,
            risk: h.risk.clone(),
            owner_name: owner.filter(|v| !v.trim().is_empty()),
            status_label: status_label(&status).to_string(),
            status,
            due_date: due,
            days_past,
            tier_label: tier_label(tier).to_string(),
            tier: tier.to_string(),
            flag_labels: h.flags.iter().map(|c| flag_label(c).to_string()).collect(),
            redline_date,
            days_to_redline,
            advice: advice_of(tier),
        });
    }

    // 档位优先，其次逾期天数多、风险分高：先处理最危险、最拖久的。
    let rank = |t: &str| match t {
        "red" => 0,
        "yellow" => 1,
        "blue" => 2,
        "none" => 3,
        _ => 4,
    };
    rows.sort_by(|a, b| {
        rank(&a.tier)
            .cmp(&rank(&b.tier))
            .then(
                b.days_past
                    .unwrap_or(i64::MIN)
                    .cmp(&a.days_past.unwrap_or(i64::MIN)),
            )
            .then(b.risk_score.cmp(&a.risk_score))
            .then(a.po_no.cmp(&b.po_no))
    });

    let red = count_i64(rows.iter().filter(|r| r.tier == "red").count());
    let yellow = count_i64(rows.iter().filter(|r| r.tier == "yellow").count());
    let blue = count_i64(rows.iter().filter(|r| r.tier == "blue").count());
    let none = count_i64(rows.iter().filter(|r| r.tier == "none").count());
    let normal = count_i64(rows.iter().filter(|r| r.tier == "normal").count());

    if alerted_only {
        rows.retain(|r| matches!(r.tier.as_str(), "red" | "yellow" | "blue"));
    }
    let total = count_i64(rows.len());

    let hint = format!(
        "红色预警 {red}、黄色预警 {yellow}、临期 {blue}、无承诺日 {none}、正常 {normal}{}",
        if alerted_only {
            format!("；当前列出 {total} 张需动作的单")
        } else {
            format!("；当前列出全部 {total} 张未闭环单")
        }
    );

    ApiResponse::success(
        EscalationBoard {
            rows,
            total,
            red,
            yellow,
            blue,
            none,
            alerted_only,
            hint,
        },
        "ok",
    )
}

fn status_label(status: &str) -> &'static str {
    match status {
        "notified" => "已通知",
        "closed" => "已闭环",
        _ => "待处置",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_overdue_days() {
        assert_eq!(tier_of(None), "none");
        assert_eq!(tier_of(Some(20)), "red");
        assert_eq!(tier_of(Some(RED_AFTER_DAYS)), "red");
        assert_eq!(tier_of(Some(7)), "yellow");
        assert_eq!(tier_of(Some(1)), "yellow");
        assert_eq!(tier_of(Some(0)), "blue");
        assert_eq!(tier_of(Some(-WATCH_WITHIN_DAYS)), "blue");
        assert_eq!(tier_of(Some(-4)), "normal");
    }

    #[test]
    fn redline_is_grace_days_after_due() {
        assert_eq!(redline(None), (None, None));
        // 逾期 3 天：距红线还有 11 天
        assert_eq!(redline(Some(3)), (Some(REDLINE_GRACE_DAYS), Some(11)));
        // 逾期 20 天：已越线 6 天（负值即越线）
        assert_eq!(redline(Some(20)), (Some(REDLINE_GRACE_DAYS), Some(-6)));
    }

    #[test]
    fn advice_matches_tier() {
        assert!(advice_of("red").contains("主管"));
        assert!(advice_of("none").contains("承诺关闭日期"));
        assert_eq!(advice_of("normal"), "暂不需要动作");
    }
}
