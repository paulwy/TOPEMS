use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use utoipa::ToSchema;

use crate::modules::approval_common::{
    build_approve_response, build_reject_response, build_start_response,
    create_approval_and_log_db, execute_transition_and_log_db, reject_and_log_db,
};
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::decimal::big_decimal_to_f64_non_opt;

use super::big_decimal_to_f64;
use super::inspection_status::InspectionStatus;

/// 历史检验单可能把合格率固定写成 0；当合格/不合格数量可还原时，
/// 读模型按数量重新计算，避免前端展示与统计卡不一致。
fn effective_qualification_rate(
    quantity: f64,
    qualified_quantity: f64,
    unqualified_quantity: f64,
    stored_rate: f64,
) -> f64 {
    if quantity <= 0.0 || (qualified_quantity <= 0.0 && unqualified_quantity <= 0.0) {
        return stored_rate;
    }

    let effective_qualified = if qualified_quantity > 0.0 {
        qualified_quantity
    } else {
        (quantity - unqualified_quantity).max(0.0)
    };

    (effective_qualified / quantity * 100.0).clamp(0.0, 100.0)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListInspectionsQuery {
    page_size: Option<i32>,
    page: Option<i32>,

    search: Option<String>,
    status: Option<String>,
    inspection_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateInspectionRequest {
    pub order_id: Option<String>,
    pub order_number: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub process_id: Option<String>,
    pub process_name: Option<String>,
    pub inspection_type: String,
    pub quantity: f64,
    pub qualified_quantity: Option<f64>,
    pub unqualified_quantity: Option<f64>,
    pub inspector: Option<String>,
    pub inspection_time: Option<String>,
    pub status: Option<String>,
    pub result: Option<String>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateInspectionRequest {
    pub qualified_quantity: Option<f64>,
    pub unqualified_quantity: Option<f64>,
    pub inspector: Option<String>,
    pub inspection_time: Option<String>,
    pub status: Option<String>,
    pub result: Option<String>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectionResponse {
    pub id: String,
    pub inspection_no: String,
    pub order_id: Option<String>,
    pub order_number: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub process_id: Option<String>,
    pub process_name: Option<String>,
    pub inspection_type: String,
    pub quantity: f64,
    pub qualified_quantity: f64,
    pub unqualified_quantity: f64,
    pub qualification_rate: f64,
    pub inspector: Option<String>,
    pub inspection_time: String,
    pub status: String,
    pub result: Option<String>,
    pub memo: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[allow(clippy::as_conversions)]
#[utoipa::path(
    security(("BearerAuth" = ["mes:equipment:read"])),
    get,
    path = "/quality/inspections",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn list_inspections(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ListInspectionsQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立检验记录作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    // 固定占位符：租户谓词与各过滤条件均为 `$n IS NULL` 短路，语句文本不随组合变化。
    // 显式租户谓词：裸池连接上的 app.tenant_id 不可依赖，超管保持全量口径（NULL 即不过滤）。
    let tenant: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id(&claims))
    };

    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            let Some(status) = InspectionStatus::from_db_str(raw) else {
                return ApiResponse::bad_request("无效的检验状态");
            };
            Some(status.as_db_str().to_string())
        }
        _ => None,
    };
    let inspection_type: Option<String> = query.inspection_type;
    let search: Option<String> = query.search.map(|s| format!("%{}%", s));

    macro_rules! qi_where {
        () => {
            " WHERE ($1::uuid IS NULL OR qi.tenant_id = $1::uuid) \
             AND ($2::text IS NULL OR qi.status = $2::text) \
             AND ($3::text IS NULL OR qi.inspection_type = $3::text) \
             AND ($4::text IS NULL OR qi.inspection_no ILIKE $4::text \
                             OR qi.product_code ILIKE $4::text \
                             OR qi.product_name ILIKE $4::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.quality_inspections qi",
        qi_where!()
    );
    let count_result = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant)
        .bind(status.as_deref())
        .bind(inspection_type.as_deref())
        .bind(search.as_deref())
        .fetch_one(&mut scope)
        .await;
    let total: i64 = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count quality inspections: {}", e);
            return ApiResponse::server_error("获取检验记录列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT
            qi.id, qi.inspection_no, qi.order_id, qi.order_number,
            qi.product_code, qi.product_name, qi.process_id, qi.process_name,
            qi.inspection_type, qi.quantity, qi.qualified_quantity,
            qi.unqualified_quantity, qi.qualification_rate,
            qi.inspector, qi.inspection_time, qi.status, qi.result, qi.memo,
            qi.created_at, qi.updated_at
        FROM mes.quality_inspections qi"#,
        qi_where!(),
        r#"
        ORDER BY qi.created_at DESC
        LIMIT $5 OFFSET $6
        "#
    );
    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant)
        .bind(status.as_deref())
        .bind(inspection_type.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality inspections: {}", e);
            return ApiResponse::server_error("获取检验记录列表失败");
        }
    };

    let inspections: Vec<InspectionResponse> = rows
        .into_iter()
        .map(|r| {
            let quantity = big_decimal_to_f64_non_opt(
                r.try_get::<Option<BigDecimal>, _>("quantity")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            );
            let qualified_quantity = big_decimal_to_f64_non_opt(
                r.try_get::<Option<BigDecimal>, _>("qualified_quantity")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            );
            let unqualified_quantity = big_decimal_to_f64_non_opt(
                r.try_get::<Option<BigDecimal>, _>("unqualified_quantity")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            );
            let stored_rate = big_decimal_to_f64_non_opt(
                r.try_get::<Option<BigDecimal>, _>("qualification_rate")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            );
            let qualification_rate = effective_qualification_rate(
                quantity,
                qualified_quantity,
                unqualified_quantity,
                stored_rate,
            );

            InspectionResponse {
                id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
                inspection_no: r.try_get::<String, _>("inspection_no").unwrap_or_default(),
                order_id: r
                    .try_get::<Option<Uuid>, _>("order_id")
                    .ok()
                    .flatten()
                    .map(|u| u.to_string()),
                order_number: r
                    .try_get::<Option<String>, _>("order_number")
                    .ok()
                    .flatten(),
                product_code: r.try_get::<String, _>("product_code").unwrap_or_default(),
                product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
                process_id: r
                    .try_get::<Option<Uuid>, _>("process_id")
                    .ok()
                    .flatten()
                    .map(|u| u.to_string()),
                process_name: r
                    .try_get::<Option<String>, _>("process_name")
                    .ok()
                    .flatten(),
                inspection_type: r
                    .try_get::<String, _>("inspection_type")
                    .unwrap_or_default(),
                quantity,
                qualified_quantity,
                unqualified_quantity,
                qualification_rate,
                inspector: r.try_get::<Option<String>, _>("inspector").ok().flatten(),
                inspection_time: r
                    .try_get::<Option<String>, _>("inspection_time")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "pending".to_string()),
                result: r.try_get::<Option<String>, _>("result").ok().flatten(),
                memo: r.try_get::<Option<String>, _>("memo").ok().flatten(),
                created_at: (r
                    .try_get::<Option<DateTime<Utc>>, _>("created_at")
                    .ok()
                    .flatten())
                .unwrap_or_default(),
                updated_at: (r
                    .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                    .ok()
                    .flatten())
                .unwrap_or_default(),
            }
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "inspections": inspections,
            "items": inspections,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取检验记录列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/inspections/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
pub async fn get_inspection(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<InspectionResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立检验记录作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的检验记录ID");
        }
    };

    // 详情按 id 直达，显式补租户归属校验，避免裸池连接残留 GUC 造成跨租户读。
    if !claims.is_superuser {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            return ApiResponse::server_error("数据库事务上下文缺失");
        };
        let mut scope = match state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("建立租户作用域失败: {}", e);
                return ApiResponse::server_error("获取检验记录失败");
            }
        };
        let own = match sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM mes.quality_inspections WHERE id = $1 AND tenant_id = $2::uuid",
        )
        .bind(uuid)
        .bind(get_tenant_id(&claims))
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询检验记录归属失败: {}", e);
                return ApiResponse::server_error("获取检验记录失败");
            }
        };
        if own == 0 {
            return ApiResponse::not_found("检验记录不存在");
        }
    }

    let result = sqlx::query!(
        r#"
        SELECT
            qi.id, qi.inspection_no, qi.order_id, qi.order_number,
            qi.product_code, qi.product_name, qi.process_id, qi.process_name,
            qi.inspection_type, qi.quantity, qi.qualified_quantity,
            qi.unqualified_quantity, qi.qualification_rate,
            qi.inspector, qi.inspection_time, qi.status, qi.result, qi.memo,
            qi.created_at, qi.updated_at
        FROM mes.quality_inspections qi
        WHERE qi.id = $1
        "#,
        uuid,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => {
            let quantity = big_decimal_to_f64(r.quantity);
            let qualified_quantity = big_decimal_to_f64(r.qualified_quantity);
            let unqualified_quantity = big_decimal_to_f64(r.unqualified_quantity);
            let stored_rate = big_decimal_to_f64(r.qualification_rate);
            let qualification_rate = effective_qualification_rate(
                quantity,
                qualified_quantity,
                unqualified_quantity,
                stored_rate,
            );

            ApiResponse::success(
                InspectionResponse {
                    id: r.id.to_string(),
                    inspection_no: r.inspection_no,
                    order_id: r.order_id.map(|u| u.to_string()),
                    order_number: r.order_number,
                    product_code: r.product_code,
                    product_name: r.product_name,
                    process_id: r.process_id.map(|u| u.to_string()),
                    process_name: Some(r.process_name.unwrap_or_default()),
                    inspection_type: r.inspection_type,
                    quantity,
                    qualified_quantity,
                    unqualified_quantity,
                    qualification_rate,
                    inspector: r.inspector,
                    inspection_time: r.inspection_time.map(|t| t.to_string()).unwrap_or_default(),
                    status: r.status.unwrap_or_else(|| "pending".to_string()),
                    result: r.result,
                    memo: r.memo,
                    created_at: r.created_at.unwrap_or_else(Utc::now),
                    updated_at: r.updated_at.unwrap_or_else(Utc::now),
                },
                "获取检验记录成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("检验记录不存在"),
        Err(e) => {
            tracing::error!("Failed to get quality inspection: {}", e);
            ApiResponse::server_error("获取检验记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:equipment:create"])),
    post,
    path = "/quality/inspections",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_inspection(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<CreateInspectionRequest>,
) -> ApiResponse<InspectionResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立检验记录作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let now = Utc::now();
    let inspection_no = format!(
        "QI{}{:04}",
        now.format("%Y%m%d"),
        rand::random::<u16>() % 10000
    );

    let order_id = body
        .order_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let process_id = body
        .process_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let quantity = BigDecimal::from_str(&body.quantity.to_string()).unwrap_or_default();
    let qualified_quantity = body
        .qualified_quantity
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let unqualified_quantity = body
        .unqualified_quantity
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let qualification_rate = {
        let quantity_f64 = big_decimal_to_f64_non_opt(quantity.clone());
        let qualified_f64 = qualified_quantity
            .as_ref()
            .map(|v| big_decimal_to_f64_non_opt(v.clone()))
            .unwrap_or_default();
        let unqualified_f64 = unqualified_quantity
            .as_ref()
            .map(|v| big_decimal_to_f64_non_opt(v.clone()))
            .unwrap_or_default();
        let rate = effective_qualification_rate(quantity_f64, qualified_f64, unqualified_f64, 0.0);
        BigDecimal::from_str(&format!("{rate:.2}")).unwrap_or_default()
    };
    let status = match body.status.as_deref() {
        None => InspectionStatus::DEFAULT,
        Some(raw) if raw.trim().is_empty() => InspectionStatus::DEFAULT,
        Some(raw) => match InspectionStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("无效的检验状态"),
        },
    };
    let tenant_id = get_tenant_id(&claims);

    // 质量模板（「质量模板」设置页真实生效）
    let template =
        crate::modules::module_settings::load(&mut scope, tenant_id, "quality_template").await;
    let default_inspection_type =
        crate::modules::module_settings::get_str(&template, "default_inspection_type")
            .unwrap_or("final")
            .to_string();
    let inspection_type = if body.inspection_type.trim().is_empty() {
        default_inspection_type
    } else {
        body.inspection_type.clone()
    };
    // 必须记录实测值：未填合格/不合格数量时拒绝建单
    let require_measurement =
        crate::modules::module_settings::get_bool(&template, "require_measurement")
            .unwrap_or(false);
    if require_measurement && qualified_quantity.is_none() && unqualified_quantity.is_none() {
        return ApiResponse::bad_request(
            "「质量模板」要求记录实测值：请填写合格数量或不合格数量后再建检验单",
        );
    }
    let result = sqlx::query_unchecked!(
        r#"
            INSERT INTO mes.quality_inspections (
            inspection_no, order_id, order_number, product_code, product_name,
            process_id, process_name, inspection_type, quantity,
            qualified_quantity, unqualified_quantity, qualification_rate,
            inspector, inspection_time, status, result, memo, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
        RETURNING
            id, inspection_no, order_id, order_number,
            product_code, product_name, process_id, process_name,
            inspection_type, quantity, qualified_quantity,
            unqualified_quantity, qualification_rate,
            inspector, inspection_time, status, result, memo,
            created_at, updated_at
        "#,
        inspection_no,
        order_id,
        body.order_number,
        body.product_code,
        body.product_name,
        process_id,
        body.process_name,
        inspection_type,
        quantity,
        qualified_quantity,
        unqualified_quantity,
        qualification_rate,
        body.inspector,
        body.inspection_time.as_ref().and_then(|s| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .ok()
                .or_else(|| {
                    chrono::DateTime::parse_from_rfc3339(s)
                        .ok()
                        .map(|dt| dt.naive_utc())
                })
                .or_else(|| {
                    s.parse::<chrono::NaiveDate>()
                        .ok()
                        .and_then(|d| d.and_hms_opt(0, 0, 0))
                })
        }),
        status.as_db_str(),
        body.result,
        body.memo,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            InspectionResponse {
                id: r.id.to_string(),
                inspection_no: r.inspection_no,
                order_id: r.order_id.map(|u| u.to_string()),
                order_number: r.order_number,
                product_code: r.product_code,
                product_name: r.product_name,
                process_id: r.process_id.map(|u| u.to_string()),
                process_name: r.process_name,
                inspection_type: r.inspection_type,
                quantity: big_decimal_to_f64(r.quantity),
                qualified_quantity: big_decimal_to_f64(r.qualified_quantity),
                unqualified_quantity: big_decimal_to_f64(r.unqualified_quantity),
                qualification_rate: big_decimal_to_f64(r.qualification_rate),
                inspector: r.inspector,
                inspection_time: r.inspection_time.unwrap_or_default(),
                status: r.status.unwrap_or_else(|| "pending".to_string()),
                result: r.result,
                memo: r.memo,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            },
            "创建检验记录成功",
        ),
        Err(e) => {
            tracing::error!("Failed to create quality inspection: {}", e);
            ApiResponse::server_error("创建检验记录失败")
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct InspectionUpdateRow {
    id: Uuid,
    inspection_no: String,
    order_id: Option<Uuid>,
    order_number: Option<String>,
    product_code: String,
    product_name: String,
    process_id: Option<Uuid>,
    process_name: Option<String>,
    inspection_type: String,
    quantity: Option<BigDecimal>,
    qualified_quantity: Option<BigDecimal>,
    unqualified_quantity: Option<BigDecimal>,
    qualification_rate: Option<BigDecimal>,
    inspector: Option<String>,
    // date-type-convention: exempt — DB 历史列为 text，字段承载展示串，非时间序列化
    inspection_time: Option<String>,
    status: Option<String>,
    result: Option<String>,
    memo: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:update"])),
    put,
    path = "/quality/inspections/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_inspection(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<UpdateInspectionRequest>,
) -> ApiResponse<InspectionResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立检验记录作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的检验记录ID");
        }
    };

    let qualified_quantity = body
        .qualified_quantity
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let unqualified_quantity = body
        .unqualified_quantity
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let status = match body.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match InspectionStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的检验状态"),
        },
    };
    let tenant_id = get_tenant_id(&claims);
    let current = match sqlx::query_scalar::<_, Option<String>>(
        "SELECT status FROM mes.quality_inspections WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v.unwrap_or_else(|| "pending".to_string()),
        Ok(None) => return ApiResponse::not_found("检验记录不存在"),
        Err(e) => {
            tracing::error!("读取检验记录状态失败: {}", e);
            return ApiResponse::server_error("读取检验记录状态失败");
        }
    };
    let Some(current_status) = InspectionStatus::from_db_str(&current) else {
        return ApiResponse::conflict("检验记录状态不在规范集合内");
    };
    if let Err(msg) = current_status.can_update_from(status) {
        return ApiResponse::conflict(msg);
    }

    let result = sqlx::query_as::<_, InspectionUpdateRow>(
        r#"
            UPDATE mes.quality_inspections
        SET
            qualified_quantity = COALESCE($1, qualified_quantity),
            unqualified_quantity = COALESCE($2, unqualified_quantity),
            qualification_rate = CASE
                WHEN quantity > 0 AND $1 IS NOT NULL THEN $1 / quantity * 100
                WHEN quantity > 0 AND $2 IS NOT NULL THEN (quantity - $2) / quantity * 100
                WHEN quantity > 0 AND qualified_quantity IS NOT NULL
                    THEN qualified_quantity / quantity * 100
                ELSE qualification_rate
            END,
            inspector = COALESCE($3, inspector),
            inspection_time = COALESCE($4, inspection_time),
            status = COALESCE($5, status),
            result = COALESCE($6, result),
            memo = COALESCE($7, memo),
            updated_at = NOW()
        WHERE id = $8 AND tenant_id = $9::uuid
          AND status IS NOT DISTINCT FROM $10 AND deleted_at IS NULL
        RETURNING
            id, inspection_no, order_id, order_number,
            product_code, product_name, process_id, process_name,
            inspection_type, quantity, qualified_quantity,
            unqualified_quantity, qualification_rate,
            inspector, inspection_time, status, result, memo,
            created_at, updated_at
        "#,
    )
    .bind(qualified_quantity)
    .bind(unqualified_quantity)
    .bind(body.inspector)
    .bind(body.inspection_time)
    .bind(status.map(InspectionStatus::as_db_str))
    .bind(body.result)
    .bind(body.memo)
    .bind(uuid)
    .bind(tenant_id)
    .bind(Some(current))
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => {
            let quantity = big_decimal_to_f64(r.quantity);
            let qualified_quantity = big_decimal_to_f64(r.qualified_quantity);
            let unqualified_quantity = big_decimal_to_f64(r.unqualified_quantity);
            let stored_rate = big_decimal_to_f64(r.qualification_rate);
            let qualification_rate = effective_qualification_rate(
                quantity,
                qualified_quantity,
                unqualified_quantity,
                stored_rate,
            );

            ApiResponse::success(
                InspectionResponse {
                    id: r.id.to_string(),
                    inspection_no: r.inspection_no,
                    order_id: r.order_id.map(|u| u.to_string()),
                    order_number: r.order_number,
                    product_code: r.product_code,
                    product_name: r.product_name,
                    process_id: r.process_id.map(|u| u.to_string()),
                    process_name: r.process_name,
                    inspection_type: r.inspection_type,
                    quantity,
                    qualified_quantity,
                    unqualified_quantity,
                    qualification_rate,
                    inspector: r.inspector,
                    inspection_time: r.inspection_time.unwrap_or_default(),
                    status: r.status.unwrap_or_else(|| "pending".to_string()),
                    result: r.result,
                    memo: r.memo,
                    created_at: r.created_at.unwrap_or_else(Utc::now),
                    updated_at: r.updated_at.unwrap_or_else(Utc::now),
                },
                "更新检验记录成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::conflict("检验记录状态已变化，请重试"),
        Err(e) => {
            tracing::error!("Failed to update quality inspection: {}", e);
            ApiResponse::server_error("更新检验记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:delete"])),
    delete,
    path = "/quality/inspections/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_inspection(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立检验记录作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的检验记录ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);
    let result = sqlx::query(
        r#"
        UPDATE mes.quality_inspections SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid
          AND status = ANY($3) AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .bind(InspectionStatus::editable_from())
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => ApiResponse::conflict("检验记录不存在、已删除或已完结"),
        Ok(_) => ApiResponse::success(id, "删除检验记录成功"),
        Err(e) => {
            tracing::error!("Failed to delete quality inspection: {}", e);
            ApiResponse::server_error("删除检验记录失败")
        }
    }
}

