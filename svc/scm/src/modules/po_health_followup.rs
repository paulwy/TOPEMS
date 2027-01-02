//! 整改会议待办（T190）。
//!
//! T185 的周报能一键生成纪要，但纪要是文本：发到群里就散了，谁答应哪天做什么没人跟。
//! 这一步把「会上定的动作」落成可勾的待办：
//! - 一条待办 = 标题 + 责任人 + 承诺完成日（可关联某张 PO）；
//! - 列表按未完成优先、期限升序，逾期标红；
//! - 完成后回写完成人与备注，历史保留，不自动改状态。
//!
//! 口径：
//! - po_no 可空：部门级/流程级动作也允许；
//! - 逾期判定 `is_overdue` 是纯函数，列表与统计共用一套规则；
//! - 完成后不再计入逾期，避免历史失真。
//! - T194 起支持从「承诺兑现」「复发雷达」两个看板一键生成待办，省掉手抄。

use axum::{
    extract::{Extension, Json, State},
    routing::{get, post},
    Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 列表最多返回多少条。
const LIST_LIMIT: i64 = 100;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-followups", get(list).post(create))
        .route("/purchase-orders/health-followups/done", post(done))
        .route("/purchase-orders/health-followups/generate", post(generate))
}

/// 状态中文标签。
#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "done" => "已完成",
        _ => "待完成",
    }
}

/// 是否逾期：未完成且承诺日早于今天。
#[must_use]
pub fn is_overdue(status: &str, due: &NaiveDate, today: &NaiveDate) -> bool {
    status != "done" && due < today
}

