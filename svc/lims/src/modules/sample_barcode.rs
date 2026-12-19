use axum::{
    extract::State,
    routing::{delete, get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{types::Uuid, Postgres, QueryBuilder, Row};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::tenant::TenantContext;
use topems_shared_core::{response::ApiResponse, TopemsError};
use utoipa::ToSchema;

use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/barcodes", get(list_barcodes).post(generate_barcode))
        .route("/barcodes/stats", get(barcode_stats))
        .route("/barcodes/generate", post(generate_barcode))
        .route("/barcodes/print", post(print_barcodes_batch))
        .route(
            "/barcodes/{id}",
            get(get_barcode).put(update_barcode).delete(delete_barcode),
        )
        .route("/barcodes/{id}/print", post(print_barcode))
        .route("/barcodes/scan", post(scan_barcode))
        .route("/barcodes/types", get(get_barcode_types))
        .route("/barcodes/trace/{barcode}", get(trace_sample_by_barcode))
        .route(
            "/print-config",
            get(get_print_config).put(update_print_config),
        )
        .route("/print-config/default", get(get_default_print_config))
        .route("/rfid-tags", get(list_rfid_tags).post(create_rfid_tag))
        .route("/rfid-tags/{id}", delete(delete_rfid_tag))
        .route(
            "/rfid-tags/{tag_id}/assign/{sample_id}",
            post(assign_rfid_tag),
        )
        .route("/rfid-tags/{tag_id}/unassign", post(unassign_rfid_tag))
        .route("/rfid-tags/assign", post(assign_rfid_tag_by_body))
}

#[derive(Debug, Deserialize)]
pub struct BarcodeQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub barcode_type: Option<String>,
    pub status: Option<String>,
    pub sample_no: Option<String>,
    pub sample_id: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct BarcodeStats {
    pub total: i64,
    pub active: i64,
    pub disabled: i64,
    pub printed: i64,
    pub scanned: i64,
}

#[derive(Debug, Serialize)]
pub struct SampleBarcode {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub barcode: String,
    pub barcode_type: String,
    pub sample_id: Option<String>,
    pub sample_no: Option<String>,
    pub rfid_tag: Option<String>,
    pub print_count: i32,
    pub status: String,
    pub generated_by: Option<String>,
    pub generated_at: Option<DateTime<Utc>>,
    pub last_printed_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct CreateBarcodeRequest {
    pub barcode_type: String,
    pub sample_id: Option<String>,
    pub count: Option<i32>,
    pub custom_barcode: Option<String>,
    /// 状态码只允许 active / disabled，缺省 active
    pub status: Option<String>,
    pub rfid_tag: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBarcodeRequest {
    pub sample_id: Option<String>,
    pub rfid_tag: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BarcodeScanRequest {
    pub barcode: String,
    pub scan_type: String,
    pub operator: Option<String>,
    pub location: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BarcodeScanRecord {
    pub id: String,
    pub tenant_id: String,
    pub barcode: String,
    pub scan_type: String,
    pub sample_id: Option<String>,
    pub sample_no: Option<String>,
    pub operator: Option<String>,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub scanned_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct RfidTagQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub tag_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RfidTag {
    pub id: String,
    pub tenant_id: String,
    pub tag_id: String,
    pub tag_type: String,
    pub sample_id: Option<String>,
    pub sample_no: Option<String>,
    pub status: String,
    pub assigned_at: Option<DateTime<Utc>>,
    pub last_read_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRfidTagRequest {
    pub tag_id: String,
    pub tag_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PrintConfig {
    pub printer_name: Option<String>,
    pub label_size: Option<String>,
    pub barcode_format: Option<String>,
    pub template: Option<String>,
}

const BARCODE_TYPES: &[(&str, &str)] = &[
    ("code128", "Code 128"),
    ("code39", "Code 39"),
    ("qr", "QR Code"),
    ("ean13", "EAN-13"),
    ("upc", "UPC"),
];

/// 条码状态码（DB 列 status）：生成写 active，人工可停用为 disabled。
pub const BARCODE_STATUS_CODES: &[&str] = &["active", "disabled"];

fn normalized_filter_value(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all"))
}

fn apply_barcode_filters(qb: &mut QueryBuilder<Postgres>, query: &BarcodeQuery) {
    qb.push(" WHERE deleted_at IS NULL");

    if let Some(search) = normalized_filter_value(query.search.as_deref()) {
        let pattern = format!("%{search}%");
        qb.push(" AND (barcode ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR sample_no ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR rfid_tag ILIKE ")
            .push_bind(pattern)
            .push(")");
    }

    if let Some(status) = normalized_filter_value(query.status.as_deref()) {
        qb.push(" AND status = ").push_bind(status);
    }

    if let Some(barcode_type) = normalized_filter_value(query.barcode_type.as_deref()) {
        qb.push(" AND barcode_type = ").push_bind(barcode_type);
    }

    if let Some(sample_no) = normalized_filter_value(query.sample_no.as_deref()) {
        qb.push(" AND sample_no ILIKE ")
            .push_bind(format!("%{sample_no}%"));
    }

    if let Some(sample_id) = normalized_filter_value(query.sample_id.as_deref()) {
        qb.push(" AND sample_id = ").push_bind(sample_id);
    }
}

fn build_barcode_stats(row: (i64, i64, i64, i64, i64)) -> BarcodeStats {
    BarcodeStats {
        total: row.0,
        active: row.1,
        disabled: row.2,
        printed: row.3,
        scanned: row.4,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/barcodes",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn list_barcodes(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Query(query): axum::extract::Query<BarcodeQuery>,
) -> ApiResponse<Vec<SampleBarcode>> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(10).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let mut query_builder = QueryBuilder::<Postgres>::new(
        "SELECT id, tenant_id, barcode, barcode_type, sample_id::TEXT, sample_no, rfid_tag, \
         print_count, status, generated_by, generated_at, last_printed_at, created_at, updated_at \
         FROM lims.qa_lims_sample_barcodes",
    );
    apply_barcode_filters(&mut query_builder, &query);
    query_builder
        .push(" ORDER BY created_at DESC LIMIT ")
        .push_bind(page_size)
        .push(" OFFSET ")
        .push_bind(offset);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 获取条码列表读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取条码列表失败");
        }
    };

    let barcodes = query_builder
        .build()
        .fetch_all(&mut scope)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|row| SampleBarcode {
                    id: row.get("id"),
                    tenant_id: row.get("tenant_id"),
                    barcode: row.get("barcode"),
                    barcode_type: row.get("barcode_type"),
                    sample_id: row.get("sample_id"),
                    sample_no: row.get("sample_no"),
                    rfid_tag: row.get("rfid_tag"),
                    print_count: row.get("print_count"),
                    status: row.get("status"),
                    generated_by: row.get("generated_by"),
                    generated_at: row.get("generated_at"),
                    last_printed_at: row.get("last_printed_at"),
                    created_at: row.get("created_at"),
                    updated_at: row.get("updated_at"),
                })
                .collect()
        });

    let _ = scope.commit().await;

    match barcodes {
        Ok(data) => ApiResponse::success(data, "获取条码列表成功"),
        Err(e) => {
            tracing::error!("Failed to fetch barcodes: {}", e);
            ApiResponse::server_error("获取条码列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/barcodes/stats",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn barcode_stats(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_ctx): Extension<TenantContext>,
    axum::extract::Query(query): axum::extract::Query<BarcodeQuery>,
) -> ApiResponse<BarcodeStats> {
    let mut query_builder = QueryBuilder::<Postgres>::new(
        "SELECT COUNT(*)::BIGINT AS total, \
         COUNT(*) FILTER (WHERE b.status = 'active')::BIGINT AS active, \
         COUNT(*) FILTER (WHERE b.status = 'disabled')::BIGINT AS disabled, \
         COUNT(*) FILTER (WHERE b.print_count > 0 OR b.last_printed_at IS NOT NULL)::BIGINT AS printed, \
         COUNT(*) FILTER (WHERE EXISTS ( \
             SELECT 1 FROM lims.qa_lims_barcode_scan_records s \
             WHERE s.barcode_id = b.id AND s.deleted_at IS NULL \
         ))::BIGINT AS scanned \
         FROM lims.qa_lims_sample_barcodes b",
    );
    apply_barcode_filters(&mut query_builder, &query);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[lims] 获取条码统计读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取条码统计失败");
        }
    };

    let row = query_builder
        .build_query_as::<(i64, i64, i64, i64, i64)>()
        .fetch_one(&mut scope)
        .await;

    let _ = scope.commit().await;

    match row {
        Ok(row) => ApiResponse::success(build_barcode_stats(row), "获取条码统计成功"),
        Err(e) => {
            tracing::error!("Failed to fetch barcode stats: {}", e);
            ApiResponse::server_error("获取条码统计失败")
        }
    }
}

#[utoipa::path(

    post,

    security(("BearerAuth" = ["lims:barcode:create"])),

    path = "/api/lims/barcodes/generate",

    responses(

        (status = 200, description = "OK", body = serde_json::Value),

        (status = 500, description = "Internal server error")

    ),

    tag = "LIMS"

)]

pub async fn generate_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateBarcodeRequest>,
) -> ApiResponse<Vec<SampleBarcode>> {
    let valid_type = BARCODE_TYPES.iter().any(|(t, _)| *t == req.barcode_type);
    if !valid_type {
        return ApiResponse::bad_request("无效的条码类型");
    }
    if let Some(status) = req.status.as_deref() {
        if !BARCODE_STATUS_CODES.contains(&status) {
            return ApiResponse::bad_request("无效的条码状态");
        }
    }

    let count = req.count.unwrap_or(1);
    if count <= 0 || count > 100 {
        return ApiResponse::bad_request("生成数量必须在1-100之间");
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
            tracing::error!("[lims] 生成条码写作用域创建失败: {}", e);
            return ApiResponse::server_error("生成条码失败");
        }
    };

    let mut sample_no: Option<String> = None;
    let sample_uuid = match &req.sample_id {
        Some(sid) => {
            let id = match Uuid::parse_str(sid) {
                Ok(u) => u,
                Err(_) => return ApiResponse::bad_request("无效的样品ID"),
            };
            let sample_row =
                sqlx::query("SELECT sample_no FROM public.qa_lab_samples WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut scope)
                    .await;
            match sample_row {
                Ok(Some(row)) => {
                    sample_no = Some(row.get::<String, _>("sample_no"));
                    Some(id)
                }
                Ok(None) => return ApiResponse::not_found("样品不存在"),
                Err(e) => return ApiResponse::from(TopemsError::internal("查询样品失败", e)),
            }
        }
        None => None,
    };

    // tenant_id 必须来自当前租户上下文：此前写 gen_random_uuid() 会把条码挂到随机租户，
    // 列表查得到但归属错误、跨租户不可见。
    let tenant_id: Option<Uuid> =
        match sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_one(&mut scope)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("读取会话租户上下文失败: {}", e);
                return ApiResponse::server_error("读取租户上下文失败");
            }
        };
    let Some(tenant_id) = tenant_id else {
        tracing::error!("[lims] 生成条码失败：会话内缺少 app.tenant_id");
        return ApiResponse::bad_request("缺少租户上下文，拒绝生成条码");
    };

    let mut generated = Vec::new();

    for _ in 0..count {
        let barcode_value = if let Some(ref custom) = req.custom_barcode {
            custom.clone()
        } else {
            format!(
                "BC{}{}",
                chrono::Utc::now().format("%Y%m%d%H%M%S"),
                uuid::Uuid::new_v4().to_string()[..6].to_uppercase()
            )
        };

        let row = sqlx::query(
            r#"
            INSERT INTO lims.qa_lims_sample_barcodes (barcode, barcode_type, sample_id, sample_no, rfid_tag, status, generated_at, tenant_id)
            VALUES ($1, $2, $3, $4, $5, $6, NOW(), $7)
            RETURNING id, tenant_id, barcode, barcode_type, sample_id, sample_no, rfid_tag, print_count, status,
                      generated_by, generated_at, last_printed_at, created_at, updated_at
            "#
        )
        .bind(&barcode_value)
        .bind(&req.barcode_type)
        .bind(sample_uuid)
        .bind(&sample_no)
        .bind(&req.rfid_tag)
        .bind(req.status.as_deref().unwrap_or("active"))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;

        match row {
            Ok(r) => generated.push(SampleBarcode {
                id: r.get("id"),
                tenant_id: r.get("tenant_id"),
                barcode: r.get("barcode"),
                barcode_type: r.get("barcode_type"),
                sample_id: r.get("sample_id"),
                sample_no: r.get("sample_no"),
                rfid_tag: r.get("rfid_tag"),
                print_count: r.get("print_count"),
                status: r.get("status"),
                generated_by: r.get("generated_by"),
                generated_at: r.get("generated_at"),
                last_printed_at: r.get("last_printed_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            }),
            Err(e) => {
                tracing::error!("Failed to generate barcode: {}", e);
                return ApiResponse::server_error("生成条码失败");
            }
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("[lims] 生成条码事务提交失败: {}", e);
        return ApiResponse::server_error("生成条码失败");
    }

    ApiResponse::success(generated, "条码生成成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/barcodes/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn get_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<SampleBarcode> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的条码ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 获取条码读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取条码失败");
        }
    };

    let row = sqlx::query(
        "SELECT id, tenant_id, barcode, barcode_type, sample_id::TEXT, sample_no, rfid_tag, print_count, status, generated_by, generated_at, last_printed_at, created_at, updated_at FROM lims.qa_lims_sample_barcodes WHERE deleted_at IS NULL AND id = $1"
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;

    let _ = scope.commit().await;

    match row {
        Ok(r) => ApiResponse::success(
            SampleBarcode {
                id: r.get("id"),
                tenant_id: r.get("tenant_id"),
                barcode: r.get("barcode"),
                barcode_type: r.get("barcode_type"),
                sample_id: r.get("sample_id"),
                sample_no: r.get("sample_no"),
                rfid_tag: r.get("rfid_tag"),
                print_count: r.get("print_count"),
                status: r.get("status"),
                generated_by: r.get("generated_by"),
                generated_at: r.get("generated_at"),
                last_printed_at: r.get("last_printed_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            },
            "获取条码成功",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("记录不存在"),

        Err(e) => {
            tracing::error!("Failed to fetch barcode: {}", e);
            ApiResponse::server_error("获取条码失败")
        }
    }
}

#[utoipa::path(

    put,

    security(("BearerAuth" = ["lims:barcode:update"])),

    path = "/api/lims/barcodes/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(

        (status = 200, description = "OK", body = serde_json::Value),

        (status = 500, description = "Internal server error")

    ),

    tag = "LIMS"

)]

pub async fn update_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateBarcodeRequest>,
) -> ApiResponse<SampleBarcode> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的条码ID"),
    };

    if let Some(status) = req.status.as_deref() {
        if !BARCODE_STATUS_CODES.contains(&status) {
            return ApiResponse::bad_request("无效的条码状态");
        }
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
            tracing::error!("[lims] 更新条码写作用域创建失败: {}", e);
            return ApiResponse::server_error("条码更新失败");
        }
    };

    let row = sqlx::query(
        "UPDATE lims.qa_lims_sample_barcodes SET sample_id = COALESCE($2::uuid, sample_id), rfid_tag = COALESCE($3, rfid_tag), status = COALESCE($4, status), updated_at = NOW() WHERE id = $1 RETURNING id, tenant_id, barcode, barcode_type, sample_id::TEXT, sample_no, rfid_tag, print_count, status, generated_by, generated_at, last_printed_at, created_at, updated_at"
    )
    .bind(id)
    .bind(&req.sample_id)
    .bind(&req.rfid_tag)
    .bind(&req.status)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 更新条码事务提交失败: {}", e);
                return ApiResponse::server_error("条码更新失败");
            }
            ApiResponse::success(
                SampleBarcode {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    barcode: r.get("barcode"),
                    barcode_type: r.get("barcode_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    rfid_tag: r.get("rfid_tag"),
                    print_count: r.get("print_count"),
                    status: r.get("status"),
                    generated_by: r.get("generated_by"),
                    generated_at: r.get("generated_at"),
                    last_printed_at: r.get("last_printed_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                },
                "条码更新成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("记录不存在"),

        Err(e) => {
            tracing::error!("Failed to update barcode: {}", e);
            ApiResponse::server_error("条码更新失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/barcodes/{id}/print",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn print_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<SampleBarcode> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的条码ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 条码打印写作用域创建失败: {}", e);
            return ApiResponse::server_error("条码打印失败");
        }
    };

    let row = sqlx::query(
        "UPDATE lims.qa_lims_sample_barcodes SET print_count = print_count + 1, last_printed_at = NOW(), updated_at = NOW() WHERE id = $1 RETURNING id, barcode, barcode_type, sample_id::TEXT, sample_no, rfid_tag, print_count, status, generated_by, generated_at, last_printed_at, created_at, updated_at, tenant_id"
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 条码打印事务提交失败: {}", e);
                return ApiResponse::server_error("条码打印失败");
            }
            ApiResponse::success(
                SampleBarcode {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    barcode: r.get("barcode"),
                    barcode_type: r.get("barcode_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    rfid_tag: r.get("rfid_tag"),
                    print_count: r.get("print_count"),
                    status: r.get("status"),
                    generated_by: r.get("generated_by"),
                    generated_at: r.get("generated_at"),
                    last_printed_at: r.get("last_printed_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                },
                "条码打印成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to print barcode: {}", e);
            ApiResponse::server_error("条码打印失败")
        }
    }
}

/// POST /barcodes/print —— 前端 printBarcode 契约（批量：body { barcode_ids: string[] }）
#[derive(Debug, Deserialize)]
pub struct PrintBarcodesBatchRequest {
    pub barcode_ids: Vec<String>,
    pub printer: Option<String>,
    pub copies: Option<i32>,
    pub template: Option<String>,
}

#[utoipa::path(

    post,

    security(("BearerAuth" = ["lims:barcode:create"])),

    path = "/api/lims/barcodes/print",

    responses(

        (status = 200, description = "OK", body = serde_json::Value),

        (status = 500, description = "Internal server error")

    ),

    tag = "LIMS"

)]

pub async fn print_barcodes_batch(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<PrintBarcodesBatchRequest>,
) -> ApiResponse<serde_json::Value> {
    let copies = req.copies.unwrap_or(1).max(1);
    if req.barcode_ids.is_empty() {
        return ApiResponse::bad_request("barcode_ids 不能为空");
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
            tracing::error!("[lims] 条码批量打印写作用域创建失败: {}", e);
            return ApiResponse::server_error("条码批量打印失败");
        }
    };
    let mut printed: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for id_str in &req.barcode_ids {
        let id = match Uuid::parse_str(id_str) {
            Ok(u) => u,
            Err(_) => {
                failed.push(id_str.clone());
                continue;
            }
        };
        let result = sqlx::query(
            "UPDATE lims.qa_lims_sample_barcodes SET print_count = print_count + $1, last_printed_at = NOW(), updated_at = NOW() WHERE id = $2 AND deleted_at IS NULL RETURNING barcode",
        )
        .bind(copies)
        .bind(id)
        .fetch_optional(&mut scope)
        .await;
        match result {
            Ok(Some(r)) => printed.push(r.get::<String, _>("barcode")),
            _ => failed.push(id_str.clone()),
        }
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("[lims] 条码批量打印事务提交失败: {}", e);
        return ApiResponse::server_error("条码批量打印失败");
    }
    ApiResponse::success(
        serde_json::json!({ "printed": printed, "failed": failed, "total": printed.len() }),
        "条码批量打印完成",
    )
}

#[utoipa::path(

    delete,

    security(("BearerAuth" = ["lims:barcode:delete"])),

    path = "/api/lims/barcodes/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(

        (status = 200, description = "OK", body = serde_json::Value),

        (status = 500, description = "Internal server error")

    ),

    tag = "LIMS"

)]

