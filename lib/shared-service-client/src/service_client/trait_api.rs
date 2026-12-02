//! 基于 trait 的统一服务通信模式
//!
//! 用 `ServiceApi` trait + `TypedServiceClient<T>` 泛型替代 11 个具体 Client，
//! 消除 O(N²) 的手写 Client 样板代码。
//!
//! # 设计
//!
//! - `ServiceApi`：每个服务实现此 trait，提供 `service_name`、`api_prefix`、
//!   `default_port` 等元数据，用于服务发现与 URL 构建。
//! - `TypedServiceClient<T: ServiceApi>`：持有 `BaseServiceClient` 与 `T`，
//!   提供通用 HTTP 方法（get/post/put/delete）与 ApiResponse 解包辅助。
//! - `define_service_api!` 宏：一行声明服务元数据，自动生成 struct 与
//!   `ServiceApi` 实现。
//! - 各 `api/*_api.rs` 在 `TypedServiceClient<SpecificApi>` 上实现业务方法。
//!
//! # 使用示例
//!
//! ```ignore
//! use topems_shared_service_client::service_client::trait_api::{ServiceApi, TypedServiceClient};
//! use topems_shared_service_client::service_client::api::erp_api::ErpApi;
//!
//! # async fn demo() -> Result<(), topems_shared_core::error::TopemsError> {
//! let client = TypedServiceClient::<ErpApi>::discover_default().await?;
//! let assets = client.list_assets(1, 20).await?;
//! # Ok(())
//! # }
//! ```

use super::base_client::BaseServiceClient;
use super::error::ServiceClientResult;
use serde::{de::DeserializeOwned, Serialize};
use topems_shared_auth::service::issue_service_token;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

/// 服务 API trait — 所有服务 API 定义的基础。
///
/// 每个服务通过实现此 trait 提供服务发现所需的元数据。
/// `TypedServiceClient<T: ServiceApi>` 依赖这些元数据来构建请求 URL
/// 和回退地址。
pub trait ServiceApi: Send + Sync + 'static {
    /// 服务名称，用于 Consul 服务发现（如 `"topems-erp"`）。
    fn service_name(&self) -> &str;

    /// 服务的 API 前缀，如 `"/api/v1"` 或 `"/api/erp"`。
    fn api_prefix(&self) -> &str {
        "/api/v1"
    }

    /// 默认端口，当服务发现失败时的回退端口。
    fn default_port(&self) -> u16 {
        8000
    }

    /// 环境变量名（如 `"ERP_SERVICE_URL"`），优先级高于服务发现。
    fn env_var(&self) -> Option<&str> {
        None
    }

    /// 默认回退 URL（`http://localhost:{port}`）。
    fn fallback_url(&self) -> String {
        format!("http://localhost:{}", self.default_port())
    }
}

/// 类型化的服务客户端 — 基于 `ServiceApi` trait 的泛型 HTTP 客户端。
///
/// 持有 `BaseServiceClient` 执行实际 HTTP 调用，同时携带 `T: ServiceApi`
/// 作为服务元数据。业务方法通过 `impl TypedServiceClient<SpecificApi>`
/// 在各 `api/*_api.rs` 文件中定义。
///
/// # 生命周期
///
/// 1. `new(api, base_url)` — 直接指定 URL。
/// 2. `from_env(api)` — 优先读环境变量，回退到 `fallback_url()`。
/// 3. `discover(api)` — 优先环境变量 → Consul 服务发现 → 回退端口。
/// 4. `discover_default()` — `T::default()` + `discover(api)`。
#[derive(Clone)]
pub struct TypedServiceClient<T: ServiceApi> {
    inner: BaseServiceClient,
    api: T,
}

impl<T: ServiceApi + Default> TypedServiceClient<T> {
    /// 使用默认构造的 API 元数据并通过服务发现创建客户端。
    ///
    /// 解析顺序：环境变量 → Consul → 回退 `http://localhost:{port}`。
    pub async fn discover_default() -> ServiceClientResult<Self> {
        Self::discover(T::default()).await
    }

