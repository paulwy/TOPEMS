//! 供应链配置策略（T62）。
//!
//! 寻源策略 / 配额模板 / 采购阈值 / 供应商分级四个设置页此前只是把 key-value
//! 写进 `scm.module_settings`，写完没有任何业务代码读它 —— 改阈值不影响订单能否
//! 直接确认，改分级分数线不影响供应商分层。配置页看着能存，实际是摆设。
//!
//! 本模块把配置变成「有校验、有影响面、有生效点」的策略：
//! - `GET  /api/scm/settings/policy`                  四组策略（缺省补默认值）+ 影响面统计
//! - `PUT  /api/scm/settings/policy/{scope}`          带校验保存（比例/阈值/分数线的相互关系）
//! - `GET  /api/scm/settings/policy/supplier-tiers`   按分级分数线给供应商分档
//!
//! 生效点：`purchase_orders/{id}/confirm` 会调用 `blocks_confirm` ——
//! 金额达到「需审批阈值」的订单不能从 pending 直接确认，必须走审批；
//! 金额低于「自动通过阈值」的订单不受影响。

use axum::{
    extract::{Extension, Path, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::modules::audit::log_audit_event;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub const SCOPE_SOURCING: &str = "sourcing_strategy";
pub const SCOPE_QUOTA: &str = "quota_template";
pub const SCOPE_THRESHOLD: &str = "purchase_threshold";
pub const SCOPE_TIER: &str = "supplier_tier";

pub const SCOPES: [&str; 4] = [SCOPE_SOURCING, SCOPE_QUOTA, SCOPE_THRESHOLD, SCOPE_TIER];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/settings/policy", get(get_policy))
        .route("/settings/policy/supplier-tiers", get(list_supplier_tiers))
        .route(
            "/settings/policy/{scope}",
            axum::routing::put(update_policy),
        )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcingPolicy {
    pub default_sourcing_method: String,
    pub auto_convert_requisition: bool,
    pub min_suppliers_for_rfq: i64,
    pub default_quote_validity_days: i64,
}

impl Default for SourcingPolicy {
    fn default() -> Self {
        Self {
            default_sourcing_method: "rfq".to_string(),
            auto_convert_requisition: false,
            min_suppliers_for_rfq: 3,
            default_quote_validity_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaPolicy {
    pub default_allocation_method: String,
    pub min_quota_percentage: f64,
    pub auto_balance_quota: bool,
}

impl Default for QuotaPolicy {
    fn default() -> Self {
        Self {
            default_allocation_method: "proportional".to_string(),
            min_quota_percentage: 10.0,
            auto_balance_quota: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThresholdPolicy {
    pub min_purchase_amount: f64,
    pub max_amount_per_order: f64,
    /// 金额 ≥ 此值的订单必须先审批，不允许 pending 直接确认。
    pub require_approval_above: f64,
    /// 金额 ≤ 此值的订单可直接确认。
    pub auto_approve_below: f64,
}

impl Default for ThresholdPolicy {
    fn default() -> Self {
        Self {
            min_purchase_amount: 100.0,
            max_amount_per_order: 1_000_000.0,
            require_approval_above: 50_000.0,
            auto_approve_below: 5_000.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierPolicy {
    pub tier_a_score_min: f64,
    pub tier_b_score_min: f64,
    pub tier_c_score_min: f64,
    pub auto_evaluate: bool,
    pub evaluation_period_days: i64,
}

impl Default for TierPolicy {
    fn default() -> Self {
        Self {
            tier_a_score_min: 90.0,
            tier_b_score_min: 75.0,
            tier_c_score_min: 60.0,
            auto_evaluate: true,
            evaluation_period_days: 90,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyImpact {
    pub orders_total: i64,
    pub orders_above_approval: i64,
    pub orders_auto_confirmable: i64,
    pub orders_above_amount: f64,
    pub orders_pending_above_approval: i64,
    pub suppliers_total: i64,
    pub evaluated_suppliers: i64,
    pub tier_a: i64,
    pub tier_b: i64,
    pub tier_c: i64,
    pub tier_d: i64,
    pub tier_unrated: i64,
    pub inquiries_total: i64,
    pub inquiries_below_min_suppliers: i64,
    pub supplier_products_total: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyBundle {
    pub sourcing: SourcingPolicy,
    pub quota: QuotaPolicy,
    pub threshold: ThresholdPolicy,
    pub tier: TierPolicy,
    pub impact: PolicyImpact,
    /// 各组是否已显式落库（false 表示当前用默认值）
    pub persisted: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePolicyRequest {
    pub values: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierTierRow {
    pub supplier_id: String,
    pub supplier_code: Option<String>,
    pub supplier_name: String,
    pub score: Option<f64>,
    pub tier: String,
    pub evaluation_date: Option<String>,
}

/// 按分数线给供应商定档：A/B/C/D（低于 C 线），无评估记录为 `unrated`。
#[must_use]
pub fn classify_tier(score: Option<f64>, policy: &TierPolicy) -> &'static str {
    match score {
        None => "unrated",
        Some(s) if s >= policy.tier_a_score_min => "A",
        Some(s) if s >= policy.tier_b_score_min => "B",
        Some(s) if s >= policy.tier_c_score_min => "C",
        Some(_) => "D",
    }
}

/// 订单确认是否被阈值拦住：返回 `Some(原因)` 表示不能直接确认。
///
/// 只拦「待审批」状态；已审批订单再确认属于正常放行，低于自动通过阈值也一样。
#[must_use]
pub fn blocks_confirm(policy: &ThresholdPolicy, amount: f64, status: &str) -> Option<String> {
    if status != "pending" {
        return None;
    }
    if amount <= policy.auto_approve_below {
        return None;
    }
    if amount >= policy.require_approval_above {
        return Some(format!(
            "订单金额 {:.2} 达到需审批阈值 {:.2}，请先审批该采购订单再确认",
            amount, policy.require_approval_above
        ));
    }
    None
}

/// 把前端传来的 camelCase 键（`requireApprovalAbove`）统一成入库的 snake_case
/// （`require_approval_above`）。
///
/// 库里只存一套键，否则校验会因为找不到键而全部落空、业务代码读到的仍是默认值。
fn to_snake_case(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    for (i, ch) in key.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[must_use]
pub fn normalize_keys(values: &HashMap<String, String>) -> HashMap<String, String> {
    values
        .iter()
        .map(|(k, v)| (to_snake_case(k), v.clone()))
        .collect()
}

/// 各组的取值校验：返回 `Err` 时整组不落库。
pub fn validate_scope(scope: &str, values: &HashMap<String, String>) -> Result<(), String> {
    let num = |key: &str| -> Option<f64> {
        values
            .get(key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let boolean = |key: &str| -> Option<bool> {
        values.get(key).and_then(|v| match v.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
    };

    match scope {
        SCOPE_SOURCING => {
            if let Some(method) = values.get("default_sourcing_method") {
                if !matches!(method.trim(), "rfq" | "tender" | "direct_purchase") {
                    return Err("默认寻源方式只能是 rfq / tender / direct_purchase".to_string());
                }
            }
            if values.contains_key("auto_convert_requisition")
                && boolean("auto_convert_requisition").is_none()
            {
                return Err("自动转换请购单只能是 true / false".to_string());
            }
            if let Some(v) = num("min_suppliers_for_rfq") {
                if !(1.0..=20.0).contains(&v) {
                    return Err("询价最少供应商数需在 1–20 之间".to_string());
                }
            }
            if let Some(v) = num("default_quote_validity_days") {
                if !(1.0..=365.0).contains(&v) {
                    return Err("报价默认有效期需在 1–365 天之间".to_string());
                }
            }
        }
        SCOPE_QUOTA => {
            if let Some(method) = values.get("default_allocation_method") {
                if !matches!(
                    method.trim(),
                    "proportional" | "fixed" | "manual" | "by_capacity"
                ) {
                    return Err(
                        "默认分配方式只能是 proportional / fixed / manual / by_capacity"
                            .to_string(),
                    );
                }
            }
            if let Some(v) = num("min_quota_percentage") {
                if !(0.0..=100.0).contains(&v) {
                    return Err("最低配额比例需在 0–100 之间".to_string());
                }
            }
            if values.contains_key("auto_balance_quota") && boolean("auto_balance_quota").is_none()
            {
                return Err("自动平衡配额只能是 true / false".to_string());
            }
        }
        SCOPE_THRESHOLD => {
            for key in [
                "min_purchase_amount",
                "max_amount_per_order",
                "require_approval_above",
                "auto_approve_below",
            ] {
                if values.contains_key(key) && num(key).is_none() {
                    return Err(format!("{} 必须是数字", key));
                }
                if let Some(v) = num(key) {
                    if v < 0.0 {
                        return Err(format!("{} 不能为负数", key));
                    }
                }
            }
            let defaults = ThresholdPolicy::default();
            let min = num("min_purchase_amount").unwrap_or(defaults.min_purchase_amount);
            let max = num("max_amount_per_order").unwrap_or(defaults.max_amount_per_order);
            let need = num("require_approval_above").unwrap_or(defaults.require_approval_above);
            let auto = num("auto_approve_below").unwrap_or(defaults.auto_approve_below);
            if auto > need {
                return Err("自动通过阈值不能高于需审批阈值".to_string());
            }
            if need > max {
                return Err("需审批阈值不能高于单笔订单最大金额".to_string());
            }
            if min > auto {
                return Err("最小采购金额不能高于自动通过阈值".to_string());
            }
            if max <= 0.0 {
                return Err("单笔订单最大金额必须大于 0".to_string());
            }
        }
        SCOPE_TIER => {
            for key in ["tier_a_score_min", "tier_b_score_min", "tier_c_score_min"] {
                if values.contains_key(key) && num(key).is_none() {
                    return Err(format!("{} 必须是数字", key));
                }
                if let Some(v) = num(key) {
                    if !(0.0..=100.0).contains(&v) {
                        return Err(format!("{} 需在 0–100 之间", key));
                    }
                }
            }
            let defaults = TierPolicy::default();
            let a = num("tier_a_score_min").unwrap_or(defaults.tier_a_score_min);
            let b = num("tier_b_score_min").unwrap_or(defaults.tier_b_score_min);
            let c = num("tier_c_score_min").unwrap_or(defaults.tier_c_score_min);
            if !(a > b && b > c) {
                return Err("分级分数线必须严格递减：A > B > C".to_string());
            }
            if let Some(v) = num("evaluation_period_days") {
                if !(1.0..=365.0).contains(&v) {
                    return Err("评估周期需在 1–365 天之间".to_string());
                }
            }
            if values.contains_key("auto_evaluate") && boolean("auto_evaluate").is_none() {
                return Err("自动评估只能是 true / false".to_string());
            }
        }
        other => return Err(format!("未知的配置分组: {}", other)),
    }
    Ok(())
}

fn get_str(values: &HashMap<String, String>, key: &str, default: &str) -> String {
    values
        .get(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn get_f64(values: &HashMap<String, String>, key: &str, default: f64) -> f64 {
    values
        .get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::as_conversions
)]
// 策略阈值是「天数 / 小时数 / 百分位」量级的整数，f64 往返无损
fn get_i64(values: &HashMap<String, String>, key: &str, default: i64) -> i64 {
    get_f64(values, key, default as f64).round() as i64
}

fn get_bool(values: &HashMap<String, String>, key: &str, default: bool) -> bool {
    values
        .get(key)
        .map(|v| v.trim() == "true")
        .unwrap_or(default)
}

async fn load_scope(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    scope: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT key, value FROM scm.module_settings
        WHERE category = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(scope)
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    let mut map: HashMap<String, String> = HashMap::new();
    for row in rows {
        let raw_key: String = row.try_get("key")?;
        let value: String = row.try_get("value")?;
        let key = to_snake_case(raw_key.trim());
        // 历史脏数据里可能同时存在 camelCase 与 snake_case 两套键，后写入的 camelCase
        // 是用户最新保存的值；按行序覆盖即可，统一收敛到 snake_case。
        map.insert(key, value);
    }
    Ok(map)
}

/// 供采购订单确认使用：读当前阈值策略（未配置时用默认值）。
pub async fn load_threshold_policy(txn: &mut sqlx::PgConnection, tenant: Uuid) -> ThresholdPolicy {
    match load_scope(txn, tenant, SCOPE_THRESHOLD).await {
        Ok(values) => {
            let d = ThresholdPolicy::default();
            ThresholdPolicy {
                min_purchase_amount: get_f64(&values, "min_purchase_amount", d.min_purchase_amount),
                max_amount_per_order: get_f64(
                    &values,
                    "max_amount_per_order",
                    d.max_amount_per_order,
                ),
                require_approval_above: get_f64(
                    &values,
                    "require_approval_above",
                    d.require_approval_above,
                ),
                auto_approve_below: get_f64(&values, "auto_approve_below", d.auto_approve_below),
            }
        }
        Err(e) => {
            tracing::warn!("读取采购阈值配置失败，使用默认值: {}", e);
            ThresholdPolicy::default()
        }
    }
}

/// 供供应商配额模块使用：读当前配额模板（未配置时用默认值）。
pub async fn load_quota_policy(txn: &mut sqlx::PgConnection, tenant: Uuid) -> QuotaPolicy {
    match load_scope(txn, tenant, SCOPE_QUOTA).await {
        Ok(values) => build_quota(&values),
        Err(e) => {
            tracing::warn!("读取配额模板失败，使用默认值: {}", e);
            QuotaPolicy::default()
        }
    }
}

/// 供供应商自动评估使用：读当前分级策略（未配置时用默认值）。
pub async fn load_tier_policy(txn: &mut sqlx::PgConnection, tenant: Uuid) -> TierPolicy {
    match load_scope(txn, tenant, SCOPE_TIER).await {
        Ok(values) => build_tier(&values),
        Err(e) => {
            tracing::warn!("读取供应商分级策略失败，使用默认值: {}", e);
            TierPolicy::default()
        }
    }
}

fn build_sourcing(values: &HashMap<String, String>) -> SourcingPolicy {
    let d = SourcingPolicy::default();
    SourcingPolicy {
        default_sourcing_method: get_str(
            values,
            "default_sourcing_method",
            &d.default_sourcing_method,
        ),
        auto_convert_requisition: get_bool(
            values,
            "auto_convert_requisition",
            d.auto_convert_requisition,
        ),
        min_suppliers_for_rfq: get_i64(values, "min_suppliers_for_rfq", d.min_suppliers_for_rfq),
        default_quote_validity_days: get_i64(
            values,
            "default_quote_validity_days",
            d.default_quote_validity_days,
        ),
    }
}

fn build_quota(values: &HashMap<String, String>) -> QuotaPolicy {
    let d = QuotaPolicy::default();
    QuotaPolicy {
        default_allocation_method: get_str(
            values,
            "default_allocation_method",
            &d.default_allocation_method,
        ),
        min_quota_percentage: get_f64(values, "min_quota_percentage", d.min_quota_percentage),
        auto_balance_quota: get_bool(values, "auto_balance_quota", d.auto_balance_quota),
    }
}

fn build_threshold(values: &HashMap<String, String>) -> ThresholdPolicy {
    let d = ThresholdPolicy::default();
    ThresholdPolicy {
        min_purchase_amount: get_f64(values, "min_purchase_amount", d.min_purchase_amount),
        max_amount_per_order: get_f64(values, "max_amount_per_order", d.max_amount_per_order),
        require_approval_above: get_f64(values, "require_approval_above", d.require_approval_above),
        auto_approve_below: get_f64(values, "auto_approve_below", d.auto_approve_below),
    }
}

fn build_tier(values: &HashMap<String, String>) -> TierPolicy {
    let d = TierPolicy::default();
    TierPolicy {
        tier_a_score_min: get_f64(values, "tier_a_score_min", d.tier_a_score_min),
        tier_b_score_min: get_f64(values, "tier_b_score_min", d.tier_b_score_min),
        tier_c_score_min: get_f64(values, "tier_c_score_min", d.tier_c_score_min),
        auto_evaluate: get_bool(values, "auto_evaluate", d.auto_evaluate),
        evaluation_period_days: get_i64(values, "evaluation_period_days", d.evaluation_period_days),
    }
}

async fn count_impact(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    threshold: &ThresholdPolicy,
    sourcing: &SourcingPolicy,
    tier: &TierPolicy,
) -> Result<PolicyImpact, sqlx::Error> {
    let order_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            count(*)::int8 AS total,
            count(*) FILTER (WHERE total_amount::float8 >= $1)::int8 AS above_approval,
            count(*) FILTER (WHERE total_amount::float8 <= $2)::int8 AS auto_confirmable,
            count(*) FILTER (WHERE total_amount::float8 >= $1 AND status = 'pending')::int8 AS pending_above,
            COALESCE(SUM(total_amount) FILTER (WHERE total_amount::float8 >= $1), 0)::float8 AS above_amount
        FROM scm.purchase_orders
        WHERE deleted_at IS NULL AND tenant_id = $3::uuid
        "#
    ))
    .bind(threshold.require_approval_above)
    .bind(threshold.auto_approve_below)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    let suppliers_total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT count(*)::int8 FROM scm.suppliers WHERE deleted_at IS NULL AND tenant_id = $1::uuid"
    ))
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    // 每家供应商取最近一次评估的分数
    let score_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (e.supplier_id) e.supplier_id::text AS supplier_id,
               COALESCE(e.total_score, e.overall_score::float8) AS score
        FROM scm.supplier_evaluations e
        WHERE e.deleted_at IS NULL AND e.tenant_id = $1::uuid
        ORDER BY e.supplier_id, e.evaluation_date DESC, e.created_at DESC
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    let mut tier_a = 0i64;
    let mut tier_b = 0i64;
    let mut tier_c = 0i64;
    let mut tier_d = 0i64;
    for row in &score_rows {
        let score: Option<f64> = row.try_get("score").ok();
        match classify_tier(score, tier) {
            "A" => tier_a += 1,
            "B" => tier_b += 1,
            "C" => tier_c += 1,
            "D" => tier_d += 1,
            _ => {}
        }
    }
    let evaluated = (tier_a + tier_b + tier_c + tier_d).min(suppliers_total);

    let inquiries_total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT count(*)::int8 FROM scm.purchase_inquiries \
         WHERE deleted_at IS NULL AND tenant_id = $1::uuid AND status IN ('active', 'completed')"
    ))
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    let inquiries_below_min: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT count(*)::int8 FROM (
            SELECT i.id
            FROM scm.purchase_inquiries i
            LEFT JOIN scm.supplier_quotes q
                   ON q.inquiry_id = i.id AND q.deleted_at IS NULL AND q.status = 'submitted'
            WHERE i.deleted_at IS NULL AND i.tenant_id = $1::uuid
              AND i.status IN ('active', 'completed')
              AND i.awarded_quote_id IS NULL
            GROUP BY i.id
            HAVING count(DISTINCT q.supplier_id) < $2
        ) t
        "#
    ))
    .bind(tenant)
    .bind(sourcing.min_suppliers_for_rfq)
    .fetch_one(&mut *txn)
    .await?;

    let supplier_products_total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT count(*)::int8 FROM scm.supplier_products WHERE deleted_at IS NULL AND tenant_id = $1::uuid"
    ))
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    Ok(PolicyImpact {
        orders_total: order_row.try_get("total").unwrap_or(0),
        orders_above_approval: order_row.try_get("above_approval").unwrap_or(0),
        orders_auto_confirmable: order_row.try_get("auto_confirmable").unwrap_or(0),
        orders_above_amount: order_row.try_get("above_amount").unwrap_or(0.0),
        orders_pending_above_approval: order_row.try_get("pending_above").unwrap_or(0),
        suppliers_total,
        evaluated_suppliers: evaluated,
        tier_a,
        tier_b,
        tier_c,
        tier_d,
        tier_unrated: (suppliers_total - evaluated).max(0),
        inquiries_total,
        inquiries_below_min_suppliers: inquiries_below_min,
        supplier_products_total,
    })
}

/// 四组策略 + 影响面。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/settings/policy",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/settings-policy"
)]
pub async fn get_policy(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PolicyBundle> {
    if let Err(e) = check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:settings:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut persisted = Vec::new();
    let mut sourcing_values = HashMap::new();
    let mut quota_values = HashMap::new();
    let mut threshold_values = HashMap::new();
    let mut tier_values = HashMap::new();

    for (scope, target) in [
        (SCOPE_SOURCING, &mut sourcing_values),
        (SCOPE_QUOTA, &mut quota_values),
        (SCOPE_THRESHOLD, &mut threshold_values),
        (SCOPE_TIER, &mut tier_values),
    ] {
        match load_scope(txn, tenant, scope).await {
            Ok(values) => {
                if !values.is_empty() {
                    persisted.push(scope.to_string());
                }
                *target = values;
            }
            Err(e) => {
                tracing::error!("读取配置分组失败 scope={}: {}", scope, e);
                return ApiResponse::server_error("读取供应链配置失败");
            }
        }
    }

    let sourcing = build_sourcing(&sourcing_values);
    let quota = build_quota(&quota_values);
    let threshold = build_threshold(&threshold_values);
    let tier = build_tier(&tier_values);

    let impact = match count_impact(txn, tenant, &threshold, &sourcing, &tier).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计配置影响面失败: {}", e);
            return ApiResponse::server_error("统计配置影响面失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        PolicyBundle {
            sourcing,
            quota,
            threshold,
            tier,
            impact,
            persisted,
        },
        "查询成功",
    )
}

/// 保存一组策略（整组校验，任一不合法整组不落库）。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase:write"])),
    path = "/settings/policy/{scope}",
    params(
        ("scope" = String, Path, description = "策略范围"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/settings-policy"
)]
pub async fn update_policy(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(scope): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePolicyRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase:write",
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
        "scm:settings:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    if !SCOPES.contains(&scope.as_str()) {
        return ApiResponse::bad_request("未知的配置分组");
    }
    if req.values.is_empty() {
        return ApiResponse::bad_request("没有需要保存的配置项");
    }
    // 前端用 camelCase，入库统一 snake_case；否则校验找不到键、业务读不到新值。
    let incoming = normalize_keys(&req.values);
    // 校验时把库里已有的值并进来，保证「只改一项」也能按整组关系判断。
    let mut merged = match load_scope(txn, tenant, &scope).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取既有配置失败: {}", e);
            return ApiResponse::server_error("读取既有配置失败");
        }
    };
    // 未落库的分组先用默认值补齐，避免只改一个字段时其它字段缺失
    let defaults: Vec<(&str, String)> = match scope.as_str() {
        SCOPE_SOURCING => {
            let d = SourcingPolicy::default();
            vec![
                ("default_sourcing_method", d.default_sourcing_method),
                (
                    "auto_convert_requisition",
                    d.auto_convert_requisition.to_string(),
                ),
                ("min_suppliers_for_rfq", d.min_suppliers_for_rfq.to_string()),
                (
                    "default_quote_validity_days",
                    d.default_quote_validity_days.to_string(),
                ),
            ]
        }
        SCOPE_QUOTA => {
            let d = QuotaPolicy::default();
            vec![
                ("default_allocation_method", d.default_allocation_method),
                ("min_quota_percentage", d.min_quota_percentage.to_string()),
                ("auto_balance_quota", d.auto_balance_quota.to_string()),
            ]
        }
        SCOPE_THRESHOLD => {
            let d = ThresholdPolicy::default();
            vec![
                ("min_purchase_amount", d.min_purchase_amount.to_string()),
                ("max_amount_per_order", d.max_amount_per_order.to_string()),
                (
                    "require_approval_above",
                    d.require_approval_above.to_string(),
                ),
                ("auto_approve_below", d.auto_approve_below.to_string()),
            ]
        }
        _ => {
            let d = TierPolicy::default();
            vec![
                ("tier_a_score_min", d.tier_a_score_min.to_string()),
                ("tier_b_score_min", d.tier_b_score_min.to_string()),
                ("tier_c_score_min", d.tier_c_score_min.to_string()),
                ("auto_evaluate", d.auto_evaluate.to_string()),
                (
                    "evaluation_period_days",
                    d.evaluation_period_days.to_string(),
                ),
            ]
        }
    };
    for (key, value) in defaults {
        merged.entry(key.to_string()).or_insert(value);
    }
    for (key, value) in &incoming {
        merged.insert(key.clone(), value.clone());
    }

    if let Err(msg) = validate_scope(&scope, &merged) {
        return ApiResponse::bad_request(&msg);
    }

    // 清掉同组的历史脏键（早期直接按 camelCase 写入的行），保证库里只有一套键。
    let keep: Vec<String> = merged.keys().cloned().collect();
    let cleanup = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        DELETE FROM scm.module_settings
        WHERE category = $1 AND tenant_id = $2::uuid AND NOT (key = ANY($3::text[]))
        "#
    ))
    .bind(&scope)
    .bind(tenant)
    .bind(&keep)
    .execute(&mut **txn)
    .await;
    if let Err(e) = cleanup {
        tracing::warn!("清理历史配置键失败: {}", e);
    }

    let now = Utc::now().naive_utc();
    for (key, value) in &incoming {
        let result = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.module_settings (category, key, value, created_at, updated_at, tenant_id)
            VALUES ($1, $2, $3, $4, $4, $5)
            ON CONFLICT (tenant_id, category, key)
            DO UPDATE SET value = EXCLUDED.value, updated_at = EXCLUDED.updated_at, deleted_at = NULL
            "#
        ))
        .bind(&scope)
        .bind(key)
        .bind(value)
        .bind(now)
        .bind(tenant)
        .execute(&mut **txn)
        .await;

        if let Err(e) = result {
            tracing::error!("保存配置失败 key={}: {}", key, e);
            return ApiResponse::server_error("保存配置失败");
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    log_audit_event(
        &state.system_pool,
        "update_policy".to_string(),
        "module_settings".to_string(),
        None,
        None,
        None,
        None,
        Some(serde_json::json!({ "scope": scope, "values": req.values })),
        None,
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    ApiResponse::success(
        serde_json::json!({
            "scope": scope,
            "saved": incoming.len(),
            "effective": merged,
        }),
        "配置已保存并生效",
    )
}

/// 采购订单确认前的阈值裁决（供 `purchase_orders/{id}/confirm` 调用）。
///
/// 只读一次订单与配置，返回拒绝原因；`None` 表示放行。
pub async fn confirm_block_reason(
    txn_cell: &RlsTxnCell,
    claims: &Claims,
    order_id: Uuid,
) -> Option<String> {
    let mut guard = txn_cell.lock().await;
    let txn = guard.as_mut()?;
    let tenant = match claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
    {
        Some(t) if !t.is_nil() => t,
        _ => return Some("缺少租户上下文，无法校验采购阈值".to_string()),
    };
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status, total_amount::float8 AS amount
        FROM scm.purchase_orders
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        // 订单不存在交给后续逻辑返回 404，不在这里误判为「超阈值」
        Ok(None) => return None,
        Err(e) => {
            tracing::error!("读取订单金额失败，无法校验采购阈值: {}", e);
            return Some("无法校验采购阈值，请稍后重试".to_string());
        }
    };

    let status: String = row.try_get("status").unwrap_or_default();
    let amount: f64 = row.try_get("amount").unwrap_or(0.0);
    let policy = load_threshold_policy(txn, tenant).await;
    // 不要 take + commit：事务还要交回给 confirm_order 继续用，take 走会让它拿不到连接。
    blocks_confirm(&policy, amount, &status)
}

/// 按当前分级分数线列出供应商档位。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/settings/policy/supplier-tiers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/settings-policy"
)]
pub async fn list_supplier_tiers(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<SupplierTierRow>> {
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
        "scm:settings:read",
        &ModulePermission::SupplierRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let tier_values = match load_scope(txn, tenant, SCOPE_TIER).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取分级配置失败: {}", e);
            return ApiResponse::server_error("读取分级配置失败");
        }
    };
    let policy = build_tier(&tier_values);

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id::text AS supplier_id, s.code, s.name,
               e.score, e.evaluation_date
        FROM scm.suppliers s
        LEFT JOIN LATERAL (
            SELECT COALESCE(ev.total_score, ev.overall_score::float8) AS score,
                   ev.evaluation_date
            FROM scm.supplier_evaluations ev
            WHERE ev.supplier_id = s.id AND ev.deleted_at IS NULL
            ORDER BY ev.evaluation_date DESC, ev.created_at DESC
            LIMIT 1
        ) e ON TRUE
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
        ORDER BY e.score DESC NULLS LAST, s.name
        LIMIT 500
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询供应商分级失败: {}", e);
            return ApiResponse::server_error("查询供应商分级失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let items: Vec<SupplierTierRow> = rows
        .iter()
        .map(|row| {
            let score: Option<f64> = row.try_get("score").ok();
            let evaluation_date: Option<chrono::DateTime<Utc>> =
                row.try_get("evaluation_date").ok();
            SupplierTierRow {
                supplier_id: row.try_get("supplier_id").unwrap_or_default(),
                supplier_code: row.try_get("code").ok().flatten(),
                supplier_name: row.try_get("name").unwrap_or_default(),
                score,
                tier: classify_tier(score, &policy).to_string(),
                evaluation_date: evaluation_date.map(|v| v.to_rfc3339()),
            }
        })
        .collect();

    ApiResponse::success(items, "查询成功")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn threshold_relationship_is_enforced() {
        // 自动通过阈值高于需审批阈值
        let bad = map(&[
            ("auto_approve_below", "60000"),
            ("require_approval_above", "50000"),
        ]);
        assert!(validate_scope(SCOPE_THRESHOLD, &bad).is_err());

        // 需审批阈值高于单笔上限
        let bad = map(&[
            ("require_approval_above", "2000000"),
            ("max_amount_per_order", "1000000"),
        ]);
        assert!(validate_scope(SCOPE_THRESHOLD, &bad).is_err());

        // 正常关系
        let good = map(&[
            ("min_purchase_amount", "100"),
            ("max_amount_per_order", "1000000"),
            ("require_approval_above", "50000"),
            ("auto_approve_below", "5000"),
        ]);
        assert!(validate_scope(SCOPE_THRESHOLD, &good).is_ok());
    }

    #[test]
    fn tier_thresholds_must_decrease() {
        let ok = map(&[
            ("tier_a_score_min", "90"),
            ("tier_b_score_min", "75"),
            ("tier_c_score_min", "60"),
        ]);
        assert!(validate_scope(SCOPE_TIER, &ok).is_ok());

        let flat = map(&[
            ("tier_a_score_min", "75"),
            ("tier_b_score_min", "75"),
            ("tier_c_score_min", "60"),
        ]);
        assert!(validate_scope(SCOPE_TIER, &flat).is_err());

        let out_of_range = map(&[("tier_a_score_min", "120")]);
        assert!(validate_scope(SCOPE_TIER, &out_of_range).is_err());
    }

    #[test]
    fn sourcing_and_quota_validate_enums() {
        assert!(validate_scope(
            SCOPE_SOURCING,
            &map(&[("default_sourcing_method", "lottery")])
        )
        .is_err());
        assert!(validate_scope(SCOPE_SOURCING, &map(&[("min_suppliers_for_rfq", "0")])).is_err());
        assert!(validate_scope(SCOPE_QUOTA, &map(&[("min_quota_percentage", "120")])).is_err());
        assert!(validate_scope(SCOPE_SOURCING, &map(&[("min_suppliers_for_rfq", "3")])).is_ok());
    }

    #[test]
    fn unknown_scope_is_rejected() {
        assert!(validate_scope("nope", &map(&[("a", "1")])).is_err());
    }

    #[test]
    fn classify_tier_uses_policy_bounds() {
        let policy = TierPolicy::default();
        assert_eq!(classify_tier(Some(95.0), &policy), "A");
        assert_eq!(classify_tier(Some(90.0), &policy), "A");
        assert_eq!(classify_tier(Some(89.9), &policy), "B");
        assert_eq!(classify_tier(Some(75.0), &policy), "B");
        assert_eq!(classify_tier(Some(60.0), &policy), "C");
        assert_eq!(classify_tier(Some(59.9), &policy), "D");
        assert_eq!(classify_tier(None, &policy), "unrated");
    }

    #[test]
    fn camel_case_keys_are_normalized_before_validation() {
        let mut raw = HashMap::new();
        raw.insert("requireApprovalAbove".to_string(), "2000".to_string());
        raw.insert("maxAmountPerOrder".to_string(), "1000".to_string());
        let normalized = normalize_keys(&raw);
        assert!(normalized.contains_key("require_approval_above"));
        assert!(validate_scope(SCOPE_THRESHOLD, &normalized).is_err());
    }

    #[test]
    fn threshold_blocks_pending_high_value_orders_only() {
        let policy = ThresholdPolicy::default();
        // 高金额 + 待审批 → 拦
        assert!(blocks_confirm(&policy, 60_000.0, "pending").is_some());
        // 高金额但已审批 → 放行
        assert_eq!(blocks_confirm(&policy, 60_000.0, "approved"), None);
        // 低金额 → 放行
        assert_eq!(blocks_confirm(&policy, 1_000.0, "pending"), None);
        // 临界：等于阈值算超
        assert!(blocks_confirm(&policy, 50_000.0, "pending").is_some());
        // 低于自动通过阈值 → 放行
        assert_eq!(blocks_confirm(&policy, 5_000.0, "pending"), None);
    }
}
