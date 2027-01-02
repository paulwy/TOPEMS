//! 询价落地漏斗（T137）
//!
//! 询价链路（询价 → 邀请 → 报价 → 定标 → 转采购单）每个动作都有人做，但没人看**整条链**：
//! 库里就有明细——RFQ-20261129-006 已经定标，却一张采购订单都没有，前面几轮询价白做；
//! 另一份 active 的询价躺着 2 份已提交报价，谁也没去定标。
//!
//! - `GET  /sourcing/inquiry-funnel?only=stuck|all` 每份询价卡在哪一档、下一步该谁动
//! - `POST /sourcing/inquiry-funnel/create-orders` 把「已定标却没转单」的批量转成采购订单
//!
//! 转单口径与 `inquiry_order` 完全一致：中标报价必须是 submitted、明细由中标报价行复制
//! （数量取询价行、单价与交期取报价行）、一询价一单、单号 `PO-YYYYMMDD-NNN` 顺延。

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use crate::shared::cast::count_i64;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 一次最多转这么多单，防止手滑把历史询价全转成订单。
const CREATE_LIMIT: usize = 20;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/sourcing/inquiry-funnel", get(funnel))
        .route(
            "/sourcing/inquiry-funnel/create-orders",
            post(create_orders),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// 草稿，还没发布
    Draft,
    /// 已发布，一份有效报价都没收到
    AwaitingQuotes,
    /// 有报价了，该定标
    ReadyToAward,
    /// 定标了，但没转采购订单
    AwardedNoOrder,
    /// 已转单
    Ordered,
    /// 关闭/完成但没定标，走不下去
    ClosedNoAward,
    /// 已取消
    Cancelled,
}

#[must_use]
pub fn stage_of(status: &str, submitted: i64, awarded: bool, orders: i64) -> Stage {
    match status {
        "cancelled" => Stage::Cancelled,
        "closed" | "completed" => {
            if orders > 0 {
                Stage::Ordered
            } else if awarded {
                // 定了标才关单，单却没出——最容易漏的一档
                Stage::AwardedNoOrder
            } else {
                Stage::ClosedNoAward
            }
        }
        "draft" => Stage::Draft,
        _ => {
            if orders > 0 {
                Stage::Ordered
            } else if awarded {
                Stage::AwardedNoOrder
            } else if submitted > 0 {
                Stage::ReadyToAward
            } else {
                Stage::AwaitingQuotes
            }
        }
    }
}

/// 这一步是不是「流程停了、要人推一下」。
#[must_use]
pub fn is_stuck(stage: Stage) -> bool {
    matches!(
        stage,
        Stage::Draft | Stage::AwaitingQuotes | Stage::ReadyToAward | Stage::AwardedNoOrder
    )
}