    /// 使用默认构造的 API 元数据，从环境变量创建客户端。
    pub fn from_env_default() -> ServiceClientResult<Self> {
        Self::from_env(T::default())
    }
}

impl<T: ServiceApi> TypedServiceClient<T> {
    /// 直接指定 base URL 创建客户端。
    pub fn new(api: T, base_url: impl Into<String>) -> ServiceClientResult<Self> {
        Ok(Self {
            inner: BaseServiceClient::new(base_url)?,
            api,
        })
    }

    /// 从环境变量创建客户端。
    ///
    /// 若 `api.env_var()` 返回 `Some` 且环境变量已设置，则使用其值；
    /// 否则回退到 `api.fallback_url()`。
    pub fn from_env(api: T) -> ServiceClientResult<Self> {
        if let Some(env_var) = api.env_var() {
            if let Ok(url) = std::env::var(env_var) {
                return Self::new(api, url);
            }
        }
        // 模块化单体：未单独配置上游地址时，统一指向 topems-server 聚合入口，
        // 否则会回落到各服务历史默认端口（如 hrm 8020），指向一个可能还活着的
        // 旧独立服务进程，行为随机器状态漂移。独立部署下该 env 不存在，行为不变。
        if let Ok(url) = std::env::var("MONOLITH_SERVICE_URL") {
            let url = url.trim();
            if !url.is_empty() {
                return Self::new(api, url);
            }
        }
        let url = api.fallback_url();
        Self::new(api, url)
    }

    /// 通过服务发现创建客户端。
    ///
    /// 解析顺序：
    /// 1. 环境变量（`api.env_var()` 指定的变量）
    /// 2. Consul 服务发现（需 `CONSUL_URL` 环境变量）
    /// 3. 回退到 `http://localhost:{api.default_port()}`
    pub async fn discover(api: T) -> ServiceClientResult<Self> {
        let service_name = api.service_name().to_string();

        // 1. 优先环境变量
        if let Some(env_var) = api.env_var() {
            if let Ok(url) = std::env::var(env_var) {
                return Self::new(api, url);
            }
        }

        // 2. Consul 服务发现
        if let Some(url) = try_consul_discovery(&service_name).await {
            return Self::new(api, url);
        }

        // 3. 回退到本地默认端口
        let fallback = api.fallback_url();
        tracing::debug!(
            "[TypedServiceClient] service `{}` not resolvable via discovery, fallback: {}",
            service_name,
            fallback
        );
        Self::new(api, fallback)
    }

    /// 返回内部 API 元数据的引用。
    pub fn api(&self) -> &T {
        &self.api
    }

    /// 返回 base URL。
    pub fn base_url(&self) -> &str {
        self.inner.base_url()
    }

    /// 设置 auth token。
    pub fn set_auth_token(&mut self, token: impl Into<String>) {
        self.inner.set_auth_token(token);
    }

    /// Builder 风格设置 auth token。
    pub fn with_auth_token(mut self, token: impl Into<String>) -> Self {
        self.inner.set_auth_token(token);
        self
    }

    /// 服务间认证：用共享 JWT 密钥签发服务身份 token（最小权限 + 短时效）并设置。
    ///
    /// 替代转发前端用户 token（前端用户通常缺少目标服务内部权限 → 401 降级）。
    /// 各服务经 `AuthState::from_env()` 读取同一 `JWT_SECRET`，签发方与验证方密钥天然一致。
    ///
    /// - `jwt_secret`: 调用方 `auth_state.jwt_secret`（或 `std::env::var("JWT_SECRET")`）。
    /// - `service_name`: 调用方服务名（如 `"erp-service"`），用于审计日志。
    /// - `permissions`: 目标服务所需最小权限（如 `&["hrm:admin"]`）。
    ///
    /// ```ignore
    /// let client = TypedServiceClient::<HrmApi>::from_env_default()?
    ///     .with_service_token(&jwt_secret, "erp-service", &["hrm:admin"])?;
    /// ```
    pub fn with_service_token(
        mut self,
        jwt_secret: &str,
        service_name: &str,
        permissions: &[&str],
    ) -> Result<Self, TopemsError> {
        self.set_service_token(jwt_secret, service_name, permissions)?;
        Ok(self)
    }