pub async fn delete_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<bool> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的条码ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 条码删除写作用域创建失败: {}", e);
            return ApiResponse::server_error("条码删除失败");
        }
    };

    let result =
        sqlx::query("UPDATE lims.qa_lims_sample_barcodes SET deleted_at = NOW() WHERE id = $1")
            .bind(id)
            .execute(&mut scope)
            .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 条码删除事务提交失败: {}", e);
                return ApiResponse::server_error("条码删除失败");
            }
            ApiResponse::success(true, "条码删除成功")
        }
        Err(e) => {
            tracing::error!("Failed to delete barcode: {}", e);
            ApiResponse::server_error("条码删除失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/barcodes/scan",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn scan_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<BarcodeScanRequest>,
) -> ApiResponse<BarcodeScanRecord> {
    let valid_scan_types = ["receive", "transfer", "destroy", "check"];
    if !valid_scan_types.contains(&req.scan_type.as_str()) {
        return ApiResponse::bad_request("无效的扫描类型");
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
            tracing::error!("[lims] 条码扫描登记写作用域创建失败: {}", e);
            return ApiResponse::server_error("条码扫描登记失败");
        }
    };

    let barcode_row = sqlx::query(
        "SELECT id, sample_id, sample_no FROM lims.qa_lims_sample_barcodes WHERE deleted_at IS NULL AND barcode = $1",
    )
    .bind(&req.barcode)
    .fetch_optional(&mut scope)
    .await;

    let (barcode_id, sample_id, sample_no) = match barcode_row {
        Ok(Some(row)) => (
            row.get::<Uuid, _>("id"),
            row.get::<Option<Uuid>, _>("sample_id"),
            row.get::<Option<String>, _>("sample_no"),
        ),
        Ok(None) => return ApiResponse::not_found("条码不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询条码失败", e)),
    };

    let scan_type_name = match req.scan_type.as_str() {
        "receive" => "样品接收",
        "transfer" => "样品流转",
        "destroy" => "样品销毁",
        "check" => "样品盘点",
        other => {
            return ApiResponse::bad_request(&format!(
                "不支持的扫码类型: {other}（仅支持 receive/transfer/destroy/check）"
            ))
        }
    };

    let record_id = Uuid::new_v4();

    let row = sqlx::query(
        r#"
        INSERT INTO lims.qa_lims_barcode_scan_records (
            id, barcode_id, barcode, scan_type, sample_id, sample_no,
            operator, location, notes, scanned_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), $10)
        RETURNING id, barcode, scan_type, sample_id::TEXT, sample_no, operator, location, notes, scanned_at, tenant_id::TEXT
        "#
    )
    .bind(record_id)
    .bind(barcode_id)
    .bind(&req.barcode)
    .bind(&req.scan_type)
    .bind(sample_id)
    .bind(&sample_no)
    .bind(&req.operator)
    .bind(&req.location)
    .bind(&req.notes)
    .bind(ctx.tenant_id)
    .fetch_one(&mut scope)
    .await;

    if let (Some(sid), "receive") = (sample_id, req.scan_type.as_str()) {
        if let Err(e) = sqlx::query(
            "UPDATE public.qa_lab_samples SET status = 'received', updated_at = NOW() WHERE id = $1",
        )
        .bind(sid)
        .execute(&mut scope)
        .await
        {
            tracing::error!("扫码接收后回写样品状态失败: {}", e);
            return ApiResponse::server_error("扫码接收后回写样品状态失败");
        }
    }

    if let (Some(sid), "destroy") = (sample_id, req.scan_type.as_str()) {
        if let Err(e) = sqlx::query(
            "UPDATE public.qa_lab_samples SET status = 'destroyed', updated_at = NOW() WHERE id = $1",
        )
        .bind(sid)
        .execute(&mut scope)
        .await
        {
            tracing::error!("扫码销毁后回写样品状态失败: {}", e);
            return ApiResponse::server_error("扫码销毁后回写样品状态失败");
        }
    }

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 条码扫描登记事务提交失败: {}", e);
                return ApiResponse::server_error("条码扫描登记失败");
            }
            ApiResponse::success(
                BarcodeScanRecord {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    barcode: r.get("barcode"),
                    scan_type: r.get("scan_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    operator: r.get("operator"),
                    location: r.get("location"),
                    notes: r.get("notes"),
                    scanned_at: r.get("scanned_at"),
                },
                &format!("{scan_type_name}登记成功"),
            )
        }
        Err(e) => {
            tracing::error!("Failed to scan barcode: {}", e);
            ApiResponse::server_error("条码扫描登记失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/barcodes/types",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn get_barcode_types() -> ApiResponse<Vec<serde_json::Value>> {
    let types: Vec<serde_json::Value> = BARCODE_TYPES
        .iter()
        .map(|(code, name)| {
            serde_json::json!({
                "code": code,
                "name": name
            })
        })
        .collect();

    ApiResponse::success(types, "获取条码类型列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/print-config",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn get_print_config() -> ApiResponse<serde_json::Value> {
    let config = serde_json::json!({
        "printer_name": "Default Printer",
        "label_size": "50x30mm",
        "barcode_format": "code128",
        "dpi": 203,
        "template": "standard"
    });

    ApiResponse::success(config, "获取打印配置成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/print-config/default",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn get_default_print_config() -> ApiResponse<serde_json::Value> {
    let config = serde_json::json!({
        "printer_name": "Default Printer",
        "label_size": "50x30mm",
        "barcode_format": "code128",
        "dpi": 203,
        "template": "standard"
    });

    ApiResponse::success(config, "获取默认打印配置成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/print-config",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "lims"
)]
pub async fn update_print_config(Json(req): Json<PrintConfig>) -> ApiResponse<serde_json::Value> {
    let config = serde_json::json!({
        "printer_name": req.printer_name.unwrap_or_else(|| "Default Printer".to_string()),
        "label_size": req.label_size.unwrap_or_else(|| "50x30mm".to_string()),
        "barcode_format": req.barcode_format.unwrap_or_else(|| "code128".to_string()),
        "template": req.template.unwrap_or_else(|| "standard".to_string()),
        "updated_at": chrono::Utc::now()
    });

    ApiResponse::success(config, "打印配置更新成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/rfid-tags",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn list_rfid_tags(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Query(query): axum::extract::Query<RfidTagQuery>,
) -> ApiResponse<Vec<RfidTag>> {
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    let sql = match (query.status.as_ref(), query.tag_id.as_ref()) {
        (Some(_), Some(_)) => "SELECT id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status, assigned_at, last_read_at, created_at, updated_at, tenant_id::TEXT FROM lims.qa_lims_rfid_tags WHERE deleted_at IS NULL AND status = $1 AND tag_id LIKE $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4",
        (Some(_), None) => "SELECT id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status, assigned_at, last_read_at, created_at, updated_at, tenant_id::TEXT FROM lims.qa_lims_rfid_tags WHERE deleted_at IS NULL AND status = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3",
        (None, Some(_)) => "SELECT id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status, assigned_at, last_read_at, created_at, updated_at, tenant_id::TEXT FROM lims.qa_lims_rfid_tags WHERE deleted_at IS NULL AND tag_id LIKE $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3",
        (None, None) => "SELECT id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status, assigned_at, last_read_at, created_at, updated_at, tenant_id::TEXT FROM lims.qa_lims_rfid_tags ORDER BY created_at DESC LIMIT $1 OFFSET $2",
    };

    let mut query_builder = sqlx::query(sqlx::AssertSqlSafe(sql));
    match (query.status.as_ref(), query.tag_id.as_ref()) {
        (Some(st), Some(tid)) => {
            query_builder = query_builder
                .bind(st)
                .bind(format!("%{}%", tid))
                .bind(page_size)
                .bind(offset);
        }
        (Some(st), None) => {
            query_builder = query_builder.bind(st).bind(page_size).bind(offset);
        }
        (None, Some(tid)) => {
            query_builder = query_builder
                .bind(format!("%{}%", tid))
                .bind(page_size)
                .bind(offset);
        }
        (None, None) => {
            query_builder = query_builder.bind(page_size).bind(offset);
        }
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
            tracing::error!("[lims] 获取RFID标签列表读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取RFID标签列表失败");
        }
    };

    let tags = query_builder.fetch_all(&mut scope).await.map(|rows| {
        rows.into_iter()
            .map(|row| RfidTag {
                id: row.get("id"),
                tenant_id: row.get("tenant_id"),
                tag_id: row.get("tag_id"),
                tag_type: row.get("tag_type"),
                sample_id: row.get("sample_id"),
                sample_no: row.get("sample_no"),
                status: row.get("status"),
                assigned_at: row.get("assigned_at"),
                last_read_at: row.get("last_read_at"),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            })
            .collect()
    });

    let _ = scope.commit().await;

    match tags {
        Ok(data) => ApiResponse::success(data, "获取RFID标签列表成功"),
        Err(e) => {
            tracing::error!("Failed to fetch RFID tags: {}", e);
            ApiResponse::server_error("获取RFID标签列表失败")
        }
    }
}

#[utoipa::path(

    post,

    security(("BearerAuth" = ["lims:barcode:create"])),

    path = "/api/lims/rfid-tags",

    responses(

        (status = 200, description = "OK", body = serde_json::Value),

        (status = 500, description = "Internal server error")

    ),

    tag = "LIMS"

)]

pub async fn create_rfid_tag(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateRfidTagRequest>,
) -> ApiResponse<RfidTag> {
    let tag_type = req.tag_type.unwrap_or_else(|| "uhf".to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] RFID标签创建写作用域创建失败: {}", e);
            return ApiResponse::server_error("RFID标签创建失败");
        }
    };

    let row = sqlx::query(
        r#"
        INSERT INTO lims.qa_lims_rfid_tags (tag_id, tag_type, status, tenant_id)
        VALUES ($1, $2, 'unused', $3)
        RETURNING id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status,
                  assigned_at, last_read_at, created_at, updated_at, tenant_id
        "#,
    )
    .bind(&req.tag_id)
    .bind(&tag_type)
    .bind(ctx.tenant_id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] RFID标签创建事务提交失败: {}", e);
                return ApiResponse::server_error("RFID标签创建失败");
            }
            ApiResponse::success(
                RfidTag {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    tag_id: r.get("tag_id"),
                    tag_type: r.get("tag_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    status: r.get("status"),
                    assigned_at: r.get("assigned_at"),
                    last_read_at: r.get("last_read_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                },
                "RFID标签创建成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to create RFID tag: {}", e);
            ApiResponse::server_error("RFID标签创建失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/rfid-tags/{tag_id}/assign/{sample_id}",
    params(
("tag_id" = String, Path, description = "tag_id"),
("sample_id" = String, Path, description = "sample_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn assign_rfid_tag(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path((tag_id, sample_id)): axum::extract::Path<(String, String)>,
) -> ApiResponse<RfidTag> {
    let tag_uuid = match Uuid::parse_str(&tag_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的RFID标签ID"),
    };

    let sample_uuid = match Uuid::parse_str(&sample_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的样品ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] RFID标签绑定写作用域创建失败: {}", e);
            return ApiResponse::server_error("RFID标签绑定失败");
        }
    };

    let sample_row = sqlx::query("SELECT sample_no FROM public.qa_lab_samples WHERE id = $1")
        .bind(sample_uuid)
        .fetch_optional(&mut scope)
        .await;

    let sample_no = match sample_row {
        Ok(Some(row)) => row.get::<String, _>("sample_no"),
        Ok(None) => return ApiResponse::not_found("样品不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询样品失败", e)),
    };

    let row = sqlx::query(
        r#"
        UPDATE lims.qa_lims_rfid_tags 
        SET sample_id = $2, sample_no = $3, status = 'assigned', assigned_at = NOW(), updated_at = NOW() 
        WHERE id = $1 
        RETURNING id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status,
                  assigned_at, last_read_at, created_at, updated_at, tenant_id
        "#
    )
    .bind(tag_uuid)
    .bind(sample_uuid)
    .bind(&sample_no)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] RFID标签绑定事务提交失败: {}", e);
                return ApiResponse::server_error("RFID标签绑定失败");
            }
            ApiResponse::success(
                RfidTag {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    tag_id: r.get("tag_id"),
                    tag_type: r.get("tag_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    status: r.get("status"),
                    assigned_at: r.get("assigned_at"),
                    last_read_at: r.get("last_read_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                },
                "RFID标签绑定成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to assign RFID tag: {}", e);
            ApiResponse::server_error("RFID标签绑定失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/rfid-tags/{tag_id}/unassign",
    params(
("tag_id" = String, Path, description = "tag_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn unassign_rfid_tag(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(tag_id): axum::extract::Path<String>,
) -> ApiResponse<RfidTag> {
    let tag_uuid = match Uuid::parse_str(&tag_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的RFID标签ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] RFID标签解绑写作用域创建失败: {}", e);
            return ApiResponse::server_error("RFID标签解绑失败");
        }
    };

    let row = sqlx::query(
        r#"
        UPDATE lims.qa_lims_rfid_tags 
        SET sample_id = NULL, sample_no = NULL, status = 'unused', assigned_at = NULL, updated_at = NOW() 
        WHERE id = $1 
        RETURNING id::TEXT, tag_id, tag_type, sample_id::TEXT, sample_no, status,
                  assigned_at, last_read_at, created_at, updated_at, tenant_id
        "#
    )
    .bind(tag_uuid)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] RFID标签解绑事务提交失败: {}", e);
                return ApiResponse::server_error("RFID标签解绑失败");
            }
            ApiResponse::success(
                RfidTag {
                    id: r.get("id"),
                    tenant_id: r.get("tenant_id"),
                    tag_id: r.get("tag_id"),
                    tag_type: r.get("tag_type"),
                    sample_id: r.get("sample_id"),
                    sample_no: r.get("sample_no"),
                    status: r.get("status"),
                    assigned_at: r.get("assigned_at"),
                    last_read_at: r.get("last_read_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                },
                "RFID标签解绑成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("记录不存在"),

        Err(e) => {
            tracing::error!("Failed to unassign RFID tag: {}", e);
            ApiResponse::server_error("RFID标签解绑失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/rfid-tags/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn delete_rfid_tag(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<bool> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的RFID标签ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] RFID标签删除写作用域创建失败: {}", e);
            return ApiResponse::server_error("RFID标签删除失败");
        }
    };

    let result = sqlx::query("UPDATE lims.qa_lims_rfid_tags SET deleted_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut scope)
        .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] RFID标签删除事务提交失败: {}", e);
                return ApiResponse::server_error("RFID标签删除失败");
            }
            ApiResponse::success(true, "RFID标签删除成功")
        }
        Err(e) => {
            tracing::error!("Failed to delete RFID tag: {}", e);
            ApiResponse::server_error("RFID标签删除失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:sample_barcode:read"])),
    path = "/barcodes/trace/{barcode}",
    params(
("barcode" = String, Path, description = "barcode")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn trace_sample_by_barcode(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(barcode): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 样品追溯查询读作用域创建失败: {}", e);
            return ApiResponse::server_error("样品追溯查询失败");
        }
    };

    let barcode_row = sqlx::query(
        "SELECT id, barcode, barcode_type, sample_id, sample_no, rfid_tag, status FROM lims.qa_lims_sample_barcodes WHERE deleted_at IS NULL AND barcode = $1"
    )
    .bind(&barcode)
    .fetch_optional(&mut scope)
    .await;

    let (sample_id, sample_no) = match barcode_row {
        Ok(Some(row)) => (
            row.get::<Option<Uuid>, _>("sample_id"),
            row.get::<Option<String>, _>("sample_no"),
        ),
        Ok(None) => return ApiResponse::not_found("条码不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询条码失败", e)),
    };

    let sample = if let Some(sid) = sample_id {
        let sample_row = sqlx::query(
            r#"
            SELECT id::text, sample_no, sample_name, sample_type, source, quantity::float8, unit,
                   status, received_at::TEXT, expired_at::TEXT, created_at::TEXT, updated_at::TEXT
            FROM public.qa_lab_samples WHERE id = $1
            "#,
        )
        .bind(sid)
        .fetch_optional(&mut scope)
        .await;

        match sample_row {
            Ok(Some(row)) => Some(serde_json::json!({
                "id": row.get::<String, _>("id"),
                "sample_no": row.get::<String, _>("sample_no"),
                "sample_name": row.get::<String, _>("sample_name"),
                "sample_type": row.get::<Option<String>, _>("sample_type"),
                "source": row.get::<Option<String>, _>("source"),
                "quantity": row.get::<Option<f64>, _>("quantity"),
                "unit": row.get::<Option<String>, _>("unit"),
                "status": row.get::<Option<String>, _>("status"),
                "received_at": row.get::<Option<String>, _>("received_at"),
                "expired_at": row.get::<Option<String>, _>("expired_at"),
                "created_at": row.get::<Option<String>, _>("created_at"),
                "updated_at": row.get::<Option<String>, _>("updated_at"),
            })),
            Ok(None) => None,
            Err(e) => return ApiResponse::from(TopemsError::internal("查询样品失败", e)),
        }
    } else {
        None
    };

    let scan_rows = sqlx::query(
        r#"
        SELECT id::text, barcode, scan_type, sample_id::text, sample_no, operator, location, notes, scanned_at::text
        FROM lims.qa_lims_barcode_scan_records
        WHERE barcode = $1
        ORDER BY scanned_at DESC
        "#
    )
    .bind(&barcode)
    .fetch_all(&mut scope)
    .await;

    let scan_history: Vec<serde_json::Value> = match scan_rows {
        Ok(rows) => rows
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.get::<String, _>("id"),
                    "barcode": row.get::<String, _>("barcode"),
                    "scan_type": row.get::<String, _>("scan_type"),
                    "sample_id": row.get::<Option<String>, _>("sample_id"),
                    "sample_no": row.get::<Option<String>, _>("sample_no"),
                    "operator": row.get::<Option<String>, _>("operator"),
                    "location": row.get::<Option<String>, _>("location"),
                    "notes": row.get::<Option<String>, _>("notes"),
                    "scanned_at": row.get::<Option<String>, _>("scanned_at"),
                })
            })
            .collect(),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询扫描记录失败", e)),
    };

    let _ = scope.commit().await;

    ApiResponse::success(
        serde_json::json!({
            "barcode": barcode,
            "sample": sample,
            "sample_no": sample_no,
            "scan_history": scan_history,
            "scan_count": scan_history.len()
        }),
        "样品追溯查询成功",
    )
}

