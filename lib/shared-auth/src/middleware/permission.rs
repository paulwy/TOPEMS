use crate::auth::Claims;
use axum::{
    body::Body,
    extract::Request,
    http::{header, StatusCode},
    middleware::Next,
    response::IntoResponse,
};

use crate::auth::is_public_path;

fn extract_claims(req: &Request<Body>) -> Option<Claims> {
    req.extensions().get::<Claims>().cloned()
}

/// 路由层权限硬防线：要求 JWT Claims 精确包含 `permission` 码，否则 403。
///
/// # 权限码命名口径（P0-4 对齐约定，仅立规，不回改历史码）
/// - 规范细粒度码：`module:resource:action`（小写蛇形、冒号分隔，末段 ∈
///   `read/write/delete/approve/admin`），与 `core_permissions` 种子字典主流一致；
/// - `<module>:admin` 为历史模块级管理伞码，作为兼容条目保留，**不要**改名；
/// - `admin:<domain>:<action>` 为管理域前缀码，与既有 `admin:*` 系列同形；
/// - `iam:users_read` 这类"冒号+下划线动作"的内存目录码属遗留方言，禁止新增。
///
/// 非破坏约束：本函数只做精确串匹配，不做前缀/通配展开；新增被保护端点时，
/// 所用 code 必须已存在于 `core_permissions` 种子（字典补缺走幂等迁移，见
/// `database/migrations/20261020000024_iam_seed_missing_gate_permissions.sql`），
/// 但**不得**在此重命名已挂载的历史 code（会直接把现有 200 翻成 403）。
pub fn require_permission(
    permission: &'static str,
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let permission = permission;
        Box::pin(async move {
            // 与 auth_middleware 一致：public 路径（/health、auth 端点等）豁免。
            // axum nest 剥离前缀后 /api/{svc}/health → /health，auth_middleware 已豁免
            // （Claims 不注入），此处若不复核会对 public 路径误判 401。
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_permission(permission) {
                tracing::warn!(
                    "Permission denied: user={}, permission={}",
                    claims.username,
                    permission
                );
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要 {} 权限","code":403}}"#,
                        permission
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

/// 模块级放行中间件：拥有 `<module>:` 前缀的任一权限码（或 `all`/`*`、超管）即放行。
/// 用于将历史 `<module>:admin` 全局伞码过渡为模块级放行，解锁普通业务角色；
/// 语义上模块内各端点同权，逐端点细粒度化为后续演进方向（见 Claims::has_module_permission）。
pub fn require_module_access(
    module: &'static str,
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let module = module;
        Box::pin(async move {
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_module_permission(module) {
                tracing::warn!(
                    "Permission denied: user={}, module={}",
                    claims.username,
                    module
                );
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要 {} 模块权限","code":403}}"#,
                        module
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

/// 模块写动作门：`GET/HEAD/OPTIONS` 直接放行，其余方法要求该模块内**任一写动作码**。
///
/// 判据见 `Claims::has_module_write_permission`：写动作集为
/// `write/create/update/delete/approve/admin`，兼容模块粗码、资源细码与管理伞码。
///
/// 与 `require_module_access` 配对使用：模块门只负责「能进入模块 + 读」，
/// 写操作（创建/更新/删除/审批/设备控制/同步触发等）要求模块内写码，
/// 因此只持 `<module>:read` 的角色**仍然不能写**（不提权）。
///
/// # 2026-12-04 语义演进（B2-1）
/// 改前为「精确要求 `<module>:admin`」。实测角色表后确认：除 `finance_manager`
/// 外全部 `*_manager`（crm/ehs/erp/hrm/lims/mes/pdm/pm/qms/rd/scm/search/srm/ticket/tms/wms）
/// 都**未**授 `<module>:admin`，只持有本模块 create/update/delete 细码 ——
/// 旧语义使这些业务管理员在写端点全线 403，细码形同虚设（qms 尤为典型：
/// `qms:defect:write` 已授 qms_manager，运行期不生效）。改为「模块内任一写码」
/// 后，细码恢复运行时效力，`<module>:admin` 仍是伞码超集（`satisfied_by` 自动展开），
/// 两侧均不缩权、读身份不获得写。
pub fn require_module_write(
    module: &'static str,
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let module = module;
        Box::pin(async move {
            use axum::http::Method;
            if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_module_write_permission(module) {
                tracing::warn!(
                    "Module write denied: user={}, module={}",
                    claims.username,
                    module
                );
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要 {} 模块内写权限（write/create/update/delete/approve，或 {}:admin）","code":403}}"#,
                        module, module
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

/// 子域写门：按请求路径的最长前缀匹配资源域，要求该域的写码。
///
/// - `GET/HEAD/OPTIONS` 与 public 路径直接放行（读由 `require_module_access` 管）；
/// - 命中映射 → 要求 `<module>:<scope>:write|create|update|delete|approve` 或 `<module>:admin`；
/// - 未命中映射 → **退回模块级写门**（`require_module_write` 的判据），保守兜底，
///   不因漏配映射而放开；漏配由 `scopes` 所在模块的棘轮单测拦截。
///
/// 前缀匹配按长度从长到短，且要求边界为路径分隔符：`/spc` 不会误匹配 `/spcx`。
/// 典型用途：把「模块内任一写码可写全模块」细化为「资源域各认自己的写码」。
/// 匹配分数：段数越多越具体（`/projects/*/tasks` 胜过 `/projects`），
/// 同段数再比字面长度。
fn scope_pattern_score(path: &str, pattern: &str) -> Option<usize> {
    let seg_base = pattern.split('/').count() * 1_000_000;
    if pattern.contains('*') {
        let mut ps = pattern.split('/');
        let mut xs = path.split('/');
        // 模式段逐段匹配，path 允许更长（`/projects/{id}/tasks/3` 仍归 task 域）
        for p in ps.by_ref() {
            let Some(x) = xs.next() else { return None };
            if p != "*" && p != x {
                return None;
            }
        }
        Some(seg_base + pattern.len())
    } else if path == pattern
        || (path.starts_with(pattern) && path.as_bytes().get(pattern.len()) == Some(&b'/'))
    {
        Some(seg_base + pattern.len())
    } else {
        None
    }
}

/// 在 `scopes` 里为 `path` 找出最具体的资源域。
///
/// 支持两种模式：
/// - 普通前缀（`/orders`）：等于前缀或后接 `/`；不匹配 `/ordersx`；
/// - 整段通配（`/projects/*/tasks`）：段数相同、`*` 吃掉任意单段，
///   用于 pm 这类「项目资源树」——`/projects/{id}/tasks` 归 task 域，
///   `/projects/{id}` 仍归 project 域。
pub fn write_scope_for_path(
    path: &str,
    scopes: &'static [(&'static str, &'static str)],
) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for (pattern, scope) in scopes {
        if let Some(score) = scope_pattern_score(path, pattern) {
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((scope, score));
            }
        }
    }
    best.map(|(scope, _)| scope)
}

pub fn require_scope_write(
    module: &'static str,
    scopes: &'static [(&'static str, &'static str)],
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let module = module;
        let scopes = scopes;
        Box::pin(async move {
            use axum::http::Method;
            if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
                return next.run(req).await;
            }
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            let path = req.uri().path();
            let matched = write_scope_for_path(path, scopes);

            let allowed = match matched {
                Some(scope) => claims.has_scope_write_permission(module, scope),
                None => claims.has_module_write_permission(module),
            };
            if !allowed {
                tracing::warn!(
                    "Scope write denied: user={}, module={}, path={}, scope={:?}",
                    claims.username,
                    module,
                    path,
                    matched
                );
                let detail = match matched {
                    Some(scope) => format!("{module}:{scope}:write|create|update|delete"),
                    None => format!("{module}:<resource>:write 或 {module}:admin"),
                };
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要 {}","code":403}}"#,
                        detail
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

pub fn require_role(
    role: &'static str,
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let role = role;
        Box::pin(async move {
            // 与 auth_middleware 一致：public 路径（/health、auth 端点等）豁免。
            // axum nest 剥离前缀后 /api/{svc}/health → /health，auth_middleware 已豁免
            // （Claims 不注入），此处若不复核会对 public 路径误判 401。
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_role(role) {
                tracing::warn!("Role denied: user={}, role={}", claims.username, role);
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要 {} 角色","code":403}}"#,
                        role
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

pub fn require_superuser() -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        Box::pin(async move {
            // 与 auth_middleware 一致：public 路径（/health、auth 端点等）豁免。
            // axum nest 剥离前缀后 /api/{svc}/health → /health，auth_middleware 已豁免
            // （Claims 不注入），此处若不复核会对 public 路径误判 401。
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.is_superuser {
                tracing::warn!("Superuser access denied: user={}", claims.username);
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    r#"{"success":false,"message":"权限不足：需要超级管理员权限","code":403}"#,
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

pub fn require_any_permission(
    permissions: &'static [&'static str],
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let permissions = permissions;
        Box::pin(async move {
            // 与 auth_middleware 一致：public 路径（/health、auth 端点等）豁免。
            // axum nest 剥离前缀后 /api/{svc}/health → /health，auth_middleware 已豁免
            // （Claims 不注入），此处若不复核会对 public 路径误判 401。
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_any_permission(permissions) {
                tracing::warn!(
                    "Permission denied: user={}, required_any={:?}",
                    claims.username,
                    permissions
                );
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要以下任一权限: {}","code":403}}"#,
                        permissions.join(", ")
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

pub fn require_all_permissions(
    permissions: &'static [&'static str],
) -> impl Fn(
    Request<Body>,
    Next,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = axum::response::Response> + Send>>
       + Clone
       + Send
       + Sync {
    move |req: Request<Body>, next: Next| {
        let permissions = permissions;
        Box::pin(async move {
            // 与 auth_middleware 一致：public 路径（/health、auth 端点等）豁免。
            // axum nest 剥离前缀后 /api/{svc}/health → /health，auth_middleware 已豁免
            // （Claims 不注入），此处若不复核会对 public 路径误判 401。
            if is_public_path(req.uri().path()) {
                return next.run(req).await;
            }
            let claims = match extract_claims(&req) {
                Some(c) => c,
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"message":"未授权：缺少认证信息","code":401}"#,
                    )
                        .into_response();
                }
            };

            if !claims.has_all_permissions(permissions) {
                tracing::warn!(
                    "Permission denied: user={}, required_all={:?}",
                    claims.username,
                    permissions
                );
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CONTENT_TYPE, "application/json")],
                    format!(
                        r#"{{"success":false,"message":"权限不足：需要以下所有权限: {}","code":403}}"#,
                        permissions.join(", ")
                    ),
                )
                    .into_response();
            }

            next.run(req).await
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request, routing::get, Router};
    use tower::ServiceExt;

    fn make_claims(perms: &[&str], is_superuser: bool, roles: &[&str]) -> Claims {
        Claims {
            sub: "123e4567-e89b-12d3-a456-426614174000".to_string(),
            username: "tester".to_string(),
            role: "user".to_string(),
            roles: roles.iter().map(|s| s.to_string()).collect(),
            permissions: perms.iter().map(|s| s.to_string()).collect(),
            is_superuser,
            exp: 9999999999,
            iat: 0,
            email: None,
            department: None,
            tenant_id: None,
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    fn build_app<F>(mw: F) -> Router
    where
        F: Fn(
                Request<Body>,
                Next,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = axum::response::Response> + Send>,
            > + Clone
            + Send
            + Sync
            + 'static,
    {
        Router::new()
            .route("/protected", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(mw))
    }

    async fn send<F>(mw: F, claims: Option<Claims>) -> StatusCode
    where
        F: Fn(
                Request<Body>,
                Next,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = axum::response::Response> + Send>,
            > + Clone
            + Send
            + Sync
            + 'static,
    {
        let app = build_app(mw);
        let mut req = Request::builder()
            .uri("/protected")
            .body(Body::empty())
            .unwrap();
        if let Some(c) = claims {
            req.extensions_mut().insert(c);
        }
        app.oneshot(req).await.expect("infallible").status()
    }

    fn build_req(claims: Option<Claims>) -> Request<Body> {
        let mut req = Request::builder().uri("/x").body(Body::empty()).unwrap();
        if let Some(c) = claims {
            req.extensions_mut().insert(c);
        }
        req
    }

    // ===== extract_claims =====
    #[test]
    fn test_extract_claims_none_when_missing() {
        let req = build_req(None);
        assert!(extract_claims(&req).is_none());
    }

    #[test]
    fn test_extract_claims_some_when_present() {
        let req = build_req(Some(make_claims(&["p"], false, &[])));
        let c = extract_claims(&req);
        assert!(c.is_some());
        assert_eq!(c.unwrap().username, "tester");
    }

    // ===== require_permission =====
    #[tokio::test]
    async fn test_require_permission_unauthorized_without_claims() {
        let status = send(require_permission("iam:dashboard:read"), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_require_permission_forbidden_when_missing() {
        let claims = make_claims(&["other:perm"], false, &[]);
        let status = send(require_permission("iam:dashboard:read"), Some(claims)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_require_permission_ok_when_has() {
        let claims = make_claims(&["iam:dashboard:read"], false, &[]);
        let status = send(require_permission("iam:dashboard:read"), Some(claims)).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn test_require_permission_ok_for_superuser() {
        let claims = make_claims(&[], true, &[]);
        let status = send(
            require_permission("admin:iam:dashboard:approve"),
            Some(claims),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    // ===== require_role =====
    #[tokio::test]
    async fn test_require_role_unauthorized_without_claims() {
        let status = send(require_role("admin"), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_require_role_forbidden_when_missing() {
        let claims = make_claims(&[], false, &["user"]);
        let status = send(require_role("admin"), Some(claims)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_require_role_ok_when_has() {
        let claims = make_claims(&[], false, &["admin"]);
        let status = send(require_role("admin"), Some(claims)).await;
        assert_eq!(status, StatusCode::OK);
    }

    // ===== require_superuser =====
    #[tokio::test]
    async fn test_require_superuser_unauthorized_without_claims() {
        let status = send(require_superuser(), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_require_superuser_forbidden_for_normal_user() {
        let claims = make_claims(&[], false, &[]);
        let status = send(require_superuser(), Some(claims)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_require_superuser_ok_for_superuser() {
        let claims = make_claims(&[], true, &[]);
        let status = send(require_superuser(), Some(claims)).await;
        assert_eq!(status, StatusCode::OK);
    }

    // ===== require_any_permission =====
    #[tokio::test]
    async fn test_require_any_permission_forbidden_when_none_match() {
        let claims = make_claims(&["a", "b"], false, &[]);
        let status = send(require_any_permission(&["x", "y"]), Some(claims)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_require_any_permission_ok_when_one_matches() {
        let claims = make_claims(&["a", "b"], false, &[]);
        let status = send(require_any_permission(&["x", "b"]), Some(claims)).await;
        assert_eq!(status, StatusCode::OK);
    }

    // ===== require_all_permissions =====
    #[tokio::test]
    async fn test_require_all_permissions_forbidden_on_partial_match() {
        let claims = make_claims(&["a", "b"], false, &[]);
        let status = send(require_all_permissions(&["a", "b", "c"]), Some(claims)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_require_all_permissions_ok_when_all_match() {
        let claims = make_claims(&["a", "b", "c"], false, &[]);
        let status = send(require_all_permissions(&["a", "b", "c"]), Some(claims)).await;
        assert_eq!(status, StatusCode::OK);
    }

    // ===== require_module_write（B2-1：模块内任一写码，读码不得越写门）=====
    async fn send_write<F>(mw: F, claims: Option<Claims>) -> StatusCode
    where
        F: Fn(
                Request<Body>,
                Next,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = axum::response::Response> + Send>,
            > + Clone
            + Send
            + Sync
            + 'static,
    {
        let app = Router::new()
            .route("/protected", axum::routing::post(|| async { "ok" }))
            .layer(axum::middleware::from_fn(mw));
        let mut req = Request::builder()
            .method("POST")
            .uri("/protected")
            .body(Body::empty())
            .unwrap();
        if let Some(c) = claims {
            req.extensions_mut().insert(c);
        }
        app.oneshot(req).await.expect("infallible").status()
    }

    #[tokio::test]
    async fn test_module_write_ok_with_resource_write_code() {
        let claims = make_claims(&["qms:defect:write"], false, &["qms_manager"]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_module_write_ok_with_any_module_write_code() {
        let claims = make_claims(&["qms:standard:update"], false, &[]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_module_write_ok_with_module_admin_umbrella() {
        let claims = make_claims(&["qms:admin"], false, &["tenant_admin"]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_module_write_forbidden_with_only_module_read() {
        let claims = make_claims(&["qms:read", "qms:defect:read"], false, &[]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn test_module_write_forbidden_when_other_module_admin() {
        let claims = make_claims(&["wms:admin"], false, &[]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn test_module_write_ok_for_superuser_without_codes() {
        let claims = make_claims(&[], true, &[]);
        assert_eq!(
            send_write(require_module_write("qms"), Some(claims)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_module_write_get_always_passes() {
        let claims = make_claims(&["qms:read"], false, &[]);
        assert_eq!(
            send(require_module_write("qms"), Some(claims)).await,
            StatusCode::OK
        );
    }

    // ===== require_scope_write（B2-1b：按资源域判写码）=====
    const QMS_SCOPES: &[(&str, &str)] = &[
        ("/quality-tasks/today-pass-rate", "dashboard"),
        ("/quality-tasks", "quality_task"),
        ("/fmea", "fmea"),
        ("/spc", "spc"),
        ("/standards", "standard"),
    ];

    /// pm 形态：项目资源树，二级段需要整段通配。
    const PM_SCOPES: &[(&str, &str)] = &[
        ("/projects/*/tasks", "task"),
        ("/projects/*/risks", "risk"),
        ("/projects/*/budgets", "budget"),
        ("/projects/*/contracts", "contract"),
        ("/projects", "project"),
        ("/tasks", "task"),
    ];

    #[test]
    fn wildcard_segment_matching() {
        let pick = |p: &str| write_scope_for_path(p, PM_SCOPES);
        assert_eq!(pick("/projects"), Some("project"));
        assert_eq!(pick("/projects/9"), Some("project"));
        assert_eq!(pick("/projects/9/tasks"), Some("task"));
        assert_eq!(pick("/projects/9/tasks/3"), Some("task"));
        assert_eq!(pick("/projects/9/risks"), Some("risk"));
        assert_eq!(pick("/projects/9/budgets/2"), Some("budget"));
        // 未列出的二级段退回项目域（保守兜底仍判 project 码）
        assert_eq!(pick("/projects/9/milestones"), Some("project"));
        // 段数不同、通配不跨段
        assert_eq!(pick("/projects/9/tasksx"), Some("project"));
        assert_eq!(pick("/tasks"), Some("task"));
        assert_eq!(pick("/unknown"), None);
    }

    #[test]
    fn prefix_matching_still_wins_by_depth() {
        let pick = |p: &str| write_scope_for_path(p, QMS_SCOPES);
        assert_eq!(pick("/quality-tasks/today-pass-rate"), Some("dashboard"));
        assert_eq!(pick("/quality-tasks/abc"), Some("quality_task"));
        assert_eq!(pick("/spc"), Some("spc"));
        assert_eq!(pick("/spcx"), None);
    }

    async fn send_any<F>(mw: F, claims: Option<Claims>, method: &str, uri: &str) -> StatusCode
    where
        F: Fn(
                Request<Body>,
                Next,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = axum::response::Response> + Send>,
            > + Clone
            + Send
            + Sync
            + 'static,
    {
        let app = Router::new()
            .fallback(|| async { "ok" })
            .layer(axum::middleware::from_fn(mw));
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        if let Some(c) = claims {
            req.extensions_mut().insert(c);
        }
        app.oneshot(req).await.expect("infallible").status()
    }

    #[tokio::test]
    async fn test_scope_write_ok_with_matching_domain_code() {
        let claims = make_claims(&["qms:spc:create"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "POST",
                "/spc/charts"
            )
            .await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_scope_write_forbidden_cross_domain() {
        let claims = make_claims(&["qms:standard:update"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "POST",
                "/spc/charts"
            )
            .await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn test_scope_write_forbidden_with_read_only_domain_code() {
        let claims = make_claims(&["qms:spc:read", "qms:spc:delete"], false, &[]);
        let status = send_any(
            require_scope_write("qms", QMS_SCOPES),
            Some(make_claims(&["qms:spc:read"], false, &[])),
            "POST",
            "/spc/charts",
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "DELETE",
                "/spc/charts/1"
            )
            .await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_scope_write_longest_prefix_wins() {
        // /quality-tasks/today-pass-rate 属 dashboard：只有 dashboard 写码才放行
        let dash = make_claims(&["qms:dashboard:write"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(dash),
                "POST",
                "/quality-tasks/today-pass-rate"
            )
            .await,
            StatusCode::OK
        );
        let task = make_claims(&["qms:quality_task:write"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(task),
                "POST",
                "/quality-tasks/today-pass-rate"
            )
            .await,
            StatusCode::FORBIDDEN
        );
        // /quality-tasks 本身归 quality_task
        let task2 = make_claims(&["qms:quality_task:write"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(task2),
                "POST",
                "/quality-tasks"
            )
            .await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_scope_write_unmapped_falls_back_to_module_gate() {
        let claims = make_claims(&["qms:defect:write"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "POST",
                "/unknown/x"
            )
            .await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_scope_write_ok_with_module_admin_umbrella() {
        let claims = make_claims(&["qms:admin"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "POST",
                "/spc/charts"
            )
            .await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_scope_write_get_always_passes() {
        let claims = make_claims(&["qms:spc:read"], false, &[]);
        assert_eq!(
            send_any(
                require_scope_write("qms", QMS_SCOPES),
                Some(claims),
                "GET",
                "/spc/charts"
            )
            .await,
            StatusCode::OK
        );
    }
}
