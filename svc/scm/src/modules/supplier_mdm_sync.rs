//! SCM → MDM 供应商补推（T130）
//!
//! 准入建档（T61）只写 `scm.suppliers`，MDM 一份都没有；而供应商列表页读的是
//! `/api/master-data/suppliers` —— 刚建档的供应商在列表里搜不到，采购只能靠编号
//! 去别的面板里捞。两套主数据各写各的，迟早对不上。
//!
//! 这里补上「SCM 建出来的档案推到 MDM」这条路：
//! - `GET  /suppliers/mdm-gap`               SCM 有、MDM 没有的供应商（默认只看有业务动作的）
//! - `POST /suppliers/{idOrNo}/push-to-mdm`  推一家（已有就复用，不重复建）
//! - `POST /suppliers/mdm-push-batch`        批量推（不传 ids 就推重点范围）
//!
//! 推送走 MDM 自己的 `POST /api/master-data/suppliers`，不直接写别人的 schema；
//! 成功回写 `mdm_supplier_id` / `mdm_pushed_at`，失败把原因留在 `sync_error` 并累加
//! `sync_retry_count`，下次重推能看出卡在哪。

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

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/mdm-gap", get(mdm_gap))
        .route("/suppliers/{idOrNo}/push-to-mdm", post(push_one))
        .route("/suppliers/mdm-push-batch", post(push_batch))
}

/// MDM 服务的 base url；本地默认按端口拼，部署时用环境变量覆盖。
#[must_use]
pub fn mdm_base_url() -> String {
    if let Ok(v) = std::env::var("MASTER_DATA_BASE_URL") {
        if !v.trim().is_empty() {
            return v.trim_end_matches('/').to_string();
        }
    }
    let port = std::env::var("MASTER_DATA_PORT").unwrap_or_else(|_| "8090".to_string());
    format!("http://127.0.0.1:{port}/api/master-data")
}

/// 没编号就推不了：MDM 的 supplier_no 是业务主键，自动生成的号两边对不上。
#[must_use]
pub fn push_blocker(supplier_no: &str, name: &str, already: bool) -> Option<String> {
    if already {
        return None;
    }
    if supplier_no.trim().is_empty() {
        return Some("这家没有供应商编号，推过去两边对不上，先补编号".to_string());
    }
    if name.trim().is_empty() {
        return Some("这家没有名称，MDM 会拒".to_string());
    }
    None
}

/// 自动批量推不碰明显是测试/临时档案的名字，免得把试数据灌进权威主数据；
/// 单家推不受这个限制，需要时手动点。
#[must_use]
pub fn auto_batch_skip(name: &str) -> bool {
    let n = name.trim_start();
    ["测试", "Test", "TMP", "DEL", "AUTOname"]
        .iter()
        .any(|p| n.starts_with(p))
}

