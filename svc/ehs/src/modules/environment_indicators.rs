//! 环境指标（EnvironmentIndicator）聚合视图 —— 前端 GET /environment/indicators。
//!
//! 没有独立「指标定义表」时，指标口径落在**真实监测数据**上：
//! 以 `ehs.qa_ehs_env_monitor_records` 的 (monitor_type, monitor_point, pollutant) 为一维指标，
//! 取最近一次监测值作为 current_value，标准值取该次的 standard_value，
//! status 优先用记录自带结论，缺失时按 current > standard 现算 exceeded / normal。
//! 全部字段来自库内真实记录，不做常量填充。

use axum::{extract::State, Extension, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use crate::shared::permission::require_tenant;
use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new().route(
        "/environment/indicators",
        axum::routing::get(list_environment_indicators),
    )
}

#[derive(Debug, Deserialize)]
pub struct IndicatorQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/environment/indicators",
    tag = "ehs",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数"),
        ("status" = Option<String>, Query, description = "normal|warning|exceeded"),
        ("search" = Option<String>, Query, description = "按污染物/点位模糊搜索"),
    ),
    responses((status = 200, description = "OK")),
)]
pub async fn list_environment_indicators(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Query(params): axum::extract::Query<IndicatorQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;
    let search = params
        .search
        .as_deref()
        .map(|s| format!("%{}%", s.trim()))
        .filter(|s| s.len() > 2);

    let mut scope = match state.db.
        // scope-exempt: no-request-txn（同 ehs 口径：无请求事务抽取器）
        scope_read_for_tenant(tenant)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope for env indicators: {}", e);
            return ApiResponse::server_error("获取环境指标失败");
        }
    };

    // DISTINCT ON 取每个指标维度的最新一条监测记录（status/search 在应用层过滤，
    // 因为 status 缺失时需要按 current/standard 现算，SQL 里过滤会漏掉待判定的行）
    let rows = sqlx::query(only_own_schema_query!(
        "ehs",
        r#"WITH latest AS (
             SELECT DISTINCT ON (monitor_type, COALESCE(monitor_point,''), COALESCE(pollutant,''))
                    id, record_no, monitor_type, monitor_point, pollutant,
                    concentration::float8 AS concentration,
                    unit, standard_value::float8 AS standard_value,
                    status, result, monitor_date, created_at, updated_at
             FROM ehs.qa_ehs_env_monitor_records
             WHERE tenant_id = $1 AND deleted_at IS NULL
             ORDER BY monitor_type, COALESCE(monitor_point,''), COALESCE(pollutant,''),
                      monitor_date DESC NULLS LAST, created_at DESC
           )
           SELECT id::text AS id, record_no, monitor_type, monitor_point, pollutant,
                  concentration, unit, standard_value, status, result, monitor_date, updated_at
           FROM latest
           WHERE ($2::text IS NULL OR COALESCE(pollutant,'') ILIKE $2
                  OR COALESCE(monitor_point,'') ILIKE $2)"#
    ))
    .bind(tenant)
    .bind(search.clone())
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to query env indicators: {}", e);
            let _ = scope.commit().await;
            return ApiResponse::server_error("获取环境指标失败");
        }
    };

    // 逐行安全解码（monitor_date 是 DATE，不能按 TIMESTAMPTZ 取；任何列类型不符都不能 panic）
    let mut items: Vec<serde_json::Value> = Vec::with_capacity(rows.len());
    for r in rows.iter() {
        let id: Option<String> = r.try_get("id").ok();
        let record_no: Option<String> = r.try_get("record_no").ok();
        let monitor_type: Option<String> = r.try_get("monitor_type").ok();
        let monitor_point: Option<String> = r.try_get("monitor_point").ok();
        let pollutant: Option<String> = r.try_get("pollutant").ok();
        let unit: Option<String> = r.try_get("unit").ok();
        let concentration: Option<f64> = r.try_get("concentration").ok();
        let standard: Option<f64> = r.try_get("standard_value").ok();
        let raw_status: Option<String> = r.try_get("status").ok();
        let raw_result: Option<String> = r.try_get("result").ok();
        let monitor_date: Option<chrono::NaiveDate> = r.try_get("monitor_date").ok();
        let updated_at: Option<DateTime<Utc>> = r.try_get("updated_at").ok();

        // 结论优先取记录自带的检测结论（result：超标/达标/预警），其次看列状态，
        // 都没有才按 现测值 > 标准值 现算 —— 三者都来自库内真实数据。
        let status = {
            let conclusion = raw_result.as_deref().map(str::trim).unwrap_or("");
            if conclusion.contains("超标") || conclusion.eq_ignore_ascii_case("exceeded") {
                "exceeded".to_string()
            } else if conclusion.contains("预警") || conclusion.eq_ignore_ascii_case("warning") {
                "warning".to_string()
            } else if conclusion.contains("达标")
                || conclusion.contains("合格")
                || conclusion.eq_ignore_ascii_case("normal")
            {
                "normal".to_string()
            } else {
                match raw_status.as_deref().map(str::trim) {
                    Some("exceeded") => "exceeded".to_string(),
                    Some("warning") => "warning".to_string(),
                    Some("normal") => "normal".to_string(),
                    _ => match (concentration, standard) {
                        (Some(c), Some(s)) if s > 0.0 && c > s => "exceeded".to_string(),
                        _ => "normal".to_string(),
                    },
                }
            }
        };
        let last_monitor_at = monitor_date.map(|d| d.to_string());

        items.push(serde_json::json!({
            "id": id,
            "indicator_no": record_no,
            "name": pollutant.clone().or_else(|| monitor_type.clone()),
            "category": monitor_type,
            "unit": unit,
            "standard_value": standard,
            "current_value": concentration,
            "status": status,
            "description": serde_json::Value::Null,
            "monitor_location": monitor_point,
            "last_monitor_at": last_monitor_at,
            "created_at": updated_at.map(|t| t.to_rfc3339()),
            "updated_at": updated_at.map(|t| t.to_rfc3339()),
        }));
    }

    if let Some(want) = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        items.retain(|i| i.get("status").and_then(|s| s.as_str()) == Some(want));
    }
    // 超标优先，其次按最近监测时间倒序
    items.sort_by(|a, b| {
        let rank = |v: &serde_json::Value| match v.get("status").and_then(|s| s.as_str()) {
            Some("exceeded") => 0,
            Some("warning") => 1,
            _ => 2,
        };
        rank(a).cmp(&rank(b)).then_with(|| {
            let key = |v: &serde_json::Value| {
                v.get("last_monitor_at")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            key(b).cmp(&key(a))
        })
    });

    let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let skip = usize::try_from(offset).unwrap_or(0);
    let take = usize::try_from(page_size).unwrap_or(0);
    let page_items: Vec<serde_json::Value> = items.into_iter().skip(skip).take(take).collect();

    let _ = scope.commit().await;
    ApiResponse::success(
        serde_json::json!({
            "items": page_items,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取环境指标成功",
    )
}
