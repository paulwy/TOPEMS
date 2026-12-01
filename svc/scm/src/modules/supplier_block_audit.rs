//! 冻结/拉黑期间的下单拦截留痕（T108）。
//!
//! 冻结生效后，给这家下采购订单会被 `purchase_order::create_order` 直接拦下，
//! 但当时只弹一条报错就过去了：谁想下的、本来要下多少钱、这期间被拦了几回，
//! 都没有记录。于是"冻了半个月到底耽误了什么"说不清，解冻优先级也只能凭感觉。
//!
//! 这里做两件事：
//! 1. `record()` 在拦截分支里落一条事件（同事务写入后立即提交，保证不随报错回滚）；
//! 2. `board()` 把事件按最近 50 条列出来，并给出总量、近 30 天、涉及户数与金额汇总。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/block-events", get(board))
}

// ===================== 纯判定 =====================

/// 近 30 天被拦次数分档：0 没事、1-3 起要留意、4 次以上说明有人一直在试，
/// 冻结这家的代价已经比当初想的更大。
#[must_use]
pub fn block_severity(last30: i64) -> &'static str {
    if last30 <= 0 {
        "none"
    } else if last30 <= 3 {
        "watch"
    } else {
        "high"
    }
}

/// 被拦下来的钱值不值得提醒：累计金额过万或者超过 3 次，就值得在台账上顶一条。
#[must_use]
pub fn needs_attention(last30: i64, amount: f64) -> bool {
    last30 > 3 || amount >= 10_000.0
}

// ===================== 写入 =====================

/// 落一条拦截事件。调用方在返回报错之前调用，并由调用方负责提交事务。
#[allow(clippy::too_many_arguments)]
pub async fn record(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    supplier_id: Uuid,
    block_kind: &str,
    block_level: Option<&str>,
    message: &str,
    requester_id: Option<Uuid>,
    requester_name: &str,
    total_amount: Option<f64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_block_events
            (tenant_id, supplier_id, supplier_no, supplier_name, block_kind, block_level,
             blocked_message, requester_id, requester_name, total_amount, source_page)
        SELECT $1::uuid, $2::uuid, s.supplier_no, s.name, $3, $4, $5, $6::uuid, $7, $8,
               'purchase-order'
        FROM scm.suppliers s
        WHERE s.id = $2::uuid
        "#
    ))
    .bind(tenant)
    .bind(supplier_id)
    .bind(block_kind)
    .bind(block_level)
    .bind(message)
    .bind(requester_id)
    .bind(requester_name)
    .bind(total_amount.unwrap_or(0.0))
    .execute(&mut *txn)
    .await?;
    Ok(())
}

// ===================== 查询 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockEvent {
    pub id: String,
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub block_kind: String,
    pub block_level: Option<String>,
    pub message: Option<String>,
    pub requester_name: Option<String>,
    pub total_amount: f64,
    pub occurred_at: String,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BlockSummary {
    pub total: i64,
    pub freeze: i64,
    pub blacklist: i64,
    pub suppliers: i64,
    pub last30: i64,
    pub amount: f64,
    pub severity: String,
    pub attention: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockBoard {
    pub summary: BlockSummary,
    pub items: Vec<BlockEvent>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockQuery {
    /// T110：从冻结台账某一行点进来时只看这家
    pub supplier_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/block-events",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/suppliers/block-events"), (status = 500, description = "服务内部错误")),
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<BlockQuery>,
) -> ApiResponse<BlockBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let summary_row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE block_kind = 'freeze')::bigint AS freeze_cnt,
               COUNT(*) FILTER (WHERE block_kind = 'blacklist')::bigint AS blacklist_cnt,
               COUNT(DISTINCT supplier_id)::bigint AS suppliers,
               COUNT(*) FILTER (
                   WHERE occurred_at >= now() - interval '30 days'
               )::bigint AS last30,
               COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.supplier_block_events
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND ($2::uuid IS NULL OR supplier_id = $2::uuid)
        "#
    ))
    .bind(tenant)
    .bind(query.supplier_id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("读取拦截汇总失败: {}", e);
            return ApiResponse::server_error("读取拦截汇总失败");
        }
    };

    let total: i64 = summary_row.try_get("total").unwrap_or(0);
    let last30: i64 = summary_row.try_get("last30").unwrap_or(0);
    let amount: f64 = summary_row.try_get("amount").unwrap_or(0.0);
    let summary = BlockSummary {
        total,
        freeze: summary_row.try_get("freeze_cnt").unwrap_or(0),
        blacklist: summary_row.try_get("blacklist_cnt").unwrap_or(0),
        suppliers: summary_row.try_get("suppliers").unwrap_or(0),
        last30,
        amount: (amount * 100.0).round() / 100.0,
        severity: block_severity(last30).to_string(),
        attention: needs_attention(last30, amount),
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id,
               supplier_id::text AS supplier_id,
               supplier_no,
               supplier_name,
               block_kind,
               block_level,
               blocked_message,
               requester_name,
               total_amount::float8 AS total_amount,
               to_char(occurred_at, 'YYYY-MM-DD HH24:MI') AS occurred_at
        FROM scm.supplier_block_events
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND ($2::uuid IS NULL OR supplier_id = $2::uuid)
        ORDER BY occurred_at DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .bind(query.supplier_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取拦截明细失败: {}", e);
            return ApiResponse::server_error("读取拦截明细失败");
        }
    };

    let items = rows
        .into_iter()
        .map(|r| BlockEvent {
            id: r.try_get("id").unwrap_or_default(),
            supplier_id: r.try_get("supplier_id").unwrap_or_default(),
            supplier_no: r.try_get("supplier_no").ok().flatten(),
            supplier_name: r.try_get("supplier_name").ok().flatten(),
            block_kind: r.try_get("block_kind").unwrap_or_default(),
            block_level: r.try_get("block_level").ok().flatten(),
            message: r.try_get("blocked_message").ok().flatten(),
            requester_name: r.try_get("requester_name").ok().flatten(),
            total_amount: r.try_get("total_amount").unwrap_or(0.0),
            occurred_at: r.try_get("occurred_at").unwrap_or_default(),
        })
        .collect();

    ApiResponse::success(BlockBoard { summary, items }, "冻结/拉黑期间的拦截记录")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_climbs_with_repeats() {
        assert_eq!(block_severity(0), "none");
        assert_eq!(block_severity(1), "watch");
        assert_eq!(block_severity(3), "watch");
        assert_eq!(block_severity(4), "high");
    }

    #[test]
    fn attention_on_repeats_or_money() {
        assert!(!needs_attention(0, 0.0));
        assert!(!needs_attention(3, 9_999.0));
        assert!(needs_attention(4, 0.0));
        assert!(needs_attention(1, 10_000.0));
    }
}
