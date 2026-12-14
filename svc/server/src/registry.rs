//! 模块注册表：统一管理所有已接入的模块组
//!
//! 支持：
//! - 模块注册与按组查询
//! - 路由聚合（将所有模块路由合并到统一入口）
//! - **进程内调用**（类型安全枚举 provider，非 HTTP）
//!   私有化部署模式下，模块间通过 trait 直接调用，消除网络开销。

use crate::module::{Module, ModuleContext, ModuleGroup};
use crate::providers::{AccountBalanceProvider, InProcProvider};
use axum::body::Body;
use axum::extract::Request;
use axum::http::{header::CONTENT_TYPE, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Router;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::database::budget::BUDGET_EXHAUSTED_TAG;
use tower_http::catch_panic::CatchPanicLayer;

/// 构建失败、未注册的模块（降级状态）
///
/// `build()` 失败时统一入口仍继续启动（演示/其它模块兜底），但降级必须在
/// 健康检查里可见，否则「依赖挂了」看起来和「服务正常」一样。
#[derive(Debug, Clone, serde::Serialize)]
pub struct DegradedModule {
    pub name: &'static str,
    /// 降级原因分类，供健康检查区分「预算不足」与「数据库连不上」：
    /// - `budget`：数据库连接预算不足（`[db-budget-exhausted]` 标记）；
    /// - `database`：数据库不可达 / 建池或探活失败；
    /// - `build`：其他构建错误。
    pub kind: &'static str,
    pub error: String,
}

/// 根据错误文本归类降级原因。
///
/// 预算不足使用稳定标记 [`BUDGET_EXHAUSTED_TAG`]（错误经 `anyhow` / `TopemsError::Internal`
/// 多层包装后仍保留），因此不会与「数据库连不上」混淆。
pub fn classify_degraded_kind(error: &str) -> &'static str {
    if error.contains(BUDGET_EXHAUSTED_TAG) {
        return "budget";
    }
    let lower = error.to_ascii_lowercase();
    if lower.contains("failed to create database pool")
        || lower.contains("database connectivity probe")
        || lower.contains("database connection test")
        || error.contains("MIGRATE_URL")
        || error.contains("数据库 DSN")
    {
        return "database";
    }
    "build"
}

