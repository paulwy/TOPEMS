use axum::{
    extract::Extension, extract::Path, extract::Query, extract::State, http::HeaderMap, Json,
};
use chrono::{DateTime, Utc};
use sqlx::types::BigDecimal;

use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_db::decimal::big_decimal_to_f64;

use topems_shared_core::response::ApiResponse;

use super::bom_status::BomStatus;
use super::models::*;

#[derive(Debug, sqlx::FromRow)]
struct MaterialBomRow {
    id: Uuid,
    bom_no: String,
    product_id: Option<Uuid>,
    product_name: String,
    product_code: String,
    version: Option<String>,
    status: Option<String>,
    description: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:material:read"])),
    path = "/boms",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
#[allow(clippy::as_conversions)]
pub async fn list_material_boms(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListMaterialBomsQuery>,
) -> ApiResponse<ListMaterialBomsResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::MaterialBomRead).await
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
            return ApiResponse::server_error("获取物料BOM列表失败");
        }
    };

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    let mut params: Vec<serde_json::Value> = Vec::new();
    let mut where_clause = String::new();

    if let Some(raw_status) = query.status.as_deref() {
        let raw_status = raw_status.trim();
        if !raw_status.is_empty() && !raw_status.eq_ignore_ascii_case("all") {
            let Some(status) = BomStatus::from_db_str(raw_status) else {
                return ApiResponse::bad_request("无效的物料BOM状态");
            };
            where_clause.push_str(" WHERE status = $1");
            params.push(serde_json::Value::String(status.as_db_str().to_string()));
        }
    }

    if let Some(search) = query.search {
        let pattern = format!("%{}%", search);
        if where_clause.is_empty() {
            where_clause.push_str(
                " WHERE (bom_no ILIKE $1 OR product_name ILIKE $1 OR product_code ILIKE $1)",
            );
        } else {
            where_clause.push_str(&format!(
                " AND (bom_no ILIKE ${} OR product_name ILIKE ${} OR product_code ILIKE ${})",
                params.len() + 1,
                params.len() + 1,
                params.len() + 1
            ));
        }
        params.push(serde_json::Value::String(pattern));
    }

    let count_sql = format!(
        "SELECT COUNT(*) as total FROM mes.material_boms{}",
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
            tracing::error!("Failed to count material BOMs: {}", e);
            return ApiResponse::server_error("获取物料BOM列表失败");
        }
    };

    let fetch_sql = format!(
        r#"
        SELECT 
            id, bom_no, product_id, product_name, product_code,
            version, status, description, created_at, updated_at
        FROM mes.material_boms
        {}
        ORDER BY created_at DESC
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

    let boms = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch material BOMs: {}", e);
            return ApiResponse::server_error("获取物料BOM列表失败");
        }
    };

    let boms_list: Vec<MaterialBomResponse> = boms
        .into_iter()
        .map(|r| MaterialBomResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
            bom_no: r.try_get::<String, _>("bom_no").unwrap_or_default(),
            product_id: r
                .try_get::<Option<Uuid>, _>("product_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
            product_code: r.try_get::<String, _>("product_code").unwrap_or_default(),
            version: r
                .try_get::<Option<String>, _>("version")
                .ok()
                .flatten()
                .unwrap_or_else(|| "1.0".to_string()),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "draft".to_string()),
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
        })
        .collect();

    ApiResponse::success(
        ListMaterialBomsResponse {
            boms: boms_list,
            total: total.unwrap_or(0),
            page,
            page_size,
        },
        "获取物料BOM列表成功",
    )
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
#[utoipa::path(
    security(("BearerAuth" = ["mes:material:create"])),
    post,
    path = "/boms",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_material_bom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateMaterialBomRequest>,
) -> ApiResponse<BomDetailResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::MaterialBomWrite).await
    {
        return e;
    }

    let now = Utc::now();
    let bom_no = format!(
        "BOM{}{:04}",
        now.format("%Y%m%d"),
        rand::random::<u16>() % 10000
    );

    // material_boms 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("创建物料BOM失败");
        }
    };

    // BOM 版本策略（「BOM版本策略」设置页真实生效）
    let policy =
        crate::modules::module_settings::load(&mut scope, tenant_id, "bom_version_policy").await;
    let scheme = crate::modules::module_settings::get_str(&policy, "version_scheme")
        .unwrap_or("sequential")
        .to_string();
    let allow_multiple_active =
        crate::modules::module_settings::get_bool(&policy, "allow_multiple_active")
            .unwrap_or(false);
    let requires_approval =
        crate::modules::module_settings::get_bool(&policy, "change_requires_approval")
            .unwrap_or(true);

    // 单版本策略：该产品已有生效版本时不许再建新版本（要么开启多版本并行，要么先停用旧版本）
    if !allow_multiple_active {
        if let Some(product_id) = req.product_id {
            let active_count = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM mes.material_boms
                WHERE product_id = $1 AND tenant_id = $2::uuid
                  AND status = 'active' AND deleted_at IS NULL
                "#,
            )
            .bind(product_id)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await;
            let active_count = match active_count {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "校验同产品生效 BOM 版本失败");
                    return ApiResponse::server_error("校验 BOM 版本策略失败，请重试");
                }
            };
            if active_count > 0 {
                return ApiResponse::bad_request(
                    "该产品已有生效中的 BOM 版本；如需多版本并行，请先在「BOM版本策略」开启「同物料多版本并行」",
                );
            }
        }
    }

    // 未指定版本号时按策略推导（顺序递增 / 主次版本）
    let version = match req.version.clone().filter(|v| !v.trim().is_empty()) {
        Some(v) => v,
        None => {
            let existing: Vec<String> = match req.product_id {
                Some(product_id) => match sqlx::query_scalar::<_, Option<String>>(
                    r#"
                    SELECT version FROM mes.material_boms
                    WHERE product_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
                    "#,
                )
                .bind(product_id)
                .bind(tenant_id)
                .fetch_all(&mut scope)
                .await
                {
                    Ok(v) => v.into_iter().flatten().collect(),
                    Err(e) => {
                        tracing::error!(error = %e, "查询已有 BOM 版本号失败，无法推导新版本");
                        return ApiResponse::server_error("推导 BOM 版本号失败，请重试");
                    }
                },
                None => Vec::new(),
            };
            super::utils::next_bom_version(&existing, &scheme)
        }
    };

    // 版本变更需审批：开启时新版本落 draft 待评审；关闭时直接生效
    let initial_status = if requires_approval {
        BomStatus::Draft
    } else {
        BomStatus::Active
    };

    let bom_result = sqlx::query_as::<_, MaterialBomRow>(
        r#"
        INSERT INTO mes.material_boms (
            bom_no, product_id, product_name, product_code,
            version, status, description, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9)
        RETURNING 
            id, bom_no, product_id, product_name, product_code,
            version, status, description, created_at, updated_at
        "#,
    )
    .bind(bom_no)
    .bind(req.product_id)
    .bind(req.product_name)
    .bind(req.product_code)
    .bind(version)
    .bind(initial_status.as_db_str())
    .bind(req.description)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let bom = match bom_result {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("Failed to create material BOM: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("创建物料BOM失败");
        }
    };

    let mut item_responses = Vec::new();
    for (idx, item) in req.items.iter().enumerate() {
        let item_result = sqlx::query!(
            r#"
            INSERT INTO mes.bom_items (
                bom_id, material_id, material_code, material_name,
                specification, unit, quantity, loss_rate, sequence, notes, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            RETURNING 
                id, bom_id, material_id, material_code, material_name,
                specification, unit, quantity, loss_rate, sequence, notes
            "#,
            bom.id,
            item.material_id,
            item.material_code.clone(),
            item.material_name.clone(),
            item.specification.clone(),
            item.unit.clone(),
            item.quantity
                .to_string()
                .parse::<BigDecimal>()
                .ok()
                .unwrap_or_else(|| BigDecimal::new(0.into(), 0)),
            item.loss_rate
                .unwrap_or(0.0)
                .to_string()
                .parse::<BigDecimal>()
                .ok()
                .unwrap_or_else(|| BigDecimal::new(0.into(), 0)),
            item.sequence.unwrap_or(idx as i32),
            item.notes.clone(),
            tenant_id,
        )
        .fetch_one(&mut scope)
        .await;

        match item_result {
            Ok(i) => {
                item_responses.push(BomItemResponse {
                    id: i.id.to_string(),
                    bom_id: i.bom_id.to_string(),
                    material_id: i.material_id.map(|u| u.to_string()),
                    material_code: i.material_code,
                    material_name: i.material_name,
                    specification: i.specification,
                    unit: i.unit,
                    quantity: big_decimal_to_f64(Some(i.quantity)),
                    loss_rate: big_decimal_to_f64(i.loss_rate),
                    sequence: i.sequence.unwrap_or(0),
                    notes: i.notes,
                });
            }
            Err(e) => {
                tracing::error!("Failed to create BOM item: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("创建BOM明细失败");
            }
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("创建物料BOM失败");
    }

    let bom_response = MaterialBomResponse {
        id: bom.id.to_string(),
        bom_no: bom.bom_no,
        product_id: bom.product_id.map(|u| u.to_string()),
        product_name: bom.product_name,
        product_code: bom.product_code,
        version: bom.version.unwrap_or_else(|| "1.0".to_string()),
        status: bom.status.unwrap_or_else(|| "draft".to_string()),
        description: bom.description,
        created_at: bom.created_at.unwrap_or_else(Utc::now),
        updated_at: bom.updated_at.unwrap_or_else(Utc::now),
    };

    ApiResponse::success(
        BomDetailResponse {
            bom: bom_response,
            items: item_responses,
        },
        "物料BOM创建成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:material:read"])),
    path = "/boms/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn get_material_bom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<BomDetailResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::MaterialBomRead).await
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
            return ApiResponse::server_error("获取物料BOM失败");
        }
    };

    let bom_result = sqlx::query!(
        r#"
        SELECT 
            id, bom_no, product_id, product_name, product_code,
            version, status, description, created_at, updated_at
        FROM mes.material_boms
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut scope)
    .await;

    let bom = match bom_result {
        Ok(Some(b)) => b,
        Ok(None) => return ApiResponse::not_found("物料BOM不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch material BOM: {}", e);
            return ApiResponse::server_error("获取物料BOM失败");
        }
    };

    let items_result = sqlx::query!(
        r#"
        SELECT 
            id, bom_id, material_id, material_code, material_name,
            specification, unit, quantity, loss_rate, sequence, notes
        FROM mes.bom_items
        WHERE bom_id = $1
        ORDER BY sequence ASC
        "#,
        id,
    )
    .fetch_all(&mut scope)
    .await;

    let items = match items_result {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("Failed to fetch BOM items: {}", e);
            return ApiResponse::server_error("获取BOM明细失败");
        }
    };

    let bom_response = MaterialBomResponse {
        id: bom.id.to_string(),
        bom_no: bom.bom_no,
        product_id: bom.product_id.map(|u| u.to_string()),
        product_name: bom.product_name,
        product_code: bom.product_code,
        version: bom.version.unwrap_or_else(|| "1.0".to_string()),
        status: bom.status.unwrap_or_else(|| "draft".to_string()),
        description: bom.description,
        created_at: bom.created_at.unwrap_or_else(Utc::now),
        updated_at: bom.updated_at.unwrap_or_else(Utc::now),
    };

    let item_responses: Vec<BomItemResponse> = items
        .into_iter()
        .map(|i| BomItemResponse {
            id: i.id.to_string(),
            bom_id: i.bom_id.to_string(),
            material_id: i.material_id.map(|u| u.to_string()),
            material_code: i.material_code,
            material_name: i.material_name,
            specification: i.specification,
            unit: i.unit,
            quantity: big_decimal_to_f64(Some(i.quantity)),
            loss_rate: big_decimal_to_f64(i.loss_rate),
            sequence: i.sequence.unwrap_or(0),
            notes: i.notes,
        })
        .collect();

    ApiResponse::success(
        BomDetailResponse {
            bom: bom_response,
            items: item_responses,
        },
        "获取物料BOM成功",
    )
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
#[utoipa::path(
    security(("BearerAuth" = ["mes:material:update"])),
    put,
    path = "/boms/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_material_bom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateMaterialBomRequest>,
) -> ApiResponse<BomDetailResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::MaterialBomWrite).await
    {
        return e;
    }

    let now = Utc::now();

    // material_boms 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("更新物料BOM失败");
        }
    };

    let status = match req.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match BomStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的物料BOM状态"),
        },
    };
    let bom_result = sqlx::query_as::<_, MaterialBomRow>(
        r#"
        UPDATE mes.material_boms SET
            version = COALESCE($2, version),
            status = COALESCE($3, status),
            description = COALESCE($4, description),
            updated_at = $5
        WHERE id = $1
        RETURNING 
            id, bom_no, product_id, product_name, product_code,
            version, status, description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(req.version)
    .bind(status.map(BomStatus::as_db_str))
    .bind(req.description)
    .bind(now)
    .fetch_optional(&mut scope)
    .await;

    let _bom = match bom_result {
        Ok(Some(b)) => b,
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::not_found("物料BOM不存在");
        }
        Err(e) => {
            tracing::error!("Failed to update material BOM: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("更新物料BOM失败");
        }
    };

    if let Some(items) = req.items {
        let _ = sqlx::query!("DELETE FROM mes.bom_items WHERE bom_id = $1", id)
            .execute(&mut scope)
            .await;

        // 子表从父行继承租户：以父行当前租户为准（服务身份更新他人租户行时也不会写出 nil 子行）。
        let parent_tenant_row = sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT tenant_id FROM mes.material_boms WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut scope)
        .await;
        let parent_tenant = match parent_tenant_row {
            Ok(v) => v.flatten(),
            Err(e) => {
                tracing::error!(error = %e, bom_id = %id, "查询 BOM 父行租户失败");
                return ApiResponse::server_error("校验 BOM 租户失败，请重试");
            }
        };
        let item_tenant = parent_tenant.or(Some(tenant_id));

        for (idx, item) in items.iter().enumerate() {
            let _ = sqlx::query!(
                r#"
                INSERT INTO mes.bom_items (
                    bom_id, material_id, material_code, material_name,
                    specification, unit, quantity, loss_rate, sequence, notes, tenant_id
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                "#,
                id,
                item.material_id,
                item.material_code.clone(),
                item.material_name.clone(),
                item.specification.clone(),
                item.unit.clone(),
                item.quantity
                    .to_string()
                    .parse::<BigDecimal>()
                    .ok()
                    .unwrap_or_else(|| BigDecimal::new(0.into(), 0)),
                item.loss_rate
                    .unwrap_or(0.0)
                    .to_string()
                    .parse::<BigDecimal>()
                    .ok()
                    .unwrap_or_else(|| BigDecimal::new(0.into(), 0)),
                item.sequence.unwrap_or(idx as i32),
                item.notes.clone(),
                item_tenant,
            )
            .execute(&mut scope)
            .await;
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("更新物料BOM失败");
    }
    // 下游 handler 会重新取同一把请求事务锁，必须先释放
    drop(guard);

    get_material_bom(
        State(AppState {
            auth_state: state.auth_state.clone(),
            pool: state.pool.clone(),
            db: state.db.clone(),
            health_config: state.health_config.clone(),
            event_publisher: state.event_publisher.clone(),
            erp_client: None,
            dict_cache: state.dict_cache.clone(),
        }),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:material:delete"])),
    delete,
    path = "/boms/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_material_bom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::MaterialBomWrite).await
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除物料BOM失败");
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE mes.material_boms SET deleted_at = NOW()
        WHERE id = $1 AND status = 'draft'
        "#,
        id,
    )
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to delete material BOM: {}", e);
            return ApiResponse::server_error("删除物料BOM失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("删除物料BOM失败");
    }

    if result.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "物料BOM删除成功")
    } else {
        ApiResponse::not_found("物料BOM不存在或状态不允许删除")
    }
}
