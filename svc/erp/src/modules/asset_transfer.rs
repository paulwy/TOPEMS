//! 资产调拨单（transfer order）：台账 + 审批流
//!
//! 背景：前端 `/asset/transfers` 的提交此前是纯假动作（`await new Promise(500ms)`
//! 后返回 `{success:true}`），资产下拉也是硬编码 AST-001..008，调拨事实从未落库。
//! 本模块是它的真实落点，表结构见 `database/migrations/20261214215515_asset_transfers.sql`。
//!
//! 状态机（终态不可再变）：
//!   pending ──approve──→ approved（同一事务回写 erp.assets 的部门/位置/责任人）
//!   pending ──reject───→ rejected（必须带驳回原因）
//!   pending ──cancel───→ cancelled（仅申请人本人或管理员）
//!
//! 口径：
//! - 审批通过时把单据上的「调入部门/位置/责任人」写回资产，台账与资产现状不分叉；
//!   资产若已被软删则拒绝审批（400），不制造悬空调拨。
//! - 调拨人为空时不覆盖资产原值（部分调拨），只有显式给了 target 才写。
//! - 单号 AT-YYYYMMDD-NNNN，由本模块按当日序号生成，唯一索引兜底并发（冲突重试 3 次）。

use super::content_status::AssetTransferStatus;
use super::ApiState;
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::shared::permission::{check_permission, ModulePermission};
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::resolve_create_tenant;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};
use uuid::Uuid;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/asset-transfers",
            get(list_asset_transfers).post(create_asset_transfer),
        )
        .route("/asset-transfers/{id}", get(get_asset_transfer))
        .route(
            "/asset-transfers/{id}/approve",
            post(approve_asset_transfer),
        )
        .route("/asset-transfers/{id}/reject", post(reject_asset_transfer))
        .route("/asset-transfers/{id}/cancel", post(cancel_asset_transfer))
}