// ============================================================================
// 条码纯函数：生成策略 / 校验 / 分类
// ============================================================================

/// 根据可选的自定义值、条码类型、时间戳(yyyymmddhhmmss)、随机后缀(6字符大写)
/// 生成条码值。
/// 生成规则：
///   - 有 custom → custom
///   - 否则 `BC<timestamp><suffix_upper6>`
pub fn generate_barcode_value(custom: Option<&str>, timestamp_str: &str, suffix6: &str) -> String {
    if let Some(c) = custom.filter(|s| !s.is_empty()) {
        return c.to_string();
    }
    let suffix = suffix6.chars().take(6).collect::<String>().to_uppercase();
    format!("BC{}{}", timestamp_str, suffix)
}

/// 条码分类：auto (BC + yyyymmdd timestamp)、custom、rfid(EPC 前缀或长 hex)、qrcode(QR:)
pub fn classify_barcode(barcode: &str) -> &'static str {
    let b = barcode.trim();
    if b.is_empty() {
        return "unknown";
    }
    if b.starts_with("urn:epc") || b.starts_with("EPC:") {
        return "rfid";
    }
    if b.starts_with("QR:") || b.starts_with("qr:") {
        return "qrcode";
    }
    // RFID EPC hex 一般 24 或 32 位十六进制
    if (b.len() == 24 || b.len() == 32) && b.chars().all(|c| c.is_ascii_hexdigit()) {
        return "rfid";
    }
    if b.starts_with("BC") && b.len() >= 14
    /* BC + yyyymmddhhmmss (14 位) */
    {
        return "auto";
    }
    "custom"
}

