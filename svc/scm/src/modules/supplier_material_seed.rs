//! 新供应商挂料（T128）
//!
//! 准入单批下来、供应商档案建好（T61 `supplier_onboarding`），采购还是选不到它：
//! `scm.supplier_products` 一行都没有，物料×供应商对照里这家是空白的，
//! 「可下单」判断（T118/T119）直接把它挡在外面。建档只解决了「这家公司存在」，
//! 没解决「这家公司供什么」。新供应商的物料关系，现在只能靠人去别处手工录。
//!
//! 这里补上建档后的下一步：
//! - `GET  /suppliers/{id}/material-seed` 按同类采购历史给候选物料 + 已挂标记
//! - `POST /suppliers/{id}/material-seed` 批量挂上（已挂的更新价格/交期，不重复插）
//!
//! 口径：候选来自 `scm.purchase_items` 的历史成交（真实在采的料），
//! 已经挂过的排在后面并标 `linked`；一律 `deleted_at IS NULL`。

use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Json, Router,
};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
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

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/suppliers/{id}/material-seed",
        get(seed_board).post(seed_apply),
    )
}

/// 只有活着的供应商能挂料；停用/冻结的挂了也用不上。
#[must_use]
pub fn seed_blocker(status: &str) -> Option<String> {
    match status {
        "active" | "pending" | "approved" => None,
        "inactive" => Some("这家供应商已停用，先解冻/启用再挂料".to_string()),
        "blocked" | "blacklisted" => Some("这家供应商被拉黑了，挂料没有意义".to_string()),
        _ => Some(format!("供应商状态是 {status}，不能挂料")),
    }
}

/// 新供应商一次挂几颗料比较合适：先挂 3 颗跑得动，别一口气全塞。
#[must_use]
pub fn default_seed_quota(total: usize) -> usize {
    total.min(3)
}

#[must_use]
pub fn seed_hint(pending: i64, linked: i64) -> String {
    if pending == 0 && linked == 0 {
        return "没有可参考的采购历史，先手工加一条物料关系".to_string();
    }
    if linked == 0 {
        return format!("这家还没挂过料，按在采的 {pending} 颗料挑几颗挂上就能下单");
    }
    if pending == 0 {
        return format!("已挂 {linked} 颗料，这里没有更多候选了");
    }
    format!("已挂 {linked} 颗料，还有 {pending} 颗在采的料没挂")
}

