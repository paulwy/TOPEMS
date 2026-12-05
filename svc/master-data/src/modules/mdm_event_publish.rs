//! MDM 变更事件发布：由 master-data 的物料/供应商写接口调用，
//! 在请求事务提交后向 `topems:stream:master_data:{prefix}` 广播 `MasterDataEvent`。
//!
//! 实际发布实现收敛在 `topems_shared_auth::mdm_publish`（crm 客户、finance 科目
//! 共用同一套「提交后发布 + best-effort + 稳定 ID」纪律），这里只做域包装。

use topems_shared_auth::mdm_publish::defer_master_data_event;
use topems_shared_event::event::{MasterDataAction, MasterDataDomain};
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
        "master-data",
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
        "master-data",
        entity_id,
        code,
        name,
        status,
        tenant_id,
        changed_fields,
    );
}
