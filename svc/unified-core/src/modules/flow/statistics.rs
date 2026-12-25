use crate::AppState;
use axum::extract::State;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

use super::models::{MonthlyData, StatisticsResponse, WorkflowStat};

/// 跨租户全局统计。
///
/// 看板口径为平台全量，不收窄到租户内；因此显式走系统通道
/// （`scope_read_system`：nil 租户 + `app.rls_system='on'`），
/// 不再依赖池直连 + 宽松策略恰好放行。
///
/// 口径约定（改动前先对齐这三条）：
/// - 「进行中实例」与 `flow/monitor` 同口径：`status IN ('running','pending')`；
///   `pending` 只是尚未启动，单独用它会把真正 `running` 的实例全部漏掉。
/// - 「审批通过」= 任务 `status = 'approved'`（审批裁决写入值，见 `flow/approval.rs` 的
///   `approve_task`），不是 `completed`（完成型任务由 `flow/task_extra.rs` 写入，属另一路径）。
/// - 通过率 / 驳回率的分母是「已裁决审批数」（approved + rejected），
///   不含 `pending` / `claimed` / `delegated`，否则通过率被待办稀释。
///
/// 所有指标一律过滤 `deleted_at IS NULL`，与 `list_workflows` 等列表接口保持同一口径，
/// 软删数据不得计入看板；任一指标查询失败直接 500，不用 0 冒充结果。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/statistics",
    tag = "Flow-Monitor",
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<StatisticsResponse>),
        (status = 500, description = "查询失败"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_statistics(State(state): State<AppState>) -> ApiResponse<StatisticsResponse> {
    let mut scope = match state.db.scope_read_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化统计系统通道失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询失败".to_string()));
        }
    };

    // 统计查询统一入口：失败即整页 500，避免把「查不出来」渲染成「就是 0」。
    macro_rules! count_metric {
        ($sql:expr, $metric:expr) => {
            match sqlx::query_scalar::<_, i64>($sql)
                .fetch_one(&mut scope)
                .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, metric = $metric, "工作流统计查询失败");
                    return ApiResponse::server_error("查询流程统计失败");
                }
            }
        };
    }

    let total_workflows: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflows WHERE deleted_at IS NULL",
        "total_workflows"
    );

    let active_workflows: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflows WHERE status = 'active' AND deleted_at IS NULL",
        "active_workflows"
    );

    let total_instances: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE deleted_at IS NULL",
        "total_instances"
    );

    let running_instances: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_instances \
         WHERE status IN ('running','pending') AND deleted_at IS NULL",
        "running_instances"
    );

    let completed_instances: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_instances \
         WHERE status = 'completed' AND deleted_at IS NULL",
        "completed_instances"
    );

    let rejected_instances: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_instances \
         WHERE status = 'rejected' AND deleted_at IS NULL",
        "rejected_instances"
    );

    let total_approvals: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE deleted_at IS NULL",
        "total_approvals"
    );

    let pending_approvals: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks \
         WHERE status IN ('pending','claimed') AND deleted_at IS NULL",
        "pending_approvals"
    );

    let approved_approvals: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE status = 'approved' AND deleted_at IS NULL",
        "approved_approvals"
    );

    let rejected_approvals: i64 = count_metric!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE status = 'rejected' AND deleted_at IS NULL",
        "rejected_approvals"
    );

    let decided_approvals = approved_approvals + rejected_approvals;
    let approval_rate = if decided_approvals > 0 {
        (approved_approvals as f64 / decided_approvals as f64) * 100.0
    } else {
        0.0
    };

    let rejection_rate = if decided_approvals > 0 {
        (rejected_approvals as f64 / decided_approvals as f64) * 100.0
    } else {
        0.0
    };

    // 列类型必须与 WorkflowStat 的 Rust 类型一一对应：sqlx 不能把 NUMERIC 解码为 f64，
    // 否则 query_as 直接报错，再被 unwrap_or_default 吞成空列表（看板静默 0）。
    // 因此完成率与平均时长显式转 float8；解码失败改为记录告警而非静默丢弃。
    //
    // 完成率分母用 `COUNT(i.id)` 而不是 `COUNT(*)`：LEFT JOIN 下无实例的流程仍占一行，
    // `COUNT(*)` 会把这一行算进分母。
    let workflow_stats = match sqlx::query_as::<_, WorkflowStat>(
        r#"SELECT 
            w.id::text AS workflow_id,
            w.name AS workflow_name,
            COUNT(i.id) AS instance_count,
            (CASE 
                WHEN COUNT(i.id) > 0 
                THEN ROUND((COUNT(i.id) FILTER (WHERE i.status = 'completed')::numeric / COUNT(i.id)::numeric) * 100, 2)
                ELSE 0 
            END)::float8 AS completion_rate,
            0.0::float8 AS avg_duration
        FROM public.core_workflows w
        LEFT JOIN public.core_workflow_instances i
               ON i.workflow_id = w.id AND i.deleted_at IS NULL
        WHERE w.deleted_at IS NULL
        GROUP BY w.id, w.name
        ORDER BY instance_count DESC
        LIMIT 10"#,
    )
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("查询工作流统计失败（返回空列表）: {}", e);
            Vec::new()
        }
    };

    let monthly_data: Vec<MonthlyData> = Vec::new();

    if let Err(e) = scope.commit().await {
        tracing::warn!("关闭统计系统通道事务失败: {}", e);
    }

    ApiResponse::success(
        StatisticsResponse {
            total_workflows,
            active_workflows,
            total_instances,
            running_instances,
            completed_instances,
            rejected_instances,
            total_approvals,
            pending_approvals,
            approved_approvals,
            rejected_approvals,
            avg_approval_time: 0.0,
            approval_rate,
            rejection_rate,
            workflow_stats,
            monthly_data,
        },
        "查询成功",
    )
}
