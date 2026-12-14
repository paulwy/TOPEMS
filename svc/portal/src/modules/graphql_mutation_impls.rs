// ==================== graphql_mutation_impls：根类型字段实现（批次5 委托式拆分） ====================
// 拆分自 graphql_schema.rs：字段函数体搬移至此（pub async fn impl_*），主文件保留委托壳。

#![allow(ambiguous_glob_reexports, unused)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::cast_lossless
)]

use async_graphql::dataloader::DataLoader;
use async_graphql::Context;
use futures_util::future::join_all;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::modules::graphql_dataloader::*;
use crate::modules::graphql_helpers::*;
use crate::modules::graphql_types::*;
use crate::shared::AppState;

use crate::modules::aggregation::*;
use crate::modules::announcements::*;
use crate::modules::dashboard::*;
use crate::modules::graphql_ai_assist::*;
use crate::modules::graphql_cache::*;
use crate::modules::graphql_dataloader::*;
use crate::modules::graphql_edge_computing::*;
use crate::modules::graphql_edge_v2::*;
use crate::modules::graphql_enterprise_security::MaskingRule;
use crate::modules::graphql_enterprise_security::*;
use crate::modules::graphql_entities::*;
use crate::modules::graphql_event_bus::SubscriptionChannel;
use crate::modules::graphql_event_bus::*;
use crate::modules::graphql_federation::reset_circuit_breaker;
use crate::modules::graphql_federation::*;
use crate::modules::graphql_federation_runtime::*;
use crate::modules::graphql_federation_sdl::*;
use crate::modules::graphql_federation_v4::*;
use crate::modules::graphql_gateway_security::*;
use crate::modules::graphql_governance::*;
use crate::modules::graphql_helpers::*;
use crate::modules::graphql_monitoring::acknowledge_alert;
use crate::modules::graphql_monitoring::*;
use crate::modules::graphql_persisted_queries::*;
use crate::modules::graphql_query_business::*;
use crate::modules::graphql_query_impls::*;
use crate::modules::graphql_realtime_stream::*;
use crate::modules::graphql_redis_pubsub::*;
use crate::modules::graphql_schema::{
    decrement_subscriptions, get_active_subscriptions, get_cache_version, increment_subscriptions,
    invalidate_cache,
};
use crate::modules::graphql_security::*;
use crate::modules::graphql_semantic_cache::*;
use crate::modules::graphql_subscription_enhanced::*;
use crate::modules::graphql_types::*;
use crate::modules::help::*;
use crate::modules::monitoring::*;
use crate::modules::navigation::*;
use crate::modules::notifications::*;
use crate::modules::portal_plugin::*;
use crate::modules::query_governance::*;
use crate::modules::quick_actions::*;
use crate::modules::rate_limiting::*;
use crate::modules::schema_versioning::*;
use crate::modules::search::*;
use crate::modules::services::*;
use crate::modules::settings::*;
use crate::modules::todos::*;
use crate::modules::user::*;

/// 个人面 mutation 的调用者身份（B2-1b）。
///
/// 个人待办只能落在本人名下：`claims.sub` 是唯一来源，客户端传的 `user_id` 一律忽略
/// （它此前允许任意用户替别人建待办、或建到 "system" 名下）。
fn actor_id(ctx: &Context<'_>) -> async_graphql::Result<String> {
    let claims = ctx
        .data_opt::<topems_shared_auth::Claims>()
        .ok_or_else(|| async_graphql::Error::new("未认证：个人待办变更需要登录身份"))?;
    Ok(claims.sub.clone())
}

