use sqlx::PgConnection;
use uuid::Uuid;

use super::po_health_receipt_escalation::{LEAD_AFTER_HOURS, LEAD_TARGET};

/// 把当前租户满 `LEAD_AFTER_HOURS` 小时仍未确认的升级上报采购负责人（T203）。
///
/// 必须在已绑定 `app.tenant_id` 的请求事务里跑（表为 fail-closed RLS），
/// 因此形参收的是请求事务里的那条连接（调用处从请求事务解引用传来），不另开事务。
pub async fn sweep_for_tenant(conn: &mut PgConnection, tenant: Uuid) -> Result<u64, sqlx::Error> {
    let hours = i32::try_from(LEAD_AFTER_HOURS).unwrap_or(48);
    let r = sqlx::query(
        r#"
        UPDATE scm.po_health_receipt_escalations
        SET escalated_to_lead = true, lead_at = now(), escalate_to = $1::text
        WHERE tenant_id = $2::uuid AND status = 'sent' AND NOT escalated_to_lead
          AND created_at <= now() - make_interval(hours => $3::int)
        "#,
    )
    .bind(LEAD_TARGET)
    .bind(tenant)
    .bind(hours)
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected())
}
