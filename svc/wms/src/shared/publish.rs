//! B 路线（DEC-WMS-B-01）：写路径并入请求事务后，领域事件必须「提交后发布」。
//!
//! 迁移前，W-01..W-10 每处写路径是独立短事务，handler 内 `publisher.publish_event(...)`
//! 执行时数据已经提交，下游消费到事件即可读到新状态。迁入请求事务后，提交发生在
//! handler 返回之后的中间件阶段（`finalize_request_txn`），handler 内立即发布就会
//! 造成「下游先收到事件、后看到数据」的乱序，跨服务对账会读到旧值。
//!
//! 这里统一走 `defer_post_commit`：
//! - 有请求上下文：动作入队，由中间件在事务**提交成功**后 flush；
//! - 事务回滚 / 非 2xx：整队丢弃，事件不会发出（与「没提交就不该通知下游」一致）；
//! - 无请求上下文（后台任务 / CLI 直调 service）：保持原有「立即发布」语义。

use std::sync::Arc;

use topems_shared_event::event::{commit_retry, EventPublisher, EventType};

/// 发布单个事件；失败入 ZSET 重试队列（口径与 B 路线改造前一致）。
pub async fn publish_one<P>(publisher: &Arc<EventPublisher>, event: EventType, payload: &P)
where
    P: serde::Serialize,
{
    if let Err(e) = publisher.publish_event(event, payload).await {
        tracing::warn!("[wms] {:?} 事件发布失败: {}，入重试队列", event, e);
        commit_retry::push_retry_typed("wms", event, payload).await;
    }
}

/// 批量发布同类型事件，整批挂到请求事务提交之后。
///
/// 一次调用只登记一个提交后动作，事件之间保持原始顺序（逐条明细事件依赖此顺序做对账）。
pub async fn publish_all_after_commit<P>(
    publisher: &Arc<EventPublisher>,
    event: EventType,
    payloads: Vec<P>,
) where
    P: Clone + serde::Serialize + Send + Sync + 'static,
{
    if payloads.is_empty() {
        return;
    }

    let queued_publisher = Arc::clone(publisher);
    let queued_payloads = payloads.clone();
    let queued = topems_shared_auth::middleware::tenant::defer_post_commit(Box::new(move || {
        let publisher = Arc::clone(&queued_publisher);
        Box::pin(async move {
            for payload in &queued_payloads {
                publish_one(&publisher, event, payload).await;
            }
        })
    }));

    if !queued {
        // 无请求上下文：保持立即发布。
        for payload in &payloads {
            publish_one(publisher, event, payload).await;
        }
    }
}