/// 调拨单（行结构与 erp.asset_transfers 的对外列一一对应）
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, utoipa::ToSchema)]
pub struct AssetTransfer {
    pub id: Uuid,
    pub transfer_no: String,
    pub asset_id: Uuid,
    pub status: String,
    pub from_department: Option<String>,
    pub from_department_id: Option<Uuid>,
    pub from_location: Option<String>,
    pub from_responsible_id: Option<Uuid>,
    pub to_department: Option<String>,
    pub to_department_id: Option<Uuid>,
    pub to_location: Option<String>,
    pub to_responsible_id: Option<Uuid>,
    pub transfer_date: NaiveDate,
    pub reason: String,
    pub description: Option<String>,
    pub applicant_id: Option<Uuid>,
    pub approver_id: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub reject_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// 列表页要显示资产名/编号，联表带出（写入不读该字段）
    pub asset_name: Option<String>,
    pub asset_number: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct TransferListQuery {
    pub page: Option<i64>,
    #[serde(alias = "pagesize")]
    pub page_size: Option<i64>,
    /// pending / approved / rejected / cancelled；all 或缺省 = 不过滤
    pub status: Option<String>,
    pub asset_id: Option<Uuid>,
    /// 匹配单号 / 资产名 / 资产编号 / 原因
    pub search: Option<String>,
    /// 只看本人提交的单据（台账「我的申请」视图）
    pub mine: Option<bool>,
}

#[derive(Debug, serde::Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreateAssetTransferRequest {
    pub asset_id: Uuid,
    pub from_department: Option<String>,
    pub from_department_id: Option<Uuid>,
    pub from_location: Option<String>,
    pub from_responsible_id: Option<Uuid>,
    pub to_department: Option<String>,
    pub to_department_id: Option<Uuid>,
    pub to_location: Option<String>,
    pub to_responsible_id: Option<Uuid>,
    /// 调拨生效日期（YYYY-MM-DD）
    pub transfer_date: NaiveDate,
    pub reason: String,
    pub description: Option<String>,
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct RejectAssetTransferRequest {
    pub reason: String,
}

fn unauthorized<T>() -> ApiResponse<T> {
    ApiResponse::error(401, "未登录")
}

fn claim_uuid(claims: &Claims) -> Option<Uuid> {
    Uuid::parse_str(claims.sub.trim()).ok()
}

/// 当日单号：AT-20261214-0001。序号取当日已有最大尾号 +1，唯一索引兜底并发。
async fn next_transfer_no(
    txn: &mut sqlx::PgConnection,
    attempt: u32,
) -> Result<String, sqlx::Error> {
    let prefix = format!("AT-{}-", Utc::now().format("%Y%m%d"));
    // 取当日最大尾号 +1，而不是 COUNT(*)+1：软删行仍占号、历史跳号也不会
    // 撞上已存在的单号，唯一索引只用于并发兜底（冲突后按 attempt 顺延）。
    // 尾号非纯数字的行由 ~ 正则过滤掉，避免 ::bigint 转换报错。
    let seq: i64 = sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT COALESCE(MAX(split_part(transfer_no, '-', 3)::bigint), 0) + 1
         FROM erp.asset_transfers
         WHERE transfer_no LIKE $1
           AND split_part(transfer_no, '-', 3) ~ '^[0-9]{1,9}$'"
    ))
    .bind(format!("{prefix}%"))
    .fetch_one(&mut *txn)
    .await?;
    Ok(format!("{}{:04}", prefix, seq + i64::from(attempt)))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/asset-transfers",
    tag = "AssetTransfers",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("status" = Option<String>, Query, description = "状态过滤 pending/approved/rejected/cancelled"),
        ("asset_id" = Option<Uuid>, Query, description = "按资产过滤"),
        ("search" = Option<String>, Query, description = "单号/资产名/资产编号/原因模糊搜索"),
        ("mine" = Option<bool>, Query, description = "只看本人提交的单据"),
    ),
    responses(
        (status = 200, description = "调拨单列表", body = ApiResponse<PaginatedResponse<AssetTransfer>>),
        (status = 400, description = "状态值非法"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_asset_transfers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TransferListQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<AssetTransfer>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetRead).await {
        return e.0;
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let status_filter = match params.status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match AssetTransferStatus::from_db_str(raw) {
                Some(v) => Some(v.as_db_str().to_string()),
                None => {
                    return ApiResponse::bad_request(&format!(
                        "无效的调拨单状态，允许：{}",
                        AssetTransferStatus::DB_VALUES.join("/")
                    ))
                }
            }
        }
        _ => None,
    };
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s.trim()));
    let applicant = if params.mine.unwrap_or(false) {
        match claim_uuid(&claims) {
            Some(id) => Some(id),
            None => return unauthorized(),
        }
    } else {
        None
    };

    let result = sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.deleted_at IS NULL
           AND ($1::text IS NULL OR t.status = $1)
           AND ($2::uuid IS NULL OR t.asset_id = $2)
           AND ($3::text IS NULL OR t.transfer_no ILIKE $3 OR a.name ILIKE $3 OR a.asset_number ILIKE $3 OR t.reason ILIKE $3)
           AND ($4::uuid IS NULL OR t.applicant_id = $4)
         ORDER BY t.created_at DESC
         LIMIT $5 OFFSET $6"
    ))
        .bind(&status_filter)
        .bind(params.asset_id)
        .bind(&search_pattern)
        .bind(applicant)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await;

    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("获取调拨单列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取调拨单列表失败".to_string()));
        }
    };

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*)
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.deleted_at IS NULL
           AND ($1::text IS NULL OR t.status = $1)
           AND ($2::uuid IS NULL OR t.asset_id = $2)
           AND ($3::text IS NULL OR t.transfer_no ILIKE $3 OR a.name ILIKE $3 OR a.asset_number ILIKE $3 OR t.reason ILIKE $3)
           AND ($4::uuid IS NULL OR t.applicant_id = $4)"
    ))
    .bind(&status_filter)
    .bind(params.asset_id)
    .bind(&search_pattern)
    .bind(applicant)
    .fetch_one(&mut **txn)
    .await;
    let total = match total {
        Ok(v) => v,
        Err(e) => {
            // 计数失败不能当 0 条：那会让台账看起来「一条都没有」
            tracing::error!("统计调拨单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("统计调拨单失败".to_string()));
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(rows, total, page, page_size),
        "获取调拨单列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/asset-transfers",
    tag = "AssetTransfers",
    request_body = CreateAssetTransferRequest,
    responses(
        (status = 200, description = "调拨单已创建（pending）", body = ApiResponse<AssetTransfer>),
        (status = 400, description = "参数错误：资产不存在/调拨无变化/原因缺失"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateAssetTransferRequest>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let reason = req.reason.trim().to_string();
    if reason.is_empty() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("调拨原因不能为空")
        };
    }
    let applicant_id = claim_uuid(&claims);

    // 资产必须存在且未软删：调拨的是真实资产，不是任意 UUID。
    // FOR UPDATE 是「同一资产只允许一张 pending」的真正实现：默认 READ COMMITTED 下
    // 两个并发创建都能读到「无 pending」再各自 INSERT，应用层先查后写挡不住；
    // 锁住资产行后，同一资产的 create 在本事务提交前互相串行，后到的一方
    // 重新看到前一张 pending 单并返回 409/400，而不是写出第二张 pending。
    let asset: Result<Option<(Uuid, Option<String>, Option<String>, Option<Uuid>)>, sqlx::Error> =
        sqlx::query_as(
        only_own_schema_query!(
            "erp",
            "SELECT id, department, location, responsible_id FROM erp.assets WHERE id = $1 AND deleted_at IS NULL FOR UPDATE"
        ),
    )
    .bind(req.asset_id)
    .fetch_optional(&mut **txn)
    .await;
    let asset = match asset {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询调拨资产失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("查询调拨资产失败".to_string()))
            };
        }
    };
    let Some((asset_id, asset_department, asset_location, asset_responsible)) = asset else {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("资产不存在或已删除")
        };
    };

    // 同一资产同时只允许一张待审批单：否则两张 pending 先后审批通过，资产按后
    // 一张回写、台账却留下两条 approved，账实与台账自相矛盾。
    let pending_no: Result<Option<(String,)>, sqlx::Error> =
        sqlx::query_as(only_own_schema_query!(
            "erp",
            "SELECT transfer_no FROM erp.asset_transfers
         WHERE asset_id = $1 AND status = 'pending' AND deleted_at IS NULL
         ORDER BY created_at DESC LIMIT 1"
        ))
        .bind(asset_id)
        .fetch_optional(&mut **txn)
        .await;
    match pending_no {
        Ok(Some((no,))) => {
            return {
                let _ = guard.take();
                ApiResponse::bad_request(&format!(
                    "该资产已有待审批的调拨单 {no}，请先审批或撤回后再提交"
                ))
            }
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!("校验资产待审批调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal(
                    "校验资产待审批调拨单失败".to_string(),
                ))
            };
        }
    }

    // 调出侧缺省取资产现状：前端不填就不会写出空白的「从哪来」
    let effective_from_department = req.from_department.clone().or(asset_department);
    let effective_from_location = req.from_location.clone().or(asset_location);

    // 与库上 ck_asset_transfers_changed 同口径，但在这里先判：
    // 用「生效的调出值」而不是请求原值比较，空调拨返回 400 而不是让 CHECK 抛 500。
    if effective_from_department == req.to_department && effective_from_location == req.to_location
    {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("调出与调入的部门或位置必须至少有一项不同")
        };
    }

    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => {
            return {
                let _ = guard.take();
                ApiResponse::error(code, &msg)
            }
        }
    };

    // 单号并发冲突重试 3 次（唯一索引兜底）
    let mut attempt = 0u32;
    let inserted = loop {
        let transfer_no = match next_transfer_no(&mut **txn, attempt).await {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("生成调拨单号失败: {}", e);
                return {
                    let _ = guard.take();
                    ApiResponse::from(TopemsError::Internal("生成调拨单号失败".to_string()))
                };
            }
        };
        // 每次 INSERT 先开 SAVEPOINT：PG 报 23505 后当前事务立即进 aborted 状态，
        // 就地 continue 会让下一轮 next_transfer_no 以 25P02「current transaction is
        // aborted」失败并走 500 —— 所谓「按 attempt 顺延」并不成立。
        // 用 SAVEPOINT + ROLLBACK TO SAVEPOINT，失败的那一次 INSERT 回滚掉、事务继续可用。
        if let Err(e) = sqlx::query("SAVEPOINT sp_asset_transfer_insert")
            .execute(&mut **txn)
            .await
        {
            tracing::error!("创建调拨单 SAVEPOINT 失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("创建调拨单失败".to_string()))
            };
        }

        let res: Result<(Uuid,), sqlx::Error> = sqlx::query_as(only_own_schema_query!(
            "erp",
            "INSERT INTO erp.asset_transfers
                 (transfer_no, asset_id, status, from_department_name, from_department_id, from_location, from_responsible_id,
                  to_department_name, to_department_id, to_location, to_responsible_id,
                  transfer_date, reason, description, applicant_id, tenant_id)
             VALUES ($1, $2, 'pending', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
             RETURNING id"
        ))
                .bind(&transfer_no)
                .bind(asset_id)
                .bind(&effective_from_department)
                .bind(req.from_department_id)
                .bind(&effective_from_location)
                .bind(req.from_responsible_id.or(asset_responsible))
                .bind(&req.to_department)
                .bind(req.to_department_id)
                .bind(&req.to_location)
                .bind(req.to_responsible_id)
                .bind(req.transfer_date)
                .bind(&reason)
                .bind(&req.description)
                .bind(applicant_id)
                .bind(tenant_id)
                .fetch_one(&mut **txn)
                .await;
        match res {
            Ok((id,)) => {
                if let Err(e) = sqlx::query("RELEASE SAVEPOINT sp_asset_transfer_insert")
                    .execute(&mut **txn)
                    .await
                {
                    tracing::error!("释放调拨单 SAVEPOINT 失败: {}", e);
                }
                break id;
            }
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() && attempt < 2 => {
                if let Err(re) = sqlx::query("ROLLBACK TO SAVEPOINT sp_asset_transfer_insert")
                    .execute(&mut **txn)
                    .await
                {
                    tracing::error!("回滚调拨单 SAVEPOINT 失败: {}", re);
                    return {
                        let _ = guard.take();
                        ApiResponse::from(TopemsError::Internal("创建调拨单失败".to_string()))
                    };
                }
                attempt += 1;
                continue;
            }
            Err(e) => {
                tracing::error!("创建调拨单失败: {}", e);
                return {
                    let _ = guard.take();
                    ApiResponse::from(TopemsError::Internal("创建调拨单失败".to_string()))
                };
            }
        }
    };

    let created = match sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.id = $1"
    ))
    .bind(inserted)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("回读调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("回读调拨单失败".to_string()))
            };
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "asset_transfer".to_string(),
            entity_id: Some(inserted),
            entity_ids: None,
            tenant_id: claims.tenant_id.clone(),
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: serde_json::to_value(&req).ok(),
            response_details: serde_json::to_value(&created).ok(),
            status: "success".to_string(),
            error_message: None,
        },
        &headers,
    )
    .await;

    ApiResponse::success(created, "调拨单已提交，等待审批")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/asset-transfers/{id}",
    tag = "AssetTransfers",
    params(("id" = Uuid, Path, description = "调拨单ID")),
    responses(
        (status = 200, description = "调拨单详情", body = ApiResponse<AssetTransfer>),
        (status = 404, description = "调拨单不存在"),
    ),
)]
pub async fn get_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetRead).await {
        return e.0;
    }
    match sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.id = $1 AND t.deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => ApiResponse::success(row, "获取调拨单成功"),
        Ok(None) => ApiResponse::not_found("调拨单不存在"),
        Err(e) => {
            tracing::error!("获取调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取调拨单失败".to_string()))
        }
    }
}

