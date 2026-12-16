use topems_shared_core::error::TopemsError;
use topems_shared_db::scope::Db;
use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
use uuid::Uuid;

/// A 类业务端点守卫：nil 租户视为缺少上下文，显式报错，禁止降级为跨租户。
///
/// 对应冻结文档 §2.1.2：业务读写接口不提供“全租户视角”。
pub(crate) fn require_tenant(tenant_id: Uuid) -> Result<Uuid, TopemsError> {
    if tenant_id.is_nil() {
        return Err(TopemsError::ValidationFailed("缺少租户上下文".to_string()));
    }
    Ok(tenant_id)
}

/// 客户名规范化（决策 7 名称兜底口径）：trim 首尾、合并内部连续空白、小写；
/// 不做全半角转换 / 拼音 / 子串 / 去标点。空串归一为 `None`。
fn normalize_customer_name(name: Option<&str>) -> Option<String> {
    let trimmed = name?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(
        trimmed
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
    )
}

/// 同客户强校（方案稿 §五 决策 7）：所有写 `receivable_id` 的路径复用。
///
/// - 双方 `customer_id` 都存在：以 id 为准，不等拒绝。
/// - 任一 id 缺失：退回规范化名称比对；名称不符、或一侧有名称另一侧取不到 → 拒绝。
/// - 双方 id 与名称均无依据（历史脏行）：不做强拒，放行后由前端提示人工核对；
///   不按客户名模糊摊派。
pub(crate) fn assert_same_customer(
    collection_cid: Option<Uuid>,
    collection_name: Option<&str>,
    receivable_cid: Option<Uuid>,
    receivable_name: Option<&str>,
) -> Result<(), TopemsError> {
    if let (Some(a), Some(b)) = (collection_cid, receivable_cid) {
        return if a == b {
            Ok(())
        } else {
            Err(TopemsError::ValidationFailed(
                "收款与应收客户不一致，请核对后再挂接".to_string(),
            ))
        };
    }

    let a = normalize_customer_name(collection_name);
    let b = normalize_customer_name(receivable_name);
    match (a, b) {
        (Some(an), Some(bn)) if an == bn => Ok(()),
        (Some(_), Some(_)) => Err(TopemsError::ValidationFailed(
            "收款与应收客户名称不一致，请核对后再挂接".to_string(),
        )),
        (None, None) => Ok(()),
        _ => Err(TopemsError::ValidationFailed(
            "收款或应收客户信息缺失，无法核对是否为同一客户，请补全客户后再挂接".to_string(),
        )),
    }
}

pub struct FinanceService {
    db: Db,
    workflow_client: TypedServiceClient<WorkflowApi>,
}

pub mod account;
mod aging;
mod approval_configs;
mod aux_accounts;
mod collection;
pub(crate) mod company;
pub mod erp_ar_ap_status;
pub mod erp_e2e;
mod payable;
mod payment;
mod payment_record;
mod payment_workflow;
pub mod periods;
mod prepayment;
mod receivable;
mod reconciliation;
mod refund;
mod report;
pub mod reversal;
pub mod trial_balance;
pub mod u8_import;
pub mod voucher;
pub mod voucher_generation;
pub mod voucher_template;
pub mod year_end;

pub use reconciliation::ReconciliationService;

impl FinanceService {
    pub fn new(db: Db, workflow_client: TypedServiceClient<WorkflowApi>) -> Self {
        Self {
            db,
            workflow_client,
        }
    }

    /// 写作用域：复用请求事务（`scope_with`），租户上下文由请求中间件注入。
    ///
    /// M-1：请求链路禁止自开事务；事务归 `tenant_middleware` 所有。
    async fn write_scope<'a>(
        &'a self,
        txn: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<topems_shared_db::scope::ScopedTxn<'a>, TopemsError> {
        Ok(self.db.scope_with(txn).await?)
    }

    /// 读作用域：同 [`FinanceService::write_scope`]，复用请求事务。
    async fn read_scope<'a>(
        &'a self,
        txn: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<topems_shared_db::scope::ScopedTxn<'a>, TopemsError> {
        Ok(self.db.scope_with(txn).await?)
    }
}

#[cfg(test)]
mod customer_match_tests {
    use super::*;

    #[test]
    fn same_customer_id_passes() {
        let cid = Uuid::new_v4();
        assert!(assert_same_customer(Some(cid), Some("A"), Some(cid), Some("B")).is_ok());
    }

    #[test]
    fn mismatched_customer_id_rejected() {
        assert!(
            assert_same_customer(Some(Uuid::new_v4()), None, Some(Uuid::new_v4()), None).is_err()
        );
    }

    #[test]
    fn name_match_after_normalization_passes() {
        // 大小写 / 首尾空格 / 内部多空格归一后应相等
        assert!(assert_same_customer(None, Some("  Acme  Corp "), None, Some("acme corp")).is_ok());
    }

    #[test]
    fn mismatched_name_rejected() {
        assert!(assert_same_customer(None, Some("Acme"), None, Some("Globex")).is_err());
    }

    #[test]
    fn asymmetric_name_missing_rejected() {
        assert!(assert_same_customer(None, Some("Acme"), None, None).is_err());
    }

    #[test]
    fn both_sides_without_customer_basis_pass_as_historical_dirty_row() {
        assert!(assert_same_customer(None, None, None, None).is_ok());
    }
}