/// 剩余天数（负数=已逾期），已完成不算。
#[must_use]
pub fn days_left(due: &NaiveDate, today: &NaiveDate) -> i64 {
    (*due - *today).num_days()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupRow {
    pub id: Uuid,
    pub title: String,
    pub owner_name: String,
    pub po_no: Option<String>,
    pub due_date: String,
    pub note: Option<String>,
    pub status: String,
    pub status_label: String,
    pub overdue: bool,
    pub days_left: Option<i64>,
    pub done_name: Option<String>,
    pub done_at: Option<String>,
    pub done_note: Option<String>,
    pub created_at: String,
    /// T218：定级类待办反解出的供应商名，供「去定级」直达考核榜
    pub supplier_name: Option<String>,
}

/// T218：从定级类待办标题反解供应商名（T211/T212 生成的两类标题）。
#[must_use]
pub fn review_supplier_from_title(title: &str) -> Option<String> {
    for prefix in ["供应商定级到期复评：", "供应商定级即将到期："] {
        if let Some(rest) = title.strip_prefix(prefix) {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// T219：该供应商最新一条定级是否已到期（用于拦截「不重定级直接勾完成」的假闭环）。
async fn latest_review_expired(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    supplier: &str,
) -> Result<bool, sqlx::Error> {
    let valid_until: Option<NaiveDate> = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT valid_until
        FROM scm.po_health_supplier_reviews
        WHERE tenant_id = $1::uuid AND supplier_name = $2
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(supplier)
    .fetch_optional(&mut *txn)
    .await?
    .map(|r| {
        r.try_get::<Option<NaiveDate>, _>("valid_until")
            .ok()
            .flatten()
    })
    .flatten();
    let today = (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive();
    Ok(matches!(valid_until, Some(v) if v < today))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupBoard {
    pub rows: Vec<FollowupRow>,
    pub open_count: i64,
    pub overdue_count: i64,
    pub done_count: i64,
    /// T195：完成率 = 完成 /（完成 + 未完成），百分比一位小数。
    pub completion_rate: Option<f64>,
    /// 按期完成数（完成日不晚于承诺日）。
    pub done_on_time: i64,
    pub done_late: i64,
    /// 按期完成率（只算已完成且有承诺日的样本）。
    pub done_on_time_rate: Option<f64>,
    /// 平均完成用时（登记日→完成日，天）。
    pub avg_done_days: Option<f64>,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePayload {
    pub title: String,
    pub owner_name: String,
    pub po_no: Option<String>,
    pub due_date: String,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DonePayload {
    pub id: Uuid,
    pub note: Option<String>,
}

#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 计数/天数→比率，量级远小于 2^53
async fn load_board(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    today: NaiveDate,
) -> Result<FollowupBoard, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, title, owner_name, po_no,
               due_date::text AS due_date,
               note, status,
               done_name, done_note,
               CASE WHEN done_at IS NOT NULL
                    THEN (done_at AT TIME ZONE 'Asia/Shanghai')::date END AS done_day,
               (created_at AT TIME ZONE 'Asia/Shanghai')::date AS created_day,
               to_char(done_at AT TIME ZONE 'Asia/Shanghai', 'MM-DD HH24:MI') AS done_at,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'MM-DD HH24:MI') AS created_at
        FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid
        ORDER BY (status = 'done'), due_date ASC, created_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(LIST_LIMIT)
    .fetch_all(&mut *txn)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    let (mut open, mut overdue, mut done) = (0_i64, 0_i64, 0_i64);
    let (mut done_on_time, mut done_late) = (0_i64, 0_i64);
    let mut done_days_sum: i64 = 0;
    for r in &rows {
        let status: String = r.try_get("status").unwrap_or_default();
        let due_txt: String = r.try_get("due_date").unwrap_or_default();
        let due = NaiveDate::parse_from_str(&due_txt, "%Y-%m-%d").unwrap_or(today);
        let over = is_overdue(&status, &due, &today);
        match status.as_str() {
            "done" => {
                done += 1;
                let done_day: Option<NaiveDate> = r.try_get("done_day").ok().flatten();
                if let Some(d) = done_day {
                    if d <= due {
                        done_on_time += 1;
                    } else {
                        done_late += 1;
                    }
                    if let Ok(cd) = r.try_get::<NaiveDate, _>("created_day") {
                        done_days_sum += (d - cd).num_days().max(0);
                    }
                }
            }
            _ => {
                open += 1;
                if over {
                    overdue += 1;
                }
            }
        }
        out.push(FollowupRow {
            id: r.try_get("id").unwrap_or_default(),
            supplier_name: review_supplier_from_title(
                &r.try_get::<String, _>("title").unwrap_or_default(),
            ),
            title: r.try_get("title").unwrap_or_default(),
            owner_name: r.try_get("owner_name").unwrap_or_default(),
            po_no: r.try_get("po_no").ok(),
            due_date: due_txt,
            note: r.try_get("note").ok(),
            status_label: status_label(&status).to_string(),
            days_left: if status == "done" {
                None
            } else {
                Some(days_left(&due, &today))
            },
            status,
            overdue: over,
            done_name: r.try_get("done_name").ok(),
            done_at: r.try_get("done_at").ok(),
            done_note: r.try_get("done_note").ok(),
            created_at: r.try_get("created_at").unwrap_or_default(),
        });
    }

    let hint = if out.is_empty() {
        "还没有会议待办，把周报纪要里的动作拆进来".to_string()
    } else if overdue > 0 {
        format!("{open} 条待完成，其中 {overdue} 条已逾期；已完成 {done} 条")
    } else {
        format!("{open} 条待完成，暂无逾期；已完成 {done} 条")
    };

    let completion_rate = if done + open == 0 {
        None
    } else {
        Some((done as f64 * 1000.0 / (done + open) as f64).round() / 10.0)
    };
    let done_on_time_rate = crate::modules::po_health_commitment::on_time_rate(
        u32::try_from(done_on_time).unwrap_or(0),
        u32::try_from(done_late).unwrap_or(0),
    );
    let avg_done_days = if done == 0 {
        None
    } else {
        Some((done_days_sum as f64 / done as f64 * 10.0).round() / 10.0)
    };

    Ok(FollowupBoard {
        rows: out,
        open_count: open,
        overdue_count: overdue,
        done_count: done,
        completion_rate,
        done_on_time,
        done_late,
        done_on_time_rate,
        avg_done_days,
        hint,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-followups",
    operation_id = "scm_po_health_followups_list",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn list(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<FollowupBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let today = today_cst();
    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取会议待办失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!(error = %e, "会议待办读取提交失败");
            return ApiResponse::server_error("会议待办事务提交失败");
        }
    }
    ApiResponse::success(board, "ok")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = CreatePayload,
    path = "/purchase-orders/health-followups",
    operation_id = "scm_po_health_followups_create",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn create(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<CreatePayload>,
) -> ApiResponse<FollowupBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return ApiResponse::bad_request("待办标题不能为空");
    }
    if title.chars().count() > 200 {
        return ApiResponse::bad_request("待办标题最多 200 字");
    }
    let owner = payload.owner_name.trim().to_string();
    if owner.is_empty() {
        return ApiResponse::bad_request("待办必须指定责任人");
    }
    let due = match NaiveDate::parse_from_str(payload.due_date.trim(), "%Y-%m-%d") {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("完成日期格式应为 YYYY-MM-DD"),
    };
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let po_no = payload
        .po_no
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let note = payload
        .note
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let res = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_followups
            (tenant_id, title, owner_name, po_no, due_date, note, status, created_by)
        VALUES ($1::uuid, $2, $3, $4, $5::date, $6, 'open', $7::uuid)
        "#
    ))
    .bind(tenant)
    .bind(&title)
    .bind(&owner)
    .bind(&po_no)
    .bind(due)
    .bind(&note)
    .bind(actor)
    .execute(&mut **txn)
    .await;

    if let Err(e) = res {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("创建会议待办失败", e));
    }

    let today = today_cst();
    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取会议待办失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!(error = %e, "会议待办创建提交失败");
            return ApiResponse::server_error("会议待办事务提交失败");
        }
    }
    ApiResponse::success(board, "已登记待办")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = DonePayload,
    path = "/purchase-orders/health-followups/done",
    operation_id = "scm_po_health_followups_done",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn done(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<DonePayload>,
) -> ApiResponse<FollowupBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let note = payload
        .note
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let title_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT title FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'open'
        "#
    ))
    .bind(tenant)
    .bind(payload.id)
    .fetch_optional(&mut **txn)
    .await;

    let title = match title_row {
        Ok(row) => row.map(|r| r.try_get::<String, _>("title").unwrap_or_default()),
        Err(e) => {
            tracing::warn!(error = %e, "读取 po_health_followups 标题失败，跳过定级到期校验");
            None
        }
    };

    if let Some(title) = title.as_deref() {
        if let Some(supplier) = review_supplier_from_title(title) {
            match latest_review_expired(&mut **txn, tenant, &supplier).await {
                Ok(true) => {
                    if let Some(t) = guard.take() {
                        let _ = t.rollback().await;
                    }
                    return ApiResponse::bad_request(
                        "该供应商定级已到期，请先在考核榜重新定级（定级后此待办会自动销号）",
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "定级到期校验查询失败，按未到期继续");
                }
            }
        }
    }

    let res = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_followups
        SET status = 'done',
            done_at = now(),
            done_by = $3::uuid,
            done_name = $4,
            done_note = $5
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'open'
        "#
    ))
    .bind(tenant)
    .bind(payload.id)
    .bind(actor)
    .bind(claims.username.as_str())
    .bind(&note)
    .execute(&mut **txn)
    .await;

    match res {
        Ok(r) if r.rows_affected() == 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "待办的提前退出分支提交失败（已返回 400，事务随 drop 回滚）");
                }
            }
            return ApiResponse::bad_request("这条待办不存在或已完成");
        }
        Ok(_) => {}
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("完成待办失败", e));
        }
    }

    let today = today_cst();
    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取会议待办失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!(error = %e, "会议待办完成提交失败");
            return ApiResponse::server_error("会议待办事务提交失败");
        }
    }
    ApiResponse::success(board, "已标记完成")
}

