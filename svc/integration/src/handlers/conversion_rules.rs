use axum::extract::{Extension, Path, State};
use axum::Json;
use chrono::Utc;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use topems_shared_core::{response::ApiResponse, TopemsError};

use crate::conversion_rules::{
    get_rule_executions, insert_conversion_rule, list_conversion_rules, ConversionExecution,
    ConversionRule, CreateConversionRuleRequest, ExecuteConversionRequest,
    ExecuteConversionResponse, RuleStatus, TriggerType, UpdateConversionRuleRequest,
};
use crate::models::AppState;
use crate::rule_engine::ConversionEngine;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:conversion:read"])),
    path = "/api/integration/rules",
    tag = "integration",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_conversion_rules_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ConversionRule>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match list_conversion_rules(&mut scope).await {
        Ok(rules) => ApiResponse::success(rules, "Conversion rules retrieved successfully"),
        Err(e) => {
            tracing::error!("Failed to fetch conversion rules: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to fetch conversion rules", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:conversion:read"])),
    path = "/api/integration/rules/{id}",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ConversionRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match sqlx::query_as::<_, ConversionRule>(
        only_own_schema_query!("integration", "SELECT id, tenant_id, code, name, description, source_system, source_entity, target_system, target_entity, trigger_type, trigger_condition, field_mappings, transform_script, status, priority, is_enabled, max_retries, retry_interval_secs, stop_on_failure, created_at, updated_at FROM integration.conversion_rules WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(rule) => ApiResponse::success(rule, "Conversion rule found"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("Conversion rule not found"),
        Err(e) => {
            tracing::error!("Failed to fetch conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to fetch conversion rule", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/rules",
    request_body = CreateConversionRuleRequest,
    tag = "integration",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateConversionRuleRequest>,
) -> ApiResponse<ConversionRule> {
    let id = Uuid::new_v4();
    let now = Utc::now();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let rule = ConversionRule {
        id,
        tenant_id: req.tenant_id,
        code: req.code,
        name: req.name,
        description: req.description,
        source_system: req.source_system,
        source_entity: req.source_entity,
        target_system: req.target_system,
        target_entity: req.target_entity,
        trigger_type: req.trigger_type,
        trigger_condition: req.trigger_condition,
        field_mappings: serde_json::to_value(&req.field_mappings)
            .unwrap_or(serde_json::Value::Array(vec![])),
        transform_script: req.transform_script,
        status: RuleStatus::Draft,
        priority: req.priority.unwrap_or(100),
        is_enabled: false,
        max_retries: req.max_retries.unwrap_or(3),
        retry_interval_secs: req.retry_interval_secs.unwrap_or(60),
        stop_on_failure: req.stop_on_failure.unwrap_or(false),
        created_at: now,
        updated_at: now,
    };

    match insert_conversion_rule(&mut scope, &rule).await {
        Ok(_) => ApiResponse::success(rule, "Conversion rule created successfully"),
        Err(e) => {
            tracing::error!("Failed to create conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to create conversion rule", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/rules/{id}",
    request_body = UpdateConversionRuleRequest,
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateConversionRuleRequest>,
) -> ApiResponse<ConversionRule> {
    let now = Utc::now();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let row = sqlx::query(
        only_own_schema_query!("integration", "UPDATE integration.conversion_rules SET name = COALESCE($1, name), description = COALESCE($2, description), trigger_type = COALESCE($3, trigger_type), trigger_condition = COALESCE($4, trigger_condition), field_mappings = COALESCE($5, field_mappings), transform_script = COALESCE($6, transform_script), status = COALESCE($7, status), priority = COALESCE($8, priority), is_enabled = COALESCE($9, is_enabled), max_retries = COALESCE($10, max_retries), retry_interval_secs = COALESCE($11, retry_interval_secs), stop_on_failure = COALESCE($12, stop_on_failure), updated_at = $13 WHERE id = $14 RETURNING id, code, name, description, source_system, source_entity, target_system, target_entity, trigger_type, trigger_condition, field_mappings, transform_script, status, priority, is_enabled, max_retries, retry_interval_secs, stop_on_failure, created_at, updated_at, tenant_id")
    )
    .bind(&req.name)
    .bind(&req.description)
    .bind(req.trigger_type.as_ref().map(|v| v.as_str().to_string()))
    .bind(&req.trigger_condition)
    .bind(req.field_mappings.as_ref().map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Array(vec![]))))
    .bind(&req.transform_script)
    .bind(req.status.as_ref().map(|v| v.as_str().to_string()))
    .bind(req.priority)
    .bind(req.is_enabled)
    .bind(req.max_retries)
    .bind(req.retry_interval_secs)
    .bind(req.stop_on_failure)
    .bind(now)
    .bind(id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => ApiResponse::success(
            ConversionRule {
                id: r.get("id"),
                tenant_id: r.get("tenant_id"),
                code: r.get("code"),
                name: r.get("name"),
                description: r.get("description"),
                source_system: r.get("source_system"),
                source_entity: r.get("source_entity"),
                target_system: r.get("target_system"),
                target_entity: r.get("target_entity"),
                trigger_type: TriggerType::from_str(r.get::<String, _>("trigger_type").as_str()),
                trigger_condition: r.get("trigger_condition"),
                field_mappings: r.get("field_mappings"),
                transform_script: r.get("transform_script"),
                status: RuleStatus::from_str(r.get::<String, _>("status").as_str()),
                priority: r.get("priority"),
                is_enabled: r.get("is_enabled"),
                max_retries: r.get("max_retries"),
                retry_interval_secs: r.get("retry_interval_secs"),
                stop_on_failure: r.get("stop_on_failure"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            },
            "Conversion rule updated successfully",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("Conversion rule not found"),
        Err(e) => {
            tracing::error!("Failed to update conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to update conversion rule", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/rules/{id}",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match sqlx::query(only_own_schema_query!(
        "integration",
        "UPDATE integration.conversion_rules SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut scope)
    .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                ApiResponse::not_found("Conversion rule not found")
            } else {
                ApiResponse::success((), "Conversion rule deleted successfully")
            }
        }
        Err(e) => {
            tracing::error!("Failed to delete conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to delete conversion rule", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:conversion:read"])),
    path = "/api/integration/rules/{id}/executions",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_rule_executions_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Vec<ConversionExecution>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match get_rule_executions(&mut scope, id, 100).await {
        Ok(executions) => {
            ApiResponse::success(executions, "Rule executions retrieved successfully")
        }
        Err(e) => {
            tracing::error!("Failed to fetch rule executions: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to fetch rule executions", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:conversion:admin"])),
    path = "/api/integration/rules/{id}/execute",
    request_body = ExecuteConversionRequest,
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn execute_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<ExecuteConversionRequest>,
) -> ApiResponse<ExecuteConversionResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    let rule = match sqlx::query_as::<_, ConversionRule>(
        only_own_schema_query!("integration", "SELECT id, tenant_id, code, name, description, source_system, source_entity, target_system, target_entity, trigger_type, trigger_condition, field_mappings, transform_script, status, priority, is_enabled, max_retries, retry_interval_secs, stop_on_failure, created_at, updated_at FROM integration.conversion_rules WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r,
        Err(sqlx::Error::RowNotFound) => {
            return ApiResponse::not_found("Conversion rule not found")
        }
        Err(e) => {
            tracing::error!("Failed to fetch rule: {}", e);
            return ApiResponse::from(TopemsError::internal("Failed to fetch rule", e));
        }
    };

    if !rule.is_enabled {
        return ApiResponse::bad_request("Conversion rule is not enabled");
    }

    // 第 152 批：接真实字段映射（FieldMapper）。此前这里直接回 `success: true` +
    // `target_record_id = Uuid::new_v4()` + `target_data = 请求原文`，并把 completed 写回执行表
    // —— 没有做任何映射，只是把请求抄了一遍。
    if !ConversionEngine::can_execute(&rule, &req.source_data) {
        return ApiResponse::bad_request("规则未启用、状态非 active 或触发条件不满足，未执行");
    }

    let execution = match ConversionEngine::execute(&rule, &req.source_record_id, &req.source_data)
    {
        Ok(execution) => execution,
        Err(e) => {
            tracing::error!("字段映射执行失败: {:?}", e);
            return ApiResponse::unprocessable("字段映射执行失败，请检查规则的 field_mappings");
        }
    };

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "integration",
        "INSERT INTO integration.conversion_executions (id, tenant_id, rule_id, rule_code, source_record_id, target_record_id, source_data, target_data, status, retry_count, started_at, completed_at, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"
    ))
    .bind(execution.id)
    .bind(execution.tenant_id)
    .bind(execution.rule_id)
    .bind(&execution.rule_code)
    .bind(&execution.source_record_id)
    // 目标系统写入未接入：target_record_id 保持 NULL，不回填编造 UUID。
    .bind(Option::<String>::None)
    .bind(&execution.source_data)
    .bind(&execution.target_data)
    .bind(&execution.status)
    .bind(execution.retry_count)
    .bind(execution.started_at)
    .bind(execution.completed_at)
    .bind(execution.created_at)
    .execute(&mut scope)
    .await
    {
        tracing::error!("写入转换执行记录失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::from(TopemsError::internal("写入转换执行记录失败", e));
    }

    let response = ExecuteConversionResponse {
        execution_id: execution.id,
        success: true,
        target_record_id: None,
        target_data: execution.target_data,
        message: "字段映射已完成；目标系统写入尚未接入，target_record_id 为空".to_string(),
        error_message: None,
    };

    ApiResponse::success(response, "Conversion mapping executed")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:conversion:admin"])),
    path = "/api/integration/rules/{id}/enable",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn enable_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ConversionRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match sqlx::query_as::<_, ConversionRule>(
        only_own_schema_query!("integration", "UPDATE integration.conversion_rules SET is_enabled = true, status = 'active', updated_at = $2 WHERE id = $1 RETURNING *"),
    )
    .bind(id)
    .bind(Utc::now())
    .fetch_one(&mut scope)
    .await
    {
        Ok(rule) => ApiResponse::success(rule, "Conversion rule enabled successfully"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("Conversion rule not found"),
        Err(e) => {
            tracing::error!("Failed to enable conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to enable conversion rule", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:conversion:admin"])),
    path = "/api/integration/rules/{id}/disable",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn disable_conversion_rule_api(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ConversionRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库事务不可用".to_string()));
        }
    };

    match sqlx::query_as::<_, ConversionRule>(
        only_own_schema_query!("integration", "UPDATE integration.conversion_rules SET is_enabled = false, status = 'inactive', updated_at = $2 WHERE id = $1 RETURNING *"),
    )
    .bind(id)
    .bind(Utc::now())
    .fetch_one(&mut scope)
    .await
    {
        Ok(rule) => ApiResponse::success(rule, "Conversion rule disabled successfully"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("Conversion rule not found"),
        Err(e) => {
            tracing::error!("Failed to disable conversion rule: {}", e);
            ApiResponse::from(TopemsError::internal("Failed to disable conversion rule", e))
        }
    }
}

// ===== 前端 V2 契约别名：/conversion-rules*（与 /rules* 同 handler，独立注解承载契约） =====

/// V2 别名：GET /api/integration/conversion-rules
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:conversion:read"])),
    path = "/api/integration/conversion-rules",
    tag = "integration",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_conversion_rules_v2_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ConversionRule>> {
    list_conversion_rules_api(State(state), Extension(txn_arc)).await
}

/// V2 别名：POST /api/integration/conversion-rules
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/conversion-rules",
    request_body = CreateConversionRuleRequest,
    tag = "integration",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_conversion_rule_v2_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateConversionRuleRequest>,
) -> ApiResponse<ConversionRule> {
    create_conversion_rule_api(State(state), Extension(txn_arc), Json(req)).await
}

/// V2 别名：GET /api/integration/conversion-rules/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:conversion:read"])),
    path = "/api/integration/conversion-rules/{id}",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_conversion_rule_v2_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ConversionRule> {
    get_conversion_rule_api(State(state), Extension(txn_arc), Path(id)).await
}

/// V2 别名：PUT /api/integration/conversion-rules/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/conversion-rules/{id}",
    request_body = UpdateConversionRuleRequest,
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_conversion_rule_v2_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateConversionRuleRequest>,
) -> ApiResponse<ConversionRule> {
    update_conversion_rule_api(State(state), Extension(txn_arc), Path(id), Json(req)).await
}

/// V2 别名：DELETE /api/integration/conversion-rules/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:conversion:write"])),
    path = "/api/integration/conversion-rules/{id}",
    tag = "integration",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_conversion_rule_v2_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    delete_conversion_rule_api(State(state), Extension(txn_arc), Path(id)).await
}
