use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::ToSchema;
use uuid::Uuid;

use super::incoming_inspection_status::IncomingInspectionStatus;
use super::incoming_notice_status::IncomingNoticeStatus;
use super::ApiState;
use crate::modules::audit::log_audit_event;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginationParams;
use topems_shared_core::TopemsError;

// =============================================================================
// Pure functions for incoming inspection quality sampling & judgment
// =============================================================================

/// AQL 抽样方案：按 GB/T 2828.1 Level II 简化版
/// 根据批量 lot_size 查样本量 code letter → 样本大小
pub fn aql_sample_size(lot_size: u64) -> u64 {
    match lot_size {
        0 => 0,
        1..=8 => 2,
        9..=15 => 3,
        16..=25 => 5,
        26..=50 => 8,
        51..=90 => 13,
        91..=150 => 20,
        151..=280 => 32,
        281..=500 => 50,
        501..=1200 => 80,
        1201..=3200 => 125,
        3201..=10000 => 200,
        10001..=35000 => 315,
        35001..=150000 => 500,
        150001..=500000 => 800,
        _ => 1250,
    }
}

/// AQL 判定（简化 AQL 1.0 常用水平）：给定样本量和不合格数 → pass/fail
/// 接收数 (Ac) 按 sample_size 上限近似；reject = Ac + 1
pub fn aql_judge(sample_size: u64, defect_count: u64) -> &'static str {
    if sample_size == 0 {
        return "no_sample";
    }
    if defect_count > sample_size {
        return "invalid"; // 缺陷数不能超过样本数
    }
    // Ac 阈值按样本规模阶梯
    let accept = match sample_size {
        0..=8 => 0,
        9..=13 => 0,
        14..=20 => 0,
        21..=32 => 1,
        33..=50 => 1,
        51..=80 => 2,
        81..=125 => 3,
        126..=200 => 5,
        201..=315 => 7,
        316..=500 => 10,
        501..=800 => 14,
        _ => 21,
    };
    if defect_count <= accept {
        "pass"
    } else {
        "fail"
    }
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 批次合格率：passed / total * 100，total=0 返回 0
pub fn batch_pass_rate(total_items: u64, passed_items: u64) -> f64 {
    if total_items == 0 || passed_items > total_items {
        return 0.0;
    }
    passed_items as f64 / total_items as f64 * 100.0
}

