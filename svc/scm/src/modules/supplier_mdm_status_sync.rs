//! 供应商状态回落 MDM（T131）
//!
//! 冻结、退出、拉黑、停用都只改 `scm.suppliers.status`；供应商列表页读的是
//! `/api/master-data/suppliers`。SCM 这边停了，MDM 那份还写着 active ——
//! 列表上看着"活跃"，实际建单会被拦，采购不信页面就只能挨个试。
//!
//! 这里补上反向这一半：
//! - `GET  /suppliers/mdm-status-drift`        两边状态对不上的（含 MDM 里根本没有的）
//! - `POST /suppliers/{idOrNo}/align-mdm-status` 把 SCM 当前状态 PATCH 到 MDM
//! - `POST /suppliers/mdm-status-align-batch`  批量对齐
//!
//! 归档（archived）落到 MDM 记 `inactive`：MDM 侧只有 active/inactive 两档，
//! 归档对主数据的语义就是"别再用了"。

use axum::{
    extract::{Extension, Path, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::supplier_mdm_sync::mdm_base_url;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/mdm-status-drift", get(status_drift))
        .route("/suppliers/{idOrNo}/align-mdm-status", post(align_one))
        .route("/suppliers/mdm-status-align-batch", post(align_batch))
}

/// SCM 的三档状态折成 MDM 认的两档。
#[must_use]
pub fn map_status(scm_status: &str) -> &'static str {
    match scm_status {
        "active" => "active",
        _ => "inactive",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DriftSeverity {
    /// 两边一致
    Ok,
    /// 状态对不上，能一条 PATCH 改回来
    Drift,
    /// MDM 里没有这条，只能先补推（T130）
    Missing,
    /// MDM 里已经删了，不该在这儿改
    Gone,
    /// 档案上没编号，两边对不上号
    NoNumber,
}

#[must_use]
pub fn drift_severity(
    scm_status: &str,
    mdm_status: Option<&str>,
    mdm_deleted: bool,
) -> DriftSeverity {
    if mdm_deleted {
        return DriftSeverity::Gone;
    }
    let Some(mdm) = mdm_status else {
        return DriftSeverity::Missing;
    };
    if map_status(scm_status) == mdm {
        DriftSeverity::Ok
    } else {
        DriftSeverity::Drift
    }
}

#[must_use]
pub fn drift_hint(severity: DriftSeverity, scm_status: &str, mdm_status: Option<&str>) -> String {
    match severity {
        DriftSeverity::Ok => "两边一致".to_string(),
        DriftSeverity::Drift => {
            let mdm = mdm_status.unwrap_or("-");
            if scm_status == "active" {
                format!("SCM 在用（{scm_status}），MDM 写着 {mdm}，列表页会把它当停用的")
            } else {
                format!("SCM 已 {scm_status}，MDM 还写着 {mdm}，列表页看着能用其实下不了单")
            }
        }
        DriftSeverity::Missing => "MDM 里没有这条，先去补推".to_string(),
        DriftSeverity::Gone => "MDM 里已删除，这里改不回来，要走 MDM 恢复".to_string(),
        DriftSeverity::NoNumber => "这家没有供应商编号，两边对不上号，先补编号".to_string(),
    }
}

#[must_use]
pub fn drift_summary_hint(drifted: i64, missing: i64) -> String {
    if drifted == 0 && missing == 0 {
        return "两边状态都对得上".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    if drifted > 0 {
        parts.push(format!("{drifted} 家状态对不上"));
    }
    if missing > 0 {
        parts.push(format!("{missing} 家在 MDM 里还没有"));
    }
    parts.join("，")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftRow {
    pub supplier_id: String,
    pub supplier_no: String,
    pub supplier_name: String,
    pub scm_status: String,
    pub mdm_status: Option<String>,
    pub mdm_supplier_id: Option<String>,
    pub target_status: String,
    pub severity: DriftSeverity,
    pub fixable: bool,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftBoard {
    pub compared: i64,
    pub drifted: i64,
    pub missing: i64,
    pub gone: i64,
    pub no_number: i64,
    pub rows: Vec<DriftRow>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftQuery {
    /// drift（默认，只看对不上的）/ all
    pub scope: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/mdm-status-drift",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn status_drift(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Query(q): axum::extract::Query<DriftQuery>,
) -> ApiResponse<DriftBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               COALESCE(NULLIF(s.supplier_no, ''), s.code, '') AS supplier_no,
               s.name,
               s.status AS scm_status,
               s.mdm_supplier_id,
               m.id AS mdm_id,
               m.status AS mdm_status
        FROM scm.suppliers s
        LEFT JOIN LATERAL (
            SELECT m1.id, m1.status
            FROM master_data.mdm_suppliers m1
            WHERE m1.supplier_no = COALESCE(NULLIF(s.supplier_no, ''), s.code, '')
              AND m1.deleted_at IS NULL
            ORDER BY m1.created_at
            LIMIT 1
        ) m ON TRUE
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
        ORDER BY s.name
        LIMIT 500
        "#,
        "master_data"
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("MDM 状态比对失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MDM 状态比对失败", e));
        }
    };

    let mut compared = 0_i64;
    let mut drifted = 0_i64;
    let mut missing = 0_i64;
    let mut gone = 0_i64;
    let mut no_number = 0_i64;
    let mut out: Vec<DriftRow> = Vec::new();
    for r in rows {
        compared += 1;
        let scm_status: String = r.try_get("scm_status").unwrap_or_default();
        let mdm_status: Option<String> = r.try_get("mdm_status").ok().flatten();
        // 没有 supplier_no 的档案按编号对不上，单独归到 missing
        let supplier_no: String = r.try_get("supplier_no").unwrap_or_default();
        let severity = if supplier_no.trim().is_empty() {
            DriftSeverity::NoNumber
        } else {
            drift_severity(&scm_status, mdm_status.as_deref(), false)
        };
        match severity {
            DriftSeverity::Ok => {}
            DriftSeverity::Drift => drifted += 1,
            DriftSeverity::Missing => missing += 1,
            DriftSeverity::Gone => gone += 1,
            DriftSeverity::NoNumber => no_number += 1,
        }
        if q.scope.as_deref() != Some("all") && severity == DriftSeverity::Ok {
            continue;
        }
        let hint = drift_hint(severity, &scm_status, mdm_status.as_deref());
        out.push(DriftRow {
            supplier_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            supplier_no,
            supplier_name: r.try_get("name").unwrap_or_default(),
            target_status: map_status(&scm_status).to_string(),
            scm_status,
            mdm_status,
            mdm_supplier_id: r
                .try_get::<Option<Uuid>, _>("mdm_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            fixable: severity == DriftSeverity::Drift,
            hint,
            severity,
        });
    }
    let hint = drift_summary_hint(drifted, missing);
    ApiResponse::success(
        DriftBoard {
            compared,
            drifted,
            missing,
            gone,
            no_number,
            rows: out,
            hint,
        },
        "MDM 状态比完成",
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignReceipt {
    pub supplier_no: String,
    pub supplier_name: String,
    pub from_status: String,
    pub to_status: String,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignBatchReceipt {
    pub aligned: Vec<AlignReceipt>,
    pub failed: Vec<AlignFailure>,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignFailure {
    pub supplier_no: String,
    pub supplier_name: String,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlignBatchRequest {
    pub ids: Option<Vec<String>>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{idOrNo}/align-mdm-status",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn align_one(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<AlignReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 MDM 状态对齐作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let id = match resolve_supplier(&mut scope, tenant, &key).await {
        Ok(id) => id,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let token = auth_header(&headers);
    let outcome = align_in_txn(&mut scope, tenant, id, token.as_deref()).await;
    drop(scope);
    match outcome {
        Ok(receipt) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("MDM 状态对齐提交失败: {}", e);
                    return ApiResponse::from(TopemsError::internal("MDM 状态对齐提交失败", e));
                }
            }
            ApiResponse::success(receipt, "MDM 状态已对齐")
        }
        Err(msg) => ApiResponse::from(TopemsError::ValidationFailed(msg)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    request_body = AlignBatchRequest,
    path = "/suppliers/mdm-status-align-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn align_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Json(req): Json<AlignBatchRequest>,
) -> ApiResponse<AlignBatchReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let ids: Vec<Uuid> = match req.ids {
        Some(list) if !list.is_empty() => list
            .iter()
            .filter_map(|s| Uuid::parse_str(s).ok())
            .collect(),
        _ => sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT s.id
            FROM scm.suppliers s
            JOIN LATERAL (
                SELECT m1.id, m1.status
                FROM master_data.mdm_suppliers m1
                WHERE m1.supplier_no = COALESCE(NULLIF(s.supplier_no, ''), s.code, '')
                  AND m1.deleted_at IS NULL
                ORDER BY m1.created_at
                LIMIT 1
            ) m ON TRUE
            WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
              AND (CASE WHEN s.status = 'active' THEN 'active' ELSE 'inactive' END) <> m.status
            ORDER BY s.name
            LIMIT 100
            "#,
            "master_data"
        ))
        .bind(tenant)
        .fetch_all(&mut **txn)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
            Default::default()
        })
        .into_iter()
        .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
        .collect(),
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 MDM 同步作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };
    let token = auth_header(&headers);
    let mut aligned: Vec<AlignReceipt> = Vec::new();
    let mut failed: Vec<AlignFailure> = Vec::new();
    for id in ids {
        match align_in_txn(&mut scope, tenant, id, token.as_deref()).await {
            Ok(r) => aligned.push(r),
            Err(reason) => {
                let (no, name) = supplier_label(&mut scope, tenant, id)
                    .await
                    .unwrap_or_else(|| ("-".to_string(), "-".to_string()));
                failed.push(AlignFailure {
                    supplier_no: no,
                    supplier_name: name,
                    reason,
                });
            }
        }
    }
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("MDM 状态批量对齐提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MDM 状态批量对齐提交失败", e));
        }
    }
    let hint = if aligned.is_empty() && failed.is_empty() {
        "没有需要对齐的".to_string()
    } else {
        format!(
            "对齐 {} 家{}",
            aligned.len(),
            if failed.is_empty() {
                String::new()
            } else {
                format!("，{} 家失败", failed.len())
            }
        )
    };
    ApiResponse::success(
        AlignBatchReceipt {
            aligned,
            failed,
            hint,
        },
        "批量对齐完成",
    )
}