pub async fn impl_create_todo(
    ctx: &Context<'_>,
    title: String,
    // B2-1b：客户端传入的 user_id 刻意不用（个人待办只落本人名下），
    // 用下划线前缀显形「刻意忽略」，GraphQL 侧参数名仍由 schema 壳声明为 userId。
    _user_id: Option<String>,
) -> async_graphql::Result<UnifiedTodoGql> {
    let state = ctx.data::<AppState>()?;
    let uid = actor_id(ctx)?;

    let txn_arc = ctx.data::<RlsTxnCell>()?;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Err(async_graphql::Error::new(
            "数据库事务上下文缺失：请求事务未注入",
        ));
    };
    let mut scope = state
        .db
        .scope_with(txn)
        .await
        .map_err(|e| async_graphql::Error::new(format!("创建待办失败: {}", e)))?;
    // 待办是业务数据，必须落请求租户：从请求事务的租户 GUC 读取，缺失或为零时拒绝写入。
    let tenant_id: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_one(&mut scope)
            .await
            .map_err(|e| async_graphql::Error::new(format!("读取租户上下文失败: {}", e)))?;
    let Some(tenant_id) = tenant_id.filter(|t| !t.is_nil()) else {
        return Err(async_graphql::Error::new("缺少租户上下文：拒绝创建待办"));
    };

    let row = sqlx::query(
        r#"INSERT INTO portal.portal_todos
           (user_id, title, service_code, service_name, priority, todo_type, tenant_id)
           VALUES ($1, $2, 'portal', '门户中心', 'medium', 'personal', $3)
           RETURNING id, title, created_at"#,
    )
    .bind(&uid)
    .bind(&title)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| async_graphql::Error::new(format!("创建待办失败: {}", e)))?;
    scope
        .commit()
        .await
        .map_err(|e| async_graphql::Error::new(format!("创建待办失败: {}", e)))?;

    use sqlx::Row;
    let id: uuid::Uuid = row.try_get("id")?;
    let title: String = row
        .try_get::<Option<String>, _>("title")?
        .unwrap_or_default();
    let created_at: chrono::DateTime<chrono::Utc> = row
        .try_get("created_at")
        .unwrap_or_else(|_| chrono::Utc::now());

    Ok(UnifiedTodoGql {
        id: id.to_string(),
        title,
        source: "portal".into(),
        priority: 0,
        status: "pending".into(),
        created_at,
    })
}

pub async fn impl_complete_todo(ctx: &Context<'_>, id: String) -> async_graphql::Result<bool> {
    let state = ctx.data::<AppState>()?;
    let uuid = uuid::Uuid::parse_str(&id)
        .map_err(|e| async_graphql::Error::new(format!("无效的 ID: {}", e)))?;

    let txn_arc = ctx.data::<RlsTxnCell>()?;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Err(async_graphql::Error::new(
            "数据库事务上下文缺失：请求事务未注入",
        ));
    };
    let mut scope = state
        .db
        .scope_with(txn)
        .await
        .map_err(|e| async_graphql::Error::new(format!("更新待办失败: {}", e)))?;
    // B2-1b：只能完成本人的待办（此前只按 id + 租户，同租户成员可完成别人的待办）。
    let actor = actor_id(ctx)?;
    let result = sqlx::query(
        r#"UPDATE portal.portal_todos
           SET completed = TRUE, completed_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL"#,
    )
    .bind(uuid)
    .bind(&actor)
    .execute(&mut scope)
    .await
    .map_err(|e| async_graphql::Error::new(format!("更新待办失败: {}", e)))?;
    scope
        .commit()
        .await
        .map_err(|e| async_graphql::Error::new(format!("更新待办失败: {}", e)))?;

    Ok(result.rows_affected() > 0)
}

pub async fn impl_delete_todo(ctx: &Context<'_>, id: String) -> async_graphql::Result<bool> {
    let state = ctx.data::<AppState>()?;
    let uuid = uuid::Uuid::parse_str(&id)
        .map_err(|e| async_graphql::Error::new(format!("无效的 ID: {}", e)))?;

    let txn_arc = ctx.data::<RlsTxnCell>()?;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Err(async_graphql::Error::new(
            "数据库事务上下文缺失：请求事务未注入",
        ));
    };
    let mut scope = state
        .db
        .scope_with(txn)
        .await
        .map_err(|e| async_graphql::Error::new(format!("删除待办失败: {}", e)))?;
    // B2-1b：只能删除本人的待办。
    let actor = actor_id(ctx)?;
    let result = sqlx::query(
        r#"UPDATE portal.portal_todos
           SET deleted_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL"#,
    )
    .bind(uuid)
    .bind(&actor)
    .execute(&mut scope)
    .await
    .map_err(|e| async_graphql::Error::new(format!("删除待办失败: {}", e)))?;
    scope
        .commit()
        .await
        .map_err(|e| async_graphql::Error::new(format!("删除待办失败: {}", e)))?;

    Ok(result.rows_affected() > 0)
}

