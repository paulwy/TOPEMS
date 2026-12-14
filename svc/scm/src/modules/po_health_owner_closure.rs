//! 整改闭环率按责任人聚合（T175）。
//!
//! T171–T174 把整改从「发现问题」推到「复核闭环」，但闭环率只有一个总数：
//! 采购主管看板上写着「闭环率 5.6%」，却不知道该催谁——20 张问题单里有 10 张压根没指派责任人，
//! 剩下的挂在三四个人名下，谁拖得最久看不出来。
//!
//! 本模块按责任人口径重新切一遍：每人应闭环几张、已闭环几张、逾期未闭环几张、
//! 平均几天关掉一张，未指派的单单独成一桶。
//!
//! 口径：
//! - 问题单来自 `po_health_check::collect` 的在途体检结果，与整改跟踪同源，不另算一套；
//! - 处置记录按 `po_no` 关联，没有记录的按「待处置、无责任人」计；
//! - 逾期 = 有承诺日期、已过日期、且状态不是已闭环；
//! - 平均关闭天数只统计已闭环的单（updated_at - created_at），未闭环不参与平均，避免把「拖着的」算进去把均值稀释。

use axum::{extract::Extension, extract::State, routing::get, Router};
use serde::Serialize;
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::po_health_check::collect;
use super::ApiState;
use crate::shared::cast::{count_i64, ratio_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 没有责任人的单归到这个桶，前端不允许改名，避免出现「其他人」这种模棱两可的桶。
pub const UNASSIGNED: &str = "unassigned";

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-actions/owners", get(owners))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerRow {
    /// 责任人姓名；没有责任人时为 None（不再拿哨兵字符串当名字）。
    pub owner: Option<String>,
    /// 聚合键：有责任人时为姓名，没有则为 unassigned。前端按这个分组/做 key。
    pub owner_key: String,
    /// 应闭环：名下在途问题单数。
    pub total: i64,
    pub closed: i64,
    pub notified: i64,
    pub open: i64,
    pub overdue: i64,
    /// 高危且未闭环的张数。
    pub high_unclosed: i64,
    /// 闭环率（0~100）。
    pub closure_rate: f64,
    /// 已闭环单的平均关闭天数；没有已闭环单时为 None。
    pub avg_close_days: Option<f64>,
    pub po_nos: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerBoard {
    pub rows: Vec<OwnerRow>,
    pub owners: i64,
    pub total: i64,
    pub closed: i64,
    pub overdue: i64,
    pub unassigned: i64,
    pub closure_rate: f64,
    pub hint: String,
}

/// 责任人归一化：空串、纯空格、以及历史上写进业务表的字面量 `unassigned`
/// 都视为「没有责任人」，返回 `None`；有名字的返回去空格后的名字。
#[must_use]
pub fn owner_name_of(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case(UNASSIGNED))
        .map(str::to_string)
}

/// 桶键归一化：有责任人用名字，没有归到「未指派」。
#[must_use]
pub fn owner_of(raw: Option<&str>) -> String {
    owner_name_of(raw).unwrap_or_else(|| UNASSIGNED.to_string())
}

/// 一轮聚合的中间态，避免在闭包里反复构造。
#[derive(Default)]
struct Bucket {
    total: i64,
    closed: i64,
    notified: i64,
    open: i64,
    overdue: i64,
    high_unclosed: i64,
    close_days_sum: f64,
    close_days_n: i64,
    po_nos: Vec<String>,
    overdue_pos: Vec<String>,
}

impl Bucket {
    fn add(
        &mut self,
        po_no: &str,
        status: &str,
        overdue: bool,
        high: bool,
        close_days: Option<f64>,
    ) {
        self.total += 1;
        match status {
            "closed" => self.closed += 1,
            "notified" => self.notified += 1,
            _ => self.open += 1,
        }
        if overdue {
            self.overdue += 1;
            self.overdue_pos.push(po_no.to_string());
        }
        if high && status != "closed" {
            self.high_unclosed += 1;
        }
        if status == "closed" {
            if let Some(d) = close_days {
                self.close_days_sum += d;
                self.close_days_n += 1;
            }
        }
        self.po_nos.push(po_no.to_string());
    }

