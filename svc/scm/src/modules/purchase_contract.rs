use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::purchase_contract_approval_status::PurchaseContractApprovalStatus;
use super::purchase_contract_status::PurchaseContractStatus;
use super::ApiState;
use crate::models::purchase_contract::{
    CreatePurchaseContractRequest, PurchaseContract, PurchaseContractItem,
    PurchaseContractQueryParams, UpdatePurchaseContractRequest,
};
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

/// 合同总额 = 有效明细 SUM(amount)；无明细时保留表头金额。
async fn recalc_contract_total(
    txn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    tenant_id: Uuid,
) -> Result<PurchaseContract, sqlx::Error> {
    sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_contracts c SET \
            total_amount = COALESCE((SELECT SUM(ci.amount) \
                                     FROM scm.purchase_contract_items ci \
                                     WHERE ci.contract_id = c.id AND ci.deleted_at IS NULL), \
                                    c.total_amount), \
            updated_at = now() \
         WHERE c.id = $1 AND c.tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_id)
    .execute(&mut *txn)
    .await?;

    sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_contracts WHERE id = $1"
    ))
    .bind(contract_id)
    .fetch_one(&mut *txn)
    .await
}

/// T48：详情载荷统一出口。
///
/// 合同头字段平铺在 `data` 顶层（前端详情/编辑按字段名直接取值），明细放 `items`，
/// 同时保留 `contract` 子对象兼容既有调用方。此前详情返回 `{contract, items}`，
/// 而前端详情弹窗是把 `data` 当扁平记录渲染的，导致所有字段显示为空。
async fn load_contract_detail_json(
    txn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    tenant_id: Uuid,
) -> Result<serde_json::Value, TopemsError> {
    let contract = sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_contracts WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_id)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| match e {
        sqlx::Error::RowNotFound => TopemsError::ResourceNotFound("采购合同不存在".to_string()),
        other => {
            tracing::error!("加载采购合同失败: {}", other);
            TopemsError::Internal("加载采购合同失败".to_string())
        }
    })?;

    let items = sqlx::query_as::<_, PurchaseContractItem>(only_own_schema_query!(
        "scm",
        "SELECT id, tenant_id, contract_id, line_number, product_code, product_name, specification, unit, quantity::float8, unit_price, amount, delivery_date, remarks, created_at FROM scm.purchase_contract_items WHERE contract_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid ORDER BY line_number"
    ))
    .bind(contract_id)
    .bind(tenant_id)
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| {
        tracing::error!("获取采购合同明细失败: {}", e);
        TopemsError::Internal("获取采购合同明细失败".to_string())
    })?;

    let items_count = items.len();
    let contract_value = serde_json::to_value(&contract).unwrap_or(serde_json::Value::Null);
    let mut payload = contract_value.clone();
    if let Some(obj) = payload.as_object_mut() {
        obj.insert(
            "items".to_string(),
            serde_json::to_value(&items).unwrap_or(serde_json::Value::Null),
        );
        obj.insert("items_count".to_string(), serde_json::json!(items_count));
        obj.insert(
            "items_empty".to_string(),
            serde_json::json!(items_count == 0),
        );
        obj.insert("contract".to_string(), contract_value);
    }
    Ok(payload)
}

