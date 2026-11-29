use axum::extract::FromRef;
use reqwest::Client;
use std::sync::Arc;
use topems_shared_auth::auth::AuthState;
use topems_shared_core::config::CacheConfig;
use topems_shared_db::scope::Db;
use topems_shared_event::cache::CacheManager;
use topems_shared_event::event::EventPublisher;
use topems_shared_event::service_discovery::{LocalServiceRegistry, PortalServiceAggregator};
use topems_shared_service_client::service_client::{
    api::crm_api::CrmApi, api::erp_api::ErpApi, api::finance_api::FinanceApi, api::hrm_api::HrmApi,
    api::iam_api::IamApi, api::mes_api::MesApi, api::monitor_api::MonitorApi,
    api::notification_api::NotificationApi, error::ServiceClientResult, TypedServiceClient,
    WorkflowApi,
};

#[derive(Clone)]
pub struct AppState {
    pub auth_state: AuthState,
    pub service_registry: Arc<LocalServiceRegistry>,
    pub service_aggregator: Arc<PortalServiceAggregator>,
    pub http_client: Client,
    /// 连接治理 B：模块不再持有连接池，业务 SQL 经 `Db` 作用域
    /// （事务级 `search_path = "public, portal"`）。
    pub db: Db,
    pub event_publisher: Option<Arc<EventPublisher>>,
    pub dashboard_cache: CacheManager,
    pub notification_client: TypedServiceClient<NotificationApi>,
    pub workflow_client: TypedServiceClient<WorkflowApi>,
    pub mes_client: TypedServiceClient<MesApi>,
    pub monitor_client: TypedServiceClient<MonitorApi>,
    pub iam_client: TypedServiceClient<IamApi>,
    pub hrm_client: TypedServiceClient<HrmApi>,
    pub erp_client: TypedServiceClient<ErpApi>,
    pub crm_client: TypedServiceClient<CrmApi>,
    pub finance_client: TypedServiceClient<FinanceApi>,
}

impl FromRef<AppState> for AuthState {
    fn from_ref(state: &AppState) -> Self {
        state.auth_state.clone()
    }
}

impl FromRef<AppState> for Db {
    fn from_ref(state: &AppState) -> Self {
        state.db.clone()
    }
}

impl AppState {
    /// 注入服务端权限解析池：用户 JWT 不再携带逐条权限码，
    /// 由 auth_middleware 按 user_id 从授权表解析并缓存。
    pub fn with_permission_resolver(mut self, pool: sqlx::PgPool) -> Self {
        self.auth_state = self.auth_state.clone().with_permission_resolver(pool);
        self
    }

    /// 构造服务客户端：
    /// - 模块化单体模式（`MONOLITH_SERVICE_URL` 已设置）：所有服务客户端指向统一入口（topems-server）
    /// - 独立部署模式：`from_env_default()`（环境变量 → 默认端口）
    fn build_client<
        T: topems_shared_service_client::service_client::trait_api::ServiceApi + Default,
    >(
        mono_base: &Option<String>,
    ) -> ServiceClientResult<TypedServiceClient<T>> {
        if let Some(base) = mono_base {
            TypedServiceClient::new(T::default(), base.clone())
        } else {
            TypedServiceClient::from_env_default()
        }
    }

