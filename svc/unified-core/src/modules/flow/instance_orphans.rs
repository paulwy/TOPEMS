//! 孤儿审批实例的巡检与回收（2026-12-13）
//!
//! 「孤儿」= 已经没有任何人能处理的实例：状态仍停在 `running`、超过阈值没人推进、
//! 名下一条未删任务都没有。这类实例通常是业务侧发起时失败/回滚留下的——业务表没有引用它，
//! 租户视图里也看不见它，唯一出路是把它作废（`cancelled`），否则它会一直计入「进行中」。
//!
//! 设计取舍：
//! - **只提供显式端点，不起定时器**。回收是不可逆的状态迁移，宁可让运维/巡检脚本显式调用，
//!   也不在进程里默认开一个「每隔 N 分钟改别人状态」的后台任务。
//! - **先预览后回收**：`GET .../orphans` 只读，返回候选；`POST .../orphans/sweep` 才改状态，
//!   两个端点用同一段判据，避免「预览一套、执行另一套」。
//! - **租户边界**：普通用户只能回收本租户；超管（系统通道）可跨租户，并包含 `tenant_id IS NULL`
//!   的历史数据——那是 2026-12 之前服务令牌不带租户留下的存量。

use axum::{
    extract::{Extension, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;

use super::workflow_instance_status::WorkflowInstanceStatus;

/// 判据参数上限/下限，避免一次请求扫全库或把阈值调成 0 误伤刚建好的实例。
const DEFAULT_STALE_HOURS: i32 = 24;
const MIN_STALE_HOURS: i32 = 1;
const MAX_STALE_HOURS: i32 = 24 * 30;
const DEFAULT_LIMIT: i64 = 200;
const MAX_LIMIT: i64 = 500;

#[derive(Debug, Deserialize, ToSchema)]
pub struct OrphanQuery {
    /// 超过多少小时没人推进算孤儿（默认 24，范围 1–720）。
    pub stale_hours: Option<i64>,
    /// 本次最多处理多少条（默认 200，上限 500）。
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OrphanSweepRequest {
    /// 超过多少小时没人推进算孤儿（默认 24，范围 1–720）。
    pub stale_hours: Option<i64>,
    /// 本次最多回收多少条（默认 200，上限 500）。
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrphanCandidate {
    pub id: Uuid,
    pub workflow_id: Option<Uuid>,
    pub title: Option<String>,
    pub status: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub started_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrphanSweepResult {
    /// 本次判据下命中的候选数（受 limit 截断）。
    pub inspected: i64,
    /// 实际被置为 `cancelled` 的条数。
    pub cancelled: i64,
}

/// 参数夹取：越界一律收敛到区间内，而不是报错——巡检脚本不该因为多写一个 0 就整轮跑空。
#[must_use]
fn clamp_params(stale_hours: Option<i64>, limit: Option<i64>) -> (i32, i64) {
    let raw_stale = stale_hours.unwrap_or(i64::from(DEFAULT_STALE_HOURS));
    let stale =
        i32::try_from(raw_stale.clamp(i64::from(MIN_STALE_HOURS), i64::from(MAX_STALE_HOURS)))
            .unwrap_or(DEFAULT_STALE_HOURS);
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    (stale, limit)
}

/// 请求者能看到的租户范围：超管/服务令牌 → `None`（跨租户，含 NULL 租户历史数据）；
/// 普通用户 → 自己的租户；取不到租户时拒绝，绝不静默放开成跨租户。
fn scope_tenant(claims: &Claims) -> Result<Option<Uuid>, TopemsError> {
    if claims.is_superuser {
        return Ok(None);
    }
    let raw = claims
        .tenant_id
        .as_deref()
        .ok_or_else(|| TopemsError::ValidationFailed("当前会话缺少租户上下文".to_string()))?;
    let parsed = Uuid::parse_str(raw)
        .map_err(|_| TopemsError::ValidationFailed("租户上下文格式非法".to_string()))?;
    if parsed.is_nil() {
        return Err(TopemsError::ValidationFailed("租户上下文为空".to_string()));
    }
    Ok(Some(parsed))
}

/// 孤儿判据的唯一出处：三条条件同时成立才算。
///
/// 1. 状态仍是 `running`（终态不回收，避免覆盖正常结束的实例）；
/// 2. `started_at` 早于 `now() - stale_hours`（刚建好的实例不碰）；
/// 3. 名下没有未删任务（有任务说明有人在办，哪怕暂时没人领）。
///
/// `$1` = stale_hours，`$2` = 租户（NULL 表示不限），`$3` = limit。
const ORPHAN_SELECT: &str = "\
SELECT i.id, i.workflow_id, i.title, i.status, i.tenant_id, i.started_at
FROM public.core_workflow_instances i
WHERE i.status = 'running'
  AND i.deleted_at IS NULL
  AND i.started_at IS NOT NULL
  AND i.started_at < NOW() - ($1::int * INTERVAL '1 hour')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_workflow_tasks t
      WHERE t.instance_id = i.id AND t.deleted_at IS NULL
  )
  AND ($2::uuid IS NULL OR i.tenant_id = $2::uuid)
ORDER BY i.started_at
LIMIT $3";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/orphans",
    tag = "Flow-Instance",
    params(
        ("stale_hours" = Option<i64>, Query, description = "超过多少小时算孤儿，默认 24"),
        ("limit" = Option<i64>, Query, description = "最多返回多少条，默认 200"),
    ),
    responses(
        (status = 200, description = "候选孤儿实例（只读预览）"),
        (status = 400, description = "缺少租户上下文"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_orphan_instances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<OrphanQuery>,
) -> ApiResponse<Vec<OrphanCandidate>> {
    let tenant = match scope_tenant(&claims) {
        Ok(t) => t,
        Err(e) => return ApiResponse::from(e),
    };
    let (stale_hours, limit) = clamp_params(q.stale_hours, q.limit);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[flow] 孤儿实例预览打开作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询孤儿实例失败".to_string()));
        }
    };

    match sqlx::query_as::<
        _,
        (
            Uuid,
            Option<Uuid>,
            Option<String>,
            Option<String>,
            Option<Uuid>,
            Option<chrono::DateTime<chrono::Utc>>,
        ),
    >(ORPHAN_SELECT)
    .bind(stale_hours)
    .bind(tenant)
    .bind(limit)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => ApiResponse::success(
            rows.into_iter()
                .map(
                    |(id, workflow_id, title, status, tenant_id, started_at)| OrphanCandidate {
                        id,
                        workflow_id,
                        title,
                        status,
                        tenant_id,
                        started_at,
                    },
                )
                .collect(),
            "孤儿实例候选",
        ),
        Err(e) => {
            tracing::error!("[flow] 查询孤儿实例失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询孤儿实例失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/orphans/sweep",
    tag = "Flow-Instance",
    request_body = OrphanSweepRequest,
    responses(
        (status = 200, description = "回收结果", body = ApiResponse<OrphanSweepResult>),
        (status = 400, description = "缺少租户上下文"),
        (status = 500, description = "回收失败"),
    ),
)]
pub async fn sweep_orphan_instances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<OrphanSweepRequest>,
) -> ApiResponse<OrphanSweepResult> {
    let tenant = match scope_tenant(&claims) {
        Ok(t) => t,
        Err(e) => return ApiResponse::from(e),
    };
    let (stale_hours, limit) = clamp_params(req.stale_hours, req.limit);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[flow] 孤儿实例回收打开作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("回收孤儿实例失败".to_string()));
        }
    };

    let candidates = match sqlx::query_scalar::<_, Uuid>(
        "SELECT i.id FROM public.core_workflow_instances i \
         WHERE i.status = 'running' \
           AND i.deleted_at IS NULL \
           AND i.started_at IS NOT NULL \
           AND i.started_at < NOW() - ($1::int * INTERVAL '1 hour') \
           AND NOT EXISTS (SELECT 1 FROM public.core_workflow_tasks t \
                           WHERE t.instance_id = i.id AND t.deleted_at IS NULL) \
           AND ($2::uuid IS NULL OR i.tenant_id = $2::uuid) \
         ORDER BY i.started_at LIMIT $3",
    )
    .bind(stale_hours)
    .bind(tenant)
    .bind(limit)
    .fetch_all(&mut scope)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::error!("[flow] 查询待回收实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("回收孤儿实例失败".to_string()));
        }
    };
    let inspected = i64::try_from(candidates.len()).unwrap_or(i64::MAX);
    if candidates.is_empty() {
        return ApiResponse::success(
            OrphanSweepResult {
                inspected: 0,
                cancelled: 0,
            },
            "没有需要回收的实例",
        );
    }

    // 回收时再带一次 `status = 'running'`：预览到执行之间可能有人刚好推进了实例，
    // 这类必须放过（否则会把正在办的审批单作废）。
    let cancelled = match sqlx::query(
        "UPDATE public.core_workflow_instances \
         SET status = $1, completed_at = NOW(), updated_at = NOW() \
         WHERE id = ANY($2) AND status = 'running'",
    )
    .bind(WorkflowInstanceStatus::Cancelled.as_db_str())
    .bind(&candidates)
    .execute(&mut scope)
    .await
    {
        Ok(r) => i64::try_from(r.rows_affected()).unwrap_or(i64::MAX),
        Err(e) => {
            tracing::error!("[flow] 回收孤儿实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("回收孤儿实例失败".to_string()));
        }
    };

    tracing::info!(inspected, cancelled, stale_hours, "[flow] 孤儿实例回收完成");
    ApiResponse::success(
        OrphanSweepResult {
            inspected,
            cancelled,
        },
        "孤儿实例回收完成",
    )
}

