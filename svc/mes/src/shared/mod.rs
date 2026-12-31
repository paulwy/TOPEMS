pub mod aps_fsm;
pub mod aps_util;
pub mod permission;
pub mod shift_ref;
pub mod workshop_ref;

use axum::extract::FromRef;
use sqlx::PgPool;
use std::sync::Arc;
use topems_shared_auth::auth::AuthState;
use topems_shared_core::health::SimpleHealthConfig;
use topems_shared_core::l2_cache::AsyncL2Cache;
use topems_shared_db::scope::Db;
use topems_shared_event::event::EventPublisher;
use topems_shared_service_client::service_client::{api::erp_api::ErpApi, TypedServiceClient};

#[derive(Clone)]
pub struct AppState {
    pub auth_state: AuthState,
    pub pool: PgPool,
    /// 作用域数据库句柄：`Db::scope*` 在每个事务上落 `search_path` 与请求租户 GUC。
    /// 受 RLS（ENABLE+FORCE）保护的 `mes.*` 表必须经此访问，裸 `pool` 无 GUC 会返回 0 行。
    pub db: Db,
    pub health_config: SimpleHealthConfig,
    pub event_publisher: Option<Arc<EventPublisher>>,
    // 生产执行闭环：ERP 服务客户端（报工后回传生产进度，Option 优雅降级）
    pub erp_client: Option<Arc<TypedServiceClient<ErpApi>>>,
    // 多级缓存（L1: moka 进程内缓存 + L2: Redis 分布式缓存），TTL 10 分钟
    pub dict_cache: Arc<AsyncL2Cache<serde_json::Value>>,
}

impl AppState {
    /// 同一份句柄、去掉 `erp_client` 的副本：供 handler 内部转发给下游读 handler 使用
    /// （BOM 写入提交后回落读，不该再带 ERP 客户端）。
    pub fn without_erp_client(&self) -> Self {
        Self {
            auth_state: self.auth_state.clone(),
            pool: self.pool.clone(),
            db: self.db.clone(),
            health_config: self.health_config.clone(),
            event_publisher: self.event_publisher.clone(),
            erp_client: None,
            dict_cache: self.dict_cache.clone(),
        }
    }
}

impl FromRef<AppState> for AuthState {
    fn from_ref(state: &AppState) -> Self {
        state.auth_state.clone()
    }
}