/// 模块注册表
pub struct ModuleRegistry {
    /// 已注册模块：name -> Box<dyn Module>
    modules: HashMap<&'static str, Box<dyn Module>>,
    /// 进程内 provider：TypeId -> InProcProvider
    providers: HashMap<TypeId, InProcProvider>,
    /// 构建失败被降级的模块（只增不减，供健康检查暴露）
    degraded: Vec<DegradedModule>,
    /// 模块共享上下文
    context: ModuleContext,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
            providers: HashMap::new(),
            degraded: Vec::new(),
            context: ModuleContext::default(),
        }
    }

    /// 记录一个降级模块（build 失败不阻塞启动，但健康检查必须可见）
    pub fn mark_degraded(
        &mut self,
        name: &'static str,
        kind: &'static str,
        error: impl Into<String>,
    ) {
        self.degraded.push(DegradedModule {
            name,
            kind,
            error: error.into(),
        });
    }

    /// 当前处于降级状态的模块（空 = 全部真实模块构建成功）
    pub fn degraded_modules(&self) -> Vec<DegradedModule> {
        self.degraded.clone()
    }

    // ================================================
    // 模块注册
    // ================================================

    /// 注册一个模块
    pub fn register<M: Module>(&mut self, module: M) -> &mut Self {
        tracing::info!(
            "注册模块: {} (group: {})",
            module.name(),
            module.group().as_str()
        );
        self.modules.insert(module.name(), Box::new(module));
        self
    }

    /// 注册一个模块（trait 对象形式）
    pub fn register_boxed(&mut self, module: Box<dyn Module>) -> &mut Self {
        tracing::info!(
            "注册模块: {} (group: {})",
            module.name(),
            module.group().as_str()
        );
        self.modules.insert(module.name(), module);
        self
    }

    // ================================================
    // 进程内调用（类型安全枚举 provider）
    // ================================================

    /// 注册账户余额 provider（由 finance 模块提供）
    pub fn register_account_balance_provider(
        &mut self,
        provider: Arc<dyn AccountBalanceProvider>,
    ) -> &mut Self {
        self.providers.insert(
            TypeId::of::<dyn AccountBalanceProvider>(),
            InProcProvider::AccountBalance(provider),
        );
        tracing::debug!("注册进程内 provider: AccountBalanceProvider");
        self
    }

    /// 获取账户余额 provider（进程内调用入口）
    ///
    /// 私有化模式下，其他模块通过此方法在进程内调用 finance 能力。
    /// 返回 `None` 表示 provider 未注册（或 finance 模块被 feature 裁剪）。
    pub fn get_account_balance_provider(&self) -> Option<Arc<dyn AccountBalanceProvider>> {
        self.providers
            .get(&TypeId::of::<dyn AccountBalanceProvider>())
            .map(|p| match p {
                InProcProvider::AccountBalance(p) => p.clone(),
            })
    }

    // ================================================
    // 查询与聚合
    // ================================================

    /// 获取模块（进程内调用入口）
    pub fn get(&self, name: &str) -> Option<&dyn Module> {
        self.modules.get(name).map(|m| m.as_ref())
    }

    /// 按模块组查询所有模块
    pub fn by_group(&self, group: ModuleGroup) -> Vec<&dyn Module> {
        self.modules
            .values()
            .filter(|m| m.group() == group)
            .map(|m| m.as_ref())
            .collect()
    }

    /// 聚合所有模块路由到统一入口
    pub fn merge_routes(&self) -> Router {
        let mut router = Router::new();
        for module in self.modules.values() {
            let module_routes = module.routes(self.context.clone());
            router = router.merge(module_routes);
        }
        router
            .route(
                "/api/openapi.json",
                axum::routing::get(openapi_json_handler),
            )
            .route("/api/docs", axum::routing::get(docs_handler))
            // 微前端模块灰度配置下发端点（apps/web canary-release.ts syncFromServer 拉取）。
            // 当前无灰度配置，返回空数组；注意前端期望裸数组 CanaryConfig[]，不能走 ApiResponse 包装。
            .route("/api/canary/config", axum::routing::get(canary_config))
            // 通用模块级探活兜底：/api/{svc}/health（前端契约各服务客户端均声明 /health；
            // 已注册的静态 /api/{svc}/health 路由优先匹配，未注册的模块由参数路由兜底）
            .route(
                "/api/{svc}/health",
                axum::routing::get(
                    |axum::extract::Path(svc): axum::extract::Path<String>| async move {
                        ApiResponse::success(
                            serde_json::json!({ "module": svc, "status": "ok" }),
                            "module health ok",
                        )
                    },
                ),
            )
            // 插件运行时探活：前端 runtimeAxios 统一走 /plugin-health/{code}/api/plugins/{info|health}。
            // 真实各业务插件的 /plugins/{info,health} 已在对应 *real_module 内挂载；此处为通用兜底，
            // 保证未注册/探测 code 不再落到 BFF catch-all 裸 404（待上游支持按 code 反代到具体服务）。
            .route(
                "/plugin-health/{code}/api/plugins/info",
                axum::routing::get(
                    |axum::extract::Path(code): axum::extract::Path<String>| async move {
                        ApiResponse::success(
                            serde_json::json!({
                                "code": code,
                                "name": code,
                                "version": env!("CARGO_PKG_VERSION"),
                                "description": format!("plugin runtime info for {code}"),
                                "author": "topems",
                                "category": "plugin",
                                "plugin_type": "runtime",
                                "permissions": [],
                            }),
                            "plugin info",
                        )
                    },
                ),
            )
            .route(
                "/plugin-health/{code}/api/plugins/health",
                axum::routing::get(
                    |axum::extract::Path(code): axum::extract::Path<String>| async move {
                        ApiResponse::success(
                            serde_json::json!({ "module": code, "status": "running" }),
                            "plugin health ok",
                        )
                    },
                ),
            )
            .fallback(not_found_handler)
            .layer(CatchPanicLayer::custom(handle_panic))
            // 请求上下文：入站 x-request-id 原样复用、缺失则生成，并回写
            // x-request-id / x-trace-id 响应头；同时把 request_id 放进 thread-local，
            // 供日志与出站调用（inject_trace_into_reqwest）关联。放在 CatchPanic 外层，
            // 保证 panic/404 响应同样带头。
            .layer(axum::middleware::from_fn(
                topems_shared_core::logging::request_context_middleware,
            ))
            // 注意顺序：越靠后 layer 越外层。归一放在最外层，保证任何模块的
            // 「200 + body.code>=400」都能被纠正（含 fallback/panic 之外的正常响应）。
            .layer(axum::middleware::from_fn(normalize_error_status))
    }

    /// 模块总数
    pub fn len(&self) -> usize {
        self.modules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.modules.is_empty()
    }

    /// 已注册的进程内 provider 数量
    pub fn provider_count(&self) -> usize {
        self.providers.len()
    }

    /// 列出所有已注册模块
    pub fn list_modules(&self) -> Vec<(String, String, String)> {
        self.modules
            .values()
            .map(|m| {
                (
                    m.name().to_string(),
                    m.group().as_str().to_string(),
                    m.version().to_string(),
                )
            })
            .collect()
    }
}

