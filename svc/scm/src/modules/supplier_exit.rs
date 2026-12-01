//! 供应商退出交接（T96）。
//!
//! 停用/归档以前就是改个状态，改完在途单还挂在它名下、扣款没结、退货没闭环，
//! 系统里这个人已经"消失了"，账却还在。
//!
//! 这里把退出变成一次体检：
//! - blocker：在途订单、待执行送货预约、未闭环退货、未办结后续处置 —— 不清零不许动；
//! - warning：冻结记录未解除、换供候选还锁着、配额还占着、资质仍在有效期 —— 允许带说明退出；
//! - 体检结果和当时的数量/金额一起快照进 scm.supplier_exits，事后能复盘到底清没清干净。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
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
        .route("/suppliers/{id}/exit-review", get(review))
        .route("/suppliers/{id}/exit", post(execute_exit))
}

// ===================== 纯判定 =====================

/// 检查项的严重级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Blocker,
    Warning,
    Ok,
}

/// 根据命中数量判定一项检查的级别。
#[must_use]
pub fn severity_for(blocker_item: bool, hits: i64) -> Severity {
    if hits <= 0 {
        return Severity::Ok;
    }
    if blocker_item {
        Severity::Blocker
    } else {
        Severity::Warning
    }
}

/// 有任一 blocker 就不能退出。
#[must_use]
pub fn can_exit(blocker_hits: i64) -> bool {
    blocker_hits == 0
}

/// 退出动作对应的供应商状态。归档是终点，停用只是暂停合作。
#[must_use]
pub fn target_status(action: &str) -> &'static str {
    match action.trim().to_ascii_lowercase().as_str() {
        "deactivate" => "inactive",
        _ => "archived",
    }
}

#[must_use]
pub fn normalize_action(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("deactivate") => "deactivate",
        _ => "archive",
    }
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckItem {
    pub key: String,
    pub label: String,
    pub severity: String,
    pub hits: i64,
    pub amount: Option<f64>,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitReview {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub items: Vec<CheckItem>,
    pub blocker_count: i64,
    pub warning_count: i64,
    pub can_exit: bool,
    pub inflight_amount: f64,
    pub recent_exits: Vec<ExitRecord>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitRecord {
    pub id: String,
    pub action: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub blockers: i64,
    pub warnings: i64,
    pub note: Option<String>,
    pub owner: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitRequest {
    pub action: Option<String>,
    pub note: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitResult {
    pub exit_id: String,
    pub supplier_id: String,
    pub to_status: String,
    pub warnings: i64,
}

// ===================== 体检 =====================

struct Hit {
    hits: i64,
    amount: Option<f64>,
    detail: Option<String>,
}

async fn count_hit(txn: &mut sqlx::PgConnection, sql: &'static str, supplier: Uuid) -> Hit {
    // SQL 里已是全限定名，这里直接执行；宏要求字面量，无法透传参数
    let row = sqlx::query(sql)
        .bind(supplier)
        .fetch_optional(&mut *txn)
        .await;
    match row {
        Ok(Some(r)) => Hit {
            hits: r.try_get::<i64, _>("c").unwrap_or(0),
            amount: r.try_get::<Option<f64>, _>("amount").ok().flatten(),
            detail: None,
        },
        _ => Hit {
            hits: 0,
            amount: None,
            detail: None,
        },
    }
}

/// 前端供应商主数据来自 MDM，id 与 scm.suppliers 不是同一套。
/// 这里先按 scm id 找，找不到再按供应商编号兜底，避免选得到却查不到。
async fn resolve_supplier(txn: &mut sqlx::PgConnection, raw: &str) -> Result<Uuid, TopemsError> {
    let key = raw.trim();
    if let Ok(uuid) = Uuid::parse_str(key) {
        let found = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT 1 AS ok FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
        ))
        .bind(uuid)
        .fetch_optional(&mut *txn)
        .await;
        if let Ok(Some(_)) = found {
            return Ok(uuid);
        }
    }
    match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id FROM scm.suppliers WHERE supplier_no = $1 AND deleted_at IS NULL LIMIT 1"
    ))
    .bind(key)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => Ok(r.try_get("id").unwrap_or_else(|_| Uuid::nil())),
        Ok(None) => Err(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => Err(TopemsError::internal("resolve supplier", e)),
    }
}