/// 解析通用变更路由的写入目标，返回 `(服务名, 路径)`。
///
/// 例外：`("erp","materials")` 必须改投 master-data —— `erp.materials` 自 2026-12-05 起
/// 是只读投影（写入口 409 `MATERIAL_READONLY_MSG`），唯一写入口是
/// `POST/PUT/DELETE /api/master-data/master-data/materials[/{id}]`。
fn resolve_write_target(
    service: &str,
    entity_type: &str,
    id: Option<&str>,
) -> Result<(String, String), String> {
    let (target_service, base_path) = match (service, entity_type) {
        ("erp", "materials") => ("master-data", "/api/master-data/master-data/materials"),
        ("erp", "customers") => ("erp", "/api/erp/customers"),
        ("erp", "suppliers") => ("erp", "/api/erp/suppliers"),
        ("crm", "contacts") => ("crm", "/api/crm/contacts"),
        ("crm", "leads") => ("crm", "/api/crm/leads"),
        ("hrm", "employees") => ("hrm", "/api/hrm/employees"),
        ("hrm", "departments") => ("hrm", "/api/hrm/departments"),
        ("finance", "accounts") => ("finance", "/api/finance/accounts"),
        ("finance", "vouchers") => ("finance", "/api/finance/vouchers"),
        ("finance", "expenses") => ("finance", "/api/finance/expenses"),
        ("mes", "work-orders") => ("mes", "/api/mes/work-orders"),
        _ => {
            return Err(format!(
                "不支持的服务或实体类型: {}/{}",
                service, entity_type
            ))
        }
    };
    let path = match id {
        Some(id) => format!("{}/{}", base_path, id),
        None => base_path.to_string(),
    };
    Ok((target_service.to_string(), path))
}

pub async fn impl_create_entity(
    _ctx: &Context<'_>,
    service: String,
    entity_type: String,
    data: serde_json::Value,
) -> async_graphql::Result<serde_json::Value> {
    // 物料主数据唯一写入口是 master-data；erp.materials 是只读投影，写会 409。
    let (base_service, path) =
        resolve_write_target(&service, &entity_type, None).map_err(async_graphql::Error::new)?;
    let base_url = service_url(&base_service);
    let url = format!("{}{}", base_url, path);
    let client = service_request(reqwest::Method::POST, &url, FEDERATION_WRITE_PERMS);

    match tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.json(&data).send(),
    )
    .await
    {
        Ok(Ok(resp)) if resp.status().is_success() => {
            let result: serde_json::Value = resp
                .json()
                .await
                .unwrap_or(serde_json::json!({"success": true}));
            Ok(result)
        }
        Ok(Ok(resp)) => {
            let status = resp.status();
            let error_body = resp.text().await.unwrap_or_default();
            Err(async_graphql::Error::new(format!(
                "创建实体失败 ({}): {}",
                status, error_body
            )))
        }
        Ok(Err(e)) => Err(async_graphql::Error::new(format!("HTTP 请求失败: {}", e))),
        Err(_) => Err(async_graphql::Error::new("创建实体超时")),
    }
}