#[must_use]
pub fn stage_hint(
    stage: Stage,
    quotes: i64,
    submitted: i64,
    days_left: Option<i64>,
    lowest: Option<f64>,
    supplier: Option<&str>,
) -> String {
    match stage {
        Stage::Draft => "还是草稿，没发布出去，供应商看不到".to_string(),
        Stage::AwaitingQuotes => match days_left {
            Some(d) if d < 0 => format!("{} 份报价里一份都没提交，截止日已过 {} 天", quotes, -d),
            Some(d) => format!("{quotes} 份报价都还没提交，还有 {d} 天截止"),
            None => format!("{quotes} 份报价都还没提交"),
        },
        Stage::ReadyToAward => {
            let base = format!("{submitted} 份报价已提交，还没定标");
            match (lowest, supplier) {
                (Some(p), Some(s)) => format!("{base}；最低 {p:.2}（{s}）"),
                (Some(p), None) => format!("{base}；最低 {p:.2}"),
                _ => base,
            }
        }
        Stage::AwardedNoOrder => "已经定标，但一张采购订单都没生成，前面白做".to_string(),
        Stage::Ordered => "已转采购订单".to_string(),
        Stage::ClosedNoAward => "已关闭但没定标，这单采购没结论".to_string(),
        Stage::Cancelled => "已取消".to_string(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunnelRow {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub title: String,
    pub status: String,
    pub stage: Stage,
    pub stuck: bool,
    pub deadline: Option<String>,
    pub days_left: Option<i64>,
    pub item_count: i64,
    pub invited: i64,
    pub quotes: i64,
    pub submitted: i64,
    pub lowest_amount: Option<f64>,
    pub lowest_supplier: Option<String>,
    pub awarded_supplier: Option<String>,
    pub orders: i64,
    pub order_no: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunnelBoard {
    pub rows: Vec<FunnelRow>,
    pub total: i64,
    pub stuck: i64,
    pub awaiting_quotes: i64,
    pub ready_to_award: i64,
    pub awarded_no_order: i64,
    pub awarded_amount: f64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct FunnelQuery {
    /// stuck = 只看卡住的；all = 全部
    #[serde(default)]
    pub only: Option<String>,
}

#[must_use]
pub fn board_hint(
    total: i64,
    awaiting: i64,
    ready: i64,
    awarded_no_order: i64,
    amount: f64,
) -> String {
    if total == 0 {
        return "还没有询价单".to_string();
    }
    let mut parts = vec![format!("{total} 份询价单")];
    if awaiting > 0 {
        parts.push(format!("{awaiting} 份在等报价"));
    }
    if ready > 0 {
        parts.push(format!("{ready} 份该定标了"));
    }
    if awarded_no_order > 0 {
        parts.push(format!(
            "{awarded_no_order} 份定了标没转单（{amount:.0} 元）"
        ));
    }
    if awaiting == 0 && ready == 0 && awarded_no_order == 0 {
        parts.push("没有卡住的".to_string());
    }
    parts.join("，")
}

#[derive(Debug, FromRow)]
struct FunnelSourceRow {
    id: Uuid,
    inquiry_no: String,
    title: String,
    status: String,
    deadline: Option<DateTime<Utc>>,
    awarded_quote_id: Option<Uuid>,
    item_count: i64,
    invited: i64,
    quotes: i64,
    submitted: i64,
    lowest_amount: Option<f64>,
    lowest_supplier: Option<String>,
    awarded_supplier: Option<String>,
    orders: i64,
    order_no: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:quote:read"])),
    path = "/sourcing/inquiry-funnel",
    responses(
        (status = 200, description = "询价漏斗（询价→报价→比价→下单）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_inquiry_funnel_funnel",
    tag = "SCM/sourcing"
)]
pub async fn funnel(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<FunnelQuery>,
) -> ApiResponse<FunnelBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:quote:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query_as::<_, FunnelSourceRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id, i.inquiry_no, i.title, i.status, i.deadline, i.awarded_quote_id,
               COALESCE(it.cnt, 0)::bigint AS item_count,
               COALESCE(inv.cnt, 0)::bigint AS invited,
               COALESCE(q.cnt, 0)::bigint AS quotes,
               COALESCE(q.submitted, 0)::bigint AS submitted,
               q.lowest_amount,
               q.lowest_supplier,
               COALESCE(NULLIF(i_award.name, ''), src_award.name) AS awarded_supplier,
               COALESCE(o.cnt, 0)::bigint AS orders,
               o.order_no
        FROM scm.purchase_inquiries i
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt FROM scm.purchase_inquiry_items x
            WHERE x.inquiry_id = i.id AND x.deleted_at IS NULL
        ) it ON TRUE
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt FROM scm.purchase_inquiry_suppliers s
            WHERE s.inquiry_id = i.id AND s.deleted_at IS NULL
        ) inv ON TRUE
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt,
                   COUNT(*) FILTER (WHERE COALESCE(qq.status, '') = 'submitted')::bigint AS submitted,
                   MIN(qq.total_amount)::float8 AS lowest_amount,
                   (SELECT s2.name FROM scm.suppliers s2
                     WHERE s2.id = (
                        SELECT qq2.supplier_id FROM scm.supplier_quotes qq2
                        WHERE qq2.inquiry_id = i.id AND qq2.deleted_at IS NULL
                          AND COALESCE(qq2.status, '') = 'submitted'
                        ORDER BY qq2.total_amount NULLS LAST LIMIT 1
                     ) LIMIT 1) AS lowest_supplier
            FROM scm.supplier_quotes qq
            WHERE qq.inquiry_id = i.id AND qq.deleted_at IS NULL
        ) q ON TRUE
        LEFT JOIN LATERAL (
            SELECT s.name FROM scm.suppliers s
            WHERE s.id = COALESCE(i.awarded_supplier_id, (
                SELECT qq3.supplier_id FROM scm.supplier_quotes qq3
                WHERE qq3.id = i.awarded_quote_id LIMIT 1
            )) LIMIT 1
        ) src_award ON TRUE
        LEFT JOIN LATERAL (
            SELECT s.name FROM scm.suppliers s WHERE s.id = i.awarded_supplier_id LIMIT 1
        ) i_award ON TRUE
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt, MAX(po.po_no) AS order_no
            FROM scm.purchase_orders po
            WHERE po.inquiry_id = i.id AND po.deleted_at IS NULL
        ) o ON TRUE
        WHERE i.deleted_at IS NULL AND i.tenant_id = $1::uuid
        ORDER BY (i.status IN ('draft', 'active')) DESC, i.created_at DESC
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询询价漏斗失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询询价漏斗失败", e));
        }
    };

    let today = Utc::now().date_naive();
    let mut items: Vec<FunnelRow> = Vec::with_capacity(rows.len());
    for r in rows {
        let days_left = r.deadline.map(|d| (d.date_naive() - today).num_days());
        let stage = stage_of(
            &r.status,
            r.submitted,
            r.awarded_quote_id.is_some(),
            r.orders,
        );
        let hint = stage_hint(
            stage,
            r.quotes,
            r.submitted,
            days_left,
            r.lowest_amount,
            r.lowest_supplier.as_deref(),
        );
        items.push(FunnelRow {
            inquiry_id: r.id.to_string(),
            inquiry_no: r.inquiry_no,
            title: r.title,
            status: r.status,
            stage,
            stuck: is_stuck(stage),
            deadline: r.deadline.map(|d| d.format("%Y-%m-%d").to_string()),
            days_left,
            item_count: r.item_count,
            invited: r.invited,
            quotes: r.quotes,
            submitted: r.submitted,
            lowest_amount: r.lowest_amount,
            lowest_supplier: r.lowest_supplier,
            awarded_supplier: r.awarded_supplier,
            orders: r.orders,
            order_no: r.order_no,
            hint,
        });
    }

    let awaiting_quotes = count_i64(
        items
            .iter()
            .filter(|r| r.stage == Stage::AwaitingQuotes)
            .count(),
    );
    let ready_to_award = count_i64(
        items
            .iter()
            .filter(|r| r.stage == Stage::ReadyToAward)
            .count(),
    );
    let awarded_no_order = count_i64(
        items
            .iter()
            .filter(|r| r.stage == Stage::AwardedNoOrder)
            .count(),
    );
    let mut awarded_amount: f64 = items
        .iter()
        .filter(|r| r.stage == Stage::AwardedNoOrder)
        .filter_map(|r| r.lowest_amount)
        .sum();
    // 空集合求和会得到 -0.0，序列化成 "-0" 很难看
    if awarded_amount == 0.0 {
        awarded_amount = 0.0;
    }
    let stuck = count_i64(items.iter().filter(|r| r.stuck).count());
    let total = count_i64(items.len());
    let hint = board_hint(
        total,
        awaiting_quotes,
        ready_to_award,
        awarded_no_order,
        awarded_amount,
    );

    if q.only.as_deref() == Some("stuck") {
        items.retain(|r| r.stuck);
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        FunnelBoard {
            total,
            stuck,
            awaiting_quotes,
            ready_to_award,
            awarded_no_order,
            awarded_amount,
            rows: items,
            hint,
        },
        "询价漏斗",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateOrdersRequest {
    #[serde(default)]
    pub inquiry_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOrderResult {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub ok: bool,
    pub order_id: Option<String>,
    pub order_no: Option<String>,
    pub supplier_name: Option<String>,
    pub item_count: i64,
    pub total_amount: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOrdersSummary {
    pub requested: i64,
    pub created: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<CreateOrderResult>,
    pub hint: String,
}

#[derive(Debug, FromRow)]
struct AwardHeadRow {
    inquiry_no: String,
    status: String,
    deadline: Option<DateTime<Utc>>,
    awarded_quote_id: Option<Uuid>,
    awarded_supplier_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct QuoteLineRow {
    inquiry_item_id: Uuid,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    unit_price: Option<f64>,
    total_price: Option<f64>,
    lead_time_days: Option<i32>,
    remarks: Option<String>,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10000.0).round() / 10000.0
}

async fn next_po_no(scope: &mut ScopedTxn<'_>, tenant: Uuid) -> Result<String, sqlx::Error> {
    let day = Utc::now().format("%Y%m%d").to_string();
    let prefix = format!("PO-{day}-");
    let last = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT po_no FROM scm.purchase_orders WHERE po_no LIKE $1 AND tenant_id = $2::uuid \
         ORDER BY po_no DESC LIMIT 1"
    ))
    .bind(format!("{prefix}%"))
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await?;
    let seq = last
        .as_deref()
        .and_then(|no| no.rsplit('-').next())
        .and_then(|t| t.parse::<i32>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{prefix}{seq:03}"))
}

async fn create_one(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    inquiry_id: Uuid,
    dry_run: bool,
) -> Result<CreateOrderResult, CreateOrderResult> {
    let head = sqlx::query_as::<_, AwardHeadRow>(only_own_schema_query!(
        "scm",
        "SELECT inquiry_no, status, deadline, awarded_quote_id, awarded_supplier_id \
         FROM scm.purchase_inquiries WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(inquiry_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await;

    let head = match head {
        Ok(Some(h)) => h,
        Ok(None) => {
            return Err(skip(inquiry_id, "", "询价单不存在"));
        }
        Err(e) => {
            tracing::error!("查询询价单失败: {}", e);
            return Err(skip(inquiry_id, "", "查询询价单失败"));
        }
    };

    let fail = |msg: &str| CreateOrderResult {
        inquiry_id: inquiry_id.to_string(),
        inquiry_no: head.inquiry_no.clone(),
        ok: false,
        order_id: None,
        order_no: None,
        supplier_name: None,
        item_count: 0,
        total_amount: 0.0,
        reason: msg.to_string(),
    };

    if head.status == "cancelled" {
        return Err(fail("已取消的询价不能转单"));
    }
    let quote_id = match head.awarded_quote_id {
        Some(q) => q,
        None => return Err(fail("还没定标，先选定中标供应商")),
    };
    let supplier_id = match head.awarded_supplier_id {
        Some(s) => s,
        None => {
            let sid = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                "scm",
                "SELECT supplier_id FROM scm.supplier_quotes WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
            ))
            .bind(quote_id)
            .bind(tenant)
            .fetch_optional(&mut *scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
                None
            });
            match sid {
                Some(s) => s,
                None => return Err(fail("中标报价单已不存在，请重新定标")),
            }
        }
    };

    let existing = sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
        "scm",
        "SELECT id, po_no FROM scm.purchase_orders WHERE inquiry_id = $1 AND tenant_id = $2::uuid \
         AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(inquiry_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        None
    });
    if let Some((id, no)) = existing {
        return Err(CreateOrderResult {
            inquiry_id: inquiry_id.to_string(),
            inquiry_no: head.inquiry_no.clone(),
            ok: false,
            order_id: Some(id.to_string()),
            order_no: Some(no),
            supplier_name: None,
            item_count: 0,
            total_amount: 0.0,
            reason: "这张询价已经有采购订单了".to_string(),
        });
    }

    let quote_status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.supplier_quotes WHERE id = $1 AND inquiry_id = $2 \
         AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(quote_id)
    .bind(inquiry_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    });
    match quote_status.as_deref() {
        Some("submitted") => {}
        Some(_) => return Err(fail("中标报价还没提交，不能转单")),
        None => return Err(fail("中标报价单不存在或不属于这张询价")),
    }

    let lines = sqlx::query_as::<_, QuoteLineRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT qi.id AS inquiry_item_id, qi.item_name, qi.specification, qi.unit,
               qi.quantity::float8 AS quantity,
               sqi.unit_price::float8 AS unit_price,
               sqi.total_price::float8 AS total_price,
               sqi.lead_time_days, sqi.remarks
        FROM scm.supplier_quote_items sqi
        JOIN scm.purchase_inquiry_items qi ON qi.id = sqi.inquiry_item_id
        WHERE sqi.quote_id = $1 AND sqi.tenant_id = $2::uuid AND sqi.deleted_at IS NULL
          AND qi.deleted_at IS NULL
        ORDER BY qi.created_at, qi.ctid
        "#
    ))
    .bind(quote_id)
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await;

    let lines = match lines {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询中标报价明细失败: {}", e);
            return Err(fail("查询中标报价明细失败"));
        }
    };
    if lines.is_empty() {
        return Err(fail("中标报价没有明细行，无法转单"));
    }

    let total: f64 = round2(
        lines
            .iter()
            .map(|l| {
                l.total_price
                    .unwrap_or_else(|| round2(l.quantity * l.unit_price.unwrap_or(0.0)))
            })
            .sum(),
    );

    let supplier_name = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid LIMIT 1"
    ))
    .bind(supplier_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    });

    if dry_run {
        return Ok(CreateOrderResult {
            inquiry_id: inquiry_id.to_string(),
            inquiry_no: head.inquiry_no.clone(),
            ok: true,
            order_id: None,
            order_no: None,
            supplier_name,
            item_count: i64::try_from(lines.len()).unwrap_or(0),
            total_amount: total,
            reason: "可转单（试算未落库）".to_string(),
        });
    }

    let now = Utc::now();
    let order_id = Uuid::new_v4();
    let expected_date = head.deadline;
    let remarks = format!("由询价单 {} 定标生成（询价漏斗）", head.inquiry_no);

    let mut inserted: Option<String> = None;
    for attempt in 0..8 {
        let po_no = match next_po_no(scope, tenant).await {
            Ok(no) => {
                if attempt == 0 {
                    no
                } else {
                    let seq = no
                        .rsplit('-')
                        .next()
                        .and_then(|t| t.parse::<i32>().ok())
                        .unwrap_or(0)
                        + i32::try_from(attempt).unwrap_or(0);
                    format!(
                        "{}-{:03}",
                        no.rsplit_once('-').map(|(p, _)| p).unwrap_or("PO"),
                        seq
                    )
                }
            }
            Err(e) => {
                tracing::error!("生成采购单号失败: {}", e);
                return Err(fail("生成采购单号失败"));
            }
        };

        let result = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_orders \
             (id, po_no, supplier_id, order_date, expected_date, total_amount, status, remarks, \
              created_at, updated_at, tenant_id, inquiry_id, quote_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $4, $4, $8, $9, $10)"
        ))
        .bind(order_id)
        .bind(&po_no)
        .bind(supplier_id)
        .bind(now)
        .bind(expected_date)
        .bind(total)
        .bind(&remarks)
        .bind(tenant)
        .bind(inquiry_id)
        .bind(quote_id)
        .execute(&mut *scope)
        .await;

        match result {
            Ok(_) => {
                inserted = Some(po_no);
                break;
            }
            Err(e) => {
                let duplicate = e
                    .as_database_error()
                    .and_then(|d| d.code())
                    .map(|c| c == "23505")
                    .unwrap_or(false);
                if duplicate {
                    continue;
                }
                tracing::error!("生成采购订单失败: {}", e);
                return Err(fail("生成采购订单失败"));
            }
        }
    }

    let po_no = match inserted {
        Some(no) => no,
        None => return Err(fail("生成采购单号失败")),
    };

    for (idx, line) in lines.iter().enumerate() {
        let unit_price = line.unit_price.map(round4);
        let line_total = line
            .total_price
            .map(round2)
            .or_else(|| unit_price.map(|p| round2(line.quantity * p)));
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_order_items \
             (tenant_id, order_id, line_no, item_name, specification, unit, quantity, unit_price, \
              total_price, lead_time_days, inquiry_item_id, remarks) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"
        ))
        .bind(tenant)
        .bind(order_id)
        .bind(i32::try_from(idx + 1).unwrap_or(i32::MAX))
        .bind(&line.item_name)
        .bind(&line.specification)
        .bind(&line.unit)
        .bind(line.quantity)
        .bind(unit_price)
        .bind(line_total)
        .bind(line.lead_time_days)
        .bind(line.inquiry_item_id)
        .bind(&line.remarks)
        .execute(&mut *scope)
        .await
        {
            tracing::error!("写入采购订单明细失败: {}", e);
            return Err(fail("写入采购订单明细失败"));
        }
    }

    Ok(CreateOrderResult {
        inquiry_id: inquiry_id.to_string(),
        inquiry_no: head.inquiry_no.clone(),
        ok: true,
        order_id: Some(order_id.to_string()),
        order_no: Some(po_no),
        supplier_name,
        item_count: i64::try_from(lines.len()).unwrap_or(0),
        total_amount: total,
        reason: "已生成采购订单草稿".to_string(),
    })
}

