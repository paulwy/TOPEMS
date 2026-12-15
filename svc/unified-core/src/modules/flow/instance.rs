use crate::AppState;
use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::Deserialize;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_auth::service::is_service_claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::models::{CreateInstanceRequest, WorkflowInstance};
use super::workflow_instance_status::WorkflowInstanceStatus;

/// 实例落库租户的裁决：调用方显式声明优先，与会话租户冲突即拒（返回错误文案）。
///
/// - 声明 == 会话：取声明（两者等价）。
/// - 只声明：取声明（服务令牌/系统通道发起，租户由调用方负责）。
/// - 只会话：取会话（普通用户/超管的既有语义）。
/// - 都没有：`None` → SQL NULL，保持历史惯例。
fn resolve_instance_tenant(
    declared: Option<Uuid>,
    session: Option<Uuid>,
) -> Result<Option<Uuid>, &'static str> {
    let declared = declared.filter(|t| !t.is_nil());
    match (declared, session) {
        (Some(d), Some(s)) if d != s => Err("tenant_id 与当前会话租户不一致"),
        (declared, session) => Ok(declared.or(session)),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = InstanceQueryParams)]
pub struct InstanceQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub workflow_id: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances",
    tag = "Flow-Instance",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20，最大100"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "实例状态筛选"),
        ("workflow_id" = Option<String>, Query, description = "工作流ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowInstance>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // B 类（S2S 可达）：普通用户必须有租户；服务令牌/超管显式走系统通道并落日志计数。
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.list_instances",
        "core_workflow_instances",
    ) {
        Ok(scope) => scope,
        Err((code, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(format!("{code}: {message}")));
        }
    };

    // 用户维度可见性过滤：服务身份（sub 全 0 / role=service）豁免，返回全量；
    // 普通用户仅可见「自己发起的」或「作为任务处理人参与（public.core_workflow_tasks.assignee_id）」的实例。
    let user_uuid: Option<Uuid> = if is_service_claims(&claims) {
        None
    } else {
        Uuid::parse_str(&claims.sub).ok()
    };

    let search = params.search.clone().unwrap_or_default();
    let status = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match WorkflowInstanceStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的工作流实例状态".to_string(),
                ))
            }
        },
    };
    let workflow_id = params.workflow_id.clone();

    let has_filters = !search.is_empty() || status.is_some() || workflow_id.is_some();

    let workflow_uuid = workflow_id.and_then(|s| Uuid::parse_str(&s).ok());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(db_scope) => db_scope,
        Err(e) => {
            tracing::error!("初始化工作流实例列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询工作流实例列表失败".to_string()));
        }
    };

    let total: i64 = if !has_filters {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            r#"SELECT COUNT(*) FROM public.core_workflow_instances
               WHERE ($1::uuid IS NULL OR initiator_id = $1 OR EXISTS (
                   SELECT 1 FROM public.core_workflow_tasks t
                   WHERE t.instance_id = public.core_workflow_instances.id AND t.assignee_id = $1 AND t.deleted_at IS NULL
               ) OR EXISTS (
                   SELECT 1 FROM public.approvals a
                   WHERE a.workflow_instance_id = public.core_workflow_instances.id AND a.deleted_at IS NULL
                     AND (a.assignee_id = $1 OR a.approved_by = $1)
               ) OR EXISTS (
                   SELECT 1 FROM public.approval_records ar
                   JOIN public.approvals a ON a.id = ar.approval_id
                   WHERE a.workflow_instance_id = public.core_workflow_instances.id
                     AND ar.actor_id = $1 AND ar.deleted_at IS NULL
               ))
               AND {}"#,
            scope.sql_predicate("tenant_id", "$2")
        )))
        .bind(user_uuid)
        .bind_tenant_scope(&scope)
        .fetch_one(&mut db_scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, metric = "total", "工作流实例按 0 计");
            0
        })
    } else {
        match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            r#"SELECT COUNT(*) FROM public.core_workflow_instances
               WHERE (title ILIKE $1 OR $1 = '')
                 AND (status = $2 OR $2 = '')
                 AND (workflow_id = $3 OR $3 IS NULL)
                 AND ($4::uuid IS NULL OR initiator_id = $4 OR EXISTS (
                     SELECT 1 FROM public.core_workflow_tasks t
                     WHERE t.instance_id = public.core_workflow_instances.id AND t.assignee_id = $4 AND t.deleted_at IS NULL
                 ) OR EXISTS (
                     SELECT 1 FROM public.approvals a
                     WHERE a.workflow_instance_id = public.core_workflow_instances.id AND a.deleted_at IS NULL
                       AND (a.assignee_id = $4 OR a.approved_by = $4)
                 ) OR EXISTS (
                     SELECT 1 FROM public.approval_records ar
                     JOIN public.approvals a ON a.id = ar.approval_id
                     WHERE a.workflow_instance_id = public.core_workflow_instances.id
                       AND ar.actor_id = $4 AND ar.deleted_at IS NULL
                 ))
                 AND {}"#,
            scope.sql_predicate("tenant_id", "$5")
        )))
        .bind(format!("%{}%", search.clone()))
        .bind(status.unwrap_or_default())
        .bind(workflow_uuid)
        .bind(user_uuid)
        .bind_tenant_scope(&scope)
        .fetch_one(&mut db_scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询工作流实例总数失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询工作流实例总数失败".to_string()));
            }
        }
    };

    let items: Vec<WorkflowInstance> = if !has_filters {
        match sqlx::query_as::<_, WorkflowInstance>(sqlx::AssertSqlSafe(format!(
            r#"SELECT i.id, i.tenant_id, i.workflow_id, i.title, i.initiator_id, i.current_node_id, i.status, i.variables, i.started_at, i.completed_at, i.created_at, i.updated_at,
                      w.name AS workflow_name,
                      COALESCE(u.full_name, u.username) AS start_user_name
               FROM public.core_workflow_instances i
               LEFT JOIN public.core_workflows w ON w.id = i.workflow_id
               LEFT JOIN iam.users u ON u.id = i.initiator_id
               WHERE ($1::uuid IS NULL OR i.initiator_id = $1 OR EXISTS (
                   SELECT 1 FROM public.core_workflow_tasks t
                   WHERE t.instance_id = i.id AND t.assignee_id = $1 AND t.deleted_at IS NULL
               ) OR EXISTS (
                   SELECT 1 FROM public.approvals a
                   WHERE a.workflow_instance_id = i.id AND a.deleted_at IS NULL
                     AND (a.assignee_id = $1 OR a.approved_by = $1)
               ) OR EXISTS (
                   SELECT 1 FROM public.approval_records ar
                   JOIN public.approvals a ON a.id = ar.approval_id
                   WHERE a.workflow_instance_id = i.id
                     AND ar.actor_id = $1 AND ar.deleted_at IS NULL
               ))
               AND {}
               ORDER BY i.created_at DESC LIMIT $2 OFFSET $3"#,
            scope.sql_predicate("i.tenant_id", "$4")
        )))
        .bind(user_uuid)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询工作流实例列表失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询工作流实例列表失败".to_string()));
            }
        }
    } else {
        let workflow_uuid = params
            .workflow_id
            .clone()
            .and_then(|s| Uuid::parse_str(&s).ok());

        match sqlx::query_as::<_, WorkflowInstance>(sqlx::AssertSqlSafe(format!(
            r#"SELECT i.id, i.tenant_id, i.workflow_id, i.title, i.initiator_id, i.current_node_id, i.status, i.variables, i.started_at, i.completed_at, i.created_at, i.updated_at,
                      w.name AS workflow_name,
                      COALESCE(u.full_name, u.username) AS start_user_name
               FROM public.core_workflow_instances i
               LEFT JOIN public.core_workflows w ON w.id = i.workflow_id
               LEFT JOIN iam.users u ON u.id = i.initiator_id
               WHERE (i.title ILIKE $1 OR $1 = '')
                 AND (i.status = $2 OR $2 = '')
                 AND (i.workflow_id = $3 OR $3 IS NULL)
                 AND ($4::uuid IS NULL OR i.initiator_id = $4 OR EXISTS (
                     SELECT 1 FROM public.core_workflow_tasks t
                     WHERE t.instance_id = i.id AND t.assignee_id = $4 AND t.deleted_at IS NULL
                 ) OR EXISTS (
                     SELECT 1 FROM public.approvals a
                     WHERE a.workflow_instance_id = i.id AND a.deleted_at IS NULL
                       AND (a.assignee_id = $4 OR a.approved_by = $4)
                 ) OR EXISTS (
                     SELECT 1 FROM public.approval_records ar
                     JOIN public.approvals a ON a.id = ar.approval_id
                     WHERE a.workflow_instance_id = i.id
                       AND ar.actor_id = $4 AND ar.deleted_at IS NULL
                 ))
                 AND {}
               ORDER BY i.created_at DESC LIMIT $5 OFFSET $6"#,
            scope.sql_predicate("i.tenant_id", "$7")
        )))
        .bind(format!("%{}%", search.clone()))
        .bind(status.unwrap_or_default())
        .bind(workflow_uuid)
        .bind(user_uuid)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询工作流实例列表失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询工作流实例列表失败".to_string()));
            }
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