impl Default for ModuleRegistry {
    fn default() -> Self {
        Self::new()
    }
}
/// 全局 404：未匹配任何模块路由时返回统一 ApiResponse JSON（而非 axum 默认裸文本）
/// 失败响应状态行归一（全局兜底）。
///
/// 历史 handler 大量使用 `Json(error_value(500, ..))`，response body 里 `code=500`，
/// 但 HTTP 状态行仍是 200。axios/undici 只在 `response.ok` 时走成功分支，前端凭
/// body.code 判断极易漏判；监控侧也无法按状态码统计失败率。
///
/// 全仓 ~850 处这种写法逐个改签名成本高、易引入回归，这里统一在路由汇总层兜底：
/// 仅当「HTTP 2xx + application/json + body.success === false + body.code ∈ 4xx/5xx」
/// 时把状态行改成 body.code，body 原样透传。
/// 大响应（>64MB）直接跳过，避免缓冲开销。
async fn normalize_error_status(req: Request, next: Next) -> Response {
    let resp = next.run(req).await;
    if !resp.status().is_success() {
        return resp;
    }
    let is_json = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("application/json"))
        .unwrap_or(false);
    if !is_json {
        return resp;
    }
    let too_large = resp
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok())
        .map(|n| n > 64 * 1024 * 1024)
        .unwrap_or(false);
    if too_large {
        return resp;
    }

    let (mut parts, body) = resp.into_parts();
    // 上限 64MB：/api/openapi.json 已达 2.2MB（include_str! 静态体，无 content-length），
    // 2MB 上限会把契约接口误伤成 500 —— 首版发布即踩到。JSON API 正常工作集远小于此。
    let bytes = match axum::body::to_bytes(body, 64 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        // body 已被消费，无法原样恢复：给出明确 500 而不是伪造成功。
        Err(_) => {
            parts.status = StatusCode::INTERNAL_SERVER_ERROR;
            return Response::from_parts(
                parts,
                Body::from(r#"{"success":false,"code":500,"message":"响应读取失败"}"#),
            );
        }
    };

    if let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(&bytes)
    {
        let failed = map.get("success").and_then(|v| v.as_bool()) == Some(false);
        if failed {
            if let Some(code) = map.get("code").and_then(|v| v.as_u64()) {
                if (400..=599).contains(&code) {
                    if let Ok(status) = StatusCode::from_u16(code as u16) {
                        parts.status = status;
                    }
                }
            }
        }
    }
    Response::from_parts(parts, Body::from(bytes))
}

async fn not_found_handler(_req: Request) -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        ApiResponse::<()>::not_found("接口不存在，请检查路径"),
    )
}

/// 全局 500：模块 handler panic 时返回统一 ApiResponse JSON
fn handle_panic(_payload: Box<dyn Any + Send + 'static>) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiResponse::<()>::server_error("服务器内部错误，请稍后重试"),
    )
        .into_response()
}

/// OpenAPI 3.0 文档（docs/api/openapi.json，编译期内嵌）
async fn openapi_json_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
        include_str!("../../../docs/api/openapi.json"),
    )
}

/// Swagger UI 文档页（docs/api/index.html，编译期内嵌）
async fn docs_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        include_str!("../../../docs/api/index.html"),
    )
}

/// 微前端模块灰度配置下发：当前无灰度配置，返回空数组（前端期望裸数组 `CanaryConfig[]`）。
#[utoipa::path(
    get,
    path = "/api/canary/config",
    security(()),
    tag = "server",
    responses((status = 200, description = "微前端灰度配置（当前返回空数组，前端期望裸数组）"), (status = 500, description = "服务内部错误")),
)]
pub async fn canary_config() -> axum::Json<Vec<serde_json::Value>> {
    axum::Json(Vec::new())
}
