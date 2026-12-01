//! 供应商资质催办（T102）。
//!
//! T95 的台账能看出"还有 30 家一条资质都没登记"，但那只是一个数：谁去催、催到哪天、
//! 催了几回对方没回音，全在采购的聊天记录里。资质补齐是个跨部门、跨公司的长流程，
//! 没有待办就没有人负责。
//!
//! 这里补上这一层：
//! - 发起催办：指定资质类型、责任人、期望回传日（默认 14 天），一家一类只留一条在催；
//! - 催办台账：已超期多少天一眼可见，便于每周例会直接过；
//! - 补齐或放弃都留痕：done 时把新证照挂上去，waived 要写清为什么不催了。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/certificate-requests", get(board))
        .route("/suppliers/{id}/certificate-requests", post(create_request))
        .route(
            "/suppliers/certificate-requests/{id}/close",
            post(close_request),
        )
}

// ===================== 纯判定 =====================

/// 默认给对方 14 天：够走完盖章、扫描、发邮件，又不至于拖成"季度再说"。
pub const DEFAULT_DUE_DAYS: i64 = 14;

/// 没填期望日时按默认天数算。
#[must_use]
pub fn due_default(today: NaiveDate) -> NaiveDate {
    today + Duration::days(DEFAULT_DUE_DAYS)
}

/// 超期天数：到期日已过多少天。没设到期日、或还没到期都是 0。
#[must_use]
pub fn overdue_days(due: Option<NaiveDate>, today: NaiveDate) -> i64 {
    match due {
        Some(d) => (today - d).num_days().max(0),
        None => 0,
    }
}

/// 资质类型收敛到固定几档，前端下拉和统计才对得上。
#[must_use]
pub fn normalize_type(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("quality_system") => "quality_system",
        Some("environmental") => "environmental",
        Some("safety") => "safety",
        Some("other") => "other",
        Some("business_license") => "business_license",
        _ => "business_license",
    }
}

/// 类型对应的证照名，催办单上不能只写"营业执照"，得写清要哪张。
#[must_use]
pub fn default_cert_name(cert_type: &str) -> &'static str {
    match cert_type {
        "quality_system" => "质量体系认证 ISO9001",
        "environmental" => "环境管理体系认证",
        "safety" => "安全生产许可证",
        "other" => "其他资质",
        _ => "营业执照",
    }
}

/// 收口只有两种：真补齐了（done），或者决定不催了（waived）。
/// 传别的值一律拒绝，免得台账出现"半开半关"的状态。
#[must_use]
pub fn normalize_close_status(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("done") => Some("done"),
        Some("waived") => Some("waived"),
        _ => None,
    }
}