pub async fn impl_update_entity(
    _ctx: &Context<'_>,
    service: String,
    entity_type: String,
    id: String,
    data: serde_json::Value,
) -> async_graphql::Result<serde_json::Value> {
    // 物料写入口重定向到 master-data（erp.materials 只读投影）。
    let (base_service, path) = resolve_write_target(&service, &entity_type, Some(id.as_str()))
        .map_err(async_graphql::Error::new)?;
    let base_url = service_url(&base_service);
    let url = format!("{}{}", base_url, path);
    let client = service_request(reqwest::Method::PUT, &url, FEDERATION_WRITE_PERMS);

    match tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.json(&data).send(),
    )
    .await
    {
        Ok(Ok(resp)) if resp.status().is_success() => {
            let result: serde_json::Value = resp
                .json()
                .await
                .unwrap_or(serde_json::json!({"success": true}));
            Ok(result)
        }
        Ok(Ok(resp)) => {
            let status = resp.status();
            let error_body = resp.text().await.unwrap_or_default();
            Err(async_graphql::Error::new(format!(
                "更新实体失败 ({}): {}",
                status, error_body
            )))
        }
        Ok(Err(e)) => Err(async_graphql::Error::new(format!("HTTP 请求失败: {}", e))),
        Err(_) => Err(async_graphql::Error::new("更新实体超时")),
    }
}

pub async fn impl_delete_entity(
    _ctx: &Context<'_>,
    service: String,
    entity_type: String,
    id: String,
) -> async_graphql::Result<bool> {
    // 物料写入口重定向到 master-data（erp.materials 只读投影）。
    let (base_service, path) = resolve_write_target(&service, &entity_type, Some(id.as_str()))
        .map_err(async_graphql::Error::new)?;
    let base_url = service_url(&base_service);
    let url = format!("{}{}", base_url, path);
    let client = service_request(reqwest::Method::DELETE, &url, FEDERATION_WRITE_PERMS);

    match tokio::time::timeout(std::time::Duration::from_secs(10), client.send()).await {
        Ok(Ok(resp)) if resp.status().is_success() => Ok(true),
        Ok(Ok(_)) => Ok(false),
        Ok(Err(_)) => Ok(false),
        Err(_) => Err(async_graphql::Error::new("删除实体超时")),
    }
}

pub async fn impl_publish_master_data_event(
    ctx: &Context<'_>,
    domain: String,
    action: String,
    master_data_id: String,
    source_service: String,
) -> async_graphql::Result<MasterDataEventGql> {
    let event = MasterDataEventGql {
        domain: domain.clone(),
        action: action.clone(),
        master_data_id: master_data_id.clone(),
        source_service: source_service.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
    };

    // 发布到本地 EventBus
    global_event_bus().publish(
        SubscriptionChannel::MasterDataChanged,
        serde_json::to_value(&event).unwrap_or_default(),
    );

    // 跨实例广播：构造真实 MasterDataEvent 发布到主数据 Stream
    // （topems:stream:master_data:{domain_prefix}），与入站
    // subscribe_master_data（graphql_redis_pubsub.rs）消费的流族对齐。
    // 此前误用 EventType::HealthCheck 发到 topems:stream:events:HealthCheck，
    // 该流无任何订阅方，多实例主数据 fan-out 实际断链。
    if let (Ok(md_domain), Ok(md_action)) = (
        std::str::FromStr::from_str(&domain),
        parse_master_data_action(&action),
    ) {
        let mdm_event = topems_shared_event::event::MasterDataEvent::new(
            uuid::Uuid::nil(), // 门户手动触发广播，无租户上下文；入站 GQL 映射不消费 tenant_id
            md_domain,
            md_action,
            master_data_id.clone(),
            master_data_id.clone(),
            &source_service,
            serde_json::to_value(&event).unwrap_or_default(),
        );
        if let Err(e) = mdm_event.publish().await {
            tracing::warn!(
                "[portal-gql] 主数据事件跨实例发布失败: domain={}, action={}, err={}",
                domain,
                action,
                e
            );
        }
    } else {
        tracing::warn!(
            "[portal-gql] 主数据事件域/动作无法解析，跳过跨实例广播: domain={}, action={}",
            domain,
            action
        );
    }

    invalidate_cache();
    Ok(event)
}

