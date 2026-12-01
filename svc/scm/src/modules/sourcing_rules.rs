//! 询价规则（T65）。
//!
//! 寻源策略里的 `minSuppliersForRfq`（询价最少供应商数）此前没有任何消费方：
//! 6 张询价单里 5 张只有 1–2 家报价，没有一家达到默认的 3 家，但定标照样能过。
//!
//! 本模块负责：
//! - `GET /api/scm/sourcing/rules/overview` 每张询价单的报价家数与达标情况
//! - `quote_shortfall` / `is_quote_sufficient` 供定标环节复用的纯函数
//!
//! 定标处（`inquiry_award`）直接调用 `load_min_suppliers_for_rfq` 与
//! `count_submitted_suppliers`，报价家数不足即拒绝定标。

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/sourcing/rules/overview", get(rules_overview))
}

// ---------------------------------------------------------------------------
// 纯函数（可单测）
// ---------------------------------------------------------------------------

/// 报价供应商数是否达到询价要求。
#[must_use]
pub fn is_quote_sufficient(quote_suppliers: i64, min_suppliers: i64) -> bool {
    quote_suppliers >= min_suppliers.max(1)
}

/// 不足时给出的原因文案；达标返回 `None`。
#[must_use]
pub fn quote_shortfall(quote_suppliers: i64, min_suppliers: i64) -> Option<String> {
    if is_quote_sufficient(quote_suppliers, min_suppliers) {
        None
    } else {
        Some(format!(
            "该询价单仅有 {} 家供应商提交报价，低于最低要求 {} 家，请补充询价后再定标",
            quote_suppliers,
            min_suppliers.max(1)
        ))
    }
}

// ---------------------------------------------------------------------------
// 配置读取（供 other modules 复用）
// ---------------------------------------------------------------------------

/// 读「询价最少供应商数」，未配置或脏数据时回落到 3。
pub async fn load_min_suppliers_for_rfq<'e, E>(executor: E, tenant: Uuid) -> i64
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT value FROM scm.module_settings
        WHERE category = 'sourcing_strategy'
          AND key = 'min_suppliers_for_rfq'
          AND tenant_id = $1::uuid
          AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .fetch_optional(executor)
    .await;

    match row {
        Ok(Some(r)) => r
            .try_get::<String, _>("value")
            .ok()
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|v| *v >= 1)
            .unwrap_or(3),
        _ => 3,
    }
}

/// 统计某询价单已提交报价的供应商数。
pub async fn count_submitted_suppliers<'e, E>(
    executor: E,
    tenant: Uuid,
    inquiry_id: Uuid,
) -> Result<i64, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT count(DISTINCT supplier_id)::int8
        FROM scm.supplier_quotes
        WHERE inquiry_id = $1 AND tenant_id = $2::uuid
          AND deleted_at IS NULL AND status = 'submitted'
        "#
    ))
    .bind(inquiry_id)
    .bind(tenant)
    .fetch_one(executor)
    .await
}