/// 校验条码值是否可接受（非空 + 不超过 64 字符 + 无控制字符）
pub fn validate_barcode(barcode: &str) -> Result<(), TopemsError> {
    let b = barcode.trim();
    if b.is_empty() {
        return Err(TopemsError::ValidationFailed("条码不能为空".to_string()));
    }
    if b.len() > 64 {
        return Err(TopemsError::ValidationFailed(
            "条码长度不能超过 64 字符".to_string(),
        ));
    }
    if b.chars().any(|c| c.is_control()) {
        return Err(TopemsError::ValidationFailed(
            "条码包含非法控制字符".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_barcode_stats_maps_aggregate_row() {
        let stats = build_barcode_stats((10, 6, 2, 4, 3));

        assert_eq!(stats.total, 10);
        assert_eq!(stats.active, 6);
        assert_eq!(stats.disabled, 2);
        assert_eq!(stats.printed, 4);
        assert_eq!(stats.scanned, 3);
    }

    #[test]
    fn test_normalized_filter_value_ignores_blank_and_all() {
        assert_eq!(normalized_filter_value(Some("  active ")), Some("active"));
        assert_eq!(normalized_filter_value(Some("all")), None);
        assert_eq!(normalized_filter_value(Some("  ")), None);
        assert_eq!(normalized_filter_value(None), None);
    }

    // ===== generate_barcode_value =====
    #[test]
    fn test_generate_auto_barcode_format() {
        let v = generate_barcode_value(None, "20260813101530", "abcdef");
        assert_eq!(v, "BC20260813101530ABCDEF");
    }

    #[test]
    fn test_generate_custom_overrides_auto() {
        let v = generate_barcode_value(Some("LAB-S-12345"), "ignored", "xxxxxx");
        assert_eq!(v, "LAB-S-12345");
    }

    #[test]
    fn test_generate_empty_custom_falls_back_to_auto() {
        let v = generate_barcode_value(Some(""), "20260101000000", "12ab56");
        assert_eq!(v, "BC2026010100000012AB56");
    }

    #[test]
    fn test_generate_suffix_truncated_to_6() {
        let v = generate_barcode_value(None, "20260813120000", "123456789");
        assert_eq!(v, "BC20260813120000123456");
    }

    // ===== classify_barcode =====
    #[test]
    fn test_classify_auto() {
        assert_eq!(classify_barcode("BC20260813101530ABCDEF"), "auto");
    }

    #[test]
    fn test_classify_rfid_urn() {
        assert_eq!(classify_barcode("urn:epc:id:sgtin:000000"), "rfid");
    }

    #[test]
    fn test_classify_rfid_hex_24() {
        assert_eq!(classify_barcode("303929D18128EC1000000001"), "rfid");
    }

    #[test]
    fn test_classify_qr() {
        assert_eq!(classify_barcode("QR:SAMPLE123"), "qrcode");
    }

    #[test]
    fn test_classify_custom() {
        assert_eq!(classify_barcode("LAB-CUSTOM-001"), "custom");
    }

    #[test]
    fn test_classify_empty_unknown() {
        assert_eq!(classify_barcode(""), "unknown");
        assert_eq!(classify_barcode("   "), "unknown");
    }

    // ===== validate_barcode =====
    #[test]
    fn test_validate_ok() {
        assert!(validate_barcode("BC12345678").is_ok());
        assert!(validate_barcode("  ABC  ").is_ok()); // 空格允许，trim 后判断
    }

    #[test]
    fn test_validate_empty_err() {
        assert!(matches!(
            validate_barcode(""),
            Err(TopemsError::ValidationFailed(m)) if m == "条码不能为空"
        ));
        assert!(matches!(
            validate_barcode("  "),
            Err(TopemsError::ValidationFailed(m)) if m == "条码不能为空"
        ));
    }

    #[test]
    fn test_validate_too_long_err() {
        let s = "A".repeat(65);
        assert!(matches!(
            validate_barcode(&s),
            Err(TopemsError::ValidationFailed(m)) if m == "条码长度不能超过 64 字符"
        ));
    }

    #[test]
    fn test_validate_control_char_err() {
        assert!(matches!(
            validate_barcode("AB\u{0000}C"),
            Err(TopemsError::ValidationFailed(m)) if m == "条码包含非法控制字符"
        ));
        assert!(matches!(
            validate_barcode("BC\n123"),
            Err(TopemsError::ValidationFailed(m)) if m == "条码包含非法控制字符"
        ));
    }
}

#[cfg(test)]
mod barcode_validate_tests {
    use super::*;

    #[test]
    fn validate_empty_rejected() {
        assert!(validate_barcode("").is_err());
        assert!(validate_barcode("   ").is_err());
    }

    #[test]
    fn validate_over_64_chars_rejected() {
        let long = "A".repeat(65);
        assert!(validate_barcode(&long).is_err());
    }

    #[test]
    fn validate_control_char_rejected() {
        assert!(validate_barcode("ab\tcd").is_err());
        assert!(validate_barcode("ab\ncd").is_err());
    }

    #[test]
    fn validate_exactly_64_ok() {
        let b = "B".repeat(64);
        assert!(validate_barcode(&b).is_ok());
    }

    #[test]
    fn validate_normal_ok() {
        assert!(validate_barcode("BC20260813101530ABCDEF").is_ok());
        assert!(validate_barcode("样品-001").is_ok());
    }
}

/// 前端 `rfidTagApi.assignRfidTag` 走 body 形态（`{ tag_id, sample_id }`），
/// 与路径形态 `/rfid-tags/{tag_id}/assign/{sample_id}` 复用同一段逻辑。
#[derive(Debug, Deserialize, ToSchema)]
pub struct AssignRfidTagRequest {
    pub tag_id: String,
    pub sample_id: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample_barcode:write"])),
    path = "/lims/rfid-tags/assign",
    request_body = AssignRfidTagRequest,
    responses(
        (status = 200, description = "RFID 绑定结果", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "标签或样品不存在"),
        (status = 500, description = "Internal server error")
    ),
    tag = "sample_barcode"
)]
pub async fn assign_rfid_tag_by_body(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AssignRfidTagRequest>,
) -> ApiResponse<RfidTag> {
    assign_rfid_tag(
        State(state),
        Extension(txn_arc),
        axum::extract::Path((req.tag_id, req.sample_id)),
    )
    .await
}
