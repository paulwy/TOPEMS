//! IM 领域事件发布（D3/W4-IM）。
//!
//! 写路径已并入请求事务（提交发生在 handler 返回之后），事件必须「提交后发布」，
//! 避免下游先收到事件、后读到旧数据；发布失败入既有 ZSET 重试队列，不回滚写库主路径。

use std::sync::Arc;

use serde_json::Value;
use topems_shared_auth::middleware::tenant::defer_post_commit;
use topems_shared_event::event::{commit_retry, EventPublisher, EventType, ImMessageEventPayload};

/// 提交后发布一条 IM 消息事件。
///
/// - 有请求上下文：动作入队，由请求事务提交成功后 flush；回滚 / 非 2xx 整队丢弃。
/// - 无请求上下文（后台任务 / CLI 直调）：保持立即发布语义。
/// - `publisher` 为 `None`（事件总线未启用 / 初始化失败）时静默跳过。
pub fn publish_im_message(publisher: &Option<Arc<EventPublisher>>, payload: ImMessageEventPayload) {
    let Some(publisher) = publisher.as_ref() else {
        return;
    };

    // 克隆两份 owned `Arc`（'static）：分别供提交后动作与无上下文后台任务持有。
    let queued_publisher = Arc::clone(publisher);
    let spawn_publisher = Arc::clone(publisher);
    let queued_payload = payload.clone();

    let queued = defer_post_commit(Box::new(move || {
        Box::pin(async move {
            publish_one(&queued_publisher, queued_payload).await;
        })
    }));

    if !queued {
        // 无请求上下文：立即发布，保持原有语义。
        tokio::spawn(async move { publish_one(&spawn_publisher, payload).await });
    }
}

async fn publish_one(publisher: &Arc<EventPublisher>, payload: ImMessageEventPayload) {
    if let Err(e) = publisher
        .publish_event(EventType::ImMessageEvent, &payload)
        .await
    {
        tracing::warn!("[communication] ImMessageEvent 发布失败: {}，入重试队列", e);
        commit_retry::push_retry_typed("communication", EventType::ImMessageEvent, &payload).await;
    }
}

/// 提交后发布一条「通知已发布」领域事件（`PortalNotificationPublished`）。
///
/// unified-core 的 WS 事件桥（`ws_event_bridge`）消费该事件，按 `target_users`
/// 定向把 `notification` 帧推给对应用户的 `notifications` 频道。事件必须在事务
/// 提交成功后发布，避免下游先收到实时帧、后读到未提交数据；发布失败入既有 ZSET
/// 重试队列，不回滚写库主路径。`publisher` 为 `None`（事件总线未启用）时静默跳过。
pub fn publish_notification_published(publisher: &Option<Arc<EventPublisher>>, payload: Value) {
    let Some(publisher) = publisher.as_ref() else {
        return;
    };

    let queued_publisher = Arc::clone(publisher);
    let spawn_publisher = Arc::clone(publisher);
    let queued_payload = payload.clone();

    let queued = defer_post_commit(Box::new(move || {
        Box::pin(async move {
            publish_notification_one(&queued_publisher, queued_payload).await;
        })
    }));

    if !queued {
        // 无请求上下文（后台任务 / CLI 直调）：保持立即发布语义。
        tokio::spawn(async move {
            publish_notification_one(&spawn_publisher, payload).await;
        });
    }
}

async fn publish_notification_one(publisher: &Arc<EventPublisher>, payload: Value) {
    if let Err(e) = publisher
        .publish_event(EventType::PortalNotificationPublished, &payload)
        .await
    {
        tracing::warn!(
            "[communication] PortalNotificationPublished 发布失败: {}，入重试队列",
            e
        );
        commit_retry::push_retry_typed(
            "communication",
            EventType::PortalNotificationPublished,
            &payload,
        )
        .await;
    }
}
