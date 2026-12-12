//! 真实 Communication 服务接入模块（CommunicationRealModule）—— feature flag 控制
//!
//! 将真实 `topems-communication` 服务（lib 形态）作为模块接入统一入口。
//! communication 提供消息通知、即时通讯（IM）、邮件等能力。
//!
//! 由 feature `module-communication` 门控（core 组）。
//!
//! # 前端契约对齐
//! 前端三个子客户端 base 分别为：
//! - notification → `/api/communication/notification`
//! - im           → `/api/communication/im`
//! - mail         → `/api/communication/mail`
//!
//! 因此本模块在 `/api/communication` 下按客户端拆分为三个嵌套子路由，内部路径直接对齐
//! 前端相对路径。crate 已实现的 handler 直接挂载；crate 暂未实现的子域（providers /
//! deliveries / digests / scheduled / groups / topics / preferences / subscriptions /
//! webhooks / push-config 等）使用轻量兜底 `comm_stub` 返回 200 空数据，避免前端契约
//! 裸 404（待上游支持后替换为真实 handler）。

#![cfg(feature = "module-communication")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use topems_communication::{
    im, im_friends, im_groups, im_location, mail, notification, notification_digest,
    notification_group, notification_provider, notification_webhook, web_push,
};
use topems_shared_auth::middleware::require_permission;
use topems_shared_bootstrap::{bootstrap_service_shared, ServiceConfig};
use topems_shared_core::error::Result;
use topems_shared_db::scope::Db;
use topems_shared_service_client::service_client::api::hrm_api::HrmApi;
use topems_shared_service_client::TypedServiceClient;

/// 管理类路由动作门：仅 `communication:admin` 可访问；个人类路由不加此门（auth 即放行）。
/// 与独立部署 `svc/communication/src/main.rs` 的 `admin_only` 同口径、同归类。
fn admin_only<S>(route: axum::routing::MethodRouter<S>) -> axum::routing::MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    route.layer(axum::middleware::from_fn(require_permission(
        "communication:admin",
    )))
}

/// 轻量兜底：crate 尚未实现的通信子域端点（待上游支持）。
/// 返回 200 + 空数据，避免前端契约裸 404；非业务实现。
async fn comm_stub() -> impl axum::response::IntoResponse {
    // 200 + 空数据用于避免前端裸 404，但必须让调用方/巡检能识别"契约未实现"，
    // 否则页面只表现为"没数据"，问题会被长期掩盖。X-Stub 头 + stubbed 字段双标记。
    (
        [(
            axum::http::header::HeaderName::from_static("x-stub"),
            axum::http::HeaderValue::from_static("true"),
        )],
        Json(serde_json::json!({
            "success": true,
            "stubbed": true,
            "message": "communication endpoint pending upstream support",
            "data": null
        })),
    )
}

