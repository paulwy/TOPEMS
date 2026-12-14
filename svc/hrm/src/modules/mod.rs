use axum::{extract::FromRef, Router};
use sqlx::postgres::PgPool;
use std::sync::Arc;
use std::time::Instant;
use topems_shared_auth::auth::AuthState;
use topems_shared_auth::security::encryption::FieldEncryptionService;
use topems_shared_core::health::SystemMetrics;
use topems_shared_core::l2_cache::AsyncL2Cache;
use topems_shared_db::scope::Db;
use topems_shared_event::event::publisher::EventPublisher;
use topems_shared_event::redis::CacheService;

pub mod attendance;
pub mod attendance_status;
pub mod audit;
pub mod company;
pub mod contract;
pub mod contract_renewal_status;
pub mod contract_status;
pub mod dashboard;
pub mod department;
pub mod directory;
pub mod employee;
pub mod health;
pub mod hrm_plugin;
pub mod individual_tax_calc;
pub mod leave;
pub mod leave_status;
pub mod openapi;
pub mod payroll;
pub mod payroll_calc;
pub mod payroll_status;
pub mod performance;
pub mod performance_status;
pub mod position;
pub mod recruitment;
pub mod recruitment_status;
pub mod reports;
pub mod roles;
pub mod salary_adjustment;
pub mod salary_adjustment_status;
pub mod settings;
pub mod setup;
pub mod social_insurance_calc;
pub mod training;
pub mod training_attendance_status;

pub mod scopes;
pub mod training_completion_status;
pub mod training_plan_status;

#[derive(Clone)]
pub struct ApiState {
    /// 请求链路统一入口：已开启 `deny_request_own_txn` + `deny_request_tenant_scope`。
    /// handler 通过 `RlsTxnCell` 复用请求事务，不得再自开租户作用域。
    pub db: Db,
    /// 系统通道专用连接池：仅用于审计落库（hrm.audit_logs 只允许系统通道）与健康探针，
    /// 不得用于请求租户查询。
    pub system_pool: PgPool,
    pub auth_state: AuthState,
    pub metrics: Arc<SystemMetrics>,
    pub start_time: Instant,
    pub cache: Arc<dyn CacheService + Send + Sync>,
    pub encryption: Arc<FieldEncryptionService>,
    pub event_publisher: Option<Arc<EventPublisher>>,
    pub employee_cache: Arc<AsyncL2Cache<serde_json::Value>>,
}

impl FromRef<ApiState> for AuthState {
    fn from_ref(state: &ApiState) -> Self {
        state.auth_state.clone()
    }
}

impl FromRef<ApiState> for Db {
    fn from_ref(state: &ApiState) -> Self {
        state.db.clone()
    }
}

impl FromRef<ApiState> for Arc<dyn CacheService + Send + Sync> {
    fn from_ref(state: &ApiState) -> Self {
        state.cache.clone()
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .merge(health::create_routes())
        .merge(hrm_plugin::create_routes())
        .merge(employee::create_routes())
        .merge(department::create_routes())
        .merge(contract::create_routes())
        .merge(attendance::create_routes())
        .merge(audit::create_routes())
        .merge(position::create_routes())
        .merge(leave::create_routes())
        .merge(recruitment::create_routes())
        .merge(payroll::create_routes())
        .merge(performance::create_routes())
        .merge(training::create_routes())
        .merge(reports::create_routes())
        .merge(roles::create_routes())
        .merge(dashboard::create_routes())
        .merge(salary_adjustment::create_routes())
        .merge(company::create_routes())
        .merge(setup::create_routes())
        .merge(settings::create_routes())
}
