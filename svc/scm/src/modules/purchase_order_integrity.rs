//! 采购订单明细体检、金额对齐与空壳单修复（T71）。
//!
//! 采购申请没录明细就转单，会落出一张只有表头金额的「空壳订单」：明细页空白，
//! 转入库单时没有明细可取，只能按 1 个到货单位兜底，收货数量、对账、成本全部失真。
//! 本库现存 66 张这类订单。
//!
//! 这里做四件事：
//! 1. 把空壳单与「明细合计 ≠ 表头金额」的单子找出来，给出差多少与处理建议；
//! 2. 按明细重算表头金额（明细被改过、表头没跟上时的修复路径）；
//! 3. 给空壳单按表头金额生成一条「待补全」占位明细，让它先具备可执行结构；
//! 4. 把「有没有明细」收敛成纯函数，供转单/转入库守卫复用。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/integrity/overview",
            get(integrity_overview),
        )
        .route("/purchase-orders/{id}/recalc-total", post(recalc_total))
        .route(
            "/purchase-orders/{id}/placeholder-line",
            post(placeholder_line),
        )
        .route(
            "/purchase-orders/integrity/placeholder-lines",
            post(placeholder_lines_batch),
        )
        .route(
            "/purchase-orders/integrity/purge-shell-drafts",
            post(purge_shell_drafts),
        )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityItem {
    pub id: String,
    pub po_no: String,
    pub status: String,
    pub total_amount: Decimal,
    pub line_count: i64,
    pub line_sum: Decimal,
    pub delta: Decimal,
    pub received_inbounds: i64,
    pub has_requisition: bool,
    /// shell / mismatch
    pub issue: String,
    pub advice: String,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IntegritySummary {
    pub total_orders: i64,
    pub shell_orders: i64,
    pub mismatch_orders: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityOverview {
    pub summary: IntegritySummary,
    pub items: Vec<IntegrityItem>,
}

/// 订单明细健康度。
///
/// `shell`：一行明细都没有，下游（转入库、收货、变更）全都无据可依；
/// `mismatch`：有明细但合计与表头金额差超过 1 分，多为历史手工改数造成；
/// `ok`：两者对得上。
pub fn classify_order(total_amount: Decimal, line_count: i64, line_sum: Decimal) -> &'static str {
    if line_count <= 0 {
        return "shell";
    }
    // 站在「分」上比较，避免 100.01 - 100.0 > 0.01 这种舍入误差被当成不一致；
    // 取整策略与原先的 f64::round 对齐（远离零），不用默认的银行家舍入。
    let hundreds = Decimal::from(100);
    let cents_gap = (line_sum * hundreds)
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        - (total_amount * hundreds)
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    if cents_gap.abs() > Decimal::ONE {
        return "mismatch";
    }
    "ok"
}

fn advice_for(issue: &str, status: &str, received: i64) -> String {
    match issue {
        "shell" if received > 0 => {
            "已生成入库单但订单没有明细：先补齐或生成占位明细，再核对入库数量".to_string()
        }
        "shell" => {
            "没有明细行：补明细或按表头生成占位明细后才能转入库单（订单明细里改完金额会自动重算）"
                .to_string()
        }
        "mismatch" if matches!(status, "approved" | "confirmed") => {
            "明细合计与表头金额不一致：按明细重算即可对齐，不影响明细内容".to_string()
        }
        "mismatch" => "明细合计与表头金额不一致：重算前请确认明细是最新的".to_string(),
        _ => String::new(),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/integrity/overview",
    responses(
        (status = 200, description = "空壳单与明细金额不一致体检", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]

pub async fn integrity_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<IntegrityOverview> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单体检作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let total_orders = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_orders \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计采购订单总数失败: {}", e);
            return ApiResponse::server_error("生成完整性报告失败");
        }
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH lines AS (
            SELECT order_id,
                   COUNT(*) AS line_count,
                   COALESCE(SUM(COALESCE(total_price,
                                         quantity * COALESCE(unit_price, 0), 0)), 0)
                       AS line_sum
            FROM (
                SELECT order_id, total_price, quantity, unit_price
                FROM scm.purchase_order_items WHERE deleted_at IS NULL
                UNION ALL
                SELECT order_id, total_price, quantity, unit_price
                FROM scm.purchase_items WHERE deleted_at IS NULL
            ) src
            GROUP BY order_id
        )
        SELECT po.id::text AS id,
               po.po_no,
               po.status,
               COALESCE(po.total_amount, 0) AS total_amount,
               COALESCE(l.line_count, 0) AS line_count,
               COALESCE(l.line_sum, 0) AS line_sum,
               po.requisition_id IS NOT NULL AS has_requisition,
               (SELECT COUNT(*) FROM scm.wms_inbound_order_snapshots s
                WHERE s.purchase_order_id = po.id AND s.tenant_id = po.tenant_id
                  AND s.status = 'received' AND s.deleted_at IS NULL) AS received_inbounds
        FROM scm.purchase_orders po
        LEFT JOIN lines l ON l.order_id = po.id
        WHERE po.tenant_id = $1::uuid AND po.deleted_at IS NULL
          AND (
              COALESCE(l.line_count, 0) = 0
              OR ABS(COALESCE(l.line_sum, 0) - COALESCE(po.total_amount, 0)) > 0.01
          )
        ORDER BY COALESCE(l.line_count, 0) = 0 DESC, po.order_date DESC NULLS LAST
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取订单明细体检失败: {}", e);
            return ApiResponse::server_error("读取订单明细体检失败");
        }
    };

    let mut out = IntegrityOverview {
        summary: IntegritySummary {
            total_orders,
            ..Default::default()
        },
        items: Vec::new(),
    };
    for row in rows {
        let total_amount: Decimal = row.try_get("total_amount").unwrap_or(Decimal::ZERO);
        let line_count: i64 = row.try_get("line_count").unwrap_or(0);
        let line_sum: Decimal = row.try_get("line_sum").unwrap_or(Decimal::ZERO);
        let status: String = row.try_get("status").unwrap_or_default();
        let received: i64 = row.try_get("received_inbounds").unwrap_or(0);
        let issue = classify_order(total_amount, line_count, line_sum);
        match issue {
            "shell" => out.summary.shell_orders += 1,
            "mismatch" => out.summary.mismatch_orders += 1,
            _ => {}
        }
        out.items.push(IntegrityItem {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            advice: advice_for(issue, &status, received),
            issue: issue.to_string(),
            status,
            total_amount,
            line_count,
            line_sum,
            delta: (line_sum - total_amount)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero),
            received_inbounds: received,
            has_requisition: row.try_get("has_requisition").unwrap_or(false),
        });
    }

    ApiResponse::success(out, "订单明细体检")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecalcResult {
    pub order_id: String,
    pub po_no: String,
    pub before_total: Decimal,
    pub after_total: Decimal,
    pub line_count: i64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/{id}/recalc-total",
    params(("id" = uuid::Uuid, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "按明细重算表头金额", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]

pub async fn recalc_total(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<RecalcResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po_no, total_amount AS total_amount \
         FROM scm.purchase_orders \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询订单失败: {}", e);
            return ApiResponse::server_error("查询订单失败");
        }
    };

    let po_no: String = head.try_get("po_no").unwrap_or_default();
    let before_total: Decimal = head.try_get("total_amount").unwrap_or(Decimal::ZERO);

    let line_count = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT (SELECT COUNT(*) FROM scm.purchase_order_items \
                  WHERE order_id = $1 AND deleted_at IS NULL) \
              + (SELECT COUNT(*) FROM scm.purchase_items \
                  WHERE order_id = $1 AND deleted_at IS NULL)"
    ))
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "订单明细行数校验失败，拒绝重算金额");
            return ApiResponse::from(TopemsError::internal(
                "订单明细行数校验失败，拒绝重算金额",
                e,
            ));
        }
    };
    if line_count <= 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "订单没有任何明细行，重算只会把金额清零：请先补明细或生成占位明细".to_string(),
        ));
    }

    let after_total = match sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders po SET \
            total_amount = COALESCE(( \
                SELECT SUM(line_amount) FROM ( \
                    SELECT COALESCE(total_price, quantity * COALESCE(unit_price, 0), 0) AS line_amount \
                    FROM scm.purchase_order_items \
                    WHERE order_id = po.id AND deleted_at IS NULL \
                    UNION ALL \
                    SELECT COALESCE(total_price, quantity * COALESCE(unit_price, 0), 0) \
                    FROM scm.purchase_items \
                    WHERE order_id = po.id AND deleted_at IS NULL \
                ) lines), 0), \
            updated_at = $3 \
         WHERE po.id = $1 AND po.tenant_id = $2::uuid \
         RETURNING po.total_amount"
    ))
    .bind(id)
    .bind(tenant)
    .bind(Utc::now())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重算订单金额失败: {}", e);
            return ApiResponse::server_error("重算订单金额失败");
        }
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        RecalcResult {
            order_id: id.to_string(),
            po_no,
            before_total,
            after_total,
            line_count,
        },
        "订单金额已按明细重算",
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceholderLineResult {
    pub order_id: String,
    pub po_no: String,
    pub line_no: i32,
    pub item_name: String,
    pub quantity: f64,
    pub unit_price: Decimal,
    pub total_amount: Decimal,
}

