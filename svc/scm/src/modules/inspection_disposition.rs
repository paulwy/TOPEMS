//! 来料检验不合格处置（T74）。
//!
//! `reject` 只把检验单改成 failed、记下不合格数量，然后就没有然后了：
//! 货既不入库、也不退货、也不报废，业务流程停在"不合格"三个字上，
//! 采购不知道要不要找供应商，仓库不知道货该往哪放。
//!
//! 这里补三种处置出口：
//! - `return` 退货：不合格货退回供应商，不进库存，只留处置结论；
//! - `scrap`  报废：就地报废，不进库存，只留处置结论；
//! - `accept` 让步接收：不合格但可用的货按让步入库（order_type=quality_concession），
//!   和质检入库共用同一套库存写入口径（write_inbound_stock）。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::incoming_return_order::{create_return_order, ReturnOrderDraft};
use super::inspection_inbound::write_inbound_stock;
use super::ApiState;
use crate::shared::permission::{
    check_permission, check_scm_code, require_tenant_bind, ModulePermission,
};

/// 不合格处置方式：退货 / 报废 / 让步接收。
pub const DISPOSITION_TYPES: [&str; 3] = ["return", "scrap", "accept"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/incoming-inspections/{id}/disposition-preview",
            get(disposition_preview),
        )
        .route(
            "/incoming-inspections/{id}/disposition",
            post(apply_disposition),
        )
}

pub fn disposition_label(value: &str) -> &'static str {
    match value {
        "return" => "退货",
        "scrap" => "报废",
        "accept" => "让步接收",
        _ => "未知处置",
    }
}

/// 让步接收入库单号：与合格入库（INB-QC-*）分开，一眼能看出是让步放行的货。
pub fn disposition_inbound_number(inspection_number: &str) -> String {
    format!("INB-NC-{inspection_number}")
}

