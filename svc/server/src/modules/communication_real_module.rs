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
//! 前端相对路径。crate 已实现的 handler 直接挂载；crate 暂未实现的子域（digests / groups /
//! topics / providers / scheduled / webhooks / 模板扩展 / push-config 渠道偏好 / IM 通讯录等）
//! 按子域分组返回 **501 + 中文阻塞点**（`ApiResponse` 的 `not_implemented` 构造器），并在
//! `docs/api/501-decisions.json` 登记。不再用 200 空数据掩盖未实现（见 B9 收口）。

#![cfg(feature = "module-communication")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::routing::{any, delete, get, post, put};
use axum::Router;
use topems_communication::{im, im_location, mail, notification, web_push};
use topems_shared_auth::middleware::require_permission;
use topems_shared_bootstrap::{bootstrap_service_shared, ServiceConfig};
use topems_shared_core::error::Result;
use topems_shared_db::scope::Db;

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

/// 未实现子域的 501 处理器（按子域分组，便于定位阻塞点）
///
/// 历史实现用一个 `comm_stub` 对所有未实现端点返回 `200 + data:null + stubbed:true`，
/// 前端只表现为"没有数据"，缺陷被长期掩盖。现改为按子域分组的 501：
/// 响应体 `code=501` + 中文阻塞点，并在 `docs/api/501-decisions.json` 登记（decision=降级）。
///
/// 注意：原先列表里 32 条 `/notification/*` 路径并非"未实现"——真实 handler 一直存在，
/// 只是挂在无前缀路径（如 `/deliveries`），而前端调用的是带前缀路径
/// （`/api/communication/notification/notification/deliveries`）。这批已改为直接挂真实 handler。

/// 通知模板扩展能力（变量/版本/克隆/测试/启停）未实现
async fn pending_notif_templates() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知模板扩展能力（变量/版本/克隆/测试/启停）未实现：模板 CRUD 与渲染已可用，变量视图需模板变量抽取器、版本链需模板版本表。",
    )
}

/// 通知摘要（Digests）未实现
async fn pending_notif_digests() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知摘要（Digests）未实现：需 digest 聚合表与定时生成/发送任务，当前没有对应持久化。",
    )
}

/// 通知分组与主题订阅未实现
async fn pending_notif_groups_topics() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知分组与主题订阅未实现：需 group/topic 成员表与投递路由，现无持久化。",
    )
}

/// 通知 provider 与定时发送未实现
async fn pending_notif_providers_scheduled() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知 provider 与定时发送未实现：需 SMTP/Webhook/IM provider 适配器与 scheduler 表，现只有渠道(channel)配置可用。",
    )
}

/// 通知 Webhook 未实现
async fn pending_notif_webhooks() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知 Webhook 未实现：需签名、事件投递与重试表，现无对应持久化。",
    )
}

/// 通知杂项端点未实现（批量进度、健康详情、按模板群发、push-config 渠道/偏好）
async fn pending_notif_misc() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "通知杂项端点未实现（批量进度、健康详情、按模板群发、push-config 渠道/偏好）：需对应持久化或上游支持。",
    )
}

/// IM 通讯录（联系人/分组/文件上传）未实现
async fn pending_im_contacts() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "IM 通讯录（联系人/分组/文件上传）未实现：crate 侧 handler 亦为 501，待连通 HRM 通讯录服务。",
    )
}

/// IM 房间扩展动作未实现（成员移除、取消免打扰、取消置顶）
async fn pending_im_room_actions() -> topems_shared_core::response::ApiResponse<()> {
    topems_shared_core::response::ApiResponse::not_implemented(
        "IM 房间扩展动作未实现（成员移除、取消免打扰、取消置顶）：现有 mute/pin handler 只支持设置，取消语义待补。",
    )
}

const NOTIF_TEMPLATE_PENDING: &[&str] = &[
    "/notification-templates/{id}/clone",
    "/notification-templates/{id}/status",
    "/notification-templates/{id}/test",
    "/notification-templates/{id}/variables",
    "/notification-templates/{id}/versions",
];

const NOTIF_DIGEST_PENDING: &[&str] = &[
    "/notification/digests",
    "/notification/digests/summary",
    "/notification/digests/{id}",
    "/notification/digests/{id}/history",
    "/notification/digests/{id}/send",
];

const NOTIF_GROUP_TOPIC_PENDING: &[&str] = &[
    "/notification/groups",
    "/notification/groups/{id}",
    "/notification/groups/{id}/broadcast",
    "/notification/groups/{id}/members",
    "/notification/groups/{id}/members/{sub}",
    "/notification/groups/{id}/topics",
    "/notification/my-topics",
    "/notification/topics",
    "/notification/topics/{id}",
    "/notification/topics/{id}/subscribe",
];