/// 给空壳订单生成一条占位明细。
///
/// 存量里大量历史/同步来的订单只有表头金额。它们既不能转入库单，明细页也一片空白。
/// 这里按「数量 1 × 单价 = 表头金额」补一行，并明确命名为「待补全」——
/// 先让订单具备可执行结构，物料信息由业务后续改对。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/{id}/placeholder-line",
    params(("id" = uuid::Uuid, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "生成待补全占位明细", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]

pub async fn placeholder_line(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<PlaceholderLineResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po_no, total_amount AS total_amount FROM scm.purchase_orders \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询订单失败: {}", e);
            return ApiResponse::server_error("查询订单失败");
        }
    };

    let po_no: String = head.try_get("po_no").unwrap_or_default();
    let total_amount: Decimal = head.try_get("total_amount").unwrap_or(Decimal::ZERO);

    let existing = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT (SELECT COUNT(*) FROM scm.purchase_order_items \
                  WHERE order_id = $1 AND deleted_at IS NULL) \
              + (SELECT COUNT(*) FROM scm.purchase_items \
                  WHERE order_id = $1 AND deleted_at IS NULL)"
    ))
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "订单明细行数校验失败，拒绝生成占位明细");
            return ApiResponse::from(TopemsError::internal(
                "订单明细行数校验失败，拒绝生成占位明细",
                e,
            ));
        }
    };
    if existing > 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "订单已有明细行，不需要生成占位明细".to_string(),
        ));
    }
    if total_amount <= Decimal::ZERO {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "订单金额为 0，无法按表头生成占位明细：请直接在「订单明细」里录入".to_string(),
        ));
    }

    let item_name = format!("[待补全] {po_no} 表头金额");
    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.purchase_order_items \
         (id, tenant_id, order_id, line_no, item_name, specification, unit, quantity, \
          unit_price, total_price, remarks, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1::uuid, $2, 1, $3, NULL, '批', 1, $4::numeric, $4::numeric, \
                 '由订单表头金额生成的占位明细，请补全物料信息', $5, $5)"
    ))
    .bind(tenant)
    .bind(id)
    .bind(&item_name)
    .bind(total_amount)
    .bind(Utc::now())
    .execute(&mut scope)
    .await;

    if let Err(e) = inserted {
        tracing::error!("生成占位明细失败: {}", e);
        return ApiResponse::server_error("生成占位明细失败");
    }

    let recalculated = match sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders po SET \
            total_amount = COALESCE(( \
                SELECT SUM(COALESCE(total_price, quantity * COALESCE(unit_price, 0), 0)) \
                FROM scm.purchase_order_items \
                WHERE order_id = po.id AND deleted_at IS NULL), po.total_amount), \
            updated_at = $3 \
         WHERE po.id = $1 AND po.tenant_id = $2::uuid \
         RETURNING po.total_amount"
    ))
    .bind(id)
    .bind(tenant)
    .bind(Utc::now())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重算订单总额失败: {}", e);
            return ApiResponse::server_error("重算订单总额失败");
        }
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        PlaceholderLineResult {
            order_id: id.to_string(),
            po_no,
            line_no: 1,
            item_name,
            quantity: 1.0,
            unit_price: total_amount,
            total_amount: recalculated,
        },
        "已按表头生成占位明细",
    )
}

