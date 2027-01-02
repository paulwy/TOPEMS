use axum::{routing::delete, routing::get, routing::post, routing::put, Router};
use topems_shared_auth::middleware::require_permission;
use topems_shared_bootstrap::{bootstrap_service_shared, build_application, run, ServiceConfig};
use topems_shared_db::scope::Db;
use topems_shared_service_client::service_client::api::hrm_api::HrmApi;
use topems_shared_service_client::service_client::trait_api::TypedServiceClient;

/// 管理类路由动作门：仅 `communication:admin` 可访问；个人类路由不加此门（auth 即放行）。
/// 以 MethodRouter 粒度挂载，同一路径的读/写可分别归类（如 `/notifications` 的 GET
/// 是个人、POST 是管理）。
fn admin_only<S>(route: axum::routing::MethodRouter<S>) -> axum::routing::MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    route.layer(axum::middleware::from_fn(require_permission(
        "communication:admin",
    )))
}

mod im;
mod im_directory;
mod im_event;
mod im_friends;
mod im_groups;
mod im_location;
mod im_service;
mod mail;
mod models;
mod notification;
mod notification_batch;
mod notification_digest;
mod notification_group;
mod notification_provider;
mod notification_push_config;
mod notification_template_extra;
mod notification_webhook;
pub mod openapi;
mod web_push;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = ServiceConfig {
        name: "topems-communication",
        port: 8084,
        port_env_var: Some("COMMUNICATION_PORT"),
        max_db_connections: 20,
        enable_events: true,
        enable_rls: true,
        enable_request_context: true,
        api_prefix: "/api/communication",
        legacy_prefixes: &["/api/core/comm", "/api/core/notification"],
        init_telemetry: true,
    };

    let ctx = bootstrap_service_shared(&config).await?;
    // M-1：请求链路禁止自开事务，必须复用 tenant_middleware 注入的请求事务；
    // 后台任务（邮件队列落库/消费）改用 scope_system()。
    let db = Db::new(ctx.db.clone(), "communication, public")
        .deny_request_own_txn()
        .deny_request_tenant_scope();

    // ===== 通知读取路由（需要认证） =====
    let notification_read = Router::new()
        .route("/notify/list", get(notification::list_notifications))
        .route(
            "/notification/notifications",
            get(notification::get_notifications),
        )
        // Web Push 真实链路（B416）：配置/订阅/真投递
        .route("/notification/push-config", get(web_push::get_push_config))
        .route(
            "/notification/push-config/subscriptions",
            get(web_push::list_push_subscriptions).post(web_push::subscribe_push),
        )
        .route(
            "/notification/push-config/subscriptions",
            delete(web_push::unsubscribe_push),
        )
        .route("/notification/push-config/test", post(web_push::test_push))
        .route(
            "/notification/notifications/unread-count",
            get(notification::get_unread_count),
        )
        .route(
            "/notification/notifications/unread",
            get(notification::get_unread_notifications),
        )
        .route(
            "/notification/notifications/{id}",
            get(notification::get_notification),
        )
        .route(
            "/notification/notifications/stats/me",
            get(notification::get_notification_stats),
        )
        .route(
            "/notification/notifications/archived",
            get(notification::list_archived_notifications),
        )
        // 归档策略属租户级配置 → 管理类
        .route(
            "/notification/notifications/archive/config",
            admin_only(get(notification::get_archive_config)),
        )
        .route(
            "/notification/notification-templates",
            admin_only(get(notification::list_templates)),
        )
        .route(
            "/notification/notification-templates/{id}",
            admin_only(get(notification::get_template)),
        )
        .route(
            "/notification/channels",
            admin_only(get(notification::list_channels)),
        )
        .route(
            "/notification/channels/{id}",
            admin_only(get(notification::get_channel)),
        )
        .route(
            "/notification/channels/{id}/metrics",
            admin_only(get(notification::get_channel_metrics)),
        )
        // 个人通知偏好（仅认证，非管理类）
        .route(
            "/notification/preferences",
            get(notification::get_preferences),
        )
        .route(
            "/notification/preferences/categories",
            get(notification::get_category_preferences),
        )
        .route(
            "/notification/preferences/quiet-hours",
            get(notification::get_quiet_hours),
        )
        .route(
            "/notification/preferences/defaults",
            get(notification::get_default_preferences),
        );

    // ===== 通知写入路由（个人类仅需认证；管理类挂 admin_only） =====
    let notification_write = Router::new()
        // 主动推送 / 给他人创建通知 / 群发 → 管理类
        .route(
            "/notify/send",
            admin_only(post(notification::send_notification)),
        )
        .route(
            "/notification/notifications",
            admin_only(post(notification::create_notification)),
        )
        .route(
            "/notify/broadcast",
            admin_only(post(notification::broadcast_notification)),
        )
        .route(
            "/notify/{id}/read",
            post(notification::mark_as_read_post_alias),
        )
        .route("/notify/read-all", post(notification::mark_all_as_read))
        .route(
            "/notification/notifications/{id}",
            put(notification::mark_as_read),
        )
        .route(
            "/notification/notifications/read-all",
            put(notification::mark_all_as_read),
        )
        .route(
            "/notification/notifications/{id}/unread",
            put(notification::mark_as_unread),
        )
        .route(
            "/notification/notifications/{id}/star",
            put(notification::set_notification_starred),
        )
        .route(
            "/notification/notifications/bulk-read",
            post(notification::bulk_mark_read),
        )
        .route(
            "/notification/notifications/bulk-delete",
            delete(notification::bulk_delete),
        )
        .route(
            "/notification/notifications/{id}/archive",
            post(notification::archive_notification),
        )
        .route(
            "/notification/notifications/{id}/unarchive",
            post(notification::unarchive_notification),
        )
        .route(
            "/notification/notifications/read",
            delete(notification::delete_read_notifications),
        )
        .route(
            "/notification/notifications/{id}",
            delete(notification::delete_notification),
        )
        .route(
            "/notification/notifications",
            delete(notification::delete_all_notifications),
        )
        // 归档策略配置 / 归档任务 → 管理类
        .route(
            "/notification/notifications/archive/config",
            admin_only(put(notification::update_archive_config)),
        )
        .route(
            "/notification/notifications/archive/run",
            admin_only(post(notification::run_auto_archive)),
        )
        .route(
            "/notification/notification-templates",
            admin_only(post(notification::create_template)),
        )
        .route(
            "/notification/notification-templates/{id}",
            admin_only(put(notification::update_template)),
        )
        .route(
            "/notification/notification-templates/{id}",
            admin_only(delete(notification::delete_template)),
        )
        .route(
            "/notification/channels",
            admin_only(post(notification::create_channel)),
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
        // 个人通知偏好写入（仅认证，非管理类）
        .route(
            "/notification/preferences",
            put(notification::update_preferences),
        )
        .route(
            "/notification/preferences/categories/{category}",
            put(notification::update_category_preference),
        )
        .route(
            "/notification/preferences/global-mute",
            post(notification::set_global_mute),
        )
        .route(
            "/notification/preferences/global-mute",
            delete(notification::cancel_global_mute),
        )
        .route(
            "/notification/preferences/quiet-hours",
            put(notification::update_quiet_hours),
        )
        .route(
            "/notification/preferences/reset",
            post(notification::reset_preferences),
        );

    // ===== IM 路由（需要认证） =====
    // 同一 path 的读/写必须在**同一个** MethodRouter 上合并：此前拆成 im_read / im_write
    // 两个 Router 再 merge，PUT/DELETE 与 /im/rooms/search 会被覆盖成 405/误匹配 {id}。
    //
    // 口径（B4 好友申请角标验收拍板）：会话/消息/好友/好友申请/通讯录等个人自助资源，
    // 服务端只要求 JWT 认证 + 租户中间件 + 行级 RLS/资源归属，不校验 im:read/im:write；
    // 后者是前端模块/动作可见性码（默认 employee 角色已授予），并非这些个人路由的服务端
    // 硬门，管理类动作（地理位置写、通知广播等）另挂 admin_only。若日后要加服务端纵深门，
    // 正确顺序是先完成 employee 角色回填并确认全员持码，再作为独立安全批次评审，不与前端
    // 可见性收敛捆绑。
    let im_routes = Router::new()
        .route("/im/rooms", get(im::list_rooms).post(im::create_room))
        .route("/im/rooms/search", get(im::search_rooms))
        .route(
            "/im/rooms/{id}",
            get(im::get_room)
                .put(im::update_room)
                .delete(im::delete_room),
        )
        .route(
            "/im/rooms/{id}/messages",
            get(im::get_messages).post(im::send_message),
        )
        .route("/im/rooms/{id}/messages/search", get(im::search_messages))
        .route(
            "/im/rooms/{id}/members",
            get(im::list_members)
                .post(im::add_member)
                .delete(im::remove_member),
        )
        .route("/im/rooms/{id}/read", post(im::mark_messages_read))
        // mute 是幂等操作：OpenAPI spec 与 svc/server 的 communication_real_module
        // 都按 ["post","put"] 声明，独立部署形态不能只认 PUT（否则按 spec 发 POST 会 404）。
        .route(
            "/im/rooms/{id}/mute",
            post(im::mute_room).put(im::mute_room),
        )
        .route("/im/messages/{id}/pin", post(im::pin_message))
        .route(
            "/im/messages/{id}",
            put(im::update_message).delete(im::delete_message),
        )
        .route("/im/contacts", get(im::list_contacts).post(im::add_contact))
        .route(
            "/im/contacts/{id}",
            get(im::get_contact)
                .put(im::update_contact)
                .delete(im::remove_contact),
        )
        .route("/im/friends", get(im_friends::list_friends))
        .route("/im/friend-requests", get(im_friends::list_friend_requests))
        .route(
            "/im/friend-requests/pending-count",
            get(im_friends::pending_request_count),
        )
        .route(
            "/im/friend-requests/{id}/accept",
            post(im_friends::accept_friend_request),
        )
        .route(
            "/im/friend-requests/{id}/reject",
            post(im_friends::reject_friend_request),
        )
        .route(
            "/im/contact-groups",
            get(im_groups::list_groups).post(im_groups::create_group),
        )
        .route(
            "/im/contact-groups/{id}",
            put(im_groups::update_group).delete(im_groups::delete_group),
        )
        .route(
            "/im/contact-groups/{id}/members",
            post(im_groups::add_group_members),
        )
        .route(
            "/im/contact-groups/{id}/members/{friend_user_id}",
            delete(im_groups::remove_group_member),
        )
        .route("/im/online-status/{user_id}", get(im::get_online_status))
        .route(
            "/im/notifications/{user_id}",
            get(im::list_im_notifications),
        )
        .route(
            "/im/project-groups",
            get(im::list_project_groups).post(im::create_project_group),
        )
        // Location & Geofence（原 nest("/im")，与上面的 /im/* 路由同 Router 后改为全路径注册）
        .route(
            "/im/locations/rooms/{chat_id}/messages",
            get(im_location::list_location_messages),
        )
        .route(
            "/im/locations/geofences",
            get(im_location::list_geofences).merge(admin_only(post(im_location::create_geofence))),
        )
        .route(
            "/im/locations/geofences/{id}",
            get(im_location::get_geofence)
                .merge(admin_only(put(im_location::update_geofence)))
                .merge(admin_only(delete(im_location::delete_geofence))),
        )
        .route(
            "/im/locations/message",
            post(im_location::send_location_message),
        )
        .route("/im/pois/search", post(im_location::unified_search_pois));

    // ===== 邮件路由（需要认证） =====
    let mail_read = Router::new()
        .route("/mail/emails", get(mail::list_emails))
        .route("/mail/emails/{id}", get(mail::get_email))
        .route("/mail/emails/stats", get(mail::get_stats));

    let mail_write = Router::new()
        .route("/mail/emails", post(mail::send_email))
        .route("/mail/emails/{id}/read", post(mail::mark_as_read))
        // 批量重发历史邮件（可能覆盖他人邮件）→ 管理类
        .route("/mail/emails/resend", admin_only(post(mail::resend_emails)))
        .route("/mail/emails/{id}", delete(mail::delete_email));

    // 合并所有路由（Db 作为 state；租户中间件仍使用原生池），build_application 自动加 auth/rate_limit/CORS/Prometheus/telemetry
    // 通知中心「分组 / 话题」：前端 apps/web/src/api/notification/group.ts 的 19 个调用
    // 此前后端没有实现（页面点了 404）。读写分开挂载，保持与既有 notification_* 一致的
    // 个人路由/管理路由划分。
    let notification_group_read = Router::new()
        .route("/notification/groups", get(notification_group::list_groups))
        .route(
            "/notification/groups/{id}",
            get(notification_group::get_group),
        )
        .route(
            "/notification/groups/{id}/members",
            get(notification_group::list_group_members),
        )
        .route(
            "/notification/groups/{id}/topics",
            get(notification_group::list_group_topics),
        )
        .route("/notification/topics", get(notification_group::list_topics))
        .route(
            "/notification/topics/{id}",
            get(notification_group::get_topic),
        )
        .route(
            "/notification/my-topics",
            get(notification_group::list_my_topics),
        );

    let notification_group_write = Router::new()
        .route(
            "/notification/groups",
            post(notification_group::create_group),
        )
        .route(
            "/notification/groups/{id}",
            put(notification_group::update_group).delete(notification_group::delete_group),
        )
        .route(
            "/notification/groups/{id}/members",
            post(notification_group::add_group_members),
        )
        .route(
            "/notification/groups/{id}/members/{user_id}",
            put(notification_group::set_group_member_role)
                .delete(notification_group::remove_group_member),
        )
        .route(
            "/notification/groups/{id}/broadcast",
            post(notification_group::broadcast_to_group),
        )
        .route(
            "/notification/topics",
            post(notification_group::create_topic),
        )
        .route(
            "/notification/topics/{id}",
            put(notification_group::update_topic).delete(notification_group::delete_topic),
        )
        .route(
            "/notification/topics/{id}/subscribe",
            post(notification_group::subscribe_topic).delete(notification_group::unsubscribe_topic),
        );

    // 通知中心「摘要 / 定时发送」：前端 apps/web/src/api/notification/digest.ts 的 18 个调用
    let notification_digest_read = Router::new()
        .route(
            "/notification/digests",
            get(notification_digest::list_digests),
        )
        .route(
            "/notification/digests/summary",
            get(notification_digest::summary_digests),
        )
        .route(
            "/notification/digests/{id}",
            get(notification_digest::get_digest),
        )
        .route(
            "/notification/digests/{id}/history",
            get(notification_digest::digest_history),
        )
        .route(
            "/notification/scheduled",
            get(notification_digest::list_scheduled),
        )
        .route(
            "/notification/my-scheduled",
            get(notification_digest::my_scheduled),
        )
        .route(
            "/notification/scheduled/{id}",
            get(notification_digest::get_scheduled),
        );

    let notification_digest_write = Router::new()
        .route(
            "/notification/digests",
            post(notification_digest::create_digest),
        )
        .route(
            "/notification/digests/{id}",
            put(notification_digest::update_digest).delete(notification_digest::delete_digest),
        )
        .route(
            "/notification/digests/{id}/send",
            post(notification_digest::send_digest),
        )
        .route(
            "/notification/scheduled",
            post(notification_digest::create_scheduled),
        )
        .route(
            "/notification/scheduled/{id}",
            put(notification_digest::update_scheduled)
                .delete(notification_digest::delete_scheduled),
        )
        .route(
            "/notification/scheduled/{id}/cancel",
            post(notification_digest::cancel_scheduled),
        )
        .route(
            "/notification/scheduled/{id}/send",
            post(notification_digest::send_scheduled),
        );

    // 通知中心「Webhook」：前端 apps/web/src/api/notification/webhook.ts 的 11 个调用
    let notification_webhook_read = Router::new()
        .route(
            "/notification/webhooks",
            get(notification_webhook::list_webhooks),
        )
        .route(
            "/notification/webhooks/{id}",
            get(notification_webhook::get_webhook),
        )
        .route(
            "/notification/webhooks/{id}/events",
            get(notification_webhook::list_webhook_events),
        )
        .route(
            "/notification/webhooks/events/{event_id}/deliveries",
            get(notification_webhook::list_event_deliveries),
        );

    let notification_webhook_write = Router::new()
        .route(
            "/notification/webhooks",
            post(notification_webhook::create_webhook),
        )
        .route(
            "/notification/webhooks/{id}",
            put(notification_webhook::update_webhook).delete(notification_webhook::delete_webhook),
        )
        .route(
            "/notification/webhooks/{id}/test",
            post(notification_webhook::test_webhook),
        )
        .route(
            "/notification/webhooks/{id}/enable",
            post(notification_webhook::enable_webhook),
        )
        .route(
            "/notification/webhooks/{id}/disable",
            post(notification_webhook::disable_webhook),
        )
        .route(
            "/notification/webhooks/{id}/rotate-secret",
            post(notification_webhook::rotate_webhook_secret),
        );

    // 通知中心「Provider（渠道服务商）」：前端 channel.ts 的 providers/provider-types 6 个调用
    let notification_provider_read = Router::new()
        .route(
            "/notification/provider-types",
            get(notification_provider::provider_types),
        )
        .route(
            "/notification/providers",
            get(notification_provider::list_providers),
        )
        .route(
            "/notification/providers/{id}",
            get(notification_provider::get_provider),
        );

    let notification_provider_write = Router::new()
        .route(
            "/notification/providers",
            post(notification_provider::create_provider),
        )
        .route(
            "/notification/providers/{id}",
            put(notification_provider::update_provider)
                .delete(notification_provider::delete_provider),
        );

    // 通知模板增量能力：test / versions / clone / variables / status
    let notification_template_read = Router::new()
        .route(
            "/notification/notification-templates/{id}/versions",
            get(notification_template_extra::template_versions),
        )
        .route(
            "/notification/notification-templates/{id}/variables",
            get(notification_template_extra::template_variables),
        );

    let notification_template_write = Router::new()
        .route(
            "/notification/notification-templates/{id}/test",
            post(notification_template_extra::test_template),
        )
        .route(
            "/notification/notification-templates/{id}/clone",
            post(notification_template_extra::clone_template),
        )
        .route(
            "/notification/notification-templates/{id}/status",
            put(notification_template_extra::set_template_status),
        );

    // 推送偏好 / 免打扰 / 渠道开关：前端 pushConfig.ts 缺的 6 个调用
    let notification_push_read = Router::new().route(
        "/notification/push-config/preferences",
        get(notification_push_config::get_push_preferences),
    );

    let notification_push_write = Router::new()
        .route(
            "/notification/push-config/preferences",
            put(notification_push_config::put_push_preferences),
        )
        .route(
            "/notification/push-config/quiet-hours",
            put(notification_push_config::put_quiet_hours)
                .delete(notification_push_config::delete_quiet_hours),
        )
        .route(
            "/notification/push-config/channels/{id}/enable",
            put(notification_push_config::enable_push_channel),
        )
        .route(
            "/notification/push-config/channels/{id}/disable",
            put(notification_push_config::disable_push_channel),
        );

    // 批量模板群发 / 批量进度 / 详细健康检查
    let notification_batch_read = Router::new()
        .route(
            "/notification/notifications/bulk-progress/{id}",
            get(notification_batch::bulk_progress),
        )
        .route(
            "/notification/notifications/health/detailed",
            get(notification_batch::health_detailed),
        );

    let notification_batch_write = Router::new().route(
        "/notification/notify/broadcast-with-template",
        post(notification_batch::broadcast_with_template),
    );

    // HRM 企业只读目录客户端：启动期构造一次（连接池复用）。构造失败（如 URL 非法）
    // 时为 None，通讯录 handler 统一返回 503，不阻断 IM 消息/通知等核心链路；运行时按
    // 请求复制为携带用户 Bearer/租户头的身份客户端（见 im_directory）。
    let hrm_directory_client = TypedServiceClient::<HrmApi>::from_env_default().ok();

    let protected_routes = Router::new()
        .merge(notification_read)
        .merge(notification_write)
        .merge(notification_group_read)
        .merge(notification_group_write)
        .merge(notification_digest_read)
        .merge(notification_digest_write)
        .merge(notification_webhook_read)
        .merge(notification_webhook_write)
        .merge(notification_provider_read)
        .merge(notification_provider_write)
        .merge(notification_template_read)
        .merge(notification_template_write)
        .merge(notification_push_read)
        .merge(notification_push_write)
        .merge(notification_batch_read)
        .merge(notification_batch_write)
        .merge(im_routes)
        .merge(mail_read)
        .merge(mail_write)
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        // 事件发布器经 Extension 下发给业务 handler（State 仍为 Db，最小侵入）；
        // 事件总线未启用 / 初始化失败时为 None，handler 静默跳过发布。
        .layer(axum::Extension(ctx.event_publisher.clone()))
        // HRM 目录客户端经 Extension 下发（State 仍为 Db）；None 时通讯录端点返回 503。
        .layer(axum::Extension(hrm_directory_client))
        // 个人类路由仅需认证；管理类路由在各自的 MethodRouter 上挂 admin_only。
        .with_state(db.clone());

    // 内部访问校验端点（D3 路径 A）：不经 JWT / 租户中间件，handler 自校验
    // X-Internal-Token + X-Tenant-ID；挂 public 路由根路径，不套 api_prefix。
    let internal_routes = Router::new()
        .route(
            "/api/internal/im/rooms/{id}/access",
            get(im::internal_room_access),
        )
        .with_state(db.clone());

    let public_routes = Router::new()
        .route("/health", get(health_handler))
        .merge(internal_routes);

    let app = build_application(&ctx, &config, public_routes, protected_routes, None);

    // D6：事件发布重试后台任务——周期扫描 Redis ZSET 到期项重发，成功 ZREM。
    // IM 事件为 typed 通道（存完整 payload 直重发），无 searchable 重建需求，闭包返回 None。
    {
        let publisher = ctx.event_publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                if let Some(ref publisher) = publisher {
                    topems_shared_event::event::commit_retry::run_relay(
                        "communication",
                        publisher,
                        |_et: &str, _eid: uuid::Uuid| async move { None },
                    )
                    .await;
                }
            }
        });
    }

    run(app).await?;
    Ok(())
}

async fn health_handler() -> &'static str {
    "ok"
}