/// 一键生成的来源。
#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct GeneratePayload {
    /// commitment = 按责任人清过承诺日的单；recurrence = 按复发命中项复盘。
    pub source: String,
}

/// 从看板结论生成待办（T194）。
///
/// 承诺兑现/复发雷达只能看，周会后没人跟还是空的。这里把结论直接折成待办：
/// - commitment：每个有在办逾期的责任人一条，3 天内清账；
/// - recurrence：每个复发命中项一条，7 天内复盘。
/// 已存在同名未完成待办则跳过，重复点不会灌一堆。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = GeneratePayload,
    path = "/purchase-orders/health-followups/generate",
    operation_id = "scm_po_health_followups_generate",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn generate(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<GeneratePayload>,
) -> ApiResponse<FollowupBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let today = today_cst();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    // (标题, 责任人, 承诺日, 备注)
    let mut drafts: Vec<(String, String, NaiveDate, String)> = Vec::new();

    match payload.source.as_str() {
        "commitment" => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT COALESCE(owner_name, '') AS owner_name, po_no, due_date
                FROM scm.po_health_actions
                WHERE tenant_id = $1::uuid
                  AND deleted_at IS NULL
                  AND status <> 'closed'
                  AND due_date IS NOT NULL
                  AND due_date < $2::date
                ORDER BY due_date ASC
                "#
            ))
            .bind(tenant)
            .bind(today)
            .fetch_all(&mut **txn)
            .await;
            let rows = match rows {
                Ok(v) => v,
                Err(e) => {
                    if let Some(t) = guard.take() {
                        let _ = t.rollback().await;
                    }
                    return ApiResponse::from(TopemsError::internal("读取过承诺日的单失败", e));
                }
            };
            let mut by_owner: std::collections::BTreeMap<String, Vec<(String, NaiveDate)>> =
                std::collections::BTreeMap::new();
            for r in &rows {
                let raw: String = r.try_get("owner_name").unwrap_or_default();
                let owner = if raw.trim().is_empty() {
                    "unassigned".to_string()
                } else {
                    raw.trim().to_string()
                };
                let po_no: String = r.try_get("po_no").unwrap_or_default();
                let due: Option<NaiveDate> = r.try_get("due_date").ok().flatten();
                if let Some(d) = due {
                    by_owner.entry(owner).or_default().push((po_no, d));
                }
            }
            for (owner, list) in by_owner {
                // 没有责任人的单不生成待办：催「未指派」等于没催，先把人指派了再说。
                if owner == super::po_health_owner_closure::UNASSIGNED {
                    continue;
                }
                let n = list.len();
                let worst = list
                    .iter()
                    .map(|(_, d)| (today - *d).num_days())
                    .max()
                    .unwrap_or(0);
                let pos = list
                    .iter()
                    .map(|(p, _)| p.as_str())
                    .collect::<Vec<_>>()
                    .join("、");
                let title = format!("清理 {n} 张过承诺日的单");
                let note = format!("最近逾期 {worst} 天：{pos}（由承诺兑现看板生成）");
                drafts.push((title, owner, today + chrono::Duration::days(3), note));
            }
        }
        "recurrence" => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT po_no,
                       COALESCE(owner_name, '') AS owner_name,
                       status,
                       COALESCE(flags, '') AS flags
                FROM scm.po_health_actions
                WHERE tenant_id = $1::uuid AND deleted_at IS NULL
                ORDER BY po_no
                "#
            ))
            .bind(tenant)
            .fetch_all(&mut **txn)
            .await;
            let rows = match rows {
                Ok(v) => v,
                Err(e) => {
                    if let Some(t) = guard.take() {
                        let _ = t.rollback().await;
                    }
                    return ApiResponse::from(TopemsError::internal("读取复发命中项失败", e));
                }
            };
            let mut closed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            // 命中项 -> (责任人 -> 在办单数, 在办单号样本)
            let mut open_detail: std::collections::BTreeMap<
                String,
                (std::collections::BTreeMap<String, u32>, Vec<String>),
            > = std::collections::BTreeMap::new();
            for r in &rows {
                let status: String = r.try_get("status").unwrap_or_default();
                let raw: String = r.try_get("owner_name").unwrap_or_default();
                let owner = if raw.trim().is_empty() {
                    "unassigned".to_string()
                } else {
                    raw.trim().to_string()
                };
                let po_no: String = r.try_get("po_no").unwrap_or_default();
                let flags: String = r.try_get("flags").unwrap_or_default();
                for f in super::po_health_recurrence::normalize_flags(&flags) {
                    if status == "closed" {
                        closed.insert(f);
                    } else {
                        let e = open_detail.entry(f).or_default();
                        *e.0.entry(owner.clone()).or_insert(0) += 1;
                        if e.1.len() < 5 {
                            e.1.push(po_no.clone());
                        }
                    }
                }
            }
            for (flag, (owner_counts, pos)) in open_detail {
                if !closed.contains(&flag) {
                    continue;
                }
                let owner = owner_counts
                    .iter()
                    .max_by_key(|(_, c)| *c)
                    .map(|(o, _)| o.clone())
                    .unwrap_or_else(|| super::po_health_owner_closure::UNASSIGNED.to_string());
                // 同上：没有责任人就不生成待办。
                if owner == super::po_health_owner_closure::UNASSIGNED {
                    continue;
                }
                let label = super::po_health_recurrence::flag_label(&flag);
                let title = format!(
                    "复盘「{label}」复发（在办 {} 张、已销号过）",
                    owner_counts.values().sum::<u32>()
                );
                let note = format!("在办样本：{}（由复发雷达生成）", pos.join("、"));
                drafts.push((title, owner, today + chrono::Duration::days(7), note));
            }
        }
        other => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "不支持来源分支提交失败（已返回 400，事务随 drop 回滚）");
                }
            }
            return ApiResponse::bad_request(&format!("不支持的来源：{other}"));
        }
    }

    // 同名未完成待办不重复生成。
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT title FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid AND status = 'open'
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let existing_titles: std::collections::BTreeSet<String> = match existing {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| r.try_get::<String, _>("title").ok())
            .collect(),
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取现有待办失败", e));
        }
    };

    let mut created = 0u32;
    for (title, owner, due, note) in drafts {
        if existing_titles.contains(&title) {
            continue;
        }
        if title.chars().count() > 200 {
            continue;
        }
        let res = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_followups
                (tenant_id, title, owner_name, po_no, due_date, note, status, created_by)
            VALUES ($1::uuid, $2, $3, NULL, $4::date, $5, 'open', $6::uuid)
            ON CONFLICT DO NOTHING
            "#
        ))
        .bind(tenant)
        .bind(&title)
        .bind(&owner)
        .bind(due)
        .bind(&note)
        .bind(actor)
        .execute(&mut **txn)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => created += 1,
            Ok(_) => {}
            Err(e) => {
                if let Some(t) = guard.take() {
                    let _ = t.rollback().await;
                }
                return ApiResponse::from(TopemsError::internal("生成待办失败", e));
            }
        }
    }

    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取会议待办失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!(error = %e, "会议待办生成提交失败");
            return ApiResponse::server_error("会议待办事务提交失败");
        }
    }
    ApiResponse::success(board, &format!("已生成 {created} 条待办"))
}

