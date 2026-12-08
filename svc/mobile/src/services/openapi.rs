// Mobile 服务 OpenAPI 文档
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PatrolRecord {
    pub id: String,
    pub task_id: Option<String>,
    pub user_id: String,
    pub location: Option<String>,
    pub photo_url: Option<String>,
    pub notes: Option<String>,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ScanRecord {
    pub id: String,
    pub code: String,
    pub code_type: String,
    pub user_id: String,
    pub device_id: Option<String>,
    pub result: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MobileTask {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub task_type: String,
    pub assignee_id: Option<String>,
    pub status: String,
    pub priority: Option<i32>,
    pub due_date: Option<String>,
    pub created_at: String,
    pub updated_at: Option<String>,
}

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// =============================================================================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/health",
    tag = "mobile",
    responses((status = 200, description = "health_check OK")),
)]
fn _health_check() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/barcode/scan",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_scan_barcode_post() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/approval/tasks",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_list_approval_tasks_get() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/approval/tasks/pending",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_get_pending_approval_tasks_get() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/approval/history",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_get_approval_history_get() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/approval/tasks/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_get_approval_task_get() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/approval/tasks/{id}/approve",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_approve_approval_task_post() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/approval/tasks/{id}/reject",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_reject_approval_task_post() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/approval/tasks/{id}/delegate",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_delegate_approval_task_post() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/task",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_get_all_tasks_get() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/task",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_create_task_post() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/task/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_get_task_get() {}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/task/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_update_task_put() {}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/task/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_delete_task_delete() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/device/register",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_register_device_post() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/device/my",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_list_my_devices_get() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_list_calendar_events_get() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_create_calendar_event_post() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/announcements",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_list_announcements_get() {}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/dashboard/announcements/{id}/read",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_mark_announcement_read_post() {}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::patrol::get_all_patrol_records,
        crate::modules::patrol::get_patrol_record,
        crate::modules::patrol::create_patrol_record,
        crate::modules::scan::scan_barcode,
        crate::modules::stats::get_dashboard_stats,
        crate::modules::offline::sync_offline_data,
        crate::modules::offline::get_offline_status,
        crate::modules::missing_endpoints::list_inspection_tasks,
        crate::modules::missing_endpoints::get_usage_stats,
        crate::modules::user::get_user_settings,
        crate::modules::user::update_user_settings,
        crate::modules::app_settings::get_app_settings,
        crate::modules::app_settings::update_app_settings,
        crate::modules::missing_endpoints::get_push_config,
        crate::modules::missing_endpoints::update_push_template,
        crate::modules::attendance::get_attendance_overview,
        crate::modules::attendance::get_attendance_stats,
        crate::modules::attendance::list_attendance_records,
        crate::modules::attendance::check_in,
        crate::modules::attendance::check_out,
        crate::modules::attendance::list_leave_applications,
        crate::modules::device::register_device,
        crate::modules::device::update_push_token,
        crate::modules::oa::list_meetings,
        crate::modules::oa::get_meeting,
        crate::modules::oa::join_meeting,
        crate::modules::oa::leave_meeting,
        crate::modules::oa::list_calendar_events,
        crate::modules::oa::update_calendar_event,
        crate::modules::oa::list_oa_tasks,
        crate::modules::oa::get_oa_task,
        crate::modules::oa::complete_oa_task,
        crate::modules::oa::list_announcements,
        crate::modules::oa::get_announcement,
        crate::modules::oa::mark_announcement_read,
        crate::modules::oa::get_oa_stats,
        crate::modules::media::get_photos,
        crate::modules::media::get_audio,
        crate::modules::media::get_video,
        crate::modules::media::upload_media,
        crate::modules::media::delete_media,
        crate::modules::user::get_profile,
        crate::modules::user::upload_avatar,
        crate::modules::production::list_production_orders,
        crate::modules::production::get_production_order,
        crate::modules::production::list_work_reports,
        crate::modules::production::list_equipment,
        crate::modules::inventory::list_inventory_items,
        crate::modules::inventory::get_inventory_item,
        crate::modules::inventory::list_stocktake_tasks,
        crate::modules::inventory::create_stocktake_task,
        crate::modules::inventory::create_stocktake_record,
        crate::modules::inventory::list_inbound_orders,
        crate::modules::inventory::list_outbound_orders,
        crate::modules::shortcut::get_shortcuts,
        crate::modules::quality::list_quality_tasks,
        crate::modules::quality::get_quality_task,
        crate::modules::quality::list_defect_records,
        crate::modules::quality::update_quality_task_status,
        crate::modules::photo_upload::upload_photo,
        crate::modules::photo_upload::batch_upload_photos,
        crate::modules::photo_upload::get_photo_list,
        crate::modules::photo_upload::get_photo_by_id,
        crate::modules::photo_upload::get_upload_progress,
        crate::modules::push_notification::get_devices,
        crate::modules::push_notification::send_notification,
        crate::modules::push_notification::send_broadcast,
        crate::modules::push_notification::get_notification_stats,
        crate::modules::push_notification::get_templates,
        crate::modules::push_notification::get_notification_by_id,
        crate::modules::offline_sync::sync_data,
        crate::modules::offline_sync::get_sync_history,
        crate::modules::offline_sync::get_sync_policy,
        crate::modules::offline_sync::retry_failed_sync,
        crate::modules::stats::get_patrol_stats,
        crate::modules::stats::get_task_stats,
        crate::modules::scan::image_ocr,
        crate::modules::approval::list_approval_tasks,
        crate::modules::approval::get_pending_approval_tasks,
        crate::modules::approval::get_approval_task,
        crate::modules::approval::approve_approval_task,
        crate::modules::approval::reject_approval_task,
        crate::modules::approval::delegate_approval_task,
        crate::modules::approval::get_approval_history,
        crate::modules::approval_enhanced::list_approval_templates,
        crate::modules::approval::list_my_approvals,
        crate::modules::approval::list_my_requests,
        crate::modules::approval::get_approval_stats,
        crate::modules::approval::batch_approve_approvals,
        crate::modules::approval::batch_reject_approvals,
        crate::modules::approval_enhanced::create_approval_template,
        crate::modules::approval_enhanced::get_approval_template,
        crate::modules::approval_enhanced::update_approval_template,
        crate::modules::approval_enhanced::delete_approval_template,
        crate::modules::approval_enhanced::list_approval_delegations,
        crate::modules::approval_enhanced::create_approval_delegation,
        crate::modules::approval_enhanced::update_approval_delegation,
        crate::modules::approval_enhanced::delete_approval_delegation,
        crate::modules::barcode_scanner::get_scan_history,
        crate::modules::barcode_scanner::get_scan_by_id,
        crate::modules::barcode_scanner::get_supported_barcode_types,
        crate::modules::workbench::get_workbench_data,
        crate::modules::offline_records::sync_records,
        crate::modules::offline_records::get_pending_records,
        crate::modules::offline_records::mark_synced,
        crate::modules::offline_records::clear_synced,
        crate::modules::offline_sync::get_offline_status,
        crate::modules::scan::scan_qrcode,
        crate::modules::mobile_plugin::get_plugin_info,
        crate::modules::mobile_plugin::plugin_health_check,
        _health_check,
        crate::shared::create_scan_record,
        crate::shared::list_scan_records,
        crate::shared::list_photo_evidences,
        crate::shared::list_audio_recordings,
        crate::shared::list_video_recordings,
        crate::shared::create_photo_evidence,
        crate::shared::create_audio_recording,
        crate::shared::create_video_recording,
        crate::modules::attendance::get_attendance_statistics,
        crate::modules::attendance::list_attendance_shifts,
        crate::modules::attendance::apply_leave,
        crate::modules::customer::list_customers,
        crate::modules::customer::get_customer,
        crate::modules::customer::create_customer,
        crate::modules::customer::update_customer,
        crate::modules::customer::delete_customer,
        crate::modules::document::list_documents,
        crate::modules::document::get_document,
        crate::modules::document::create_document,
        crate::modules::document::update_document,
        crate::modules::document::delete_document,
        crate::modules::inventory::create_inventory_item,
        crate::modules::missing_endpoints::update_push_config,
        crate::modules::oa::create_meeting,
        crate::modules::oa::update_meeting,
        crate::modules::oa::delete_meeting,
        crate::modules::oa::create_calendar_event,
        crate::modules::oa::delete_calendar_event,
        crate::modules::oa::create_oa_task,
        crate::modules::oa::update_oa_task,
        crate::modules::oa::delete_oa_task,
        crate::modules::offline_sync::update_sync_policy,
        crate::modules::photo_upload::delete_photo,
        crate::modules::production::start_production_order,
        crate::modules::production::complete_production_order,
        crate::modules::production::pause_production_order,
        crate::modules::production::submit_work_report,
        crate::modules::push_notification::register_device,
        crate::modules::push_notification::get_notification_list,
        crate::modules::push_notification::create_template,
        crate::modules::quality::report_defect,
        crate::modules::shortcut::create_shortcut,
        crate::modules::task::get_all_tasks,
        crate::modules::task::create_task,
        crate::modules::task::update_task_status,
        crate::modules::user::update_profile,
        crate::services::openapi::_health_check,
        crate::modules::document::get_document_stats,
        crate::services::openapi::_alias_scan_barcode_post,
        crate::services::openapi::_alias_list_approval_tasks_get,
        crate::services::openapi::_alias_get_pending_approval_tasks_get,
        crate::services::openapi::_alias_get_approval_history_get,
        crate::services::openapi::_alias_get_approval_task_get,
        crate::services::openapi::_alias_approve_approval_task_post,
        crate::services::openapi::_alias_reject_approval_task_post,
        crate::services::openapi::_alias_delegate_approval_task_post,
        crate::services::openapi::_alias_get_all_tasks_get,
        crate::services::openapi::_alias_create_task_post,
        crate::services::openapi::_alias_get_task_get,
        crate::services::openapi::_alias_update_task_put,
        crate::services::openapi::_alias_delete_task_delete,
        crate::services::openapi::_alias_register_device_post,
        crate::services::openapi::_alias_list_my_devices_get,
        crate::services::openapi::_alias_list_calendar_events_get,
        crate::services::openapi::_alias_create_calendar_event_post,
        crate::services::openapi::_alias_list_announcements_get,
        crate::services::openapi::_alias_mark_announcement_read_post,
        crate::modules::task::get_task,
        crate::modules::task::update_task,
        crate::modules::task::delete_task,
        crate::modules::attendance::get_attendance_record_by_id,
        crate::modules::attendance::update_attendance_record,
        crate::modules::attendance::delete_attendance_record,
        crate::modules::production::get_equipment,
        crate::modules::task::get_my_tasks,
        crate::modules::task::get_pending_tasks,
        crate::modules::task::get_overdue_tasks,
        crate::modules::task::complete_task,
        crate::modules::task::reopen_task,
        crate::modules::task::search_tasks,
        crate::modules::task::batch_update_status,
        crate::modules::device::list_my_devices,
        crate::modules::device::get_device_stats,
        crate::modules::device::get_device_by_id,
        crate::modules::device::update_device,
        crate::modules::device::unregister_device,
        crate::modules::device::activate_device,
        crate::modules::device::disable_device,
        crate::modules::device::test_push_device,
        crate::modules::stats::get_recent_activities,
        crate::modules::production::get_today_production_orders,
        crate::modules::production::get_workstation_orders,
        crate::modules::attendance::get_today_attendance,
        crate::modules::user::change_password,
        crate::modules::user::list_users,
        crate::modules::user::get_user_by_id,
        crate::modules::user::get_department_members,
        crate::modules::user::update_user_status,
        crate::modules::user::get_permissions,
        crate::modules::document::get_document_categories,
        crate::modules::oa::get_schedule_event,
        crate::modules::oa::list_today_events,
        crate::modules::oa::list_week_events,
        crate::modules::oa::list_month_events,
        crate::modules::oa::list_my_events,
        crate::modules::oa::list_attending_events,
        crate::modules::oa::update_event_status,
        crate::modules::oa::add_event_attendee,
        crate::modules::oa::remove_event_attendee,
        crate::modules::stats::get_quick_actions,
        crate::modules::stats::get_dashboard_kpis,
        crate::modules::stats::get_dashboard_charts,
        crate::modules::stats::get_dashboard_alerts,
        crate::modules::stats::acknowledge_alert,
        crate::modules::inventory::update_inventory_item,
        crate::modules::inventory::delete_inventory_item,
        crate::modules::inventory::list_low_stock_items,
        crate::modules::inventory::scan_inventory,
        crate::modules::notifications::list_notifications,
        crate::modules::notifications::get_unread_count,
        crate::modules::notifications::get_notification,
        crate::modules::notifications::delete_notification,
        crate::modules::notifications::mark_notification_read,
        crate::modules::notifications::mark_all_notifications_read,
        crate::modules::notifications::delete_read_notifications,

        crate::services::openapi::_doc_bf_api_mobile_inventory_id_get,
        crate::services::openapi::_doc_bf_api_mobile_schedule_events_id_delete,
        crate::services::openapi::_doc_bf_api_mobile_schedule_events_id_put,
        crate::services::openapi::_doc_api_mobile_attendance_clock_in_post,
        crate::services::openapi::_doc_api_mobile_attendance_clock_out_post,
        crate::services::openapi::_doc_api_mobile_attendance_overview_get,
        crate::services::openapi::_doc_api_mobile_dashboard_stats_get,
    ),
    components(schemas(PatrolRecord, ScanRecord, MobileTask)),
    tags(
        (name = "patrol", description = "巡检管理 API"),
        (name = "scan", description = "扫码管理 API"),
        (name = "task", description = "任务管理 API"),
        (name = "device", description = "设备管理 API"),
        (name = "production", description = "生产管理 API"),
        (name = "inventory", description = "库存管理 API"),
        (name = "notification", description = "通知管理 API"),
    ),
    info(
        title = "TOPEMS Mobile API",
        version = "1.0.0",
        description = "TOPEMS 移动端 API - 包含巡检、扫码、任务、生产、库存等功能"
    ),
    servers(
        (url = "http://localhost:8070", description = "本地开发环境"),
    )
)]
pub struct MobileApiDoc;