/// 审批通过：只在 pending 上生效；同一事务把调入侧回写到 erp.assets
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/asset-transfers/{id}/approve",
    tag = "AssetTransfers",
    params(("id" = Uuid, Path, description = "调拨单ID")),
    responses(
        (status = 200, description = "审批通过", body = ApiResponse<AssetTransfer>),
        (status = 400, description = "非待审批状态，或资产已删除"),
        (status = 404, description = "调拨单不存在"),
    ),
)]
pub async fn approve_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let current: Result<
        Option<(
            String,
            Uuid,
            Option<String>,
            Option<Uuid>,
            Option<String>,
            Option<Uuid>,
        )>,
        sqlx::Error,
    > = sqlx::query_as(only_own_schema_query!(
        "erp",
        "SELECT status, asset_id, to_department_name AS to_department, to_department_id, to_location, to_responsible_id
             FROM erp.asset_transfers WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;
    let current = match current {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("查询调拨单失败".to_string()))
            };
        }
    };
    let Some((status, asset_id, to_department, to_department_id, to_location, to_responsible)) =
        current
    else {
        return {
            let _ = guard.take();
            ApiResponse::not_found("调拨单不存在")
        };
    };
    if status != AssetTransferStatus::Pending.as_db_str() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("只有待审批的调拨单可以通过")
        };
    }

    // 资产在此刻可能已被删除：不允许把调拨结果写到不存在的资产上
    let asset_live: Result<Option<(Uuid,)>, sqlx::Error> = sqlx::query_as(only_own_schema_query!(
        "erp",
        "SELECT id FROM erp.assets WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(asset_id)
    .fetch_optional(&mut **txn)
    .await;
    let asset_live = match asset_live {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("校验调拨资产失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("校验调拨资产失败".to_string()))
            };
        }
    };
    if asset_live.is_none() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("资产不存在或已删除，无法完成调拨")
        };
    }

    let approver = claim_uuid(&claims);
    let affected = match sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.asset_transfers
         SET status = 'approved', approver_id = $2, approved_at = now(), updated_at = now()
         WHERE id = $1 AND status = 'pending' AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(approver)
    .execute(&mut **txn)
    .await
    {
        Ok(done) => done.rows_affected(),
        Err(e) => {
            tracing::error!("审批调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("审批调拨单失败".to_string()))
            };
        }
    };
    // 并发下另一请求可能已先批掉/驳回这张单：0 行更新必须中止事务
    // （drop 即回滚），否则会继续把资产按本单回写一遍。
    if affected == 0 {
        return {
            let _ = guard.take();
            ApiResponse::error(409, "调拨单状态已变更，请刷新后重试")
        };
    }

    // 只覆盖单据里显式给了值的字段：部分调拨（只换位置 / 只换部门）不抹掉资产原有信息。
    //
    // 刻意**不改 erp.assets.status**：调拨是「归属变更事件」，不是资产生命周期的
    // 一种状态。`transferred` 既不在 erp.assets 的状态词表（accepted/active/archived/
    // destroyed/inactive/pending/pending_destruction/rejected）里，写进去会违反
    // 库上 CHECK；而且资产调拨后仍然是「在用」，把它改成 transferred 会让下一次
    // 盘点/折旧口径失真。「已调拨」这一事实由本台账的 approved 单据表达。
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.assets
         SET department = COALESCE($2, department),
             department_id = COALESCE($3, department_id),
             location = COALESCE($4, location),
             responsible_id = COALESCE($5, responsible_id),
             updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(asset_id)
    .bind(&to_department)
    .bind(to_department_id)
    .bind(&to_location)
    .bind(to_responsible)
    .execute(&mut **txn)
    .await
    {
        tracing::error!("回写资产调拨结果失败: {}", e);
        return {
            let _ = guard.take();
            ApiResponse::from(TopemsError::Internal("回写资产调拨结果失败".to_string()))
        };
    }

    let updated = match sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.id = $1"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("回读调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("回读调拨单失败".to_string()))
            };
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "approve".to_string(),
            entity_type: "asset_transfer".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: None,
            response_details: serde_json::to_value(&updated).ok(),
            status: "success".to_string(),
            error_message: None,
        },
        &headers,
    )
    .await;

    ApiResponse::success(updated, "调拨已通过，资产归属已更新")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/asset-transfers/{id}/reject",
    tag = "AssetTransfers",
    request_body = RejectAssetTransferRequest,
    params(("id" = Uuid, Path, description = "调拨单ID")),
    responses(
        (status = 200, description = "已驳回", body = ApiResponse<AssetTransfer>),
        (status = 400, description = "非待审批状态 / 驳回原因缺失"),
        (status = 404, description = "调拨单不存在"),
    ),
)]
pub async fn reject_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RejectAssetTransferRequest>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let reason = req.reason.trim().to_string();
    if reason.is_empty() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("驳回原因不能为空")
        };
    }
    let status: Result<Option<(String,)>, sqlx::Error> = sqlx::query_as(only_own_schema_query!(
        "erp",
        "SELECT status FROM erp.asset_transfers WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;
    let status = match status {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("查询调拨单失败".to_string()))
            };
        }
    };
    let Some((status,)) = status else {
        return {
            let _ = guard.take();
            ApiResponse::not_found("调拨单不存在")
        };
    };
    if status != AssetTransferStatus::Pending.as_db_str() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("只有待审批的调拨单可以驳回")
        };
    }
    let rejected = match sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.asset_transfers
         SET status = 'rejected', approver_id = $2, approved_at = now(), reject_reason = $3, updated_at = now()
         WHERE id = $1 AND status = 'pending' AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(claim_uuid(&claims))
    .bind(&reason)
    .execute(&mut **txn)
    .await
    {
        Ok(done) => done.rows_affected(),
        Err(e) => {
            tracing::error!("驳回调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal(
                    "驳回调拨单失败".to_string(),
                ))
            };
        }
    };
    if rejected == 0 {
        return {
            let _ = guard.take();
            ApiResponse::error(409, "调拨单状态已变更，请刷新后重试")
        };
    }

    let updated = match sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.id = $1"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("回读调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("回读调拨单失败".to_string()))
            };
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "reject".to_string(),
            entity_type: "asset_transfer".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: Some(serde_json::json!({ "reason": reason })),
            response_details: serde_json::to_value(&updated).ok(),
            status: "success".to_string(),
            error_message: None,
        },
        &headers,
    )
    .await;

    ApiResponse::success(updated, "调拨已驳回")
}