    /// 同 [`TypedServiceClient::with_service_token`]，就地设置（`&mut self` 版本）。
    pub fn set_service_token(
        &mut self,
        jwt_secret: &str,
        service_name: &str,
        permissions: &[&str],
    ) -> Result<(), TopemsError> {
        let token = issue_service_token(jwt_secret, service_name, permissions, None)?;
        self.inner.set_auth_token(token);
        // 显式系统通道标记（W7 阶段三 P0）。
        //
        // 历史实现注入 `x-tenant-id: 000…`，靠"nil 租户 = 全量放行"的哨兵让目标服务跨租户
        // 可见；目标端一旦 fail-closed，这种暗号既会静默失效，也无法追溯调用方。现在改为
        // 三个显式头：通道类型、调用方身份、为什么需要系统通道（申请的最小权限）。
        // 目标端 `auth_middleware` 会校验身份、落 `tracing::warn!` 并计数。
        //
        // 目标端的租户/RLS 上下文由 service claims 推导（nil + `app.rls_system='on'`），
        // 不依赖 `x-tenant-id`。若同一 client 后续混用 `set_auth_token(用户 token)`，
        // 需显式 `add_header` 覆盖这些标记或改用新 client。
        self.inner.add_header("x-system-channel", "service_token");
        self.inner.add_header("x-caller-service", service_name);
        self.inner.add_header(
            "x-system-reason",
            format!("permissions={}", permissions.join(",")),
        );
        Ok(())
    }

    /// 添加自定义 header。
    pub fn add_header(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.inner.add_header(key, value);
    }

    // ============ 通用 HTTP 方法 ============

    /// GET 请求，直接反序列化为 `R`。
    /// GET 请求并反序列化为 `R`，**自动拆一层平台统一信封**
    /// （`{code, success, message, data}` → `data`）。
    ///
    /// 背景：`BaseServiceClient::get` 返回原始 JSON。多数上游接口都套
    /// `ApiResponse` 信封，直接反序列化成领域结构会拿到一个只有
    /// `code/success/message/data` 的空壳——字段全 none、列表全空，
    /// 且不报错（IAM 用户、Notification 未读、Monitor 健康数都栽在这里）。
    ///
    /// 口径：
    /// - 响应不是信封（无 `code`+`success` 或没有 `data` 键）→ 原样返回；
    /// - 是信封且成功（`code == 200` 且 `success == true`）→ 返回 `data`；
    /// - 是信封但失败 → 保持原样返回并 warn（保持旧行为可观测性，不改变错误面）。
    ///
    /// 需要原始信封的调用方用 [`Self::get_raw`]。
    pub async fn get<R: DeserializeOwned>(&self, path: &str) -> ServiceClientResult<R> {
        let value: serde_json::Value = self.inner.get(path).await?;
        let payload = unwrap_platform_envelope(value, path);
        serde_json::from_value(payload).map_err(TopemsError::from)
    }

    /// GET 请求，返回**未拆信封**的原始 JSON（需要读 `code` / `success` /
    /// 分页 `data.total` 等信封层字段时使用）。
    pub async fn get_raw(&self, path: &str) -> ServiceClientResult<serde_json::Value> {
        self.inner.get(path).await
    }

    /// POST 请求 with body，反序列化为 `R`。
    pub async fn post<R: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> ServiceClientResult<R> {
        self.inner.post(path, body).await
    }