/// 解析 GraphQL 入参动作字符串（snake_case）为 MasterDataAction。
/// 与入站回调 `format!("{:?}", action).to_lowercase()` 输出保持一致。
fn parse_master_data_action(s: &str) -> Result<topems_shared_event::event::MasterDataAction, ()> {
    match s {
        "created" => Ok(topems_shared_event::event::MasterDataAction::Created),
        "updated" => Ok(topems_shared_event::event::MasterDataAction::Updated),
        "deleted" => Ok(topems_shared_event::event::MasterDataAction::Deleted),
        "activated" => Ok(topems_shared_event::event::MasterDataAction::Activated),
        "deactivated" => Ok(topems_shared_event::event::MasterDataAction::Deactivated),
        _ => Err(()),
    }
}

pub async fn impl_publish_notification(
    ctx: &Context<'_>,
    user_id: String,
    title: String,
    content: String,
    notification_type: String,
) -> async_graphql::Result<NotificationEventGql> {
    let event = NotificationEventGql {
        id: uuid::Uuid::new_v4().to_string(),
        user_id: user_id.clone(),
        title: title.clone(),
        content: content.clone(),
        notification_type: notification_type.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
    };

    global_event_bus().publish(
        SubscriptionChannel::NotificationReceived,
        serde_json::to_value(&event).unwrap_or_default(),
    );

    let state = ctx.data::<AppState>()?;
    if let Some(publisher) = &state.event_publisher {
        let _ = publisher
            .publish_event(
                topems_shared_event::event::EventType::PortalNotificationPublished,
                serde_json::to_value(&event).unwrap_or_default(),
            )
            .await;
    }

    invalidate_cache();
    Ok(event)
}

pub async fn impl_publish_workflow_task(
    ctx: &Context<'_>,
    task_id: String,
    assignee_id: String,
    instance_title: String,
    priority: String,
    status: String,
) -> async_graphql::Result<WorkflowTaskEventGql> {
    let event = WorkflowTaskEventGql {
        task_id: task_id.clone(),
        assignee_id: assignee_id.clone(),
        instance_title: instance_title.clone(),
        priority: priority.clone(),
        status: status.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
    };

    global_event_bus().publish(
        SubscriptionChannel::WorkflowTaskAssigned,
        serde_json::to_value(&event).unwrap_or_default(),
    );

    let state = ctx.data::<AppState>()?;
    if let Some(publisher) = &state.event_publisher {
        let _ = publisher
            .publish_event(
                topems_shared_event::event::EventType::WorkflowStarted,
                serde_json::to_value(&event).unwrap_or_default(),
            )
            .await;
    }

    invalidate_cache();
    Ok(event)
}

pub async fn impl_publish_order_status(
    ctx: &Context<'_>,
    order_id: String,
    order_type: String,
    old_status: String,
    new_status: String,
) -> async_graphql::Result<OrderStatusEventGql> {
    let event = OrderStatusEventGql {
        order_id: order_id.clone(),
        order_type: order_type.clone(),
        old_status: old_status.clone(),
        new_status: new_status.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
    };

    global_event_bus().publish(
        SubscriptionChannel::OrderStatusChanged,
        serde_json::to_value(&event).unwrap_or_default(),
    );

    let state = ctx.data::<AppState>()?;
    if let Some(publisher) = &state.event_publisher {
        let _ = publisher
            .publish_event(
                topems_shared_event::event::EventType::SalesOrderApproved,
                serde_json::to_value(&event).unwrap_or_default(),
            )
            .await;
    }

    invalidate_cache();
    Ok(event)
}

pub async fn impl_cache_invalidate(
    _ctx: &Context<'_>,
    pattern: String,
) -> async_graphql::Result<bool> {
    let count = cache_invalidate_pattern(&pattern);
    tracing::debug!("[cache] 手动失效模式 '{}'，共 {} 条", pattern, count);
    Ok(true)
}

pub async fn impl_cache_clear(_ctx: &Context<'_>) -> async_graphql::Result<bool> {
    cache_clear_all();
    tracing::debug!("[cache] 所有缓存已清空");
    Ok(true)
}

pub async fn impl_prefetch_trigger(
    _ctx: &Context<'_>,
    query_name: String,
) -> async_graphql::Result<bool> {
    let triggered = trigger_prefetch(&query_name);
    Ok(triggered)
}