// ==================== APV-3: 质量让步审批端点（骨架） ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ConcessionApprovalStartRequest {
    pub reason: String,
    #[allow(dead_code)]
    pub concession_scope: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ConcessionApprovalDecisionRequest {
    pub approval_id: Uuid,
    pub comment: String,
    #[allow(dead_code)]
    pub expected_approval_version: i32,
}

/// 发起让步审批（failed→concession_received）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/quality/inspections/{id}/approval/start",
    tag = "QualityInspection",
    params(
        ("id" = String, Path, description = "检验记录ID"),
    ),
    request_body = ConcessionApprovalStartRequest,
    responses(
        (status = 200, description = "让步审批发起成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn start_concession_approval(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<ConcessionApprovalStartRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesConcessionApprove).await {
        return e;
    }
    // 校验当前 status=failed，创建 approval 记录并写入 audit log
    let approver_id = match claims.user_id() {
        Ok(uid) => uid,
        Err(_) => return ApiResponse::unauthorized("无效的用户身份"),
    };
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的检验记录上。
    let record_id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的检验记录ID"),
    };
    let approval_id = match create_approval_and_log_db(
        &state.db,
        "quality_inspection",
        record_id,
        InspectionStatus::Failed.as_db_str(),
        InspectionStatus::ConcessionReceived.as_db_str(),
        approver_id,
    )
    .await
    {
        Ok(aid) => aid,
        Err(e) => {
            tracing::error!("发起让步审批失败: {}", e);
            return ApiResponse::server_error("发起审批失败");
        }
    };
    ApiResponse::success(build_start_response(approval_id), "让步审批已发起")
}