/// 处置前置校验：返回 `Some(原因)` 表示不能处置。
pub fn disposition_block_reason(
    status: &str,
    failed_quantity: f64,
    has_disposition: bool,
) -> Option<String> {
    if has_disposition {
        return Some("该检验单已经处置过，不能重复处置".to_string());
    }
    if status != "failed" {
        return Some(format!(
            "检验单状态是 {status}，只有判不合格的单据才需要处置"
        ));
    }
    if failed_quantity <= 0.0 {
        return Some("不合格数量为 0，没有需要处置的货物".to_string());
    }
    None
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispositionOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispositionPreview {
    pub inspection_id: String,
    pub inspection_number: String,
    pub status: String,
    pub failed_quantity: f64,
    pub passed_quantity: f64,
    pub has_disposition: bool,
    pub disposition_type: Option<String>,
    pub disposition_reason: Option<String>,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub options: Vec<DispositionOption>,
    pub block_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispositionRequest {
    pub action: String,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispositionResult {
    pub inspection_id: String,
    pub inspection_number: String,
    pub disposition_type: String,
    pub disposition_label: String,
    pub failed_quantity: f64,
    /// 让步接收时才有：生成的让步入库单
    pub inbound_order_number: Option<String>,
    /// 退货时才有：生成的来料退货单（RET-*）
    pub return_order_number: Option<String>,
    pub movement_no: Option<String>,
    /// 让步接收时代为入库的数量
    pub quantity: Option<f64>,
}

async fn load_inspection(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    id: Uuid,
    tenant: Uuid,
) -> Result<sqlx::postgres::PgRow, TopemsError> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, inspection_number, notice_id, notice_number, material_code, material_name, \
                specification, unit, batch_number, status, \
                passed_quantity::float8 AS passed_quantity, \
                failed_quantity::float8 AS failed_quantity, disposition_type, disposition_reason \
         FROM scm.incoming_inspections \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await;

    match row {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(TopemsError::ResourceNotFound("检验记录不存在".to_string())),
        Err(e) => Err(TopemsError::internal("查询检验记录失败", e)),
    }
}

/// 收货仓库/供应商/采购订单号都挂在到货通知上。
async fn load_notice_context(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    notice_id: Option<Uuid>,
    tenant: Uuid,
) -> (Option<Uuid>, Option<String>, Option<Uuid>, Option<String>) {
    let Some(nid) = notice_id else {
        return (None, None, None, None);
    };
    let notice = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT warehouse_id, warehouse_name, supplier_id, purchase_order_number \
         FROM scm.incoming_notices WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(nid)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await;

    match notice {
        Ok(Some(n)) => (
            n.try_get("warehouse_id").ok(),
            n.try_get("warehouse_name").ok(),
            n.try_get("supplier_id").ok(),
            n.try_get("purchase_order_number").ok(),
        ),
        _ => (None, None, None, None),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-inspections/{id}/disposition-preview",
    params(("id" = uuid::Uuid, Path, description = "检验单 ID")),
    responses(
        (status = 200, description = "不合格品处置预检", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn disposition_preview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<DispositionPreview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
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

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立检验作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_inspection(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };

    let status: String = row.try_get("status").unwrap_or_default();
    let failed_quantity: f64 = row.try_get("failed_quantity").unwrap_or(0.0);
    let disposition_type: Option<String> = row.try_get("disposition_type").ok();
    let notice_id: Option<Uuid> = row.try_get("notice_id").ok();
    let inspection_number: String = row.try_get("inspection_number").unwrap_or_default();

    let (warehouse_id, warehouse_name, _, _) =
        load_notice_context(&mut scope, notice_id, tenant).await;

    let has = disposition_type.is_some();
    let reason = disposition_block_reason(&status, failed_quantity, has);

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        DispositionPreview {
            inspection_id: id.to_string(),
            inspection_number,
            status,
            failed_quantity,
            passed_quantity: row.try_get("passed_quantity").unwrap_or(0.0),
            has_disposition: has,
            disposition_type: disposition_type.clone(),
            disposition_reason: row.try_get("disposition_reason").ok(),
            warehouse_id: warehouse_id.map(|v| v.to_string()),
            warehouse_name,
            options: DISPOSITION_TYPES
                .iter()
                .map(|v| DispositionOption {
                    value: v.to_string(),
                    label: disposition_label(v).to_string(),
                })
                .collect(),
            block_reason: reason,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-inspections/{id}/disposition",
    params(("id" = uuid::Uuid, Path, description = "检验单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "不合格品处置落库", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn apply_disposition(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<DispositionRequest>,
) -> ApiResponse<DispositionResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let action = req.action.trim().to_string();
    if !DISPOSITION_TYPES.contains(&action.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "不支持的处置方式：{action}，只能是 return / scrap / accept"
        )));
    }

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

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立检验作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_inspection(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };

    let inspection_number: String = row.try_get("inspection_number").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    let failed_quantity: f64 = row.try_get("failed_quantity").unwrap_or(0.0);
    let notice_id: Option<Uuid> = row.try_get("notice_id").ok();
    let material_code: Option<String> = row.try_get("material_code").ok();
    let material_name: Option<String> = row.try_get("material_name").ok();
    let specification: Option<String> = row.try_get("specification").ok();
    let unit: Option<String> = row.try_get("unit").ok();
    let disposition_type: Option<String> = row.try_get("disposition_type").ok();
    let notice_number: Option<String> = row.try_get("notice_number").ok();
    let batch_number: Option<String> = row.try_get("batch_number").ok();

    if let Some(reason) =
        disposition_block_reason(&status, failed_quantity, disposition_type.is_some())
    {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let now = Utc::now();
    let reason_text = req.reason.clone().filter(|v| !v.trim().is_empty());
    let mut inbound_number: Option<String> = None;
    let mut return_number: Option<String> = None;
    let mut movement_no: Option<String> = None;
    let mut quantity: Option<f64> = None;

    if action == "accept" {
        let (warehouse_id, warehouse_name, supplier_id, purchase_order_number) =
            load_notice_context(&mut scope, notice_id, tenant).await;

        // 让步接收同样要落到具体仓库，否则库存没法按仓对账。
        if warehouse_id.is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "到货通知还没有指定收货仓库，无法让步接收入库，请先到「到货通知」页指定仓库"
                    .to_string(),
            ));
        }

        let number = disposition_inbound_number(&inspection_number);
        let write = write_inbound_stock(
            &mut scope,
            tenant,
            id,
            &number,
            "quality_concession",
            failed_quantity,
            warehouse_id,
            warehouse_name,
            supplier_id,
            purchase_order_number,
            material_code,
            material_name,
            specification,
            unit,
            now,
        )
        .await;

        let write = match write {
            Ok(w) => w,
            Err(msg) => return ApiResponse::server_error(&msg),
        };
        inbound_number = Some(number.clone());
        movement_no = Some(write.movement_no.clone());
        quantity = Some(failed_quantity);

        let written = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.incoming_inspections SET \
                disposition_type = 'accept', disposition_reason = $3, disposition_at = $4, \
                inbound_order_id = $5, inbound_order_number = $6, inbound_at = $4, updated_at = $4 \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
               AND disposition_type IS NULL"
        ))
        .bind(id)
        .bind(tenant)
        .bind(reason_text)
        .bind(now)
        .bind(write.inbound_id)
        .bind(&number)
        .execute(&mut scope)
        .await;

        match written {
            Ok(r) if r.rows_affected() == 0 => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "检验单已被其他处置操作更新，请刷新后重试".to_string(),
                ))
            }
            Ok(_) => {}
            Err(e) => {
                tracing::error!("回写让步接收失败: {}", e);
                return ApiResponse::server_error("回写处置结果失败");
            }
        }

        // 让步接收等于货已补齐：补发处置一并闭环
        if let Some(notice_id) = notice_id {
            if let Some(number) = super::return_followup_closure::close_by_notice(
                &mut scope,
                tenant,
                notice_id,
                failed_quantity,
                chrono::Utc::now(),
            )
            .await
            {
                tracing::info!(
                    "让步接收，补发处置已闭环: {} 实收 {}",
                    number,
                    failed_quantity
                );
            }
        }
    } else {
        // 退货要真的留下单据：退货单是采购找供应商要货、仓库发货的唯一凭证
        if action == "return" {
            let (warehouse_id, warehouse_name, supplier_id, purchase_order_number) =
                load_notice_context(&mut scope, notice_id, tenant).await;
            let supplier_name = match supplier_id {
                Some(sid) => {
                    let row = sqlx::query(only_own_schema_query!(
                        "scm",
                        "SELECT name FROM scm.suppliers \
                         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
                    ))
                    .bind(sid)
                    .bind(tenant)
                    .fetch_optional(&mut scope)
                    .await;
                    row.ok()
                        .flatten()
                        .and_then(|r| r.try_get::<String, _>("name").ok())
                }
                None => None,
            };

            let draft = ReturnOrderDraft {
                tenant,
                inspection_id: id,
                inspection_number: inspection_number.clone(),
                notice_id,
                notice_number: notice_number.clone(),
                purchase_order_number,
                supplier_id,
                supplier_name,
                warehouse_id,
                warehouse_name,
                material_code: material_code.clone(),
                material_name: material_name.clone(),
                specification: specification.clone(),
                unit: unit.clone(),
                batch_number: batch_number.clone(),
                return_quantity: failed_quantity,
                reason: reason_text.clone(),
                now,
            };

            match create_return_order(&mut scope, draft).await {
                Ok(order) => return_number = Some(order.number),
                Err(msg) => return ApiResponse::server_error(&msg),
            }
        }

        let written = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.incoming_inspections SET \
                disposition_type = $3, disposition_reason = $4, disposition_at = $5, updated_at = $5 \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
               AND disposition_type IS NULL"
        ))
        .bind(id)
        .bind(tenant)
        .bind(&action)
        .bind(reason_text)
        .bind(now)
        .execute(&mut scope)
        .await;

        match written {
            Ok(r) if r.rows_affected() == 0 => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "检验单已被其他处置操作更新，请刷新后重试".to_string(),
                ))
            }
            Ok(_) => {}
            Err(e) => {
                tracing::error!("回写处置结果失败: {}", e);
                return ApiResponse::server_error("回写处置结果失败");
            }
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let label = disposition_label(&action).to_string();
    ApiResponse::success(
        DispositionResult {
            inspection_id: id.to_string(),
            inspection_number,
            disposition_type: action,
            disposition_label: label.clone(),
            failed_quantity,
            inbound_order_number: inbound_number,
            return_order_number: return_number,
            movement_no,
            quantity,
        },
        "不合格处置已提交",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbound_number_marks_nonconformance() {
        assert_eq!(
            disposition_inbound_number("IQC20261201001"),
            "INB-NC-IQC20261201001"
        );
    }

    #[test]
    fn only_failed_with_quantity_once() {
        assert!(disposition_block_reason("passed", 10.0, false).is_some());
        assert!(disposition_block_reason("failed", 0.0, false).is_some());
        assert!(disposition_block_reason("failed", 5.0, true).is_some());
        assert!(disposition_block_reason("failed", 5.0, false).is_none());
    }

    #[test]
    fn labels_cover_all_types() {
        assert_eq!(disposition_label("return"), "退货");
        assert_eq!(disposition_label("scrap"), "报废");
        assert_eq!(disposition_label("accept"), "让步接收");
    }
}