#[must_use]
pub fn gap_hint(total: i64) -> String {
    if total == 0 {
        return "有业务动作的供应商都已经在 MDM 里了".to_string();
    }
    format!("{total} 家 SCM 里有、MDM 里没有，列表页搜不到它们")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GapRow {
    pub supplier_id: String,
    pub supplier_no: String,
    pub supplier_name: String,
    pub status: String,
    pub material_count: i64,
    pub order_count: i64,
    pub from_admission: bool,
    pub last_error: Option<String>,
    pub retry_count: i64,
    pub ready: bool,
    pub auto_skip: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GapBoard {
    pub total: i64,
    pub dormant_skipped: i64,
    pub rows: Vec<GapRow>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GapQuery {
    /// active（默认，只看有业务动作的）/ all
    pub scope: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/mdm-gap",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn mdm_gap(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Query(q): axum::extract::Query<GapQuery>,
) -> ApiResponse<GapBoard> {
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
               COALESCE(s.supplier_no, s.code, '') AS supplier_no,
               s.name,
               s.status,
               s.sync_error,
               COALESCE(s.sync_retry_count, 0)::bigint AS retry_count,
               (COALESCE(s.remarks, '') LIKE '%[准入建档]%') AS from_admission,
               (SELECT COUNT(*)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL) AS material_count,
               (SELECT COUNT(*)::bigint FROM scm.purchase_orders po
                 WHERE po.supplier_id = s.id AND po.deleted_at IS NULL) AS order_count
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
          AND s.mdm_supplier_id IS NULL
        ORDER BY (s.sync_error IS NOT NULL) DESC, s.name
        LIMIT 500
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("MDM 缺口查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MDM 缺口查询失败", e));
        }
    };

    let mut all: Vec<GapRow> = Vec::new();
    let mut dormant_skipped = 0_i64;
    for r in rows {
        let material_count: i64 = r.try_get("material_count").unwrap_or(0);
        let order_count: i64 = r.try_get("order_count").unwrap_or(0);
        let from_admission: bool = r.try_get("from_admission").unwrap_or(false);
        let active_scope = material_count > 0 || order_count > 0 || from_admission;
        if q.scope.as_deref() != Some("all") && !active_scope {
            dormant_skipped += 1;
            continue;
        }
        let supplier_no: String = r.try_get("supplier_no").unwrap_or_default();
        let name: String = r.try_get("name").unwrap_or_default();
        let reason = push_blocker(&supplier_no, &name, false);
        all.push(GapRow {
            supplier_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            supplier_no,
            auto_skip: auto_batch_skip(&name),
            supplier_name: name,
            status: r.try_get("status").unwrap_or_default(),
            material_count,
            order_count,
            from_admission,
            last_error: r.try_get("sync_error").ok().flatten(),
            retry_count: r.try_get("retry_count").unwrap_or(0),
            ready: reason.is_none(),
            reason,
        });
    }

    let total = crate::shared::cast::count_i64(all.len());
    let hint = gap_hint(total);
    ApiResponse::success(
        GapBoard {
            total,
            dormant_skipped,
            rows: all,
            hint,
        },
        "MDM 缺口加载完成",
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushReceipt {
    pub supplier_no: String,
    pub supplier_name: String,
    pub mdm_supplier_id: String,
    pub created: bool,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushBatchRequest {
    pub ids: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushBatchReceipt {
    pub created: Vec<PushReceipt>,
    pub reused: Vec<PushReceipt>,
    pub failed: Vec<PushFailure>,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushFailure {
    pub supplier_no: String,
    pub supplier_name: String,
    pub reason: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{idOrNo}/push-to-mdm",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn push_one(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<PushReceipt> {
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
            tracing::error!("建立 MDM 同步作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let id = match resolve_supplier(&mut scope, tenant, &key).await {
        Ok(id) => id,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let token = auth_header(&headers);
    let outcome = push_in_txn(&mut scope, tenant, id, token.as_deref()).await;
    drop(scope);
    match outcome {
        Ok(receipt) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("MDM 补推提交失败: {}", e);
                    return ApiResponse::from(TopemsError::internal("MDM 补推提交失败", e));
                }
            }
            ApiResponse::success(receipt, "已推到 MDM")
        }
        Err(msg) => ApiResponse::from(TopemsError::ValidationFailed(msg)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    request_body = PushBatchRequest,
    path = "/suppliers/mdm-push-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn push_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Json(req): Json<PushBatchRequest>,
) -> ApiResponse<PushBatchReceipt> {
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
        _ => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT s.id FROM scm.suppliers s
                WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
                  AND s.mdm_supplier_id IS NULL
                  AND (
                        COALESCE(s.supplier_no, '') <> ''
                    AND s.name NOT LIKE '测试%'
                    AND s.name NOT LIKE 'Test%'
                    AND s.name NOT LIKE 'TMP%'
                    AND s.name NOT LIKE 'DEL%'
                    AND s.name NOT LIKE 'AUTOname%'
                    AND (
                          EXISTS (SELECT 1 FROM scm.supplier_products sp
                                   WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL)
                       OR EXISTS (SELECT 1 FROM scm.purchase_orders po
                                   WHERE po.supplier_id = s.id AND po.deleted_at IS NULL)
                       OR COALESCE(s.remarks, '') LIKE '%[准入建档]%'
                    )
                  )
                ORDER BY (s.sync_error IS NOT NULL) DESC, s.name
                LIMIT 50
                "#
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
            .collect();
            rows
        }
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 MDM 同步作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };
    let token = auth_header(&headers);
    let mut created: Vec<PushReceipt> = Vec::new();
    let mut reused: Vec<PushReceipt> = Vec::new();
    let mut failed: Vec<PushFailure> = Vec::new();
    for id in ids {
        let label = supplier_label(&mut scope, tenant, id)
            .await
            .unwrap_or_else(|| ("-".to_string(), "-".to_string()));
        match push_in_txn(&mut scope, tenant, id, token.as_deref()).await {
            Ok(r) if r.created => created.push(r),
            Ok(r) => reused.push(r),
            Err(msg) => failed.push(PushFailure {
                supplier_no: label.0,
                supplier_name: label.1,
                reason: msg,
            }),
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("MDM 批量补推提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MDM 批量补推提交失败", e));
        }
    }

    let hint = if created.is_empty() && reused.is_empty() && failed.is_empty() {
        "没有需要补推的供应商".to_string()
    } else {
        format!(
            "推成 {} 家，复用 {} 家{}",
            created.len(),
            reused.len(),
            if failed.is_empty() {
                String::new()
            } else {
                format!("，{} 家失败", failed.len())
            }
        )
    };
    ApiResponse::success(
        PushBatchReceipt {
            created,
            reused,
            failed,
            hint,
        },
        "批量补推完成",
    )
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
        SELECT COALESCE(supplier_no, code, '') AS supplier_no, name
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

#[derive(Debug, Clone)]
struct SupplierPayload {
    supplier_no: String,
    name: String,
    legal_name: Option<String>,
    category: Option<String>,
    status: String,
    tax_id: Option<String>,
    address: Option<String>,
    contact_person: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    lead_time_days: Option<i64>,
    remarks: Option<String>,
    existing_mdm: Option<Uuid>,
}

async fn load_payload(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
) -> Result<SupplierPayload, String> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.supplier_no, s.code, s.name, s.legal_name, s.category, s.status,
               s.tax_id, s.address, s.contact_person, s.phone, s.email,
               s.lead_time_days::bigint AS lead_time_days, s.remarks, s.mdm_supplier_id
        FROM scm.suppliers s
        WHERE s.id = $1 AND s.tenant_id = $2::uuid AND s.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| format!("读取供应商失败: {e}"))?
    .ok_or_else(|| "供应商不存在".to_string())?;

    let supplier_no: String = row
        .try_get::<Option<String>, _>("supplier_no")
        .ok()
        .flatten()
        .or_else(|| row.try_get::<Option<String>, _>("code").ok().flatten())
        .unwrap_or_default();
    Ok(SupplierPayload {
        supplier_no,
        name: row.try_get("name").unwrap_or_default(),
        legal_name: row.try_get("legal_name").ok().flatten(),
        category: row.try_get("category").ok().flatten(),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "active".to_string()),
        tax_id: row.try_get("tax_id").ok().flatten(),
        address: row.try_get("address").ok().flatten(),
        contact_person: row.try_get("contact_person").ok().flatten(),
        phone: row.try_get("phone").ok().flatten(),
        email: row.try_get("email").ok().flatten(),
        lead_time_days: row.try_get("lead_time_days").ok().flatten(),
        remarks: row.try_get("remarks").ok().flatten(),
        existing_mdm: row.try_get("mdm_supplier_id").ok().flatten(),
    })
}

