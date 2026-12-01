//! 供应商资质到期预警（T95）。
//!
//! 准入资料里最容易被忽略的是有效期：营业执照、质量体系认证、安全生产许可证，
//! 到期当天没人提醒，供应商还在正常接单，出了事才发现资质早就过期。
//!
//! - 台账按「剩余天数」排，红/橙/黄三级；
//! - 已过期的直接建议进冻结（不自动冻，避免误伤在途单）；
//! - 续证登记一条新记录，旧记录置 renewed，历史留痕。

use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/certificate-board", get(board))
        .route(
            "/suppliers/{id}/certificates",
            get(list_by_supplier).post(register),
        )
}

// ===================== 纯判定 =====================

/// 临期阈值：60 天内算临期，30 天内算重点盯。
pub const EXPIRING_DAYS: i64 = 60;
pub const URGENT_DAYS: i64 = 30;

/// 按剩余天数判定状态。已过期就是 expired，不看阈值。
#[must_use]
pub fn cert_state(days_left: i64) -> &'static str {
    if days_left < 0 {
        "expired"
    } else if days_left <= EXPIRING_DAYS {
        "expiring"
    } else {
        "valid"
    }
}

/// 预警级别：红（已过期）/ 橙（30 天内）/ 黄（60 天内）/ 无。
#[must_use]
pub fn alert_level(days_left: i64) -> Option<&'static str> {
    if days_left < 0 {
        Some("red")
    } else if days_left <= URGENT_DAYS {
        Some("orange")
    } else if days_left <= EXPIRING_DAYS {
        Some("yellow")
    } else {
        None
    }
}