async fn build_review(
    txn: &mut sqlx::PgConnection,
    supplier: Uuid,
) -> Result<ExitReview, TopemsError> {
    let s = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return Err(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return Err(TopemsError::internal("load supplier failed", e)),
    };

    let open_orders = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(po.total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders po
        WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
          AND po.status IN ('draft', 'pending', 'approved', 'confirmed')
        "#,
        supplier,
    )
    .await;

    let open_appointments = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, NULL::float8 AS amount
        FROM scm.supplier_delivery_appointments a
        WHERE a.supplier_id = $1::uuid AND a.deleted_at IS NULL
          AND a.status IN ('pending', 'approved')
        "#,
        supplier,
    )
    .await;

    let open_returns = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, NULL::float8 AS amount
        FROM scm.incoming_return_orders r
        WHERE r.supplier_id = $1::uuid AND r.deleted_at IS NULL
          AND COALESCE(r.status, '') NOT IN ('completed', 'cancelled', 'closed')
        "#,
        supplier,
    )
    .await;

    let open_followups = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(f.amount), 0)::float8 AS amount
        FROM scm.incoming_return_followups f
        JOIN scm.incoming_return_orders r ON r.id = f.return_order_id
        WHERE r.supplier_id = $1::uuid AND f.deleted_at IS NULL AND r.deleted_at IS NULL
          AND COALESCE(f.status, '') NOT IN ('done', 'waived', 'closed', 'completed')
        "#,
        supplier,
    )
    .await;

    let active_freeze = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, NULL::float8 AS amount
        FROM scm.supplier_freeze_records f
        WHERE f.supplier_id = $1::uuid AND f.deleted_at IS NULL AND f.status = 'frozen'
        "#,
        supplier,
    )
    .await;

    let shortlisted = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, NULL::float8 AS amount
        FROM scm.supplier_switch_shortlists s
        WHERE s.supplier_id = $1::uuid AND s.deleted_at IS NULL AND s.status = 'shortlisted'
        "#,
        supplier,
    )
    .await;

    let quota_rows = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(p.quota_percentage), 0)::float8 AS amount
        FROM scm.supplier_products p
        WHERE p.supplier_id = $1::uuid AND p.deleted_at IS NULL
          AND COALESCE(p.quota_percentage, 0) > 0
        "#,
        supplier,
    )
    .await;

    let certs = count_hit(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, NULL::float8 AS amount
        FROM scm.supplier_certificates c
        WHERE c.supplier_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status IN ('valid', 'expiring', 'expired')
        "#,
        supplier,
    )
    .await;

    let mut items: Vec<CheckItem> = Vec::new();
    let mut push = |key: &str, label: &str, blocker: bool, hit: &Hit, detail: Option<String>| {
        let sev = severity_for(blocker, hit.hits);
        items.push(CheckItem {
            key: key.to_string(),
            label: label.to_string(),
            severity: match sev {
                Severity::Blocker => "blocker",
                Severity::Warning => "warning",
                Severity::Ok => "ok",
            }
            .to_string(),
            hits: hit.hits,
            amount: hit.amount,
            detail,
        });
    };

    push(
        "open_orders",
        "在途采购订单",
        true,
        &open_orders,
        Some("转单或取消后再退出，否则订单会挂在已退出供应商名下".into()),
    );
    push(
        "open_appointments",
        "待执行送货预约",
        true,
        &open_appointments,
        Some("预约还没到货，退出后无法收货".into()),
    );
    push(
        "open_returns",
        "未闭环退货单",
        true,
        &open_returns,
        Some("退货单没收尾，货和钱都还在路上".into()),
    );
    push(
        "open_followups",
        "未办结后续处置",
        true,
        &open_followups,
        Some("扣款未登记或补发未完成，退出后无人跟".into()),
    );
    push(
        "active_freeze",
        "未解除的冻结记录",
        false,
        &active_freeze,
        Some("退出前先在冻结台账里走解冻，否则记录一直停在冻结中".into()),
    );
    push(
        "shortlisted_switch",
        "未执行的换供候选",
        false,
        &shortlisted,
        Some("锁了候选但没执行，退出后这批候选失去意义".into()),
    );
    push(
        "quota_remaining",
        "仍占用的配额",
        false,
        &quota_rows,
        Some("退出后配额应归零或交接给接手方".into()),
    );
    push(
        "valid_certificates",
        "仍在有效期的资质",
        false,
        &certs,
        Some("资质还在有效期，归档后证照失效记录会一并冻结".into()),
    );

    let blocker_count =
        crate::shared::cast::count_i64(items.iter().filter(|i| i.severity == "blocker").count());
    let warning_count =
        crate::shared::cast::count_i64(items.iter().filter(|i| i.severity == "warning").count());

    let exit_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, action, from_status, to_status, blockers, warnings, note, owner,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_exits
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 10
        "#
    ))
    .bind(supplier)
    .fetch_all(&mut *txn)
    .await
    .unwrap_or_default();

    let recent_exits: Vec<ExitRecord> = exit_rows
        .iter()
        .map(|r| ExitRecord {
            id: r.try_get("id").unwrap_or_default(),
            action: r.try_get("action").unwrap_or_default(),
            from_status: r.try_get("from_status").ok(),
            to_status: r.try_get("to_status").ok(),
            blockers: r.try_get("blockers").unwrap_or(0),
            warnings: r.try_get("warnings").unwrap_or(0),
            note: r.try_get("note").ok(),
            owner: r.try_get("owner").ok(),
            created_at: r.try_get("created_at").ok(),
        })
        .collect();

    Ok(ExitReview {
        supplier_id: supplier.to_string(),
        supplier_name: s.try_get("name").ok(),
        supplier_status: s.try_get("status").ok(),
        blocker_count,
        warning_count,
        can_exit: can_exit(blocker_count),
        inflight_amount: open_orders.amount.unwrap_or(0.0),
        items,
        recent_exits,
    })
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/exit-review",
    params(("id" = String, Path, description = "供应商 id")),
    responses(
        (status = 200, description = "供应商退出交接预检"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn review(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<ExitReview> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_exit 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    match build_review(&mut *scope, supplier).await {
        Ok(v) => ApiResponse::success(v, "ok"),
        Err(e) => ApiResponse::from(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/exit",
    params(("id" = String, Path, description = "供应商 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "执行供应商退出交接"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn execute_exit(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<ExitRequest>>,
) -> ApiResponse<ExitResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_exit 作用域失败: {}", e);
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
    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let req = body.map(|b| b.0).unwrap_or(ExitRequest {
        action: None,
        note: None,
        owner: None,
    });

    let rv = match build_review(&mut *scope, supplier).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if !rv.can_exit {
        let names: Vec<String> = rv
            .items
            .iter()
            .filter(|i| i.severity == "blocker")
            .map(|i| format!("{}（{}）", i.label, i.hits))
            .collect();
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "还有 {} 项没清干净，不能退出：{}",
            rv.blocker_count,
            names.join("、")
        )));
    }

    let action = normalize_action(req.action.as_deref());
    let to_status = target_status(action);
    let from_status = rv.supplier_status.clone();
    if from_status.as_deref() == Some(to_status) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "这家已经是 {} 状态，不用重复退出",
            to_status
        )));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.suppliers SET status = $2, updated_at = now() WHERE id = $1::uuid"
    ))
    .bind(supplier)
    .bind(to_status)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("update supplier status", e));
    }

    let exit_id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    let snapshot = serde_json::json!({
        "items": rv.items.iter().map(|i| serde_json::json!({
            "key": i.key, "severity": i.severity, "hits": i.hits, "amount": i.amount
        })).collect::<Vec<_>>(),
        "inflightAmount": rv.inflight_amount,
    });
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_exits
            (id, tenant_id, supplier_id, supplier_name, action, from_status, to_status,
             blockers, warnings, note, owner, snapshot, created_by, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, now(), now())
        "#
    ))
    .bind(exit_id)
    .bind(tenant)
    .bind(supplier)
    .bind(&rv.supplier_name)
    .bind(action)
    .bind(&from_status)
    .bind(to_status)
    .bind(crate::shared::cast::days_i32(rv.blocker_count))
    .bind(crate::shared::cast::days_i32(rv.warning_count))
    .bind(req.note.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(snapshot)
    .bind(created_by)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert exit record", e));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ExitResult {
            exit_id: exit_id.to_string(),
            supplier_id: supplier.to_string(),
            to_status: to_status.to_string(),
            warnings: rv.warning_count,
        },
        "供应商已退出",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_mapping() {
        assert_eq!(severity_for(true, 0), Severity::Ok);
        assert_eq!(severity_for(true, 2), Severity::Blocker);
        assert_eq!(severity_for(false, 2), Severity::Warning);
        assert_eq!(severity_for(false, 0), Severity::Ok);
    }

    #[test]
    fn exit_gate() {
        assert!(can_exit(0));
        assert!(!can_exit(1));
    }

    #[test]
    fn action_mapping() {
        assert_eq!(target_status("archive"), "archived");
        assert_eq!(target_status("deactivate"), "inactive");
        assert_eq!(target_status("weird"), "archived");
        assert_eq!(normalize_action(Some("DEACTIVATE")), "deactivate");
        assert_eq!(normalize_action(None), "archive");
    }
}
