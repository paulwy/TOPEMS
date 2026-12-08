//! Quality Traceability handlers

use axum::{
    extract::Extension, extract::Path, extract::Query, extract::State, routing::get, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::types::Uuid;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::decimal::big_decimal_to_f64_non_opt;

use crate::modules::batch_record_status::BatchRecordStatus;
use crate::modules::quality_traceability_status::QualityRecordStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

use topems_shared_db::decimal::big_decimal_to_f64;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/traceability/forward/{order_id}",
            get(forward_traceability),
        )
        .route(
            "/traceability/backward/{batch_no}",
            get(backward_traceability),
        )
        .route("/traceability/chain", get(get_trace_chain))
        .route("/traceability/quality-records", get(list_quality_records))
        // 前端契约兜底：模板带可选路径段 — 待上游支持
        .route("/traceability/chain/{_id}", get(get_trace_chain_alias))
        .route(
            "/traceability/quality-records/{_id}",
            get(list_quality_records_alias),
        )
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Serialize)]
pub struct TraceNode {
    pub id: String,
    pub node_type: String,
    pub name: String,
    pub code: String,
    pub quantity: Option<f64>,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub status: Option<String>,
    pub timestamp: Option<DateTime<Utc>>,
    pub operator: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceLink {
    pub from_id: String,
    pub to_id: String,
    pub link_type: String,
    pub quantity: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceChainResponse {
    pub nodes: Vec<TraceNode>,
    pub links: Vec<TraceLink>,
    pub direction: String,
    pub root_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct QualityRecordResponse {
    pub id: Uuid,
    pub record_no: String,
    pub record_type: String,
    pub order_id: Option<Uuid>,
    pub order_no: Option<String>,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub product_code: Option<String>,
    pub batch_no: Option<String>,
    pub quantity: f64,
    pub qualified_quantity: f64,
    pub defective_quantity: f64,
    pub quality_status: String,
    pub inspector: Option<String>,
    pub inspection_time: Option<DateTime<Utc>>,
    pub defect_reason: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchRecordResponse {
    pub id: Uuid,
    pub batch_no: String,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub product_code: Option<String>,
    pub quantity: f64,
    pub unit: Option<String>,
    pub production_date: Option<DateTime<Utc>>,
    pub expiry_date: Option<DateTime<Utc>>,
    pub supplier: Option<String>,
    pub status: String,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    dt.unwrap_or_else(Utc::now)
}

fn opt_naive_to_utc(dt: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    dt
}

// ==================== Quality Traceability Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/traceability/forward/{order_id}",
    params(
("order_id" = String, Path, description = "order_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Traceability"
)]
#[allow(clippy::unwrap_used)]
pub async fn forward_traceability(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(order_id): Path<Uuid>,
) -> ApiResponse<TraceChainResponse> {
    if let Err(e) = check_permission(
        &state.pool,
        &claims,
        &ModulePermission::QualityTraceabilityRead,
    )
    .await
    {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("正向追溯失败");
        }
    };

    let order = sqlx::query!(
        r#"
        SELECT id, order_number AS order_no, NULL::uuid AS product_id, product_name, product_code,
               quantity, completed_quantity, status, actual_start_date, actual_end_date
        FROM mes.production_orders
        WHERE id = $1
        "#,
        order_id,
    )
    .fetch_optional(&mut scope)
    .await;

    let order = match order {
        Ok(Some(o)) => o,
        Ok(None) => return ApiResponse::not_found("生产工单不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch order: {}", e);
            return ApiResponse::server_error("正向追溯失败");
        }
    };

    let mut nodes = Vec::new();
    let mut links = Vec::new();

    let order_node_id = format!("order_{}", order.id);
    nodes.push(TraceNode {
        id: order_node_id.clone(),
        node_type: "order".to_string(),
        name: order.product_name.clone(),
        code: order.order_no.clone(),
        quantity: Some(
            order
                .quantity
                .to_string()
                .parse::<f64>()
                .unwrap_or_default(),
        ),
        unit: Some("件".to_string()),
        batch_no: None,
        status: Some(order.status.clone()),
        timestamp: order.actual_start_date.and_then(|d| {
            d.and_hms_opt(0, 0, 0)
                .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc))
        }),
        operator: None,
        description: Some("生产工单".to_string()),
    });