pub async fn impl_approve_discovered_query(
    _ctx: &Context<'_>,
    hash: String,
) -> async_graphql::Result<bool> {
    Ok(approve_discovered_query(&hash, Some("admin")))
}

pub async fn impl_reject_discovered_query(
    _ctx: &Context<'_>,
    hash: String,
) -> async_graphql::Result<bool> {
    Ok(reject_discovered_query(&hash, Some("admin")))
}

pub async fn impl_update_auto_approval_policy(
    _ctx: &Context<'_>,
    policy: AutoApprovalPolicyInput,
) -> async_graphql::Result<bool> {
    Ok(update_auto_approval_policy(policy))
}

pub async fn impl_run_auto_approval_scan(_ctx: &Context<'_>) -> async_graphql::Result<i32> {
    Ok(run_auto_approval_scan() as i32)
}

pub async fn impl_set_field_permission(
    _ctx: &Context<'_>,
    permission: FieldPermissionInput,
) -> async_graphql::Result<FieldPermission> {
    let perm: FieldPermission = permission.into();
    set_field_permission(perm.clone());
    Ok(perm)
}

pub async fn impl_remove_field_permission(
    _ctx: &Context<'_>,
    entity_type: String,
    field_name: String,
) -> async_graphql::Result<bool> {
    Ok(remove_field_permission(&entity_type, &field_name))
}

pub async fn impl_set_masking_rule(
    _ctx: &Context<'_>,
    rule: MaskingRuleInput,
) -> async_graphql::Result<MaskingRule> {
    let r: MaskingRule = rule.into();
    set_masking_rule(r.clone());
    Ok(r)
}

pub async fn impl_remove_masking_rule(
    _ctx: &Context<'_>,
    entity_type: String,
    field_name: String,
) -> async_graphql::Result<bool> {
    Ok(remove_masking_rule(&entity_type, &field_name))
}

pub async fn impl_update_security_config(
    _ctx: &Context<'_>,
    config: SecurityConfigInput,
) -> async_graphql::Result<SecurityConfig> {
    let current = get_security_config();
    let new_config = SecurityConfig {
        field_permissions_enabled: config
            .field_permissions_enabled
            .unwrap_or(current.field_permissions_enabled),
        data_masking_enabled: config
            .data_masking_enabled
            .unwrap_or(current.data_masking_enabled),
        field_audit_enabled: config
            .field_audit_enabled
            .unwrap_or(current.field_audit_enabled),
        data_change_audit_enabled: config
            .data_change_audit_enabled
            .unwrap_or(current.data_change_audit_enabled),
        default_deny: config.default_deny.unwrap_or(current.default_deny),
        audit_sensitive_fields_only: config
            .audit_sensitive_fields_only
            .unwrap_or(current.audit_sensitive_fields_only),
    };
    Ok(update_security_config(new_config))
}

pub async fn impl_cancel_subscription(
    _ctx: &Context<'_>,
    id: String,
) -> async_graphql::Result<bool> {
    Ok(cancel_subscription_by_id(&id))
}

pub async fn impl_cancel_all_subscriptions(
    _ctx: &Context<'_>,
    connection_id: String,
) -> async_graphql::Result<u64> {
    Ok(cancel_all_subscriptions_by_connection(&connection_id))
}

pub async fn impl_apply_optimization(
    _ctx: &Context<'_>,
    query_hash: String,
    suggestion_id: String,
) -> async_graphql::Result<bool> {
    Ok(apply_optimization_suggestion(&query_hash, &suggestion_id))
}

pub async fn impl_generate_cache_recommendations(_ctx: &Context<'_>) -> async_graphql::Result<u32> {
    Ok(generate_cache_recommendations())
}

pub async fn impl_accept_cache_recommendation(
    _ctx: &Context<'_>,
    query_hash: String,
) -> async_graphql::Result<bool> {
    Ok(accept_cache_recommendation(&query_hash))
}