#[cfg(test)]
mod tests {
    use super::{clamp_params, scope_tenant, DEFAULT_LIMIT, DEFAULT_STALE_HOURS, MAX_LIMIT};
    use topems_shared_auth::auth::Claims;
    use uuid::Uuid;

    fn claims(tenant: Option<&str>, is_superuser: bool) -> Claims {
        serde_json::from_value(serde_json::json!({
            "sub": "00000000-0000-0000-0000-000000000001",
            "username": "tester",
            "role": "admin",
            "roles": [],
            "permissions": [],
            "is_superuser": is_superuser,
            "exp": 0,
            "iat": 0,
            "tenant_id": tenant,
        }))
        .unwrap_or_else(|e| panic!("Claims 测试夹具应可反序列化: {e}"))
    }

    #[test]
    fn clamps_out_of_range_params_instead_of_erroring() {
        assert_eq!(
            clamp_params(None, None),
            (DEFAULT_STALE_HOURS, DEFAULT_LIMIT)
        );
        assert_eq!(clamp_params(Some(0), Some(0)), (1, 1));
        assert_eq!(
            clamp_params(Some(99_999), Some(99_999)),
            (super::MAX_STALE_HOURS, MAX_LIMIT)
        );
    }

    #[test]
    fn superuser_scopes_across_tenants_including_null() {
        assert_eq!(scope_tenant(&claims(None, true)).ok(), Some(None));
    }

    #[test]
    fn ordinary_user_without_tenant_is_rejected_not_widened() {
        assert!(scope_tenant(&claims(None, false)).is_err());
        assert!(
            scope_tenant(&claims(Some("00000000-0000-0000-0000-000000000000"), false)).is_err()
        );
    }

    #[test]
    fn ordinary_user_scopes_to_own_tenant() {
        let t = Uuid::new_v4();
        let parsed = scope_tenant(&claims(Some(&t.to_string()), false))
            .unwrap_or_else(|e| panic!("本租户应可解析: {e}"));
        assert_eq!(parsed, Some(t));
    }
}
