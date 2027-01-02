//! 缺口转合同草稿（T134）
//!
//! T132 的覆盖面盘点出「该签年度框架」的供应商，但盘点完只能看着：谁去签、签多少钱、
//! 合同号怎么编，全靠人手填。结果就是那几家年采购 7 万的供应商一直裸奔。
//!
//! - `POST /purchase-contracts/draft-from-coverage`       按某家近 N 月采购额起草框架合同草稿
//! - `POST /purchase-contracts/draft-from-coverage-batch` 一次性给所有「该签框架」的家起草
//!
//! 只写草稿（status=draft），金额走审批时人还能改；已经有可用框架合同的家不重复起草。

use axum::{
    extract::{Extension, State},
    routing::post,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 默认回溯窗口（月）。
const DEFAULT_MONTHS: i32 = 12;
/// 默认给合同额留的缓冲（%），业务上采购额会随量涨。
const DEFAULT_BUFFER_PCT: f64 = 20.0;
/// 批量起草封顶，避免一键生成几十份草稿。
const BATCH_LIMIT: usize = 10;
/// 「该签框架」的门槛，与 contract_coverage 保持一致。
const FRAMEWORK_ORDER_MIN: i64 = 3;
const FRAMEWORK_AMOUNT_MIN: f64 = 20_000.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-contracts/draft-from-coverage", post(draft_one))
        .route(
            "/purchase-contracts/draft-from-coverage-batch",
            post(draft_batch),
        )
}

/// 合同额 = 历史采购额 × (1 + 缓冲)，向上取整到百元，方便人看。
#[must_use]
pub fn draft_amount(historical: f64, buffer_pct: f64) -> f64 {
    if historical <= 0.0 {
        return 0.0;
    }
    let raw = historical * (1.0 + buffer_pct / 100.0);
    (raw / 100.0).ceil() * 100.0
}

/// 合同号：HT-FR-20261202-01
#[must_use]
pub fn draft_no(day: &str, seq: i64) -> String {
    format!("HT-FR-{day}-{seq:02}")
}

#[must_use]
pub fn draft_title(supplier_name: &str, year: i32) -> String {
    let name = supplier_name.trim();
    let name = if name.is_empty() { "供应商" } else { name };
    format!("{name} {year} 年度框架采购合同")
}

/// 不能起草的原因。已有框架合同（含还在草稿/审批中的）就不重复签。
#[must_use]
pub fn draft_blocker(
    existing: Option<(&str, &str)>,
    order_count: i64,
    amount: f64,
) -> Option<String> {
    if let Some((no, status)) = existing {
        return Some(match status {
            "approved" => format!("这家已经有在有效期内的框架合同 {no}，直接往里挂单就行"),
            "pending" => format!("这家有一份框架合同 {no} 正在审批，等它批完再挂单"),
            other => format!("这家已经有一份框架合同草稿 {no}（{other}），先去把它走完，别重复签"),
        });
    }
    if order_count <= 0 || amount <= 0.0 {
        return Some("这家近一年没有可参考的采购额，起草框架合同没有依据".to_string());
    }
    None
}