/// 挂料后的结果文案。
#[must_use]
pub fn apply_hint(inserted: usize, updated: usize, skipped: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if inserted > 0 {
        parts.push(format!("新挂 {inserted} 颗"));
    }
    if updated > 0 {
        parts.push(format!("更新 {updated} 颗"));
    }
    if skipped > 0 {
        parts.push(format!("跳过 {skipped} 颗"));
    }
    if parts.is_empty() {
        return "没有变化".to_string();
    }
    format!("{}，可以去下单了", parts.join("、"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedSupplier {
    pub id: String,
    pub code: String,
    pub name: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedCandidate {
    pub material_code: String,
    pub material_name: String,
    pub unit: Option<String>,
    pub last_price: Option<f64>,
    pub order_count: i64,
    pub linked: bool,
    pub linked_price: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedBoard {
    pub supplier: SeedSupplier,
    pub linked_count: i64,
    pub pending_count: i64,
    pub suggested_quota: usize,
    pub candidates: Vec<SeedCandidate>,
    pub hint: String,
}

/// 供应商定位：uuid 或 supplier_no 都认。
async fn resolve_supplier(
    txn: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    tenant: Uuid,
    key: &str,
) -> Result<Uuid, String> {
    if let Ok(id) = Uuid::parse_str(key) {
        return Ok(id);
    }
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| format!("建立供应商解析作用域失败: {e}"))?;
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
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| format!("查供应商失败: {e}"))?
    .ok_or_else(|| format!("找不到供应商 {key}"))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-item:read"])),
    path = "/suppliers/{id}/material-seed",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn seed_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(key): Path<String>,
) -> ApiResponse<SeedBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-item:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    // 供应商列表页只有 supplier_no，不一定拿得到 uuid：两种都收
    let id = match resolve_supplier(txn, &state.db, tenant, &key).await {
        Ok(id) => id,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };

    let sup = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, COALESCE(supplier_no, code, '') AS supplier_code, name, status
        FROM scm.suppliers
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let sup = match sup {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
        Err(e) => {
            tracing::error!("挂料板查供应商失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查供应商失败", e));
        }
    };
    let status: String = sup.try_get("status").unwrap_or_default();
    if let Some(reason) = seed_blocker(&status) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let reports = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT pi.product_code AS material_code,
               COALESCE(MAX(pi.product_name), MAX(pi.item_name), pi.product_code) AS material_name,
               MAX(NULLIF(pi.unit, '')) AS unit,
               COUNT(*)::bigint AS order_count,
               (ARRAY_AGG(pi.unit_price ORDER BY pi.created_at DESC NULLS LAST))[1] AS last_hist_price,
               sp.unit_price AS linked_price
        FROM scm.purchase_items pi
        LEFT JOIN scm.supplier_products sp
               ON sp.supplier_id = $1 AND sp.tenant_id = $2::uuid
              AND sp.material_code = pi.product_code AND sp.deleted_at IS NULL
        WHERE pi.tenant_id = $2::uuid AND pi.deleted_at IS NULL
          AND pi.product_code IS NOT NULL AND pi.product_code <> ''
        GROUP BY pi.product_code, sp.unit_price
        ORDER BY (sp.unit_price IS NULL) DESC, order_count DESC
        LIMIT 60
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let reports = match reports {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("挂料板候选查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("挂料板候选查询失败", e));
        }
    };

    let mut candidates: Vec<SeedCandidate> = Vec::new();
    let mut linked_count = 0_i64;
    let mut pending_count = 0_i64;
    for r in reports {
        let linked_price = r
            .try_get::<Option<Decimal>, _>("linked_price")
            .ok()
            .flatten()
            .and_then(|d| d.to_f64());
        let linked = linked_price.is_some();
        if linked {
            linked_count += 1;
        } else {
            pending_count += 1;
        }
        candidates.push(SeedCandidate {
            material_code: r.try_get("material_code").unwrap_or_default(),
            material_name: r.try_get("material_name").unwrap_or_default(),
            unit: r.try_get("unit").ok().flatten(),
            last_price: r
                .try_get::<Option<Decimal>, _>("last_hist_price")
                .ok()
                .flatten()
                .and_then(|d| d.to_f64()),
            order_count: r.try_get("order_count").unwrap_or(0),
            linked,
            linked_price,
        });
    }

    let hint = seed_hint(pending_count, linked_count);
    let suggested_quota = default_seed_quota(usize::try_from(pending_count).unwrap_or(0));
    ApiResponse::success(
        SeedBoard {
            supplier: SeedSupplier {
                id: id.to_string(),
                code: sup.try_get("supplier_code").unwrap_or_default(),
                name: sup.try_get("name").unwrap_or_default(),
                status,
            },
            linked_count,
            pending_count,
            suggested_quota,
            candidates,
            hint,
        },
        "挂料板加载完成",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeedItem {
    pub material_code: String,
    pub material_name: Option<String>,
    pub unit: Option<String>,
    pub unit_price: Option<f64>,
    pub lead_time_days: Option<i32>,
    pub quota_percentage: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeedApplyRequest {
    pub items: Vec<SeedItem>,
    pub default_lead_time_days: Option<i32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedApplyReceipt {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
    pub linked_count: i64,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-item:write"])),
    request_body = SeedApplyRequest,
    path = "/suppliers/{id}/material-seed",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn seed_apply(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(key): Path<String>,
    Json(req): Json<SeedApplyRequest>,
) -> ApiResponse<SeedApplyReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-item:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let id = match resolve_supplier(txn, &state.db, tenant, &key).await {
        Ok(id) => id,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };

    if req.items.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("一颗料都没选".to_string()));
    }
    if req.items.len() > 100 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "一次最多挂 100 颗料".to_string(),
        ));
    }

    let sup = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, name, status, COALESCE(lead_time_days, 7)::bigint AS lead_time_days
        FROM scm.suppliers
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let sup = match sup {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
        Err(e) => {
            tracing::error!("挂料查供应商失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查供应商失败", e));
        }
    };
    let status: String = sup.try_get("status").unwrap_or_default();
    if let Some(reason) = seed_blocker(&status) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }
    let supplier_lead: i64 = sup.try_get("lead_time_days").unwrap_or(7);
    let default_lead = req
        .default_lead_time_days
        .unwrap_or(crate::shared::cast::clamp_i32(supplier_lead));

    let operator = Uuid::parse_str(claims.sub.as_str()).unwrap_or(Uuid::nil());
    let now = Utc::now();
    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;

    for item in &req.items {
        let code = item.material_code.trim();
        if code.is_empty() {
            skipped += 1;
            continue;
        }
        // 每颗料一个 savepoint：一颗写不进去不至于把整批带崩
        if let Err(e) = sqlx::query("SAVEPOINT sp_seed_item")
            .execute(&mut **txn)
            .await
        {
            tracing::error!("挂料 savepoint 失败 {}: {}", code, e);
            return ApiResponse::from(TopemsError::internal("挂料失败", e));
        }

        let existing: Option<Uuid> = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "scm",
            r#"
            SELECT id FROM scm.supplier_products
            WHERE supplier_id = $1 AND tenant_id = $2::uuid
              AND material_code = $3 AND deleted_at IS NULL
            LIMIT 1
            "#
        ))
        .bind(id)
        .bind(tenant)
        .bind(code)
        .fetch_optional(&mut **txn)
        .await
        .ok()
        .flatten();

        // 没给名字就从采购历史兜底，别落一行空名
        let name = match item.material_name.clone().filter(|s| !s.trim().is_empty()) {
            Some(n) => n,
            None => sqlx::query_scalar::<_, String>(only_own_schema_query!(
                "scm",
                r#"
                SELECT COALESCE(NULLIF(product_name, ''), NULLIF(item_name, ''), product_code)
                FROM scm.purchase_items
                WHERE tenant_id = $1::uuid AND product_code = $2 AND deleted_at IS NULL
                ORDER BY created_at DESC NULLS LAST
                LIMIT 1
                "#
            ))
            .bind(tenant)
            .bind(code)
            .fetch_optional(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
                None
            })
            .unwrap_or_else(|| code.to_string()),
        };

        if let Some(pid) = existing {
            // 已挂过：更新单价（有的话）和交期，不重复插
            let price = item.unit_price.and_then(Decimal::from_f64_retain);
            let lead = item.lead_time_days.unwrap_or(default_lead);
            let quota = item.quota_percentage.and_then(Decimal::from_f64_retain);
            let r = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.supplier_products SET
                    unit_price = COALESCE($2, unit_price),
                    lead_time_days = COALESCE($3, lead_time_days),
                    quota_percentage = COALESCE($4, quota_percentage),
                    status = 'active',
                    updated_at = $5
                WHERE id = $1
                "#
            ))
            .bind(pid)
            .bind(price)
            .bind(lead)
            .bind(quota)
            .bind(now)
            .execute(&mut **txn)
            .await;
            match r {
                Ok(_) => {
                    updated += 1;
                    if let Err(e) = sqlx::query("RELEASE SAVEPOINT sp_seed_item")
                        .execute(&mut **txn)
                        .await
                    {
                        tracing::error!(error = %e, "释放物料导入保存点失败");
                        return ApiResponse::server_error("释放物料导入保存点失败");
                    }
                }
                Err(e) => {
                    tracing::error!("更新物料关系失败 {}: {}", code, e);
                    skipped += 1;
                    if let Err(e) = sqlx::query("ROLLBACK TO SAVEPOINT sp_seed_item")
                        .execute(&mut **txn)
                        .await
                    {
                        tracing::error!(error = %e, "回滚物料导入保存点失败");
                        return ApiResponse::server_error("回滚物料导入保存点失败");
                    }
                }
            }
        } else {
            let price = item.unit_price.and_then(Decimal::from_f64_retain);
            let lead = item.lead_time_days.unwrap_or(default_lead);
            let quota = item.quota_percentage.and_then(Decimal::from_f64_retain);
            // product_no 是全租户唯一的行编码（跟着 supplier_product.rs 的 SP- 风格），
            // 物料身份放 material_code，别拿物料编码当行编码用
            let product_no = format!("SP-{}", &Uuid::new_v4().to_string().replace('-', "")[..10]);
            let r = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                INSERT INTO scm.supplier_products
                    (tenant_id, product_no, supplier_id, name, category, unit, unit_price,
                     currency, lead_time_days, priority, status, material_code,
                     quota_percentage, created_by, created_at, updated_at)
                VALUES ($1::uuid, $2, $3, $4, 'raw_material', $5, $6,
                        'CNY', $7, 0, 'active', $8,
                        $9, $10, $11, $11)
                "#
            ))
            .bind(tenant)
            .bind(&product_no)
            .bind(id)
            .bind(&name)
            .bind(&item.unit)
            .bind(price)
            .bind(lead)
            .bind(code)
            .bind(quota)
            .bind(operator)
            .bind(now)
            .execute(&mut **txn)
            .await;
            match r {
                Ok(_) => {
                    inserted += 1;
                    if let Err(e) = sqlx::query("RELEASE SAVEPOINT sp_seed_item")
                        .execute(&mut **txn)
                        .await
                    {
                        tracing::error!(error = %e, "释放物料导入保存点失败");
                        return ApiResponse::server_error("释放物料导入保存点失败");
                    }
                }
                Err(e) => {
                    tracing::error!("插入物料关系失败 {}: {}", code, e);
                    skipped += 1;
                    if let Err(e) = sqlx::query("ROLLBACK TO SAVEPOINT sp_seed_item")
                        .execute(&mut **txn)
                        .await
                    {
                        tracing::error!(error = %e, "回滚物料导入保存点失败");
                        return ApiResponse::server_error("回滚物料导入保存点失败");
                    }
                }
            }
        }
    }

    let linked_count = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint FROM scm.supplier_products
        WHERE supplier_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计供应商挂料数失败: {}", e);
            return ApiResponse::server_error("挂料失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("挂料提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("挂料提交失败", e));
        }
    }

    let hint = apply_hint(inserted, updated, skipped);
    ApiResponse::success(
        SeedApplyReceipt {
            inserted,
            updated,
            skipped,
            linked_count,
            hint,
        },
        "挂料完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_is_blocked() {
        assert!(seed_blocker("inactive").unwrap().contains("停用"));
        assert!(seed_blocker("blacklisted").unwrap().contains("拉黑"));
    }

    #[test]
    fn active_passes() {
        assert!(seed_blocker("active").is_none());
    }

    #[test]
    fn quota_is_three_max() {
        assert_eq!(default_seed_quota(0), 0);
        assert_eq!(default_seed_quota(2), 2);
        assert_eq!(default_seed_quota(10), 3);
    }

    #[test]
    fn hints_read_naturally() {
        assert!(seed_hint(0, 0).contains("手工"));
        assert!(seed_hint(5, 0).contains('5'));
        assert!(seed_hint(0, 2).contains('2'));
        assert!(apply_hint(2, 1, 0).contains("新挂 2"));
        assert_eq!(apply_hint(0, 0, 0), "没有变化");
    }
}
