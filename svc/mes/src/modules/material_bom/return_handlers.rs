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

use super::models::*;
use super::return_status::MaterialReturnStatus;

#[derive(Debug, sqlx::FromRow)]
struct MaterialReturnRow {
    id: Uuid,
    return_no: String,
    order_id: Option<Uuid>,
    order_no: Option<String>,
    status: Option<String>,
    warehouse_id: Option<Uuid>,
    operator_id: Option<Uuid>,
    return_time: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:material_return:create"])),
    post,
    path = "/material-returns",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_material_return(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateMaterialReturnRequest>,
) -> ApiResponse<MaterialReturnResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MaterialBomReturn).await {
        return e;
    }

    let now = Utc::now();
    let return_no = format!(
        "MR{}{:04}",
        now.format("%Y%m%d"),
        rand::random::<u16>() % 10000
    );

    // material_returns 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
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
            return ApiResponse::server_error("创建物料退库单失败");
        }
    };

    let order_no = if let Some(order_id) = req.order_id {
        let order = sqlx::query!(
            r#"SELECT order_number AS order_no FROM mes.production_orders WHERE id = $1"#,
            order_id
        )
        .fetch_optional(&mut scope)
        .await
        .ok()
        .flatten();
        order.map(|o| o.order_no)
    } else {
        None
    };

    let order_no_flat = order_no;
    let order_no_arg = order_no_flat;
    let return_result = sqlx::query_as::<_, MaterialReturnRow>(
        r#"
        INSERT INTO mes.material_returns (
            return_no, order_id, order_no, status,
            warehouse_id, operator_id, notes, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9)
        RETURNING 
            id, return_no, order_id, order_no, status,
            warehouse_id, operator_id, return_time, notes,
            created_at, updated_at
        "#,
    )
    .bind(return_no)
    .bind(req.order_id)
    .bind(order_no_arg.unwrap_or_default())
    .bind(MaterialReturnStatus::DEFAULT.as_db_str())
    .bind(req.warehouse_id)
    .bind(req.operator_id)
    .bind(req.notes)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let return_record = match return_result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create material return: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("创建物料退库单失败");
        }
    };

    for item in &req.items {
        if let Err(e) = sqlx::query!(
            r#"
            INSERT INTO mes.material_return_items (
                return_id, material_id, material_code, material_name,
                unit, quantity, reason, batch_no, notes, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
            return_record.id,
            item.material_id,
            item.material_code.clone(),
            item.material_name.clone(),
            item.unit.clone(),
            item.quantity
                .to_string()
                .parse::<BigDecimal>()
                .ok()
                .unwrap_or_else(|| BigDecimal::new(0.into(), 0)),
            item.reason.clone(),
            item.batch_no.clone(),
            item.notes.clone(),
            tenant_id,
        )
        .execute(&mut scope)
        .await
        {
            tracing::error!("保存物料退库明细失败: {}", e);
            return ApiResponse::server_error("保存物料退库明细失败");
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("创建物料退库单失败");
    }

    let response = MaterialReturnResponse {
        id: return_record.id.to_string(),
        return_no: return_record.return_no,
        order_id: return_record.order_id.map(|u| u.to_string()),
        order_no: return_record.order_no,
        status: return_record
            .status
            .unwrap_or_else(|| "pending".to_string()),
        warehouse_id: return_record.warehouse_id.map(|u| u.to_string()),
        operator_id: return_record.operator_id.map(|u| u.to_string()),
        return_time: return_record.return_time.map(|d| d.to_rfc3339()),
        notes: return_record.notes,
        created_at: return_record.created_at.unwrap_or_else(Utc::now),
        updated_at: return_record.updated_at.unwrap_or_else(Utc::now),
    };

    ApiResponse::success(response, "物料退库单创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:material:read"])),
    path = "/material-returns",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