/// 该不该给这家起草：和覆盖率口径同一套门槛。
#[must_use]
pub fn worth_drafting(order_count: i64, amount: f64) -> bool {
    order_count >= FRAMEWORK_ORDER_MIN && amount >= FRAMEWORK_AMOUNT_MIN
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftRequest {
    pub supplier_id: String,
    #[serde(default)]
    pub months: Option<i32>,
    #[serde(default)]
    pub buffer_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftResult {
    pub supplier_id: String,
    pub supplier_name: String,
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub total_amount: f64,
    pub order_count: i64,
    pub historical_amount: f64,
    pub months: i32,
    pub buffer_percent: f64,
    pub expiry_date: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSkipped {
    pub supplier_id: String,
    pub supplier_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftBatchResult {
    pub created: Vec<DraftResult>,
    pub skipped: Vec<DraftSkipped>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = DraftRequest,
    path = "/purchase-contracts/draft-from-coverage",
    tag = "scm",
    responses((status = 200, description = "post /api/scm/purchase-contracts/draft-from-coverage"), (status = 500, description = "服务内部错误")),
)]
async fn draft_one(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<DraftRequest>,
) -> ApiResponse<DraftResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let Ok(supplier_uuid) = Uuid::parse_str(&req.supplier_id) else {
        return ApiResponse::bad_request("供应商 id 不合法");
    };

    let months = req.months.unwrap_or(DEFAULT_MONTHS).clamp(1, 36);
    let buffer = req
        .buffer_percent
        .unwrap_or(DEFAULT_BUFFER_PCT)
        .clamp(0.0, 100.0);

    let created = match build_draft(txn, tenant, supplier_uuid, months, buffer).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }
    ApiResponse::success(created, "已起草框架合同")
}

#[derive(Debug, Deserialize, Default, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftBatchRequest {
    #[serde(default)]
    pub supplier_ids: Option<Vec<String>>,
    #[serde(default)]
    pub months: Option<i32>,
    #[serde(default)]
    pub buffer_percent: Option<f64>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = DraftBatchRequest,
    path = "/purchase-contracts/draft-from-coverage-batch",
    tag = "scm",
    responses((status = 200, description = "post /api/scm/purchase-contracts/draft-from-coverage-batch"), (status = 500, description = "服务内部错误")),
)]
async fn draft_batch(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<DraftBatchRequest>,
) -> ApiResponse<DraftBatchResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let months = req.months.unwrap_or(DEFAULT_MONTHS).clamp(1, 36);
    let buffer = req
        .buffer_percent
        .unwrap_or(DEFAULT_BUFFER_PCT)
        .clamp(0.0, 100.0);

    // 目标：显式给的家，或者所有「该签框架」的家
    let explicit: Vec<Uuid> = req
        .supplier_ids
        .unwrap_or_default()
        .iter()
        .filter_map(|s| Uuid::parse_str(s).ok())
        .collect();
    let has_explicit = !explicit.is_empty();

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.supplier_id, COALESCE(s.name, '未登记供应商') AS supplier_name,
               COUNT(*)::bigint AS order_count,
               COALESCE(SUM(o.total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE o.deleted_at IS NULL AND o.tenant_id = $1::uuid
          AND o.contract_id IS NULL
          AND o.status NOT IN ('cancelled', 'rejected')
          AND o.order_date >= NOW() - make_interval(months => $2)
          AND ($3::uuid[] IS NULL OR o.supplier_id = ANY($3))
        GROUP BY o.supplier_id, s.name
        ORDER BY amount DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .bind(months)
    .bind(if has_explicit { Some(explicit) } else { None })
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("框架起草范围查询失败", e)),
    };

    let mut created: Vec<DraftResult> = Vec::new();
    let mut skipped: Vec<DraftSkipped> = Vec::new();
    for r in rows {
        if created.len() >= BATCH_LIMIT {
            break;
        }
        let order_count: i64 = r.try_get("order_count").unwrap_or(0);
        let amount: f64 = r.try_get("amount").unwrap_or(0.0);
        let supplier_name: String = r.try_get("supplier_name").unwrap_or_default();
        let Ok(supplier_id) = r.try_get::<Uuid, _>("supplier_id") else {
            continue;
        };
        if !has_explicit && !worth_drafting(order_count, amount) {
            continue;
        }
        match build_draft(&mut **txn, tenant, supplier_id, months, buffer).await {
            Ok(v) => created.push(v),
            Err(resp) => {
                // build_draft 已经给出业务原因时，批量里降级为 skipped，不整批失败
                let reason = if resp.message.trim().is_empty() {
                    "起草失败".to_string()
                } else {
                    resp.message.clone()
                };
                skipped.push(DraftSkipped {
                    supplier_id: supplier_id.to_string(),
                    supplier_name,
                    reason,
                });
            }
        }
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }
    let hint = if created.is_empty() {
        format!("没有可起草的家（跳过 {} 家）", skipped.len())
    } else {
        format!(
            "起草 {} 份框架合同草稿，合计 {} 元；跳过 {} 家",
            created.len(),
            created.iter().map(|c| c.total_amount).sum::<f64>().round(),
            skipped.len()
        )
    };
    ApiResponse::success(
        DraftBatchResult {
            created,
            skipped,
            hint,
        },
        "批量起草完成",
    )
}