// ===== 通知子域兜底路径（crate 暂未实现，禁止裸 404） =====
const NOTIF_STUB_GET: &[&str] = &[
    "/notification-templates/{id}/variables",
    "/notification-templates/{id}/versions",
    "/notification/deliveries",
    "/notification/deliveries/batch/{id}",
    "/notification/deliveries/by-channel/{id}",
    "/notification/deliveries/by-user/{id}",
    "/notification/deliveries/failed",
    "/notification/deliveries/stats",
    "/notification/deliveries/{id}",
    "/notification/digests",
    "/notification/digests/summary",
    "/notification/digests/{id}",
    "/notification/digests/{id}/history",
    "/notification/event-types",
    "/notification/groups",
    "/notification/groups/{id}",
    "/notification/groups/{id}/members",
    "/notification/groups/{id}/topics",
    "/notification/my-scheduled",
    "/notification/my-subscriptions",
    "/notification/my-topics",
    "/notification/preferences",
    "/notification/preferences/categories",
    "/notification/preferences/defaults",
    "/notification/preferences/quiet-hours",
    "/notification/provider-types",
    "/notification/providers",
    "/notification/providers/{id}",
    "/notification/scheduled",
    "/notification/scheduled/{id}",
    "/notification/subscriptions",
    "/notification/subscriptions/{id}",
    "/notification/topics",
    "/notification/topics/{id}",
    "/notification/webhooks",
    "/notification/webhooks/events/{id}/deliveries",
    "/notification/webhooks/{id}",
    "/notification/webhooks/{id}/events",
    "/notifications/bulk-progress/{id}",
    "/notifications/health/detailed",
    "/push-config/channels",
    "/push-config/preferences",
];
const NOTIF_STUB_POST: &[&str] = &[
    "/notification-templates/{id}/clone",
    "/notification-templates/{id}/test",
    "/notification/batch-subscribe",
    "/notification/deliveries/retry-all",
    "/notification/deliveries/{id}/retry",
    "/notification/digests",
    "/notification/digests/{id}/send",
    "/notification/groups",
    "/notification/groups/{id}/broadcast",
    "/notification/groups/{id}/members",
    "/notification/preferences/global-mute",
    "/notification/preferences/reset",
    "/notification/providers",
    "/notification/providers/{id}/test",
    "/notification/scheduled",
    "/notification/scheduled/{id}/cancel",
    "/notification/scheduled/{id}/send",
    "/notification/subscriptions",
    "/notification/subscriptions/{id}/pause",
    "/notification/subscriptions/{id}/resume",
    "/notification/topics",
    "/notification/topics/{id}/subscribe",
    "/notification/webhooks",
    "/notification/webhooks/{id}/disable",
    "/notification/webhooks/{id}/enable",
    "/notification/webhooks/{id}/rotate-secret",
    "/notification/webhooks/{id}/test",
    "/notify/broadcast-with-template",
    "/push-config/channels",
];
const NOTIF_STUB_PUT: &[&str] = &[
    "/notification-templates/{id}/status",
    "/notification/digests/{id}",
    "/notification/groups/{id}",
    "/notification/groups/{id}/members/{sub}",
    "/notification/preferences",
    "/notification/preferences/categories/{id}",
    "/notification/preferences/quiet-hours",
    "/notification/providers/{id}",
    "/notification/scheduled/{id}",
    "/notification/subscriptions/{id}",
    "/notification/topics/{id}",
    "/notification/webhooks/{id}",
    "/push-config",
    "/push-config/channels/{id}",
    "/push-config/channels/{id}/disable",
    "/push-config/channels/{id}/enable",
    "/push-config/preferences",
    "/push-config/quiet-hours",
];
const NOTIF_STUB_DELETE: &[&str] = &[
    "/notification/batch-unsubscribe",
    "/notification/deliveries/{id}",
    "/notification/digests/{id}",
    "/notification/groups/{id}",
    "/notification/groups/{id}/members/{sub}",
    "/notification/preferences/global-mute",
    "/notification/providers/{id}",
    "/notification/scheduled/{id}",
    "/notification/subscriptions/event",
    "/notification/subscriptions/{id}",
    "/notification/topics/{id}",
    "/notification/topics/{id}/subscribe",
    "/notification/webhooks/{id}",
    "/push-config/channels/{id}",
    "/push-config/quiet-hours",
];

// ===== IM 子域兜底路径 =====
const IM_STUB_GET: &[&str] = &["/contact-groups/{id}", "/health"];
const IM_STUB_POST: &[&str] = &[
    "/contact-groups/{id}",
    "/contact-groups/{id}/{sub}/members",
    "/contacts/{id}",
    "/files/upload",
    "/notifications",
];
const IM_STUB_PUT: &[&str] = &[
    "/contact-groups/{id}/{sub}",
    "/contacts/{id}/{sub}/accept",
    "/contacts/{id}/{sub}/reject",
    "/messages/{id}/read",
    "/notifications/{id}/read",
    "/notifications/{id}/read-all",
    "/rooms/{id}/unmute",
    "/rooms/{id}/unpin",
];
const IM_STUB_DELETE: &[&str] = &[
    "/contact-groups/{id}/{sub}",
    "/contact-groups/{id}/{sub}/members/{extra}",
    "/contacts/{id}/{sub}",
    "/rooms/{id}/members/{sub}",
];

// ===== 邮件子域兜底路径 =====
const MAIL_STUB_GET: &[&str] = &[];

/// 真实 Communication 模块：持有完整业务路由
pub struct CommunicationRealModule {
    routes: Router,
    db: Db,
}

