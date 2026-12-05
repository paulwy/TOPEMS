//! MDM 变更事件发布：master-data 写成功后向下游广播 `MasterDataEvent`。
//!
//! 为什么需要这一层
//! ----------------
//! ERP/CRM/MES 侧的「主数据引用」靠 `topems:stream:master_data:{prefix}` 上的
//! `MasterDataEvent` 收敛出来（ERP 侧落 `erp.erp_master_data_refs`）。此前生产侧
//! 只有 portal 的 GraphQL 手动广播会发事件，master-data 自身的物料/供应商增删改
//! 一条都不发——引用表因此恒为 0 行，看起来像「同步链路没配好」，实际是没人发。
//!
//! 发布纪律
//! ---------
//! * **提交后发布**：复用请求级 RLS 事务，写在这层意味着事务已提交；回滚/非 2xx
//!   时 `defer_post_commit` 整队丢弃，不会向总线投出幻影事件；
//! * **best-effort**：发布失败只 `tracing::warn`，绝不影响主写入结果（下游可凭
//!   `last_synced_at` 与人工重放补偿，而不是让写接口 5xx）；
//! * **稳定 ID**：`master_data_id_for(domain, entity_uuid)`，同一实体反复发布收敛成一行；
//! * payload 带 `name`：ERP 侧 ref 的名字取 `payload["name"]`，缺了就会写成空名。

use serde_json::json;
use topems_shared_auth::middleware::tenant::defer_post_commit;
use topems_shared_event::event::{
    master_data_id_for, MasterDataAction, MasterDataDomain, MasterDataEvent,
};
use uuid::Uuid;

/// 物料变更（Created / Updated / Deleted）。
pub fn defer_material_event(
    action: MasterDataAction,
    entity_id: &str,
    code: &str,
    name: &str,
    status: &str,
    tenant_id: Option<Uuid>,
    changed_fields: Vec<String>,
) {
    defer_master_data_event(
        MasterDataDomain::Material,
        action,
        entity_id,
        code,
        name,
        status,
        tenant_id,
        changed_fields,
    );
}

/// 供应商变更（Created / Updated / Deleted）。
pub fn defer_supplier_event(
    action: MasterDataAction,
    entity_id: &str,
    code: &str,
    name: &str,
    status: &str,
    tenant_id: Option<Uuid>,
    changed_fields: Vec<String>,
) {
    defer_master_data_event(
        MasterDataDomain::Supplier,
        action,
        entity_id,
        code,
        name,
        status,
        tenant_id,
        changed_fields,
    );
}

fn defer_master_data_event(
    domain: MasterDataDomain,
    action: MasterDataAction,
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
                "master-data",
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
