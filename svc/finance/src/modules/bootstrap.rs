//! P2-8: 财务默认科目/期间按租户补播（bootstrap）
//!
//! 默认科目（1001 库存现金 / 1002 银行存款 / 2202 应付账款 / 6001 主营业务收入 / 6601 管理费用）
//! 与当前月开放会计期间的幂等播种。迁移 `20261021000004` 已将种子逻辑抽为
//! `finance.bootstrap_defaults(p_tenant_id)` 函数并对存量租户全量补播；
//! 本端点暴露按需播种能力：新租户建立后（或存量租户缺默认科目/期间时）可调用，
//! 幂等（缺失才插，不覆盖既有自定义科目/期间）。
//!
//! ## 权限边界
//!
//! 该端点能对**任意** `tenant_id` 写库，因此不能只靠模块写门（任一 `finance:` 写码）：
//!   - 目标租户 = 会话租户 → 模块写码即可；
//!   - 目标租户 ≠ 会话租户，或未指定且会话无租户（`p_tenant_id = NULL` 会遍历
//!     **全部**既有租户）→ 要求 `finance:admin`（或超管）。
//!
//! 函数不是 `SECURITY DEFINER`，实际写在调用者的 RLS 上下文里执行。跨租户时
//! `rls_tenant_isolation` 的 `WITH CHECK` 会拒绝（SQLSTATE 42501），这里映射成
//! 403 而不是 500——否则调用方看到的是「服务器内部错误」，查不出是权限问题。

use axum::{extract::State, Extension, Json};
use serde::Deserialize;
use serde_json::json;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use crate::shared::{err_resp, AppState};

/// RLS 拒绝写（`insufficient_privilege`）：跨租户补播时由
/// `finance.core_finance_accounts` 的 `WITH CHECK` 抛出。
const SQLSTATE_INSUFFICIENT_PRIVILEGE: &str = "42501";

pub fn create_routes() -> axum::Router<AppState> {
    axum::Router::new().route("/bootstrap", axum::routing::post(bootstrap_defaults))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BootstrapRequest {
    /// 可选：仅补播指定租户；缺省时由服务端解析会话租户。
    pub tenant_id: Option<String>,
}

/// 补播财务默认科目/期间（幂等）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/api/finance/bootstrap",
    request_body = BootstrapRequest,
    responses(
        (status = 200, description = "补播成功。`backfilled_tenants` 是本次**遍历处理**的租户数（每户至少跑一遍幂等检查），不等于新插入的行数", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "tenant_id 不是 UUID"),
        (status = 401, description = "未授权"),
        (status = 403, description = "跨租户/全量补播需要 finance:admin，或目标租户不在会话租户范围（RLS 拒绝）"),
        (status = 500, description = "服务器内部错误"),
    ),
    tag = "Finance"
)]
pub async fn bootstrap_defaults(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<BootstrapRequest>,
) -> ApiResponse<serde_json::Value> {
    // 目标租户：请求显式指定优先，否则取会话租户。两处都做 trim，
    // 避免 "  <uuid>  " 这类输入在空串判定与 UUID 解析之间表现不一致。
    let explicit = req
        .tenant_id
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned);
    let target = explicit.clone().or_else(|| claims.tenant_id.clone());
    let target_label = target.clone().unwrap_or_else(|| "ALL".to_string());

    // 格式先挡 400，再判权限（顺序影响错误码语义：非法的 id 不该报「需要 admin」）。
    let target_uuid = match target.as_deref() {
        Some(tid) => match uuid::Uuid::parse_str(tid) {
            Ok(u) => Some(u),
            Err(_) => return ApiResponse::bad_request("tenant_id 格式无效"),
        },
        None => None,
    };

    if let Err(msg) = ensure_target_allowed(&claims, target.as_deref()) {
        return ApiResponse::forbidden(&msg);
    }

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return err_resp(e),
    };
    let result = match target_uuid {
        Some(uuid) => {
            sqlx::query_scalar("SELECT finance.bootstrap_defaults($1)")
                .bind(uuid)
                .fetch_one(&mut scope)
                .await
        }
        None => {
            // 请求事务的通道由 tenant_middleware 写入的 GUC 决定：
            // 服务身份 → 系统通道；超管未选租户已被中间件拦成 400，不会走到这里。
            // 无会话租户且未显式指定：回退补播全部既有租户（上面已要求 finance:admin）。
            sqlx::query_scalar("SELECT finance.bootstrap_defaults(NULL)")
                .fetch_one(&mut scope)
                .await
        }
    };

    // 先判查询结果再决定是否提交：原实现无论查询成败都先 `commit()`，
    // 失败时会把一个已出错的 tx 提交上去，错误也被后续 commit 报错掩盖。
    let backfilled: i32 = match result {
        Ok(n) => n,
        Err(e) => {
            let mapped = map_bootstrap_err(e);
            // 出错不提交：显式回滚，释放 savepoint 之外的状态由其 Drop 处理。
            let _ = scope.rollback().await;
            return mapped;
        }
    };
    if let Err(e) = scope.commit().await {
        return err_resp(e);
    }

    ApiResponse::success(
        json!({
            "backfilled_tenants": backfilled,
            "target": target_label,
        }),
        "补播成功（幂等，缺失才插）",
    )
}