/// 批量按表头金额生成占位明细。
///
/// 只处理「一行明细都没有且表头金额 > 0」的订单；表头金额为 0 的单子生成
/// 0 元占位行没有业务意义，仍然转入库不了，直接跳过并回报原因，由业务补明细。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPlaceholderRequest {
    /// 不传或空数组 = 全部可处理的空壳单
    #[serde(default)]
    pub order_ids: Vec<Uuid>,
    /// 只预览不落库
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPlaceholderSkip {
    pub order_id: String,
    pub po_no: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPlaceholderResult {
    pub processed: i64,
    pub skipped: Vec<BatchPlaceholderSkip>,
    pub dry_run: bool,
}

const BATCH_PLACEHOLDER_LIMIT: usize = 500;

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/integrity/placeholder-lines",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "批量生成待补全占位明细（支持 dryRun）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]

pub async fn placeholder_lines_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<BatchPlaceholderRequest>,
) -> ApiResponse<BatchPlaceholderResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let shells = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po.id, po.po_no, COALESCE(po.total_amount, 0) AS total_amount \
         FROM scm.purchase_orders po \
         WHERE po.deleted_at IS NULL AND po.tenant_id = $1::uuid \
           AND NOT EXISTS (SELECT 1 FROM scm.purchase_order_items i \
                           WHERE i.order_id = po.id AND i.deleted_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM scm.purchase_items i \
                           WHERE i.order_id = po.id AND i.deleted_at IS NULL) \
         ORDER BY po.created_at"
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询空壳订单失败: {}", e);
            return ApiResponse::server_error("查询空壳订单失败");
        }
    };

    let wanted: Option<std::collections::HashSet<Uuid>> = if body.order_ids.is_empty() {
        None
    } else {
        Some(body.order_ids.iter().copied().collect())
    };

    let mut payable: Vec<Uuid> = Vec::new();
    let mut skipped: Vec<BatchPlaceholderSkip> = Vec::new();
    for row in shells {
        let id: Uuid = row.try_get("id").unwrap_or_default();
        if let Some(set) = &wanted {
            if !set.contains(&id) {
                continue;
            }
        }
        let po_no: String = row.try_get("po_no").unwrap_or_default();
        let total: Decimal = row.try_get("total_amount").unwrap_or(Decimal::ZERO);
        if total <= Decimal::ZERO {
            skipped.push(BatchPlaceholderSkip {
                order_id: id.to_string(),
                po_no,
                reason: "表头金额为 0，按表头生成只会得到 0 元占位行，请直接补明细".to_string(),
            });
            continue;
        }
        payable.push(id);
    }

    if payable.len() > BATCH_PLACEHOLDER_LIMIT {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "单次最多处理 {BATCH_PLACEHOLDER_LIMIT} 张订单，请分批执行"
        )));
    }

    if !body.dry_run && !payable.is_empty() {
        let now = Utc::now();
        let inserted = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_order_items \
             (id, tenant_id, order_id, line_no, item_name, specification, unit, quantity, \
              unit_price, total_price, remarks, created_at, updated_at) \
             SELECT gen_random_uuid(), $1::uuid, o.id, 1, \
                    '[待补全] ' || o.po_no || ' 表头金额', NULL, '批', 1, \
                    o.total_amount, o.total_amount, \
                    '由订单表头金额批量生成的占位明细，请补全物料信息', $2, $2 \
             FROM scm.purchase_orders o WHERE o.id = ANY($3::uuid[])"
        ))
        .bind(tenant)
        .bind(now)
        .bind(&payable)
        .execute(&mut scope)
        .await;

        match inserted {
            Ok(r) => tracing::info!("批量生成占位明细 {} 行", r.rows_affected()),
            Err(e) => {
                tracing::error!("批量生成占位明细失败: {}", e);
                return ApiResponse::server_error("批量生成占位明细失败");
            }
        }
    }

    let processed = i64::try_from(payable.len()).unwrap_or(i64::MAX);
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let msg = if body.dry_run {
        "预览完成，未写入数据库"
    } else {
        "已按表头金额批量生成占位明细"
    };
    ApiResponse::success(
        BatchPlaceholderResult {
            processed,
            skipped,
            dry_run: body.dry_run,
        },
        msg,
    )
}