/// T48：整单替换合同明细（旧的软删、新的按行号写入），供编辑合同使用。
async fn replace_contract_items(
    txn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    tenant_id: Uuid,
    items: &[crate::models::purchase_contract::CreatePurchaseContractItemRequest],
) -> Result<(), TopemsError> {
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_contract_items SET deleted_at = NOW() WHERE contract_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_id)
    .execute(&mut *txn)
    .await
    {
        tracing::error!("清理旧合同明细失败: {}", e);
        return Err(TopemsError::Internal("更新采购合同明细失败".to_string()));
    }

    for (idx, item_data) in items.iter().enumerate() {
        let written = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.purchase_contract_items (
                contract_id, line_number, product_code, product_name,
                specification, unit, quantity, unit_price, amount,
                delivery_date, remarks, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                      ROUND($7::numeric * COALESCE($8::numeric, 0), 2), $9::date, $10, $11)
            "#
        ))
        .bind(contract_id)
        .bind(i32::try_from(idx + 1).unwrap_or(i32::MAX))
        .bind(&item_data.product_code)
        .bind(&item_data.product_name)
        .bind(&item_data.specification)
        .bind(&item_data.unit)
        .bind(item_data.quantity)
        .bind(item_data.unit_price)
        .bind(item_data.delivery_date)
        .bind(&item_data.remarks)
        .bind(tenant_id)
        .execute(&mut *txn)
        .await;

        if let Err(e) = written {
            tracing::error!(
                contract_id = %contract_id,
                line_number = idx + 1,
                "写入合同明细失败: {}",
                e
            );
            return Err(TopemsError::Internal("更新采购合同明细失败".to_string()));
        }
    }
    Ok(())
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-contracts",
            get(list_contracts).post(create_contract),
        )
        .route(
            "/purchase-contracts/{id}",
            get(get_contract)
                .put(update_contract)
                .delete(delete_contract),
        )
        .route("/purchase-contracts/{id}/submit", post(submit_contract))
        .route("/purchase-contracts/{id}/approve", post(approve_contract))
        .route("/purchase-contracts/{id}/reject", post(reject_contract))
        .route("/purchase-contracts/{id}/cancel", post(cancel_contract))
        .route(
            "/purchase-contracts/{id}/terminate",
            post(terminate_contract),
        )
        .route("/purchase-contracts/{id}/renew", post(renew_contract))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/scm/purchase-contracts",
    responses(
        (status = 200, description = "list_contracts OK")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn list_contracts(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PurchaseContractQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match PurchaseContractStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购合同状态".to_string(),
                ))
            }
        },
    };

    // 合同类型：'all' / 空串表示不过滤（前端筛选器默认值就是 all）
    let contract_type_filter = match params.contract_type.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => Some(raw.trim().to_string()),
    };
    // 关键字：单号 / 合同名称 / 供应商名称 模糊匹配
    let search_filter = match params.search.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => Some(raw.trim().to_string()),
    };

    let contracts = sqlx::query_as::<_, PurchaseContract>(
        only_own_schema_query!("scm", "SELECT id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at FROM scm.purchase_contracts WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND ($5::text IS NULL OR contract_type = $5) AND ($6::text IS NULL OR contract_no ILIKE '%' || $6 || '%' OR title ILIKE '%' || $6 || '%' OR COALESCE(supplier_name, '') ILIKE '%' || $6 || '%') AND tenant_id = $4::uuid ORDER BY created_at DESC LIMIT $2 OFFSET $3"),
    )
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .bind(contract_type_filter.clone())
    .bind(search_filter.clone())
    .fetch_all(&mut **txn)
    .await;

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_contracts WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) AND ($3::text IS NULL OR contract_type = $3) AND ($4::text IS NULL OR contract_no ILIKE '%' || $4 || '%' OR title ILIKE '%' || $4 || '%' OR COALESCE(supplier_name, '') ILIKE '%' || $4 || '%') AND tenant_id = $2::uuid"
    ))
    .bind(status_filter)
    .bind(tenant_bind)
    .bind(contract_type_filter)
    .bind(search_filter)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or(0);

    match contracts {
        Ok(mut items) => {
            for item in &mut items {
                item.approval_status = PurchaseContractApprovalStatus::normalize_option(
                    item.approval_status.as_deref(),
                )
                .map(str::to_string);
            }
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取采购合同列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取采购合同列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购合同列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:write"])),
    path = "/scm/purchase-contracts",
    responses(
        (status = 200, description = "create_contract OK")
    ),
    tag = "SCM/purchase-contract"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn create_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<CreatePurchaseContractRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:write", &ModulePermission::PurchaseOrderWrite) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_contracts (
            contract_no, title, contract_type, supplier_id, supplier_name,
            sign_date, effective_date, expiry_date, total_amount,
            currency, payment_terms, delivery_terms, signed_by, remarks, status, tenant_id
        ) VALUES ($1, $2, $3, $4::uuid,
                  (SELECT s.name FROM scm.suppliers s
                    WHERE s.id = $4::uuid AND s.deleted_at IS NULL),
                  $5::date, $6::date, $7::date, $8, $9, $10, $11, $12, $13, $14, $15)
        RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at
        "#
    ))
    .bind(&data.contract_no)
    .bind(&data.title)
    .bind(&data.contract_type)
    .bind(&data.supplier_id)
    .bind(&data.sign_date)
    .bind(&data.effective_date)
    .bind(&data.expiry_date)
    .bind(data.total_amount)
    .bind(&data.currency)
    .bind(&data.payment_terms)
    .bind(&data.delivery_terms)
    .bind(&data.signed_by)
    .bind(&data.remarks)
    .bind(PurchaseContractStatus::DEFAULT.as_db_str())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            if let Some(items) = &data.items {
                for (idx, item_data) in items.iter().enumerate() {
                    let written = sqlx::query(only_own_schema_query!(
                        "scm",
                        r#"
                        INSERT INTO scm.purchase_contract_items (
                            contract_id, line_number, product_code, product_name,
                            specification, unit, quantity, unit_price, amount,
                            delivery_date, remarks, tenant_id
                        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                                  ROUND($7::numeric * $8::numeric, 2), $9::date, $10, $11)
                        "#
                    ))
                    .bind(item.id)
                    .bind(i32::try_from(idx + 1).unwrap_or(i32::MAX))
                    .bind(&item_data.product_code)
                    .bind(&item_data.product_name)
                    .bind(&item_data.specification)
                    .bind(&item_data.unit)
                    .bind(item_data.quantity)
                    .bind(item_data.unit_price)
                    .bind(item_data.delivery_date)
                    .bind(&item_data.remarks)
                    .bind(tenant_bind)
                    .execute(&mut **txn)
                    .await;

                    // 明细写失败必须整体回滚：合同头与明细不能一半一半。
                    if let Err(e) = written {
                        tracing::error!(
                            target: "scm_contract",
                            contract_id = %item.id,
                            line_number = idx + 1,
                            "写入合同明细失败，回滚整个创建: {}",
                            e
                        );
                        if let Some(t) = guard.take() {
                            if let Err(re) = t.rollback().await {
                                tracing::error!(target: "scm_contract", "回滚请求事务失败: {}", re);
                            }
                        }
                        return ApiResponse::from(TopemsError::Internal(
                            "写入采购合同明细失败".to_string(),
                        ));
                    }
                }
            }
            // 有明细时合同总额以明细金额为准（避免表头金额与明细对不上）
            let item = if data.items.as_ref().map(|v| !v.is_empty()).unwrap_or(false) {
                match recalc_contract_total(txn, item.id, tenant_bind).await {
                    Ok(refreshed) => refreshed,
                    Err(e) => {
                        tracing::error!(target: "scm_contract", contract_id = %item.id, "按明细重算合同总额失败: {}", e);
                        if let Some(t) = guard.take() {
                            if let Err(re) = t.rollback().await {
                                tracing::error!(target: "scm_contract", "回滚请求事务失败: {}", re);
                            }
                        }
                        return ApiResponse::from(TopemsError::Internal(
                            "按明细重算合同总额失败".to_string(),
                        ));
                    }
                }
            } else {
                item
            };
            // T48：创建后直接返回带明细的详情，前端保存后无需再拉一次
            let detail = match load_contract_detail_json(txn, item.id, tenant_bind).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(detail, "创建采购合同成功")
        }
        Err(e) => {
            // T48：合同编号冲突此前直接 500「内部服务器错误」，用户看不出是编号重复
            if let sqlx::Error::Database(db_err) = &e {
                if db_err.is_unique_violation() {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "合同编号已存在，请换一个编号".to_string(),
                    ));
                }
            }
            tracing::error!("创建采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/scm/purchase-contracts/{id}",
    responses(
        (status = 200, description = "get_contract OK")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn get_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    // T48：统一走详情出口（合同头平铺 + items），修掉详情弹窗全空的问题
    match load_contract_detail_json(txn, contract_id, tenant_bind).await {
        Ok(detail) => ApiResponse::success(detail, "获取采购合同成功"),
        Err(e) => ApiResponse::from(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]

pub async fn update_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<UpdatePurchaseContractRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let status = match data.status.as_deref() {
        None | Some("") => None,
        Some(raw) => match PurchaseContractStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购合同状态".to_string(),
                ))
            }
        },
    };

    // T48：编辑守卫 —— 已提交/已审批/已签署的合同不允许再改金额和条款，
    // 状态也只能通过 submit/approve/reject/cancel/terminate 等工作流动作变更。
    let current_status = match sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_contracts WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(status)) => status,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "采购合同不存在".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("读取采购合同状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取采购合同状态失败".to_string()));
        }
    };
    if !matches!(current_status.as_str(), "draft" | "rejected") {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购合同当前状态为 {current_status}，只有草稿或被驳回的合同可以编辑"
        )));
    }
    if let Some(next) = status {
        if next != current_status {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购合同状态只能通过提交审批/审批/驳回/终止/续签等操作变更".to_string(),
            ));
        }
    }
    let contract = sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_contracts SET
            title = COALESCE($1, title),
            contract_type = COALESCE($2, contract_type),
            supplier_id = COALESCE($3, supplier_id),
            supplier_name = COALESCE(
                (SELECT s.name FROM scm.suppliers s
                  WHERE s.id::text = COALESCE($3, purchase_contracts.supplier_id)
                    AND s.deleted_at IS NULL),
                supplier_name
            ),
            sign_date = COALESCE($4::date, sign_date),
            effective_date = COALESCE($5::date, effective_date),
            expiry_date = COALESCE($6::date, expiry_date),
            total_amount = COALESCE($7::numeric, total_amount),
            currency = COALESCE($8, currency),
            payment_terms = COALESCE($9, payment_terms),
            delivery_terms = COALESCE($10, delivery_terms),
            status = COALESCE($11, status),
            remarks = COALESCE($12, remarks),
            signed_by = COALESCE($13, signed_by)
        WHERE id = $14 AND deleted_at IS NULL AND tenant_id = $15::uuid
        RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at
        "#
    ))
    .bind(&data.title)
    .bind(&data.contract_type)
    .bind(&data.supplier_id)
    .bind(&data.sign_date)
    .bind(&data.effective_date)
    .bind(&data.expiry_date)
    .bind(data.total_amount)
    .bind(&data.currency)
    .bind(&data.payment_terms)
    .bind(&data.delivery_terms)
    .bind(status)
    .bind(&data.remarks)
    .bind(&data.signed_by)
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            // T48：明细整单替换收敛到 helper（软删旧行，保留审计），避免硬删丢历史
            if let Some(items) = &data.items {
                if let Err(e) = replace_contract_items(txn, contract_id, tenant_bind, items).await {
                    if let Some(t) = guard.take() {
                        if let Err(re) = t.rollback().await {
                            tracing::error!(target: "scm_contract", "回滚请求事务失败: {}", re);
                        }
                    }
                    return ApiResponse::from(e);
                }
            }
            // 有明细时合同总额以明细金额为准
            let item = if data.items.as_ref().map(|v| !v.is_empty()).unwrap_or(false) {
                match recalc_contract_total(txn, item.id, tenant_bind).await {
                    Ok(refreshed) => refreshed,
                    Err(e) => {
                        tracing::error!(target: "scm_contract", contract_id = %contract_id, "按明细重算合同总额失败: {}", e);
                        if let Some(t) = guard.take() {
                            if let Err(re) = t.rollback().await {
                                tracing::error!(target: "scm_contract", "回滚请求事务失败: {}", re);
                            }
                        }
                        return ApiResponse::from(TopemsError::Internal(
                            "按明细重算合同总额失败".to_string(),
                        ));
                    }
                }
            } else {
                item
            };
            let detail = match load_contract_detail_json(txn, item.id, tenant_bind).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(detail, "更新采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::from(TopemsError::ResourceNotFound("采购合同不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("更新采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn delete_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    // T48：审批中/已生效的合同不允许删除（此前任意状态都可删，签了的合同也能被抹掉）
    let current_status = match sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_contracts WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(status)) => status,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "采购合同不存在".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("读取采购合同状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取采购合同状态失败".to_string()));
        }
    };
    if matches!(
        current_status.as_str(),
        "pending" | "reviewing" | "approved" | "signed"
    ) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购合同当前状态为 {current_status}，请先撤销/终止后再删除"
        )));
    }
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_contracts SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(contract_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            // 级联软删子表（同租户条件）
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_contract_items SET deleted_at = NOW() WHERE contract_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
            ))
            .bind(contract_id)
            .bind(tenant_bind)
            .execute(&mut **txn)
            .await
            {
                tracing::error!("删除合同子表失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("删除合同子表失败".to_string()));
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success("".to_string(), "删除采购合同成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("采购合同不存在".to_string())),
        Err(e) => {
            tracing::error!("删除采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn submit_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseContract> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_contracts SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status IN ('draft', 'rejected') AND tenant_id = $4::uuid RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at"),
    )
    .bind(PurchaseContractStatus::Pending.as_db_str())
    .bind(remarks)
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "提交采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法提交".to_string(),
        )),
        Err(e) => {
            tracing::error!("提交采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("提交采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:approve"])),
    path = "/purchase-contracts/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn approve_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseContract> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:approve",
        &ModulePermission::PurchaseOrderApprove,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_contracts SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(), remarks = COALESCE($2, remarks)
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' AND tenant_id = $4::uuid
        RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at
        "#
    ))
    .bind(&claims.sub)
    .bind(remarks)
    .bind(contract_id)
    .bind(tenant_bind)
    .bind(PurchaseContractStatus::Approved.as_db_str())
    .bind(PurchaseContractApprovalStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "审批通过采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法审批".to_string(),
        )),
        Err(e) => {
            tracing::error!("审批采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审批采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:approve"])),
    path = "/purchase-contracts/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn reject_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseContract> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:approve",
        &ModulePermission::PurchaseOrderApprove,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_contracts SET 
            status = $5, approval_status = $6, 
            approver = $1, approved_at = NOW(), remarks = COALESCE($2, remarks)
        WHERE id = $3 AND deleted_at IS NULL AND status = 'pending' AND tenant_id = $4::uuid
        RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at
        "#
    ))
    .bind(&claims.sub)
    .bind(remarks)
    .bind(contract_id)
    .bind(tenant_bind)
    .bind(PurchaseContractStatus::Rejected.as_db_str())
    .bind(PurchaseContractApprovalStatus::Rejected.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "拒绝采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法拒绝".to_string(),
        )),
        Err(e) => {
            tracing::error!("拒绝采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("拒绝采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}/cancel",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn cancel_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<PurchaseContract> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    let remarks = data
        .get("remarks")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_contracts SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status IN ('draft', 'approved') AND tenant_id = $4::uuid RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at"),
    )
    .bind(PurchaseContractStatus::Cancelled.as_db_str())
    .bind(remarks)
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(item, "取消采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法取消".to_string(),
        )),
        Err(e) => {
            tracing::error!("取消采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("取消采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}/terminate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn terminate_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    // T48：兼容 remarks 与 reason 两种入参（前端/外部调用写法不一）
    let remarks = data
        .get("remarks")
        .or_else(|| data.get("reason"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_contracts SET status = $1, remarks = COALESCE($2, remarks) WHERE id = $3 AND deleted_at IS NULL AND status = 'approved' AND tenant_id = $4::uuid RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at"),
    )
    .bind(PurchaseContractStatus::Terminated.as_db_str())
    .bind(remarks)
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            let detail = match load_contract_detail_json(txn, item.id, tenant_bind).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(detail, "终止采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法终止".to_string(),
        )),
        Err(e) => {
            tracing::error!("终止采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("终止采购合同失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}/renew",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contract"
)]
pub async fn renew_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    body: Option<Json<serde_json::Value>>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-contract:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let contract_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };

    // T48：续签可顺带延期（effective_date/expiry_date 可选，不传则沿用原期限）
    let payload = body.as_ref().map(|Json(v)| v);
    let effective_date = payload
        .and_then(|v| v.get("effective_date"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let expiry_date = payload
        .and_then(|v| v.get("expiry_date"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let (Some(eff), Some(exp)) = (effective_date.as_deref(), expiry_date.as_deref()) {
        if exp < eff {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "续签合同的到期日不能早于生效日".to_string(),
            ));
        }
    }

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract = sqlx::query_as::<_, PurchaseContract>(
        only_own_schema_query!("scm", "UPDATE scm.purchase_contracts SET status = $1, effective_date = COALESCE($2::date, effective_date), expiry_date = COALESCE($3::date, expiry_date), approval_status = NULL, approver = NULL, approved_at = NULL, updated_at = now() WHERE id = $4 AND deleted_at IS NULL AND status IN ('expired', 'terminated') AND tenant_id = $5::uuid RETURNING id, tenant_id, contract_no, title, contract_type, supplier_id, supplier_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, delivery_terms, status, approval_status, approver, approved_at, signed_by, contract_file, remarks, created_at, updated_at, deleted_at"),
    )
    .bind(PurchaseContractStatus::Draft.as_db_str())
    .bind(&effective_date)
    .bind(&expiry_date)
    .bind(contract_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    match contract {
        Ok(item) => {
            let detail = match load_contract_detail_json(txn, item.id, tenant_bind).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(detail, "续签采购合同成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ValidationFailed(
            "采购合同状态不正确，无法续签".to_string(),
        )),
        Err(e) => {
            tracing::error!("续签采购合同失败: {}", e);
            ApiResponse::from(TopemsError::Internal("续签采购合同失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::purchase_contract::PurchaseContractQueryParams;

    #[test]
    fn purchase_contract_query_params_defaults_via_serde() {
        let q: PurchaseContractQueryParams = serde_json::from_str("{}").expect("deserialize empty");
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
        assert!(q.status.is_none());
    }

    #[test]
    fn purchase_contract_query_params_roundtrip_preserves_fields() {
        let json = r#"{
            "page": 2,
            "page_size": 10,
            "status": "approved"
        }"#;
        let q: PurchaseContractQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page, Some(2));
        assert_eq!(q.page_size, Some(10));
        assert_eq!(q.status.as_deref(), Some("approved"));
    }

    #[test]
    fn purchase_contract_query_params_partial_population() {
        let json = r#"{"page_size": 50}"#;
        let q: PurchaseContractQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page_size, Some(50));
        assert!(q.page.is_none());
        assert!(q.status.is_none());
    }

    #[test]
    fn purchase_contract_query_params_ignores_unknown_fields() {
        let json = r#"{"status": "draft", "extra": "ignored"}"#;
        let q: PurchaseContractQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.status.as_deref(), Some("draft"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }

    #[test]
    fn uuid_parse_str_validates_contract_id() {
        let valid = "550e8400-e29b-41d4-a716-446655440000";
        assert!(Uuid::parse_str(valid).is_ok());
        let invalid = "123";
        assert!(Uuid::parse_str(invalid).is_err());
    }
}
