use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::modules::quality_management::patrol_item_status::QualityPatrolItemStatus;
use crate::modules::quality_management::patrol_status::QualityPatrolStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Clone, Deserialize)]
pub struct ListPatrolsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePatrolRequest {
    pub production_line: Option<String>,
    pub workstation_id: Option<String>,
    pub workstation_name: Option<String>,
    pub inspector: String,
    pub patrol_time: Option<String>,
    pub status: Option<String>,
    pub result: Option<String>,
    pub findings: Option<String>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdatePatrolRequest {
    pub production_line: Option<String>,
    pub workstation_id: Option<String>,
    pub workstation_name: Option<String>,
    pub inspector: Option<String>,
    pub patrol_time: Option<String>,
    pub status: Option<String>,
    pub result: Option<String>,
    pub findings: Option<String>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatrolResponse {
    pub id: String,
    pub patrol_no: String,
    pub production_line: Option<String>,
    pub workstation_id: Option<String>,
    pub workstation_name: Option<String>,
    pub inspector: String,
    pub patrol_time: String,
    pub status: String,
    pub result: Option<String>,
    pub findings: Option<String>,
    pub memo: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/patrols",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
#[allow(clippy::as_conversions)]
pub async fn list_patrols(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ListPatrolsQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    let mut params: Vec<serde_json::Value> = Vec::new();
    let mut where_clause = String::new();

    // 显式租户谓词：裸池连接上的 app.tenant_id 不可依赖，超管保持全量口径。
    if !claims.is_superuser {
        params.push(serde_json::Value::String(
            get_tenant_id(&claims).to_string(),
        ));
        where_clause.push_str(" WHERE qp.tenant_id = $1::uuid");
    }

    if let Some(raw_status) = query.status.as_deref() {
        let raw_status = raw_status.trim();
        if !raw_status.is_empty() && !raw_status.eq_ignore_ascii_case("all") {
            let Some(status) = QualityPatrolStatus::from_db_str(raw_status) else {
                return ApiResponse::bad_request("无效的巡检状态");
            };
            let idx = params.len() + 1;
            let prefix = if where_clause.is_empty() {
                " WHERE"
            } else {
                " AND"
            };
            where_clause.push_str(&format!("{} qp.status = ${}", prefix, idx));
            params.push(serde_json::Value::String(status.as_db_str().to_string()));
        }
    }

    if let Some(search) = query.search {
        let pattern = format!("%{}%", search);
        let idx = params.len() + 1;
        if where_clause.is_empty() {
            where_clause.push_str(&format!(
                " WHERE (qp.patrol_no ILIKE ${} OR qp.inspector ILIKE ${} OR qp.production_line ILIKE ${})",
                idx, idx, idx
            ));
        } else {
            where_clause.push_str(&format!(
                " AND (qp.patrol_no ILIKE ${} OR qp.inspector ILIKE ${} OR qp.production_line ILIKE ${})",
                idx, idx, idx
            ));
        }
        params.push(serde_json::Value::String(pattern));
    }

    let count_sql = format!(
        "SELECT COUNT(*) as total FROM mes.quality_patrols qp{}",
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
            tracing::error!("Failed to count quality patrols: {}", e);
            return ApiResponse::server_error("获取巡检记录列表失败");
        }
    };

    let fetch_sql = format!(
        r#"
        SELECT
            qp.id, qp.patrol_no, qp.production_line, qp.workstation_id,
            qp.workstation_name, qp.inspector, qp.patrol_time,
            qp.status, qp.result, qp.findings, qp.memo,
            qp.created_at, qp.updated_at
        FROM mes.quality_patrols qp
        {}
        ORDER BY qp.created_at DESC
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
            tracing::error!("Failed to fetch quality patrols: {}", e);
            return ApiResponse::server_error("获取巡检记录列表失败");
        }
    };

    let patrols: Vec<PatrolResponse> = rows
        .into_iter()
        .map(|r| PatrolResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
            patrol_no: r.try_get::<String, _>("patrol_no").unwrap_or_default(),
            production_line: r
                .try_get::<Option<String>, _>("production_line")
                .ok()
                .flatten(),
            workstation_id: r
                .try_get::<Option<Uuid>, _>("workstation_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            workstation_name: r
                .try_get::<Option<String>, _>("workstation_name")
                .ok()
                .flatten(),
            inspector: r.try_get::<String, _>("inspector").unwrap_or_default(),
            patrol_time: r
                .try_get::<Option<String>, _>("patrol_time")
                .ok()
                .flatten()
                .unwrap_or_default(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
            result: r.try_get::<Option<String>, _>("result").ok().flatten(),
            findings: r.try_get::<Option<String>, _>("findings").ok().flatten(),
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
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "patrols": patrols,
            "total": total.unwrap_or(0),
            "page": page,
            "page_size": page_size,
        }),
        "获取巡检记录列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/patrols/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
pub async fn get_patrol(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<PatrolResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检记录ID");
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
                return ApiResponse::server_error("获取巡检记录失败");
            }
        };
        let own = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM mes.quality_patrols WHERE id = $1 AND tenant_id = $2::uuid",
        )
        .bind(uuid)
        .bind(get_tenant_id(&claims))
        .fetch_one(&mut scope)
        .await
        .unwrap_or(0);
        if own == 0 {
            return ApiResponse::not_found("巡检记录不存在");
        }
    }

    let result = sqlx::query!(
        r#"
        SELECT
            qp.id, qp.patrol_no, qp.production_line, qp.workstation_id,
            qp.workstation_name, qp.inspector, qp.patrol_time,
            qp.status, qp.result, qp.findings, qp.memo,
            qp.created_at, qp.updated_at
        FROM mes.quality_patrols qp
        WHERE qp.id = $1
        "#,
        uuid,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            PatrolResponse {
                id: r.id.to_string(),
                patrol_no: r.patrol_no,
                production_line: r.production_line,
                workstation_id: r.workstation_id.map(|u| u.to_string()),
                workstation_name: r.workstation_name,
                inspector: r.inspector,
                patrol_time: r.patrol_time.map(|d| d.to_string()).unwrap_or_default(),
                status: r
                    .status
                    .unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
                result: r.result,
                findings: r.findings,
                memo: r.memo,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            },
            "获取巡检记录成功",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("巡检记录不存在"),
        Err(e) => {
            tracing::error!("Failed to get quality patrol: {}", e);
            ApiResponse::server_error("获取巡检记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:create"])),
    post,
    path = "/quality/patrols",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_patrol(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<CreatePatrolRequest>,
) -> ApiResponse<PatrolResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let now = Utc::now();
    let patrol_no = format!(
        "PT{}{:04}",
        now.format("%Y%m%d"),
        rand::random::<u16>() % 10000
    );

    let workstation_id = body
        .workstation_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let tenant_id = get_tenant_id(&claims);
    let result = sqlx::query_unchecked!(
        r#"
        INSERT INTO mes.quality_patrols (
            patrol_no, production_line, workstation_id, workstation_name,
            inspector, patrol_time, status, result, findings, memo, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING
            id, patrol_no, production_line, workstation_id,
            workstation_name, inspector, patrol_time,
            status, result, findings, memo,
            created_at, updated_at
        "#,
        patrol_no,
        body.production_line,
        workstation_id,
        body.workstation_name,
        body.inspector,
        body.patrol_time.as_ref().and_then(|s| {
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
        match body.status.as_deref() {
            None => QualityPatrolStatus::DEFAULT.as_db_str(),
            Some(raw) => match QualityPatrolStatus::from_db_str(raw) {
                Some(status) => status.as_db_str(),
                None => return ApiResponse::bad_request("无效的巡检状态"),
            },
        },
        body.result,
        body.findings,
        body.memo,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            PatrolResponse {
                id: r.id.to_string(),
                patrol_no: r.patrol_no,
                production_line: r.production_line,
                workstation_id: r.workstation_id.map(|u| u.to_string()),
                workstation_name: r.workstation_name,
                inspector: r.inspector,
                patrol_time: r.patrol_time.unwrap_or_default(),
                status: r
                    .status
                    .unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
                result: r.result,
                findings: r.findings,
                memo: r.memo,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            },
            "创建巡检记录成功",
        ),
        Err(e) => {
            tracing::error!("Failed to create quality patrol: {}", e);
            ApiResponse::server_error("创建巡检记录失败")
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct PatrolUpdateRow {
    id: Uuid,
    patrol_no: String,
    production_line: Option<String>,
    workstation_id: Option<Uuid>,
    workstation_name: Option<String>,
    inspector: String,
    // date-type-convention: exempt — DB 历史列为 text，字段承载展示串，非时间序列化
    patrol_time: Option<String>,
    status: Option<String>,
    result: Option<String>,
    findings: Option<String>,
    memo: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:update"])),
    put,
    path = "/quality/patrols/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_patrol(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<UpdatePatrolRequest>,
) -> ApiResponse<PatrolResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检记录ID");
        }
    };

    let workstation_id = body
        .workstation_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let tenant_id = get_tenant_id(&claims);
    let status = match body.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match QualityPatrolStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的巡检状态"),
        },
    };
    let current = match sqlx::query_scalar::<_, Option<String>>(
        "SELECT status FROM mes.quality_patrols WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v.unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
        Ok(None) => return ApiResponse::not_found("巡检记录不存在"),
        Err(e) => {
            tracing::error!("读取巡检状态失败: {}", e);
            return ApiResponse::server_error("读取巡检状态失败");
        }
    };
    let Some(current_status) = QualityPatrolStatus::from_db_str(&current) else {
        return ApiResponse::conflict("巡检状态不在规范集合内");
    };
    if let Err(msg) = current_status.can_update_from(status) {
        return ApiResponse::conflict(msg);
    }

    let result = sqlx::query_as::<_, PatrolUpdateRow>(
        r#"
        UPDATE mes.quality_patrols
        SET
            production_line = COALESCE($1, production_line),
            workstation_id = COALESCE($2, workstation_id),
            workstation_name = COALESCE($3, workstation_name),
            inspector = COALESCE($4, inspector),
            patrol_time = COALESCE($5, patrol_time),
            status = COALESCE($6, status),
            result = COALESCE($7, result),
            findings = COALESCE($8, findings),
            memo = COALESCE($9, memo),
            updated_at = NOW()
        WHERE id = $10 AND tenant_id = $11::uuid
          AND status IS NOT DISTINCT FROM $12 AND deleted_at IS NULL
        RETURNING
            id, patrol_no, production_line, workstation_id,
            workstation_name, inspector, patrol_time,
            status, result, findings, memo,
            created_at, updated_at
        "#,
    )
    .bind(body.production_line)
    .bind(workstation_id)
    .bind(body.workstation_name)
    .bind(body.inspector)
    .bind(body.patrol_time)
    .bind(status.map(QualityPatrolStatus::as_db_str))
    .bind(body.result)
    .bind(body.findings)
    .bind(body.memo)
    .bind(uuid)
    .bind(tenant_id)
    .bind(Some(current))
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            PatrolResponse {
                id: r.id.to_string(),
                patrol_no: r.patrol_no,
                production_line: r.production_line,
                workstation_id: r.workstation_id.map(|u| u.to_string()),
                workstation_name: r.workstation_name,
                inspector: r.inspector,
                patrol_time: r.patrol_time.unwrap_or_default(),
                status: r
                    .status
                    .unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
                result: r.result,
                findings: r.findings,
                memo: r.memo,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            },
            "更新巡检记录成功",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::conflict("巡检状态已变化，请重试"),
        Err(e) => {
            tracing::error!("Failed to update quality patrol: {}", e);
            ApiResponse::server_error("更新巡检记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:delete"])),
    delete,
    path = "/quality/patrols/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_patrol(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检记录ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);
    let result = sqlx::query(
        r#"
        UPDATE mes.quality_patrols SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid
          AND status = ANY($3) AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .bind(QualityPatrolStatus::DELETABLE.as_slice())
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => ApiResponse::conflict("巡检记录不存在、已删除或已开始"),
        Ok(_) => ApiResponse::success(id, "删除巡检记录成功"),
        Err(e) => {
            tracing::error!("Failed to delete quality patrol: {}", e);
            ApiResponse::server_error("删除巡检记录失败")
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddPatrolItemRequest {
    pub item_name: String,
    pub standard: Option<String>,
    pub actual_value: Option<String>,
    pub status: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatrolItemResponse {
    pub id: String,
    pub patrol_id: String,
    pub item_name: String,
    pub standard: Option<String>,
    pub actual_value: Option<String>,
    pub status: String,
    pub remark: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:quality:read"])),
    path = "/quality/patrols/{patrol_id}/items",
    params(
("patrol_id" = String, Path, description = "patrol_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
pub async fn list_patrol_items(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(patrol_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let patrol_uuid = match Uuid::parse_str(&patrol_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检记录ID");
        }
    };

    // 明细表无 tenant_id，租户归属由父巡检记录决定。
    if !claims.is_superuser {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            return ApiResponse::server_error("数据库事务上下文缺失");
        };
        let mut scope = match state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("建立租户作用域失败: {}", e);
                return ApiResponse::server_error("获取巡检明细失败");
            }
        };
        let own = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM mes.quality_patrols WHERE id = $1 AND tenant_id = $2::uuid",
        )
        .bind(patrol_uuid)
        .bind(get_tenant_id(&claims))
        .fetch_one(&mut scope)
        .await
        .unwrap_or(0);
        if own == 0 {
            return ApiResponse::not_found("巡检记录不存在");
        }
    }

    let result = sqlx::query!(
        r#"
        SELECT
            qpi.id, qpi.patrol_id, qpi.item_name, qpi.standard,
            qpi.actual_value, qpi.status, qpi.remark
        FROM mes.quality_patrol_items qpi
        WHERE qpi.patrol_id = $1
        ORDER BY qpi.created_at ASC
        "#,
        patrol_uuid,
    )
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(rows) => {
            let items: Vec<PatrolItemResponse> = rows
                .into_iter()
                .map(|r| PatrolItemResponse {
                    id: r.id.to_string(),
                    patrol_id: r.patrol_id.map(|u| u.to_string()).unwrap_or_default(),
                    item_name: r.item_name,
                    standard: r.standard,
                    actual_value: r.actual_value,
                    status: r.status.unwrap_or_else(|| {
                        QualityPatrolItemStatus::DEFAULT.as_db_str().to_string()
                    }),
                    remark: r.remark,
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({ "items": items }),
                "获取巡检项目列表成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to list patrol items: {}", e);
            ApiResponse::server_error("获取巡检项目列表失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:create"])),
    post,
    path = "/quality/patrols/{patrol_id}/items",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn add_patrol_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(patrol_id): Path<String>,
    Json(body): Json<AddPatrolItemRequest>,
) -> ApiResponse<PatrolItemResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let patrol_uuid = match Uuid::parse_str(&patrol_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检记录ID");
        }
    };
    let tenant_id = get_tenant_id(&claims);

    let parent_status = match sqlx::query_scalar::<_, Option<String>>(
        "SELECT status FROM mes.quality_patrols WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(patrol_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v.unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string()),
        Ok(None) => return ApiResponse::not_found("巡检记录不存在"),
        Err(e) => {
            tracing::error!("读取巡检状态失败: {}", e);
            return ApiResponse::server_error("读取巡检状态失败");
        }
    };
    if QualityPatrolStatus::from_db_str(&parent_status) == Some(QualityPatrolStatus::Completed) {
        return ApiResponse::conflict("所属巡检已完成，不可新增巡检项目");
    }

    let result = sqlx::query!(
        r#"
        INSERT INTO mes.quality_patrol_items (
            patrol_id, item_name, standard, actual_value, status, remark, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, patrol_id, item_name, standard, actual_value, status, remark
        "#,
        patrol_uuid,
        body.item_name,
        body.standard,
        body.actual_value.as_deref(),
        match body.status.as_deref() {
            None => QualityPatrolItemStatus::DEFAULT.as_db_str(),
            Some(raw) => match QualityPatrolItemStatus::from_db_str(raw) {
                Some(status) => status.as_db_str(),
                None => return ApiResponse::bad_request("无效的巡检项目状态"),
            },
        },
        body.remark,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            PatrolItemResponse {
                id: r.id.to_string(),
                patrol_id: r.patrol_id.map(|u| u.to_string()).unwrap_or_default(),
                item_name: r.item_name,
                standard: r.standard,
                actual_value: r.actual_value,
                status: r
                    .status
                    .unwrap_or_else(|| QualityPatrolItemStatus::DEFAULT.as_db_str().to_string()),
                remark: r.remark,
            },
            "添加巡检项目成功",
        ),
        Err(e) => {
            tracing::error!("Failed to add patrol item: {}", e);
            ApiResponse::server_error("添加巡检项目失败")
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdatePatrolItemRequest {
    pub item_name: Option<String>,
    pub standard: Option<String>,
    pub actual_value: Option<String>,
    pub status: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct PatrolItemUpdateRow {
    id: Uuid,
    patrol_id: Option<Uuid>,
    item_name: String,
    standard: Option<String>,
    actual_value: Option<String>,
    status: Option<String>,
    remark: Option<String>,
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:quality:write"])),
    path = "/quality/patrol-items/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Quality"
)]
pub async fn update_patrol_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<UpdatePatrolItemRequest>,
) -> ApiResponse<PatrolItemResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检项目ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);
    let status = match body.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match QualityPatrolItemStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的巡检项目状态"),
        },
    };
    let (current, parent_status) = match sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT i.status, p.status FROM mes.quality_patrol_items i \
         JOIN mes.quality_patrols p ON p.id = i.patrol_id AND p.tenant_id = i.tenant_id \
         WHERE i.id = $1 AND i.tenant_id = $2::uuid \
           AND i.deleted_at IS NULL AND p.deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::not_found("巡检项目不存在"),
        Err(e) => {
            tracing::error!("读取巡检项目状态失败: {}", e);
            return ApiResponse::server_error("读取巡检项目状态失败");
        }
    };
    let parent =
        parent_status.unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string());
    if QualityPatrolStatus::from_db_str(&parent) == Some(QualityPatrolStatus::Completed) {
        return ApiResponse::conflict("所属巡检已完成，不可再编辑巡检项目");
    }
    let current =
        current.unwrap_or_else(|| QualityPatrolItemStatus::DEFAULT.as_db_str().to_string());
    let Some(current_status) = QualityPatrolItemStatus::from_db_str(&current) else {
        return ApiResponse::conflict("巡检项目状态不在规范集合内");
    };
    if let Err(msg) = current_status.can_update_from(status) {
        return ApiResponse::conflict(msg);
    }

    let result = sqlx::query_as::<_, PatrolItemUpdateRow>(
        r#"
        UPDATE mes.quality_patrol_items
        SET
            item_name = COALESCE($1, item_name),
            standard = COALESCE($2, standard),
            actual_value = COALESCE($3, actual_value),
            status = COALESCE($4, status),
            remark = COALESCE($5, remark)
        WHERE id = $6 AND tenant_id = $7::uuid
          AND status IS NOT DISTINCT FROM $8 AND deleted_at IS NULL
        RETURNING id, patrol_id, item_name, standard, actual_value, status, remark
        "#,
    )
    .bind(body.item_name)
    .bind(body.standard)
    .bind(body.actual_value.as_deref())
    .bind(status.map(QualityPatrolItemStatus::as_db_str))
    .bind(body.remark)
    .bind(uuid)
    .bind(tenant_id)
    .bind(Some(current))
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            PatrolItemResponse {
                id: r.id.to_string(),
                patrol_id: r.patrol_id.map(|u| u.to_string()).unwrap_or_default(),
                item_name: r.item_name,
                standard: r.standard,
                actual_value: r.actual_value,
                status: r
                    .status
                    .unwrap_or_else(|| QualityPatrolItemStatus::DEFAULT.as_db_str().to_string()),
                remark: r.remark,
            },
            "更新巡检项目成功",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::conflict("巡检项目状态已变化，请重试"),
        Err(e) => {
            tracing::error!("Failed to update patrol item: {}", e);
            ApiResponse::server_error("更新巡检项目失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:quality:delete"])),
    delete,
    path = "/quality/patrol-items/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_patrol_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立巡检作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的巡检项目ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);
    let (current, parent_status) = match sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT i.status, p.status FROM mes.quality_patrol_items i \
         JOIN mes.quality_patrols p ON p.id = i.patrol_id AND p.tenant_id = i.tenant_id \
         WHERE i.id = $1 AND i.tenant_id = $2::uuid \
           AND i.deleted_at IS NULL AND p.deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::conflict("巡检项目不存在或已删除"),
        Err(e) => {
            tracing::error!("读取巡检项目状态失败: {}", e);
            return ApiResponse::server_error("读取巡检项目状态失败");
        }
    };
    let parent =
        parent_status.unwrap_or_else(|| QualityPatrolStatus::DEFAULT.as_db_str().to_string());
    if QualityPatrolStatus::from_db_str(&parent) == Some(QualityPatrolStatus::Completed) {
        return ApiResponse::conflict("所属巡检已完成，不可删除巡检项目");
    }
    let current =
        current.unwrap_or_else(|| QualityPatrolItemStatus::DEFAULT.as_db_str().to_string());
    if QualityPatrolItemStatus::from_db_str(&current) != Some(QualityPatrolItemStatus::Pending) {
        return ApiResponse::conflict("巡检项目已判定或状态异常，不可删除");
    }

    let result = sqlx::query(
        r#"
        UPDATE mes.quality_patrol_items SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid
          AND status = ANY($3) AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .bind(QualityPatrolItemStatus::DELETABLE.as_slice())
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => ApiResponse::conflict("巡检项目不存在、已删除或已判定"),
        Ok(_) => ApiResponse::success(id, "删除巡检项目成功"),
        Err(e) => {
            tracing::error!("Failed to delete patrol item: {}", e);
            ApiResponse::server_error("删除巡检项目失败")
        }
    }
}