#[allow(clippy::as_conversions)]
pub async fn list_material_returns(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListMaterialReturnsQuery>,
) -> ApiResponse<ListMaterialReturnsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MaterialBomRead).await {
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
            return ApiResponse::server_error("获取物料退库单列表失败");
        }
    };

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    // 固定占位符：$1 status、$2 search（两列共用）、$3/$4 LIMIT/OFFSET。
    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            let Some(status) = MaterialReturnStatus::from_db_str(raw) else {
                return ApiResponse::bad_request("无效的物料退库状态");
            };
            Some(status.as_db_str().to_string())
        }
        _ => None,
    };
    let search: Option<String> = query.search.map(|s| format!("%{}%", s));

    macro_rules! mret_where {
        () => {
            " WHERE ($1::text IS NULL OR status = $1::text) \
             AND ($2::text IS NULL OR return_no ILIKE $2::text OR order_no ILIKE $2::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.material_returns",
        mret_where!()
    );

    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(status.as_deref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count material returns: {}", e);
            return ApiResponse::server_error("获取物料退库单列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT 
            id, return_no, order_id, order_no, status,
            warehouse_id, operator_id, return_time, notes,
            created_at, updated_at
        FROM mes.material_returns"#,
        mret_where!(),
        r#"
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let returns = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch material returns: {}", e);
            return ApiResponse::server_error("获取物料退库单列表失败");
        }
    };

    let return_list: Vec<MaterialReturnResponse> = returns
        .into_iter()
        .map(|r| MaterialReturnResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
            return_no: r.try_get::<String, _>("return_no").unwrap_or_default(),
            order_id: r
                .try_get::<Option<Uuid>, _>("order_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            order_no: r.try_get::<Option<String>, _>("order_no").ok().flatten(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "pending".to_string()),
            warehouse_id: r
                .try_get::<Option<Uuid>, _>("warehouse_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            operator_id: r
                .try_get::<Option<Uuid>, _>("operator_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            return_time: r
                .try_get::<Option<DateTime<Utc>>, _>("return_time")
                .ok()
                .flatten()
                .map(|d| d.to_rfc3339()),
            notes: r.try_get::<Option<String>, _>("notes").ok().flatten(),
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
        ListMaterialReturnsResponse {
            returns: return_list,
            total,
            page,
            page_size,
        },
        "获取物料退库单列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:material:read"])),
    path = "/material-returns/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn get_material_return(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MaterialBomRead).await {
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
            return ApiResponse::server_error("获取物料退库单失败");
        }
    };

    let return_result = sqlx::query!(
        r#"
        SELECT id, return_no, order_id, order_no, status,
            warehouse_id, operator_id, return_time, notes,
            created_at, updated_at
        FROM mes.material_returns
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut scope)
    .await;

    let return_record = match return_result {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("物料退库单不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch material return: {}", e);
            return ApiResponse::server_error("获取物料退库单失败");
        }
    };

    let items_result = sqlx::query!(
        r#"
        SELECT id, return_id, material_id, material_code, material_name,
            unit, quantity, reason, batch_no, notes
        FROM mes.material_return_items
        WHERE return_id = $1
        ORDER BY id ASC
        "#,
        id,
    )
    .fetch_all(&mut scope)
    .await;

    let items = match items_result {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("Failed to fetch return items: {}", e);
            return ApiResponse::server_error("获取退库单明细失败");
        }
    };

    let return_json = serde_json::json!({
        "id": return_record.id.to_string(),
        "return_no": return_record.return_no,
        "order_id": return_record.order_id.map(|u| u.to_string()),
        "order_no": return_record.order_no,
        "status": return_record.status.unwrap_or_else(|| "pending".to_string()),
        "warehouse_id": return_record.warehouse_id.map(|u| u.to_string()),
        "operator_id": return_record.operator_id.map(|u| u.to_string()),
        "return_time": return_record.return_time,
        "notes": return_record.notes,
        "created_at": return_record.created_at.unwrap_or_else(Utc::now),
        "updated_at": return_record.updated_at.unwrap_or_else(Utc::now),
        "items": items.iter().map(|i| serde_json::json!({
            "id": i.id.to_string(),
            "return_id": i.return_id.to_string(),
            "material_id": i.material_id.map(|u| u.to_string()),
            "material_code": i.material_code,
            "material_name": i.material_name,
            "unit": i.unit,
            "quantity": big_decimal_to_f64(Some(i.quantity.clone())),
            "reason": i.reason,
            "batch_no": i.batch_no,
            "notes": i.notes,
        })).collect::<Vec<_>>(),
    });

    ApiResponse::success(return_json, "获取物料退库单成功")
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:material_return:update"])),
    put,
    path = "/material-returns/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_material_return(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMaterialReturnRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MaterialBomReturn).await {
        return e;
    }

    let now = Utc::now();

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
            return ApiResponse::server_error("更新物料退库单失败");
        }
    };

    let status = match req.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match MaterialReturnStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的物料退库状态"),
        },
    };
    let result = sqlx::query_as::<_, MaterialReturnRow>(
        r#"
        UPDATE mes.material_returns SET
            status = COALESCE($2, status),
            warehouse_id = COALESCE($3, warehouse_id),
            operator_id = COALESCE($4, operator_id),
            notes = COALESCE($5, notes),
            return_time = CASE WHEN $2 = $7 AND return_time IS NULL THEN $6 ELSE return_time END,
            updated_at = $6
        WHERE id = $1
        RETURNING id, return_no, order_id, order_no, status,
            warehouse_id, operator_id, return_time, notes,
            created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(status.map(MaterialReturnStatus::as_db_str))
    .bind(req.warehouse_id)
    .bind(req.operator_id)
    .bind(req.notes)
    .bind(now)
    .bind(MaterialReturnStatus::Returned.as_db_str())
    .fetch_optional(&mut scope)
    .await;

    let return_record = match result {
        Ok(Some(r)) => r,
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::not_found("物料退库单不存在");
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to update material return: {}", e);
            return ApiResponse::server_error("更新物料退库单失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("更新物料退库单失败");
    }

    let return_json = serde_json::json!({
        "id": return_record.id.to_string(),
        "return_no": return_record.return_no,
        "order_id": return_record.order_id.map(|u| u.to_string()),
        "order_no": return_record.order_no,
        "status": return_record.status.unwrap_or_else(|| "pending".to_string()),
        "warehouse_id": return_record.warehouse_id.map(|u| u.to_string()),
        "operator_id": return_record.operator_id.map(|u| u.to_string()),
        "return_time": return_record.return_time,
        "notes": return_record.notes,
        "created_at": return_record.created_at.unwrap_or_else(Utc::now),
        "updated_at": return_record.updated_at.unwrap_or_else(Utc::now),
    });

    ApiResponse::success(return_json, "物料退库单更新成功")
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:material_return:delete"])),
    delete,
    path = "/material-returns/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_material_return(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MaterialBomReturn).await {
        return e;
    }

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
            return ApiResponse::server_error("删除物料退库单失败");
        }
    };

    if let Err(e) = sqlx::query!(
        "DELETE FROM mes.material_return_items WHERE return_id = $1",
        id
    )
    .execute(&mut scope)
    .await
    {
        tracing::error!("清空物料退库明细失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("清空物料退库明细失败");
    }

    let result = sqlx::query!(
        "UPDATE mes.material_returns SET deleted_at = NOW() WHERE id = $1 AND status = 'pending'",
        id
    )
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to delete material return: {}", e);
            return ApiResponse::server_error("删除物料退库单失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("删除物料退库单失败");
    }

    if result.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "物料退库单删除成功")
    } else {
        ApiResponse::not_found("物料退库单不存在或状态不允许删除")
    }
}