async fn align_in_txn(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
    token: Option<&str>,
) -> Result<AlignReceipt, String> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(s.supplier_no, ''), s.code, '') AS supplier_no,
               s.name, s.status AS scm_status, m.id AS mdm_id, m.status AS mdm_status
        FROM scm.suppliers s
        LEFT JOIN LATERAL (
            SELECT m1.id, m1.status
            FROM master_data.mdm_suppliers m1
            WHERE m1.supplier_no = COALESCE(NULLIF(s.supplier_no, ''), s.code, '')
              AND m1.deleted_at IS NULL
            ORDER BY m1.created_at
            LIMIT 1
        ) m ON TRUE
        WHERE s.id = $1 AND s.tenant_id = $2::uuid AND s.deleted_at IS NULL
        "#,
        "master_data"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| format!("读取供应商失败: {e}"))?
    .ok_or_else(|| "供应商不存在".to_string())?;

    let supplier_no: String = row.try_get("supplier_no").unwrap_or_default();
    let supplier_name: String = row.try_get("name").unwrap_or_default();
    let scm_status: String = row.try_get("scm_status").unwrap_or_default();
    let mdm_id: Option<Uuid> = row.try_get("mdm_id").ok().flatten();
    let mdm_status: Option<String> = row.try_get("mdm_status").ok().flatten();

    let Some(mdm_id) = mdm_id else {
        return Err("MDM 里没有这条，先用「补推 MDM」推过去".to_string());
    };
    let from_status = mdm_status.unwrap_or_else(|| "-".to_string());
    let to_status = map_status(&scm_status).to_string();
    if from_status == to_status {
        return Ok(AlignReceipt {
            supplier_no,
            supplier_name,
            from_status,
            to_status,
            hint: "两边本来就一致".to_string(),
        });
    }

    patch_mdm_status(mdm_id, &to_status, tenant, token).await?;

    sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.suppliers
        SET last_sync_at = NOW(), sync_error = NULL, updated_at = NOW()
        WHERE id = $1
        "#
    ))
    .bind(id)
    .execute(&mut *txn)
    .await
    .ok();

    Ok(AlignReceipt {
        supplier_no,
        supplier_name,
        from_status: from_status.clone(),
        to_status: to_status.clone(),
        hint: format!("MDM 从 {from_status} 改成 {to_status}"),
    })
}