/// 采购物资的验收等级 (based on pass rate %)
pub fn acceptance_grade(pass_rate: f64) -> &'static str {
    match pass_rate {
        r if r >= 99.0 => "excellent",
        r if r >= 95.0 => "good",
        r if r >= 90.0 => "qualified",
        r if r >= 80.0 => "conditional",
        _ => "rejected",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aql_sample_size() {
        assert_eq!(aql_sample_size(0), 0);
        assert_eq!(aql_sample_size(5), 2);
        assert_eq!(aql_sample_size(10), 3);
        assert_eq!(aql_sample_size(20), 5);
        assert_eq!(aql_sample_size(40), 8);
        assert_eq!(aql_sample_size(80), 13);
        assert_eq!(aql_sample_size(120), 20);
        assert_eq!(aql_sample_size(200), 32);
        assert_eq!(aql_sample_size(400), 50);
        assert_eq!(aql_sample_size(800), 80);
        assert_eq!(aql_sample_size(2000), 125);
        assert_eq!(aql_sample_size(5000), 200);
        assert_eq!(aql_sample_size(20000), 315);
        assert_eq!(aql_sample_size(100_000), 500);
        assert_eq!(aql_sample_size(300_000), 800);
        assert_eq!(aql_sample_size(1_000_000), 1250);
    }

    #[test]
    fn test_aql_judge_pass() {
        // small sample 20 with 0 defect → pass
        assert_eq!(aql_judge(20, 0), "pass");
        // sample 50: Ac=1, 1 defect pass
        assert_eq!(aql_judge(50, 1), "pass");
        // sample 80: Ac=2, 2 defect pass
        assert_eq!(aql_judge(80, 2), "pass");
    }

    #[test]
    fn test_aql_judge_fail() {
        // sample 20: Ac=0, 1 defect fail
        assert_eq!(aql_judge(20, 1), "fail");
        // sample 50: Ac=1, 2 defect fail
        assert_eq!(aql_judge(50, 2), "fail");
    }

    #[test]
    fn test_aql_judge_edge_cases() {
        assert_eq!(aql_judge(0, 0), "no_sample");
        assert_eq!(aql_judge(10, 20), "invalid");
    }

    #[test]
    fn test_batch_pass_rate() {
        assert_eq!(batch_pass_rate(100, 95), 95.0);
        assert_eq!(batch_pass_rate(0, 0), 0.0);
        assert_eq!(batch_pass_rate(100, 100), 100.0);
        assert_eq!(batch_pass_rate(100, 0), 0.0);
        // passed > total → 0
        assert_eq!(batch_pass_rate(100, 150), 0.0);
    }

    #[test]
    fn test_acceptance_grade() {
        assert_eq!(acceptance_grade(100.0), "excellent");
        assert_eq!(acceptance_grade(99.0), "excellent");
        assert_eq!(acceptance_grade(97.0), "good");
        assert_eq!(acceptance_grade(95.0), "good");
        assert_eq!(acceptance_grade(92.0), "qualified");
        assert_eq!(acceptance_grade(90.0), "qualified");
        assert_eq!(acceptance_grade(85.0), "conditional");
        assert_eq!(acceptance_grade(80.0), "conditional");
        assert_eq!(acceptance_grade(79.9), "rejected");
        assert_eq!(acceptance_grade(0.0), "rejected");
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/incoming-notices", get(list_notices).post(create_notice))
        .route(
            "/incoming-notices/{id}",
            get(get_notice).put(update_notice).delete(delete_notice),
        )
        .route(
            "/incoming-inspections",
            get(list_inspections).post(create_inspection),
        )
        .route(
            "/incoming-inspections/{id}",
            get(get_inspection)
                .put(update_inspection)
                .delete(delete_inspection),
        )
        .route("/incoming-inspections/{id}/pass", post(inspection_pass))
        .route("/incoming-inspections/{id}/reject", post(inspection_fail))
        .route(
            "/incoming-inspections/{id}/records",
            get(list_inspection_records).post(create_inspection_record),
        )
        .route(
            "/inspection-records/{id}",
            get(get_inspection_record)
                .put(update_inspection_record)
                .delete(delete_inspection_record),
        )
}

fn notice_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "notice_number": row.try_get::<String, _>("notice_number").ok(),
        "purchase_order_id": row.try_get::<Option<Uuid>, _>("purchase_order_id").ok(),
        "purchase_order_number": row.try_get::<Option<String>, _>("purchase_order_number").ok(),
        "supplier_id": row.try_get::<Option<Uuid>, _>("supplier_id").ok(),
        "supplier_name": row.try_get::<Option<String>, _>("supplier_name").ok(),
        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
        "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
        "expected_arrival_date": row.try_get::<Option<chrono::NaiveDate>, _>("expected_arrival_date").ok(),
        "actual_arrival_date": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("actual_arrival_date").ok(),
        "status": row.try_get::<String, _>("status").ok().map(|raw| IncomingNoticeStatus::normalize(&raw)),
        "total_quantity": row.try_get::<f64, _>("total_quantity").ok(),
        "inspection_required": row.try_get::<bool, _>("inspection_required").ok(),
        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok().map(|t| t.to_string()),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok().map(|t| t.to_string()),
    })
}