pub(crate) async fn push_in_txn(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
    token: Option<&str>,
) -> Result<PushReceipt, String> {
    let p = load_payload(txn, tenant, id).await?;

    if let Some(existing) = p.existing_mdm {
        return Ok(PushReceipt {
            supplier_no: p.supplier_no,
            supplier_name: p.name,
            mdm_supplier_id: existing.to_string(),
            created: false,
            hint: "这家之前推过了，MDM 里有同一个编号".to_string(),
        });
    }
    if let Some(reason) = push_blocker(&p.supplier_no, &p.name, false) {
        return Err(reason);
    }

    // MDM 侧按编号判重：有了就记下来复用，不再造第二条
    let existing: Option<Uuid> = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id FROM master_data.mdm_suppliers
        WHERE supplier_no = $1 AND deleted_at IS NULL
        ORDER BY created_at
        LIMIT 1
        "#,
        "master_data"
    ))
    .bind(&p.supplier_no)
    .fetch_optional(&mut *txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    });

    let (mdm_id, created) = match existing {
        Some(found) => (found, false),
        None => {
            let body = serde_json::json!({
                "supplier_no": p.supplier_no,
                "name": p.name,
                "legal_name": p.legal_name,
                "category": p.category,
                "status": p.status,
                "tax_id": p.tax_id,
                "address": p.address,
                "contact_person": p.contact_person,
                "phone": p.phone,
                "email": p.email,
                "lead_time_days": p.lead_time_days,
                "remarks": p.remarks,
            });
            match post_to_mdm(&body, tenant, token).await {
                Ok(new_id) => (new_id, true),
                Err(msg) => {
                    sqlx::query(only_own_schema_query!(
                        "scm",
                        r#"
                        UPDATE scm.suppliers
                        SET sync_error = $2, sync_retry_count = COALESCE(sync_retry_count, 0) + 1,
                            updated_at = NOW()
                        WHERE id = $1
                        "#
                    ))
                    .bind(id)
                    .bind(&msg)
                    .execute(&mut *txn)
                    .await
                    .ok();
                    return Err(msg);
                }
            }
        }
    };

    sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.suppliers
        SET mdm_supplier_id = $2, mdm_pushed_at = NOW(), last_sync_at = NOW(),
            sync_error = NULL, updated_at = NOW()
        WHERE id = $1
        "#
    ))
    .bind(id)
    .bind(mdm_id)
    .execute(&mut *txn)
    .await
    .map_err(|e| format!("回写 MDM 编号失败: {e}"))?;

    Ok(PushReceipt {
        supplier_no: p.supplier_no,
        supplier_name: p.name,
        mdm_supplier_id: mdm_id.to_string(),
        created,
        hint: if created {
            "已在 MDM 建档，列表页搜得到这家了".to_string()
        } else {
            "MDM 里本来就有同编号，已关联".to_string()
        },
    })
}