/// 起草一份，返回草稿信息；失败时返回可直接透出的 ApiResponse。
async fn build_draft(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    supplier_id: Uuid,
    months: i32,
    buffer: f64,
) -> Result<DraftResult, ApiResponse<DraftResult>> {
    let supplier = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, supplier_no, status FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| ApiResponse::from(TopemsError::internal("供应商查询失败", e)))?;

    let Some(supplier) = supplier else {
        return Err(ApiResponse::not_found("供应商不存在"));
    };
    let supplier_name: String = supplier.try_get("name").unwrap_or_default();
    let supplier_status: String = supplier.try_get("status").unwrap_or_default();
    if supplier_status == "archived" {
        return Err(ApiResponse::bad_request("供应商已归档，先恢复再签合同"));
    }

    // 已经有框架合同（含草稿、审批中）就不重复起草
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.contract_no, c.status FROM scm.purchase_contracts c
        WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.contract_type = 'framework'
          AND c.supplier_id = $2
          AND c.status IN ('draft', 'pending', 'approved')
          AND (c.status <> 'approved' OR c.expiry_date IS NULL OR c.expiry_date >= CURRENT_DATE)
        ORDER BY CASE c.status WHEN 'approved' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END,
                 c.created_at DESC
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(supplier_id.to_string())
    .fetch_optional(&mut *txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    });
    let existing_pair = existing.as_ref().and_then(|r| {
        let no: Option<String> = r.try_get("contract_no").ok();
        let st: Option<String> = r.try_get("status").ok();
        match (no, st) {
            (Some(no), Some(st)) => Some((no, st)),
            _ => None,
        }
    });

    let stat = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS order_count,
               COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND supplier_id = $2
          AND status NOT IN ('cancelled', 'rejected')
          AND order_date >= NOW() - make_interval(months => $3)
        "#
    ))
    .bind(tenant)
    .bind(supplier_id)
    .bind(months)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| ApiResponse::from(TopemsError::internal("采购额统计失败", e)))?;
    let order_count: i64 = stat.try_get("order_count").unwrap_or(0);
    let history: f64 = stat.try_get("amount").unwrap_or(0.0);

    let existing_ref = existing_pair
        .as_ref()
        .map(|(no, st)| (no.as_str(), st.as_str()));
    if let Some(reason) = draft_blocker(existing_ref, order_count, history) {
        return Err(ApiResponse::bad_request(&reason));
    }

    let total = draft_amount(history, buffer);
    let today: String = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT to_char(CURRENT_DATE, 'YYYYMMDD')"
    ))
    .fetch_one(&mut *txn)
    .await
    .unwrap_or_else(|_| "00000000".to_string());
    let year: i32 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT EXTRACT(YEAR FROM CURRENT_DATE)::int4"
    ))
    .fetch_one(&mut *txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "取当前年份失败，无法生成合同号");
            return Err(ApiResponse::from(TopemsError::internal(
                "取当前年份失败，无法生成合同号",
                e,
            )));
        }
    };

    // 合同号顺延：HT-FR-YYYYMMDD-NN
    let prefix = format!("HT-FR-{today}-");
    let used: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*)::bigint FROM scm.purchase_contracts WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND contract_no LIKE $2 || '%'"
    ))
    .bind(tenant)
    .bind(&prefix)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计当日合同号占用失败，无法顺延合同号");
            return Err(ApiResponse::from(TopemsError::internal("统计当日合同号占用失败，无法顺延合同号", e)));
        }
    };
    let mut seq = used + 1;
    let mut contract_no = draft_no(&today, seq);
    loop {
        let exists: Option<i32> = sqlx::query_scalar(only_own_schema_query!(
            "scm",
            "SELECT 1 FROM scm.purchase_contracts WHERE tenant_id = $1::uuid AND contract_no = $2 AND deleted_at IS NULL LIMIT 1"
        ))
        .bind(tenant)
        .bind(&contract_no)
        .fetch_optional(&mut *txn)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
            None
        });
        if exists.is_none() {
            break;
        }
        seq += 1;
        contract_no = draft_no(&today, seq);
    }

    let title = draft_title(&supplier_name, year);
    let remarks = format!(
        "按近 {months} 个月 {order_count} 张合同外订单、{history:.0} 元生成，含 {buffer:.0}% 缓冲；金额可在审批前调整"
    );
    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_contracts
            (id, contract_no, title, contract_type, supplier_id, supplier_name,
             sign_date, effective_date, expiry_date, total_amount, currency,
             status, remarks, tenant_id, created_at, updated_at)
        VALUES
            (uuid_generate_v4(), $1, $2, 'framework', $3, $4,
             NULL, CURRENT_DATE, CURRENT_DATE + make_interval(months => 12) - INTERVAL '1 day',
             $5, 'CNY', 'draft', $6, $7::uuid, NOW(), NOW())
        RETURNING id, to_char(expiry_date, 'YYYY-MM-DD') AS expiry_date
        "#
    ))
    .bind(&contract_no)
    .bind(&title)
    .bind(supplier_id.to_string())
    .bind(&supplier_name)
    .bind(total)
    .bind(&remarks)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| ApiResponse::from(TopemsError::internal("框架合同起草失败", e)))?;

    let contract_id = inserted
        .try_get::<Uuid, _>("id")
        .map(|v| v.to_string())
        .unwrap_or_default();
    let expiry_date: Option<String> = inserted.try_get("expiry_date").ok().flatten();

    Ok(DraftResult {
        supplier_id: supplier_id.to_string(),
        supplier_name: supplier_name.clone(),
        contract_id,
        contract_no: contract_no.clone(),
        title,
        total_amount: total,
        order_count,
        historical_amount: history,
        months,
        buffer_percent: buffer,
        expiry_date,
        hint: format!("已起草 {contract_no}（{supplier_name}，{total:.0} 元），去合同台账提交审批"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_rounds_up_to_hundred() {
        assert_eq!(draft_amount(70_583.0, 20.0), 84_700.0);
        assert_eq!(draft_amount(1.0, 0.0), 100.0);
        assert_eq!(draft_amount(0.0, 20.0), 0.0);
    }

    #[test]
    fn contract_no_is_padded() {
        assert_eq!(draft_no("20261202", 1), "HT-FR-20261202-01");
        assert_eq!(draft_no("20261202", 12), "HT-FR-20261202-12");
    }

    #[test]
    fn title_falls_back_when_name_empty() {
        assert!(draft_title("  ", 2026).contains("供应商"));
        assert!(draft_title("河北恒力", 2026).starts_with("河北恒力 2026"));
    }

    #[test]
    fn blocker_prefers_framework_then_history() {
        assert!(draft_blocker(Some(("HT-X", "approved")), 10, 100_000.0).is_some());
        assert!(draft_blocker(Some(("HT-X", "draft")), 10, 100_000.0).is_some());
        assert!(draft_blocker(None, 0, 0.0).is_some());
        assert!(draft_blocker(None, 3, 20_000.0).is_none());
    }

    #[test]
    fn worth_drafting_matches_coverage_threshold() {
        assert!(worth_drafting(21, 70_583.0));
        assert!(!worth_drafting(2, 70_583.0));
        assert!(!worth_drafting(21, 10_000.0));
    }
}
