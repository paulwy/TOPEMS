//! 班次引用的同租户校验。
//!
//! `mes.work_calendars.shift_id` 指向 `mes.shifts`，但 DB 侧只有单列外键
//! `work_calendars_shift_id_fkey (shift_id) → shifts(id)`——不像产线/工位/工单
//! 有 `(workshop_id, tenant_id)` 复合外键兜底。单列外键不参与租户校验，
//! 于是「本租户的日历挂到别租户的班次」能直接写进去：这类行在 RLS 下 join
//! 班次必然取不到，前端表现为班次丢失、日历排班时长算不出来。
//!
//! 应用层在写路径先给出可读的 400；DB 侧复合外键待补（见巡检报告未纳入项）。
use uuid::Uuid;

/// 班次是否存在、属于该租户、且未被软删。
///
/// 调用方拿到 `Ok(false)` 应返回 400「班次不存在或不属于当前租户」，
/// `Err(_)` 视为数据库错误（500）。
pub async fn shift_exists_in_tenant<'c, E>(
    executor: E,
    shift_id: Uuid,
    tenant_id: Uuid,
) -> Result<bool, sqlx::Error>
where
    E: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM mes.shifts \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL)",
    )
    .bind(shift_id)
    .bind(tenant_id)
    .fetch_one(executor)
    .await
}
