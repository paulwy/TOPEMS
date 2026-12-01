//! 询价报价缺口（T67）。
//!
//! T65 让「最低供应商数」在定标时真的拦得住，但被拦之后无路可走：受邀名单发布后
//! 冻结、页面上也看不出「还差谁、该补邀谁」。本模块给出补齐缺口所需的三样东西：
//! 已提交家数与差额、受邀名单里谁还没报价、以及可补邀的候选供应商。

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
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::sourcing_rules::{count_submitted_suppliers, load_min_suppliers_for_rfq};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/sourcing/inquiry-quotes/{id}/gap", get(gap_view))
}

/// 还差几家报价；已达标返回 0。
#[must_use]
pub fn missing_quotes(submitted: i64, min_suppliers: i64) -> i64 {
    if min_suppliers <= 0 {
        // 未配置最低供应商数 = 不设门槛
        return 0;
    }
    (min_suppliers - submitted).max(0)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitedRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub invitation_status: String,
    pub submitted: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_code: Option<String>,
    /// 历史上给其他询价报过价，补邀后更容易拿到报价
    pub has_quote_history: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteGap {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub title: String,
    pub status: String,
    pub min_suppliers: i64,
    pub submitted_suppliers: i64,
    pub missing: i64,
    pub invited: Vec<InvitedRow>,
    pub candidates: Vec<CandidateRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:quote:read"])),
    path = "/sourcing/inquiry-quotes/{id}/gap",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID")),
    responses(
        (status = 200, description = "报价缺口视图", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn gap_view(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QuoteGap> {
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

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT inquiry_no, title, status FROM scm.purchase_inquiries \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let (inquiry_no, title, status) = match head {
        Ok(Some(row)) => (
            row.try_get::<String, _>("inquiry_no").unwrap_or_default(),
            row.try_get::<String, _>("title").unwrap_or_default(),
            row.try_get::<String, _>("status").unwrap_or_default(),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("询价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询询价单失败", e)),
    };

    let min_suppliers = load_min_suppliers_for_rfq(&mut **txn, tenant).await;
    let submitted = match count_submitted_suppliers(&mut **txn, tenant, id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("统计报价供应商失败", e)),
    };

    let invited_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.supplier_id::text AS supplier_id,
               s.supplier_name,
               s.status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_quotes q
                   WHERE q.inquiry_id = s.inquiry_id
                     AND q.supplier_id = s.supplier_id
                     AND q.deleted_at IS NULL
                     AND q.status = 'submitted'
               ) AS submitted
        FROM scm.purchase_inquiry_suppliers s
        WHERE s.inquiry_id = $1 AND s.tenant_id = $2::uuid
          AND s.deleted_at IS NULL
        ORDER BY s.invited_at
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let invited_rows = match invited_rows {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询受邀名单失败", e)),
    };

    let mut invited = Vec::with_capacity(invited_rows.len());
    for row in invited_rows {
        invited.push(InvitedRow {
            supplier_id: row.try_get("supplier_id").unwrap_or_default(),
            supplier_name: row.try_get("supplier_name").unwrap_or_default(),
            invitation_status: row.try_get("status").unwrap_or_default(),
            submitted: row.try_get("submitted").unwrap_or(false),
        });
    }

    // 补邀候选：本租户在营供应商、不在受邀名单里；有历史报价的排前面
    let candidate_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.id::text AS id, sp.name, sp.code,
               EXISTS (
                   SELECT 1 FROM scm.supplier_quotes q
                   WHERE q.supplier_id = sp.id AND q.deleted_at IS NULL
               ) AS has_quote_history
        FROM scm.suppliers sp
        WHERE sp.tenant_id = $1::uuid
          AND sp.deleted_at IS NULL
          AND COALESCE(sp.status, 'active') <> 'inactive'
          AND NOT EXISTS (
              SELECT 1 FROM scm.purchase_inquiry_suppliers s
              WHERE s.inquiry_id = $2 AND s.supplier_id = sp.id
                AND s.deleted_at IS NULL
          )
        ORDER BY has_quote_history DESC, sp.name
        LIMIT 10
        "#
    ))
    .bind(tenant)
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    let candidates = match candidate_rows {
        Ok(rows) => rows
            .into_iter()
            .map(|row| CandidateRow {
                supplier_id: row.try_get("id").unwrap_or_default(),
                supplier_name: row.try_get("name").unwrap_or_default(),
                supplier_code: row.try_get("code").ok(),
                has_quote_history: row.try_get("has_quote_history").unwrap_or(false),
            })
            .collect(),
        Err(e) => {
            tracing::error!("读取补邀候选失败: {}", e);
            Vec::new()
        }
    };

    ApiResponse::success(
        QuoteGap {
            inquiry_id: id.to_string(),
            inquiry_no,
            title,
            status,
            min_suppliers,
            submitted_suppliers: submitted,
            missing: missing_quotes(submitted, min_suppliers),
            invited,
            candidates,
        },
        "询价报价缺口",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_counts_only_the_gap() {
        assert_eq!(missing_quotes(1, 3), 2);
        assert_eq!(missing_quotes(3, 3), 0);
        assert_eq!(missing_quotes(5, 3), 0);
        assert_eq!(missing_quotes(0, 1), 1);
    }

    #[test]
    fn min_zero_never_requires_quotes() {
        assert_eq!(missing_quotes(0, 0), 0);
    }
}