/// 业务状态流转后自动把新状态回落到 MDM（T131 的自动版）。
///
/// 只在 MDM 里已有同编号供应商时 PATCH；没有建档的交给 T130 补推。
/// 失败不阻塞业务事务，由 `suppliers/mdm-status-drift` + 批量对齐兜底。
pub(crate) async fn align_after_transition(
    db: &topems_shared_db::Db,
    txn: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant: Uuid,
    supplier_id: Uuid,
    status: &str,
) -> Result<(), String> {
    let mut scope = db
        .scope_with(&mut *txn)
        .await
        .map_err(|e| format!("开启租户作用域失败: {e}"))?;
    let supplier_no: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT supplier_no FROM scm.suppliers WHERE id = $1::uuid"
    ))
    .bind(supplier_id)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| format!("读供应商编号失败: {e}"))?;
    let Some(supplier_no) = supplier_no.filter(|v| !v.trim().is_empty()) else {
        return Ok(());
    };
    let mdm_id: Option<Uuid> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT id FROM master_data.mdm_suppliers
        WHERE supplier_no = $1 AND deleted_at IS NULL
        ORDER BY created_at
        LIMIT 1
        "#,
        "master_data"
    ))
    .bind(&supplier_no)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| format!("查 MDM 供应商失败: {e}"))?;
    let Some(mdm_id) = mdm_id else {
        return Ok(());
    };
    patch_mdm_status(mdm_id, map_status(status), tenant, None).await
}

