//! SCM 运行时权限校验。
//!
//! B393：模块级兜底已下线。历史实现里 `check_scm_code` 还有第 4 条分支
//! 「旧模块级码（`scm:read` / `scm:write` / `scm:approve`）也放行」，导致
//! 端点即使声明了细码，持有模块码的角色仍能通过——声明与执行继续分叉，
//! 且「为什么这个端点接受 scm:write」永远答不出来。现在只剩三条放行条件：
//! 超管、`scm:admin`、该码本身。

use topems_shared_auth::auth::Claims;
use topems_shared_auth::permission::check_resource_permission_claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;
use uuid::Uuid;

/// 解析当前请求的租户绑定值（用于写入 `tenant_id` 或作为查询租户谓词）。
///
/// `tenant_middleware` 已把超管的 `x-tenant-id` 解析并**回填进 Claims**，
/// 因此这里只需读 `claims.tenant_id`，即可覆盖两类身份：
/// - 超管：等于显式选择的租户（缺失时中间件已 400，不会走到业务层）；
/// - 普通用户：等于自身租户（忽略伪造的 `x-tenant-id`）。
///
/// 缺失、非法或 nil uuid 一律返回 400，不再回退到 nil。「nil = 全量」的语义
/// 已在 SQL 谓词中清除，本函数是唯一的租户绑定入口。
pub fn require_tenant_bind<T>(claims: &Claims) -> Result<Uuid, axum::Json<ApiResponse<T>>> {
    let tenant_id = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .filter(|tid| !tid.is_nil());
    match tenant_id {
        Some(tid) => Ok(tid),
        None => Err(axum::Json(ApiResponse::bad_request("缺少租户上下文"))),
    }
}

/// SCM 细码校验——声明即执行。
///
/// 放行条件（任一满足）：
/// 1. 超管；
/// 2. 模块管理码 `scm:admin`；
/// 3. 该端点声明的细码本身。
///
/// **没有**模块级兜底：`scm:read` / `scm:write` / `scm:approve` 不再自动放行
/// 细码端点（B393 断链）。需要访问的角色必须被授予对应细码。
pub fn check_scm_code<T>(claims: &Claims, code: &str) -> Result<(), axum::Json<ApiResponse<T>>> {
    if claims.is_superuser {
        return Ok(());
    }
    if claims.has_permission("scm:admin") {
        return Ok(());
    }
    if claims.has_permission(code) {
        return Ok(());
    }
    Err(axum::Json(ApiResponse::error(
        403,
        &format!("权限不足：需要 {} 权限", code),
    )))
}

pub async fn check_supplier_permission<T>(
    _db: &Db,
    claims: &Claims,
    supplier_id: &Uuid,
) -> Result<(), axum::Json<ApiResponse<T>>> {
    check_resource_permission_claims(claims, supplier_id, "supplier", "scm:admin").await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(is_superuser: bool, permissions: &[&str]) -> Claims {
        Claims {
            sub: Uuid::new_v4().to_string(),
            username: "tester".to_string(),
            role: "user".to_string(),
            roles: vec!["user".to_string()],
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            is_superuser,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: Some("11111111-2222-3333-4444-555555555555".to_string()),
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    fn code_of<T>(r: &Result<(), axum::Json<ApiResponse<T>>>) -> u16 {
        r.as_ref().expect_err("应被拒绝").0.code
    }

    #[test]
    fn superuser_passes_any_code() {
        let c = claims(true, &[]);
        assert!(check_scm_code::<serde_json::Value>(&c, "scm:purchase-order:write").is_ok());
    }

    #[test]
    fn scm_admin_passes_any_code() {
        let c = claims(false, &["scm:admin"]);
        assert!(check_scm_code::<serde_json::Value>(&c, "scm:purchase-order:write").is_ok());
    }

    #[test]
    fn exact_code_passes() {
        let c = claims(false, &["scm:purchase-order:write"]);
        assert!(check_scm_code::<serde_json::Value>(&c, "scm:purchase-order:write").is_ok());
    }

    #[test]
    fn module_level_code_no_longer_passes() {
        // B393：只持 scm:write 的角色不再能进 write 细码端点。
        let c = claims(false, &["scm:write", "scm:read", "scm:approve"]);
        let r = check_scm_code::<serde_json::Value>(&c, "scm:purchase-order:write");
        assert_eq!(code_of(&r), 403);
    }

    #[test]
    fn other_fine_code_is_rejected() {
        let c = claims(false, &["scm:quote:read"]);
        let r = check_scm_code::<serde_json::Value>(&c, "scm:purchase-order:write");
        assert_eq!(code_of(&r), 403);
    }

    fn claims_with_tenant(tenant_id: Option<&str>) -> Claims {
        Claims {
            tenant_id: tenant_id.map(str::to_string),
            ..claims(false, &[])
        }
    }

    #[test]
    fn require_tenant_bind_rejects_missing_tenant() {
        let err = require_tenant_bind::<serde_json::Value>(&claims_with_tenant(None))
            .expect_err("缺少 tenant_id 必须返回错误");
        assert_eq!(err.0.code, 400);
        assert_eq!(err.0.message, "缺少租户上下文");
    }

    #[test]
    fn require_tenant_bind_rejects_invalid_tenant() {
        let err = require_tenant_bind::<serde_json::Value>(&claims_with_tenant(Some("not-a-uuid")))
            .expect_err("非法 tenant_id 必须返回错误");
        assert_eq!(err.0.code, 400);
    }

    #[test]
    fn require_tenant_bind_rejects_nil_tenant() {
        let err = require_tenant_bind::<serde_json::Value>(&claims_with_tenant(Some(
            "00000000-0000-0000-0000-000000000000",
        )))
        .expect_err("nil tenant_id 必须返回错误");
        assert_eq!(err.0.code, 400);
    }

    #[test]
    fn require_tenant_bind_returns_tenant() {
        let tenant = "11111111-2222-3333-4444-555555555555";
        let bound = require_tenant_bind::<serde_json::Value>(&claims_with_tenant(Some(tenant)))
            .expect("合法 tenant_id 应成功");
        assert_eq!(bound, Uuid::parse_str(tenant).unwrap());
    }
}