    fn rate(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            ratio_i64(self.closed) / ratio_i64(self.total) * 100.0
        }
    }

    fn avg_days(&self) -> Option<f64> {
        if self.close_days_n == 0 {
            None
        } else {
            Some((self.close_days_sum / ratio_i64(self.close_days_n) * 10.0).round() / 10.0)
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/owners",
    operation_id = "scm_purchase_orders_health_actions_owners",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn owners(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OwnerBoard> {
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
            tracing::error!("按责任人聚合时查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               status,
               owner_name,
               (due_date IS NOT NULL AND due_date < CURRENT_DATE) AS overdue_flag,
               (EXTRACT(EPOCH FROM (updated_at - created_at)) / 86400)::float8 AS close_days
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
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
            tracing::error!("按责任人聚合时查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检处置记录失败", e));
        }
    };

    let mut by_po: HashMap<String, (String, String, bool, Option<f64>)> = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_else(|_| "open".to_string());
        let owner = owner_of(
            r.try_get::<Option<String>, _>("owner_name")
                .unwrap_or(None)
                .as_deref(),
        );
        // 「逾期」必须是未闭环：已闭环的单过了承诺日也没意义，否则会把关掉的人算成拖期。
        let overdue_flag: bool = r.try_get("overdue_flag").unwrap_or(false);
        let overdue = overdue_flag && status != "closed";
        let close_days: Option<f64> = r.try_get("close_days").ok();
        by_po.insert(po_no, (status, owner, overdue, close_days));
    }

    let mut buckets: HashMap<String, Bucket> = HashMap::new();
    for h in &health.rows {
        let (status, owner, overdue, close_days) = by_po
            .get(&h.po_no)
            .cloned()
            .unwrap_or_else(|| ("open".to_string(), UNASSIGNED.to_string(), false, None));
        buckets.entry(owner).or_default().add(
            &h.po_no,
            &status,
            overdue,
            h.risk == "high",
            close_days,
        );
    }

    let mut rows: Vec<OwnerRow> = buckets
        .into_iter()
        .map(|(owner_key, b)| {
            let unclosed = b.total - b.closed;
            let hint = if unclosed == 0 {
                format!("{} 张问题单全部闭环", b.total)
            } else if b.overdue > 0 {
                format!(
                    "{unclosed} 张未闭环，其中 {} 张已逾期（{}）",
                    b.overdue,
                    b.overdue_pos.join("、")
                )
            } else {
                format!("{unclosed} 张未闭环，暂无逾期")
            };
            let owner = if owner_key == UNASSIGNED {
                None
            } else {
                Some(owner_key.clone())
            };
            OwnerRow {
                owner,
                owner_key,
                total: b.total,
                closed: b.closed,
                notified: b.notified,
                open: b.open,
                overdue: b.overdue,
                high_unclosed: b.high_unclosed,
                closure_rate: b.rate(),
                avg_close_days: b.avg_days(),
                po_nos: b.po_nos,
                hint,
            }
        })
        .collect();

    // 未闭环多的排前面，其次逾期多、高危多，最后按应闭环总数。
    rows.sort_by(|a, b| {
        let ua = a.total - a.closed;
        let ub = b.total - b.closed;
        ub.cmp(&ua)
            .then(b.overdue.cmp(&a.overdue))
            .then(b.high_unclosed.cmp(&a.high_unclosed))
            .then(b.total.cmp(&a.total))
            .then(a.owner_key.cmp(&b.owner_key))
    });

    let owners = count_i64(rows.len());
    let total: i64 = rows.iter().map(|r| r.total).sum();
    let closed: i64 = rows.iter().map(|r| r.closed).sum();
    let overdue: i64 = rows.iter().map(|r| r.overdue).sum();
    let unassigned: i64 = rows
        .iter()
        .find(|r| r.owner_key == UNASSIGNED)
        .map(|r| r.total - r.closed)
        .unwrap_or(0);
    let closure_rate = if total == 0 {
        0.0
    } else {
        ratio_i64(closed) / ratio_i64(total) * 100.0
    };

    let hint = format!(
        "{owners} 位责任人：应闭环 {total} 张、已闭环 {closed} 张（闭环率 {closure_rate:.1}%）、逾期未闭环 {overdue} 张{}",
        if unassigned > 0 {
            format!("，另有 {unassigned} 张未指派责任人")
        } else {
            String::new()
        }
    );

    ApiResponse::success(
        OwnerBoard {
            rows,
            owners,
            total,
            closed,
            overdue,
            unassigned,
            closure_rate,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_of_falls_back_to_unassigned() {
        assert_eq!(owner_of(None), UNASSIGNED);
        assert_eq!(owner_of(Some("   ")), UNASSIGNED);
        assert_eq!(owner_of(Some(" 王强 ")), "王强");
        assert_eq!(owner_of(Some("unassigned")), UNASSIGNED);
    }

    #[test]
    fn owner_name_of_treats_literal_unassigned_as_missing() {
        assert_eq!(owner_name_of(None), None);
        assert_eq!(owner_name_of(Some("   ")), None);
        assert_eq!(owner_name_of(Some("unassigned")), None);
        assert_eq!(owner_name_of(Some("Unassigned")), None);
        assert_eq!(owner_name_of(Some(" 王强 ")), Some("王强".to_string()));
    }

    #[test]
    fn bucket_counts_and_rates() {
        let mut b = Bucket::default();
        b.add("PO-1", "closed", false, true, Some(2.0));
        b.add("PO-2", "notified", true, true, None);
        b.add("PO-3", "open", false, false, None);
        assert_eq!((b.total, b.closed, b.notified, b.open), (3, 1, 1, 1));
        assert_eq!(b.overdue, 1);
        // 已闭环的高危单不计入「高危未闭环」
        assert_eq!(b.high_unclosed, 1);
        assert!((b.rate() - 33.333).abs() < 0.01);
        assert_eq!(b.avg_days(), Some(2.0));
    }

    #[test]
    fn avg_days_needs_a_closed_order() {
        let mut b = Bucket::default();
        b.add("PO-1", "open", false, false, None);
        assert_eq!(b.avg_days(), None);
    }
}
