//! BI module - Business Intelligence

pub mod analytics;
pub mod chart_service;
pub mod comparison_analysis;
pub mod dashboard;
pub mod data_drilldown;
pub mod dataset;
pub mod dataset_whitelist;
pub mod datasource;
pub mod multidimensional_analysis;
pub mod plugin;
pub mod predictive_analysis;
pub mod row_level_permission;
pub mod self_service_report;
#[cfg(test)]
mod sql_injection_tests;
pub mod sync_records;
pub mod visualization;
pub mod websocket;
pub mod widget;

use topems_shared_auth::auth::Claims;
use uuid::Uuid;

/// 从 claims 取租户 UUID（只读/过滤专用）。
///
/// 缺失、非法或 nil 一律返回显式平台哨兵 [`topems_shared_auth::middleware::tenant_scope::PLATFORM_TENANT_ID`]，
/// 在严格 RLS 下 fail-closed 为 0 行；写路径禁止使用本函数，必须经
/// `TenantScope::from_claims` / `require_tenant` 显式判定。
pub(crate) fn tenant_uuid(claims: &Claims) -> Uuid {
    topems_shared_auth::middleware::get_tenant_id_from_claims(claims)
}