pub async fn impl_federation_reset_circuit_breaker(
    _ctx: &Context<'_>,
    service: String,
) -> async_graphql::Result<bool> {
    Ok(reset_circuit_breaker(&service))
}

pub async fn impl_federation_cache_invalidate(
    _ctx: &Context<'_>,
    query_hash: Option<String>,
) -> async_graphql::Result<bool> {
    if let Some(hash) = query_hash {
        Ok(FederatedCacheManager::invalidate_query_cache(&hash))
    } else {
        Ok(FederatedCacheManager::clear_all_cache())
    }
}

pub async fn impl_federation_cache_clear(_ctx: &Context<'_>) -> async_graphql::Result<bool> {
    Ok(FederatedCacheManager::clear_all_cache())
}

pub async fn impl_federation_set_circuit_breaker_config(
    _ctx: &Context<'_>,
    service: String,
    config: CircuitBreakerConfigInputGql,
) -> async_graphql::Result<bool> {
    Ok(set_circuit_breaker_config(&service, config))
}

pub async fn impl_add_alert_rule(
    _ctx: &Context<'_>,
    input: AlertRuleInput,
) -> async_graphql::Result<String> {
    Ok(add_alert_rule(input))
}

pub async fn impl_update_alert_rule(
    _ctx: &Context<'_>,
    id: String,
    input: AlertRuleInput,
) -> async_graphql::Result<bool> {
    Ok(update_alert_rule(&id, input))
}

pub async fn impl_delete_alert_rule(_ctx: &Context<'_>, id: String) -> async_graphql::Result<bool> {
    Ok(delete_alert_rule(&id))
}

pub async fn impl_acknowledge_alert(_ctx: &Context<'_>, id: String) -> async_graphql::Result<bool> {
    Ok(acknowledge_alert(&id))
}

pub async fn impl_resolve_alert(_ctx: &Context<'_>, id: String) -> async_graphql::Result<bool> {
    Ok(resolve_alert(&id))
}

pub async fn impl_test_alert(
    _ctx: &Context<'_>,
    alert_type: AlertType,
    level: AlertLevel,
) -> async_graphql::Result<String> {
    Ok(test_alert(alert_type, level))
}

pub async fn impl_reset_graphql_metrics(_ctx: &Context<'_>) -> async_graphql::Result<bool> {
    reset_metrics();
    Ok(true)
}

pub async fn impl_deploy_edge_function(
    _ctx: &Context<'_>,
    name: String,
    handler: String,
    route_pattern: String,
    cache_ttl_ms: i64,
) -> async_graphql::Result<String> {
    Ok(EdgeComputeManager::deploy_function(
        &name,
        &handler,
        &route_pattern,
        cache_ttl_ms,
    ))
}

pub async fn impl_execute_at_edge(
    _ctx: &Context<'_>,
    function_name: String,
    input: serde_json::Value,
    region: Option<String>,
) -> async_graphql::Result<serde_json::Value> {
    Ok(EdgeComputeManager::execute_at_edge(
        &function_name,
        &input,
        region.as_deref(),
    ))
}

pub async fn impl_cdn_cache_warm(
    _ctx: &Context<'_>,
    query_hashes: Vec<String>,
) -> async_graphql::Result<u32> {
    Ok(CdnCacheManager::warm_cache(&query_hashes))
}

pub async fn impl_cdn_cache_prefetch(
    _ctx: &Context<'_>,
    query_hashes: Vec<String>,
) -> async_graphql::Result<u32> {
    Ok(CdnCacheManager::prefetch(&query_hashes))
}

pub async fn impl_cdn_cache_invalidate_by_tag(
    _ctx: &Context<'_>,
    tags: Vec<String>,
) -> async_graphql::Result<u32> {
    Ok(CdnCacheManager::invalidate_by_tag(&tags))
}

pub async fn impl_cdn_cache_purge_all(_ctx: &Context<'_>) -> async_graphql::Result<bool> {
    Ok(CdnCacheManager::purge_all())
}

pub async fn impl_update_stream_config(
    _ctx: &Context<'_>,
    config: StreamConfigInput,
) -> async_graphql::Result<bool> {
    Ok(StreamingResponseManager::update_config(config))
}