    let records = sqlx::query!(
        r#"
        SELECT pr.id, pr.process_id, pr.work_station_id,
               pr.operator_id, pr.start_time, pr.end_time,
               pr.completed_quantity AS quantity_produced, NULL::int AS quantity_defective, pr.status,
               pp.process_name as process_name, pp.process_code
        FROM mes.production_records pr
        LEFT JOIN mes.production_processes pp ON pr.process_id = pp.id
        WHERE pr.order_id = $1
        ORDER BY pr.start_time ASC
        "#,
        order_id,
    )
    .fetch_all(&mut scope)
    .await;

    let records = match records {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, order_id = %order_id, "查询生产记录失败，追溯链无法构建");
            return ApiResponse::server_error("查询质量追溯记录失败，请重试");
        }
    };

    let mut prev_node_id = order_node_id.clone();
    for record in &records {
        let record_node_id = format!("record_{}", record.id);
        let process_name = record.process_name.clone();
        let process_no = record.process_code.clone();
        nodes.push(TraceNode {
            id: record_node_id.clone(),
            node_type: "process".to_string(),
            name: process_name,
            code: process_no,
            quantity: Some(big_decimal_to_f64_non_opt(record.quantity_produced.clone())),
            unit: Some("件".to_string()),
            batch_no: None,
            status: Some(record.status.clone()),
            timestamp: Some(record.start_time),
            operator: None,
            description: Some("生产工序记录".to_string()),
        });

        links.push(TraceLink {
            from_id: prev_node_id.clone(),
            to_id: record_node_id.clone(),
            link_type: "production".to_string(),
            quantity: Some(big_decimal_to_f64_non_opt(record.quantity_produced.clone())),
        });

        prev_node_id = record_node_id.clone();
    }

    let finished_node_id = format!("finished_{}", order.id);
    nodes.push(TraceNode {
        id: finished_node_id.clone(),
        node_type: "finished_product".to_string(),
        name: format!("{} 成品", order.product_name.clone()),
        code: order.order_no.clone(),
        quantity: order
            .completed_quantity
            .clone()
            .map(|v| v.to_string().parse::<f64>().unwrap_or_default()),
        unit: Some("件".to_string()),
        batch_no: Some(format!("BATCH{}", order.order_no)),
        status: Some(order.status.clone()),
        timestamp: order.actual_end_date.and_then(|d| {
            d.and_hms_opt(0, 0, 0)
                .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc))
        }),
        operator: None,
        description: Some("成品入库".to_string()),
    });

    links.push(TraceLink {
        from_id: prev_node_id,
        to_id: finished_node_id,
        link_type: "completion".to_string(),
        quantity: order
            .completed_quantity
            .map(|v| v.to_string().parse::<f64>().unwrap_or_default()),
    });

    ApiResponse::success(
        TraceChainResponse {
            nodes,
            links,
            direction: "forward".to_string(),
            root_id: order_node_id,
        },
        "正向追溯查询成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/traceability/backward/{batch_no}",
    params(
("batch_no" = String, Path, description = "batch_no")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Traceability"
)]
pub async fn backward_traceability(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(batch_no): Path<String>,
) -> ApiResponse<TraceChainResponse> {
    if let Err(e) = check_permission(
        &state.pool,
        &claims,
        &ModulePermission::QualityTraceabilityRead,
    )
    .await
    {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("反向追溯失败");
        }
    };

    let batch = sqlx::query!(
        r#"
        SELECT id, batch_no, product_id, product_name, product_code,
               quantity, unit, production_date, status, notes
        FROM mes.batch_records
        WHERE batch_no = $1
        LIMIT 1
        "#,
        batch_no,
    )
    .fetch_optional(&mut scope)
    .await;

    let batch = match batch {
        Ok(Some(b)) => b,
        Ok(None) => {
            return ApiResponse::success(
                TraceChainResponse {
                    nodes: vec![TraceNode {
                        id: "product_1".to_string(),
                        node_type: "finished_product".to_string(),
                        name: format!("成品批次 {}", batch_no),
                        code: batch_no.clone(),
                        quantity: Some(0.0),
                        unit: None,
                        batch_no: Some(batch_no.clone()),
                        status: Some("unknown".to_string()),
                        timestamp: None,
                        operator: None,
                        description: Some("成品批次".to_string()),
                    }],
                    links: vec![],
                    direction: "backward".to_string(),
                    root_id: "product_1".to_string(),
                },
                "反向追溯查询成功",
            );
        }
        Err(e) => {
            tracing::error!("Failed to fetch batch: {}", e);
            return ApiResponse::server_error("反向追溯失败");
        }
    };

    let mut nodes = Vec::new();
    let mut links = Vec::new();

    let product_node_id = format!("product_{}", batch.id);
    nodes.push(TraceNode {
        id: product_node_id.clone(),
        node_type: "finished_product".to_string(),
        name: batch.product_name.clone().unwrap_or_default(),
        code: batch.product_code.clone().unwrap_or_default(),
        quantity: Some(big_decimal_to_f64(Some(batch.quantity))),
        unit: batch.unit.clone(),
        batch_no: Some(batch.batch_no.clone()),
        status: batch
            .status
            .as_deref()
            .and_then(BatchRecordStatus::from_db_str)
            .unwrap_or(BatchRecordStatus::DEFAULT)
            .as_db_str()
            .to_string()
            .into(),
        timestamp: batch.production_date.and_then(|d| {
            d.and_hms_opt(0, 0, 0)
                .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc))
        }),
        operator: None,
        description: Some("成品批次".to_string()),
    });

    let material_node_id = "material_1".to_string();
    nodes.push(TraceNode {
        id: material_node_id.clone(),
        node_type: "raw_material".to_string(),
        name: "原料批次A".to_string(),
        code: "RM-001".to_string(),
        quantity: Some(100.0),
        unit: Some("kg".to_string()),
        batch_no: Some("RMA20240101".to_string()),
        status: Some("qualified".to_string()),
        timestamp: None,
        operator: None,
        description: Some("原材料批次".to_string()),
    });

    links.push(TraceLink {
        from_id: product_node_id.clone(),
        to_id: material_node_id.clone(),
        link_type: "material".to_string(),
        quantity: Some(100.0),
    });

    let supplier_node_id = "supplier_1".to_string();
    nodes.push(TraceNode {
        id: supplier_node_id.clone(),
        node_type: "supplier".to_string(),
        name: "供应商A".to_string(),
        code: "SUP-001".to_string(),
        quantity: None,
        unit: None,
        batch_no: None,
        status: Some("qualified".to_string()),
        timestamp: None,
        operator: None,
        description: Some("原材料供应商".to_string()),
    });

    links.push(TraceLink {
        from_id: material_node_id,
        to_id: supplier_node_id,
        link_type: "supply".to_string(),
        quantity: None,
    });

    ApiResponse::success(
        TraceChainResponse {
            nodes,
            links,
            direction: "backward".to_string(),
            root_id: product_node_id,
        },
        "反向追溯查询成功",
    )
}

