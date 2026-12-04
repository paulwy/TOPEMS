//! Portal GraphQL 管理面统一授权（B2-1b 第二十六批）。
//!
//! 背景：`POST /api/portal/graphql` 是单一入口，外层只有 `auth_middleware`（认证），
//! 里层没有任何权限码；而 `MutationRoot` 上 109 个变更里，除 3 个个人待办外全是运维 /
//! 治理 / 安全配置 / 联邦 / 边缘 / CDN / schema 版本发布这类管理动作，其中
//! `createEntity` / `updateEntity` / `deleteEntity` 还会以 `portal-service` 身份携带
//! `FEDERATION_WRITE_PERMS`（各模块 `:admin`）打到下游 —— 等于任意已登录用户可以借
//! GraphQL 提权执行下游管理员写。
//!
//! 决策（默认拒绝，单点拦截）：
//! - 个人待办三条（create / complete / delete）放行，但必须带登录身份，且 resolver 内
//!   按 `claims.sub` 归属隔离（见 `graphql_mutation_impls`）；
//! - 其余 mutation 一律要求 `portal:admin`（含 superuser / `*` 通配短路，由
//!   `Claims::has_permission` 负责）；
//! - 新增 mutation 默认落到「需要 portal:admin」，不需要逐个登记，避免漏配即开洞。
//!
//! 只拦 Mutation 根的字段解析，Query / Subscription 不受影响（它们的入口另有码或外层层）。

use std::sync::Arc;

use async_graphql::extensions::{
    Extension, ExtensionContext, ExtensionFactory, NextResolve, ResolveInfo,
};
use async_graphql::{ServerError, ServerResult, Value};
use topems_shared_auth::Claims;

/// async-graphql 的 `ResolveInfo::parent_type` 是 **Rust 类型名**，不是 GraphQL 根类型名
/// （写 `"Mutation"` 会让整个 guard 静默失效 —— 端到端用例抓过一次）。
pub const MUTATION_PARENT_TYPE: &str = "MutationRoot";

/// 管理面统一要求的权限码（字典里 admin / superadmin 已持有，employee 不持有）。
pub const ADMIN_PERMISSION: &str = "portal:admin";

/// 允许非管理员调用的 mutation（个人自助面）。
///
/// 只有待办三条：它们是「自己的数据」，要 `portal:admin` 会让所有普通用户 403。
/// 其隔离靠 resolver 内的 `user_id = claims.sub`，不靠权限码。
pub const PERSONAL_MUTATIONS: &[&str] = &["createTodo", "completeTodo", "deleteTodo"];

/// GraphQL mutation 授权扩展。
#[derive(Default)]
pub struct MutationAdminGuard;

impl MutationAdminGuard {
    pub fn new() -> Self {
        Self
    }
}

impl ExtensionFactory for MutationAdminGuard {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(MutationAdminGuard)
    }
}

/// mutation 字段的授权判定（纯函数，便于单测）。
///
/// - 个人待办三条：只要求已认证（归属隔离在 resolver 内做）；
/// - 其余：要求 `portal:admin`（`has_permission` 已含 superuser / `*` 通配短路）。
pub fn authorize_mutation(field: &str, claims: Option<&Claims>) -> Result<(), String> {
    if PERSONAL_MUTATIONS.contains(&field) {
        return match claims {
            Some(_) => Ok(()),
            None => Err(format!("未认证：{field} 需要登录身份")),
        };
    }

    match claims {
        Some(c) if c.has_permission(ADMIN_PERMISSION) => Ok(()),
        _ => Err(format!("权限不足：{field} 需要 {ADMIN_PERMISSION} 权限")),
    }
}

