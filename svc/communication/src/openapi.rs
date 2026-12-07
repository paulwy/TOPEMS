//! TOPEMS Communication（通知/即时通讯渠道）最小 OpenAPI 文档骨架
//!
//! V71 A1 仅需提取合法的 openapi 3.x JSON，paths/schemas 后续在 V71.5 补充。
use utoipa::OpenApi;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// （health_handler 定义在 main.rs，lib 无法直接引用，仅用于生成 OpenAPI spec，
//   运行期不会被调用）
// =============================================================================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/health",
    tag = "communication",
    responses((status = 200, description = "OK")),
)]
fn _health() {}
#[derive(OpenApi)]
#[openapi(
    paths(
        // notification groups / topics（2026-12-08 补实现）
        crate::notification_template_extra::test_template,
        crate::notification_template_extra::template_versions,
        crate::notification_template_extra::template_variables,
        crate::notification_template_extra::clone_template,
        crate::notification_template_extra::set_template_status,
        crate::notification_push_config::get_push_preferences,
        crate::notification_push_config::put_push_preferences,
        crate::notification_push_config::put_quiet_hours,
        crate::notification_push_config::delete_quiet_hours,
        crate::notification_push_config::enable_push_channel,
        crate::notification_push_config::disable_push_channel,
        crate::notification_provider::provider_types,
        crate::notification_provider::list_providers,
        crate::notification_provider::get_provider,
        crate::notification_provider::create_provider,
        crate::notification_provider::update_provider,
        crate::notification_provider::delete_provider,
        crate::notification_webhook::list_webhooks,
        crate::notification_webhook::create_webhook,
        crate::notification_webhook::get_webhook,
        crate::notification_webhook::update_webhook,
        crate::notification_webhook::delete_webhook,
        crate::notification_webhook::enable_webhook,
        crate::notification_webhook::disable_webhook,
        crate::notification_webhook::rotate_webhook_secret,
        crate::notification_webhook::list_webhook_events,
        crate::notification_webhook::list_event_deliveries,
        crate::notification_webhook::test_webhook,
        crate::notification_batch::broadcast_with_template,
        crate::notification_batch::bulk_progress,
        crate::notification_batch::health_detailed,
        crate::notification_digest::list_digests,
        crate::notification_digest::summary_digests,
        crate::notification_digest::create_digest,
        crate::notification_digest::get_digest,
        crate::notification_digest::update_digest,
        crate::notification_digest::delete_digest,
        crate::notification_digest::digest_history,
        crate::notification_digest::send_digest,
        crate::notification_digest::list_scheduled,
        crate::notification_digest::my_scheduled,
        crate::notification_digest::create_scheduled,
        crate::notification_digest::get_scheduled,
        crate::notification_digest::update_scheduled,
        crate::notification_digest::delete_scheduled,
        crate::notification_digest::cancel_scheduled,
        crate::notification_digest::send_scheduled,
        crate::notification_group::list_groups,
        crate::notification_group::create_group,
        crate::notification_group::get_group,
        crate::notification_group::update_group,
        crate::notification_group::delete_group,
        crate::notification_group::list_group_members,
        crate::notification_group::add_group_members,
        crate::notification_group::remove_group_member,
        crate::notification_group::set_group_member_role,
        crate::notification_group::broadcast_to_group,
        crate::notification_group::list_topics,
        crate::notification_group::get_topic,
        crate::notification_group::create_topic,
        crate::notification_group::update_topic,
        crate::notification_group::delete_topic,
        crate::notification_group::subscribe_topic,
        crate::notification_group::unsubscribe_topic,
        crate::notification_group::list_my_topics,
        crate::notification_group::list_group_topics,
        // backfill: 路由已挂、此前未登记
        crate::im::create_project_group,
        crate::im::delete_message,
        crate::im::get_contact,
        crate::im::get_online_status,
        crate::im::list_contact_groups,
        crate::im::list_im_notifications,
        crate::im::list_project_groups,
        crate::im::mark_messages_read,
        crate::im::mute_room,
        crate::im::pin_message,
        crate::im::search_messages,
        crate::im::update_message,
        crate::im_location::list_geofences,
        crate::im_location::send_location_message,
        crate::im_location::unified_search_pois,
        crate::web_push::get_push_config,
        crate::web_push::list_push_subscriptions,
        crate::web_push::subscribe_push,
        crate::web_push::test_push,
        crate::web_push::unsubscribe_push,
        crate::notification::batch_subscribe,
        crate::notification::batch_unsubscribe,
        crate::notification::batch_update_template_status,
        crate::notification::bulk_archive,
        crate::notification::bulk_delete_by_condition,
        crate::notification::bulk_mark_unread,
        crate::notification::bulk_read_by_condition,
        crate::notification::bulk_unarchive,
        crate::notification::cancel_global_mute,
        crate::notification::create_subscription,
        crate::notification::delete_delivery,
        crate::notification::delete_subscription,
        crate::notification::delivery_stats,
        crate::notification::get_category_preferences,
        crate::notification::get_default_preferences,
        crate::notification::get_delivery,
        crate::notification::get_preferences,
        crate::notification::get_quiet_hours,
        crate::notification::get_subscription,
        crate::notification::get_template,
        crate::notification::list_batch_deliveries,
        crate::notification::list_channel_deliveries,
        crate::notification::list_deliveries,
        crate::notification::list_event_types,
        crate::notification::list_failed_deliveries,
        crate::notification::list_subscriptions,
        crate::notification::list_user_deliveries,
        crate::notification::my_subscriptions,
        crate::notification::pause_subscription,
        crate::notification::render_template,
        crate::notification::reset_preferences,
        crate::notification::resume_subscription,
        crate::notification::retry_all_failed,
        crate::notification::retry_delivery,
        crate::notification::set_global_mute,
        crate::notification::unsubscribe_event,
        crate::notification::update_category_preference,
        crate::notification::update_preferences,
        crate::notification::update_quiet_hours,
        crate::notification::update_subscription,
        crate::notification::update_template,
        crate::notification::send_notification,
        crate::notification::create_notification,
        crate::notification::list_notifications,
        crate::notification::get_notifications,
        crate::notification::get_notification,
        crate::notification::mark_as_read,
        crate::notification::delete_notification,
        crate::im::list_rooms,
        crate::im::create_room,
        crate::mail::list_emails,
        crate::mail::send_email,
        crate::mail::get_email,
        crate::mail::delete_email,
        crate::mail::mark_as_read,
        crate::notification::get_unread_count,
        crate::notification::mark_all_as_read_rest,
        crate::mail::get_stats,
        crate::mail::resend_emails,
        crate::im::get_room,
        crate::im::get_messages,
        crate::im::list_members,
        crate::im::search_rooms,
        crate::im::list_contacts,
        crate::im::update_room,
        crate::im::delete_room,
        crate::im::send_message,
        crate::im::add_member,
        crate::im::remove_member,
        crate::im::add_contact,
        crate::notification::get_unread_notifications,
        crate::notification::get_notification_stats,
        crate::notification::list_archived_notifications,
        crate::notification::get_archive_config,
        crate::notification::list_templates,
        crate::notification::list_channels,
        crate::notification::get_channel,
        crate::notification::get_channel_metrics,
        crate::notification::broadcast_notification,
        crate::notification::mark_all_as_read,
        crate::notification::mark_as_unread,
        crate::notification::bulk_mark_read,
        crate::notification::bulk_delete,
        crate::notification::archive_notification,
        crate::notification::unarchive_notification,
        crate::notification::delete_all_notifications,
        crate::notification::update_archive_config,
        crate::notification::run_auto_archive,
        crate::notification::create_template,
        crate::notification::delete_template,
        crate::notification::create_channel,
        crate::notification::update_channel,
        crate::notification::delete_channel,
        crate::notification::test_channel,
        _doc_communication_im_contact_groups_id_delete,
        _doc_communication_im_contacts_id_delete,
        _doc_communication_im_contact_groups_post,
        _doc_communication_im_contact_groups_id_put,
        _doc_communication_im_contacts_id_put,
        crate::mail::mail_health,
        crate::openapi::_doc_api_communication_notification_notification_channels_get,
        crate::openapi::_doc_api_communication_notification_notification_channels_post,
        crate::openapi::_doc_api_communication_notification_notification_channels_id_get,
        crate::openapi::_doc_api_communication_notification_notification_channels_id_delete,
        crate::openapi::_doc_api_communication_notification_notification_channels_id_put,
        crate::openapi::_doc_api_communication_notification_notifications_bulk_delete_all_post,
        crate::openapi::_doc_api_communication_notification_notify_id_read_post,
),
    tags(
        (name = "notification", description = "站内通知消息 API"),
        (name = "location", description = "位置消息与地理围栏 API"),
        (name = "email",        description = "邮件发送渠道 API"),
        (name = "sms",          description = "短信发送渠道 API"),
        (name = "wechat",       description = "企业微信/钉钉 IM 渠道 API")
    ),
    info(
        title       = "TOPEMS Communication API",
        version     = "1.0.0",
        description = "通讯渠道网关服务 API - 包含邮件、短信、IM、站内消息等多渠道发送能力"
    )
)]
// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// （health_handler 定义在 main.rs，lib 无法直接引用，仅用于生成 OpenAPI spec，
//   运行期不会被调用）
pub struct CommunicationApiDoc;

