use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

use super::big_decimal_to_f64;
use super::standard_status::{normalize_quality_standard_status, QUALITY_STANDARD_STATUSES};

#[derive(Debug, Clone, Deserialize)]
pub struct ListStandardsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
    inspection_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StandardValueInput {
    pub item_name: String,
    pub lower_limit: Option<f64>,
    pub upper_limit: Option<f64>,
    pub unit: Option<String>,
    pub inspection_method: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateStandardRequest {
    pub code: String,
    pub name: String,
    pub product_code: Option<String>,
    pub product_name: Option<String>,
    pub inspection_type: String,
    pub standard_values: Option<Vec<StandardValueInput>>,
    pub status: Option<String>,
    pub version: Option<String>,
    pub effective_date: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateStandardRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub product_code: Option<String>,
    pub product_name: Option<String>,
    pub inspection_type: Option<String>,
    pub standard_values: Option<Vec<StandardValueInput>>,
    pub status: Option<String>,
    pub version: Option<String>,
    pub effective_date: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StandardValueResponse {
    pub id: String,
    pub standard_id: String,
    pub item_name: String,
    pub lower_limit: Option<f64>,
    pub upper_limit: Option<f64>,
    pub unit: Option<String>,
    pub inspection_method: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StandardResponse {
    pub id: String,
    pub code: String,
    pub name: String,
    pub product_code: Option<String>,
    pub product_name: Option<String>,
    pub inspection_type: String,
    pub standard_values: Vec<StandardValueResponse>,
    pub status: String,
    pub version: Option<String>,
    pub effective_date: Option<String>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/standards",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
#[allow(clippy::as_conversions)]
pub async fn list_standards(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListStandardsQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    // 租户作用域读：quality_standards / quality_standard_values 受 RLS 保护，
    // 裸 pool 无 app.tenant_id GUC 会返回 0 行。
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
            return ApiResponse::server_error("获取质量标准列表失败");
        }
    };

    let mut params: Vec<serde_json::Value> = Vec::new();
    let mut where_clause = String::new();

    if let Some(status) = query.status {
        where_clause.push_str(" WHERE qs.status = $1");
        params.push(serde_json::Value::String(status));
    }

    if let Some(inspection_type) = query.inspection_type {
        let idx = params.len() + 1;
        if where_clause.is_empty() {
            where_clause.push_str(&format!(" WHERE qs.inspection_type = ${}", idx));
        } else {
            where_clause.push_str(&format!(" AND qs.inspection_type = ${}", idx));
        }
        params.push(serde_json::Value::String(inspection_type));
    }

    if let Some(search) = query.search {
        let pattern = format!("%{}%", search);
        let idx = params.len() + 1;
        if where_clause.is_empty() {
            where_clause.push_str(&format!(
                " WHERE (qs.code ILIKE ${} OR qs.name ILIKE ${} OR qs.product_code ILIKE ${})",
                idx, idx, idx
            ));
        } else {
            where_clause.push_str(&format!(
                " AND (qs.code ILIKE ${} OR qs.name ILIKE ${} OR qs.product_code ILIKE ${})",
                idx, idx, idx
            ));
        }
        params.push(serde_json::Value::String(pattern));
    }

    let count_sql = format!(
        "SELECT COUNT(*) as total FROM mes.quality_standards qs{}",
        where_clause
    );
    let mut count_query = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql));
    for p in &params {
        // params 仅由本函数 push 的 String 变体组成，as_str 恒有值；兜底空串仅为消除 unwrap（杜绝 panic），正常路径行为不变
        count_query = count_query.bind(p.as_str().unwrap_or(""));
    }
    let count_result = count_query.fetch_one(&mut scope).await;
    let total: Option<i64> = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count quality standards: {}", e);
            return ApiResponse::server_error("获取质量标准列表失败");
        }
    };

    let fetch_sql = format!(
        r#"
        SELECT
            qs.id, qs.code, qs.name, qs.product_code, qs.product_name,
            qs.inspection_type, qs.status, qs.version::text,
            qs.effective_date, qs.description,
            qs.created_at, qs.updated_at
        FROM mes.quality_standards qs
        {}
        ORDER BY qs.created_at DESC
        LIMIT ${} OFFSET ${}
        "#,
        where_clause,
        params.len() + 1,
        params.len() + 2
    );
    let mut fetch_query = sqlx::query(sqlx::AssertSqlSafe(fetch_sql));
    for p in &params {
        // params 仅由本函数 push 的 String 变体组成，as_str 恒有值；兜底空串仅为消除 unwrap（杜绝 panic），正常路径行为不变
        fetch_query = fetch_query.bind(p.as_str().unwrap_or(""));
    }
    fetch_query = fetch_query.bind(page_size).bind(offset);

    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality standards: {}", e);
            return ApiResponse::server_error("获取质量标准列表失败");
        }
    };

    let standard_ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
        .collect();

    let mut values_map: std::collections::HashMap<Uuid, Vec<StandardValueResponse>> =
        std::collections::HashMap::new();

    if !standard_ids.is_empty() {
        let values_result = sqlx::query!(
            r#"
            SELECT
                qsv.id, qsv.standard_id, qsv.item_name, qsv.lower_limit,
                qsv.upper_limit, qsv.unit, qsv.inspection_method, qsv.remark
            FROM mes.quality_standard_values qsv
            WHERE qsv.standard_id = ANY($1)
            "#,
            &standard_ids,
        )
        .fetch_all(&mut scope)
        .await;

        if let Ok(value_rows) = values_result {
            for v in value_rows {
                let sid = v.standard_id;
                values_map.entry(sid.unwrap_or_default()).or_default().push(
                    StandardValueResponse {
                        id: v.id.to_string(),
                        standard_id: sid.map(|u| u.to_string()).unwrap_or_default(),
                        item_name: v.item_name.unwrap_or_default(),
                        lower_limit: Some(big_decimal_to_f64(v.lower_limit)),
                        upper_limit: Some(big_decimal_to_f64(v.upper_limit)),
                        unit: v.unit,
                        inspection_method: v.inspection_method,
                        remark: v.remark,
                    },
                );
            }
        }
    }

    let standards: Vec<StandardResponse> = rows
        .into_iter()
        .map(|r| {
            let sid = r.try_get::<Uuid, _>("id").unwrap_or_default();
            let values = values_map.remove(&sid).unwrap_or_default();
            StandardResponse {
                id: sid.to_string(),
                code: r.try_get::<String, _>("code").unwrap_or_default(),
                name: r.try_get::<String, _>("name").unwrap_or_default(),
                product_code: r
                    .try_get::<Option<String>, _>("product_code")
                    .ok()
                    .flatten(),
                product_name: r
                    .try_get::<Option<String>, _>("product_name")
                    .ok()
                    .flatten(),
                inspection_type: r
                    .try_get::<String, _>("inspection_type")
                    .unwrap_or_default(),
                standard_values: values,
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "active".to_string()),
                version: r.try_get::<Option<String>, _>("version").ok().flatten(),
                effective_date: r
                    .try_get::<Option<String>, _>("effective_date")
                    .ok()
                    .flatten(),
                description: r.try_get::<Option<String>, _>("description").ok().flatten(),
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
            "standards": standards,
            "total": total.unwrap_or(0),
            "page": page,
            "page_size": page_size,
        }),
        "获取质量标准列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/standards/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