/// GET /monitor/instances/{id}（B 套路径，复用 [`get_instance`]；A 套 `/instances/{id}`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/{id}",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_monitor_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    get_instance(State(state), Extension(txn_arc), Path(id)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化工作流实例详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "SELECT id, tenant_id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("查询工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "查询成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances",
    tag = "Flow-Instance",
    request_body = CreateInstanceRequest,
    responses(
        (status = 200, description = "创建成功", body = ApiResponse<WorkflowInstance>),
        (status = 500, description = "创建失败"),
    ),
)]
#[allow(clippy::unwrap_used)]
pub async fn create_instance(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<CreateInstanceRequest>,
) -> ApiResponse<WorkflowInstance> {
    // 租户绑定：调用方可显式声明（跨服务发起时服务令牌不带租户），声明值与会话租户冲突即拒绝；
    // 未声明时保持历史惯例（超管/无 claims → SQL NULL；普通用户 → claims.tenant_id）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化创建实例事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建工作流实例失败".to_string()));
        }
    };
    let claims_tenant: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
            .filter(|t| !t.is_nil())
    };
    let tenant_opt = match resolve_instance_tenant(payload.tenant_id, claims_tenant) {
        Ok(t) => t,
        Err(msg) => {
            tracing::warn!(
                declared = ?payload.tenant_id,
                session = ?claims_tenant,
                "[flow] 创建实例的 tenant_id 与会话租户不一致，拒绝"
            );
            return ApiResponse::error(403, msg);
        }
    };
    // 发起人：显式声明优先；缺省时回落到会话用户——服务令牌的 sub 是常量，不能当发起人。
    let initiator_id = payload.initiator_id.or_else(|| {
        if is_service_claims(&claims) {
            None
        } else {
            Uuid::parse_str(&claims.sub).ok()
        }
    });
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "INSERT INTO public.core_workflow_instances (workflow_id, title, initiator_id, variables, status, started_at, tenant_id) 
         VALUES ($1, $2, $3, $4, $5, NOW(), $6) 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(payload.workflow_id)
    .bind(payload.title)
    .bind(initiator_id)
    .bind(payload.variables)
    .bind(WorkflowInstanceStatus::DEFAULT.as_db_str())
    .bind(tenant_opt)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("创建工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "创建成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/start",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "启动成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "启动失败"),
    ),
)]
pub async fn start_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化启动实例事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("启动工作流实例失败".to_string()));
        }
    };
    // 启动 = 把「待启动 / 已挂起 / 异常」的实例拉回 running。实例建成时默认即 running，
    // 所以这里必须限定可启动状态：否则已完成/已取消的实例会被"重启"，历史被改写。
    // started_at 只在为空时补记，避免第二次启动覆盖首次启动时间。
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances
         SET status = $2, started_at = COALESCE(started_at, NOW()), updated_at = NOW()
         WHERE id = $1 AND status IN ('pending', 'suspended', 'error')
         RETURNING id, workflow_id, title, initiator_id, current_node_id, COALESCE(status, 'pending') AS status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Running.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                // 区分「实例不存在」与「状态不允许启动」，前端要给出不同提示
                let current = sqlx::query_scalar::<_, String>(
                    "SELECT COALESCE(status, 'pending') FROM public.core_workflow_instances WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(&mut scope)
                .await;
                return match current {
                    Ok(Some(status)) => ApiResponse::from(TopemsError::ValidationFailed(format!(
                        "实例当前状态为 {status}，只有 pending / suspended / error 可以启动"
                    ))),
                    Ok(None) => {
                        ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()))
                    }
                    Err(e) => {
                        tracing::error!("查询工作流实例状态失败: {}", e);
                        ApiResponse::from(TopemsError::Internal("启动工作流实例失败".to_string()))
                    }
                };
            }
            tracing::error!("启动工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("启动工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "启动成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/approve",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "审批通过", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "审批失败"),
    ),
)]
pub async fn approve_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例审批事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances SET status = $2, completed_at = NOW(), updated_at = NOW() 
         WHERE id = $1 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Approved.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("审批工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "审批通过")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/reject",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "已拒绝", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "拒绝失败"),
    ),
)]
pub async fn reject_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例拒绝事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("拒绝工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances SET status = $2, completed_at = NOW(), updated_at = NOW() 
         WHERE id = $1 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Rejected.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("拒绝工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("拒绝工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "已拒绝")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/cancel",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "取消成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "取消失败"),
    ),
)]
pub async fn cancel_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例取消事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances SET status = $2, completed_at = NOW(), updated_at = NOW() 
         WHERE id = $1 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Cancelled.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("取消工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "取消成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/resume",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "恢复成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "恢复失败"),
    ),
)]
pub async fn resume_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例恢复事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("恢复工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances SET status = $2, completed_at = NULL, updated_at = NOW() 
         WHERE id = $1 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Running.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("恢复工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("恢复工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "恢复成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/suspend",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "暂停成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "暂停失败"),
    ),
)]
pub async fn suspend_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例暂停事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("暂停工作流实例失败".to_string()));
        }
    };
    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances SET status = $2, updated_at = NOW() 
         WHERE id = $1 
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowInstanceStatus::Suspended.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("工作流实例不存在".to_string()));
            }
            tracing::error!("暂停工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("暂停工作流实例失败".to_string()));
        }
    };

    ApiResponse::success(instance, "暂停成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/details",
    tag = "Flow-Instance",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_instance_details(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowInstance> {
    get_instance(State(state), Extension(txn_arc), Path(id)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/error",
    tag = "Flow-Monitor",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20，最大100"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("workflow_id" = Option<String>, Query, description = "工作流ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowInstance>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn error_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut params = params;
    params.status = Some("error".to_string());
    list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/overdue",
    tag = "Flow-Monitor",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20，最大100"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowInstance>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn overdue_instances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化逾期实例事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化逾期实例事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.core_workflow_instances i
           WHERE EXISTS (
               SELECT 1 FROM public.core_workflow_tasks t
               WHERE t.instance_id = i.id
                 AND t.due_time IS NOT NULL
                 AND t.due_time < NOW()
                 AND t.completed_at IS NULL
           )"#,
    )
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询逾期工作流实例总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "查询逾期工作流实例总数失败".to_string(),
            ));
        }
    };

    let items: Vec<WorkflowInstance> = match sqlx::query_as::<_, WorkflowInstance>(
        r#"SELECT i.id, i.tenant_id, i.workflow_id, i.title, i.initiator_id, i.current_node_id, i.status, i.variables, i.started_at, i.completed_at, i.created_at, i.updated_at
           FROM public.core_workflow_instances i
           WHERE EXISTS (
               SELECT 1 FROM public.core_workflow_tasks t
               WHERE t.instance_id = i.id
                 AND t.due_time IS NOT NULL
                 AND t.due_time < NOW()
                 AND t.completed_at IS NULL
           )
           ORDER BY i.created_at DESC
           LIMIT $1 OFFSET $2"#,
    )
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询逾期工作流实例列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询逾期工作流实例列表失败".to_string()));
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RetryInstanceRequest {
    pub node_id: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/retry",
    tag = "Flow-Monitor",
    params(
        ("id" = Uuid, Path, description = "实例ID"),
    ),
    request_body = RetryInstanceRequest,
    responses(
        (status = 200, description = "重试成功", body = ApiResponse<WorkflowInstance>),
        (status = 404, description = "实例不存在"),
        (status = 500, description = "重试失败"),
    ),
)]
pub async fn retry_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<Option<RetryInstanceRequest>>,
) -> ApiResponse<WorkflowInstance> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化实例重试事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试工作流实例失败".to_string()));
        }
    };
    let node_id = payload.and_then(|p| p.node_id);
    let instance = sqlx::query_as::<_, WorkflowInstance>(
        "UPDATE public.core_workflow_instances
         SET status = $3,
             current_node_id = COALESCE($2, current_node_id),
             completed_at = NULL,
             updated_at = NOW()
         WHERE id = $1
         RETURNING id, workflow_id, title, initiator_id, current_node_id, status, variables, started_at, completed_at, created_at, updated_at, tenant_id",
    )
    .bind(id)
    .bind(node_id)
    .bind(WorkflowInstanceStatus::Running.as_db_str())
    .fetch_one(&mut scope)
    .await;

    match instance {
        Ok(v) => ApiResponse::success(v, "重试成功"),
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound(
                    "工作流实例不存在".to_string(),
                ));
            }
            tracing::error!("重试工作流实例失败: {}", e);
            ApiResponse::from(TopemsError::Internal("重试工作流实例失败".to_string()))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod instance_tenant_tests {
    use super::resolve_instance_tenant;
    use uuid::Uuid;

    #[test]
    fn declared_tenant_wins_over_empty_session() {
        let t = Uuid::new_v4();
        assert_eq!(resolve_instance_tenant(Some(t), None), Ok(Some(t)));
    }

    #[test]
    fn mismatch_is_rejected() {
        assert!(resolve_instance_tenant(Some(Uuid::new_v4()), Some(Uuid::new_v4())).is_err());
    }

    #[test]
    fn session_used_when_nothing_declared_and_nil_is_ignored() {
        let t = Uuid::new_v4();
        assert_eq!(resolve_instance_tenant(None, Some(t)), Ok(Some(t)));
        assert_eq!(
            resolve_instance_tenant(Some(Uuid::nil()), Some(t)),
            Ok(Some(t))
        );
        assert_eq!(resolve_instance_tenant(None, None), Ok(None));
    }
}
