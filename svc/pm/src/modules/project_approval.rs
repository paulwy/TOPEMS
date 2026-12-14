use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use sqlx::PgPool;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::TenantContext;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::approval::{
    create_approval_and_log, execute_transition_and_log, reject_and_log,
};
use topems_shared_db::scope::Db;
use topems_shared_service_client::service_client::api::workflow_api::{
    CreateInstanceRequest, WorkflowApi,
};
use topems_shared_service_client::TypedServiceClient;
use uuid::Uuid;

use crate::models::project::ProjectStatus;
use crate::models::project_approval::{ApprovalRequest, ProjectApproval};
use crate::modules::effective_tenant_id;
use crate::modules::project_approval_status::ProjectApprovalStatus;

use topems_shared_auth::middleware::tenant::RlsTxnCell;

/// 项目审批状态：组合数据库连接池与 Flow 工作流客户端
#[derive(Clone)]
pub struct ApprovalState {
    pub pool: Db,
    pub approval_pool: PgPool,
    pub workflow_client: TypedServiceClient<WorkflowApi>,
}

pub fn create_routes(
    db: Db,
    approval_pool: PgPool,
    workflow_client: TypedServiceClient<WorkflowApi>,
) -> Router {
    Router::new()
        .route(
            "/projects/{project_id}/approval",
            get(get_approval).post(submit_approval),
        )
        .route(
            "/projects/{project_id}/approval/action",
            post(handle_approval_action),
        )
        .with_state(ApprovalState {
            pool: db,
            approval_pool,
            workflow_client,
        })
}