pub async fn get_standard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<StandardResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的质量标准ID");
        }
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
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取质量标准失败");
        }
    };

    let standard_result = sqlx::query!(
        r#"
        SELECT
            qs.id, qs.code, qs.name, qs.product_code, qs.product_name,
            qs.inspection_type, qs.status, qs.version,
            qs.effective_date, qs.description,
            qs.created_at, qs.updated_at
        FROM mes.quality_standards qs
        WHERE qs.id = $1
        "#,
        uuid,
    )
    .fetch_one(&mut scope)
    .await;

    let standard = match standard_result {
        Ok(r) => r,
        Err(sqlx::Error::RowNotFound) => {
            return ApiResponse::not_found("质量标准不存在");
        }
        Err(e) => {
            tracing::error!("Failed to get quality standard: {}", e);
            return ApiResponse::server_error("获取质量标准失败");
        }
    };

    let values_result = sqlx::query!(
        r#"
        SELECT
            qsv.id, qsv.standard_id, qsv.item_name, qsv.lower_limit,
            qsv.upper_limit, qsv.unit, qsv.inspection_method, qsv.remark
        FROM mes.quality_standard_values qsv
        WHERE qsv.standard_id = $1
        "#,
        uuid,
    )
    .fetch_all(&mut scope)
    .await;

    let standard_values: Vec<StandardValueResponse> = match values_result {
        Ok(rows) => rows
            .into_iter()
            .map(|v| StandardValueResponse {
                id: v.id.to_string(),
                standard_id: v.standard_id.map(|u| u.to_string()).unwrap_or_default(),
                item_name: v.item_name.unwrap_or_default(),
                lower_limit: Some(big_decimal_to_f64(v.lower_limit)),
                upper_limit: Some(big_decimal_to_f64(v.upper_limit)),
                unit: v.unit,
                inspection_method: v.inspection_method,
                remark: v.remark,
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to get standard values: {}", e);
            Vec::new()
        }
    };

    ApiResponse::success(
        StandardResponse {
            id: standard.id.to_string(),
            code: standard.code.unwrap_or_default(),
            name: standard.name,
            product_code: standard.product_code,
            product_name: standard.product_name,
            inspection_type: standard.inspection_type.unwrap_or_default(),
            standard_values,
            status: standard.status.unwrap_or_else(|| "active".to_string()),
            version: standard.version.map(|v| v.to_string()),
            effective_date: standard.effective_date.map(|d| d.to_string()),
            description: standard.description,
            created_at: standard.created_at.unwrap_or_else(Utc::now),
            updated_at: standard.updated_at.unwrap_or_else(Utc::now),
        },
        "获取质量标准成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:create"])),
    post,
    path = "/quality/standards",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_standard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateStandardRequest>,
) -> ApiResponse<StandardResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let status = match body.status.as_deref() {
        Some(raw) => match normalize_quality_standard_status(raw) {
            Some(v) => v,
            None => {
                return ApiResponse::bad_request(&format!(
                    "非法质量标准状态：{raw}，允许 {}",
                    QUALITY_STANDARD_STATUSES.join("/")
                ))
            }
        },
        None => "active",
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut tx = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("创建质量标准失败");
        }
    };

    let effective_date = body.effective_date.as_ref().and_then(|s| {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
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
    });
    let tenant_id = get_tenant_id(&claims);
    let standard_result = sqlx::query_unchecked!(
        r#"
        INSERT INTO mes.quality_standards (
            code, name, product_code, product_name, inspection_type,
            status, version, effective_date, description, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING
            id, code, name, product_code, product_name,
            inspection_type, status, version,
            effective_date, description,
            created_at, updated_at
        "#,
        body.code,
        body.name,
        body.product_code,
        body.product_name,
        body.inspection_type,
        status,
        body.version,
        effective_date,
        body.description,
        tenant_id,
    )
    .fetch_one(&mut tx)
    .await;

    let standard = match standard_result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create quality standard: {}", e);
            let _ = tx.rollback().await;
            return ApiResponse::server_error("创建质量标准失败");
        }
    };

    let mut values: Vec<StandardValueResponse> = Vec::new();

    if let Some(standard_values) = &body.standard_values {
        for v in standard_values {
            let lower_limit = v
                .lower_limit
                .and_then(|x| BigDecimal::from_str(&x.to_string()).ok());
            let upper_limit = v
                .upper_limit
                .and_then(|x| BigDecimal::from_str(&x.to_string()).ok());

            let value_result = sqlx::query!(
                r#"
                INSERT INTO mes.quality_standard_values (
                    standard_id, item_name, lower_limit, upper_limit,
                    unit, inspection_method, remark, tenant_id
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                RETURNING id, standard_id, item_name, lower_limit, upper_limit,
                    unit, inspection_method, remark
                "#,
                standard.id,
                v.item_name,
                lower_limit,
                upper_limit,
                v.unit,
                v.inspection_method,
                v.remark,
                tenant_id,
            )
            .fetch_one(&mut tx)
            .await;

            match value_result {
                Ok(r) => {
                    values.push(StandardValueResponse {
                        id: r.id.to_string(),
                        standard_id: r.standard_id.map(|u| u.to_string()).unwrap_or_default(),
                        item_name: r.item_name.unwrap_or_default(),
                        lower_limit: Some(big_decimal_to_f64(r.lower_limit)),
                        upper_limit: Some(big_decimal_to_f64(r.upper_limit)),
                        unit: r.unit,
                        inspection_method: r.inspection_method,
                        remark: r.remark,
                    });
                }
                Err(e) => {
                    tracing::error!("Failed to insert standard value: {}", e);
                    let _ = tx.rollback().await;
                    return ApiResponse::server_error("创建质量标准值失败");
                }
            }
        }
    }

    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("创建质量标准失败");
    }

    ApiResponse::success(
        StandardResponse {
            id: standard.id.to_string(),
            code: standard.code.unwrap_or_default(),
            name: standard.name,
            product_code: standard.product_code,
            product_name: standard.product_name,
            inspection_type: standard.inspection_type.unwrap_or_default(),
            standard_values: values,
            status: standard.status.unwrap_or_else(|| "active".to_string()),
            version: standard.version.map(|v| v.to_string()),
            effective_date: standard.effective_date,
            description: standard.description,
            created_at: standard.created_at.unwrap_or_else(Utc::now),
            updated_at: standard.updated_at.unwrap_or_else(Utc::now),
        },
        "创建质量标准成功",
    )
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct StandardUpdateRow {
    id: Uuid,
    code: Option<String>,
    name: String,
    product_code: Option<String>,
    product_name: Option<String>,
    inspection_type: Option<String>,
    status: Option<String>,
    version: Option<i32>,
    // date-type-convention: exempt — DB 历史列为 text，字段承载展示串，非时间序列化
    effective_date: Option<String>,
    description: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:update"])),
    put,
    path = "/quality/standards/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_standard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateStandardRequest>,
) -> ApiResponse<StandardResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的质量标准ID");
        }
    };
    let tenant_id = get_tenant_id(&claims);
    let target_status = match body.status.as_deref() {
        Some(raw) => match normalize_quality_standard_status(raw) {
            Some(v) => Some(v),
            None => {
                return ApiResponse::bad_request(&format!(
                    "非法质量标准状态：{raw}，允许 {}",
                    QUALITY_STANDARD_STATUSES.join("/")
                ))
            }
        },
        None => None,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut tx = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("更新质量标准失败");
        }
    };

    let current = match sqlx::query_scalar::<_, Option<String>>(
        "SELECT status FROM mes.quality_standards WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut tx)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => {
            let _ = tx.rollback().await;
            return ApiResponse::not_found("质量标准不存在");
        }
        Err(e) => {
            tracing::error!("Failed to read quality standard status: {}", e);
            let _ = tx.rollback().await;
            return ApiResponse::server_error("更新质量标准失败");
        }
    };
    if current
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case("archived"))
    {
        let _ = tx.rollback().await;
        return ApiResponse::conflict("已归档的质量标准不可编辑");
    }

    let standard_result = sqlx::query_as::<_, StandardUpdateRow>(
        r#"
        UPDATE mes.quality_standards
        SET
            code = COALESCE($1, code),
            name = COALESCE($2, name),
            product_code = COALESCE($3, product_code),
            product_name = COALESCE($4, product_name),
            inspection_type = COALESCE($5, inspection_type),
            status = COALESCE($6, status),
            version = COALESCE($7::int, version),
            effective_date = COALESCE($8, effective_date),
            description = COALESCE($9, description),
            updated_at = NOW()
        WHERE id = $10 AND tenant_id = $11::uuid
          AND status IS NOT DISTINCT FROM $12 AND deleted_at IS NULL
        RETURNING
            id, code, name, product_code, product_name,
            inspection_type, status, version,
            effective_date, description,
            created_at, updated_at
        "#,
    )
    .bind(body.code)
    .bind(body.name)
    .bind(body.product_code)
    .bind(body.product_name)
    .bind(body.inspection_type)
    .bind(target_status)
    .bind(body.version)
    .bind(body.effective_date)
    .bind(body.description)
    .bind(uuid)
    .bind(tenant_id)
    .bind(current)
    .fetch_one(&mut tx)
    .await;

    let standard = match standard_result {
        Ok(r) => r,
        Err(sqlx::Error::RowNotFound) => {
            let _ = tx.rollback().await;
            return ApiResponse::not_found("质量标准不存在");
        }
        Err(e) => {
            tracing::error!("Failed to update quality standard: {}", e);
            let _ = tx.rollback().await;
            return ApiResponse::server_error("更新质量标准失败");
        }
    };

    let mut values: Vec<StandardValueResponse> = Vec::new();

    if let Some(standard_values) = &body.standard_values {
        let delete_result = sqlx::query!(
            r#"
            UPDATE mes.quality_standard_values SET deleted_at = NOW() WHERE standard_id = $1
            "#,
            uuid,
        )
        .execute(&mut tx)
        .await;

        if let Err(e) = delete_result {
            tracing::error!("Failed to clear standard values: {}", e);
            let _ = tx.rollback().await;
            return ApiResponse::server_error("更新质量标准值失败");
        }

        for v in standard_values {
            let lower_limit = v
                .lower_limit
                .and_then(|x| BigDecimal::from_str(&x.to_string()).ok());
            let upper_limit = v
                .upper_limit
                .and_then(|x| BigDecimal::from_str(&x.to_string()).ok());

            let value_result = sqlx::query!(
                r#"
                INSERT INTO mes.quality_standard_values (
                    standard_id, item_name, lower_limit, upper_limit,
                    unit, inspection_method, remark, tenant_id
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                RETURNING id, standard_id, item_name, lower_limit, upper_limit,
                    unit, inspection_method, remark
                "#,
                uuid,
                v.item_name,
                lower_limit,
                upper_limit,
                v.unit,
                v.inspection_method,
                v.remark,
                tenant_id,
            )
            .fetch_one(&mut tx)
            .await;

            match value_result {
                Ok(r) => {
                    values.push(StandardValueResponse {
                        id: r.id.to_string(),
                        standard_id: r.standard_id.map(|u| u.to_string()).unwrap_or_default(),
                        item_name: r.item_name.unwrap_or_default(),
                        lower_limit: Some(big_decimal_to_f64(r.lower_limit)),
                        upper_limit: Some(big_decimal_to_f64(r.upper_limit)),
                        unit: r.unit,
                        inspection_method: r.inspection_method,
                        remark: r.remark,
                    });
                }
                Err(e) => {
                    tracing::error!("Failed to insert standard value: {}", e);
                    let _ = tx.rollback().await;
                    return ApiResponse::server_error("更新质量标准值失败");
                }
            }
        }
    } else {
        let values_result = sqlx::query!(
            r#"
            SELECT
                qsv.id, qsv.standard_id, qsv.item_name, qsv.lower_limit,
                qsv.upper_limit, qsv.unit, qsv.inspection_method, qsv.remark
            FROM mes.quality_standard_values qsv
            WHERE qsv.standard_id = $1
            "#,
            uuid,
        )
        .fetch_all(&mut tx)
        .await;

        if let Ok(rows) = values_result {
            for v in rows {
                values.push(StandardValueResponse {
                    id: v.id.to_string(),
                    standard_id: v.standard_id.map(|u| u.to_string()).unwrap_or_default(),
                    item_name: v.item_name.unwrap_or_default(),
                    lower_limit: Some(big_decimal_to_f64(v.lower_limit)),
                    upper_limit: Some(big_decimal_to_f64(v.upper_limit)),
                    unit: v.unit,
                    inspection_method: v.inspection_method,
                    remark: v.remark,
                });
            }
        }
    }

    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("更新质量标准失败");
    }

    ApiResponse::success(
        StandardResponse {
            id: standard.id.to_string(),
            code: standard.code.unwrap_or_default(),
            name: standard.name,
            product_code: standard.product_code,
            product_name: standard.product_name,
            inspection_type: standard.inspection_type.unwrap_or_default(),
            standard_values: values,
            status: standard.status.unwrap_or_else(|| "active".to_string()),
            version: standard.version.map(|v| v.to_string()),
            effective_date: standard.effective_date,
            description: standard.description,
            created_at: standard.created_at.unwrap_or_else(Utc::now),
            updated_at: standard.updated_at.unwrap_or_else(Utc::now),
        },
        "更新质量标准成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:delete"])),
    delete,
    path = "/quality/standards/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_standard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的质量标准ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除质量标准失败");
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.quality_standards SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => {
            let _ = scope.rollback().await;
            ApiResponse::not_found("质量标准不存在或已删除")
        }
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交质量标准事务失败: {}", e);
                return ApiResponse::server_error("删除质量标准失败");
            }
            ApiResponse::success(id, "删除质量标准成功")
        }
        Err(e) => {
            tracing::error!("Failed to delete quality standard: {}", e);
            ApiResponse::server_error("删除质量标准失败")
        }
    }
}