async fn post_to_mdm(
    body: &serde_json::Value,
    tenant: Uuid,
    token: Option<&str>,
) -> Result<Uuid, String> {
    let url = format!("{}/suppliers", mdm_base_url());
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| format!("HTTP 客户端创建失败: {e}"))?;
    let mut req = client
        .post(&url)
        .header("x-tenant-id", tenant.to_string())
        .json(body);
    let token = token.map(str::to_string).or_else(service_token);
    if let Some(t) = token {
        req = req.header("authorization", t);
    }
    let resp = req.send().await.map_err(|e| format!("连不上 MDM: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "MDM 返回 {}：{}",
            status.as_u16(),
            truncate(&text, 160)
        ));
    }
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("MDM 返回不是 JSON: {e}"))?;
    let id = json
        .get("data")
        .and_then(|d| d.get("id"))
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok());
    id.ok_or_else(|| "MDM 没返回供应商 id".to_string())
}

/// SCM 调用 MDM 的服务令牌（M2M）。用户请求没带 token 时兜底，
/// 保证工作流内部补推/状态回落不依赖前端透传的 Authorization。
pub(crate) fn service_token() -> Option<String> {
    let secret = std::env::var("JWT_SECRET").ok()?;
    topems_shared_auth::service::issue_service_token(
        &secret,
        "scm-service",
        &["master-data:write", "master-data:read"],
        None,
    )
    .ok()
}

fn truncate(s: &str, n: usize) -> String {
    let cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= n {
        cleaned
    } else {
        cleaned.chars().take(n).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_no_is_blocked() {
        assert!(push_blocker("", "某供应商", false)
            .unwrap()
            .contains("编号"));
        assert!(push_blocker("  ", "某供应商", false).is_some());
    }

    #[test]
    fn already_pushed_is_not_blocked() {
        assert!(push_blocker("", "", true).is_none());
    }

    #[test]
    fn missing_name_is_blocked() {
        assert!(push_blocker("SUP-1", " ", false).unwrap().contains("名称"));
    }

    #[test]
    fn test_archives_are_skipped_in_batch() {
        assert!(auto_batch_skip("测试供应商-04c07a"));
        assert!(auto_batch_skip("Test Supplier 1a768e"));
        assert!(auto_batch_skip("AUTOname471960"));
        assert!(!auto_batch_skip("优质原材料供应商"));
        assert!(!auto_batch_skip("河北恒力精密机械有限公司"));
    }

    #[test]
    fn hint_reads_naturally() {
        assert!(gap_hint(3).contains('3'));
        assert!(gap_hint(0).contains("都已经在 MDM"));
    }

    #[test]
    fn base_url_prefers_env() {
        std::env::set_var("MASTER_DATA_BASE_URL", "http://mdm.local/api/master-data/");
        assert_eq!(mdm_base_url(), "http://mdm.local/api/master-data");
        std::env::remove_var("MASTER_DATA_BASE_URL");
    }

    #[test]
    fn truncate_keeps_short_text() {
        assert_eq!(truncate("ok", 5), "ok");
        assert!(truncate("abcdefgh", 4).ends_with('…'));
    }
}