async fn patch_mdm_status(
    mdm_id: Uuid,
    status: &str,
    tenant: Uuid,
    token: Option<&str>,
) -> Result<(), String> {
    let url = format!("{}/suppliers/{}", mdm_base_url(), mdm_id);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| format!("HTTP 客户端创建失败: {e}"))?;
    let mut req = client
        .patch(&url)
        .header("x-tenant-id", tenant.to_string())
        .json(&serde_json::json!({ "status": status }));
    let token = token
        .map(str::to_string)
        .or_else(super::supplier_mdm_sync::service_token);
    if let Some(t) = token {
        req = req.header("authorization", t);
    }
    let resp = req.send().await.map_err(|e| format!("连不上 MDM: {e}"))?;
    let code = resp.status();
    if code.is_success() {
        return Ok(());
    }
    let text = resp.text().await.unwrap_or_default();
    tracing::warn!("MDM 状态 PATCH 失败 {}: {}", code, text);
    Err(format!("MDM 返回 {}", code.as_u16()))
}

fn auth_header(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

async fn resolve_supplier(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    key: &str,
) -> Result<Uuid, String> {
    if let Ok(id) = Uuid::parse_str(key) {
        return Ok(id);
    }
    sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id FROM scm.suppliers
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND (supplier_no = $2 OR code = $2)
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| format!("查供应商失败: {e}"))?
    .ok_or_else(|| format!("找不到供应商 {key}"))
}

async fn supplier_label(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
) -> Option<(String, String)> {
    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(supplier_no, ''), code, '') AS supplier_no, name
        FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    {
        // 读失败按「供应商缺失」处理会静默跳过同步，必须留痕
        Ok(row) => row?,
        Err(e) => {
            tracing::warn!(error = %e, supplier_id = %id, "读取供应商编号/名称失败，按缺失处理");
            return None;
        }
    };
    Some((
        row.try_get("supplier_no").unwrap_or_default(),
        row.try_get("name").unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archived_folds_to_inactive() {
        assert_eq!(map_status("archived"), "inactive");
        assert_eq!(map_status("inactive"), "inactive");
        assert_eq!(map_status("active"), "active");
    }

    #[test]
    fn inactive_vs_mdm_active_is_drift() {
        assert_eq!(
            drift_severity("inactive", Some("active"), false),
            DriftSeverity::Drift
        );
        assert!(
            drift_hint(DriftSeverity::Drift, "inactive", Some("active")).contains("列表页看着能用")
        );
    }

    #[test]
    fn same_status_is_ok() {
        assert_eq!(
            drift_severity("active", Some("active"), false),
            DriftSeverity::Ok
        );
        assert_eq!(
            drift_severity("archived", Some("inactive"), false),
            DriftSeverity::Ok
        );
    }

    #[test]
    fn absent_row_is_missing() {
        assert_eq!(
            drift_severity("active", None, false),
            DriftSeverity::Missing
        );
    }

    #[test]
    fn no_number_has_its_own_reason() {
        assert!(drift_hint(DriftSeverity::NoNumber, "active", None).contains("编号"));
    }

    #[test]
    fn summary_reads_naturally() {
        assert!(drift_summary_hint(0, 0).contains("都对得上"));
        let s = drift_summary_hint(5, 3);
        assert!(s.contains('5') && s.contains('3'));
    }
}
