//! 主数据变更事件发布的**共享实现**（供各权威服务复用）。
//!
//! 为什么放在 shared-auth
//! ---------------------
//! 发布必须挂在「请求级 RLS 事务提交之后」（`defer_post_commit`），而这个提交钩子
//! 本身就是 shared-auth 的中间件能力；各权威服务（master-data / crm / finance）
//! 只要提供自己的 `domain` 与实体字段即可，不必各自复制一份发布逻辑。
//!
//! 发布纪律
//! ---------
//! * **提交后发布**：事务回滚 / 非 2xx 时整队丢弃，不会向总线投出幻影事件；
//! * **best-effort**：发布失败只 `tracing::warn`，绝不影响主写入结果；
//! * **稳定 ID**：`master_data_id_for(domain, entity_uuid)`，同一实体反复发布收敛成一行；
//! * payload 必带 `name`：下游（ERP `erp_master_data_refs`）名字取 `payload["name"]`；
//! * `changed_fields` 为空时下游会跳过该事件，所以每个调用点都要给非空字段列表。

use serde_json::json;
use topems_shared_event::event::{
    master_data_id_for, MasterDataAction, MasterDataDomain, MasterDataEvent,
};
use uuid::Uuid;

use crate::middleware::tenant::defer_post_commit;

/// 发布一条主数据变更事件（事务提交后 best-effort 投递）。
pub fn defer_master_data_event(
    domain: MasterDataDomain,
    action: MasterDataAction,
    source_service: &'static str,
    entity_id: &str,
    code: &str,
    name: &str,
    status: &str,
    tenant_id: Option<Uuid>,
    changed_fields: Vec<String>,
) {
    let entity_uuid = match Uuid::parse_str(entity_id) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                domain = ?domain,
                entity_id = %entity_id,
                "MDM 事件跳过：实体 ID 不是合法 UUID: {e}"
            );
            return;
        }
    };

    let entity_id = entity_id.to_string();
    let code = code.to_string();
    let name = name.to_string();
    let status = status.to_string();

    let queued = defer_post_commit(Box::new(move || {
        Box::pin(async move {
            let master_data_id = master_data_id_for(domain, entity_uuid);
            let payload = json!({
                "id": entity_id,
                "master_data_id": master_data_id,
                "code": code,
                "name": name,
                "status": status,
            });
            let mut event = MasterDataEvent::new(
                tenant_id.unwrap_or(Uuid::nil()),
                domain,
                action,
                master_data_id,
                code,
                source_service,
                payload,
            );
            event.changed_fields = changed_fields;
            if let Err(e) = event.publish().await {
                tracing::warn!(
                    domain = ?domain,
                    action = ?action,
                    code = %event.code,
                    "MDM 事件发布失败（不影响主写入，下游可在下次变更或重放时收敛）: {e}"
                );
            }
        })
    }));

    if !queued {
        tracing::warn!(
            domain = ?domain,
            action = ?action,
            "MDM 事件未入队：当前无请求级提交钩子（非 HTTP 写路径？），事件已丢弃"
        );
    }
}
