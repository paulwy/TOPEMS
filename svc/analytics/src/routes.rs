//! analytics 业务路由组装（从 main.rs 提取，独立部署与模块化单体共用）
//!
//! - `create_protected_routes`：BI + Report 全部受保护业务路由（需 /api/bi 前缀 + 鉴权）
//! - 独立部署 main.rs 与模块化单体（svc/server）均调用本函数，避免路由清单重复维护

use axum::{
    extract::{Extension, Path, State},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Router,
};

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::{require_module_access, require_permission};
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

use crate::modules;
use crate::shared::AppState;

/// 组装 BI + Report 受保护业务路由（对应独立部署 main.rs 的 protected_routes）。
/// 已包含 `require_module_access("bi")` 权限层 + AppState。
/// 组装 BI + Report 受保护业务路由（对应独立部署 main.rs 的 protected_routes）。
///
/// 细粒度权限：每个业务子域拆成「读」「写」两组路由，各自叠加
/// `bi:<sub>:read` / `bi:<sub>:write`；外层仅保留 `require_module_access("bi")`
/// 模块门（不再使用模块伞码 `bi:admin`，避免租户域角色被整域 403）。
pub fn create_protected_routes(app_state: AppState) -> Router {
    /// 给一个子域路由组叠加细粒度权限码并注入状态。
    fn guarded(state: &AppState, code: &'static str, router: Router<AppState>) -> Router {
        router
            .layer(axum::middleware::from_fn(require_permission(code)))
            .with_state(state.clone())
    }

    // ===== Dashboard =====
    let dashboard_read = guarded(
        &app_state,
        "bi:dashboard:read",
        Router::new()
            .route("/dashboard", get(modules::bi::dashboard::list_dashboards))
            .route(
                "/dashboard/public",
                get(modules::bi::dashboard::get_public_dashboards),
            )
            .route(
                "/dashboard/template",
                get(modules::bi::dashboard::list_dashboard_templates),
            )
            .route(
                "/dashboard/template/{id}",
                get(modules::bi::dashboard::get_dashboard_template),
            )
            .route(
                "/dashboard/{id}",
                get(modules::bi::dashboard::get_dashboard),
            )
            .route(
                "/dashboard/{id}/shares",
                get(modules::bi::dashboard::list_share_links),
            )
            .route(
                "/dashboard/share/{share_id}",
                get(modules::bi::dashboard::get_shared_dashboard),
            )
            .route(
                "/dashboard/{id}/export",
                get(modules::bi::dashboard::export_dashboard),
            )
            .route(
                "/dashboard/{id}/realtime",
                get(modules::bi::dashboard::query_dashboard_realtime_data),
            )
            .route(
                "/dashboard/{id}/export/pdf",
                get(modules::bi::dashboard::export_dashboard_pdf),
            )
            .route(
                "/dashboard/{id}/export/excel",
                get(modules::bi::dashboard::export_dashboard_excel),
            )
            .route(
                "/dashboard/user/{owner_id}",
                get(modules::bi::dashboard::get_user_dashboards),
            ),
    );

    let dashboard_write = guarded(
        &app_state,
        "bi:dashboard:write",
        Router::new()
            .route("/dashboard", post(modules::bi::dashboard::create_dashboard))
            .route(
                "/dashboard/template",
                post(modules::bi::dashboard::create_dashboard_template),
            )
            .route(
                "/dashboard/template/{id}",
                put(modules::bi::dashboard::update_dashboard_template)
                    .delete(modules::bi::dashboard::delete_dashboard_template),
            )
            .route(
                "/dashboard/template/{template_id}/create",
                post(modules::bi::dashboard::create_dashboard_from_template),
            )
            .route(
                "/dashboard/{id}",
                put(modules::bi::dashboard::update_dashboard)
                    .delete(modules::bi::dashboard::delete_dashboard),
            )
            .route(
                "/dashboard/{id}/clone",
                post(modules::bi::dashboard::clone_dashboard),
            )
            .route(
                "/dashboard/{id}/share",
                post(modules::bi::dashboard::create_share_link),
            )
            .route(
                "/dashboard/share/{share_id}",
                delete(modules::bi::dashboard::delete_share_link),
            )
            .route(
                "/dashboard/import",
                post(modules::bi::dashboard::import_dashboard),
            )
            .route(
                "/dashboard/{id}/refresh",
                post(modules::bi::dashboard::refresh_dashboard_data),
            )
            .route(
                "/dashboard/{id}/auto-refresh",
                post(modules::bi::dashboard::set_auto_refresh),
            ),
    );

    // ===== Widget =====
    let widget_read = guarded(
        &app_state,
        "bi:widget:read",
        Router::new()
            .route("/widget", get(modules::bi::widget::list_widgets))
            .route("/widget/{id}", get(modules::bi::widget::get_widget))
            .route(
                "/widget/{id}/data",
                get(modules::bi::widget::get_widget_data),
            )
            .route(
                "/widget/{id}/data/realtime",
                get(modules::bi::widget::get_widget_data_realtime),
            )
            .route(
                "/widget/dashboard/{dashboard_id}",
                get(modules::bi::widget::get_widgets_by_dashboard),
            ),
    );

    let widget_write = guarded(
        &app_state,
        "bi:widget:write",
        Router::new()
            .route("/widget", post(modules::bi::widget::create_widget))
            .route(
                "/widget/{id}",
                put(modules::bi::widget::update_widget).delete(modules::bi::widget::delete_widget),
            )
            .route(
                "/widget/{id}/cache/invalidate",
                post(modules::bi::widget::invalidate_widget_cache),
            )
            .route(
                "/widget/cache/invalidate-all",
                post(modules::bi::widget::invalidate_all_widget_cache),
            ),
    );

    // ===== Data Source =====
    let datasource_read = guarded(
        &app_state,
        "bi:data_source:read",
        Router::new()
            .route(
                "/data-sources",
                get(modules::bi::datasource::list_datasources),
            )
            .route(
                "/data-sources/{id}",
                get(modules::bi::datasource::get_datasource),
            ),
    );

    let datasource_write = guarded(
        &app_state,
        "bi:data_source:write",
        Router::new()
            .route(
                "/data-sources",
                post(modules::bi::datasource::create_datasource),
            )
            .route(
                "/data-sources/{id}",
                put(modules::bi::datasource::update_datasource)
                    .delete(modules::bi::datasource::delete_datasource),
            )
            .route(
                "/data-sources/{id}/test",
                post(modules::bi::datasource::test_datasource),
            )
            .route(
                "/data-sources/{id}/refresh",
                post(modules::bi::datasource::refresh_datasource),
            ),
    );

    // ===== Dataset =====
    let dataset_read = guarded(
        &app_state,
        "bi:dataset:read",
        modules::bi::dataset::create_read_routes(),
    );
    let dataset_write = guarded(
        &app_state,
        "bi:dataset:write",
        modules::bi::dataset::create_write_routes(),
    );

    // ===== Sync Records =====
    let sync_read = guarded(
        &app_state,
        "bi:sync_record:read",
        Router::new()
            .route(
                "/sync-records",
                get(modules::bi::sync_records::list_sync_records),
            )
            .route(
                "/sync-records/{id}",
                get(modules::bi::sync_records::get_sync_record),
            ),
    );

    let sync_write = guarded(
        &app_state,
        "bi:sync_record:write",
        Router::new()
            .route(
                "/sync-records",
                post(modules::bi::sync_records::create_sync_record),
            )
            .route(
                "/sync-records/{id}",
                put(modules::bi::sync_records::update_sync_record)
                    .delete(modules::bi::sync_records::delete_sync_record),
            )
            .route(
                "/sync-records/{id}/retry",
                post(modules::bi::sync_records::retry_sync),
            ),
    );

    // ===== Visualization =====
    let visualization_read = guarded(
        &app_state,
        "bi:visualization:read",
        Router::new()
            .route(
                "/visualization",
                get(modules::bi::visualization::list_visualizations),
            )
            .route(
                "/visualization/chart-types",
                get(modules::bi::visualization::get_chart_types),
            )
            .route(
                "/visualization/line",
                post(modules::bi::visualization::generate_line_chart),
            )
            .route(
                "/visualization/bar",
                post(modules::bi::visualization::generate_bar_chart),
            )
            .route(
                "/visualization/pie",
                post(modules::bi::visualization::generate_pie_chart),
            )
            .route(
                "/visualization/gauge",
                post(modules::bi::visualization::generate_gauge_chart),
            )
            .route(
                "/dashboards/{dashboard_id}/links",
                get(modules::bi::visualization::get_chart_link_config),
            )
            .route(
                "/widgets/{widget_id}/drilldown",
                get(modules::bi::visualization::get_drilldown_config),
            )
            .route(
                "/widgets/{widget_id}/drilldown/execute",
                post(modules::bi::visualization::execute_drilldown),
            )
            .route(
                "/widgets/{widget_id}/annotations",
                get(modules::bi::visualization::get_chart_annotations),
            )
            .route(
                "/widgets/{widget_id}/fullscreen",
                get(modules::bi::visualization::get_fullscreen_chart),
            ),
    );

    let visualization_write = guarded(
        &app_state,
        "bi:visualization:write",
        Router::new()
            .route(
                "/visualization",
                post(modules::bi::visualization::create_visualization),
            )
            .route(
                "/dashboards/{dashboard_id}/links",
                put(modules::bi::visualization::update_chart_link_config),
            )
            .route(
                "/annotations/{annotation_id}",
                delete(modules::bi::visualization::delete_chart_annotation),
            )
            .route(
                "/widgets/{widget_id}/export",
                post(modules::bi::visualization::export_chart),
            )
            .route(
                "/widgets/{widget_id}/drilldown",
                put(modules::bi::visualization::update_drilldown_config),
            )
            .route(
                "/widgets/{widget_id}/annotations",
                post(modules::bi::visualization::create_chart_annotation),
            ),
    );

    // ===== Comparison Analysis =====
    let comparison_read = guarded(
        &app_state,
        "bi:comparison:read",
        Router::new()
            .route(
                "/comparison-analysis",
                get(modules::bi::comparison_analysis::list_comparisons),
            )
            .route(
                "/comparison-analysis/{id}",
                get(modules::bi::comparison_analysis::get_comparison),
            )
            .route(
                "/comparison-analysis/{id}/result",
                get(modules::bi::comparison_analysis::get_comparison_result),
            ),
    );

    let comparison_write = guarded(
        &app_state,
        "bi:comparison:write",
        Router::new()
            .route(
                "/comparison-analysis",
                post(modules::bi::comparison_analysis::create_comparison),
            )
            .route(
                "/comparison-analysis/{id}",
                put(modules::bi::comparison_analysis::update_comparison)
                    .delete(modules::bi::comparison_analysis::delete_comparison),
            )
            .route(
                "/comparison-analysis/{id}/run",
                post(modules::bi::comparison_analysis::run_comparison),
            ),
    );

    // ===== Self-Service Report（单数路径） =====
    let self_report_read = guarded(
        &app_state,
        "bi:report:read",
        Router::new()
            .route(
                "/report",
                get(modules::bi::self_service_report::list_reports),
            )
            .route(
                "/report/{id}",
                get(modules::bi::self_service_report::get_report),
            )
            .route(
                "/report/{id}/query",
                post(modules::bi::self_service_report::query_report_data),
            )
            .route(
                "/report/{id}/export",
                get(modules::bi::self_service_report::export_report),
            ),
    );

    let self_report_write = guarded(
        &app_state,
        "bi:report:write",
        Router::new()
            .route(
                "/report",
                post(modules::bi::self_service_report::create_report),
            )
            .route(
                "/report/{id}",
                put(modules::bi::self_service_report::update_report)
                    .delete(modules::bi::self_service_report::delete_report),
            ),
    );

    // ===== Data Drilldown =====
    let drilldown_read = guarded(
        &app_state,
        "bi:drilldown:read",
        Router::new()
            .route(
                "/drilldown/path",
                get(modules::bi::data_drilldown::list_drilldown_paths),
            )
            .route(
                "/drilldown/path/{id}",
                get(modules::bi::data_drilldown::get_drilldown_path),
            )
            .route(
                "/drilldown/drill-down",
                post(modules::bi::data_drilldown::drill_down),
            )
            .route(
                "/drilldown/roll-up",
                post(modules::bi::data_drilldown::roll_up),
            )
            .route(
                "/drilldown/history",
                post(modules::bi::data_drilldown::get_drilldown_history),
            ),
    );

    let drilldown_write = guarded(
        &app_state,
        "bi:drilldown:write",
        Router::new()
            .route(
                "/drilldown/path",
                post(modules::bi::data_drilldown::create_drilldown_path),
            )
            .route(
                "/drilldown/path/{id}",
                put(modules::bi::data_drilldown::update_drilldown_path)
                    .delete(modules::bi::data_drilldown::delete_drilldown_path),
            ),
    );

    // ===== Multidimensional Analysis（全部为只读计算） =====
    let multidim_read = guarded(
        &app_state,
        "bi:multidim:read",
        Router::new()
            .route(
                "/multidim/cube",
                post(modules::bi::multidimensional_analysis::query_cube),
            )
            .route(
                "/multidim/slice",
                post(modules::bi::multidimensional_analysis::slice_cube),
            )
            .route(
                "/multidim/dice",
                post(modules::bi::multidimensional_analysis::dice_cube),
            )
            .route(
                "/multidim/pivot",
                post(modules::bi::multidimensional_analysis::pivot_table),
            )
            .route(
                "/multidim/rank",
                post(modules::bi::multidimensional_analysis::rank_data),
            ),
    );

    // ===== Predictive Analysis（全部为只读计算） =====
    let prediction_read = guarded(
        &app_state,
        "bi:prediction:read",
        Router::new()
            .route(
                "/prediction/moving-average",
                post(modules::bi::predictive_analysis::moving_average_forecast),
            )
            .route(
                "/prediction/exponential-smoothing",
                post(modules::bi::predictive_analysis::exponential_smoothing_forecast),
            )
            .route(
                "/prediction/trend",
                post(modules::bi::predictive_analysis::trend_analysis),
            )
            .route(
                "/prediction/compare",
                post(modules::bi::predictive_analysis::prediction_comparison),
            ),
    );

    // ===== Row-Level Permission =====
    let permission_read = guarded(
        &app_state,
        "bi:permission_rule:read",
        Router::new()
            .route(
                "/permission/rule",
                get(modules::bi::row_level_permission::list_permission_rules),
            )
            .route(
                "/permission/rule/{id}",
                get(modules::bi::row_level_permission::get_permission_rule),
            )
            .route(
                "/permission/validate",
                post(modules::bi::row_level_permission::validate_permission),
            )
            .route(
                "/permission/filter",
                post(modules::bi::row_level_permission::filter_data),
            )
            .route(
                "/permission/user/{user_id}",
                get(modules::bi::row_level_permission::get_user_permissions),
            )
            // 前端对齐路径
            .route(
                "/permissions/row-level",
                get(modules::bi::row_level_permission::list_permission_rules),
            )
            .route(
                "/permissions/row-level/{id}",
                get(modules::bi::row_level_permission::get_permission_rule),
            )
            .route(
                "/permissions/row-level/{id}/test",
                post(modules::bi::row_level_permission::validate_permission),
            )
            .route(
                "/permissions/data",
                get(modules::bi::row_level_permission::list_permission_rules),
            )
            .route(
                "/permissions/check",
                get(modules::bi::row_level_permission::check_permission),
            ),
    );

    let permission_write = guarded(
        &app_state,
        "bi:permission_rule:write",
        Router::new()
            .route(
                "/permission/rule",
                post(modules::bi::row_level_permission::create_permission_rule),
            )
            .route(
                "/permission/rule/{id}",
                put(modules::bi::row_level_permission::update_permission_rule)
                    .delete(modules::bi::row_level_permission::delete_permission_rule),
            )
            .route(
                "/permissions/row-level",
                post(modules::bi::row_level_permission::create_permission_rule),
            )
            .route(
                "/permissions/row-level/{id}",
                put(modules::bi::row_level_permission::update_permission_rule)
                    .delete(modules::bi::row_level_permission::delete_permission_rule),
            )
            .route(
                "/permissions/data",
                post(modules::bi::row_level_permission::create_permission_rule),
            )
            .route(
                "/permissions/data/{id}",
                put(modules::bi::row_level_permission::update_permission_rule)
                    .delete(modules::bi::row_level_permission::delete_permission_rule),
            ),
    );

    // ===== Analytics Summary / 域分析 / 报表中心统计（统一只读码） =====
    let analytics_read = guarded(
        &app_state,
        "bi:analytics:read",
        Router::new()
            .route(
                "/summary",
                get(modules::bi::analytics::get_summary_analytics),
            )
            .route(
                "/development",
                get(modules::bi::analytics::get_development_analytics),
            )
            .route(
                "/quality",
                get(modules::bi::analytics::get_quality_analytics),
            )
            .route(
                "/production",
                get(modules::bi::analytics::get_production_analytics),
            )
            .route(
                "/laboratory",
                get(modules::bi::analytics::get_laboratory_analytics),
            )
            .route(
                "/overview",
                get(modules::bi::analytics::get_analytics_overview),
            )
            .route(
                "/{module_id}",
                get(modules::bi::analytics::get_module_analytics),
            )
            // 兼容遗留路径（v7.7 前 /analytics/*）
            .route(
                "/analytics/summary",
                get(modules::bi::analytics::get_summary_analytics),
            )
            .route(
                "/analytics/development",
                get(modules::bi::analytics::get_development_analytics),
            )
            .route(
                "/analytics/quality",
                get(modules::bi::analytics::get_quality_analytics),
            )
            .route(
                "/analytics/production",
                get(modules::bi::analytics::get_production_analytics),
            )
            .route(
                "/analytics/laboratory",
                get(modules::bi::analytics::get_laboratory_analytics),
            )
            .route(
                "/analytics/overview",
                get(modules::bi::analytics::get_analytics_overview),
            )
            .route(
                "/analytics/{module_id}",
                get(modules::bi::analytics::get_module_analytics),
            )
            // RS / LIMS / QMS / EHS / SRM / PDM 域分析
            .route("/rs/summary", get(modules::bi::analytics::get_rs_summary))
            .route(
                "/rs/project-timeline",
                get(modules::bi::analytics::get_rs_project_timeline),
            )
            .route(
                "/rs/experiment-success-rate",
                get(modules::bi::analytics::get_rs_experiment_success_rate),
            )
            .route(
                "/rs/material-usage",
                get(modules::bi::analytics::get_rs_material_usage),
            )
            .route(
                "/rs/project-ranking",
                get(modules::bi::analytics::get_rs_project_ranking),
            )
            .route(
                "/lims/summary",
                get(modules::bi::analytics::get_lims_summary),
            )
            .route(
                "/lims/sample-timeline",
                get(modules::bi::analytics::get_lims_sample_timeline),
            )
            .route(
                "/lims/test-pass-rate",
                get(modules::bi::analytics::get_lims_test_pass_rate),
            )
            .route(
                "/lims/instrument-usage",
                get(modules::bi::analytics::get_lims_instrument_usage),
            )
            .route(
                "/lims/sample-status-distribution",
                get(modules::bi::analytics::get_lims_sample_status_distribution),
            )
            .route("/qms/summary", get(modules::bi::analytics::get_qms_summary))
            .route(
                "/qms/quality-trend",
                get(modules::bi::analytics::get_qms_quality_trend),
            )
            .route(
                "/qms/issue-distribution",
                get(modules::bi::analytics::get_qms_issue_distribution),
            )
            .route(
                "/ehs/summary",
                get(modules::bi::analytics::get_ehs_analytics),
            )
            .route(
                "/ehs/risk-distribution",
                get(modules::bi::analytics::get_ehs_risk_distribution),
            )
            .route(
                "/ehs/incident-trend",
                get(modules::bi::analytics::get_ehs_incident_trend),
            )
            .route(
                "/srm/summary",
                get(modules::bi::analytics::get_srm_analytics),
            )
            .route(
                "/srm/supplier-ranking",
                get(modules::bi::analytics::get_srm_supplier_ranking),
            )
            .route(
                "/srm/order-timeline",
                get(modules::bi::analytics::get_srm_order_timeline),
            )
            .route("/pdm/summary", get(modules::bi::analytics::get_pdm_summary))
            .route(
                "/pdm/production-trend",
                get(modules::bi::analytics::get_pdm_production_trend),
            )
            .route(
                "/pdm/batch-status-distribution",
                get(modules::bi::analytics::get_pdm_batch_status_distribution),
            )
            // 报表中心统计/导出
            .route("/reports-center/stats", get(reports_center_stats))
            .route(
                "/reports-center/export/{report_type}",
                post(reports_center_export),
            ),
    );

    // ===== Reports Center（复数路径） =====
    let reports_center_read = guarded(
        &app_state,
        "bi:report:read",
        modules::report::create_read_routes(),
    );
    let reports_center_write = guarded(
        &app_state,
        "bi:report:write",
        modules::report::create_write_routes(),
    );

    // ===== 健康明细：仅模块门，不叠加业务码（供监控探针） =====
    let health_detailed = Router::new()
        .route("/health/detailed", get(detailed_health))
        .with_state(app_state.clone());

    dashboard_read
        .merge(dashboard_write)
        .merge(widget_read)
        .merge(widget_write)
        .merge(datasource_read)
        .merge(datasource_write)
        .merge(dataset_read)
        .merge(dataset_write)
        .merge(sync_read)
        .merge(sync_write)
        .merge(visualization_read)
        .merge(visualization_write)
        .merge(comparison_read)
        .merge(comparison_write)
        .merge(self_report_read)
        .merge(self_report_write)
        .merge(drilldown_read)
        .merge(drilldown_write)
        .merge(multidim_read)
        .merge(prediction_read)
        .merge(permission_read)
        .merge(permission_write)
        .merge(analytics_read)
        .merge(reports_center_read)
        .merge(reports_center_write)
        .merge(health_detailed)
        .layer(axum::middleware::from_fn(require_module_access("bi")))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:read"])),
    path = "/health/detailed",
    tag = "Health",
    operation_id = "detailed_health",
    responses((status = 200, description = "OK")),
)]
pub async fn detailed_health(State(state): State<AppState>) -> ApiResponse<serde_json::Value> {
    use topems_shared_bootstrap::build_detailed_health_response;
    let modules = serde_json::json!({ "bi": "active", "report": "active" });
    let resp = build_detailed_health_response(
        &state.pool,
        "topems-analytics",
        modules,
        "1.0.0",
        serde_json::json!({}),
    )
    .await;
    ApiResponse::success(resp, "Detailed health check")
}