/// 文档用：GET /api/mobile/inventory/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/api/mobile/inventory/{id}",
    tag = "Mobile",
    responses((status = 200, description = "get /api/mobile/inventory/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_mobile_inventory_id_get() {}

/// 文档用：DELETE /api/mobile/schedule/events/{id}
#[utoipa::path(
    delete,
    // 运行时 require_mobile_write 对 OA 业务写要求 mobile:write（mobile:admin 伞码放行）。
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}",
    tag = "Mobile",
    responses((status = 200, description = "delete /api/mobile/schedule/events/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_mobile_schedule_events_id_delete() {}

/// 文档用：PUT /api/mobile/schedule/events/{id}
#[utoipa::path(
    put,
    // 运行时 require_mobile_write 对 OA 业务写要求 mobile:write（mobile:admin 伞码放行）。
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}",
    tag = "Mobile",
    responses((status = 200, description = "put /api/mobile/schedule/events/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_mobile_schedule_events_id_put() {}

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
#[derive(OpenApi)]
#[openapi(
    components(schemas(PatrolRecord)),
    tags((name = "patrol", description = "巡检管理 API")),
    info(title = "TOPEMS Mobile Patrol API", version = "1.0.0", description = "移动巡检 API")
)]
pub struct PatrolApiDoc;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
#[derive(OpenApi)]
#[openapi(
    components(schemas(ScanRecord)),
    tags((name = "scan", description = "扫码管理 API")),
    info(title = "TOPEMS Mobile Scan API", version = "1.0.0", description = "移动扫码 API")
)]
pub struct ScanApiDoc;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
#[derive(OpenApi)]
#[openapi(
    components(schemas(MobileTask)),
    tags((name = "task", description = "任务管理 API")),
    info(title = "TOPEMS Mobile Task API", version = "1.0.0", description = "移动任务管理 API")
)]
pub struct TaskApiDoc;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
#[derive(OpenApi)]
#[openapi(
    tags((name = "device", description = "设备管理 API")),
    info(title = "TOPEMS Mobile Device API", version = "1.0.0", description = "设备管理 API")
)]
pub struct DeviceApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        // roundtrip verified by JSON comparison
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn patrol_record_openapi_roundtrip() {
        roundtrip(&PatrolRecord {
            id: "1".into(),
            task_id: None,
            user_id: "u1".into(),
            location: None,
            photo_url: None,
            notes: None,
            status: "open".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        });
    }

    #[test]
    fn scan_record_openapi_roundtrip() {
        roundtrip(&ScanRecord {
            id: "1".into(),
            code: "BC".into(),
            code_type: "qrcode".into(),
            user_id: "u1".into(),
            device_id: None,
            result: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        });
    }

    #[test]
    fn mobile_task_openapi_roundtrip() {
        roundtrip(&MobileTask {
            id: "1".into(),
            title: "t".into(),
            description: None,
            task_type: "work".into(),
            assignee_id: None,
            status: "open".into(),
            priority: Some(1),
            due_date: None,
            created_at: "2026-01-01".into(),
            updated_at: None,
        });
    }
}

/// 文档用：POST /api/mobile/attendance/clock-in（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/clock-in",
    tag = "mobile",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_mobile_attendance_clock_in_post() {}

/// 文档用：POST /api/mobile/attendance/clock-out（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/clock-out",
    tag = "mobile",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_mobile_attendance_clock_out_post() {}

/// 文档用：GET /api/mobile/attendance/overview（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/overview",
    tag = "mobile",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_mobile_attendance_overview_get() {}

/// 文档用：GET /api/mobile/dashboard/stats（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/stats",
    tag = "mobile",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_mobile_dashboard_stats_get() {}