fn inspection_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "inspection_number": row.try_get::<String, _>("inspection_number").ok(),
        "notice_id": row.try_get::<Uuid, _>("notice_id").ok(),
        "notice_number": row.try_get::<Option<String>, _>("notice_number").ok(),
        "material_code": row.try_get::<String, _>("material_code").ok(),
        "material_name": row.try_get::<String, _>("material_name").ok(),
        "specification": row.try_get::<Option<String>, _>("specification").ok(),
        "unit": row.try_get::<Option<String>, _>("unit").ok(),
        "batch_number": row.try_get::<Option<String>, _>("batch_number").ok(),
        "inspected_quantity": row.try_get::<f64, _>("inspected_quantity").ok(),
        "passed_quantity": row.try_get::<f64, _>("passed_quantity").ok(),
        "failed_quantity": row.try_get::<f64, _>("failed_quantity").ok(),
        "sampling_quantity": row.try_get::<f64, _>("sampling_quantity").ok(),
        "inspection_result": row.try_get::<String, _>("inspection_result").ok(),
        "inspection_date": row.try_get::<Option<chrono::NaiveDate>, _>("inspection_date").ok(),
        "inspector_id": row.try_get::<Option<Uuid>, _>("inspector_id").ok(),
        "inspector_name": row.try_get::<Option<String>, _>("inspector_name").ok(),
        "inbound_order_id": row.try_get::<Option<Uuid>, _>("inbound_order_id").ok(),
        "inbound_order_number": row.try_get::<Option<String>, _>("inbound_order_number").ok(),
        "disposition_type": row.try_get::<Option<String>, _>("disposition_type").ok(),
        "disposition_reason": row.try_get::<Option<String>, _>("disposition_reason").ok(),
        "disposition_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("disposition_at").ok().flatten().map(|t| t.to_string()),
        "status": row.try_get::<String, _>("status").ok(),
        "inspection_items": row.try_get::<Option<serde_json::Value>, _>("inspection_items").ok(),
        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok().map(|t| t.to_string()),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok().map(|t| t.to_string()),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-notice:read"])),
    path = "/incoming-notices",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-notice"
)]
pub async fn list_notices(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-notice:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match IncomingNoticeStatus::from_db_str(raw) {
            Some(value) => Some(value.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的到货通知单状态".to_string(),
                ))
            }
        },
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, notice_number, purchase_order_id, purchase_order_number,
               supplier_id, supplier_name, warehouse_id, warehouse_name,
               expected_arrival_date, actual_arrival_date, status,
               total_quantity::float8, inspection_required, remarks, created_at, updated_at
        FROM scm.incoming_notices
        WHERE ($1::text IS NULL OR notice_number ILIKE $1 OR supplier_name ILIKE $1
               OR purchase_order_number ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND tenant_id = $5::uuid
          AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "scm",
                r#"
                SELECT COUNT(*) FROM scm.incoming_notices
                WHERE ($1::text IS NULL OR notice_number ILIKE $1 OR supplier_name ILIKE $1
                       OR purchase_order_number ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND tenant_id = $3::uuid
                  AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(tenant_bind)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);
            let items_json: Vec<serde_json::Value> = items.iter().map(notice_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    // T44：同上，补 items 别名
                    "items": &items_json,
                    "notices": &items_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取到货通知单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取到货通知单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取到货通知单列表失败".to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateIncomingNoticeRequest {
    pub purchase_order_id: Option<Uuid>,
    pub purchase_order_number: Option<String>,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub expected_arrival_date: Option<chrono::NaiveDate>,
    /// 到货数量；关联采购订单可省略，缺省时按订单明细数量合计
    pub total_quantity: Option<f64>,
    pub inspection_required: Option<bool>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:incoming-notice:write"])),
    path = "/incoming-notices",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn create_notice(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateIncomingNoticeRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-notice:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();
    // 秒级时戳在"连续建单"时会撞唯一约束，补 3 位毫秒
    let notice_number = format!("ASN{}", now.format("%Y%m%d%H%M%S%.3f"));
    let inspection_required = req.inspection_required.unwrap_or(true);

    // 关联采购订单时，单号 / 供应商 / 到货数量由订单派生，
    // 避免手填文本与真实订单脱节（后续收货、检验、对账都要靠 purchase_order_id 关联）
    let mut purchase_order_number = req.purchase_order_number.clone();
    let mut supplier_id = req.supplier_id;
    let mut supplier_name = req.supplier_name.clone();
    let mut total_quantity = req.total_quantity;

    if let Some(po_id) = req.purchase_order_id {
        let po = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT po.po_no,
                   po.supplier_id,
                   s.name AS supplier_name,
                   COALESCE((
                       SELECT SUM(poi.quantity) FROM scm.purchase_order_items poi
                       WHERE poi.order_id = po.id AND poi.deleted_at IS NULL
                   ), 0)::float8 AS total_qty
            FROM scm.purchase_orders po
            LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.tenant_id = po.tenant_id
            WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
            "#
        ))
        .bind(po_id)
        .bind(tenant_bind)
        .fetch_optional(&mut scope)
        .await;

        match po {
            Ok(Some(row)) => {
                if purchase_order_number.as_deref().unwrap_or("").is_empty() {
                    purchase_order_number = row.try_get::<String, _>("po_no").ok();
                }
                if supplier_id.is_none() {
                    supplier_id = row.try_get::<Option<Uuid>, _>("supplier_id").ok().flatten();
                }
                if supplier_name.as_deref().unwrap_or("").is_empty() {
                    supplier_name = row
                        .try_get::<Option<String>, _>("supplier_name")
                        .ok()
                        .flatten();
                }
                if total_quantity.is_none() {
                    let qty = row.try_get::<f64, _>("total_qty").unwrap_or(0.0);
                    if qty > 0.0 {
                        total_quantity = Some(qty);
                    }
                }
            }
            Ok(None) => {
                return ApiResponse::from(TopemsError::ResourceNotFound(
                    "关联的采购订单不存在".to_string(),
                ))
            }
            Err(e) => {
                tracing::error!("查询采购订单失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询采购订单失败".to_string()));
            }
        }
    }

    let total_quantity = match total_quantity {
        Some(qty) if qty >= 0.0 => qty,
        Some(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "到货数量不能为负数".to_string(),
            ))
        }
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "请填写到货数量，或关联一张有明细的采购订单".to_string(),
            ))
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.incoming_notices 
        (id, notice_number, purchase_order_id, purchase_order_number,
         supplier_id, supplier_name, warehouse_id, warehouse_name,
         expected_arrival_date, status, total_quantity, inspection_required,
         remarks, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $16, $10, $11, $12, $13, $14, $15)
        RETURNING id, notice_number, purchase_order_id, purchase_order_number,
                  supplier_id, supplier_name, warehouse_id, warehouse_name,
                  expected_arrival_date, actual_arrival_date, status,
                  total_quantity::float8, inspection_required, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&notice_number)
    .bind(req.purchase_order_id)
    .bind(&purchase_order_number)
    .bind(supplier_id)
    .bind(&supplier_name)
    .bind(req.warehouse_id)
    .bind(&req.warehouse_name)
    .bind(req.expected_arrival_date)
    .bind(total_quantity)
    .bind(inspection_required)
    .bind(&req.remarks)
    .bind(now.naive_utc())
    .bind(now.naive_utc())
    .bind(tenant_bind)
    .bind(IncomingNoticeStatus::DEFAULT.as_db_str())
    .fetch_one(&mut scope)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(notice_row_to_json(row), "到货通知单创建成功"),
            "success",
            None,
            Some(notice_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("创建到货通知单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建到货通知单失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "incoming_notice".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-notice:read"])),
    path = "/incoming-notices/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-notice"
)]
pub async fn get_notice(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-notice:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, notice_number, purchase_order_id, purchase_order_number,
               supplier_id, supplier_name, warehouse_id, warehouse_name,
               expected_arrival_date, actual_arrival_date, status,
               total_quantity::float8, inspection_required, remarks, created_at, updated_at
        FROM scm.incoming_notices WHERE id = $1 AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(notice_row_to_json(&row), "获取到货通知单详情成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "到货通知单不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取到货通知单详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取到货通知单详情失败".to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateIncomingNoticeRequest {
    pub status: Option<String>,
    pub actual_arrival_date: Option<chrono::NaiveDate>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:incoming-notice:write"])),
    path = "/incoming-notices/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn update_notice(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateIncomingNoticeRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-notice:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let status_bind = match req.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match IncomingNoticeStatus::from_db_str(raw) {
            Some(value) => Some(value.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的到货通知单状态".to_string(),
                ))
            }
        },
    };
    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, notice_number, status, actual_arrival_date, remarks
        FROM scm.incoming_notices WHERE id = $1 AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(e) => e,
        Err(_) => {
            return ApiResponse::from(TopemsError::Internal("查询到货通知单失败".to_string()))
        }
    };
    if existing.is_none() {
        return ApiResponse::from(TopemsError::ResourceNotFound(
            "到货通知单不存在".to_string(),
        ));
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_notices SET
            status = COALESCE($2, status),
            actual_arrival_date = COALESCE($3::timestamptz, actual_arrival_date),
            remarks = CASE 
                WHEN remarks IS NOT NULL AND $4::text IS NOT NULL THEN remarks || ' | ' || $4::text
                ELSE COALESCE(remarks, $4::text)
            END,
            updated_at = $5
        WHERE id = $1 AND tenant_id = $6::uuid
        RETURNING id, notice_number, purchase_order_id, purchase_order_number,
                  supplier_id, supplier_name, warehouse_id, warehouse_name,
                  expected_arrival_date, actual_arrival_date, status,
                  total_quantity::float8, inspection_required, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(status_bind)
    .bind(req.actual_arrival_date)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(notice_row_to_json(row), "到货通知单更新成功"),
            "success",
            None,
            Some(notice_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("更新到货通知单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("更新到货通知单失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "update".to_string(),
        "incoming_notice".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:incoming-notice:write"])),
    path = "/incoming-notices/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found")
    ),
    tag = "SCM"
)]
pub async fn delete_notice(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-notice:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status FROM scm.incoming_notices
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "到货通知单不存在".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("查询到货通知单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询到货通知单失败".to_string()));
        }
    };

    let status: String = existing.try_get("status").unwrap_or_default();
    if status == IncomingNoticeStatus::Arrived.as_db_str() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已到货的到货通知单不能删除".to_string(),
        ));
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_notices
        SET deleted_at = $3, updated_at = $3
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .bind(now)
    .execute(&mut scope)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(done) if done.rows_affected() > 0 => (
            ApiResponse::success(serde_json::json!({ "id": id }), "到货通知单删除成功"),
            "success",
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "到货通知单不存在".to_string(),
            )),
            "error",
            Some("rows_affected=0".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除到货通知单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除到货通知单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "delete".to_string(),
        "incoming_notice".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        Some(serde_json::json!({ "id": id })),
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-inspection:read"])),
    path = "/incoming-inspections",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn list_inspections(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match IncomingInspectionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的来料检验状态".to_string(),
                ))
            }
        },
    };

    let result = sqlx::query(
        only_own_schema_query!("scm", r#"
        SELECT id, inspection_number, notice_id, notice_number,
               material_code, material_name, specification, unit,
               batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
               sampling_quantity::float8, inspection_result,
               status, inspection_items, remarks, created_at, updated_at,
               inbound_order_id, inbound_order_number, inbound_at,
               disposition_type, disposition_reason, disposition_at
        FROM scm.incoming_inspections
        WHERE ($1::text IS NULL OR inspection_number ILIKE $1 OR material_name ILIKE $1 OR material_code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND tenant_id = $5::uuid
          AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#),
    )
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                only_own_schema_query!("scm", r#"
                SELECT COUNT(*) FROM scm.incoming_inspections
                WHERE ($1::text IS NULL OR inspection_number ILIKE $1 OR material_name ILIKE $1 OR material_code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND tenant_id = $3::uuid
                  AND deleted_at IS NULL
                "#),
            )
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(tenant_bind)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);
            let items_json: Vec<serde_json::Value> =
                items.iter().map(inspection_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    "inspections": items_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取检验记录列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取检验记录列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取检验记录列表失败".to_string()))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateInspectionRequest {
    pub notice_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub batch_number: Option<String>,
    pub inspected_quantity: f64,
    pub sampling_quantity: Option<f64>,
    pub inspection_items: Option<serde_json::Value>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn create_inspection(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateInspectionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();
    // 同上：秒级时戳连续建单会撞唯一约束，补 3 位毫秒
    let inspection_number = format!("IQC{}", now.format("%Y%m%d%H%M%S%.3f"));

    let notice_info = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT notice_number FROM scm.incoming_notices WHERE id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(req.notice_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let notice_number: Option<String> = notice_info
        .ok()
        .flatten()
        .and_then(|row| row.try_get("notice_number").ok());

    let result = sqlx::query(
        only_own_schema_query!("scm", r#"
        INSERT INTO scm.incoming_inspections 
        (id, inspection_number, notice_id, notice_number,
         material_code, material_name, specification, unit,
         batch_number, inspected_quantity, passed_quantity, failed_quantity,
         sampling_quantity, inspection_result, status, inspection_items,
         remarks, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0, 0, COALESCE($11::numeric, $10), $12, 'pending', COALESCE($13, '{}'::jsonb), $14, $15, $16, $17)
        RETURNING id, inspection_number, notice_id, notice_number,
                  material_code, material_name, specification, unit,
                  batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
                  sampling_quantity::float8, inspection_result,
                  status, inspection_items, remarks, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&inspection_number)
    .bind(req.notice_id)
    .bind(&notice_number)
    .bind(&req.material_code)
    .bind(&req.material_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(&req.batch_number)
    .bind(req.inspected_quantity)
    .bind(req.sampling_quantity)
    .bind(IncomingInspectionStatus::DEFAULT.as_db_str())
    .bind(&req.inspection_items)
    .bind(&req.remarks)
    .bind(now.naive_utc())
    .bind(now.naive_utc())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(inspection_row_to_json(row), "检验记录创建成功"),
            "success",
            None,
            Some(inspection_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("创建检验记录失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建检验记录失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "incoming_inspection".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-inspection:read"])),
    path = "/incoming-inspections/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn get_inspection(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, inspection_number, notice_id, notice_number,
               material_code, material_name, specification, unit,
               batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
               sampling_quantity::float8, inspection_result,
               status, inspection_items, remarks, created_at, updated_at,
               inbound_order_id, inbound_order_number, inbound_at,
               disposition_type, disposition_reason, disposition_at
        FROM scm.incoming_inspections WHERE id = $1 AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(inspection_row_to_json(&row), "获取检验记录详情成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string())),
        Err(e) => {
            tracing::error!("获取检验记录详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取检验记录详情失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn delete_inspection(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status FROM scm.incoming_inspections
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询检验记录失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询检验记录失败".to_string()));
        }
    };

    // 已出检验结论（合格/不合格）的记录不允许删除，避免抹掉质量追溯
    let status: String = existing.try_get("status").unwrap_or_default();
    if matches!(
        status.as_str(),
        "passed" | "failed" | "rejected" | "qualified"
    ) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已出检验结论的检验单不能删除".to_string(),
        ));
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_inspections
        SET deleted_at = $3, updated_at = $3
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .bind(now)
    .execute(&mut scope)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(done) if done.rows_affected() > 0 => (
            ApiResponse::success(serde_json::json!({ "id": id }), "检验单删除成功"),
            "success",
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string())),
            "error",
            Some("rows_affected=0".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除检验单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除检验单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "delete".to_string(),
        "incoming_inspection".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        Some(serde_json::json!({ "id": id })),
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateInspectionRequest {
    pub passed_quantity: Option<f64>,
    pub failed_quantity: Option<f64>,
    pub inspection_items: Option<serde_json::Value>,
    pub remarks: Option<String>,
    pub status: Option<String>,
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn update_inspection(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateInspectionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let status = match req.status.as_deref() {
        None | Some("") => None,
        Some(raw) => match IncomingInspectionStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的来料检验状态".to_string(),
                ))
            }
        },
    };
    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, status, passed_quantity::float8 AS passed_quantity, \
                failed_quantity::float8 AS failed_quantity, \
                disposition_type, inbound_order_number \
         FROM scm.incoming_inspections WHERE id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(e) => e,
        Err(_) => return ApiResponse::from(TopemsError::Internal("查询检验记录失败".to_string())),
    };
    let Some(existing) = existing else {
        return ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string()));
    };

    // 已经入库/已经处置的单据，数量就是库存凭证：改数会让检验单和库存对不上
    let locked_by_stock = existing
        .try_get::<Option<String>, _>("inbound_order_number")
        .ok()
        .flatten()
        .is_some()
        || existing
            .try_get::<Option<String>, _>("disposition_type")
            .ok()
            .flatten()
            .is_some();
    if locked_by_stock {
        let old_passed: f64 = existing.try_get("passed_quantity").unwrap_or(0.0);
        let old_failed: f64 = existing.try_get("failed_quantity").unwrap_or(0.0);
        let passed_changed = req
            .passed_quantity
            .map(|v| (v - old_passed).abs() > 1e-6)
            .unwrap_or(false);
        let failed_changed = req
            .failed_quantity
            .map(|v| (v - old_failed).abs() > 1e-6)
            .unwrap_or(false);
        if passed_changed || failed_changed {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该检验单已入库或已处置，数量已落账，不能直接改；请通过退货/让步流程调整"
                    .to_string(),
            ));
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_inspections SET
            passed_quantity = COALESCE($2, passed_quantity),
            failed_quantity = COALESCE($3, failed_quantity),
            inspection_items = COALESCE($4, inspection_items),
            remarks = CASE 
                WHEN remarks IS NOT NULL AND $5::text IS NOT NULL THEN remarks || ' | ' || $5::text
                ELSE COALESCE(remarks, $5::text)
            END,
            status = COALESCE($8, status),
            updated_at = $6
        WHERE id = $1 AND tenant_id = $7::uuid
        RETURNING id, inspection_number, notice_id, notice_number,
                  material_code, material_name, specification, unit,
                  batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
                  sampling_quantity::float8, inspection_result,
                  status, inspection_items, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(req.passed_quantity)
    .bind(req.failed_quantity)
    .bind(&req.inspection_items)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant_bind)
    .bind(status)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(inspection_row_to_json(row), "检验记录更新成功"),
            "success",
            None,
            Some(inspection_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("更新检验记录失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("更新检验记录失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "update".to_string(),
        "incoming_inspection".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InspectionResultRequest {
    pub passed_quantity: f64,
    pub failed_quantity: Option<f64>,
    pub inspector_name: Option<String>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections/{id}/pass",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn inspection_pass(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<InspectionResultRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, status, inspected_quantity::float8 FROM scm.incoming_inspections WHERE id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询检验记录失败", e)),
    };

    let status: String = match existing.try_get("status") {
        Ok(status) => status,
        Err(e) => {
            tracing::error!("解析检验记录状态失败: inspection_id={}, err={}", id, e);
            return ApiResponse::from(TopemsError::internal("解析检验记录状态失败", e));
        }
    };
    if status == "passed" || status == "failed" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "检验记录已完成，无法重复操作".to_string(),
        ));
    }

    let failed_qty = req.failed_quantity.unwrap_or_else(|| {
        let inspected: f64 = existing.try_get("inspected_quantity").unwrap_or(0.0);
        (inspected - req.passed_quantity).max(0.0)
    });

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_inspections SET
            status = $7,
            inspection_result = 'pass',
            passed_quantity = $2,
            failed_quantity = $3,
            remarks = CASE 
                WHEN remarks IS NOT NULL THEN remarks || ' | 检验合格'
                ELSE '检验合格'
            END || CASE WHEN $4::text IS NOT NULL THEN ': ' || $4::text ELSE '' END,
            updated_at = $5
        WHERE id = $1 AND tenant_id = $6::uuid
        RETURNING id, inspection_number, notice_id, notice_number,
                  material_code, material_name, specification, unit,
                  batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
                  sampling_quantity::float8, inspection_result,
                  status, inspection_items, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(req.passed_quantity)
    .bind(failed_qty)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant_bind)
    .bind(IncomingInspectionStatus::Passed.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(inspection_row_to_json(row), "检验合格处理成功"),
            "success",
            None,
            Some(inspection_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("检验合格处理失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("检验合格处理失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    // 补发单：检验合格即闭环，回填实收数量（与检验同一事务提交）
    if let Ok(row) = &result {
        let notice_id: Option<Uuid> = row.try_get("notice_id").ok().flatten();
        let passed: f64 = row.try_get("passed_quantity").unwrap_or(0.0);
        if let Some(notice_id) = notice_id {
            if let Some(number) = crate::modules::return_followup_closure::close_by_notice_conn(
                &mut **txn,
                tenant_bind,
                notice_id,
                passed,
                Utc::now(),
            )
            .await
            {
                tracing::info!("检验合格，补发处置已闭环: {} 实收 {}", number, passed);
            }
        }
    }

    log_audit_event(
        &state.system_pool,
        "pass".to_string(),
        "incoming_inspection".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn inspection_fail(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<InspectionResultRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now().naive_utc();

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, status, inspected_quantity::float8 FROM scm.incoming_inspections WHERE id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询检验记录失败", e)),
    };

    let status: String = match existing.try_get("status") {
        Ok(status) => status,
        Err(e) => {
            tracing::error!("解析检验记录状态失败: inspection_id={}, err={}", id, e);
            return ApiResponse::from(TopemsError::internal("解析检验记录状态失败", e));
        }
    };
    if status == "passed" || status == "failed" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "检验记录已完成，无法重复操作".to_string(),
        ));
    }

    let passed_qty = req.passed_quantity;
    let failed_qty = req.failed_quantity.unwrap_or_else(|| {
        let inspected: f64 = existing.try_get("inspected_quantity").unwrap_or(0.0);
        (inspected - passed_qty).max(0.0)
    });

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_inspections SET
            status = $7,
            inspection_result = 'fail',
            passed_quantity = $2,
            failed_quantity = $3,
            remarks = CASE 
                WHEN remarks IS NOT NULL THEN remarks || ' | 检验不合格'
                ELSE '检验不合格'
            END || CASE WHEN $4::text IS NOT NULL THEN ': ' || $4::text ELSE '' END,
            updated_at = $5
        WHERE id = $1 AND tenant_id = $6::uuid
        RETURNING id, inspection_number, notice_id, notice_number,
                  material_code, material_name, specification, unit,
                  batch_number, inspected_quantity::float8, passed_quantity::float8, failed_quantity::float8,
                  sampling_quantity::float8, inspection_result,
                  status, inspection_items, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(passed_qty)
    .bind(failed_qty)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant_bind)
    .bind(IncomingInspectionStatus::Failed.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(inspection_row_to_json(row), "检验不合格处理成功"),
            "success",
            None,
            Some(inspection_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("检验不合格处理失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("检验不合格处理失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.system_pool,
        "fail".to_string(),
        "incoming_inspection".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    response
}

// =============================================================================
// Inspection Records (检验记录明细)
// =============================================================================

/// 检验记录行转 JSON
fn inspection_record_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "inspection_id": row.try_get::<Uuid, _>("inspection_id").ok(),
        "item_code": row.try_get::<Option<String>, _>("item_code").ok().flatten(),
        "item_name": row.try_get::<String, _>("item_name").ok(),
        "specification": row.try_get::<Option<String>, _>("specification").ok().flatten(),
        "unit": row.try_get::<Option<String>, _>("unit").ok().flatten(),
        "batch_no": row.try_get::<Option<String>, _>("batch_no").ok().flatten(),
        "quantity": row.try_get::<Option<f64>, _>("quantity").ok().flatten(),
        "samplesize": row.try_get::<Option<f64>, _>("samplesize").ok().flatten(),
        "inspectionitems": row.try_get::<Option<String>, _>("inspectionitems").ok().flatten(),
        "inspection_method": row.try_get::<Option<String>, _>("inspection_method").ok().flatten(),
        "inspection_standard": row.try_get::<Option<String>, _>("inspection_standard").ok().flatten(),
        "result": row.try_get::<String, _>("result").ok(),
        "defect_details": row.try_get::<Option<String>, _>("defect_details").ok().flatten(),
        "created_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
        "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
    })
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateInspectionRecordRequest {
    pub item_code: Option<String>,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub quantity: Option<f64>,
    pub samplesize: Option<f64>,
    pub inspectionitems: Option<String>,
    pub inspection_method: Option<String>,
    pub inspection_standard: Option<String>,
    pub result: String,
    pub defect_details: Option<String>,
}