pub async fn impl_register_schema(
    _ctx: &Context<'_>,
    service: String,
    version: String,
    sdl: String,
) -> async_graphql::Result<String> {
    let entry = {
        let mut registry = schema_registry().lock().unwrap_or_else(|e| e.into_inner());
        registry.register(&service, &version, &sdl, "user")
    };
    let mut manager = schema_version_manager()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    manager.publish(&service, &version, "", &sdl);
    Ok(entry.version)
}

pub async fn impl_deprecate_schema_version(
    _ctx: &Context<'_>,
    service: String,
    version: String,
) -> async_graphql::Result<bool> {
    let mut registry = schema_registry().lock().unwrap_or_else(|e| e.into_inner());
    Ok(registry.deprecate(&service, &version))
}

pub async fn impl_retire_schema_version(
    _ctx: &Context<'_>,
    service: String,
    version: String,
) -> async_graphql::Result<bool> {
    let mut registry = schema_registry().lock().unwrap_or_else(|e| e.into_inner());
    Ok(registry.retire(&service, &version))
}

pub async fn impl_add_contract_test(
    _ctx: &Context<'_>,
    input: ContractTestInput,
) -> async_graphql::Result<String> {
    let mut runner = contract_test_runner()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(runner.add_test(input))
}

pub async fn impl_update_contract_test(
    _ctx: &Context<'_>,
    id: String,
    input: ContractTestInput,
) -> async_graphql::Result<bool> {
    let mut runner = contract_test_runner()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(runner.update_test(&id, input))
}

pub async fn impl_delete_contract_test(
    _ctx: &Context<'_>,
    id: String,
) -> async_graphql::Result<bool> {
    let mut runner = contract_test_runner()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(runner.remove_test(&id))
}

pub async fn impl_run_contract_test(
    _ctx: &Context<'_>,
    id: String,
) -> async_graphql::Result<ContractTestResultGql> {
    let mut runner = contract_test_runner()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    runner
        .run_test(&id)
        .ok_or_else(|| async_graphql::Error::new(format!("Contract test '{}' not found", id)))
}

pub async fn impl_run_all_contract_tests(
    _ctx: &Context<'_>,
    service: Option<String>,
) -> async_graphql::Result<u32> {
    let mut runner = contract_test_runner()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(runner.run_all(service.as_deref()))
}

pub async fn impl_publish_schema_version(
    _ctx: &Context<'_>,
    service: String,
    version: String,
    changelog: String,
) -> async_graphql::Result<String> {
    let sdl = {
        let registry = schema_registry().lock().unwrap_or_else(|e| e.into_inner());
        registry
            .get_version(&service, &version)
            .map(|v| v.sdl)
            .unwrap_or_default()
    };
    let mut manager = schema_version_manager()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(manager.publish(&service, &version, &changelog, &sdl))
}

pub async fn impl_promote_schema_version(
    _ctx: &Context<'_>,
    service: String,
    version: String,
) -> async_graphql::Result<bool> {
    let mut manager = schema_version_manager()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(manager.promote(&service, &version))
}

#[cfg(test)]
mod write_target_tests {
    use super::resolve_write_target;

    #[test]
    fn materials_write_goes_to_master_data() {
        let (svc, path) =
            resolve_write_target("erp", "materials", None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(svc, "master-data");
        assert_eq!(path, "/api/master-data/master-data/materials");

        let (svc, path) =
            resolve_write_target("erp", "materials", Some("m-1")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(svc, "master-data");
        assert_eq!(path, "/api/master-data/master-data/materials/m-1");
    }

    #[test]
    fn other_entities_keep_their_own_service() {
        let (svc, path) =
            resolve_write_target("erp", "customers", Some("c-1")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(svc, "erp");
        assert_eq!(path, "/api/erp/customers/c-1");
    }

    #[test]
    fn unknown_entity_is_rejected() {
        assert!(resolve_write_target("erp", "unknown", None).is_err());
    }
}
