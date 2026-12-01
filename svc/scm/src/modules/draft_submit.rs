//! 草稿提交审批与批量提交（T124）
//!
//! 体检能查出问题、也能就地修，但「修完提交」这一步一直没有后端口子：
//! 采购订单只有 approve/reject/confirm，没有 draft → pending 的提交动作，
//! 草稿攒再多也进不了审批流。这里补上提交端点，并且把体检的红色项做成硬门禁 ——
//! 从体检里点提交，和从别处提交，拦的是同一套规则，不会一边说能提、一边又被拦。

// 计数/长度转换（Vec::len() → i64/f64、序号 → i32 等）：来源都是内存集合长度或行数，
// 量级远小于 2^53 且非负，不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, Path, State},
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

use super::draft_readiness::blocking_reasons;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/{id}/submit", post(submit_order))
        .route("/purchase-orders/submit-batch", post(submit_batch))
}

/// 提交结果里的一条失败：为什么这张没提交上去。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitSkip {
    pub order_id: String,
    pub order_no: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitReceipt {
    pub order_id: String,
    pub order_no: String,
    pub status: String,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSubmitReceipt {
    pub submitted: i64,
    pub skipped: i64,
    pub submitted_nos: Vec<String>,
    pub skipped_detail: Vec<SubmitSkip>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/{id}/submit",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/scm/purchase-orders/{id}/submit"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn submit_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<SubmitReceipt> {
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

    match check_one(&mut **txn, id, tenant).await {
        Ok(CheckOutcome::Ready(order_no)) => {
            let updated = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_orders SET status = 'pending', updated_at = now()
                  WHERE id = $1 AND deleted_at IS NULL"
            ))
            .bind(id)
            .execute(&mut **txn)
            .await;
            if let Err(e) = updated {
                tracing::error!("提交审批写入失败: {}", e);
                return ApiResponse::server_error("提交审批失败");
            }
            ApiResponse::success(
                SubmitReceipt {
                    order_id: id.to_string(),
                    order_no: order_no.clone(),
                    status: "pending".to_string(),
                    hint: format!("{order_no} 已提交审批，等审核人处理"),
                },
                "已提交审批",
            )
        }
        Ok(CheckOutcome::Blocked(order_no, reasons)) => ApiResponse::from(
            TopemsError::ValidationFailed(format!("{order_no} 还不能提交：{}", reasons.join("；"))),
        ),
        Err(e) => e,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSubmitRequest {
    /// 不传就体检式地处理全部草稿（最多 100 张）
    pub order_ids: Option<Vec<Uuid>>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/submit-batch",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/scm/purchase-orders/submit-batch"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn submit_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<BatchSubmitRequest>,
) -> ApiResponse<BatchSubmitReceipt> {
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

    let ids: Vec<Uuid> = match &req.order_ids {
        Some(list) if !list.is_empty() => list.iter().copied().take(100).collect(),
        _ => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                "SELECT id FROM scm.purchase_orders
                  WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'draft'
                  ORDER BY created_at DESC, id LIMIT 100"
            ))
            .bind(tenant)
            .fetch_all(&mut **txn)
            .await;
            match rows {
                Ok(rows) => rows
                    .into_iter()
                    .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
                    .collect(),
                Err(e) => {
                    tracing::error!("批量提交查询草稿失败: {}", e);
                    return ApiResponse::server_error("查询草稿失败");
                }
            }
        }
    };

    if ids.is_empty() {
        return ApiResponse::success(
            BatchSubmitReceipt {
                submitted: 0,
                skipped: 0,
                submitted_nos: Vec::new(),
                skipped_detail: Vec::new(),
                hint: "没有待提交的草稿单".to_string(),
            },
            "没有可提交的草稿",
        );
    }

    let mut submitted_nos: Vec<String> = Vec::new();
    let mut skipped_detail: Vec<SubmitSkip> = Vec::new();
    for id in ids {
        match check_one(&mut **txn, id, tenant).await {
            Ok(CheckOutcome::Ready(order_no)) => {
                let updated = sqlx::query(only_own_schema_query!(
                    "scm",
                    "UPDATE scm.purchase_orders SET status = 'pending', updated_at = now()
                      WHERE id = $1 AND deleted_at IS NULL"
                ))
                .bind(id)
                .execute(&mut **txn)
                .await;
                match updated {
                    Ok(_) => submitted_nos.push(order_no),
                    Err(e) => {
                        tracing::error!("批量提交写入失败: {}", e);
                        skipped_detail.push(SubmitSkip {
                            order_id: id.to_string(),
                            order_no,
                            reasons: vec!["写库失败，稍后重试".to_string()],
                        });
                    }
                }
            }
            Ok(CheckOutcome::Blocked(order_no, reasons)) => skipped_detail.push(SubmitSkip {
                order_id: id.to_string(),
                order_no,
                reasons,
            }),
            Err(_) => {}
        }
    }

    let submitted = submitted_nos.len() as i64;
    let skipped = skipped_detail.len() as i64;
    let hint = if submitted == 0 {
        format!("一张都没提交：{skipped} 张仍被拦，按红色项改完再提")
    } else if skipped == 0 {
        format!("{submitted} 张全部提交审批")
    } else {
        format!("提交 {submitted} 张，{skipped} 张被拦下（原因见下）")
    };

    ApiResponse::success(
        BatchSubmitReceipt {
            submitted,
            skipped,
            submitted_nos,
            skipped_detail,
            hint,
        },
        "批量提交完成",
    )
}