/// GET /incoming-inspections/{id}/records — 列出检验单的检验记录明细
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-inspection:read"])),
    path = "/incoming-inspections/{id}/records",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/incoming-inspection"
)]
pub async fn list_inspection_records(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, inspection_id, item_code, item_name, specification, unit,
               batch_no, quantity::float8, samplesize::float8, inspectionitems, inspection_method,
               inspection_standard, result, defect_details, created_at, updated_at
        FROM scm.inspection_records
        WHERE inspection_id = $1 AND tenant_id = $2::uuid
        ORDER BY created_at DESC
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let records: Vec<serde_json::Value> =
                rows.iter().map(inspection_record_row_to_json).collect();
            ApiResponse::success(
                serde_json::json!({
                    "inspection_id": id,
                    "records": records,
                    "total": records.len(),
                }),
                "获取检验记录明细成功",
            )
        }
        Err(e) => {
            tracing::error!("获取检验记录明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取检验记录明细失败".to_string()))
        }
    }
}

/// POST /incoming-inspections/{id}/records — 创建检验记录明细
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/incoming-inspections/{id}/records",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
pub async fn create_inspection_record(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateInspectionRecordRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let tenant_id = tenant_bind;

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.inspection_records
            (tenant_id, inspection_id, item_code, item_name, specification, unit,
             batch_no, quantity, samplesize, inspectionitems, inspection_method,
             inspection_standard, result, defect_details)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, COALESCE($9, 0), $10, $11, $12, $13, $14)
        RETURNING id, inspection_id, item_code, item_name, specification, unit,
                  batch_no, quantity::float8, samplesize::float8, inspectionitems, inspection_method,
                  inspection_standard, result, defect_details, created_at, updated_at
        "#
    ))
    .bind(tenant_id)
    .bind(id)
    .bind(req.item_code)
    .bind(&req.item_name)
    .bind(req.specification)
    .bind(req.unit)
    .bind(req.batch_no)
    .bind(req.quantity)
    .bind(req.samplesize)
    .bind(req.inspectionitems)
    .bind(req.inspection_method)
    .bind(req.inspection_standard)
    .bind(&req.result)
    .bind(req.defect_details)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("提交事务失败: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            let record = inspection_record_row_to_json(&row);
            ApiResponse::success(record, "创建检验记录明细成功")
        }
        Err(e) => {
            tracing::error!("创建检验记录明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建检验记录明细失败".to_string()))
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateInspectionRecordRequest {
    pub item_code: Option<String>,
    pub item_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub quantity: Option<f64>,
    pub samplesize: Option<f64>,
    pub inspectionitems: Option<String>,
    pub inspection_method: Option<String>,
    pub inspection_standard: Option<String>,
    pub result: Option<String>,
    pub defect_details: Option<String>,
}