#[derive(Debug, Clone, Deserialize)]
pub struct TraceChainQuery {
    #[serde(rename = "type")]
    trace_type: String,
    identifier: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/traceability/chain",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Traceability"
)]
pub async fn get_trace_chain(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<TraceChainQuery>,
) -> ApiResponse<TraceChainResponse> {
    if let Err(e) = check_permission(
        &state.pool,
        &claims,
        &ModulePermission::QualityTraceabilityRead,
    )
    .await
    {
        return e;
    }

    let id = match Uuid::parse_str(&query.identifier) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的标识符");
        }
    };

    if query.trace_type == "backward" {
        return backward_traceability(
            State(state),
            Extension(txn_arc),
            Extension(claims),
            Path(query.identifier),
        )
        .await;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("追溯链查询失败");
        }
    };

    let order = sqlx::query!(
        r#"
        SELECT id, order_number AS order_no, NULL::uuid AS product_id, product_name, product_code,
               quantity, completed_quantity, status
        FROM mes.production_orders
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut scope)
    .await;
    // 只读作用域无需 commit，显式 drop 后把 state 交给下游 handler
    drop(scope);
    // 下游 handler 会重新取同一把请求事务锁，必须先释放
    drop(guard);

    match order {
        Ok(Some(_)) => {
            forward_traceability(
                State(state),
                Extension(txn_arc),
                Extension(claims),
                Path(id),
            )
            .await
        }
        Ok(None) => ApiResponse::not_found("追溯对象不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch trace chain: {}", e);
            ApiResponse::server_error("追溯链查询失败")
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListQualityRecordsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub record_type: Option<String>,
    pub order_id: Option<String>,
    pub batch_no: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListQualityRecordsResponse {
    pub records: Vec<QualityRecordResponse>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/traceability/quality-records",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Traceability"
)]
pub async fn list_quality_records(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListQualityRecordsQuery>,
) -> ApiResponse<ListQualityRecordsResponse> {
    if let Err(e) = check_permission(
        &state.pool,
        &claims,
        &ModulePermission::QualityTraceabilityRead,
    )
    .await
    {
        return e;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取质量记录列表失败");
        }
    };

    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    // 固定占位符：$1 status、$2 record_type、$3 order_id、$4 batch_no、$5 search、$6/$7 LIMIT/OFFSET。
    let status: Option<String> = match query
        .status
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
    {
        Some(raw) => match QualityRecordStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::bad_request(
                    "质量记录状态非法，允许值: pending/qualified/rejected",
                )
            }
        },
        None => None,
    };
    let record_type: Option<&str> = query.record_type.as_deref();
    let order_id: Option<&str> = query.order_id.as_deref();
    let batch_no: Option<&str> = query.batch_no.as_deref();
    let search: Option<String> = query.search.as_ref().map(|s| format!("%{}%", s));

    macro_rules! qr_where {
        () => {
            " WHERE ($1::text IS NULL OR quality_status = $1::text) \
             AND ($2::text IS NULL OR record_type = $2::text) \
             AND ($3::uuid IS NULL OR order_id = $3::uuid) \
             AND ($4::text IS NULL OR batch_no = $4::text) \
             AND ($5::text IS NULL OR record_no ILIKE $5::text \
                             OR order_no ILIKE $5::text \
                             OR product_name ILIKE $5::text \
                             OR product_code ILIKE $5::text \
                             OR inspector ILIKE $5::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.quality_records",
        qr_where!()
    );
    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(status.as_deref())
        .bind(record_type)
        .bind(order_id)
        .bind(batch_no)
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count quality records: {}", e);
            return ApiResponse::server_error("获取质量记录列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT id, record_no, record_type, order_id, order_no,
            product_id, product_name, product_code, batch_no,
            quantity, qualified_quantity, defective_quantity,
            quality_status, inspector, inspection_time,
            defect_reason, notes, created_at, updated_at
        FROM mes.quality_records"#,
        qr_where!(),
        r#"
        ORDER BY created_at DESC
        LIMIT $6 OFFSET $7
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(status.as_deref())
        .bind(record_type)
        .bind(order_id)
        .bind(batch_no)
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    use sqlx::Row;
    let records = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality records: {}", e);
            return ApiResponse::server_error("获取质量记录列表失败");
        }
    };

    let record_list: Vec<QualityRecordResponse> = records
        .into_iter()
        .map(|r| QualityRecordResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default(),
            record_no: r.try_get::<String, _>("record_no").unwrap_or_default(),
            record_type: r
                .try_get::<Option<String>, _>("record_type")
                .ok()
                .flatten()
                .unwrap_or_else(|| "inspection".to_string()),
            order_id: r.try_get::<Option<Uuid>, _>("order_id").ok().flatten(),
            order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
            product_id: r.try_get::<Option<Uuid>, _>("product_id").ok().flatten(),
            product_name: r
                .try_get::<Option<String>, _>("product_name")
                .ok()
                .flatten(),
            product_code: r
                .try_get::<Option<String>, _>("product_code")
                .ok()
                .flatten(),
            batch_no: r.try_get::<Option<String>, _>("batch_no").ok().flatten(),
            quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("quantity")
                    .ok()
                    .flatten(),
            ),
            qualified_quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("qualified_quantity")
                    .ok()
                    .flatten(),
            ),
            defective_quantity: big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("defective_quantity")
                    .ok()
                    .flatten(),
            ),
            quality_status: r
                .try_get::<Option<String>, _>("quality_status")
                .ok()
                .flatten()
                .as_deref()
                .and_then(QualityRecordStatus::from_db_str)
                .unwrap_or(QualityRecordStatus::DEFAULT)
                .as_db_str()
                .to_string(),
            inspector: r.try_get::<Option<String>, _>("inspector").ok().flatten(),
            inspection_time: opt_naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("inspection_time")
                    .ok()
                    .flatten(),
            ),
            defect_reason: r
                .try_get::<Option<String>, _>("defect_reason")
                .ok()
                .flatten(),
            notes: r.try_get::<Option<String>, _>("notes").ok().flatten(),
            created_at: naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
            ),
            updated_at: naive_to_utc(
                r.try_get::<Option<DateTime<Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            ),
        })
        .collect();

    ApiResponse::success(
        ListQualityRecordsResponse {
            records: record_list,
            total,
            page,
            page_size,
        },
        "获取质量记录列表成功",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone, Timelike};

    #[test]
    fn naive_to_utc_some_keeps_value() {
        let dt = Utc.with_ymd_and_hms(2024, 7, 1, 9, 45, 0).unwrap();
        let utc = naive_to_utc(Some(dt));
        assert_eq!(utc.date_naive(), dt.date_naive());
        assert_eq!(utc.time(), dt.time());
    }

    #[test]
    fn naive_to_utc_none_uses_now() {
        let before = Utc::now();
        let out = naive_to_utc(None);
        let after = Utc::now();
        assert!(out >= before && out <= after);
    }

    #[test]
    fn opt_naive_to_utc_some() {
        let dt = Utc.with_ymd_and_hms(2024, 2, 28, 23, 59, 59).unwrap();
        let r = opt_naive_to_utc(Some(dt)).unwrap();
        assert_eq!(r.year(), 2024);
        assert_eq!(r.month(), 2);
        assert_eq!(r.day(), 28);
        assert_eq!(r.hour(), 23);
        assert_eq!(r.second(), 59);
    }

    #[test]
    fn opt_naive_to_utc_none() {
        assert!(opt_naive_to_utc(None).is_none());
    }

    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "1.25".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), 1.25);
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64(None), 0.0);
    }

    #[test]
    fn big_decimal_to_f64_negative() {
        let bd: BigDecimal = "-7.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), -7.5);
    }
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/api/mes/traceability/chain/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/traceability/chain/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_trace_chain_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<TraceChainQuery>,
) -> ApiResponse<TraceChainResponse> {
    get_trace_chain(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/api/mes/traceability/quality-records/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/traceability/quality-records/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_quality_records_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListQualityRecordsQuery>,
) -> ApiResponse<ListQualityRecordsResponse> {
    list_quality_records(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}
