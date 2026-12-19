use axum::{
    extract::{Extension, Path, Query, State},
    routing::get,
    Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use super::ApiState;
use crate::models::opportunity::Opportunity;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunnelStage {
    pub stage: String,
    pub count: i64,
    pub total_value: Decimal,
    pub avg_value: Decimal,
    pub probability: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunnelMetrics {
    pub total_opportunities: i64,
    pub total_value: Decimal,
    pub avg_value: Decimal,
    pub conversion_rate: f64,
    pub weighted_value: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunnelConversion {
    pub from_stage: String,
    pub to_stage: String,
    pub conversion_count: i64,
    pub conversion_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunnelTrend {
    pub period: String,
    pub stage: String,
    pub count: i64,
    pub value: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FunnelQueryParams {
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub stage: Option<String>,
    pub period_type: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

/// 漏斗端点共用的窗口：`start_date` / `end_date` / `stage`（按 `crm.opportunities.created_at`）。
///
/// 这组参数前端 `salesFunnelApi` 四个方法都会拼进 query，但 handler 此前全部写成
/// `Query(_params)`（`/metrics` 干脆没有 `Query`），后端一个都没用。
#[derive(Debug, Clone, Default)]
struct FunnelWindow {
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    stage: Option<String>,
}

impl FunnelWindow {
    fn parse(p: &FunnelQueryParams) -> Result<Self, String> {
        fn ts(raw: Option<&str>, field: &str) -> Result<Option<DateTime<Utc>>, String> {
            let Some(v) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            if let Ok(dt) = DateTime::parse_from_rfc3339(v) {
                return Ok(Some(dt.with_timezone(&Utc)));
            }
            if let Ok(d) = NaiveDate::parse_from_str(v, "%Y-%m-%d") {
                let naive = d
                    .and_hms_opt(0, 0, 0)
                    .ok_or_else(|| format!("{field} 无法解析为当日零点"))?;
                return Ok(Some(naive.and_utc()));
            }
            Err(format!("{field} 需为 YYYY-MM-DD 或 RFC3339 时间"))
        }
        let start = ts(p.start_date.as_deref(), "start_date")?;
        let end = ts(p.end_date.as_deref(), "end_date")?;
        if let (Some(s), Some(e)) = (start, end) {
            if s >= e {
                return Err("start_date 必须早于 end_date".to_string());
            }
        }
        let stage = p
            .stage
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(Self { start, end, stage })
    }
}

/// `$1` 状态、`$2` 起、`$3` 止，全部「给值才筛」。
macro_rules! funnel_filter {
    () => {
        "($1::text IS NULL OR stage = $1) \
         AND ($2::timestamptz IS NULL OR created_at >= $2) \
         AND ($3::timestamptz IS NULL OR created_at < $3)"
    };
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/sales-funnel", get(get_funnel_data))
        .route("/sales-funnel/metrics", get(get_funnel_metrics))
        .route("/sales-funnel/conversion", get(get_funnel_conversion))
        .route("/sales-funnel/trend", get(get_funnel_trend))
        .route("/sales-funnel/stage/{stage}", get(get_stage_opportunities))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:sales_funnel:read"])),
    path = "/sales-funnel",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sales_funnel"
)]
pub async fn get_funnel_data(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FunnelQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let window = match FunnelWindow::parse(&params) {
        Ok(w) => w,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::CustomerRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let stage_order = [
        "lead",
        "qualified",
        "proposal",
        "negotiation",
        "closed_won",
        "closed_lost",
    ];

    // 一次分组查询代替 6 次单阶段查询；窗口与阶段过滤同时生效，缺阶段补 0。
    let sql = concat!(
        "SELECT stage, COUNT(*) AS count,
                COALESCE(SUM(value), 0) AS total_value,
                COALESCE(AVG(value), 0) AS avg_value,
                COALESCE(AVG(probability), 0)::int AS avg_probability
           FROM crm.opportunities
          WHERE ",
        funnel_filter!(),
        " GROUP BY stage"
    );
    let rows = match sqlx::query(sql)
        .bind(window.stage.clone())
        .bind(window.start)
        .bind(window.end)
        .fetch_all(&mut **txn)
        .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询漏斗阶段失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("销售漏斗查询失败".to_string()));
        }
    };

    let mut stages: Vec<FunnelStage> = Vec::with_capacity(stage_order.len());
    for stage in stage_order.iter() {
        let row = rows.iter().find(|r| {
            r.try_get::<String, _>("stage")
                .map(|v| v == *stage)
                .unwrap_or(false)
        });
        match row {
            Some(row) => stages.push(FunnelStage {
                stage: (*stage).to_string(),
                count: row.try_get("count").unwrap_or(0),
                total_value: row.try_get("total_value").unwrap_or_default(),
                avg_value: row.try_get("avg_value").unwrap_or_default(),
                probability: row.try_get("avg_probability").ok(),
            }),
            None => stages.push(FunnelStage {
                stage: (*stage).to_string(),
                count: 0,
                total_value: Decimal::from(0),
                avg_value: Decimal::from(0),
                probability: Some(0),
            }),
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "stages": stages,
            "stage_order": stage_order
        }),
        "获取销售漏斗数据成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:sales_funnel:read"])),
    path = "/sales-funnel/metrics",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sales_funnel"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_funnel_metrics(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FunnelQueryParams>,
) -> ApiResponse<FunnelMetrics> {
    let window = match FunnelWindow::parse(&params) {
        Ok(w) => w,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::CustomerRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let sql = concat!(
        "SELECT COUNT(*) as total_count,
                COALESCE(SUM(value), 0) as total_value,
                COALESCE(AVG(value), 0) as avg_value,
                COUNT(*) FILTER (WHERE stage = 'closed_won') as won_count,
                COALESCE(SUM(value * probability / 100) FILTER (WHERE stage <> 'closed_lost'), 0) as weighted_value
           FROM crm.opportunities
          WHERE ",
        funnel_filter!()
    );
    let row = match sqlx::query(sql)
        .bind(window.stage.clone())
        .bind(window.start)
        .bind(window.end)
        .fetch_one(&mut **txn)
        .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("获取漏斗指标失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取销售漏斗指标失败".to_string()));
        }
    };

    let total_count: i64 = row.try_get("total_count").unwrap_or(0);
    let total_value: Decimal = row.try_get("total_value").unwrap_or_default();
    let avg_value: Decimal = row.try_get("avg_value").unwrap_or_default();
    let won_count: i64 = row.try_get("won_count").unwrap_or(0);
    let weighted_value: Decimal = row.try_get("weighted_value").unwrap_or_default();

    let conversion_rate = if total_count > 0 {
        (won_count as f64 / total_count as f64) * 100.0
    } else {
        0.0
    };

    ApiResponse::success(
        FunnelMetrics {
            total_opportunities: total_count,
            total_value,
            avg_value,
            conversion_rate,
            weighted_value,
        },
        "获取销售漏斗指标成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:sales_funnel:read"])),
    path = "/sales-funnel/conversion",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sales_funnel"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_funnel_conversion(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FunnelQueryParams>,
) -> ApiResponse<Vec<FunnelConversion>> {
    let window = match FunnelWindow::parse(&params) {
        Ok(w) => w,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::CustomerRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let stage_order = ["lead", "qualified", "proposal", "negotiation", "closed_won"];

    // 一次分组查询拿全阶段计数，再在内存里算相邻阶段转化率（原来 4×2 次往返）。
    let sql = concat!(
        "SELECT stage, COUNT(*) AS count FROM crm.opportunities WHERE ",
        funnel_filter!(),
        " GROUP BY stage"
    );
    let rows = match sqlx::query(sql)
        .bind(window.stage.clone())
        .bind(window.start)
        .bind(window.end)
        .fetch_all(&mut **txn)
        .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("获取漏斗转化率失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取漏斗转化率失败".to_string()));
        }
    };

    let mut conversions: Vec<FunnelConversion> = Vec::with_capacity(stage_order.len() - 1);
    for pair in stage_order.windows(2) {
        let from_stage = pair[0];
        let to_stage = pair[1];
        let from_count = rows
            .iter()
            .find(|r| {
                r.try_get::<String, _>("stage")
                    .map(|v| v == from_stage)
                    .unwrap_or(false)
            })
            .and_then(|r| r.try_get::<i64, _>("count").ok())
            .unwrap_or(0);
        let to_count = rows
            .iter()
            .find(|r| {
                r.try_get::<String, _>("stage")
                    .map(|v| v == to_stage)
                    .unwrap_or(false)
            })
            .and_then(|r| r.try_get::<i64, _>("count").ok())
            .unwrap_or(0);

        let conversion_rate = if from_count > 0 {
            (to_count as f64 / from_count as f64) * 100.0
        } else {
            0.0
        };

        conversions.push(FunnelConversion {
            from_stage: from_stage.to_string(),
            to_stage: to_stage.to_string(),
            conversion_count: to_count,
            conversion_rate,
        });
    }

    ApiResponse::success(conversions, "获取销售漏斗转化率成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:sales_funnel:read"])),
    path = "/sales-funnel/trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sales_funnel"
)]
pub async fn get_funnel_trend(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FunnelQueryParams>,
) -> ApiResponse<Vec<FunnelTrend>> {
    let window = match FunnelWindow::parse(&params) {
        Ok(w) => w,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::CustomerRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    // TO_CHAR 的模板是 Postgres 语法，不是 strftime：此前的 `%Y-%m` / `%Y-W%U` / `%Y-Q%q`
    // 会被当成普通字符原样输出，所有行落进同一个「周期」。
    let period_type = params
        .period_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("month");
    let date_format = match period_type {
        "week" => "IYYY-\"W\"IW",
        "quarter" => "YYYY-\"Q\"Q",
        "year" => "YYYY",
        "month" => "YYYY-MM",
        other => {
            return ApiResponse::bad_request(&format!(
                "period_type 只支持 month/week/quarter/year，收到 {other}"
            ))
        }
    };

    let query_str = format!(
        r#"
        SELECT TO_CHAR(created_at, '{date_format}') as period,
               stage,
               COUNT(*) as count,
               COALESCE(SUM(value), 0) as value
        FROM crm.opportunities
        WHERE {filter}
        GROUP BY period, stage
        ORDER BY period DESC, stage
        LIMIT 50
        "#,
        filter = funnel_filter!()
    );

    let result: Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> =
        sqlx::query(sqlx::AssertSqlSafe(query_str))
            .bind(window.stage.clone())
            .bind(window.start)
            .bind(window.end)
            .fetch_all(&mut **txn)
            .await;

    match result {
        Ok(rows) => {
            let trends: Vec<FunnelTrend> = rows
                .into_iter()
                .map(|row| FunnelTrend {
                    period: row.get("period"),
                    stage: row.get("stage"),
                    count: row.get("count"),
                    value: row.get("value"),
                })
                .collect();

            ApiResponse::success(trends, "获取销售漏斗趋势成功")
        }
        Err(e) => {
            tracing::error!("获取漏斗趋势失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取销售漏斗趋势失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:sales_funnel:read"])),
    path = "/sales-funnel/stage/{stage}",
    params(
        ("stage" = String, Path, description = "stage")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "sales_funnel"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_stage_opportunities(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(stage): Path<String>,
    Query(params): Query<FunnelQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::CustomerRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let window = match FunnelWindow::parse(&params) {
        Ok(w) => w,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let page = params.page.unwrap_or(1).max(1) as i64;
    let page_size = params.page_size.unwrap_or(20).min(100) as i64;
    let offset = (page - 1) * page_size;

    // 路径里的 stage 占 $1，窗口从 $2 起；列表与总数用同一窗口，避免「翻页总数和页内条数不同源」。
    let result = sqlx::query_as::<_, Opportunity>(
        r#"
        SELECT id, tenant_id, opp_no, name, customer_id, customer_name, stage, priority, value, probability, close_date, owner_id, status, notes, created_at, updated_at
        FROM crm.opportunities
        WHERE stage = $1
          AND ($2::timestamptz IS NULL OR created_at >= $2)
          AND ($3::timestamptz IS NULL OR created_at < $3)
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#,
    )
    .bind(&stage)
    .bind(window.start)
    .bind(window.end)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(opportunities) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"SELECT COUNT(*) FROM crm.opportunities
                    WHERE stage = $1
                      AND ($2::timestamptz IS NULL OR created_at >= $2)
                      AND ($3::timestamptz IS NULL OR created_at < $3)"#,
            )
            .bind(&stage)
            .bind(window.start)
            .bind(window.end)
            .fetch_one(&mut **txn)
            .await;

            let total = match count_result {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计阶段商机总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计阶段商机总数失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "items": opportunities,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "stage": stage
                }),
                "获取阶段商机列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取阶段商机失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取阶段商机失败".to_string()))
        }
    }
}