/// 单条检验记录明细查询（契约 inspectionRecord.ts: GET /inspection-records/{id}）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:incoming-inspection:read"])),
    path = "/inspection-records/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
pub async fn get_inspection_record(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, inspection_id, item_code, item_name, specification, unit,
               batch_no, quantity::float8, samplesize::float8, inspectionitems, inspection_method,
               inspection_standard, result, defect_details, created_at, updated_at
        FROM scm.inspection_records
        WHERE id = $1 AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => {
            ApiResponse::success(inspection_record_row_to_json(&row), "获取检验记录明细成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "检验记录明细不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取检验记录明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取检验记录明细失败".to_string()))
        }
    }
}

/// 检验记录明细更新（契约 inspectionRecord.ts: PUT /inspection-records/{id}）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/inspection-records/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
pub async fn update_inspection_record(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateInspectionRecordRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.inspection_records SET
            item_code = COALESCE($2, item_code),
            item_name = COALESCE($3, item_name),
            specification = $4,
            unit = $5,
            batch_no = $6,
            quantity = COALESCE($7, quantity),
            samplesize = COALESCE($8, samplesize),
            inspectionitems = $9,
            inspection_method = $10,
            inspection_standard = $11,
            result = COALESCE($12, result),
            defect_details = $13,
            updated_at = NOW()
        WHERE id = $1 AND tenant_id = $14::uuid
        RETURNING id, inspection_id, item_code, item_name, specification, unit,
                  batch_no, quantity::float8, samplesize::float8, inspectionitems, inspection_method,
                  inspection_standard, result, defect_details, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&req.item_code)
    .bind(&req.item_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(&req.batch_no)
    .bind(req.quantity)
    .bind(req.samplesize)
    .bind(&req.inspectionitems)
    .bind(&req.inspection_method)
    .bind(&req.inspection_standard)
    .bind(&req.result)
    .bind(&req.defect_details)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("提交事务失败: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(inspection_record_row_to_json(&row), "更新检验记录明细成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "检验记录明细不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("更新检验记录明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新检验记录明细失败".to_string()))
        }
    }
}

/// 检验记录明细删除（契约 inspectionRecord.ts: DELETE /inspection-records/{id}）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:incoming-inspection:write"])),
    path = "/inspection-records/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
pub async fn delete_inspection_record(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:incoming-inspection:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        DELETE FROM scm.inspection_records
        WHERE id = $1 AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("提交事务失败: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(serde_json::json!({"id": id}), "删除检验记录明细成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound(
            "检验记录明细不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("删除检验记录明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除检验记录明细失败".to_string()))
        }
    }
}