fn skip(inquiry_id: Uuid, no: &str, why: &str) -> CreateOrderResult {
    CreateOrderResult {
        inquiry_id: inquiry_id.to_string(),
        inquiry_no: no.to_string(),
        ok: false,
        order_id: None,
        order_no: None,
        supplier_name: None,
        item_count: 0,
        total_amount: 0.0,
        reason: why.to_string(),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/sourcing/inquiry-funnel/create-orders",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "按询价结果批量建采购订单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_inquiry_funnel_create_orders",
    tag = "SCM/sourcing"
)]
pub async fn create_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateOrdersRequest>,
) -> ApiResponse<CreateOrdersSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立询价转单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 候选：已定标、没有有效订单的询价
    let candidates = sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
        "scm",
        "SELECT i.id, i.inquiry_no FROM scm.purchase_inquiries i \
         WHERE i.deleted_at IS NULL AND i.tenant_id = $1::uuid \
           AND i.awarded_quote_id IS NOT NULL AND i.status <> 'cancelled' \
           AND NOT EXISTS (SELECT 1 FROM scm.purchase_orders o \
                           WHERE o.inquiry_id = i.id AND o.deleted_at IS NULL) \
         ORDER BY i.created_at DESC LIMIT 200"
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    let candidates = match candidates {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询可转单询价失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询可转单询价失败", e));
        }
    };

    let wanted: Option<Vec<String>> = req
        .inquiry_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect());
    let dry_run = req.dry_run.unwrap_or(false);

    let mut results = Vec::new();
    let mut created = 0_i64;
    let mut skipped = 0_i64;

    for (id, no) in candidates.iter().take(CREATE_LIMIT) {
        let id_text = id.to_string();
        if let Some(list) = &wanted {
            if !list.contains(&id_text) && !list.contains(no) {
                continue;
            }
        }
        match create_one(&mut scope, tenant, *id, dry_run).await {
            Ok(r) => {
                created += 1;
                results.push(r);
            }
            Err(r) => {
                skipped += 1;
                results.push(r);
            }
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let hint = if results.is_empty() {
        "没有「已定标未转单」的询价，全部已落地".to_string()
    } else if dry_run {
        format!("试算：{created} 份可转单，{skipped} 份会被挡下")
    } else if created == 0 {
        format!("没有转成，{skipped} 份被挡下，先看原因")
    } else if skipped > 0 {
        format!("转出 {created} 张采购订单草稿，{skipped} 份被挡下")
    } else {
        format!("转出 {created} 张采购订单草稿")
    };

    ApiResponse::success(
        CreateOrdersSummary {
            requested: count_i64(results.len()),
            created,
            skipped,
            dry_run,
            results,
            hint,
        },
        "询价转单完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_walks_the_chain() {
        assert_eq!(stage_of("draft", 0, false, 0), Stage::Draft);
        assert_eq!(stage_of("active", 0, false, 0), Stage::AwaitingQuotes);
        assert_eq!(stage_of("active", 2, false, 0), Stage::ReadyToAward);
        assert_eq!(stage_of("active", 2, true, 0), Stage::AwardedNoOrder);
        assert_eq!(stage_of("active", 2, true, 1), Stage::Ordered);
        assert_eq!(stage_of("cancelled", 0, false, 0), Stage::Cancelled);
    }

    #[test]
    fn closed_without_award_is_flagged() {
        assert_eq!(stage_of("completed", 1, false, 0), Stage::ClosedNoAward);
        // 定了标再关单、却没转单的，要露在 awardedNoOrder 里，不能算「没结论」
        assert_eq!(stage_of("closed", 1, true, 0), Stage::AwardedNoOrder);
        assert_eq!(stage_of("completed", 2, true, 0), Stage::AwardedNoOrder);
        assert_eq!(stage_of("completed", 1, true, 1), Stage::Ordered);
    }

    #[test]
    fn stuck_only_covers_unfinished_stages() {
        assert!(is_stuck(Stage::Draft));
        assert!(is_stuck(Stage::AwaitingQuotes));
        assert!(is_stuck(Stage::ReadyToAward));
        assert!(is_stuck(Stage::AwardedNoOrder));
        assert!(!is_stuck(Stage::Ordered));
        assert!(!is_stuck(Stage::Cancelled));
    }

    #[test]
    fn awarded_without_order_says_what_is_lost() {
        let h = stage_hint(
            Stage::AwardedNoOrder,
            2,
            2,
            Some(3),
            Some(1200.0),
            Some("甲"),
        );
        assert!(h.contains("白做"));
    }

    #[test]
    fn ready_to_award_shows_lowest_bid() {
        let h = stage_hint(Stage::ReadyToAward, 3, 2, Some(5), Some(980.5), Some("乙"));
        assert!(h.contains("980.50"));
        assert!(h.contains("乙"));
    }

    #[test]
    fn awaiting_quotes_counts_overdue_days() {
        let h = stage_hint(Stage::AwaitingQuotes, 2, 0, Some(-4), None, None);
        assert!(h.contains("已过 4 天"));
    }

    #[test]
    fn board_hint_calls_out_the_wasted_award() {
        let h = board_hint(6, 1, 1, 1, 12_000.0);
        assert!(h.contains("定了标没转单"));
    }
}