const NOTIF_PROVIDER_SCHED_PENDING: &[&str] = &[
    "/notification/my-scheduled",
    "/notification/provider-types",
    "/notification/providers",
    "/notification/providers/{id}",
    "/notification/providers/{id}/test",
    "/notification/scheduled",
    "/notification/scheduled/{id}",
    "/notification/scheduled/{id}/cancel",
    "/notification/scheduled/{id}/send",
];

const NOTIF_WEBHOOK_PENDING: &[&str] = &[
    "/notification/webhooks",
    "/notification/webhooks/events/{id}/deliveries",
    "/notification/webhooks/{id}",
    "/notification/webhooks/{id}/disable",
    "/notification/webhooks/{id}/enable",
    "/notification/webhooks/{id}/events",
    "/notification/webhooks/{id}/rotate-secret",
    "/notification/webhooks/{id}/test",
];

const NOTIF_MISC_PENDING: &[&str] = &[
    "/notifications/bulk-progress/{id}",
    "/notifications/health/detailed",
    "/notify/broadcast-with-template",
    "/push-config/channels",
    "/push-config/channels/{id}/disable",
    "/push-config/channels/{id}/enable",
    "/push-config/preferences",
    "/push-config/quiet-hours",
];

const IM_CONTACT_PENDING: &[&str] = &[
    "/contact-groups/{id}",
    "/contact-groups/{id}/{sub}",
    "/contact-groups/{id}/{sub}/members",
    "/contact-groups/{id}/{sub}/members/{extra}",
    "/contacts/{id}/{sub}",
    "/contacts/{id}/{sub}/accept",
    "/contacts/{id}/{sub}/reject",
    "/files/upload",
    "/messages/{id}/read",
    "/notifications",
    "/notifications/{id}/read",
    "/notifications/{id}/read-all",
];

const IM_ROOM_ACTION_PENDING: &[&str] = &[
    "/rooms/{id}/members/{sub}",
    "/rooms/{id}/unmute",
    "/rooms/{id}/unpin",
];