/// 业务日按东八区算，避免容器 UTC 下把临界日判错。
fn today_cst() -> NaiveDate {
    let now = chrono::Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn overdue_only_when_open_and_past() {
        let today = d("2026-12-05");
        assert!(is_overdue("open", &d("2026-12-04"), &today));
        assert!(!is_overdue("open", &d("2026-12-05"), &today));
        assert!(!is_overdue("open", &d("2026-12-08"), &today));
        assert!(!is_overdue("done", &d("2026-11-01"), &today));
    }

    #[test]
    fn days_left_signed() {
        let today = d("2026-12-05");
        assert_eq!(days_left(&d("2026-12-08"), &today), 3);
        assert_eq!(days_left(&d("2026-12-02"), &today), -3);
        assert_eq!(days_left(&d("2026-12-05"), &today), 0);
    }

    #[test]
    fn status_labels() {
        assert_eq!(status_label("open"), "待完成");
        assert_eq!(status_label("done"), "已完成");
        assert_eq!(status_label("weird"), "待完成");
    }

    #[test]
    fn review_supplier_parsed_from_both_titles() {
        assert_eq!(
            review_supplier_from_title("供应商定级到期复评：西门子电机").as_deref(),
            Some("西门子电机")
        );
        assert_eq!(
            review_supplier_from_title("供应商定级即将到期：博世力士乐").as_deref(),
            Some("博世力士乐")
        );
        assert_eq!(review_supplier_from_title("整改会议：补发对账单"), None);
        assert_eq!(review_supplier_from_title("供应商定级到期复评：  "), None);
    }
}