/// 还有多久到期（负数表示已超期），给台账排序和前端红黄标用。
#[must_use]
pub fn days_left(due: Option<NaiveDate>, today: NaiveDate) -> Option<i64> {
    due.map(|d| (d - today).num_days())
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertRequest {
    pub id: String,
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub cert_type: String,
    pub cert_name: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    pub days_left: Option<i64>,
    pub overdue_days: i64,
    pub status: String,
    pub note: Option<String>,
    pub requested_at: String,
    pub closed_at: Option<String>,
    pub close_note: Option<String>,
    pub certificate_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestBoard {
    pub items: Vec<CertRequest>,
    pub open_count: i64,
    pub overdue_count: i64,
    pub done_count: i64,
    pub due_days: i64,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRequest {
    pub cert_type: Option<String>,
    pub cert_name: Option<String>,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseRequest {
    pub status: Option<String>,
    pub note: Option<String>,
    pub certificate_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub id: String,
    pub supplier_id: String,
    pub cert_type: String,
    pub due_date: Option<String>,
    pub reused: bool,
}

fn parse_date(raw: Option<&str>) -> Option<NaiveDate> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
}

async fn load_items(
    txn: &mut sqlx::PgConnection,
    status: Option<&str>,
) -> Result<Vec<CertRequest>, TopemsError> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_no, supplier_name,
               cert_type, cert_name, owner, status, note,
               to_char(due_date, 'YYYY-MM-DD') AS due_date,
               to_char(requested_at, 'YYYY-MM-DD HH24:MI') AS requested_at,
               to_char(closed_at, 'YYYY-MM-DD HH24:MI') AS closed_at,
               close_note, certificate_id::text AS certificate_id,
               CASE WHEN due_date IS NOT NULL THEN (due_date - CURRENT_DATE) ELSE NULL END AS days_left
        FROM scm.supplier_certificate_requests
        WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1)
        ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, due_date NULLS LAST, requested_at DESC
        LIMIT 200
        "#
    ))
    .bind(status)
    .fetch_all(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("load certificate requests", e))?;

    let today = Utc::now().date_naive();
    Ok(rows
        .iter()
        .map(|r| {
            let due: Option<String> = r.try_get("due_date").ok();
            let due_d = due
                .as_deref()
                .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
            CertRequest {
                id: r.try_get("id").unwrap_or_default(),
                supplier_id: r.try_get("supplier_id").unwrap_or_default(),
                supplier_no: r.try_get("supplier_no").ok(),
                supplier_name: r.try_get("supplier_name").ok(),
                cert_type: r
                    .try_get("cert_type")
                    .unwrap_or_else(|_| "business_license".to_string()),
                cert_name: r.try_get("cert_name").unwrap_or_default(),
                owner: r.try_get("owner").ok(),
                due_date: due,
                days_left: days_left(due_d, today),
                overdue_days: overdue_days(due_d, today),
                status: r.try_get("status").unwrap_or_default(),
                note: r.try_get("note").ok(),
                requested_at: r.try_get("requested_at").unwrap_or_default(),
                closed_at: r.try_get("closed_at").ok(),
                close_note: r.try_get("close_note").ok(),
                certificate_id: r.try_get("certificate_id").ok(),
            }
        })
        .collect())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/certificate-requests",
    params(
        ("status" = Option<String>, Query, description = "open/done/waived，缺省全部"),
        ("supplier" = Option<String>, Query, description = "按供应商筛选（ID 或业务编号）")
    ),
    responses(
        (status = 200, description = "资质催办台账（含在催/逾期/已收口统计）"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-certificate-request"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<RequestBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate_request 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }

    // 统计一律按全量算，不受 status 过滤影响，否则切到"已放弃"就看不出还有多少在催
    let all = match load_items(&mut *scope, None).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let open_count = count_i64(all.iter().filter(|i| i.status == "open").count());
    let overdue_count = count_i64(
        all.iter()
            .filter(|i| i.status == "open" && i.overdue_days > 0)
            .count(),
    );
    let done_count = count_i64(all.iter().filter(|i| i.status == "done").count());

    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "all");
    let items = match status {
        Some(s) => match load_items(&mut *scope, Some(s)).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        },
        None => all,
    };

    ApiResponse::success(
        RequestBoard {
            items,
            open_count,
            overdue_count,
            done_count,
            due_days: DEFAULT_DUE_DAYS,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/certificate-requests",
    params(("id" = String, Path, description = "供应商 ID 或业务编号")),
    responses(
        (status = 200, description = "已生成资质催办单"),
        (status = 400, description = "参数校验失败"),
        (status = 404, description = "供应商不存在"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-certificate-request"
)]
pub async fn create_request(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<CreateRequest>>,
) -> ApiResponse<CreateResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate_request 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier = match super::supplier_profile::resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let req = body.map(|b| b.0).unwrap_or(CreateRequest {
        cert_type: None,
        cert_name: None,
        owner: None,
        due_date: None,
        note: None,
    });

    let today = Utc::now().date_naive();
    let cert_type = normalize_type(req.cert_type.as_deref());
    let cert_name = req
        .cert_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_cert_name(cert_type).to_string());

    let due = match req.due_date.as_deref() {
        Some(v) if !v.trim().is_empty() => match parse_date(Some(v)) {
            Some(d) => d,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "期望回传日格式应为 YYYY-MM-DD".into(),
                ));
            }
        },
        _ => due_default(today),
    };
    if due < today {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "期望回传日不能早于今天".into(),
        ));
    }

    let s = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT supplier_no, name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
    };

    // 已在催的就不再建一条：告诉人是谁在跟、等到哪天，避免两个人各催一遍
    if let Ok(Some(existing)) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, owner, to_char(due_date, 'YYYY-MM-DD') AS due_date
        FROM scm.supplier_certificate_requests
        WHERE supplier_id = $1::uuid AND cert_type = $2 AND status = 'open' AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(supplier)
    .bind(cert_type)
    .fetch_optional(&mut *scope)
    .await
    {
        let owner: Option<String> = existing.try_get("owner").ok();
        let d: Option<String> = existing.try_get("due_date").ok();
        return ApiResponse::success(
            CreateResult {
                id: existing.try_get("id").unwrap_or_default(),
                supplier_id: supplier.to_string(),
                cert_type: cert_type.to_string(),
                due_date: d.clone(),
                reused: true,
            },
            &format!(
                "这家在催了：{}，等到 {}",
                owner.unwrap_or_else(|| "责任人未填".into()),
                d.unwrap_or_else(|| "未设日期".into())
            ),
        );
    }

    let id_new = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_certificate_requests
            (id, tenant_id, supplier_id, supplier_no, supplier_name, cert_type, cert_name,
             owner, due_date, status, note, requested_by, requested_at, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::date, 'open', $10, $11, now(), now(), now())
        "#
    ))
    .bind(id_new)
    .bind(tenant)
    .bind(supplier)
    .bind(s.try_get::<Option<String>, _>("supplier_no").ok().flatten())
    .bind(s.try_get::<Option<String>, _>("name").ok().flatten())
    .bind(cert_type)
    .bind(&cert_name)
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(due)
    .bind(req.note.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(created_by)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert certificate request", e));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        CreateResult {
            id: id_new.to_string(),
            supplier_id: supplier.to_string(),
            cert_type: cert_type.to_string(),
            due_date: Some(due.to_string()),
            reused: false,
        },
        "已发起催办",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/certificate-requests/{id}/close",
    params(("id" = Uuid, Path, description = "催办单 ID")),
    responses(
        (status = 200, description = "催办单已收口"),
        (status = 400, description = "状态或参数校验失败"),
        (status = 404, description = "催办单不存在"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-certificate-request"
)]
pub async fn close_request(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<CloseRequest>>,
) -> ApiResponse<CertRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate_request 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let req = body.map(|b| b.0).unwrap_or(CloseRequest {
        status: None,
        note: None,
        certificate_id: None,
    });
    let Some(status) = normalize_close_status(req.status.as_deref()) else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "收口只能是 done（已补齐）或 waived（不催了）".into(),
        ));
    };
    let rid = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("催办单号不合法".into()));
        }
    };

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_name, cert_name, status
        FROM scm.supplier_certificate_requests
        WHERE id = $1::uuid AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(rid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("催办单不存在".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load request", e)),
    };
    let cur_status: String = row.try_get("status").unwrap_or_default();
    if cur_status != "open" {
        return ApiResponse::from(TopemsError::ValidationFailed("这条催办已经收口了".into()));
    }

    let note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    if status == "waived" && note.as_deref().is_none_or(|v| v.chars().count() < 2) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "不催了要写清原因（至少 2 个字）".into(),
        ));
    }
    let cert_id = req
        .certificate_id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .and_then(|v| Uuid::parse_str(v).ok());
    if status == "done" && cert_id.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "标记已补齐时要挂上登记的那张证照".into(),
        ));
    }
    if let Some(cid) = cert_id {
        let exists = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT 1 AS ok FROM scm.supplier_certificates WHERE id = $1::uuid AND deleted_at IS NULL"
        ))
        .bind(cid)
        .fetch_optional(&mut *scope)
        .await;
        if !matches!(exists, Ok(Some(_))) {
            return ApiResponse::from(TopemsError::ValidationFailed("挂的证照不存在".into()));
        }
    }

    let closed_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_certificate_requests
           SET status = $2, closed_at = now(), closed_by = $3, close_note = $4,
               certificate_id = $5, updated_at = now()
         WHERE id = $1::uuid AND status = 'open' AND deleted_at IS NULL
        "#
    ))
    .bind(rid)
    .bind(status)
    .bind(closed_by)
    .bind(&note)
    .bind(cert_id)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("close certificate request", e));
    }

    let items = match load_items(&mut *scope, None).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let closed = items
        .into_iter()
        .find(|i| i.id == rid.to_string())
        .unwrap_or(CertRequest {
            id: rid.to_string(),
            supplier_id: row.try_get("supplier_id").unwrap_or_default(),
            supplier_no: None,
            supplier_name: row.try_get("supplier_name").ok(),
            cert_type: "business_license".into(),
            cert_name: row.try_get("cert_name").unwrap_or_default(),
            owner: None,
            due_date: None,
            days_left: None,
            overdue_days: 0,
            status: status.to_string(),
            note: None,
            requested_at: String::new(),
            closed_at: None,
            close_note: note.clone(),
            certificate_id: cert_id.map(|v| v.to_string()),
        });

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        closed,
        if status == "done" {
            "已标记补齐"
        } else {
            "已停止催办"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn default_due_is_two_weeks_out() {
        assert_eq!(due_default(d("2026-12-01")), d("2026-12-15"));
    }

    #[test]
    fn overdue_only_counts_past_due() {
        let today = d("2026-12-01");
        assert_eq!(overdue_days(Some(d("2026-11-25")), today), 6);
        assert_eq!(overdue_days(Some(today), today), 0);
        assert_eq!(overdue_days(Some(d("2026-12-20")), today), 0);
        assert_eq!(overdue_days(None, today), 0);
    }

    #[test]
    fn days_left_keeps_sign() {
        let today = d("2026-12-01");
        assert_eq!(days_left(Some(d("2026-12-11")), today), Some(10));
        assert_eq!(days_left(Some(d("2026-11-30")), today), Some(-1));
        assert_eq!(days_left(None, today), None);
    }

    #[test]
    fn cert_type_falls_back_to_business_license() {
        assert_eq!(normalize_type(Some("safety")), "safety");
        assert_eq!(normalize_type(Some(" SAFETY ")), "safety");
        assert_eq!(normalize_type(Some("weird")), "business_license");
        assert_eq!(normalize_type(None), "business_license");
    }

    #[test]
    fn cert_name_is_readable() {
        assert_eq!(default_cert_name("business_license"), "营业执照");
        assert_eq!(default_cert_name("safety"), "安全生产许可证");
        assert_eq!(default_cert_name("unknown"), "营业执照");
    }

    #[test]
    fn close_status_rejects_other_values() {
        assert_eq!(normalize_close_status(Some("done")), Some("done"));
        assert_eq!(normalize_close_status(Some("WAIVED")), Some("waived"));
        assert_eq!(normalize_close_status(Some("open")), None);
        assert_eq!(normalize_close_status(None), None);
    }
}