    /// POST 请求 with body 及 per-request 额外 header（如 accept-language）。
    pub async fn post_with_headers<R: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
        extra_headers: &[(&str, &str)],
    ) -> ServiceClientResult<R> {
        self.inner
            .post_with_headers(path, body, extra_headers)
            .await
    }

    /// POST 请求 without body，反序列化为 `R`。
    pub async fn post_without_body<R: DeserializeOwned>(
        &self,
        path: &str,
    ) -> ServiceClientResult<R> {
        self.inner.post_without_body(path).await
    }

    /// PUT 请求 with body，反序列化为 `R`。
    pub async fn put<R: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> ServiceClientResult<R> {
        self.inner.put(path, body).await
    }

    /// DELETE 请求，反序列化为 `R`。
    pub async fn delete<R: DeserializeOwned>(&self, path: &str) -> ServiceClientResult<R> {
        self.inner.delete(path).await
    }

    // ============ ApiResponse 解包辅助 ============

    /// GET 请求并解包 `ApiResponse<T>` 的 `data` 字段。
    /// 业务 code 非 200（如 HTTP200+code404 的契约形态）时返回对应状态错误，避免误报 missing data。
    pub async fn get_and_unwrap<R: DeserializeOwned>(&self, path: &str) -> ServiceClientResult<R> {
        let resp: ApiResponse<R> = self.inner.get(path).await?;
        if resp.code != 200 {
            return Err(TopemsError::ServiceError {
                status_code: resp.code,
                message: resp.message,
            });
        }
        resp.data
            .ok_or_else(|| TopemsError::Config("API response missing `data` field".into()))
    }

    /// GET 请求并解包分页列表：优先取 `data.items`，兼容 `data.orders` / `data.warehouses` /
    /// `data.users` / `data.notifications` 与 `data` 直接为数组的形态。
    pub async fn get_items<R: DeserializeOwned>(&self, path: &str) -> ServiceClientResult<Vec<R>> {
        let resp: ApiResponse<serde_json::Value> = self.inner.get(path).await?;
        let data = resp
            .data
            .ok_or_else(|| TopemsError::Config("API response missing `data` field".into()))?;
        let arr = if let Some(a) = data.as_array() {
            a.clone()
        } else {
            // 候选键覆盖平台各服务的分页命名；找不到时不静默吞成空数组，
            // 打一条 warn 并把 data 的键带出来，避免「接口返回 200、列表恒空」无从排查。
            // 先按已知分页键找；再退一步取 `data` 里**第一个数组字段**——
            // 各服务列表键命名并不统一（swagger 里已见 stock_takes / equipments /
            // reports / vouchers ...），逐个补键必然漏，取首个数组最稳。
            let found = [
                "items",
                "orders",
                "warehouses",
                "users",
                "notifications",
                "list",
                "records",
                "rows",
                "data",
            ]
            .iter()
            .find_map(|k| data.get(k).and_then(|v| v.as_array()).cloned())
            .or_else(|| {
                data.as_object().and_then(|o| {
                    o.values()
                        .find(|v| v.is_array())
                        .and_then(|v| v.as_array())
                        .cloned()
                })
            });
            match found {
                Some(a) => a,
                None => {
                    let keys: Vec<String> = data
                        .as_object()
                        .map(|o| o.keys().cloned().collect())
                        .unwrap_or_default();
                    tracing::warn!(
                        path = path,
                        data_keys = ?keys,
                        "get_items：响应 data 内既非数组也无已知列表键，已按空列表返回（请核对上游分页字段名）"
                    );
                    Vec::new()
                }
            }
        };
        arr.into_iter()
            .map(|v| serde_json::from_value::<R>(v).map_err(TopemsError::from))
            .collect()
    }

    /// POST 请求并解包 `ApiResponse<T>` 的 `data` 字段。
    pub async fn post_and_unwrap<R: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> ServiceClientResult<R> {
        let resp: ApiResponse<R> = self.inner.post(path, body).await?;
        resp.data
            .ok_or_else(|| TopemsError::Config("API response missing `data` field".into()))
    }

    /// PUT 请求并解包 `ApiResponse<T>` 的 `data` 字段。
    pub async fn put_and_unwrap<R: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> ServiceClientResult<R> {
        let resp: ApiResponse<R> = self.inner.put(path, body).await?;
        resp.data
            .ok_or_else(|| TopemsError::Config("API response missing `data` field".into()))
    }

    /// POST 请求并检查 `ApiResponse.success`。
    pub async fn post_and_check_success<B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> ServiceClientResult<bool> {
        let resp: ApiResponse<serde_json::Value> = self.inner.post(path, body).await?;
        Ok(resp.success)
    }

    /// 健康检查（返回布尔值，不区分错误类型）。
    pub async fn get_health(&self) -> ServiceClientResult<bool> {
        match self.inner.get_without_response("/health").await {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    /// 发送 GET 请求并返回原始 Response（用于代理透传场景）
    /// 支持额外的 query 参数和 headers（如 x-tenant-id）
    pub async fn get_raw_response(
        &self,
        path: &str,
        query: Option<&[(&str, &str)]>,
        extra_headers: &[(&str, &str)],
    ) -> Result<reqwest::Response, reqwest::Error> {
        self.inner
            .get_raw_response(path, query, extra_headers)
            .await
    }

    /// 拼接 API 前缀与路径，例如 `api_prefix=/api/erp`、`path=/assets` → `/api/erp/assets`。
    pub fn build_path(&self, path: &str) -> String {
        let prefix = self.api.api_prefix().trim_end_matches('/');
        let path = path.trim_start_matches('/');
        format!("{}/{}", prefix, path)
    }
}

/// 尝试通过 Consul 服务发现获取服务 URL。
///
/// 当 `CONSUL_URL` 未设置或 Consul 不可达时返回 `None`。
async fn try_consul_discovery(service_name: &str) -> Option<String> {
    let consul = topems_shared_event::service_discovery::ConsulDiscoveryClient::from_env()?;
    consul.get_service_url(service_name).await
}

/// 声明服务 API 元数据的宏。
///
/// 生成一个实现 `ServiceApi` trait 的 unit struct，包含服务名、端口、
/// 环境变量和可选的 API 前缀。
///
/// # 示例
///
/// ```ignore
/// // 最简形式：服务名 + 端口
/// topems_shared_service_client::define_service_api!(FooApi, "foo", 9000);
///
/// // 带环境变量
/// topems_shared_service_client::define_service_api!(ErpApi, "topems-erp", 8010, Some("ERP_SERVICE_URL"));
///
/// // 带环境变量 + API 前缀
/// topems_shared_service_client::define_service_api!(
///     HrmApi, "topems-hrm", 8020,
///     Some("HRM_SERVICE_URL"), "/api/hrm"
/// );
/// ```
#[macro_export]
macro_rules! define_service_api {
    // 完整形式：name, service_name, port, env_var, api_prefix
    ($api_name:ident, $service_name:expr, $port:expr, $env_var:expr, $api_prefix:expr) => {
        #[derive(Debug, Clone, Default)]
        pub struct $api_name;

        impl $crate::service_client::trait_api::ServiceApi for $api_name {
            fn service_name(&self) -> &str {
                $service_name
            }

            fn default_port(&self) -> u16 {
                $port
            }

            fn env_var(&self) -> Option<&str> {
                $env_var
            }

            fn api_prefix(&self) -> &str {
                $api_prefix
            }
        }
    };
    // 带环境变量，API 前缀用默认 "/api/v1"
    ($api_name:ident, $service_name:expr, $port:expr, $env_var:expr) => {
        $crate::define_service_api!($api_name, $service_name, $port, $env_var, "/api/v1");
    };
    // 最简形式：服务名 + 端口
    ($api_name:ident, $service_name:expr, $port:expr) => {
        $crate::define_service_api!($api_name, $service_name, $port, None, "/api/v1");
    };
}

/// 平台统一信封拆解：`{code, success, message, data}` → `data`。
///
/// 非信封原样返回；信封但失败原样返回并告警（不新增错误面）。
fn unwrap_platform_envelope(value: serde_json::Value, path: &str) -> serde_json::Value {
    let Some(obj) = value.as_object() else {
        return value;
    };
    if !obj.contains_key("code") || !obj.contains_key("success") {
        return value;
    }
    let code_ok = obj
        .get("code")
        .and_then(serde_json::Value::as_i64)
        .is_none_or(|c| c == 200);
    let success_ok = obj
        .get("success")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    match obj.get("data") {
        Some(data) if code_ok && success_ok => data.clone(),
        Some(_) => {
            let code = obj
                .get("code")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let message = obj
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            tracing::warn!(
                path = path,
                code = code,
                message = message,
                "上游返回失败信封，按原样透传（调用方需自行判断）"
            );
            value
        }
        None => value,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // 全局互斥锁用于同步环境变量的访问，避免测试并行时的竞态条件
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct FakeApi;

    impl ServiceApi for FakeApi {
        fn service_name(&self) -> &str {
            "fake-service"
        }

        fn default_port(&self) -> u16 {
            9999
        }

        fn env_var(&self) -> Option<&str> {
            Some("FAKE_SERVICE_URL")
        }

        fn api_prefix(&self) -> &str {
            "/api/fake"
        }
    }

    impl Default for FakeApi {
        fn default() -> Self {
            FakeApi
        }
    }

    #[test]
    fn test_fallback_url() {
        let api = FakeApi;
        assert_eq!(api.fallback_url(), "http://localhost:9999");
    }

    #[test]
    fn service_token_marks_explicit_system_channel_without_nil_tenant_header() {
        let client = TypedServiceClient::new(FakeApi, "http://localhost:9999")
            .expect("client")
            .with_service_token("test-secret", "scm-service", &["hrm:read", "wms:read"])
            .expect("service token");
        assert_eq!(
            client.inner.header_value("x-system-channel"),
            Some("service_token")
        );
        assert_eq!(
            client.inner.header_value("x-caller-service"),
            Some("scm-service")
        );
        assert_eq!(
            client.inner.header_value("x-system-reason"),
            Some("permissions=hrm:read,wms:read")
        );
        assert_eq!(
            client.inner.header_value("x-tenant-id"),
            None,
            "不得再用 nil x-tenant-id 当全量暗号"
        );
    }

    #[test]
    fn test_build_path() {
        let api = FakeApi;
        let client = TypedServiceClient::new(api, "http://localhost:9999").unwrap();
        assert_eq!(client.build_path("/assets"), "/api/fake/assets");
        assert_eq!(client.build_path("assets"), "/api/fake/assets");
    }

    #[test]
    fn test_from_env_fallback() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("FAKE_SERVICE_URL");
        let client = TypedServiceClient::from_env(FakeApi).unwrap();
        assert_eq!(client.base_url(), "http://localhost:9999");
    }

    #[test]
    fn test_from_env_override() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("FAKE_SERVICE_URL", "http://10.0.0.1:7777");
        let client = TypedServiceClient::from_env(FakeApi).unwrap();
        assert_eq!(client.base_url(), "http://10.0.0.1:7777");
        std::env::remove_var("FAKE_SERVICE_URL");
    }

    #[test]
    fn test_macro_generates_service_api_impl() {
        define_service_api!(MacroApi, "macro-service", 8888, Some("MACRO_SERVICE_URL"));
        let api = MacroApi;
        assert_eq!(api.service_name(), "macro-service");
        assert_eq!(api.default_port(), 8888);
        assert_eq!(api.env_var(), Some("MACRO_SERVICE_URL"));
    }
}