/// 文档用：DELETE /api/communication/im/contact-groups/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups/{id}",
    tag = "communication",
    responses((status = 200, description = "delete /api/communication/im/contact-groups/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_communication_im_contact_groups_id_delete() {}

/// 文档用：DELETE /api/communication/im/contacts/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contacts/{id}",
    tag = "communication",
    responses((status = 200, description = "delete /api/communication/im/contacts/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_communication_im_contacts_id_delete() {}

/// 文档用：POST /api/communication/im/contact-groups
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups",
    tag = "communication",
    responses((status = 200, description = "post /api/communication/im/contact-groups"), (status = 500, description = "服务内部错误")),
)]
fn _doc_communication_im_contact_groups_post() {}

/// 文档用：PUT /api/communication/im/contact-groups/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups/{id}",
    tag = "communication",
    responses((status = 200, description = "put /api/communication/im/contact-groups/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_communication_im_contact_groups_id_put() {}

/// 文档用：PUT /api/communication/im/contacts/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contacts/{id}",
    tag = "communication",
    responses((status = 200, description = "put /api/communication/im/contacts/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_communication_im_contacts_id_put() {}

#[cfg(test)]
mod tests {
    use super::*;
    use utoipa::OpenApi;

    #[test]
    fn test_openapi_generates_valid_document() {
        let doc = CommunicationApiDoc::openapi();
        let json = serde_json::to_value(&doc).expect("openapi must serialize");
        assert_eq!(json["openapi"], "3.1.0");
        assert_eq!(json["info"]["title"], "TOPEMS Communication API");
        assert_eq!(json["info"]["version"], "1.0.0");
    }

    #[test]
    fn test_openapi_contains_expected_tags() {
        let doc = CommunicationApiDoc::openapi();
        let json = serde_json::to_value(&doc).unwrap();
        let tags = json["tags"].as_array().expect("tags should be array");
        let names: Vec<&str> = tags
            .iter()
            .map(|t| t["name"].as_str().unwrap_or_default())
            .collect();
        assert!(names.contains(&"notification"));
        assert!(names.contains(&"email"));
        assert!(names.contains(&"sms"));
        assert!(names.contains(&"wechat"));
    }

    #[test]
    fn test_openapi_contains_notification_and_mail_paths() {
        let doc = CommunicationApiDoc::openapi();
        let json = serde_json::to_value(&doc).unwrap();
        let paths = json["paths"].as_object().expect("paths should be object");
        assert!(paths.contains_key("/notification/notify/send"));
        assert!(paths.contains_key("/notification/notifications"));
        assert!(paths.contains_key("/mail/emails"));
        assert!(paths.contains_key("/im/rooms"));
    }

    #[test]
    fn test_openapi_info_description_present() {
        let doc = CommunicationApiDoc::openapi();
        let json = serde_json::to_value(&doc).unwrap();
        let desc = json["info"]["description"].as_str().unwrap_or_default();
        assert!(desc.contains("通讯渠道"));
    }
}

/// 文档用：GET /api/communication/notification/notification/channels（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification/channels",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notification_channels_get() {}

/// 文档用：POST /api/communication/notification/notification/channels（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification/channels",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notification_channels_post() {}

/// 文档用：GET /api/communication/notification/notification/channels/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification/channels/{id}",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notification_channels_id_get() {}

/// 文档用：DELETE /api/communication/notification/notification/channels/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification/channels/{id}",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notification_channels_id_delete() {}

/// 文档用：PUT /api/communication/notification/notification/channels/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification/channels/{id}",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notification_channels_id_put() {}

/// 文档用：POST /api/communication/notification/notifications/bulk-delete-all（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notifications/bulk-delete-all",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notifications_bulk_delete_all_post() {}

/// 文档用：POST /api/communication/notification/notify/{id}/read（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notify/{id}/read",
    tag = "communication",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_communication_notification_notify_id_read_post() {}