/// 读「审批后自动转采购订单」开关，未配置时按关闭处理。
pub async fn load_auto_convert_requisition<'e, E>(executor: E, tenant: Uuid) -> bool
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT value FROM scm.module_settings
        WHERE category = 'sourcing_strategy'
          AND key = 'auto_convert_requisition'
          AND tenant_id = $1::uuid
          AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .fetch_optional(executor)
    .await;

    match row {
        Ok(Some(r)) => r
            .try_get::<String, _>("value")
            .map(|v| v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// 视图
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InquiryQuoteRow {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub title: String,
    pub status: String,
    pub quote_suppliers: i64,
    pub min_suppliers: i64,
    pub sufficient: bool,
    pub awarded: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourcingSummary {
    pub inquiries_total: i64,
    pub sufficient: i64,
    pub insufficient: i64,
    /// 缺口合计（每家差几家之和），用于提示补询价的紧迫度
    pub missing_quotes: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcingOverview {
    pub min_suppliers_for_rfq: i64,
    pub auto_convert_requisition: bool,
    pub default_sourcing_method: String,
    pub inquiries: Vec<InquiryQuoteRow>,
    pub summary: SourcingSummary,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:quote:read"])),
    path = "/sourcing/rules/overview",
    responses(
        (status = 200, description = "寻源规则概况", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn rules_overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SourcingOverview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:quote:read",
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
        "scm:comparison:read",
        &ModulePermission::PriceComparisonRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let min_suppliers = load_min_suppliers_for_rfq(&mut **txn, tenant).await;

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id::text AS id, i.inquiry_no, i.title, i.status,
               (i.awarded_quote_id IS NOT NULL) AS awarded,
               (SELECT count(DISTINCT q.supplier_id)
                FROM scm.supplier_quotes q
                WHERE q.inquiry_id = i.id AND q.deleted_at IS NULL AND q.status = 'submitted')::int8
                   AS quote_suppliers
        FROM scm.purchase_inquiries i
        WHERE i.deleted_at IS NULL AND i.status IN ('active', 'completed')
        ORDER BY i.created_at DESC
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取询价报价达标情况失败: {}", e);
            return ApiResponse::server_error("读取询价报价达标情况失败");
        }
    };

    let mut out = SourcingOverview {
        min_suppliers_for_rfq: min_suppliers,
        auto_convert_requisition: false,
        default_sourcing_method: "rfq".to_string(),
        inquiries: Vec::new(),
        summary: SourcingSummary::default(),
    };
    for row in rows {
        let quote_suppliers: i64 = row.try_get("quote_suppliers").unwrap_or(0);
        let status: String = row.try_get("status").unwrap_or_default();
        let awarded: bool = row.try_get("awarded").unwrap_or(false);
        let sufficient = is_quote_sufficient(quote_suppliers, min_suppliers);
        // 已定标的不再计缺口：它已经越过定标关口，拦也没意义
        if !awarded {
            out.summary.inquiries_total += 1;
            if sufficient {
                out.summary.sufficient += 1;
            } else {
                out.summary.insufficient += 1;
                out.summary.missing_quotes += (min_suppliers - quote_suppliers).max(0);
            }
        }
        out.inquiries.push(InquiryQuoteRow {
            inquiry_id: row.try_get("id").unwrap_or_default(),
            inquiry_no: row.try_get("inquiry_no").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            status,
            quote_suppliers,
            min_suppliers,
            sufficient,
            awarded,
            reason: quote_shortfall(quote_suppliers, min_suppliers),
        });
    }

    // 顺带把寻源策略另两个参数带出来，页面不必再请求一次
    if let Ok(rows) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT key, value FROM scm.module_settings
        WHERE category = 'sourcing_strategy' AND tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        for row in rows {
            let key: String = row.try_get("key").unwrap_or_default();
            let value: String = row.try_get("value").unwrap_or_default();
            match key.as_str() {
                "auto_convert_requisition" => out.auto_convert_requisition = value.trim() == "true",
                "default_sourcing_method" if !value.trim().is_empty() => {
                    out.default_sourcing_method = value.trim().to_string()
                }
                _ => {}
            }
        }
    }

    ApiResponse::success(out, "询价报价达标情况")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sufficient_requires_reaching_minimum() {
        assert!(is_quote_sufficient(3, 3));
        assert!(is_quote_sufficient(5, 3));
        assert!(!is_quote_sufficient(2, 3));
    }

    #[test]
    fn minimum_of_one_never_blocks() {
        assert!(is_quote_sufficient(1, 0));
        assert!(is_quote_sufficient(1, 1));
    }

    #[test]
    fn shortfall_message_mentions_counts() {
        let msg = quote_shortfall(1, 3).unwrap();
        assert!(msg.contains("1 家"));
        assert!(msg.contains("3 家"));
        assert!(quote_shortfall(4, 3).is_none());
    }
}
