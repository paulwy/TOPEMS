//! 租户用户配额（`public.core_tenants.quota_users`）在成员创建路径的强制校验。
//!
//! 背景：`quota_users` 一直是「只读展示」字段（`GET /tenant/tenants/{id}/quota`
//! 与用量看板在用），创建路径没有任何校验，租户因此可以无限开号。本模块把配额
//! 下沉成一个可复用的校验函数，供 `iam::user::crud::create_user`（租户管理员建号）
//! 与 `tenant::handlers::invite_member`（邀请成员）共用，避免两处口径漂移。

use sqlx::PgExecutor;
use uuid::Uuid;

/// 配额校验失败原因。
#[derive(Debug)]
pub(crate) enum UserQuotaError {
    /// 已达上限（`limit` = 配额，`used` = 当前已占名额）。
    Exceeded { limit: i32, used: i64 },
    /// 配额读取或统计失败。调用方按 5xx 处理，**不静默放行**。
    Db(sqlx::Error),
}

impl From<sqlx::Error> for UserQuotaError {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e)
    }
}

/// 配额判定：`quota_users <= 0` 视作不限量。
///
/// 历史行可能被写成 0 或负数（`update_tenant` 直接 COALESCE 落库），把它们当成
/// 「一个都不许建」会把正常租户锁死，因此统一按不限量解释；真正要封禁租户走
/// `core_tenants.status`（suspended）。
pub(crate) fn quota_allows(quota_users: i32, used: i64) -> bool {
    quota_users <= 0 || used < i64::from(quota_users)
}

/// 统计租户当前占用名额的成员数并校验配额。
///
/// 占用口径：`core_tenant_users` 未软删且 `status` 不是 `inactive` 的成员行。
/// `invited` 也算占用 —— 邀请即预占座位，否则可以靠无限发邀请绕过配额；
/// `inactive` 视为已让出座位（停用成员不占名额，与套餐按活跃人数计费一致）。
///
/// 租户行不存在（或已软删）时直接放行：存在性是调用方自己的职责，这里不额外造错误。
pub(crate) async fn ensure_user_quota<'e, E>(
    executor: E,
    tenant_id: Uuid,
) -> Result<(), UserQuotaError>
where
    E: PgExecutor<'e>,
{
    let row: Option<(i32, i64)> = sqlx::query_as(
        r#"
        SELECT t.quota_users,
               (SELECT COUNT(*)
                  FROM public.core_tenant_users tu
                 WHERE tu.tenant_id = t.id
                   AND tu.deleted_at IS NULL
                   AND tu.status IS DISTINCT FROM 'inactive') AS used
          FROM public.core_tenants t
         WHERE t.id = $1
           AND t.deleted_at IS NULL
        "#,
    )
    .bind(tenant_id)
    .fetch_optional(executor)
    .await?;

    let Some((quota_users, used)) = row else {
        return Ok(());
    };

    if quota_allows(quota_users, used) {
        Ok(())
    } else {
        Err(UserQuotaError::Exceeded {
            limit: quota_users,
            used,
        })
    }
}

/// 配额超限的统一用户可见文案（两处调用点共用，避免各写一句）。
pub(crate) fn quota_exceeded_message(limit: i32, used: i64) -> String {
    format!(
        "租户用户数已达套餐上限（配额 {limit} 人，当前已占 {used} 人）。请先停用或移除成员，或联系平台管理员调整配额。"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn allows_when_below_quota() {
        assert!(quota_allows(20, 0));
        assert!(quota_allows(20, 19));
    }

    #[test]
    fn rejects_when_quota_reached() {
        assert!(!quota_allows(20, 20));
        assert!(!quota_allows(20, 21));
        assert!(!quota_allows(1, 1));
    }

    #[test]
    fn non_positive_quota_means_unlimited() {
        assert!(quota_allows(0, 0));
        assert!(quota_allows(0, 1000));
        assert!(quota_allows(-1, 1000));
    }

    #[test]
    fn exceeded_message_contains_limit_and_used() {
        let msg = quota_exceeded_message(20, 20);
        assert!(msg.contains('2'));
        assert!(msg.contains('0'));
        assert!(msg.contains("配额"));
    }
}