/// 只有「目标 = 会话租户」可由普通财务写码执行；跨租户与全量补播要求 `finance:admin`。
fn ensure_target_allowed(claims: &Claims, target: Option<&str>) -> Result<(), String> {
    let is_admin = claims.has_permission("finance:admin");
    match target {
        None => {
            if is_admin {
                Ok(())
            } else {
                Err("未指定目标租户且会话无租户，补播全部租户需要 finance:admin".to_string())
            }
        }
        Some(t) => {
            if claims.tenant_id.as_deref() == Some(t) || is_admin {
                Ok(())
            } else {
                Err("只能补播当前会话租户；跨租户补播需要 finance:admin".to_string())
            }
        }
    }
}

/// 把 RLS 拒绝写（42501）从 500 纠正为 403，其余错误沿用 `err_resp`。
fn map_bootstrap_err(e: sqlx::Error) -> ApiResponse<serde_json::Value> {
    if let sqlx::Error::Database(db) = &e {
        if db.code().as_deref() == Some(SQLSTATE_INSUFFICIENT_PRIVILEGE) {
            return ApiResponse::forbidden(
                "目标租户不在当前会话的租户范围内（RLS 拒绝写入），跨租户补播需要 finance:admin",
            );
        }
    }
    err_resp(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims_with(tenant: Option<&str>, perms: &[&str]) -> Claims {
        Claims {
            sub: "u-1".to_string(),
            username: "tester".to_string(),
            role: "finance".to_string(),
            roles: vec!["finance".to_string()],
            permissions: perms.iter().map(|p| p.to_string()).collect(),
            is_superuser: false,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: tenant.map(str::to_owned),
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    #[test]
    fn own_tenant_allowed_with_module_write() {
        let claims = claims_with(
            Some("11111111-1111-1111-1111-111111111111"),
            &["finance:expense:create"],
        );
        assert!(
            ensure_target_allowed(&claims, Some("11111111-1111-1111-1111-111111111111")).is_ok()
        );
    }

    #[test]
    fn cross_tenant_requires_admin() {
        let claims = claims_with(
            Some("11111111-1111-1111-1111-111111111111"),
            &["finance:expense:create"],
        );
        assert!(
            ensure_target_allowed(&claims, Some("22222222-2222-2222-2222-222222222222")).is_err()
        );

        let admin = claims_with(
            Some("11111111-1111-1111-1111-111111111111"),
            &["finance:admin"],
        );
        assert!(
            ensure_target_allowed(&admin, Some("22222222-2222-2222-2222-222222222222")).is_ok()
        );
    }

    #[test]
    fn all_tenants_requires_admin() {
        let claims = claims_with(None, &["finance:expense:create"]);
        assert!(ensure_target_allowed(&claims, None).is_err());

        let admin = claims_with(None, &["finance:admin"]);
        assert!(ensure_target_allowed(&admin, None).is_ok());
    }

    #[test]
    fn explicit_tenant_outside_session_requires_admin() {
        // 平台侧身份（会话无租户）指定某租户：等同跨租户
        let claims = claims_with(None, &["finance:voucher:create"]);
        assert!(
            ensure_target_allowed(&claims, Some("22222222-2222-2222-2222-222222222222")).is_err()
        );
    }
}