    #[allow(clippy::unwrap_used)]
    pub async fn new(db: Db, event_publisher: Option<Arc<EventPublisher>>) -> Self {
        let aggregator = PortalServiceAggregator::new();
        aggregator.init_default_services().await;

        let cache_config = CacheConfig::default();
        let dashboard_cache = CacheManager::new(&cache_config);

        let auth_state = AuthState::from_env();
        let jwt_secret = auth_state.jwt_secret.clone();
        // 全局注册 service token 签发密钥（联邦实体解析 / 跨服务聚合读统一走 portal-service 身份）
        crate::modules::graphql_helpers::init_service_auth(&jwt_secret);
        // 模块化单体模式统一服务入口（由 topems-server 在 portal_real_module 构建时设置）
        let mono_base = std::env::var("MONOLITH_SERVICE_URL").ok();
        Self {
            auth_state,
            service_registry: Arc::new(LocalServiceRegistry::new()),
            service_aggregator: Arc::new(aggregator),
            http_client: topems_shared_core::shared_http_client(),
            db,
            event_publisher,
            dashboard_cache,
            notification_client: Self::build_client::<NotificationApi>(&mono_base)
                .and_then(|c| {
                    c.with_service_token(&jwt_secret, "portal-service", &["notification:read"])
                })
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(NotificationApi, "http://localhost:8000".to_string())
                        .unwrap()
                }),
            workflow_client: Self::build_client::<WorkflowApi>(&mono_base)
                .and_then(|c| {
                    c.with_service_token(&jwt_secret, "portal-service", &["workflow:read"])
                })
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(WorkflowApi, "http://localhost:8000".to_string())
                        .unwrap()
                }),
            mes_client: Self::build_client::<MesApi>(&mono_base)
                .and_then(|c| c.with_service_token(&jwt_secret, "portal-service", &["mes:admin"]))
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(MesApi, "http://localhost:8030".to_string()).unwrap()
                }),
            monitor_client: Self::build_client::<MonitorApi>(&mono_base)
                .and_then(|c| {
                    c.with_service_token(&jwt_secret, "portal-service", &["monitor:read"])
                })
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(MonitorApi, "http://localhost:8000".to_string())
                        .unwrap()
                }),
            iam_client: Self::build_client::<IamApi>(&mono_base)
                .and_then(|c| c.with_service_token(&jwt_secret, "portal-service", &["iam:read"]))
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(IamApi, "http://localhost:8000".to_string()).unwrap()
                }),
            hrm_client: Self::build_client::<HrmApi>(&mono_base)
                .and_then(|c| c.with_service_token(&jwt_secret, "portal-service", &["hrm:admin"]))
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(HrmApi, "http://localhost:8020".to_string()).unwrap()
                }),
            erp_client: Self::build_client::<ErpApi>(&mono_base)
                .and_then(|c| c.with_service_token(&jwt_secret, "portal-service", &["erp:admin"]))
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(ErpApi, "http://localhost:8010".to_string()).unwrap()
                }),
            crm_client: Self::build_client::<CrmApi>(&mono_base)
                .and_then(|c| c.with_service_token(&jwt_secret, "portal-service", &["crm:admin"]))
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(CrmApi, "http://localhost:8029".to_string()).unwrap()
                }),
            finance_client: Self::build_client::<FinanceApi>(&mono_base)
                .and_then(|c| {
                    c.with_service_token(&jwt_secret, "portal-service", &["finance:admin"])
                })
                .unwrap_or_else(|_| {
                    TypedServiceClient::new(FinanceApi, "http://localhost:8011".to_string())
                        .unwrap()
                }),
        }
    }

    /// 用户级待办统计缓存（P1：拆分前置优化）。
    ///
    /// `my_task_stats` 是 portal 高频聚合读（个人中心/业务统计），按用户维度缓存 60s，
    /// 减少拆分后对 workflow（core 库）的跨库调用。key=`wf:stats:{user_id}`。
    pub async fn cached_my_task_stats(
        &self,
        user_id: &str,
        headers: &axum::http::HeaderMap,
    ) -> Option<topems_shared_service_client::service_client::api::workflow_api::TaskStats> {
        let cache_key = format!("wf:stats:{}", user_id);
        if let Ok(Some(stats)) = self.dashboard_cache.get(&cache_key).await {
            return Some(stats);
        }
        let client = user_scoped_client(&self.workflow_client, headers);
        let stats = client.get_my_task_stats().await.ok()?;
        if let Err(e) = self
            .dashboard_cache
            .set(&cache_key, &stats, Some(std::time::Duration::from_secs(60)))
            .await
        {
            tracing::debug!("待办统计写缓存失败: {}", e);
        }
        Some(stats)
    }
}

/// 用户身份代理客户端。
///
/// `build_service_clients` 注入的 client 带 `with_service_token` 写入的
/// `x-system-channel: service_token` / `x-caller-service` / `x-system-reason`，
/// 直接 `set_auth_token(用户 token)` 会被下游以「系统通道仅限服务身份使用」403；
/// 而纯服务身份又不带租户，超管场景会 400「缺少租户上下文」。
/// 所以代理用户请求要新建**同地址的干净客户端** + 用户 token + 透传租户/公司头。
pub fn user_scoped_client<T>(
    base: &TypedServiceClient<T>,
    headers: &axum::http::HeaderMap,
) -> TypedServiceClient<T>
where
    T: topems_shared_service_client::service_client::trait_api::ServiceApi + Default + Clone,
{
    let mut client = match TypedServiceClient::<T>::new(T::default(), base.base_url().to_string()) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("构造用户身份上游客户端失败，回退服务身份客户端: {}", e);
            return (*base).clone();
        }
    };
    if let Some(token) = crate::utils::user_context::extract_bearer_token(headers) {
        client.set_auth_token(token);
    }
    for name in ["x-tenant-id", "x-company-id"] {
        if let Some(v) = headers.get(name).and_then(|h| h.to_str().ok()) {
            let v = v.trim();
            if !v.is_empty() {
                client.add_header(name, v);
            }
        }
    }
    client
}