impl CommunicationRealModule {
    /// 异步构建真实 Communication 模块
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-communication",
            port: 8093,
            port_env_var: Some("COMMUNICATION_PORT"),
            max_db_connections: 10,
            // 好友申请发起/接受等写操作在事务提交后发布 PortalNotificationPublished，
            // 供 unified-core WS 桥实时投递；与 hrm/erp/crm 等业务写模块一致启用。
            enable_events: true,
            enable_rls: true,
            enable_request_context: false,
            api_prefix: "/api/communication",
            legacy_prefixes: &[],
            init_telemetry: false,
        };

        let ctx = bootstrap_service_shared(&config).await?;
        topems_shared_db::database::probe_connection(&ctx.db).await?;
        // 模块 schema 作用域由事务级 search_path 提供（communication, public）
        let db = Db::new(ctx.db.clone(), "communication, public");

        // ===== 通知子路由（前端 base /api/communication/notification） =====
        // 独立 communication 服务已实现、BFF 嵌入模式漏挂的分组/摘要/Webhook/服务商路由。
        // 路径相对 /notification；写操作沿用独立服务的租户内 handler 鉴权口径。
        let notification_extra_router = Router::new()
            // 分组与话题
            .route("/groups", get(notification_group::list_groups))
            .route("/groups", post(notification_group::create_group))
            .route("/groups/{id}", get(notification_group::get_group))
            .route(
                "/groups/{id}",
                put(notification_group::update_group).delete(notification_group::delete_group),
            )
            .route(
                "/groups/{id}/members",
                get(notification_group::list_group_members),
            )
            .route(
                "/groups/{id}/members",
                post(notification_group::add_group_members),
            )
            .route(
                "/groups/{id}/members/{user_id}",
                put(notification_group::set_group_member_role)
                    .delete(notification_group::remove_group_member),
            )
            .route(
                "/groups/{id}/topics",
                get(notification_group::list_group_topics),
            )
            .route(
                "/groups/{id}/broadcast",
                post(notification_group::broadcast_to_group),
            )
            .route("/topics", get(notification_group::list_topics))
            .route("/topics", post(notification_group::create_topic))
            .route("/topics/{id}", get(notification_group::get_topic))
            .route(
                "/topics/{id}",
                put(notification_group::update_topic).delete(notification_group::delete_topic),
            )
            .route(
                "/topics/{id}/subscribe",
                post(notification_group::subscribe_topic)
                    .delete(notification_group::unsubscribe_topic),
            )
            .route("/my-topics", get(notification_group::list_my_topics))
            // 摘要与定时发送
            .route("/digests", get(notification_digest::list_digests))
            .route("/digests", post(notification_digest::create_digest))
            .route(
                "/digests/summary",
                get(notification_digest::summary_digests),
            )
            .route("/digests/{id}", get(notification_digest::get_digest))
            .route(
                "/digests/{id}",
                put(notification_digest::update_digest).delete(notification_digest::delete_digest),
            )
            .route(
                "/digests/{id}/history",
                get(notification_digest::digest_history),
            )
            .route("/digests/{id}/send", post(notification_digest::send_digest))
            .route("/scheduled", get(notification_digest::list_scheduled))
            .route("/scheduled", post(notification_digest::create_scheduled))
            .route("/my-scheduled", get(notification_digest::my_scheduled))
            .route("/scheduled/{id}", get(notification_digest::get_scheduled))
            .route(
                "/scheduled/{id}",
                put(notification_digest::update_scheduled)
                    .delete(notification_digest::delete_scheduled),
            )
            .route(
                "/scheduled/{id}/cancel",
                post(notification_digest::cancel_scheduled),
            )
            .route(
                "/scheduled/{id}/send",
                post(notification_digest::send_scheduled),
            )
            // Webhook
            .route("/webhooks", get(notification_webhook::list_webhooks))
            .route("/webhooks", post(notification_webhook::create_webhook))
            .route("/webhooks/{id}", get(notification_webhook::get_webhook))
            .route(
                "/webhooks/{id}",
                put(notification_webhook::update_webhook)
                    .delete(notification_webhook::delete_webhook),
            )
            .route(
                "/webhooks/{id}/events",
                get(notification_webhook::list_webhook_events),
            )
            .route(
                "/webhooks/events/{event_id}/deliveries",
                get(notification_webhook::list_event_deliveries),
            )
            .route(
                "/webhooks/{id}/test",
                post(notification_webhook::test_webhook),
            )
            .route(
                "/webhooks/{id}/enable",
                post(notification_webhook::enable_webhook),
            )
            .route(
                "/webhooks/{id}/disable",
                post(notification_webhook::disable_webhook),
            )
            .route(
                "/webhooks/{id}/rotate-secret",
                post(notification_webhook::rotate_webhook_secret),
            )
            // 服务商
            .route(
                "/provider-types",
                get(notification_provider::provider_types),
            )
            .route("/providers", get(notification_provider::list_providers))
            .route("/providers", post(notification_provider::create_provider))
            .route("/providers/{id}", get(notification_provider::get_provider))
            .route(
                "/providers/{id}",
                put(notification_provider::update_provider)
                    .delete(notification_provider::delete_provider),
            );

        let notification_router = {
            let mut r = Router::new()
                // --- 通知列表 / 详情 / 归档（前端相对路径 /notifications/*） ---
                .route("/notifications", get(notification::get_notifications))
                .route(
                    "/notifications",
                    admin_only(post(notification::create_notification)),
                )
                .route(
                    "/notifications",
                    delete(notification::delete_all_notifications),
                )
                .route(
                    "/notifications/unread-count",
                    get(notification::get_unread_count),
                )
                .route(
                    "/notifications/unread",
                    get(notification::get_unread_notifications),
                )
                .route("/notifications/{id}", get(notification::get_notification))
                .route("/notifications/{id}", put(notification::mark_as_read))
                .route(
                    "/notifications/{id}",
                    delete(notification::delete_notification),
                )
                .route(
                    "/notifications/read-all",
                    put(notification::mark_all_as_read_rest),
                )
                // 移动端「清空已读」：独立部署与单体必须同挂，否则内嵌 mobile 的
                // 代理调用会落到 404（客户端打到 MONOLITH_SERVICE_URL 自身）。
                .route(
                    "/notifications/read",
                    delete(notification::delete_read_notifications),
                )
                .route(
                    "/notifications/{id}/unread",
                    put(notification::mark_as_unread),
                )
                .route(
                    "/notifications/{id}/archive",
                    post(notification::archive_notification),
                )
                .route(
                    "/notifications/{id}/unarchive",
                    post(notification::unarchive_notification),
                )
                .route(
                    "/notifications/bulk-read",
                    post(notification::bulk_mark_read),
                )
                .route(
                    "/notifications/bulk-unread",
                    post(notification::bulk_mark_unread),
                )
                .route(
                    "/notifications/bulk-read-by-condition",
                    post(notification::bulk_read_by_condition),
                )
                .route(
                    "/notifications/bulk-delete-by-condition",
                    post(notification::bulk_delete_by_condition),
                )
                .route(
                    "/notifications/bulk-archive",
                    post(notification::bulk_archive),
                )
                .route(
                    "/notifications/bulk-unarchive",
                    post(notification::bulk_unarchive),
                )
                .route(
                    "/notifications/bulk-delete-all",
                    post(notification::delete_all_notifications),
                )
                .route(
                    "/notification-templates/batch-status",
                    admin_only(put(notification::batch_update_template_status)),
                )
                .route("/preferences", get(notification::get_preferences))
                .route("/preferences", put(notification::update_preferences))
                .route(
                    "/preferences/categories",
                    get(notification::get_category_preferences),
                )
                .route(
                    "/preferences/categories/{category}",
                    put(notification::update_category_preference),
                )
                .route(
                    "/preferences/global-mute",
                    post(notification::set_global_mute),
                )
                .route(
                    "/preferences/global-mute",
                    delete(notification::cancel_global_mute),
                )
                .route(
                    "/preferences/quiet-hours",
                    get(notification::get_quiet_hours),
                )
                .route(
                    "/preferences/quiet-hours",
                    put(notification::update_quiet_hours),
                )
                .route("/preferences/reset", post(notification::reset_preferences))
                .route(
                    "/preferences/defaults",
                    get(notification::get_default_preferences),
                )
                .route("/subscriptions", get(notification::list_subscriptions))
                .route("/subscriptions", post(notification::create_subscription))
                .route("/subscriptions/{id}", get(notification::get_subscription))
                .route(
                    "/subscriptions/{id}",
                    put(notification::update_subscription),
                )
                .route(
                    "/subscriptions/{id}",
                    delete(notification::delete_subscription),
                )
                .route(
                    "/subscriptions/{id}/pause",
                    post(notification::pause_subscription),
                )
                .route(
                    "/subscriptions/{id}/resume",
                    post(notification::resume_subscription),
                )
                .route("/my-subscriptions", get(notification::my_subscriptions))
                .route("/batch-subscribe", post(notification::batch_subscribe))
                .route(
                    "/batch-unsubscribe",
                    delete(notification::batch_unsubscribe),
                )
                .route(
                    "/subscriptions/event",
                    delete(notification::unsubscribe_event),
                )
                .route("/event-types", get(notification::list_event_types))
                .route("/deliveries", get(notification::list_deliveries))
                .route("/deliveries/{id}", get(notification::get_delivery))
                .route("/deliveries/{id}", delete(notification::delete_delivery))
                .route("/deliveries/{id}/retry", post(notification::retry_delivery))
                .route(
                    "/deliveries/batch/{batchId}",
                    get(notification::list_batch_deliveries),
                )
                .route(
                    "/deliveries/by-user/{userId}",
                    admin_only(get(notification::list_user_deliveries)),
                )
                .route("/deliveries/stats", get(notification::delivery_stats))
                .route(
                    "/deliveries/failed",
                    get(notification::list_failed_deliveries),
                )
                .route(
                    "/deliveries/retry-all",
                    post(notification::retry_all_failed),
                )
                .route(
                    "/deliveries/by-channel/{channel}",
                    get(notification::list_channel_deliveries),
                )
                .route(
                    "/notifications/bulk-delete",
                    delete(notification::bulk_delete),
                )
                .route(
                    "/notifications/stats/me",
                    get(notification::get_notification_stats),
                )
                .route(
                    "/notifications/archived",
                    get(notification::list_archived_notifications),
                )
                // 归档策略/归档任务属租户级配置 → 管理类
                .route(
                    "/notifications/archive/config",
                    admin_only(get(notification::get_archive_config)),
                )
                .route(
                    "/notifications/archive/config",
                    admin_only(put(notification::update_archive_config)),
                )
                .route(
                    "/notifications/archive/run",
                    admin_only(post(notification::run_auto_archive)),
                )
                // --- 主动通知动作（前端相对路径 /notify/*） ---
                .route("/notify/list", get(notification::list_notifications))
                // 主动推送 / 群发 → 管理类
                .route(
                    "/notify/send",
                    admin_only(post(notification::send_notification)),
                )
                .route(
                    "/notify/broadcast",
                    admin_only(post(notification::broadcast_notification)),
                )
                .route("/notify/read-all", post(notification::mark_all_as_read))
                .route("/notify/{id}/read", post(notification::mark_as_read))
                // --- 通知模板（前端相对路径 /notification-templates/*） ---
                // 模板属配置类 → 管理类
                .route(
                    "/notification-templates",
                    admin_only(get(notification::list_templates)),
                )
                .route(
                    "/notification-templates",
                    admin_only(post(notification::create_template)),
                )
                .route(
                    "/notification-templates/{id}",
                    admin_only(get(notification::get_template)),
                )
                .route(
                    "/notification-templates/{id}",
                    admin_only(put(notification::update_template)),
                )
                .route(
                    "/notification-templates/{id}",
                    admin_only(delete(notification::delete_template)),
                )
                .route(
                    "/notification-templates/{id}/render",
                    admin_only(post(notification::render_template)),
                )
                // --- 通知渠道（前端相对路径 /channels/*，本 router 已挂在 /notification 下） ---
                // 渠道属配置类 → 管理类
                .route("/channels", admin_only(get(notification::list_channels)))
                .route("/channels", admin_only(post(notification::create_channel)))
                .route("/channels/{id}", admin_only(get(notification::get_channel)))
                .route(
                    "/channels/{id}",
                    admin_only(put(notification::update_channel)),
                )
                .route(
                    "/channels/{id}",
                    admin_only(delete(notification::delete_channel)),
                )
                .route(
                    "/channels/{id}/test",
                    admin_only(post(notification::test_channel)),
                )
                .route(
                    "/channels/{id}/metrics",
                    admin_only(get(notification::get_channel_metrics)),
                )
                .merge(notification_extra_router);
            // --- Web Push 真实链路（B416）：配置 / 订阅 / 真投递 ---
            r = r.route("/push-config", get(web_push::get_push_config));
            r = r.route(
                "/push-config/subscriptions",
                get(web_push::list_push_subscriptions).post(web_push::subscribe_push),
            );
            r = r.route(
                "/push-config/subscriptions",
                delete(web_push::unsubscribe_push),
            );
            r = r.route("/push-config/test", post(web_push::test_push));
            // push-config 渠道详情 GET：此前只挂了 PUT/DELETE 桩，GET 缺路由
            // （线上 OPTIONS Allow 只有 delete/put）。真 handler 在 communication crate。
            r = r.route("/push-config/channels/{id}", get(notification::get_channel));
            for p in NOTIF_STUB_GET {
                r = r.route(p, get(comm_stub));
            }
            for p in NOTIF_STUB_POST {
                r = r.route(p, post(comm_stub));
            }
            for p in NOTIF_STUB_PUT {
                r = r.route(p, put(comm_stub));
            }
            for p in NOTIF_STUB_DELETE {
                r = r.route(p, delete(comm_stub));
            }
            r.with_state(db.clone())
        };

        // HRM 企业只读目录客户端：与独立 communication main.rs 同口径，启动期构造一次。
        // 生产 HRM_SERVICE_URL=http://localhost:8099（单体自调用）；构造失败为 None，
        // contacts/好友列表等目录端点在 handler 内返回 503，不阻断消息/通知主链路。
        // 运行时由 im_directory 按请求复制为携带用户 Bearer/租户头的身份客户端。
        let hrm_directory_client = TypedServiceClient::<HrmApi>::from_env_default().ok();

        // ===== IM 子路由（前端 base /api/communication/im） =====
        let im_router = {
            let mut r = Router::new()
                .route("/rooms", get(im::list_rooms))
                .route("/rooms", post(im::create_room))
                // 静态段必须在 {id} 之前可命中：axum 静态优先，但需显式注册
                .route("/rooms/search", get(im::search_rooms))
                .route("/rooms/{id}", get(im::get_room))
                .route("/rooms/{id}", put(im::update_room))
                .route("/rooms/{id}", delete(im::delete_room))
                .route("/rooms/{id}/messages", get(im::get_messages))
                .route("/rooms/{id}/messages", post(im::send_message))
                .route("/rooms/{id}/messages/search", get(im::search_messages))
                .route("/rooms/{id}/members", get(im::list_members))
                .route("/rooms/{id}/members", post(im::add_member))
                .route("/rooms/{id}/members", delete(im::remove_member))
                .route("/rooms/{id}/mute", post(im::mute_room))
                .route("/rooms/{id}/mute", put(im::mute_room))
                .route("/rooms/{id}/pin", post(im::pin_message))
                .route("/rooms/{id}/pin", put(im::pin_message))
                .route("/messages/{id}", put(im::update_message))
                .route("/messages/{id}", delete(im::delete_message))
                .route("/contacts", get(im::list_contacts))
                .route("/contacts", post(im::add_contact))
                // 与独立部署 svc/communication/src/main.rs 的 /im/contacts/{id} 对齐：
                // GET 详情 / PUT 更新备注等 / DELETE 解除好友（软删双向）。
                .route(
                    "/contacts/{id}",
                    get(im::get_contact)
                        .put(im::update_contact)
                        .delete(im::remove_contact),
                )
                // 好友关系 / 好友申请（B4）：与独立部署 svc/communication/src/main.rs
                // 的 im_routes 对齐。pending-count 为静态段，需与 {id} 子路径共存；
                // 本聚合层没有 /friend-requests/{id} 的 GET，accept/reject 为独立子路径。
                .route("/friends", get(im_friends::list_friends))
                .route("/friend-requests", get(im_friends::list_friend_requests))
                .route(
                    "/friend-requests/pending-count",
                    get(im_friends::pending_request_count),
                )
                .route(
                    "/friend-requests/{id}/accept",
                    post(im_friends::accept_friend_request),
                )
                .route(
                    "/friend-requests/{id}/reject",
                    post(im_friends::reject_friend_request),
                )
                .route("/contact-groups", get(im_groups::list_groups))
                .route("/contact-groups", post(im_groups::create_group))
                .route("/contact-groups/{id}", put(im_groups::update_group))
                .route("/contact-groups/{id}", delete(im_groups::delete_group))
                .route(
                    "/contact-groups/{id}/members",
                    post(im_groups::add_group_members),
                )
                .route(
                    "/contact-groups/{id}/members/{friend_user_id}",
                    delete(im_groups::remove_group_member),
                )
                .route("/online-status/{id}", get(im::get_online_status))
                .route("/notifications/{id}", get(im::list_im_notifications))
                .route("/project-groups", get(im::list_project_groups))
                .route("/project-groups", post(im::create_project_group))
                // --- 会话已读回执（后端 handler 已存在，统一模块补挂） ---
                .route("/rooms/{id}/read", post(im::mark_messages_read))
                // --- 位置消息 / 地理围栏 / POI 统一搜索（im_location，前缀对齐独立 main.rs：/im/*） ---
                .route("/locations/geofences", get(im_location::list_geofences))
                .route(
                    "/locations/rooms/{chat_id}/messages",
                    get(im_location::list_location_messages),
                )
                .route(
                    "/locations/message",
                    post(im_location::send_location_message),
                )
                .route("/pois/search", post(im_location::unified_search_pois));
            for p in IM_STUB_GET {
                r = r.route(p, get(comm_stub));
            }
            for p in IM_STUB_POST {
                r = r.route(p, post(comm_stub));
            }
            for p in IM_STUB_PUT {
                r = r.route(p, put(comm_stub));
            }
            for p in IM_STUB_DELETE {
                r = r.route(p, delete(comm_stub));
            }
            r.with_state(db.clone())
        };

        // ===== 邮件子路由（前端 base /api/communication/mail） =====
        let mail_router = {
            let mut r = Router::new()
                .route("/health", get(mail::mail_health))
                .route("/emails", get(mail::list_emails).post(mail::send_email))
                // 前端 api/mail 调 DELETE /emails/{id} 与 POST /emails/resend，
                // handler 早已实现（delete_email / resend_emails），此前只是没挂路由 → 405
                .route(
                    "/emails/{id}",
                    get(mail::get_email).delete(mail::delete_email),
                )
                .route("/emails/resend", post(mail::resend_emails))
                .route("/emails/{id}/read", post(mail::mark_as_read))
                .route("/emails/stats", get(mail::get_stats));
            for p in MAIL_STUB_GET {
                r = r.route(p, get(comm_stub));
            }
            r.with_state(db.clone())
        };

        // 公开路由
        let public_routes =
            Router::new().route("/health", get(|| async { "Communication Service OK" }));

        // 按前端客户端 base 嵌套：/api/communication/{notification,im,mail}/*
        let protected_routes = Router::new()
            .nest("/notification", notification_router)
            .nest("/im", im_router)
            .nest("/mail", mail_router)
            .layer(axum::middleware::from_fn_with_state(
                ctx.db.clone(),
                topems_shared_auth::tenant_middleware(),
            ))
            // 事件发布器经 Extension 下发（State 仍为 Db）；enable_events=true，
            // 好友申请发起/接受等 handler 在事务提交后发布实时通知事件。
            // 若 Redis 初始化失败，bootstrap 仅告警并返回 None，handler 静默跳过事件发布，
            // 但站内通知仍由业务事务直写 core_notifications（best-effort，不影响 REST/轮询）。
            .layer(axum::Extension(ctx.event_publisher.clone()))
            // HRM 目录客户端经 Extension 下发（None 时目录端点返回 503）。
            .layer(axum::Extension(hrm_directory_client))
            .with_state(db.clone());
        let routes = axum::Router::new()
            .nest(config.api_prefix, public_routes.merge(protected_routes))
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        Ok(Self { routes, db })
    }
}

#[async_trait::async_trait]
impl Module for CommunicationRealModule {
    fn name(&self) -> &'static str {
        "communication"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Core
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let db_healthy = self.db.check_health().await.is_ok();

        if db_healthy {
            ModuleHealth::healthy(self.name(), self.group())
        } else {
            ModuleHealth::unhealthy(self.name(), self.group(), "database disconnected")
        }
    }
}