enum CheckOutcome {
    Ready(String),
    Blocked(String, Vec<String>),
}

/// 单张草稿的提交资格：状态必须是 draft，且体检的红色项一条都不能有。
async fn check_one(
    txn: &mut sqlx::PgConnection,
    id: Uuid,
    tenant: Uuid,
) -> Result<CheckOutcome, ApiResponse<SubmitReceipt>> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no, po.status,
               COALESCE(po.total_amount, 0)::float8 AS head_amount,
               s.status AS supplier_status,
               (SELECT COUNT(*)::bigint FROM scm.purchase_items pi
                 WHERE pi.order_id = po.id AND pi.deleted_at IS NULL) AS item_count,
               (SELECT COALESCE(SUM(COALESCE(pi.amount, pi.total_price, 0)), 0)::float8
                  FROM scm.purchase_items pi
                 WHERE pi.order_id = po.id AND pi.deleted_at IS NULL) AS item_amount
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(txn)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => {
            return Err(ApiResponse::from(TopemsError::ResourceNotFound(
                "采购订单不存在".to_string(),
            )))
        }
        Err(e) => {
            tracing::error!("提交前校验查询失败: {}", e);
            return Err(ApiResponse::server_error("查询采购订单失败"));
        }
    };

    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    if status != "draft" {
        return Ok(CheckOutcome::Blocked(
            order_no,
            vec![format!("当前状态为 {status}，只有草稿单能提交审批")],
        ));
    }
    let head_amount: f64 = row.try_get("head_amount").unwrap_or(0.0);
    let item_count: i64 = row.try_get("item_count").unwrap_or(0);
    let item_amount: f64 = row.try_get("item_amount").unwrap_or(0.0);
    let supplier_status: Option<String> = row.try_get("supplier_status").ok().flatten();

    let reasons = blocking_reasons(
        item_count,
        head_amount,
        item_amount,
        supplier_status.as_deref(),
    );
    if reasons.is_empty() {
        Ok(CheckOutcome::Ready(order_no))
    } else {
        Ok(CheckOutcome::Blocked(order_no, reasons))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::material_order::block_reason;

    #[test]
    fn clean_draft_is_submittable() {
        assert!(blocking_reasons(2, 100.0, 100.0, Some("active")).is_empty());
    }

    #[test]
    fn shell_order_is_blocked() {
        let r = blocking_reasons(0, 500.0, 0.0, Some("active"));
        assert_eq!(r.len(), 1);
        assert!(r[0].contains("明细"));
    }

    #[test]
    fn amount_drift_blocks() {
        let r = blocking_reasons(1, 1500.0, 950.0, Some("active"));
        assert!(r.iter().any(|x| x.contains("表头")));
    }

    #[test]
    fn frozen_supplier_blocks() {
        let r = blocking_reasons(1, 100.0, 100.0, Some("inactive"));
        assert!(r.iter().any(|x| x.contains("冻结")));
    }

    #[test]
    fn penny_drift_passes() {
        assert!(blocking_reasons(1, 100.0, 99.995, Some("active")).is_empty());
    }

    #[test]
    fn frozen_message_matches_order_block() {
        let ours = blocking_reasons(1, 1.0, 1.0, Some("inactive"));
        let theirs = block_reason(Some("inactive")).unwrap();
        assert!(ours.iter().any(|x| x.contains(&theirs)));
    }
}