/// 从环境变量读取项目审批关联的 Flow 工作流定义 ID
fn get_approval_workflow_id() -> Option<Uuid> {
    std::env::var("PM_APPROVAL_WORKFLOW_ID")
        .ok()
        .and_then(|s| Uuid::parse_str(&s).ok())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/projects/{project_id}/approval",
    tag = "project_approval",
    params(
        ("project_id" = Uuid, Path, description = "project_id")
    ),

    responses(
        (status = 200, description = "获取项目审批信息成功", body = ApiResponse<ProjectApproval>),
        (status = 404, description = "项目审批信息不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_approval(
    State(state): State<ApprovalState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(project_id): Path<Uuid>,
) -> ApiResponse<ProjectApproval> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let result = sqlx::query_as::<_, ProjectApproval>(
        only_own_schema_query!("pm", "SELECT id, project_id, status, current_step, total_steps, approvals, comments, created_by, created_at, updated_at FROM pm.project_approvals WHERE project_id = $1 ORDER BY created_at DESC LIMIT 1"),
    )
    .bind(project_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(approval)) => ApiResponse::success(approval, "获取项目审批信息成功"),
        Ok(None) => ApiResponse::not_found("项目审批信息不存在"),
        Err(e) => {
            tracing::error!("获取项目审批信息失败: {}", e);
            ApiResponse::server_error("获取项目审批信息失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["pm:write"])),
    path = "/projects/{project_id}/approval",
    tag = "project_approval",
    request_body = ApprovalRequest,
    params(
        ("project_id" = Uuid, Path, description = "project_id")
    ),

    responses(
        (status = 200, description = "提交审批成功", body = ApiResponse<ProjectApproval>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn submit_approval(
    State(state): State<ApprovalState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(project_id): Path<Uuid>,
    Extension(ctx): Extension<TenantContext>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<ProjectApproval> {
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 委托 Flow 引擎创建工作流实例（审批流程编排统一到 Flow）
    let mut workflow_instance_id: Option<Uuid> = None;
    if let Some(workflow_id) = get_approval_workflow_id() {
        let request = CreateInstanceRequest {
            workflow_id,
            initiator_id: Uuid::parse_str(&claims.sub).ok(),
            tenant_id: Some(effective_tenant_id(&ctx, &claims)),
            title: format!("项目审批: {}", project_id),
            variables: Some(serde_json::json!({
                "project_id": project_id.to_string(),
                "approver_id": req.approver_id,
                "comment": req.comment,
            })),
        };

        match state.workflow_client.create_instance(request).await {
            Ok(instance) => {
                tracing::info!(
                    "Flow 工作流实例创建成功, instance_id={}, project_id={}",
                    instance.id,
                    project_id
                );
                workflow_instance_id = Some(instance.id);
            }
            Err(e) => {
                tracing::warn!(
                    "Flow 工作流实例创建失败，回退到本地审批流程: project_id={}, error={}",
                    project_id,
                    e
                );
            }
        }
    } else {
        tracing::debug!(
            "未配置 PM_APPROVAL_WORKFLOW_ID，使用本地审批流程: project_id={}",
            project_id
        );
    }

    // 本地审批记录（保留业务数据跟踪）
    let approval_steps = serde_json::json!({
        "steps": [
            {"step": 1, "role": "project_manager", "approver_id": null, "approved": false, "comment": null, "approved_at": null},
            {"step": 2, "role": "department_head", "approver_id": null, "approved": false, "comment": null, "approved_at": null},
            {"step": 3, "role": "finance", "approver_id": null, "approved": false, "comment": null, "approved_at": null},
        ],
        "history": [],
        "workflow_instance_id": workflow_instance_id,
    });

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query_as::<_, ProjectApproval>(only_own_schema_query!(
        "pm",
        r#"
        INSERT INTO pm.project_approvals (
            id, project_id, status, current_step, total_steps,
            approvals, comments, created_by, applicant, approval_type, title,
            created_at, updated_at, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING *
        "#
    ))
    .bind(id)
    .bind(project_id)
    .bind(ProjectApprovalStatus::DEFAULT.as_db_str())
    .bind(1)
    .bind(3)
    .bind(approval_steps)
    .bind(req.comment)
    .bind(Uuid::parse_str(&req.approver_id).ok())
    .bind(&req.approver_id)
    .bind("project")
    .bind(format!("项目审批: {project_id}"))
    .bind(now)
    .bind(now)
    .bind(effective_tenant_id(&ctx, &claims))
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(approval) => {
            // 业务逻辑：更新项目状态为待审批
            let _ = update_project_status(
                &mut scope,
                project_id,
                ProjectStatus::PendingApproval.as_db_str(),
            )
            .await;
            // 审计日志：记录审批发起（V282 集成 shared-db approval）
            let approver_uuid = Uuid::parse_str(&req.approver_id).unwrap_or_else(|_| Uuid::nil());
            let _ = create_approval_and_log(
                &state.approval_pool,
                "project",
                project_id,
                ProjectApprovalStatus::Pending.as_db_str(),
                ProjectApprovalStatus::Approved.as_db_str(),
                approver_uuid,
            )
            .await;
            ApiResponse::success(approval, "提交审批成功")
        }
        Err(e) => {
            tracing::error!("提交审批失败: {}", e);
            ApiResponse::server_error("提交审批失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["pm:write"])),
    path = "/projects/{project_id}/approval/action",
    tag = "project_approval",
    request_body = ApprovalRequest,
    params(
        ("project_id" = Uuid, Path, description = "project_id")
    ),

    responses(
        (status = 200, description = "审批操作成功", body = ApiResponse<ProjectApproval>),
        (status = 400, description = "无效的审批操作"),
        (status = 404, description = "项目审批信息不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
async fn handle_approval_action(
    State(state): State<ApprovalState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<ProjectApproval> {
    let action = req.action.to_lowercase();
    if !["approve", "reject", "cancel"].contains(&action.as_str()) {
        return ApiResponse::bad_request("无效的审批操作");
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query_as::<_, ProjectApproval>(
        only_own_schema_query!("pm", "SELECT id, project_id, status, current_step, total_steps, approvals, comments, created_by, created_at, updated_at FROM pm.project_approvals WHERE project_id = $1 AND status = $2 ORDER BY created_at DESC LIMIT 1 FOR UPDATE")
    )
    .bind(project_id)
    .bind(ProjectApprovalStatus::Pending.as_db_str())
    .fetch_optional(&mut scope)
    .await;

    let approval = match result {
        Ok(Some(a)) => a,
        Ok(None) => return ApiResponse::not_found("项目审批信息不存在"),
        Err(e) => {
            tracing::error!("获取审批信息失败: {}", e);
            return ApiResponse::server_error("获取审批信息失败");
        }
    };

    let now = Utc::now();
    let mut approvals: serde_json::Value = approval.approvals.clone();

    // 委托 Flow 引擎执行审批操作（审批流程编排统一到 Flow）
    let workflow_instance_id = approvals
        .get("workflow_instance_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok());

    if let Some(instance_id) = workflow_instance_id {
        let flow_result = if action == "approve" {
            state
                .workflow_client
                .approve_instance(instance_id, req.comment.clone())
                .await
                .map(|inst| {
                    tracing::info!(
                        "Flow 审批操作完成, action=approve, instance_id={}, status={}",
                        instance_id,
                        inst.status
                    );
                })
        } else if action == "reject" {
            state
                .workflow_client
                .reject_instance(instance_id, req.comment.clone())
                .await
                .map(|inst| {
                    tracing::info!(
                        "Flow 审批操作完成, action=reject, instance_id={}, status={}",
                        instance_id,
                        inst.status
                    );
                })
        } else {
            // cancel: Flow 无直接取消接口，跳过
            Ok(())
        };

        if let Err(e) = &flow_result {
            tracing::warn!(
                "Flow 审批操作失败，回退到本地审批处理: action={}, instance_id={}, error={}",
                action,
                instance_id,
                e
            );
        }
    } else {
        tracing::debug!(
            "无关联 Flow 工作流实例，使用本地审批处理: project_id={}, action={}",
            project_id,
            action
        );
    }

    if action == "reject" || action == "cancel" {
        let new_history = serde_json::json!({
            "step": approval.current_step,
            "action": action,
            "approver_id": req.approver_id,
            "comment": req.comment,
            "timestamp": now.to_rfc3339()
        });

        if let Some(history) = approvals.get_mut("history") {
            if let Some(history_array) = history.as_array_mut() {
                history_array.push(new_history);
            }
        }

        let update_result = sqlx::query_as::<_, ProjectApproval>(only_own_schema_query!(
            "pm",
            r#"
            UPDATE pm.project_approvals
            SET status = $1, approvals = $2, comments = $3, updated_at = $4
            WHERE id = $5 
            RETURNING *
            "#
        ))
        .bind(if action == "reject" {
            ProjectApprovalStatus::Rejected.as_db_str()
        } else {
            ProjectApprovalStatus::Cancelled.as_db_str()
        })
        .bind(&approvals)
        .bind(req.comment.as_deref())
        .bind(now)
        .bind(approval.id)
        .fetch_one(&mut scope)
        .await;

        match update_result {
            Ok(updated) => {
                // 业务逻辑：更新项目状态
                let status = if action == "reject" {
                    ProjectStatus::Rejected.as_db_str()
                } else {
                    ProjectStatus::Draft.as_db_str()
                };
                let _ = update_project_status(&mut scope, project_id, status).await;
                // 审计日志：记录审批驳回/取消（V282 集成 shared-db approval）
                let _ = reject_and_log(
                    &state.approval_pool,
                    "project",
                    project_id,
                    approval.id,
                    req.comment.as_deref().unwrap_or(""),
                )
                .await;
                ApiResponse::success(
                    updated,
                    if action == "reject" {
                        "审批已拒绝"
                    } else {
                        "审批已取消"
                    },
                )
            }
            Err(e) => {
                tracing::error!("更新审批状态失败: {}", e);
                ApiResponse::server_error("更新审批状态失败")
            }
        }
    } else {
        let current_step_index = (approval.current_step - 1) as usize;

        if let Some(steps) = approvals.get_mut("steps") {
            if let Some(steps_array) = steps.as_array_mut() {
                if current_step_index < steps_array.len() {
                    if let Some(step) = steps_array[current_step_index].as_object_mut() {
                        step.insert(
                            "approver_id".to_string(),
                            serde_json::json!(req.approver_id),
                        );
                        step.insert("approved".to_string(), serde_json::json!(true));
                        step.insert("comment".to_string(), serde_json::json!(req.comment));
                        step.insert(
                            "approved_at".to_string(),
                            serde_json::json!(now.to_rfc3339()),
                        );
                    }
                }
            }
        }

        let new_history = serde_json::json!({
            "step": approval.current_step,
            "action": "approve",
            "approver_id": req.approver_id,
            "comment": req.comment,
            "timestamp": now.to_rfc3339()
        });

        if let Some(history) = approvals.get_mut("history") {
            if let Some(history_array) = history.as_array_mut() {
                history_array.push(new_history);
            }
        }

        let is_final_step = approval.current_step >= approval.total_steps;
        let new_status = if is_final_step {
            ProjectApprovalStatus::Approved
        } else {
            ProjectApprovalStatus::Pending
        };
        let new_step = if is_final_step {
            approval.current_step
        } else {
            approval.current_step + 1
        };

        let update_result = sqlx::query_as::<_, ProjectApproval>(only_own_schema_query!(
            "pm",
            r#"
            UPDATE pm.project_approvals
            SET status = $1, current_step = $2, approvals = $3, comments = $4, updated_at = $5
            WHERE id = $6 
            RETURNING *
            "#
        ))
        .bind(new_status.as_db_str())
        .bind(new_step)
        .bind(&approvals)
        .bind(req.comment)
        .bind(now)
        .bind(approval.id)
        .fetch_one(&mut scope)
        .await;

        match update_result {
            Ok(updated) => {
                if is_final_step {
                    // 业务逻辑：审批通过，更新项目状态
                    let _ = update_project_status(
                        &mut scope,
                        project_id,
                        ProjectStatus::Active.as_db_str(),
                    )
                    .await;
                    // 审计日志：记录审批通过（V282 集成 shared-db approval）
                    let _ = execute_transition_and_log(
                        &state.approval_pool,
                        None,
                        None,
                        "project",
                        project_id,
                        approval.id,
                        ProjectStatus::PendingApproval.as_db_str(),
                        ProjectStatus::Active.as_db_str(),
                    )
                    .await;
                    ApiResponse::success(updated, "审批已通过")
                } else {
                    ApiResponse::success(updated, "审批步骤已通过，等待下一步")
                }
            }
            Err(e) => {
                tracing::error!("更新审批状态失败: {}", e);
                ApiResponse::server_error("更新审批状态失败")
            }
        }
    }
}

async fn update_project_status(
    conn: &mut topems_shared_db::scope::ScopedTxn<'_>,
    project_id: Uuid,
    status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(only_own_schema_query!(
        "pm",
        "UPDATE pm.projects SET status = $1, updated_at = $2 WHERE id = $3"
    ))
    .bind(status)
    .bind(Utc::now())
    .bind(project_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