#[cfg(test)]
mod funnel_window_tests {
    use super::*;

    fn params(start: Option<&str>, end: Option<&str>, stage: Option<&str>) -> FunnelQueryParams {
        FunnelQueryParams {
            page: None,
            page_size: None,
            stage: stage.map(str::to_string),
            period_type: None,
            start_date: start.map(str::to_string),
            end_date: end.map(str::to_string),
        }
    }

    fn parse_ok(p: &FunnelQueryParams) -> FunnelWindow {
        match FunnelWindow::parse(p) {
            Ok(w) => w,
            Err(e) => panic!("应解析成功，实际报错: {e}"),
        }
    }

    #[test]
    fn empty_params_mean_no_filter() {
        let w = parse_ok(&params(None, None, None));
        assert!(w.start.is_none() && w.end.is_none() && w.stage.is_none());
    }

    #[test]
    fn date_only_is_midnight_utc() {
        let w = parse_ok(&params(
            Some("2026-01-01"),
            Some("2026-02-01"),
            Some("negotiation"),
        ));
        assert_eq!(
            w.start.map(|t| t.to_rfc3339()).unwrap_or_default(),
            "2026-01-01T00:00:00+00:00"
        );
        assert_eq!(w.stage.as_deref(), Some("negotiation"));
    }

    #[test]
    fn reversed_or_garbage_is_rejected() {
        assert!(
            FunnelWindow::parse(&params(Some("2026-02-01"), Some("2026-01-01"), None)).is_err()
        );
        assert!(FunnelWindow::parse(&params(Some("01/02/2026"), None, None)).is_err());
        let w = parse_ok(&params(None, None, Some("   ")));
        assert!(w.stage.is_none(), "空白 stage 视为未传");
    }
}
