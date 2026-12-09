use axum::{
    extract::{Extension, Path, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use tracing::info;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::bi::chart_service::{ChartQuery, ChartService, ChartType};
use crate::modules::bi::{begin_tenant_txn, tenant_uuid};
use crate::shared::AppState;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateVisualizationRequest {
    pub name: String,
    pub chart_type: String,
    pub data_source: String,
    pub query: String,
    pub title: Option<String>,
    pub x_axis_label: Option<String>,
    pub y_axis_label: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VisualizationResponse {
    pub id: Uuid,
    pub name: String,
    pub chart_type: String,
    pub title: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/visualization",
    tag = "Visualization",
    operation_id = "list_visualizations",
    responses((status = 200, description = "OK")),
)]
pub async fn list_visualizations(State(_state): State<AppState>) -> Json<serde_json::Value> {
    info!("Listing visualizations");
    Json(topems_shared_core::response::error_value(
        501,
        "可视化列表未接入：无持久化的可视化对象存储，此前返回空数组属假成功（Not Implemented）",
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/visualization",
    tag = "Visualization",
    operation_id = "create_visualization",
    request_body(
        content = CreateVisualizationRequest,
        content_type = "application/json",
        description = "创建可视化请求"
    ),
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_visualization(
    State(state): State<AppState>,
    Json(req): Json<CreateVisualizationRequest>,
) -> Json<serde_json::Value> {
    info!("Creating visualization: {}", req.name);

    let chart_service = ChartService::new(state.pool.clone());

    let chart_type = match req.chart_type.as_str() {
        "line" => ChartType::Line,
        "bar" => ChartType::Bar,
        "pie" => ChartType::Pie,
        "scatter" => ChartType::Scatter,
        "area" => ChartType::Area,
        "histogram" => ChartType::Histogram,
        "gauge" => ChartType::Gauge,
        "table" => ChartType::Table,
        _ => ChartType::Line,
    };

    #[allow(deprecated)]
    let chart_query = ChartQuery {
        chart_type,
        data_source: req.data_source,
        query: req.query,
        params: std::collections::HashMap::new(),
        title: req.title,
        x_axis_label: req.x_axis_label,
        y_axis_label: req.y_axis_label,
        columns: vec![],
    };

    match chart_service.generate_chart(chart_query).await {
        Ok(chart) => Json(serde_json::json!({
            "success": true,
            "message": "Create visualization",
            "data": chart
        })),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to create visualization: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/visualization/chart-types",
    tag = "Visualization",
    operation_id = "get_chart_types",
    responses((status = 200, description = "OK")),
)]
pub async fn get_chart_types(State(state): State<AppState>) -> Json<serde_json::Value> {
    info!("Getting chart types");

    let chart_service = ChartService::new(state.pool.clone());
    let chart_types = chart_service.get_available_chart_types().await;

    Json(serde_json::json!({
        "success": true,
        "message": "Get chart types",
        "data": chart_types
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/visualization/line",
    tag = "Visualization",
    operation_id = "generate_line_chart",
    responses((status = 200, description = "OK")),
)]
pub async fn generate_line_chart(
    State(state): State<AppState>,
    Json(req): Json<GenerateChartRequest>,
) -> Json<serde_json::Value> {
    info!("Generating line chart");

    let chart_service = ChartService::new(state.pool.clone());

    match chart_service
        .generate_line_chart(&req.data_source, &req.x_column, &req.y_columns, req.title)
        .await
    {
        Ok(chart) => Json(serde_json::json!({
            "success": true,
            "message": "Generate line chart",
            "data": chart
        })),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to generate line chart: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/visualization/bar",
    tag = "Visualization",
    operation_id = "generate_bar_chart",
    responses((status = 200, description = "OK")),
)]
pub async fn generate_bar_chart(
    State(state): State<AppState>,
    Json(req): Json<GenerateChartRequest>,
) -> Json<serde_json::Value> {
    info!("Generating bar chart");

    let chart_service = ChartService::new(state.pool.clone());

    match chart_service
        .generate_bar_chart(&req.data_source, &req.x_column, &req.y_columns, req.title)
        .await
    {
        Ok(chart) => Json(serde_json::json!({
            "success": true,
            "message": "Generate bar chart",
            "data": chart
        })),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to generate bar chart: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/visualization/pie",
    tag = "Visualization",
    operation_id = "generate_pie_chart",
    responses((status = 200, description = "OK")),
)]
pub async fn generate_pie_chart(
    State(state): State<AppState>,
    Json(req): Json<GeneratePieChartRequest>,
) -> Json<serde_json::Value> {
    info!("Generating pie chart");

    let chart_service = ChartService::new(state.pool.clone());

    match chart_service
        .generate_pie_chart(
            &req.data_source,
            &req.label_column,
            &req.value_column,
            req.title,
        )
        .await
    {
        Ok(chart) => Json(serde_json::json!({
            "success": true,
            "message": "Generate pie chart",
            "data": chart
        })),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to generate pie chart: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/visualization/gauge",
    tag = "Visualization",
    operation_id = "generate_gauge_chart",
    responses((status = 200, description = "OK")),
)]
pub async fn generate_gauge_chart(
    State(state): State<AppState>,
    Json(req): Json<GenerateGaugeChartRequest>,
) -> Json<serde_json::Value> {
    info!("Generating gauge chart");

    let chart_service = ChartService::new(state.pool.clone());

    match chart_service
        .generate_gauge_chart(req.value, req.min, req.max, req.title)
        .await
    {
        Ok(chart) => Json(serde_json::json!({
            "success": true,
            "message": "Generate gauge chart",
            "data": chart
        })),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to generate gauge chart: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/dashboards/{dashboard_id}/links",
    tag = "Visualization",
    operation_id = "get_chart_link_config",
    responses((status = 200, description = "OK")),
)]
pub async fn get_chart_link_config(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(dashboard_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting chart link config for dashboard: {}", dashboard_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let row = match sqlx::query(
        r#"
        SELECT chart_link_config
          FROM bi.analytics_dashboards
         WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(dashboard_id)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to read chart link config: {}", e),
            ));
        }
    };

    let links: serde_json::Value = match row {
        Some(row) => match row.try_get::<serde_json::Value, _>("chart_link_config") {
            Ok(value) => value,
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to decode chart link config: {}", e),
                ));
            }
        },
        None => {
            return Json(topems_shared_core::response::error_value(
                404,
                "看板不存在或已删除",
            ));
        }
    };

    Json(serde_json::json!({
        "success": true,
        "message": "Chart link config",
        "data": { "links": links }
    }))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/api/bi/dashboards/{dashboard_id}/links",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_chart_link_config(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(dashboard_id): Path<Uuid>,
    Json(config): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    info!("Updating chart link config for dashboard: {}", dashboard_id);

    let arr = match config.as_array() {
        Some(arr) => arr,
        None => {
            return Json(topems_shared_core::response::error_value(
                400,
                "联动配置必须是数组（请求体直接传规则数组）",
            ));
        }
    };
    if arr.len() > 50 {
        return Json(topems_shared_core::response::error_value(
            400,
            "联动规则最多 50 条",
        ));
    }

    let mut normalized: Vec<serde_json::Value> = Vec::with_capacity(arr.len());
    let mut seen: Vec<String> = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 条联动规则不是 JSON 对象", idx + 1),
            ));
        };
        let source = obj
            .get("source_widget_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let target = obj
            .get("target_widget_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if source.is_empty() || target.is_empty() {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!(
                    "第 {} 条联动规则缺少 source_widget_id / target_widget_id",
                    idx + 1
                ),
            ));
        }
        if source.len() > 64 || target.len() > 64 {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 条联动规则的组件 id 超过 64 字符", idx + 1),
            ));
        }
        if source == target {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 条联动规则的源组件与目标组件相同", idx + 1),
            ));
        }
        let field = obj
            .get("field")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(f) = field.as_deref() {
            if f.len() > 64 {
                return Json(topems_shared_core::response::error_value(
                    400,
                    &format!("第 {} 条联动规则的字段名超过 64 字符", idx + 1),
                ));
            }
        }
        let dedupe_key = format!("{}|{}|{}", source, target, field.as_deref().unwrap_or(""));
        if seen.contains(&dedupe_key) {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 条联动规则与前面的重复", idx + 1),
            ));
        }
        seen.push(dedupe_key);

        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        normalized.push(serde_json::json!({
            "id": id,
            "source_widget_id": source,
            "target_widget_id": target,
            "field": field,
        }));
    }

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let saved = serde_json::Value::Array(normalized);
    let result = sqlx::query(
        r#"
        UPDATE bi.analytics_dashboards
           SET chart_link_config = $1, updated_at = now()
         WHERE id = $2 AND deleted_at IS NULL
        RETURNING id
        "#,
    )
    .bind(&saved)
    .bind(dashboard_id)
    .fetch_optional(&mut *tx)
    .await;

    let updated = match result {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to update chart link config: {}", e),
            ));
        }
    };
    if updated.is_none() {
        return Json(topems_shared_core::response::error_value(
            404,
            "看板不存在或已删除",
        ));
    }
    if let Err(e) = tx.commit().await {
        return Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to commit chart link config: {}", e),
        ));
    }

    Json(serde_json::json!({
        "success": true,
        "message": "Chart link config saved",
        "data": { "links": saved }
    }))
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/api/bi/annotations/{annotation_id}",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_chart_annotation(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(annotation_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Deleting annotation: {}", annotation_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let deleted = match sqlx::query(
        r#"
        UPDATE bi.analytics_chart_annotations
           SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
        RETURNING id
        "#,
    )
    .bind(annotation_id)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to delete annotation: {}", e),
            ));
        }
    };

    if let Err(e) = tx.commit().await {
        return Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to commit annotation delete: {}", e),
        ));
    }

    match deleted {
        Some(_) => Json(serde_json::json!({
            "success": true,
            "message": "Annotation deleted",
            "data": { "id": annotation_id }
        })),
        None => Json(topems_shared_core::response::error_value(
            404,
            "注释不存在或已删除",
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/api/bi/widgets/{widget_id}/export",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn export_chart(
    State(_state): State<AppState>,
    Path(widget_id): Path<String>,
    Json(req): Json<ExportRequest>,
) -> Json<serde_json::Value> {
    info!(
        "Exporting chart for widget(not implemented): {} format: {}",
        widget_id, req.format
    );
    Json(topems_shared_core::response::error_value(
        501,
        "图表导出未接入：无图片渲染与下载链路，此前返回 /download/placeholder 假 URL（Not Implemented）",
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/widgets/{widget_id}/drilldown",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_drilldown_config(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(widget_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting drilldown config for widget: {}", widget_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let row = match sqlx::query(
        r#"
        SELECT drilldown_config
          FROM bi.analytics_widgets
         WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(widget_id)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to read drilldown config: {}", e),
            ));
        }
    };

    let config: serde_json::Value = match row {
        Some(row) => match row.try_get::<serde_json::Value, _>("drilldown_config") {
            Ok(value) => {
                // 列默认值是 {}，对前端补成完整形状，避免调用方到处判空
                if value.as_object().map_or(true, |obj| obj.is_empty()) {
                    serde_json::json!({ "enabled": false, "path_id": null, "levels": [] })
                } else {
                    value
                }
            }
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to decode drilldown config: {}", e),
                ));
            }
        },
        None => {
            return Json(topems_shared_core::response::error_value(
                404,
                "图表组件不存在或已删除",
            ));
        }
    };

    Json(serde_json::json!({
        "success": true,
        "message": "Drilldown config",
        "data": { "config": config }
    }))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/widgets/{widget_id}/drilldown",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_drilldown_config(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(widget_id): Path<Uuid>,
    Json(config): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    info!("Updating drilldown config for widget: {}", widget_id);

    let Some(obj) = config.as_object() else {
        return Json(topems_shared_core::response::error_value(
            400,
            "下钻配置必须是 JSON 对象",
        ));
    };
    let enabled = match obj.get("enabled") {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(_) => {
            return Json(topems_shared_core::response::error_value(
                400,
                "enabled 必须是布尔值",
            ));
        }
    };
    let path_id: Option<String> = match obj.get("path_id") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if s.trim().is_empty() => None,
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim().to_string();
            if Uuid::parse_str(&trimmed).is_err() {
                return Json(topems_shared_core::response::error_value(
                    400,
                    "path_id 必须是 UUID（或 null）",
                ));
            }
            Some(trimmed)
        }
        Some(_) => {
            return Json(topems_shared_core::response::error_value(
                400,
                "path_id 必须是 UUID 字符串或 null",
            ));
        }
    };
    let empty_levels: Vec<serde_json::Value> = Vec::new();
    let levels = match obj.get("levels") {
        None | Some(serde_json::Value::Null) => &empty_levels,
        Some(serde_json::Value::Array(arr)) => arr,
        Some(_) => {
            return Json(topems_shared_core::response::error_value(
                400,
                "levels 必须是数组",
            ));
        }
    };
    if levels.len() > 8 {
        return Json(topems_shared_core::response::error_value(
            400,
            "下钻层级最多 8 层",
        ));
    }
    if enabled && path_id.is_none() && levels.is_empty() {
        return Json(topems_shared_core::response::error_value(
            400,
            "启用下钻时必须指定 path_id 或至少一层 levels",
        ));
    }
    let mut normalized_levels: Vec<serde_json::Value> = Vec::with_capacity(levels.len());
    for (idx, level) in levels.iter().enumerate() {
        let Some(level_obj) = level.as_object() else {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 层不是 JSON 对象", idx + 1),
            ));
        };
        let name = level_obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || name.chars().count() > 64 {
            return Json(topems_shared_core::response::error_value(
                400,
                &format!("第 {} 层缺少 name 或超过 64 字符", idx + 1),
            ));
        }
        let field = level_obj
            .get("field")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(f) = field.as_deref() {
            if f.chars().count() > 64 {
                return Json(topems_shared_core::response::error_value(
                    400,
                    &format!("第 {} 层的 field 超过 64 字符", idx + 1),
                ));
            }
        }
        normalized_levels.push(serde_json::json!({ "name": name, "field": field }));
    }

    let saved = serde_json::json!({
        "enabled": enabled,
        "path_id": path_id,
        "levels": normalized_levels,
    });

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE bi.analytics_widgets
           SET drilldown_config = $1, updated_at = now()
         WHERE id = $2 AND deleted_at IS NULL
        RETURNING id
        "#,
    )
    .bind(&saved)
    .bind(widget_id)
    .fetch_optional(&mut *tx)
    .await;

    let updated = match result {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to update drilldown config: {}", e),
            ));
        }
    };
    if updated.is_none() {
        return Json(topems_shared_core::response::error_value(
            404,
            "图表组件不存在或已删除",
        ));
    }
    if let Err(e) = tx.commit().await {
        return Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to commit drilldown config: {}", e),
        ));
    }

    Json(serde_json::json!({
        "success": true,
        "message": "Drilldown config saved",
        "data": { "config": saved }
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/widgets/{widget_id}/drilldown/execute",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn execute_drilldown(
    State(_state): State<AppState>,
    Path(widget_id): Path<String>,
    Json(req): Json<DrilldownRequest>,
) -> Json<serde_json::Value> {
    info!(
        "Executing drilldown for widget(not implemented): {} level: {}",
        widget_id, req.level
    );
    Json(topems_shared_core::response::error_value(
        501,
        "下钻执行未接入：无下钻查询链路，此前返回 rows: [] 属假成功（Not Implemented）",
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/widgets/{widget_id}/annotations",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_chart_annotations(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(widget_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting annotations for widget: {}", widget_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let rows = match sqlx::query(
        r#"
        SELECT id, widget_id, annotation_type, position, content, color, created_by, created_at
          FROM bi.analytics_chart_annotations
         WHERE widget_id = $1 AND deleted_at IS NULL
         ORDER BY created_at ASC
        "#,
    )
    .bind(widget_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to list annotations: {}", e),
            ));
        }
    };

    let items: Vec<ChartAnnotationResponse> = match rows
        .iter()
        .map(ChartAnnotationResponse::try_from_row)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(items) => items,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to decode annotations: {}", e),
            ));
        }
    };

    let total = items.len();
    Json(serde_json::json!({
        "success": true,
        "message": "List chart annotations",
        "data": { "items": items, "total": total }
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:viz:write"])),
    path = "/widgets/{widget_id}/annotations",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn create_chart_annotation(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(widget_id): Path<Uuid>,
    Json(req): Json<AnnotationRequest>,
) -> Json<serde_json::Value> {
    info!("Creating annotation for widget: {}", widget_id);

    let annotation_type = req.r#type.trim().to_ascii_lowercase();
    if !matches!(annotation_type.as_str(), "text" | "marker" | "region") {
        return Json(topems_shared_core::response::error_value(
            400,
            "注释类型只支持 text / marker / region",
        ));
    }
    if !req.position.is_object() {
        return Json(topems_shared_core::response::error_value(
            400,
            "position 必须是 JSON 对象（标注位置）",
        ));
    }
    let content = req.content.trim().to_string();
    if content.is_empty() {
        return Json(topems_shared_core::response::error_value(
            400,
            "注释内容不能为空",
        ));
    }
    if content.chars().count() > 2000 {
        return Json(topems_shared_core::response::error_value(
            400,
            "注释内容不能超过 2000 字符",
        ));
    }
    let color = req
        .color
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(c) = color.as_deref() {
        if c.len() > 16 || !c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '#') {
            return Json(topems_shared_core::response::error_value(
                400,
                "颜色只接受 16 字符内的十六进制色值或字母数字名称",
            ));
        }
    }

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to open tenant txn: {}", e),
            ));
        }
    };

    let tenant_id = tenant_uuid(&claims);
    let created_by = claims.sub.clone();
    let row = match sqlx::query(
        r#"
        INSERT INTO bi.analytics_chart_annotations
            (widget_id, tenant_id, annotation_type, position, content, color, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, widget_id, annotation_type, position, content, color, created_by, created_at
        "#,
    )
    .bind(widget_id)
    .bind(tenant_id)
    .bind(&annotation_type)
    .bind(&req.position)
    .bind(&content)
    .bind(color.as_deref())
    .bind(&created_by)
    .fetch_one(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23503") => {
            let _ = tx.rollback().await;
            return Json(topems_shared_core::response::error_value(
                404,
                "图表组件不存在，无法添加注释",
            ));
        }
        Err(e) => {
            let _ = tx.rollback().await;
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to create annotation: {}", e),
            ));
        }
    };

    let created = match ChartAnnotationResponse::try_from_row(&row) {
        Ok(item) => item,
        Err(e) => {
            let _ = tx.rollback().await;
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to decode annotation: {}", e),
            ));
        }
    };

    if let Err(e) = tx.commit().await {
        return Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to commit annotation: {}", e),
        ));
    }

    Json(serde_json::json!({
        "success": true,
        "message": "Annotation created",
        "data": created
    }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:viz:read"])),
    path = "/widgets/{widget_id}/fullscreen",
    tag = "BI",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_fullscreen_chart(
    State(_state): State<AppState>,
    Path(widget_id): Path<String>,
) -> Json<serde_json::Value> {
    info!(
        "Getting fullscreen chart for widget(not implemented): {}",
        widget_id
    );
    Json(topems_shared_core::response::error_value(
        501,
        "图表全屏未接入：无独立渲染页面，此前返回指向 export 的假 URL（Not Implemented）",
    ))
}

#[derive(Debug, Deserialize)]
pub struct DrilldownRequest {
    pub level: i64,
    pub filters: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChartAnnotationResponse {
    pub id: Uuid,
    pub widget_id: Uuid,
    pub annotation_type: String,
    pub position: serde_json::Value,
    pub content: String,
    pub color: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

impl ChartAnnotationResponse {
    fn try_from_row(row: &sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            widget_id: row.try_get("widget_id")?,
            annotation_type: row.try_get("annotation_type")?,
            position: row.try_get("position")?,
            content: row.try_get("content")?,
            color: row.try_get("color")?,
            created_by: row.try_get("created_by")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct AnnotationRequest {
    #[serde(rename = "type")]
    pub r#type: String,
    pub position: serde_json::Value,
    pub content: String,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ExportRequest {
    pub format: String,
}

#[derive(Debug, Deserialize)]
pub struct GenerateChartRequest {
    pub data_source: String,
    pub x_column: String,
    pub y_columns: Vec<String>,
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GeneratePieChartRequest {
    pub data_source: String,
    pub label_column: String,
    pub value_column: String,
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GenerateGaugeChartRequest {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub title: Option<String>,
}
