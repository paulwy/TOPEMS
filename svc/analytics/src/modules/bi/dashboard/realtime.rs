use axum::{
    extract::{Extension, Path},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use sqlx::types::Uuid;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use tracing::{info, warn};

use crate::modules::bi::chart_service::{ChartQuery, ChartService, ChartType};
use crate::modules::bi::widget::WIDGET_CACHE;

use super::models::SetAutoRefreshRequest;

/// 错误分支必须带回真实 HTTP 状态，前端 axios 拦截器只按状态判错。
fn err_body(status: u16, body: serde_json::Value) -> Response {
    (
        axum::http::StatusCode::from_u16(status)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        Json(body),
    )
        .into_response()
}

fn err_json(code: u16, message: &str) -> Response {
    err_body(
        code,
        topems_shared_core::response::error_value(code, message),
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:dashboard:read"])),
    path = "/dashboard/{id}/realtime",
    tag = "Dashboard",
    operation_id = "query_dashboard_realtime_data",

    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn query_dashboard_realtime_data(
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> Response {
    info!("Querying real-time data for dashboard: {}", id);

    let mut txn_guard = txn_cell.lock().await;
    let mut tx = match txn_guard.take() {
        Some(tx) => tx,
        None => return err_json(500, "请求级 RLS 事务不可用"),
    };

    let dashboard = match sqlx::query!(
        r#"SELECT id, name FROM bi.analytics_dashboards WHERE id = $1"#,
        id,
    )
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            return err_json(500, &format!("Failed to get dashboard: {}", e));
        }
    };

    if dashboard.is_none() {
        return err_json(404, "Dashboard not found");
    }

    let dashboard = dashboard.unwrap();

    let widgets = match sqlx::query!(
        r#"
        SELECT id, name, widget_type, config, query_config, cache_ttl_seconds
        FROM bi.analytics_widgets
        WHERE dashboard_id = $1
        "#,
        id,
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return err_json(500, &format!("Failed to get widgets: {}", e));
        }
    };
    let chart_service = ChartService::new();
    let mut widget_data = Vec::new();

    for widget in widgets {
        let chart_type = match widget.widget_type.as_str() {
            "chart-bar" => ChartType::Bar,
            "chart-line" => ChartType::Line,
            "chart-pie" => ChartType::Pie,
            "chart-area" => ChartType::Area,
            "chart-scatter" => ChartType::Scatter,
            "chart-histogram" => ChartType::Histogram,
            "chart-gauge" => ChartType::Gauge,
            "table" => ChartType::Table,
            _ => ChartType::Line,
        };

        let data_source = widget
            .query_config
            .as_ref()
            .and_then(|c| c.get("data_source"))
            .and_then(|v| v.as_str())
            .unwrap_or("analytics_data")
            .to_string();

        let query_text = widget
            .query_config
            .as_ref()
            .and_then(|c| c.get("query"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        #[allow(deprecated)]
        let chart_query = ChartQuery {
            chart_type,
            data_source,
            query: query_text,
            params: std::collections::HashMap::new(),
            title: Some(widget.name.clone()),
            x_axis_label: widget
                .query_config
                .as_ref()
                .and_then(|c| c.get("x_axis"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            y_axis_label: widget
                .query_config
                .as_ref()
                .and_then(|c| c.get("y_axis"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            columns: vec![],
        };

        let payload = match chart_service.generate_chart(&mut *tx, chart_query).await {
            Ok(chart_result) => serde_json::to_value(&chart_result).unwrap_or_default(),
            Err(e) => {
                warn!("Failed to generate chart for widget {}: {}", widget.id, e);
                serde_json::json!({ "error": e.to_string() })
            }
        };

        let ttl = widget.cache_ttl_seconds.unwrap_or(60) as i64;
        WIDGET_CACHE.set(widget.id, payload.clone(), ttl);

        widget_data.push(serde_json::json!({
            "widget_id": widget.id,
            "name": widget.name,
            "widget_type": widget.widget_type,
            "payload": payload,
        }));
    }

    Json(serde_json::json!({
        "success": true,
        "message": "Query dashboard real-time data",
        "data": {
            "dashboard_id": id,
            "dashboard_name": dashboard.name,
            "widgets": widget_data,
            "queried_at": Utc::now().to_rfc3339(),
        }
    }))
    .into_response()
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:dashboard:read"])),
    path = "/dashboard/{id}/refresh",
    tag = "Dashboard",
    operation_id = "refresh_dashboard_data",

    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn refresh_dashboard_data(
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> Response {
    info!("Refreshing dashboard data: {}", id);

    let now = Utc::now();

    let mut txn_guard = txn_cell.lock().await;
    let mut tx = match txn_guard.take() {
        Some(tx) => tx,
        None => return err_json(500, "请求级 RLS 事务不可用"),
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.analytics_dashboards
        SET updated_at = $1
        WHERE id = $2
        RETURNING id, name
        "#,
        now,
        id,
    )
    .fetch_optional(&mut *tx)
    .await;

    match result {
        Ok(Some(row)) => {
            // 组件清单与主更新落在同一请求事务内：原来先 commit 再另开一条事务查组件，
            // 请求事务化后第二次 take 必然为空，故改为读完再提交（查询失败整体回滚）。
            // 查询失败同样不能吞掉：原来 vec![] 后仍回 widgets_refreshed:true，等于谎报刷新。
            let widgets = match sqlx::query!(
                r#"SELECT id FROM bi.analytics_widgets WHERE dashboard_id = $1"#,
                id,
            )
            .fetch_all(&mut *tx)
            .await
            {
                Ok(rows) => rows,
                Err(e) => {
                    warn!("Failed to list widgets for refresh: {}", e);
                    return err_json(500, &format!("Failed to list dashboard widgets: {}", e));
                }
            };
            if let Err(e) = tx.commit().await {
                return err_json(500, &format!("Failed to commit dashboard refresh: {}", e));
            }

            for widget in widgets {
                WIDGET_CACHE.invalidate(&widget.id);
            }

            Json(serde_json::json!({
                "success": true,
                "message": "Refresh dashboard data",
                "data": {
                    "id": row.id,
                    "name": row.name,
                    "last_refreshed": now,
                    "widgets_refreshed": true,
                }
            }))
            .into_response()
        }
        Ok(None) => err_json(404, "Dashboard not found"),
        Err(e) => err_json(500, &format!("Failed to refresh dashboard: {}", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:write"])),
    path = "/dashboard/{id}/auto-refresh",
    tag = "Dashboard",
    operation_id = "set_auto_refresh",

    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn set_auto_refresh(
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetAutoRefreshRequest>,
) -> Response {
    info!("Setting auto-refresh for dashboard: {}", id);

    let now = Utc::now();

    let mut txn_guard = txn_cell.lock().await;
    let mut tx = match txn_guard.take() {
        Some(tx) => tx,
        None => return err_json(500, "请求级 RLS 事务不可用"),
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.analytics_dashboards
        SET auto_refresh_enabled = $1,
            auto_refresh_interval = $2,
            updated_at = $3
        WHERE id = $4
        RETURNING id, auto_refresh_enabled, auto_refresh_interval
        "#,
        req.enabled,
        req.interval_seconds,
        now,
        id,
    )
    .fetch_optional(&mut *tx)
    .await;

    match result {
        Ok(Some(row)) => {
            if let Err(e) = tx.commit().await {
                return err_json(500, &format!("Failed to commit auto-refresh: {}", e));
            }
            Json(serde_json::json!({
                "success": true,
                "message": "Set auto-refresh",
                "data": {
                    "id": row.id,
                    "auto_refresh_enabled": row.auto_refresh_enabled.unwrap_or(false),
                    "auto_refresh_interval": row.auto_refresh_interval,
                }
            }))
            .into_response()
        }
        Ok(None) => err_json(404, "Dashboard not found"),
        Err(e) => err_json(500, &format!("Failed to set auto-refresh: {}", e)),
    }
}