/// 批量清理「空草稿单」：draft、没有任何明细行、表头金额 <= 0。
///
/// 这类单是采购申请没录明细就直接转单留下的残渣：没有可执行明细、没有金额，
/// 转入库单必然被拦，留在列表里只会干扰业务。统一软删（deleted_at），可回溯。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeShellRequest {
    /// 不传或空数组 = 全部符合条件（draft + 无明细 + 金额 <= 0）的订单
    #[serde(default)]
    pub order_ids: Vec<Uuid>,
    /// 只预览不落库
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeShellSkip {
    pub order_id: String,
    pub po_no: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeShellResult {
    pub purged: i64,
    pub skipped: Vec<PurgeShellSkip>,
    pub dry_run: bool,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/integrity/purge-shell-drafts",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "批量软删空草稿单（支持 dryRun）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]

pub async fn purge_shell_drafts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<PurgeShellRequest>,
) -> ApiResponse<PurgeShellResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 一次扫出「无明细」且未删除的订单，状态与金额在下面逐条判定，
    // 这样显式指定 ids 时也能把不符合条件的原因回报清楚。
    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po.id, po.po_no, po.status, COALESCE(po.total_amount, 0) AS total_amount \
         FROM scm.purchase_orders po \
         WHERE po.deleted_at IS NULL AND po.tenant_id = $1::uuid \
           AND NOT EXISTS (SELECT 1 FROM scm.purchase_order_items i \
                           WHERE i.order_id = po.id AND i.deleted_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM scm.purchase_items i \
                           WHERE i.order_id = po.id AND i.deleted_at IS NULL) \
         ORDER BY po.created_at"
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询空壳订单失败: {}", e);
            return ApiResponse::server_error("查询空壳订单失败");
        }
    };

    let wanted: Option<std::collections::HashSet<Uuid>> = if body.order_ids.is_empty() {
        None
    } else {
        Some(body.order_ids.iter().copied().collect())
    };

    let mut purgeable: Vec<Uuid> = Vec::new();
    let mut skipped: Vec<PurgeShellSkip> = Vec::new();
    for row in rows {
        let id: Uuid = row.try_get("id").unwrap_or_default();
        if let Some(set) = &wanted {
            if !set.contains(&id) {
                continue;
            }
        }
        let po_no: String = row.try_get("po_no").unwrap_or_default();
        let status: String = row.try_get("status").unwrap_or_default();
        let total: Decimal = row.try_get("total_amount").unwrap_or(Decimal::ZERO);
        if status != "draft" {
            skipped.push(PurgeShellSkip {
                order_id: id.to_string(),
                po_no,
                reason: format!("状态是 {status}，只有草稿单会自动清理，请走作废或终止流程"),
            });
            continue;
        }
        if total > Decimal::ZERO {
            skipped.push(PurgeShellSkip {
                order_id: id.to_string(),
                po_no,
                reason: "表头金额不为 0，可能是真实订单，请先确认补明细还是作废".to_string(),
            });
            continue;
        }
        purgeable.push(id);
    }

    if purgeable.len() > BATCH_PLACEHOLDER_LIMIT {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "单次最多清理 {BATCH_PLACEHOLDER_LIMIT} 张订单，请分批执行"
        )));
    }

    if !body.dry_run && !purgeable.is_empty() {
        let now = Utc::now();
        let purged = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_orders SET deleted_at = $2, updated_at = $2 \
             WHERE id = ANY($3::uuid[]) AND status = 'draft' AND deleted_at IS NULL"
        ))
        .bind(tenant)
        .bind(now)
        .bind(&purgeable)
        .execute(&mut scope)
        .await;
        match purged {
            Ok(r) => tracing::info!("批量软删空草稿单 {} 张", r.rows_affected()),
            Err(e) => {
                tracing::error!("批量软删空草稿单失败: {}", e);
                return ApiResponse::server_error("批量软删空草稿单失败");
            }
        }
    }

    let purged = i64::try_from(purgeable.len()).unwrap_or(i64::MAX);
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let msg = if body.dry_run {
        "预览完成，未写入数据库"
    } else {
        "已软删空草稿单"
    };
    ApiResponse::success(
        PurgeShellResult {
            purged,
            skipped,
            dry_run: body.dry_run,
        },
        msg,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse::<Decimal>().expect("数值字面量应可解析")
    }

    #[test]
    fn shell_wins_over_mismatch() {
        assert_eq!(classify_order(dec("3200"), 0, dec("0")), "shell");
        assert_eq!(classify_order(dec("0"), 0, dec("0")), "shell");
    }

    #[test]
    fn mismatch_tolerates_one_cent() {
        assert_eq!(classify_order(dec("100"), 2, dec("100.01")), "ok");
        assert_eq!(classify_order(dec("100"), 2, dec("101")), "mismatch");
        assert_eq!(classify_order(dec("100"), 2, dec("99")), "mismatch");
    }

    #[test]
    fn mismatch_boundary_is_inclusive_of_one_cent() {
        assert_eq!(classify_order(dec("100.00"), 2, dec("100.01")), "ok");
        assert_eq!(classify_order(dec("100.00"), 2, dec("100.02")), "mismatch");
    }
}