#[async_trait::async_trait]
impl Extension for MutationAdminGuard {
    async fn resolve(
        &self,
        ctx: &ExtensionContext<'_>,
        info: ResolveInfo<'_>,
        next: NextResolve<'_>,
    ) -> ServerResult<Option<Value>> {
        if info.parent_type == MUTATION_PARENT_TYPE {
            let field = info.name;
            let claims = ctx.data_opt::<Claims>();
            if let Err(message) = authorize_mutation(field, claims) {
                tracing::warn!(
                    mutation = field,
                    user = claims.map(|c| c.username.as_str()).unwrap_or("-"),
                    message = %message,
                    "GraphQL mutation 拒绝"
                );
                return Err(ServerError::new(message, None));
            }
        }

        next.run(ctx, info).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 个人白名单只能收待办三条；任何管理面 mutation 混进来都会静默开放的入口。
    #[test]
    fn personal_mutations_are_exactly_the_three_todos() {
        assert_eq!(
            PERSONAL_MUTATIONS,
            &["createTodo", "completeTodo", "deleteTodo"]
        );
    }

    #[test]
    fn guard_targets_the_rust_type_name() {
        assert_eq!(MUTATION_PARENT_TYPE, "MutationRoot");
    }

    fn claims(sub: &str, permissions: &[&str]) -> Claims {
        Claims {
            sub: sub.to_string(),
            username: sub.to_string(),
            role: "employee".to_string(),
            roles: vec!["employee".to_string()],
            permissions: permissions.iter().map(|p| (*p).to_string()).collect(),
            is_superuser: false,
            exp: 0,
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

    #[test]
    fn admin_mutation_requires_portal_admin() {
        let employee = claims("u1", &["crm:read"]);
        assert!(authorize_mutation("createEntity", None).is_err());
        assert!(authorize_mutation("createEntity", Some(&employee)).is_err());
        // 下游模块 admin 伞码不算数：portal 的管理面要 portal:admin 本身
        let crm_admin = claims("u2", &["crm:admin"]);
        assert!(authorize_mutation("createEntity", Some(&crm_admin)).is_err());

        let portal_admin = claims("u3", &["portal:admin"]);
        assert_eq!(
            authorize_mutation("createEntity", Some(&portal_admin)),
            Ok(())
        );
        assert_eq!(
            authorize_mutation("cdnCachePurgeAll", Some(&portal_admin)),
            Ok(())
        );
    }

    #[test]
    fn personal_mutation_only_requires_identity() {
        let employee = claims("u1", &[]);
        assert!(authorize_mutation("createTodo", None).is_err());
        assert_eq!(authorize_mutation("createTodo", Some(&employee)), Ok(()));
        assert_eq!(authorize_mutation("deleteTodo", Some(&employee)), Ok(()));
    }

    /// 端到端：guard 真的挂在 schema 的 resolve 链上（不依赖 resolver 内部有无 code）。
    #[tokio::test]
    async fn guard_rejects_admin_mutation_before_resolver() {
        use crate::modules::graphql_schema::{MutationRoot, QueryRoot, SubscriptionRoot};
        use async_graphql::Schema;

        let employee = claims("u1", &["crm:read"]);
        let schema = Schema::build(QueryRoot, MutationRoot, SubscriptionRoot)
            .extension(MutationAdminGuard::new())
            .data(employee)
            .finish();

        let resp = schema.execute("mutation { resetGraphqlMetrics }").await;
        assert_eq!(resp.errors.len(), 1, "应被 guard 拦下：{resp:?}");
        let first = resp
            .errors
            .first()
            .map(|e| e.message.clone())
            .unwrap_or_default();
        assert!(
            first.contains("portal:admin"),
            "错误应是权限不足而非别的：{first}"
        );

        // 换 admin：guard 放行，错误变成「缺 AppState」（说明确实进了 resolver）
        let admin = claims("u2", &["portal:admin"]);
        let schema = Schema::build(QueryRoot, MutationRoot, SubscriptionRoot)
            .extension(MutationAdminGuard::new())
            .data(admin)
            .finish();
        let resp = schema.execute("mutation { resetGraphqlMetrics }").await;
        assert!(
            resp.errors
                .iter()
                .all(|e| !e.message.contains("portal:admin")),
            "admin 不应被 guard 拦：{resp:?}"
        );
    }

    #[test]
    fn superuser_short_circuit_passes_admin_gate() {
        let mut su = claims("root", &[]);
        su.is_superuser = true;
        assert_eq!(
            authorize_mutation("createGovernancePolicy", Some(&su)),
            Ok(())
        );
    }
}