/// 申请人撤回：只有本人（或超管）可以撤销自己还没批的单据
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/asset-transfers/{id}/cancel",
    tag = "AssetTransfers",
    params(("id" = Uuid, Path, description = "调拨单ID")),
    responses(
        (status = 200, description = "已撤回", body = ApiResponse<AssetTransfer>),
        (status = 400, description = "非待审批状态"),
        (status = 403, description = "非申请人本人"),
        (status = 404, description = "调拨单不存在"),
    ),
)]
pub async fn cancel_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let current: Result<Option<(String, Option<Uuid>)>, sqlx::Error> =
        sqlx::query_as(only_own_schema_query!(
        "erp",
        "SELECT status, applicant_id FROM erp.asset_transfers WHERE id = $1 AND deleted_at IS NULL"
    ))
        .bind(id)
        .fetch_optional(&mut **txn)
        .await;
    let current = match current {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("查询调拨单失败".to_string()))
            };
        }
    };
    let Some((status, applicant)) = current else {
        return {
            let _ = guard.take();
            ApiResponse::not_found("调拨单不存在")
        };
    };
    if status != AssetTransferStatus::Pending.as_db_str() {
        return {
            let _ = guard.take();
            ApiResponse::bad_request("只有待审批的调拨单可以撤回")
        };
    }
    // 撤回是「申请人收回自己的申请」，只认申请人本人。
    // 管理员要撤销别人的单据走 reject（必须写原因、留 approver/reject_reason），
    // 不能用 cancel 绕过驳回留痕。
    // applicant 为空的历史单据（旧口径无申请人）允许持 AssetWrite 权限者兜底撤回，
    // 否则 20261214133900 之前提交、从未审批的存量单永远卡在 pending。
    let me = claim_uuid(&claims);
    if let Some(owner) = applicant {
        if Some(owner) != me {
            return {
                let _ = guard.take();
                ApiResponse::error(403, "只有申请人本人可以撤回这张调拨单")
            };
        }
    }

    let cancelled = match sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.asset_transfers
         SET status = 'cancelled', updated_at = now()
         WHERE id = $1 AND status = 'pending' AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await
    {
        Ok(done) => done.rows_affected(),
        Err(e) => {
            tracing::error!("撤回调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("撤回调拨单失败".to_string()))
            };
        }
    };
    if cancelled == 0 {
        return {
            let _ = guard.take();
            ApiResponse::error(409, "调拨单状态已变更，请刷新后重试")
        };
    }

    let updated = match sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT t.id, t.transfer_no, t.asset_id, t.status,
         t.from_department_name AS from_department, t.from_department_id, t.from_location, t.from_responsible_id,
         t.to_department_name AS to_department, t.to_department_id, t.to_location, t.to_responsible_id,
         t.transfer_date, t.reason, t.description,
         t.applicant_id, t.approver_id, t.approved_at, t.reject_reason,
         t.created_at, t.updated_at,
         a.name AS asset_name, a.asset_number AS asset_number
         FROM erp.asset_transfers t
         LEFT JOIN erp.assets a ON a.id = t.asset_id
         WHERE t.id = $1"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("回读调拨单失败: {}", e);
            return {
                let _ = guard.take();
                ApiResponse::from(TopemsError::Internal("回读调拨单失败".to_string()))
            };
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "cancel".to_string(),
            entity_type: "asset_transfer".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: None,
            response_details: serde_json::to_value(&updated).ok(),
            status: "success".to_string(),
            error_message: None,
        },
        &headers,
    )
    .await;

    ApiResponse::success(updated, "调拨单已撤回")
}