// ==================== Reports Center Handlers ====================

/// 角色标识 → 中文展示名映射（BI 报表中心角色分布）。
/// 未知 key 回落原名（core_roles.name 可能随租户自定义扩展）。
/// 与 main.rs 单部署副本保持同步。
fn role_display_name(name: &str) -> String {
    match name {
        "superadmin" => "超级管理员".into(),
        "admin" => "系统管理员".into(),
        "wms_manager" => "仓库管理".into(),
        "qms_manager" => "质量管理".into(),
        "mes_manager" => "制造执行".into(),
        "hrm_manager" => "人力资源".into(),
        "hr_admin" => "人事行政".into(),
        "finance_manager" => "财务管理".into(),
        "crm_manager" => "客户关系".into(),
        "scm_manager" => "供应链管理".into(),
        "srm_manager" => "供应商管理".into(),
        "ehs_manager" => "环境安全".into(),
        "lims_manager" => "实验室管理".into(),
        "pdm_manager" => "产品数据".into(),
        "pm_manager" => "项目管理".into(),
        "project_manager" => "项目经理".into(),
        "report_manager" => "报表管理".into(),
        "gis_manager" => "空间地图".into(),
        "employee" => "普通员工".into(),
        other => other.to_string(),
    }
}

/// 审计动作标识 → 中文展示名映射（BI 报表中心活动类型）。
/// 未知 key 回落原名（audit_logs.action 为开放枚举，按模块持续扩展）。
/// 与 main.rs 单部署副本保持同步。
fn activity_display_name(action: &str) -> String {
    match action {
        "login" => "登录".into(),
        "logout" => "登出".into(),
        "create" => "新建".into(),
        "created" => "创建".into(),
        "update" => "更新".into(),
        "delete" => "删除".into(),
        "read" => "查询".into(),
        "list" => "列表查询".into(),
        "detail" => "详情查看".into(),
        "approve" => "审批通过".into(),
        "approved" => "已审批".into(),
        "reject" => "驳回".into(),
        "rejected" => "已驳回".into(),
        "cancel" => "取消".into(),
        "complete" => "完成".into(),
        "closed" => "关闭".into(),
        "assigned" => "已分配".into(),
        "grant" => "授权".into(),
        "revoke" => "撤销授权".into(),
        "block" => "封禁".into(),
        "import" => "导入".into(),
        "export" => "导出".into(),
        "batch_create" => "批量新建".into(),
        "batch_delete" => "批量删除".into(),
        "bulk_create" => "批量创建".into(),
        "bulk_update" => "批量更新".into(),
        "bulk_delete" => "批量删除".into(),
        "add_tag" => "添加标签".into(),
        "remove_tag" => "移除标签".into(),
        "update_risk" => "风险更新".into(),
        "escalate" => "升级".into(),
        "escalated" => "已升级".into(),
        "review" => "评审".into(),
        "check" => "核验".into(),
        "execute" => "执行".into(),
        "enter" => "录入".into(),
        "route_optimized" => "路线优化".into(),
        "shipment_created" => "发货创建".into(),
        "shipment_dispatched" => "发货调度".into(),
        "carry_forward" => "结转".into(),
        "depreciate" => "折旧".into(),
        "discover" => "发现".into(),
        "acknowledged" => "已确认".into(),
        other => other.to_string(),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports-center/stats",
    tag = "BI-Reports-Center",
    operation_id = "reports_center_stats",
    responses((status = 200, description = "Reports center dashboard statistics"))
)]
#[allow(clippy::as_conversions)]
pub async fn reports_center_stats(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    // Dashboard summary stats — 用户口径以 iam.users 为唯一真相源，经
    // public.core_tenant_users 落到租户；public.core_users 是 0 行孤儿镜像，
    // 不得再作为统计来源（无写入方，双写会再造一个不同步镜像）。
    // 角色/权限仍取 public.core_roles / public.core_permissions（后者无 tenant_id）。
    // NOTE: company/department/employee counts are intentionally NOT live. The
    // analytics service (schema=bi) is not authorized to read hrm.* under the
    // schema-boundary gate and bi has no org view, so they surface as an explicit
    // "not-connected" orgStatsStatus below (BE-02, plan C). Kept in sync with the
    // standalone-deploy copy in main.rs.
    // B 类：看板统计对 S2S 可达；普通用户必须有租户，服务令牌/超管走系统通道并落日志计数。
    let scope = match TenantScope::from_claims(
        &claims,
        "analytics.reports_center_stats",
        "iam.users,public.core_tenant_users,public.core_roles,public.audit_logs",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[analytics] 打开只读作用域失败: {}", e);
            return ApiResponse::error(500, "内部服务器错误");
        }
    };

    let counts_row = sqlx::query_as::<_, (
        i64, i64, i64, i64, i64,
    )>(sqlx::AssertSqlSafe(format!(r#"
        SELECT
            (SELECT COUNT(DISTINCT u.id)
               FROM iam.users u
               JOIN public.core_tenant_users ctu
                 ON ctu.user_id = u.id AND ctu.deleted_at IS NULL
              WHERE u.deleted_at IS NULL AND {0}) AS total_users,
            (SELECT COUNT(DISTINCT u.id)
               FROM iam.users u
               JOIN public.core_tenant_users ctu
                 ON ctu.user_id = u.id AND ctu.deleted_at IS NULL
              WHERE u.deleted_at IS NULL
                AND u.last_login_at >= NOW() - INTERVAL '30 days'
                AND {0}) AS active_users,
            (SELECT COUNT(*) FROM public.core_roles WHERE {1}) AS total_roles,
            -- core_permissions is a shared global table (public.core_permissions has NO tenant_id column)
            (SELECT COUNT(*) FROM public.core_permissions) AS total_permissions,
            (SELECT COUNT(*) FROM public.audit_logs WHERE created_at >= NOW() - INTERVAL '7 days'
               AND {1}) AS recent_activities
    "#,
        scope.sql_predicate("ctu.tenant_id", "$1"),
        scope.sql_predicate("tenant_id", "$1"),
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await;
    let (total_users, active_users, total_roles, total_permissions, recent_activities) =
        match counts_row {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "用户/角色/权限概览计数查询失败");
                return ApiResponse::server_error("统计概览查询失败，请重试");
            }
        };

    // 组织计数（BE-02 方案 A）：hrm 组织数据对 analytics（schema=bi，boundary allow=[]）不可裸引，
    // 由 bi.org_stats 物化视图提供快照（companies/departments/employees 排除软删 + refreshed_at）。
    // 视图缺失/未刷新时显式报错，不再 unwrap_or(0) 静默降级成 0。
    let org_stats = sqlx::query_as::<_, (i64, i64, i64, Option<chrono::DateTime<chrono::Utc>>)>(
        "SELECT companies, departments, employees, refreshed_at FROM bi.org_stats",
    )
    .fetch_one(&mut db_scope)
    .await;

    let (total_companies, total_departments, total_employees, org_refreshed) = match org_stats {
        Ok((c, d, e, r)) => (c, d, e, r.map(|t| t.to_rfc3339())),
        Err(e) => {
            tracing::error!(
                "[analytics] bi.org_stats 查询失败（物化视图缺失或未刷新）: {}",
                e
            );
            return ApiResponse::error(
                503,
                "组织统计快照不可用：请确认 bi.org_stats 物化视图已创建并完成刷新",
            );
        }
    };

    // 近 6 个月真实用户增长（唯一真相源：iam.users，经 public.core_tenant_users 落租户）：
    //   新增用户 = iam.users.created_at 分月计数；
    //   活跃用户 = iam.users.last_login_at 分月计数。
    // 租户谓词与上方总量查询一致（app.tenant_id GUC / 超管空串）。
    // 查询失败返回空数组，绝不回退到随机假数据。
    let user_growth: Vec<serde_json::Value> = {
        use sqlx::Row as _;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"
            WITH months AS (
                SELECT to_char(m, 'YYYY-MM') AS month
                FROM generate_series(
                    date_trunc('month', NOW()) - INTERVAL '5 months',
                    date_trunc('month', NOW()),
                    INTERVAL '1 month'
                ) AS m
            )
            SELECT
                months.month AS month,
                (SELECT COUNT(DISTINCT u.id)
                   FROM iam.users u
                   JOIN public.core_tenant_users ctu
                     ON ctu.user_id = u.id AND ctu.deleted_at IS NULL
                  WHERE u.deleted_at IS NULL
                    AND to_char(u.created_at, 'YYYY-MM') = months.month
                    AND {0}) AS new_users,
                (SELECT COUNT(DISTINCT u.id)
                   FROM iam.users u
                   JOIN public.core_tenant_users ctu
                     ON ctu.user_id = u.id AND ctu.deleted_at IS NULL
                  WHERE u.deleted_at IS NULL
                    AND u.last_login_at IS NOT NULL
                    AND to_char(u.last_login_at, 'YYYY-MM') = months.month
                    AND {0}) AS active_users
            FROM months
            ORDER BY months.month
            "#,
            scope.sql_predicate("ctu.tenant_id", "$1")
        )))
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计用户增长趋势失败，按空集继续");
            Vec::new()
        })
        .into_iter()
        .map(|row| {
            let month: String = row.try_get("month").unwrap_or_default();
            let new_users: i64 = row.try_get("new_users").unwrap_or_default();
            let active_users: i64 = row.try_get("active_users").unwrap_or_default();
            serde_json::json!({
                "month": month,
                "新增用户": new_users,
                "活跃用户": active_users,
            })
        })
        .collect()
    };

    // Role distribution: 真实聚合（iam.users ⨝ public.core_tenant_users 落租户，
    // 角色经 public.core_user_roles ↔ public.core_roles 关联）。
    // core_roles 同时存在平台全局行（全零哨兵 tenant_id）与租户行，且启用了 FORCE RLS：
    // 角色侧取「全局行 + 本租户行」，成员侧用 ctu.tenant_id 谓词限定本租户，
    // 避免系统通道跨租户串算，也避免全局角色在租户视图里整行消失。
    // 旧版写死 3/12/8（系统管理员/部门经理/访客）占位已下线：查询失败回落空数组，
    // 绝不保留假数字。
    let role_distribution: Vec<serde_json::Value> = {
        use sqlx::Row as _;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"
            SELECT r.name AS role_name, COUNT(DISTINCT u.id) AS user_count
            FROM public.core_roles r
            LEFT JOIN public.core_user_roles ur ON ur.role_id = r.id
            LEFT JOIN public.core_tenant_users ctu
                   ON ctu.user_id = ur.user_id
                  AND ctu.deleted_at IS NULL
                  AND {1}
            LEFT JOIN iam.users u
                   ON u.id = ctu.user_id AND u.deleted_at IS NULL
            WHERE r.deleted_at IS NULL
              AND (r.tenant_id IS NULL OR {0})
            GROUP BY r.name
            ORDER BY user_count DESC, r.name
            LIMIT 10
            "#,
            scope.sql_predicate("r.tenant_id", "$1"),
            scope.sql_predicate("ctu.tenant_id", "$1"),
        )))
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计角色分布失败，按空集继续");
            Vec::new()
        })
        .into_iter()
        .map(|row| {
            let name: String = row.try_get("role_name").unwrap_or_default();
            let value: i64 = row.try_get("user_count").unwrap_or_default();
            // DB 真实标识（wms_manager 等）→ 中文展示名；未知 key 回落原名
            serde_json::json!({ "name": role_display_name(&name), "value": value })
        })
        .collect()
    };

    // Activity type breakdown: 真实聚合（public.audit_logs.action，近 30 天 TOP 10）。
    // 旧版写死 180/65/22/14（数据查询/报表导出/权限变更/系统配置）占位已下线：
    // 查询失败回落空数组，绝不回退假分类数字。
    let activity_types: Vec<serde_json::Value> = {
        use sqlx::Row as _;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"
            SELECT action AS activity, COUNT(*) AS cnt
            FROM public.audit_logs
            WHERE created_at >= NOW() - INTERVAL '30 days'
              AND {}
            GROUP BY action
            ORDER BY cnt DESC, action
            LIMIT 10
            "#,
            scope.sql_predicate("tenant_id", "$1")
        )))
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计活跃度分布失败，按空集继续");
            Vec::new()
        })
        .into_iter()
        .map(|row| {
            let name: String = row.try_get("activity").unwrap_or_default();
            let count: i64 = row.try_get("cnt").unwrap_or_default();
            // audit_logs.action 真实标识（update_risk 等）→ 中文展示名；未知 key 回落原名
            serde_json::json!({ "name": activity_display_name(&name), "count": count })
        })
        .collect()
    };

    let stats = serde_json::json!({
        "dashboard": {
            "totalUsers": total_users,
            "activeUsers": active_users,
            "totalRoles": total_roles,
            "totalPermissions": total_permissions,
            // Org headcounts: live snapshot from bi.org_stats materialized view
            // (BE-02 plan A). Not connected → explicit null + "not-connected" status,
            // never fabricated numbers.
            "totalCompanies": total_companies,
            "totalDepartments": total_departments,
            "totalEmployees": total_employees,
            "orgStatsStatus": if org_refreshed.is_some() { "connected" } else { "not-connected" },
            "orgStatsUpdatedAt": org_refreshed,
            "recentActivities": recent_activities,
        },
        "userGrowth": user_growth,
        "roleDistribution": role_distribution,
        "activityTypes": activity_types,
    });

    ApiResponse::success(stats, "Reports center stats loaded")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports-center/export/{report_type}",
    tag = "BI-Reports-Center",
    operation_id = "reports_center_export",
    params(("report_type" = String, Path, description = "users | permissions | activities")),
    responses(
        (status = 200, description = "CSV 附件流（text/csv + Content-Disposition）"),
        (status = 400, description = "report_type 非法"),
        (status = 503, description = "统计快照不可用"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn reports_center_export(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(report_type): Path<String>,
) -> Response {
    // 2026-12-04 导出契约：真实查询导成 CSV 流，不落对象存储、不返回下载地址。
    // 口径与 reports_center_stats 一致：用户取 iam.users（经 public.core_tenant_users 落租户），
    // 权限取 public.core_permissions，活动取 public.audit_logs 近 30 天。
    let kind = report_type.trim().to_ascii_lowercase();
    if !matches!(kind.as_str(), "users" | "permissions" | "activities") {
        return ApiResponse::<()>::bad_request(
            "report_type 仅支持 users / permissions / activities",
        )
        .into_response();
    }

    let scope = match TenantScope::from_claims(
        &claims,
        "analytics.reports_center_export",
        "iam.users,public.core_tenant_users,public.core_permissions,public.audit_logs",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::<()>::from(TopemsError::ValidationFailed(message)).into_response();
        }
    };

    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::<()>::server_error("数据库事务上下文缺失").into_response();
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &scope, txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[analytics] 报表导出打开只读作用域失败: {}", e);
            return ApiResponse::<()>::server_error("导出查询失败，请重试").into_response();
        }
    };

    let result: Result<(Vec<&'static str>, Vec<Vec<String>>), sqlx::Error> = match kind.as_str() {
        "users" => {
            use sqlx::Row as _;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT u.username, u.full_name, u.email, u.status, u.is_active,
                       u.last_login_at, u.created_at
                FROM iam.users u
                JOIN public.core_tenant_users ctu
                     ON ctu.user_id = u.id AND ctu.deleted_at IS NULL
                WHERE u.deleted_at IS NULL AND {0}
                ORDER BY u.created_at DESC
                "#,
                scope.sql_predicate("ctu.tenant_id", "$1"),
            )))
            .bind_tenant_scope(&scope)
            .fetch_all(&mut db_scope)
            .await
            .map(|rows| {
                let headers = vec![
                    "用户名",
                    "姓名",
                    "邮箱",
                    "状态",
                    "是否启用",
                    "最后登录",
                    "创建时间",
                ];
                let data = rows
                    .iter()
                    .map(|r| {
                        vec![
                            r.try_get::<Option<String>, _>("username")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("full_name")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("email")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("status")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<bool>, _>("is_active")
                                .ok()
                                .flatten()
                                .map(|v| if v { "是" } else { "否" }.to_string())
                                .unwrap_or_default(),
                            r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_login_at")
                                .ok()
                                .flatten()
                                .map(|t| t.to_rfc3339())
                                .unwrap_or_default(),
                            r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                                .ok()
                                .flatten()
                                .map(|t| t.to_rfc3339())
                                .unwrap_or_default(),
                        ]
                    })
                    .collect::<Vec<_>>();
                (headers, data)
            })
        }
        "permissions" => {
            use sqlx::Row as _;
            sqlx::query(
                r#"
                SELECT code, name, resource, action, level
                FROM public.core_permissions
                WHERE deleted_at IS NULL
                ORDER BY resource, code
                "#,
            )
            .fetch_all(&mut db_scope)
            .await
            .map(|rows| {
                let headers = vec!["权限编码", "权限名称", "资源", "动作", "层级"];
                let data = rows
                    .iter()
                    .map(|r| {
                        vec![
                            r.try_get::<Option<String>, _>("code")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("name")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("resource")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("action")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("level")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                        ]
                    })
                    .collect::<Vec<_>>();
                (headers, data)
            })
        }
        _ => {
            use sqlx::Row as _;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"
                SELECT action, entity_type, user_name, success, created_at
                FROM public.audit_logs
                WHERE created_at >= NOW() - INTERVAL '30 days'
                  AND deleted_at IS NULL
                  AND {0}
                ORDER BY created_at DESC
                "#,
                scope.sql_predicate("tenant_id", "$1"),
            )))
            .bind_tenant_scope(&scope)
            .fetch_all(&mut db_scope)
            .await
            .map(|rows| {
                let headers = vec!["动作", "对象类型", "操作人", "是否成功", "时间"];
                let data = rows
                    .iter()
                    .map(|r| {
                        vec![
                            r.try_get::<Option<String>, _>("action")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("entity_type")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<String>, _>("user_name")
                                .ok()
                                .flatten()
                                .unwrap_or_default(),
                            r.try_get::<Option<bool>, _>("success")
                                .ok()
                                .flatten()
                                .map(|v| if v { "成功" } else { "失败" }.to_string())
                                .unwrap_or_default(),
                            r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                                .ok()
                                .flatten()
                                .map(|t| t.to_rfc3339())
                                .unwrap_or_default(),
                        ]
                    })
                    .collect::<Vec<_>>();
                (headers, data)
            })
        }
    };

    if let Err(e) = db_scope.commit().await {
        // 只读事务：数据已在手，提交失败仅显形记录，不改变本次读取结果
        tracing::error!(error = %e, "[analytics] 报表导出读取后提交只读事务失败");
    }

    match result {
        Ok((headers, rows)) => {
            let today = chrono::Utc::now().format("%Y%m%d").to_string();
            let filename = crate::report_export::safe_filename(&format!("{kind}_{today}"), "csv");
            crate::report_export::csv_attachment(
                &filename,
                crate::report_export::to_csv(&headers, &rows),
            )
        }
        Err(e) => {
            tracing::error!(error = %e, "[analytics] 报表导出查询失败");
            ApiResponse::<()>::server_error("导出查询失败，请重试").into_response()
        }
    }
}