/// 让步审批通过
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/quality/inspections/{id}/approval/approve",
    tag = "QualityInspection",
    params(
        ("id" = String, Path, description = "检验记录ID"),
    ),
    request_body = ConcessionApprovalDecisionRequest,
    responses(
        (status = 200, description = "让步审批通过成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn approve_concession(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<ConcessionApprovalDecisionRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesConcessionApprove).await {
        return e;
    }
    // 校验 approval_id 与版本，执行 failed→concession_received 转换并写入 audit log
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的检验记录上。
    let record_id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的检验记录ID"),
    };
    if let Err(e) = execute_transition_and_log_db(
        &state.db,
        Some("quality_inspections"),
        "quality_inspection",
        record_id,
        req.approval_id,
        InspectionStatus::Failed.as_db_str(),
        InspectionStatus::ConcessionReceived.as_db_str(),
    )
    .await
    {
        tracing::error!("让步审批通过失败: {}", e);
        return ApiResponse::server_error("审批通过失败");
    }
    ApiResponse::success(build_approve_response(req.approval_id), "让步审批通过成功")
}

/// 让步审批驳回
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/quality/inspections/{id}/approval/reject",
    tag = "QualityInspection",
    params(
        ("id" = String, Path, description = "检验记录ID"),
    ),
    request_body = ConcessionApprovalDecisionRequest,
    responses(
        (status = 200, description = "让步审批驳回成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn reject_concession(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<ConcessionApprovalDecisionRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesConcessionApprove).await {
        return e;
    }
    // 校验 approval_id 与版本，记录驳回并写入 audit log
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的检验记录上。
    let record_id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的检验记录ID"),
    };
    if let Err(e) = reject_and_log_db(
        &state.db,
        "quality_inspection",
        record_id,
        req.approval_id,
        &req.comment,
    )
    .await
    {
        tracing::error!("让步审批驳回失败: {}", e);
        return ApiResponse::server_error("审批驳回失败");
    }
    ApiResponse::success(build_reject_response(req.approval_id), "让步审批驳回成功")
}

#[cfg(test)]
mod tests {
    use super::effective_qualification_rate;

    #[test]
    fn recalculates_legacy_zero_rate_from_qualified_quantity() {
        let rate = effective_qualification_rate(500.0, 498.0, 2.0, 0.0);
        assert!((rate - 99.6).abs() < f64::EPSILON);
    }

    #[test]
    fn derives_qualified_quantity_from_unqualified_quantity() {
        let rate = effective_qualification_rate(500.0, 0.0, 2.0, 0.0);
        assert!((rate - 99.6).abs() < f64::EPSILON);
    }

    #[test]
    fn preserves_stored_rate_when_measurement_is_missing() {
        let rate = effective_qualification_rate(500.0, 0.0, 0.0, 88.0);
        assert!((rate - 88.0).abs() < f64::EPSILON);
    }

    #[test]
    fn preserves_stored_rate_for_zero_quantity() {
        let rate = effective_qualification_rate(0.0, 0.0, 0.0, 75.0);
        assert!((rate - 75.0).abs() < f64::EPSILON);
    }
}