/// IM 子域健康（此前是 200 空数据桩；这里返回真实服务标识，不做数据伪造）
async fn im_health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok", "service": "communication-im" }))
}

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
            enable_events: false,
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
                // --- 通知渠道（前端相对路径 /notification/channels/*，crate 已实现） ---
                // 渠道属配置类 → 管理类
                .route(
                    "/notification/channels",
                    admin_only(get(notification::list_channels)),
                )
                .route(
                    "/notification/channels",
                    admin_only(post(notification::create_channel)),
                )
                .route(
                    "/notification/channels/{id}",
                    admin_only(get(notification::get_channel)),
                )
                .route(
                    "/notification/channels/{id}",
                    admin_only(put(notification::update_channel)),
                )
                .route(
                    "/notification/channels/{id}",
                    admin_only(delete(notification::delete_channel)),
                )
                .route(
                    "/notification/channels/{id}/test",
                    admin_only(post(notification::test_channel)),
                )
                .route(
                    "/notification/channels/{id}/metrics",
                    admin_only(get(notification::get_channel_metrics)),
                );
            // --- Web Push 真实链路（B416）：配置 / 订阅 / 真投递 ---
            // PUT /push-config 未实现 → 与真实 GET 同路径，逐方法补 501（不能用 any()）
            r = r.route(
                "/push-config",
                get(web_push::get_push_config).put(pending_notif_misc),
            );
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
            // 渠道的 PUT / DELETE 仍未实现 → 与真实 GET 同路径，逐方法补 501。
            r = r.route(
                "/push-config/channels/{id}",
                get(notification::get_channel)
                    .put(pending_notif_misc)
                    .delete(pending_notif_misc),
            );
            // 前端调用的是带 /notification 前缀的路径，真实 handler 此前只挂无前缀路径 →
            // 页面拿到 200 空数据。这里把真实 handler 同步挂到前端实际调用的路径上。
            r = r.route(
                "/notification/deliveries",
                get(notification::list_deliveries),
            );
            r = r.route(
                "/notification/deliveries/batch/{batchId}",
                get(notification::list_batch_deliveries),
            );
            r = r.route(
                "/notification/deliveries/by-channel/{channel}",
                get(notification::list_channel_deliveries),
            );
            r = r.route(
                "/notification/deliveries/by-user/{userId}",
                admin_only(get(notification::list_user_deliveries)),
            );
            r = r.route(
                "/notification/deliveries/failed",
                get(notification::list_failed_deliveries),
            );
            r = r.route(
                "/notification/deliveries/stats",
                get(notification::delivery_stats),
            );
            r = r.route(
                "/notification/deliveries/{id}",
                get(notification::get_delivery),
            );
            r = r.route(
                "/notification/event-types",
                get(notification::list_event_types),
            );
            r = r.route(
                "/notification/my-subscriptions",
                get(notification::my_subscriptions),
            );
            r = r.route(
                "/notification/preferences",
                get(notification::get_preferences),
            );
            r = r.route(
                "/notification/preferences/categories",
                get(notification::get_category_preferences),
            );
            r = r.route(
                "/notification/preferences/defaults",
                get(notification::get_default_preferences),
            );
            r = r.route(
                "/notification/preferences/quiet-hours",
                get(notification::get_quiet_hours),
            );
            r = r.route(
                "/notification/subscriptions",
                get(notification::list_subscriptions),
            );
            r = r.route(
                "/notification/subscriptions/{id}",
                get(notification::get_subscription),
            );
            r = r.route(
                "/notification/batch-subscribe",
                post(notification::batch_subscribe),
            );
            r = r.route(
                "/notification/deliveries/retry-all",
                post(notification::retry_all_failed),
            );
            r = r.route(
                "/notification/deliveries/{id}/retry",
                post(notification::retry_delivery),
            );
            r = r.route(
                "/notification/preferences/global-mute",
                post(notification::set_global_mute),
            );
            r = r.route(
                "/notification/preferences/reset",
                post(notification::reset_preferences),
            );
            r = r.route(
                "/notification/subscriptions",
                post(notification::create_subscription),
            );
            r = r.route(
                "/notification/subscriptions/{id}/pause",
                post(notification::pause_subscription),
            );
            r = r.route(
                "/notification/subscriptions/{id}/resume",
                post(notification::resume_subscription),
            );
            r = r.route(
                "/notification/preferences",
                put(notification::update_preferences),
            );
            r = r.route(
                "/notification/preferences/categories/{category}",
                put(notification::update_category_preference),
            );
            r = r.route(
                "/notification/preferences/quiet-hours",
                put(notification::update_quiet_hours),
            );
            r = r.route(
                "/notification/subscriptions/{id}",
                put(notification::update_subscription),
            );
            r = r.route(
                "/notification/batch-unsubscribe",
                delete(notification::batch_unsubscribe),
            );
            r = r.route(
                "/notification/deliveries/{id}",
                delete(notification::delete_delivery),
            );
            r = r.route(
                "/notification/preferences/global-mute",
                delete(notification::cancel_global_mute),
            );
            r = r.route(
                "/notification/subscriptions/event",
                delete(notification::unsubscribe_event),
            );
            r = r.route(
                "/notification/subscriptions/{id}",
                delete(notification::delete_subscription),
            );

            // 未实现子域 → 501（按子域分组，消息里写清阻塞点）
            for p in NOTIF_TEMPLATE_PENDING {
                r = r.route(p, any(pending_notif_templates));
            }
            for p in NOTIF_DIGEST_PENDING {
                r = r.route(p, any(pending_notif_digests));
            }
            for p in NOTIF_GROUP_TOPIC_PENDING {
                r = r.route(p, any(pending_notif_groups_topics));
            }
            for p in NOTIF_PROVIDER_SCHED_PENDING {
                r = r.route(p, any(pending_notif_providers_scheduled));
            }
            for p in NOTIF_WEBHOOK_PENDING {
                r = r.route(p, any(pending_notif_webhooks));
            }
            for p in NOTIF_MISC_PENDING {
                r = r.route(p, any(pending_notif_misc));
            }
            // 个别路径已有真实方法（如 GET /push-config、GET /push-config/channels/{id}），
            // 对应 method 已在上面第六步逐方法补 501。
            r.with_state(db.clone())
        };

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
                .route(
                    "/contacts/{id}",
                    get(im::get_contact).post(pending_im_contacts),
                )
                .route("/contact-groups", get(im::list_contact_groups))
                .route("/online-status/{id}", get(im::get_online_status))
                .route("/notifications/{id}", get(im::list_im_notifications))
                .route("/project-groups", get(im::list_project_groups))
                .route("/project-groups", post(im::create_project_group))
                // --- 会话已读回执（后端 handler 已存在，统一模块补挂） ---
                .route("/rooms/{id}/read", post(im::mark_messages_read))
                // --- 位置消息 / 地理围栏 / POI 统一搜索（im_location，前缀对齐独立 main.rs：/im/*） ---
                .route("/locations/geofences", get(im_location::list_geofences))
                .route(
                    "/locations/message",
                    post(im_location::send_location_message),
                )
                .route("/pois/search", post(im_location::unified_search_pois));
            // 健康：真实返回服务标识
            r = r.route("/health", get(im_health));
            // 未实现子域 → 501（IM 通讯录待连通 HRM；房间取消类动作待补语义）
            for p in IM_CONTACT_PENDING {
                r = r.route(p, any(pending_im_contacts));
            }
            // POST /contacts/{id} 与真实 GET 同路径，已在上面同一 MethodRouter 上逐方法补齐。
            for p in IM_ROOM_ACTION_PENDING {
                r = r.route(p, any(pending_im_room_actions));
            }
            r.with_state(db.clone())
        };

        // ===== 邮件子路由（前端 base /api/communication/mail） =====
        let mail_router = {
            let r = Router::new()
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