/// 资质过期是否足以建议冻结：只要有一张已过期就该提醒，但不自动执行。
#[must_use]
pub fn freeze_suggested(expired_count: i64) -> bool {
    expired_count > 0
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertRow {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub cert_type: String,
    pub cert_name: String,
    pub cert_no: Option<String>,
    pub issuer: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: String,
    pub days_left: i64,
    pub status: String,
    pub alert_level: Option<String>,
    pub freeze_level: Option<String>,
    pub owner: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoCertSupplier {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    /// T102：这一家最近一条在催的资质催办，前端据此显示"已在催，等到哪天"
    pub request_id: Option<String>,
    pub request_owner: Option<String>,
    pub request_due_date: Option<String>,
    pub request_overdue_days: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertBoard {
    pub rows: Vec<CertRow>,
    pub valid_count: i64,
    pub expiring_count: i64,
    pub expired_count: i64,
    pub urgent_count: i64,
    pub missing: Vec<NoCertSupplier>,
    /// 未登记的真实总数：missing 只取前 30 家给名单用，卡片上的数字要准
    pub missing_total: i64,
    pub days_window: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRequest {
    pub cert_type: Option<String>,
    pub cert_name: Option<String>,
    pub cert_no: Option<String>,
    pub issuer: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: String,
    pub owner: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub supersedes_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterResult {
    pub certificate: CertRow,
}

async fn load_frozen_levels(
    txn: &mut sqlx::PgConnection,
) -> Result<std::collections::HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT supplier_id::text AS supplier_id, COALESCE(level, 'suspended') AS level
        FROM scm.supplier_freeze_records
        WHERE deleted_at IS NULL AND status = 'frozen'
        "#
    ))
    .fetch_all(&mut *txn)
    .await?;
    let mut map = std::collections::HashMap::new();
    for r in rows {
        let id: String = r.try_get("supplier_id").unwrap_or_default();
        let level: String = r
            .try_get("level")
            .unwrap_or_else(|_| "suspended".to_string());
        map.insert(id, level);
    }
    Ok(map)
}

fn parse_date(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

fn normalize_type(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("business_license") => "business_license",
        Some("quality_system") => "quality_system",
        Some("environmental") => "environmental",
        Some("safety") => "safety",
        _ => "other",
    }
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/certificate-board",
    responses(
        (status = 200, description = "资质到期预警台账"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CertBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id::text AS id, c.supplier_id::text AS supplier_id, c.supplier_name,
               s.status AS supplier_status, c.cert_type, c.cert_name, c.cert_no, c.issuer,
               to_char(c.valid_from, 'YYYY-MM-DD') AS valid_from,
               to_char(c.valid_to, 'YYYY-MM-DD') AS valid_to,
               (c.valid_to - CURRENT_DATE)::bigint AS days_left,
               c.status, c.owner, c.note
        FROM scm.supplier_certificates c
        LEFT JOIN scm.suppliers s ON s.id = c.supplier_id AND s.deleted_at IS NULL
        WHERE c.deleted_at IS NULL AND c.status IN ('valid', 'expiring', 'expired')
        ORDER BY c.valid_to ASC
        "#
    ))
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load certificates", e)),
    };

    let frozen = load_frozen_levels(&mut *scope).await.unwrap_or_default();

    let mut valid_count = 0i64;
    let mut expiring_count = 0i64;
    let mut expired_count = 0i64;
    let mut urgent_count = 0i64;
    let mut out: Vec<CertRow> = Vec::with_capacity(rows.len());
    for r in &rows {
        let days_left: i64 = r.try_get("days_left").unwrap_or(0);
        let st = cert_state(days_left);
        match st {
            "expired" => expired_count += 1,
            "expiring" => expiring_count += 1,
            _ => valid_count += 1,
        }
        if (0..=URGENT_DAYS).contains(&days_left) {
            urgent_count += 1;
        }
        let sid: String = r.try_get("supplier_id").unwrap_or_default();
        out.push(CertRow {
            id: r.try_get("id").unwrap_or_default(),
            supplier_id: sid.clone(),
            supplier_name: r.try_get("supplier_name").ok(),
            supplier_status: r.try_get("supplier_status").ok(),
            cert_type: r
                .try_get("cert_type")
                .unwrap_or_else(|_| "other".to_string()),
            cert_name: r.try_get("cert_name").unwrap_or_default(),
            cert_no: r.try_get("cert_no").ok(),
            issuer: r.try_get("issuer").ok(),
            valid_from: r.try_get("valid_from").ok(),
            valid_to: r.try_get("valid_to").unwrap_or_default(),
            days_left,
            status: st.to_string(),
            alert_level: alert_level(days_left).map(str::to_string),
            freeze_level: frozen.get(&sid).cloned(),
            owner: r.try_get("owner").ok(),
            note: r.try_get("note").ok(),
        });
    }

    let miss_rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id::text AS supplier_id, s.name AS supplier_name, s.status AS supplier_status,
               (SELECT r.id::text FROM scm.supplier_certificate_requests r
                 WHERE r.supplier_id = s.id AND r.status = 'open' AND r.deleted_at IS NULL
                 ORDER BY r.requested_at DESC LIMIT 1) AS request_id,
               (SELECT r.owner FROM scm.supplier_certificate_requests r
                 WHERE r.supplier_id = s.id AND r.status = 'open' AND r.deleted_at IS NULL
                 ORDER BY r.requested_at DESC LIMIT 1) AS request_owner,
               (SELECT to_char(r.due_date, 'YYYY-MM-DD') FROM scm.supplier_certificate_requests r
                 WHERE r.supplier_id = s.id AND r.status = 'open' AND r.deleted_at IS NULL
                 ORDER BY r.requested_at DESC LIMIT 1) AS request_due_date,
               COALESCE((SELECT GREATEST(CURRENT_DATE - r.due_date, 0) FROM scm.supplier_certificate_requests r
                 WHERE r.supplier_id = s.id AND r.status = 'open' AND r.deleted_at IS NULL
                 ORDER BY r.requested_at DESC LIMIT 1), 0)::bigint AS request_overdue_days
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.status <> 'archived'
          AND NOT EXISTS (
              SELECT 1 FROM scm.supplier_certificates c
              WHERE c.supplier_id = s.id AND c.deleted_at IS NULL
                AND c.status IN ('valid', 'expiring', 'expired')
          )
        ORDER BY s.name
        LIMIT 30
        "#
    ))
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load missing certs", e)),
    };
    let missing_total: i64 = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS n
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.status <> 'archived'
          AND NOT EXISTS (
              SELECT 1 FROM scm.supplier_certificates c
              WHERE c.supplier_id = s.id AND c.deleted_at IS NULL
                AND c.status IN ('valid', 'expiring', 'expired')
          )
        "#
    ))
    .fetch_one(&mut *scope)
    .await
    {
        Ok(r) => r.try_get("n").unwrap_or(0),
        Err(e) => return ApiResponse::from(TopemsError::internal("count missing certs", e)),
    };

    let missing: Vec<NoCertSupplier> = miss_rows
        .iter()
        .map(|r| NoCertSupplier {
            supplier_id: r.try_get("supplier_id").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            supplier_status: r.try_get("supplier_status").ok(),
            request_id: r.try_get("request_id").ok().flatten(),
            request_owner: r.try_get("request_owner").ok().flatten(),
            request_due_date: r.try_get("request_due_date").ok().flatten(),
            request_overdue_days: r.try_get("request_overdue_days").unwrap_or(0),
        })
        .collect();

    ApiResponse::success(
        CertBoard {
            rows: out,
            valid_count,
            expiring_count,
            expired_count,
            urgent_count,
            missing,
            missing_total,
            days_window: EXPIRING_DAYS,
        },
        "ok",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/certificates",
    params(("id" = String, Path, description = "供应商 id")),
    responses(
        (status = 200, description = "供应商资质清单"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn list_by_supplier(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<CertBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let supplier = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id::text AS id, c.supplier_id::text AS supplier_id, c.supplier_name,
               s.status AS supplier_status, c.cert_type, c.cert_name, c.cert_no, c.issuer,
               to_char(c.valid_from, 'YYYY-MM-DD') AS valid_from,
               to_char(c.valid_to, 'YYYY-MM-DD') AS valid_to,
               (c.valid_to - CURRENT_DATE)::bigint AS days_left,
               c.status, c.owner, c.note
        FROM scm.supplier_certificates c
        LEFT JOIN scm.suppliers s ON s.id = c.supplier_id AND s.deleted_at IS NULL
        WHERE c.deleted_at IS NULL AND c.supplier_id = $1::uuid
          AND c.status IN ('valid', 'expiring', 'expired')
        ORDER BY c.valid_to ASC
        "#
    ))
    .bind(supplier)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load certificates", e)),
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let days_left: i64 = r.try_get("days_left").unwrap_or(0);
        out.push(CertRow {
            id: r.try_get("id").unwrap_or_default(),
            supplier_id: r.try_get("supplier_id").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            supplier_status: r.try_get("supplier_status").ok(),
            cert_type: r
                .try_get("cert_type")
                .unwrap_or_else(|_| "other".to_string()),
            cert_name: r.try_get("cert_name").unwrap_or_default(),
            cert_no: r.try_get("cert_no").ok(),
            issuer: r.try_get("issuer").ok(),
            valid_from: r.try_get("valid_from").ok(),
            valid_to: r.try_get("valid_to").unwrap_or_default(),
            days_left,
            status: cert_state(days_left).to_string(),
            alert_level: alert_level(days_left).map(str::to_string),
            freeze_level: None,
            owner: r.try_get("owner").ok(),
            note: r.try_get("note").ok(),
        });
    }
    ApiResponse::success(
        CertBoard {
            valid_count: crate::shared::cast::count_i64(
                out.iter().filter(|r| r.status == "valid").count(),
            ),
            expiring_count: crate::shared::cast::count_i64(
                out.iter().filter(|r| r.status == "expiring").count(),
            ),
            expired_count: crate::shared::cast::count_i64(
                out.iter().filter(|r| r.status == "expired").count(),
            ),
            urgent_count: crate::shared::cast::count_i64(
                out.iter()
                    .filter(|r| (0..=URGENT_DAYS).contains(&r.days_left))
                    .count(),
            ),

            days_window: EXPIRING_DAYS,
            rows: out,
            missing: Vec::new(),
            // 单家视图不关心未登记名单，这里给 0 而不是全租户总数
            missing_total: 0,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/certificates",
    params(("id" = String, Path, description = "供应商 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "登记供应商资质"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn register(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<RegisterRequest>,
) -> ApiResponse<RegisterResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_certificate 作用域失败: {}", e);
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
    let supplier = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let valid_to = match parse_date(&req.valid_to) {
        Some(d) => d,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "有效期格式应为 YYYY-MM-DD".into(),
            ))
        }
    };
    let valid_from = req.valid_from.as_deref().and_then(parse_date);
    if let Some(from) = valid_from {
        if from > valid_to {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "生效日期不能晚于有效期".into(),
            ));
        }
    }
    let today = Utc::now().date_naive();
    if valid_to < today {
        // 已过期的证照允许补录（如实登记），但状态直接是 expired，提示续证
        tracing::info!("登记已过期资质 supplier={}", supplier);
    }

    let supplier_row = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };
    let supplier_name: Option<String> = supplier_row.try_get("name").ok();
    let cert_type = normalize_type(req.cert_type.as_deref());
    let cert_name = req
        .cert_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(match cert_type {
            "business_license" => "营业执照",
            "quality_system" => "质量体系认证",
            "environmental" => "环境管理体系认证",
            "safety" => "安全生产许可证",
            _ => "资质证明",
        })
        .to_string();

    // 续证：旧记录置 renewed，保留历史
    if let Some(prev) = req
        .supersedes_id
        .as_deref()
        .and_then(|v| Uuid::parse_str(v).ok())
    {
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.supplier_certificates SET status = 'renewed', updated_at = now() WHERE id = $1 AND supplier_id = $2::uuid"
        ))
        .bind(prev)
        .bind(supplier)
        .execute(&mut *scope)
        .await
        {
            return ApiResponse::from(TopemsError::internal("mark previous renewed", e));
        }
    }

    let id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    let days_left = (valid_to - today).num_days();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_certificates
            (id, tenant_id, supplier_id, supplier_name, cert_type, cert_name, cert_no, issuer,
             valid_from, valid_to, status, owner, note, created_by, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, now(), now())
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(supplier)
    .bind(&supplier_name)
    .bind(cert_type)
    .bind(&cert_name)
    .bind(req.cert_no.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(req.issuer.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(valid_from)
    .bind(valid_to)
    .bind(cert_state(days_left))
    .bind(req.owner.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(req.note.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(created_by)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert certificate", e));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        RegisterResult {
            certificate: CertRow {
                id: id.to_string(),
                supplier_id: supplier.to_string(),
                supplier_name,
                supplier_status: None,
                cert_type: cert_type.to_string(),
                cert_name,
                cert_no: req.cert_no,
                issuer: req.issuer,
                valid_from: valid_from.map(|d| d.format("%Y-%m-%d").to_string()),
                valid_to: valid_to.format("%Y-%m-%d").to_string(),
                days_left,
                status: cert_state(days_left).to_string(),
                alert_level: alert_level(days_left).map(str::to_string),
                freeze_level: None,
                owner: req.owner,
                note: req.note,
            },
        },
        "资质已登记",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_by_days() {
        assert_eq!(cert_state(-1), "expired");
        assert_eq!(cert_state(0), "expiring");
        assert_eq!(cert_state(30), "expiring");
        assert_eq!(cert_state(61), "valid");
    }

    #[test]
    fn alert_levels() {
        assert_eq!(alert_level(-3), Some("red"));
        assert_eq!(alert_level(0), Some("orange"));
        assert_eq!(alert_level(30), Some("orange"));
        assert_eq!(alert_level(45), Some("yellow"));
        assert_eq!(alert_level(90), None);
    }

    #[test]
    fn freeze_hint() {
        assert!(freeze_suggested(1));
        assert!(!freeze_suggested(0));
    }

    #[test]
    fn type_normalization() {
        assert_eq!(normalize_type(Some("business_license")), "business_license");
        assert_eq!(normalize_type(Some("QUALITY_SYSTEM")), "quality_system");
        assert_eq!(normalize_type(Some("weird")), "other");
        assert_eq!(normalize_type(None), "other");
    }
}
