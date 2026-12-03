// unified-core 模块 OpenAPI 文档提取
//
// 独立于 main.rs 中的 ApiDoc（覆盖全平台），
// 此处注册 IAM / Doc / File 核心 schema 与路径，
// 供 scripts/openapi/generate.sh --extract 模式通过 cargo test 提取。
//
// 与 WMS openapi.rs 同样的模式：自定义 schema 结构 + components(schemas(...))。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::modules::flow::approval::{ApprovalTask, ApprovalTaskListResponse};
use crate::modules::flow::models::{
    CreateInstanceRequest, CreateWorkflowRequest, MonthlyData, StatisticsResponse,
    TaskActionRequest, TaskBatchRequest, TaskBatchResult, TaskFailure, TaskStats,
    UpdateWorkflowRequest, Workflow, WorkflowInstance, WorkflowStat, WorkflowTask,
};

// ============ IAM 核心 Schema ============

/// IAM 用户实体
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub full_name: Option<String>,
    pub is_active: bool,
    pub is_superuser: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// IAM 角色实体
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Role {
    pub id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub description: Option<String>,
    pub permissions: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// IAM 权限实体
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Permission {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub module: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// unified-core OpenAPI 文档（IAM + Flow + Doc + File 模块）
#[derive(OpenApi)]
#[openapi(
    components(
        schemas(
            User,
            Role,
            Permission,
            // ===== Flow module schemas =====
            Workflow,
            CreateWorkflowRequest,
            UpdateWorkflowRequest,
            WorkflowInstance,
            CreateInstanceRequest,
            WorkflowTask,
            TaskActionRequest,
            TaskBatchRequest,
            TaskBatchResult,
            TaskFailure,
            TaskStats,
            StatisticsResponse,
            WorkflowStat,
            MonthlyData,
            ApprovalTask,
            ApprovalTaskListResponse,
        ),
    ),
    paths(
        crate::modules::master::handlers::create_ref_handler,
        crate::modules::master::handlers::update_ref_handler,
        crate::modules::master::handlers::delete_ref_handler,
        // backfill: 路由已挂、此前未登记
        crate::modules::iam::auth::delete_session,
        crate::modules::iam::auth::get_password_policy,
        crate::modules::iam::auth::get_security_settings,
        crate::modules::iam::auth::list_sessions,
        crate::modules::iam::auth::revoke_all_sessions,
        crate::modules::iam::permission::create_permission,
        crate::modules::iam::permission::delete_permission,
        crate::modules::iam::permission::health,
        crate::modules::iam::permission::update_permission,
        crate::modules::iam::permission_verify::get_my_permissions,
        crate::modules::iam::role::add_role_permission,
        crate::modules::iam::role::create_role,
        crate::modules::iam::role::delete_role,
        crate::modules::iam::role::get_role_permissions,
        crate::modules::iam::role::remove_role_permission,
        crate::modules::iam::role::update_role,
        crate::modules::iam::user::access_log::create_access_log,
        crate::modules::iam::user::access_log::get_login_history,
        crate::modules::iam::user::access_log::get_user_access_logs,
        crate::modules::iam::user::access_log::list_access_logs,
        crate::modules::iam::user::batch::batch_delete_users,
        crate::modules::iam::user::batch::batch_update_users,
        crate::modules::iam::user::batch::get_effective_permissions,
        crate::modules::iam::user::crud::delete_user,
        crate::modules::iam::user::crud::get_user,
        crate::modules::iam::user::crud::update_user,
        crate::modules::iam::user::profile::get_current_user,
        crate::modules::iam::user::profile::get_preferences,
        crate::modules::iam::user::profile::update_preferences,
        crate::modules::iam::user::profile_ext::change_my_password,
        crate::modules::iam::user::profile_ext::check_my_permission,
        crate::modules::iam::user::profile_ext::update_current_user,
        crate::modules::iam::user::profile_ext::update_my_avatar,
        crate::modules::iam::user::roles::assign_user_role,
        crate::modules::iam::user::roles::get_user_roles,
        crate::modules::iam::user::roles::remove_user_role,
        crate::modules::iam::auth::login,
        crate::modules::iam::auth::register,
        // ===== IAM 权限管理 =====
        crate::modules::iam::role::list_roles,
        crate::modules::iam::role::get_role,
        crate::modules::iam::permission::list_permissions,
        crate::modules::iam::position::list_positions,
        crate::modules::iam::permission_verify::verify_permission,
        crate::modules::iam::permission_verify::verify_multiple_permissions,
        crate::modules::iam::resource_permission::grant_role_resource_permissions,
        crate::modules::iam::resource_permission::revoke_role_resource_permissions,
        crate::modules::iam::resource_permission::set_user_resource_exception,
        crate::modules::iam::resource_permission::remove_user_resource_exception,
        crate::modules::iam::resource_permission::list_role_resource_permissions,
        crate::modules::iam::resource_permission::list_user_resource_permissions,
        crate::modules::iam::resource_permission::list_resource_permissions,
        crate::modules::iam::user::crud::list_users,
        crate::modules::iam::user::crud::create_user,
        crate::modules::iam::user::profile_ext::get_my_permissions,
        crate::modules::iam::user::roles::get_user_permissions,
        // ===== Core menu（系统级共享菜单，tenant_id 可空）=====
        crate::modules::menu::handlers::list_groups,
        crate::modules::menu::handlers::get_group,
        crate::modules::menu::handlers::list_menus,
        crate::modules::menu::handlers::get_menu,
        // ===== Core system audit（审计日志列表/详情/导出/统计）=====
        crate::modules::system_audit::list_audit_logs,
        crate::modules::system_audit::get_audit_log,
        crate::modules::system_audit::export_audit_logs,
        crate::modules::system_audit::get_audit_stats,
        // ===== Core automation / IAM 细分 / menu 写操作 =====
        crate::modules::automation::bulk_import_variables,
        crate::modules::automation::cancel_run,
        crate::modules::automation::create_rule,
        crate::modules::automation::create_variable,
        crate::modules::automation::delete_rule,
        crate::modules::automation::delete_variable,
        crate::modules::automation::disable_rule,
        crate::modules::automation::duplicate_rule,
        crate::modules::automation::enable_rule,
        crate::modules::automation::get_dashboard_stats,
        crate::modules::automation::get_designer_canvas,
        crate::modules::automation::get_designer_resources,
        crate::modules::automation::get_rule,
        crate::modules::automation::get_rule_by_code,
        crate::modules::automation::get_run,
        crate::modules::automation::get_run_log_by_id,
        crate::modules::automation::get_run_logs,
        crate::modules::automation::get_run_steps,
        crate::modules::automation::get_variable,
        crate::modules::automation::health_check,
        crate::modules::automation::list_rules,
        crate::modules::automation::list_runs,
        crate::modules::automation::list_variables,
        crate::modules::automation::purge_runs,
        crate::modules::automation::retry_run,
        crate::modules::automation::reveal_variable,
        crate::modules::automation::save_designer_canvas,
        crate::modules::automation::sync_from_rule,
        crate::modules::automation::sync_to_rule,
        crate::modules::automation::trigger_rule,
        crate::modules::automation::update_rule,
        crate::modules::automation::update_variable,
        crate::modules::automation::validate_canvas,
        crate::modules::iam::permission_metadata::get_permission_metadata,
        crate::modules::iam::permission_verify::check_resource_permission,
        crate::modules::iam::position::create_position,
        crate::modules::iam::position::delete_position,
        crate::modules::iam::position::get_position,
        crate::modules::iam::position::update_position,
        crate::modules::iam::user::validation::check_email_availability,
        crate::modules::iam::user::validation::check_username_availability,
        crate::modules::iam::user_permission::get_user_permissions,
        crate::modules::iam::user_permission::update_user_permissions,
        crate::modules::iam::user_position::assign_position,
        crate::modules::iam::user_position::batch_assign_positions,
        crate::modules::iam::user_position::get_position_users,
        crate::modules::iam::user_position::get_user_positions,
        crate::modules::iam::user_position::unassign_position,
        crate::modules::menu::handlers::create_group,
        crate::modules::menu::handlers::create_menu,
        crate::modules::menu::handlers::delete_group,
        crate::modules::menu::handlers::delete_menu,
        crate::modules::menu::handlers::my_menu_tree,
        crate::modules::menu::handlers::update_group,
        crate::modules::menu::handlers::update_menu,

        // ===== Core engagement / MDM / file / flow / iam status =====
        crate::modules::engagement::handlers::list_comments,
        crate::modules::engagement::handlers::create_comment,
        crate::modules::engagement::handlers::update_comment,
        crate::modules::engagement::handlers::delete_comment,
        crate::modules::engagement::handlers::list_favorites,
        crate::modules::engagement::handlers::check_favorite,
        crate::modules::engagement::handlers::add_favorite,
        crate::modules::engagement::handlers::remove_favorite,
        crate::modules::master::handlers::list_refs_handler,
        crate::modules::master::handlers::get_overall_stats_handler,
        crate::modules::master::handlers::get_sync_status_handler,
        crate::modules::master::handlers::get_ref_handler,
        crate::modules::master::handlers::list_changes_handler,
        crate::modules::master::handlers::get_ref_by_code_handler,
        crate::modules::master::handlers::list_pending_approvals_handler,
        crate::modules::master::handlers::list_approval_history_handler,
        crate::modules::master::handlers::get_quality_report_handler,
        crate::modules::master::handlers::list_duplicates_handler,
        crate::modules::master::handlers::list_stale_handler,
        crate::modules::master::handlers::list_reconciliation_logs_handler,
        crate::modules::master::handlers::create_approval_handler,
        crate::modules::master::handlers::review_approval_handler,
        crate::modules::master::handlers::run_reconciliation_handler,
        crate::modules::master::handlers::resolve_reconciliation_issue_handler,
        crate::modules::iam::user::status::disable_user,
        crate::modules::iam::user::status::enable_user,
        crate::modules::iam::user::status::change_password,
        crate::modules::file::manage::list_files,
        crate::modules::file::manage::search_files,
        crate::modules::file::download::download_file,
        crate::modules::file::upload::upload_file,
        crate::modules::file::upload::upload_multiple,
        crate::modules::file::download::preview_file,
        crate::modules::file::download::get_thumbnail,
        crate::modules::file::download::thumbnail_compat,
        crate::modules::file::manage::get_file,
        crate::modules::file::manage::update_file,
        crate::modules::file::manage::delete_file,
        crate::modules::file::manage::move_file,
        crate::modules::file::manage::copy_file,
        crate::modules::file::manage::set_file_permissions,
        crate::modules::file::manage::get_file_permissions,
        crate::modules::file::manage::get_shared_files,
        crate::modules::file::manage::get_file_stats,
        crate::modules::file::manage::export_files,
        crate::modules::flow::variable::get_global_variables,
        crate::modules::flow::rule::list_rules,
        crate::modules::flow::rule::get_rule,
        crate::modules::flow::rule::create_rule,
        crate::modules::flow::rule::update_rule,
        crate::modules::flow::rule::delete_rule,
        crate::modules::flow::rule::batch_update_rules,
        // ===== Core tenant（租户管理全家桶，真实现但此前零注解零登记）=====
        crate::modules::tenant::handlers::activate_module,
        crate::modules::tenant::handlers::activate_tenant,
        crate::modules::tenant::handlers::add_tenant_card,
        crate::modules::tenant::handlers::add_tenant_domain,
        crate::modules::tenant::handlers::add_tenant_ip_whitelist,
        crate::modules::tenant::handlers::cancel_tenant_subscription,
        crate::modules::tenant::handlers::collect_tenant_usage,
        crate::modules::tenant::handlers::create_tenant,
        crate::modules::tenant::handlers::create_tenant_integration,
        crate::modules::tenant::handlers::create_tenant_webhook,
        crate::modules::tenant::handlers::deactivate_module,
        crate::modules::tenant::handlers::delete_tenant,
        crate::modules::tenant::handlers::delete_tenant_api_key,
        crate::modules::tenant::handlers::delete_tenant_integration,
        crate::modules::tenant::handlers::delete_tenant_webhook,
        crate::modules::tenant::handlers::disable_tenant_2fa,
        crate::modules::tenant::handlers::disable_tenant_feature,
        crate::modules::tenant::handlers::enable_tenant_2fa,
        crate::modules::tenant::handlers::enable_tenant_feature,
        crate::modules::tenant::handlers::export_tenant_audit_logs,
        crate::modules::tenant::handlers::generate_tenant_api_key,
        crate::modules::tenant::handlers::get_billing_info,
        crate::modules::tenant::handlers::get_current_tenant_context,
        crate::modules::tenant::handlers::get_governance_trends,
        crate::modules::tenant::handlers::get_invoices,
        crate::modules::tenant::handlers::get_my_tenants,
        crate::modules::tenant::handlers::get_tenant,
        crate::modules::tenant::handlers::get_tenant_activity,
        crate::modules::tenant::handlers::get_tenant_analytics_overview,
        crate::modules::tenant::handlers::get_tenant_api_usage,
        crate::modules::tenant::handlers::get_tenant_audit_log,
        crate::modules::tenant::handlers::get_tenant_branding,
        crate::modules::tenant::handlers::get_tenant_by_code,
        crate::modules::tenant::handlers::get_tenant_by_slug,
        crate::modules::tenant::handlers::get_tenant_domains,
        crate::modules::tenant::handlers::get_tenant_email_config,
        crate::modules::tenant::handlers::get_tenant_features,
        crate::modules::tenant::handlers::get_tenant_invoice,
        crate::modules::tenant::handlers::get_tenant_password_policy,
        crate::modules::tenant::handlers::get_tenant_quota,
        crate::modules::tenant::handlers::get_tenant_real_time,
        crate::modules::tenant::handlers::get_tenant_security,
        crate::modules::tenant::handlers::get_tenant_settings,
        crate::modules::tenant::handlers::get_tenant_stats,
        crate::modules::tenant::handlers::get_tenant_subscription,
        crate::modules::tenant::handlers::get_tenant_top_endpoints,
        crate::modules::tenant::handlers::get_tenant_usage,
        crate::modules::tenant::handlers::get_tenant_user_stats,
        crate::modules::tenant::handlers::get_tenant_users,
        crate::modules::tenant::handlers::get_usage_metrics,
        crate::modules::tenant::handlers::invite_member,
        crate::modules::tenant::handlers::list_tenant_api_keys,
        crate::modules::tenant::handlers::list_tenant_audit_logs,
        crate::modules::tenant::handlers::list_tenant_integrations,
        crate::modules::tenant::handlers::list_tenant_modules,
        crate::modules::tenant::handlers::list_tenant_sessions,
        crate::modules::tenant::handlers::list_tenant_webhooks,
        crate::modules::tenant::handlers::list_tenants,
        crate::modules::tenant::handlers::onboard_tenant,
        crate::modules::tenant::handlers::pay_tenant_invoice,
        crate::modules::tenant::handlers::refresh_governance,
        crate::modules::tenant::handlers::remove_member,
        crate::modules::tenant::handlers::remove_tenant_card,
        crate::modules::tenant::handlers::remove_tenant_domain,
        crate::modules::tenant::handlers::remove_tenant_ip_whitelist,
        crate::modules::tenant::handlers::revoke_all_tenant_sessions,
        crate::modules::tenant::handlers::revoke_tenant_session,
        crate::modules::tenant::handlers::rotate_tenant_api_key,
        crate::modules::tenant::handlers::suspend_tenant,
        crate::modules::tenant::handlers::switch_tenant,
        crate::modules::tenant::handlers::test_tenant_webhook,
        crate::modules::tenant::handlers::update_member_role,
        crate::modules::tenant::handlers::update_tenant,
        crate::modules::tenant::handlers::update_tenant_branding,
        crate::modules::tenant::handlers::update_tenant_email_config,
        crate::modules::tenant::handlers::update_tenant_features,
        crate::modules::tenant::handlers::update_tenant_integration,
        crate::modules::tenant::handlers::update_tenant_password_policy,
        crate::modules::tenant::handlers::update_tenant_plan,
        crate::modules::tenant::handlers::update_tenant_security,
        crate::modules::tenant::handlers::update_tenant_settings,
        crate::modules::tenant::handlers::update_tenant_webhook,
        // ===== Core audit（操作/权限变更/访问审计，真实现）=====
        crate::modules::audit::handlers::list_operation_logs,
        crate::modules::audit::handlers::get_operation_log_stats,
        crate::modules::audit::handlers::get_operation_log,
        crate::modules::audit::handlers::list_permission_changes,
        crate::modules::audit::handlers::get_permission_change_stats,
        crate::modules::audit::handlers::get_permission_change,
        crate::modules::audit::handlers::export_permission_changes,
        crate::modules::audit::handlers::list_access_logs,
        crate::modules::audit::handlers::get_access_log_stats,
        crate::modules::audit::handlers::get_access_log,
        crate::modules::audit::handlers::export_access_logs,
        // ===== Core system settings（API Key / SMTP，真实现）=====
        crate::modules::settings::api_keys::list_api_keys,
        crate::modules::settings::api_keys::create_api_key,
        crate::modules::settings::api_keys::get_api_key,
        crate::modules::settings::api_keys::update_api_key,
        crate::modules::settings::api_keys::delete_api_key,
        crate::modules::settings::smtp::get_smtp_config,
        crate::modules::settings::smtp::update_smtp_config,
        crate::modules::settings::smtp::test_smtp_config,
        // ===== 已注解但此前漏登记的 handler（纯覆盖补齐，无行为变更）=====
        crate::routes::feature_flag::list_feature_flags,
        crate::routes::feature_flag::get_feature_flag,
        crate::routes::feature_flag::update_feature_flag,
        crate::routes::feature_flag::refresh_feature_flag,
        crate::routes::subscription::list_plans,
        crate::modules::flow::workflow::list_workflow_versions,
        crate::modules::flow::workflow::get_workflow_version,
        crate::modules::flow::workflow::create_workflow_version,
        crate::modules::flow::workflow::activate_workflow_version,
        crate::modules::flow::workflow::delete_workflow_version,
        crate::modules::flow::instance::error_instances,
        crate::modules::flow::instance::overdue_instances,
        crate::modules::flow::instance::retry_instance,
        crate::modules::flow::template::get_template,
        crate::modules::flow::template::update_template,
        crate::modules::doc::handlers::list_document_versions,
        crate::modules::doc::handlers::get_document_version,
        crate::modules::doc::handlers::restore_document_version,
        crate::modules::doc::handlers::update_collaborator,
        crate::modules::doc::handlers::create_comment,
        crate::modules::doc::handlers::update_comment,
        crate::modules::doc::handlers::create_share,
        crate::modules::doc::handlers::publish_version,
        crate::modules::doc::handlers::unpublish_version,
        crate::modules::doc::handlers::diff_versions,
        crate::modules::doc::handlers::acquire_lock,
        crate::modules::doc::governance_handlers::list_workspaces,
        crate::modules::doc::governance_handlers::create_workspace,
        crate::modules::doc::governance_handlers::get_workspace,
        crate::modules::doc::governance_handlers::update_workspace,
        crate::modules::doc::governance_handlers::restore_from_trash,
        crate::modules::doc::governance_handlers::list_template_versions,
        crate::modules::doc::governance_handlers::create_template_version,
        crate::modules::doc::governance_handlers::get_template_version,
        crate::modules::doc::governance_handlers::update_template_version,
        crate::modules::doc::governance_handlers::activate_template_version,
        crate::modules::doc::governance_handlers::rollback_template_version,
        crate::modules::doc::governance_handlers::fork_template_version,
        crate::modules::doc::governance_handlers::diff_template_version,
        crate::modules::doc::governance_handlers::compare_template_versions,
        crate::modules::doc::governance_handlers::create_approval,
        crate::modules::doc::governance_handlers::submit_template,
        crate::modules::doc::governance_handlers::get_approval,
        crate::modules::doc::governance_handlers::approve_approval,
        crate::modules::doc::governance_handlers::reject_approval,
        crate::modules::doc::governance_handlers::cancel_approval,
        crate::modules::doc::governance_handlers::create_assignment,
        crate::modules::doc::governance_handlers::get_template_usage,
        crate::modules::doc::governance_handlers::clone_template,
        crate::modules::doc::governance_handlers::duplicate_template,
        crate::modules::doc::governance_handlers::export_template,
        crate::modules::doc::governance_handlers::render_template,
        crate::modules::doc::governance_handlers::add_dependency,
        crate::modules::doc::governance_handlers::toggle_template_status,
        crate::modules::iam::company_scope::get_user_company_scopes,
        crate::modules::iam::company_scope::update_user_company_scopes,
        crate::modules::iam::permission::list_grantable_permissions,
        // ===== Flow module - task =====
        crate::modules::flow::task::list_tasks,
        crate::modules::flow::task::get_task,
        crate::modules::flow::task::claim_task,
        crate::modules::flow::task::unclaim_task,
        crate::modules::flow::task::approve_task,
        crate::modules::flow::task::reject_task,
        crate::modules::flow::task::complete_task,
        crate::modules::flow::task::delegate_task,
        crate::modules::flow::task::batch_approve,
        crate::modules::flow::task::batch_complete,
        crate::modules::flow::task::batch_delegate,
        crate::modules::flow::task::my_tasks,
        crate::modules::flow::task::my_pending_tasks,
        crate::modules::flow::task::my_completed_tasks,
        crate::modules::flow::task::candidate_tasks,
        crate::modules::flow::task::get_task_count,
        crate::modules::flow::task::get_task_stats,
        crate::modules::flow::task::high_priority_tasks,
        crate::modules::flow::task::overdue_tasks,
        crate::modules::flow::task::due_soon_tasks,
        // ===== Flow module - workflow =====
        crate::modules::flow::workflow::list_workflows,
        crate::modules::flow::workflow::get_workflow,
        crate::modules::flow::workflow::create_workflow,
        crate::modules::flow::workflow::update_workflow,
        crate::modules::flow::workflow::delete_workflow,
        crate::modules::flow::workflow::publish_workflow,
        crate::modules::flow::workflow::unpublish_workflow,
        crate::modules::flow::workflow::activate_workflow,
        crate::modules::flow::workflow::deactivate_workflow,
        crate::modules::flow::workflow::deploy_workflow,
        crate::modules::flow::workflow::rollback_workflow,
        // ===== Flow module - instance =====
        crate::modules::flow::instance::list_instances,
        crate::modules::flow::instance::get_instance,
        crate::modules::flow::instance::create_instance,
        crate::modules::flow::instance::start_instance,
        crate::modules::flow::instance::approve_instance,
        crate::modules::flow::instance::reject_instance,
        crate::modules::flow::instance::cancel_instance,
        crate::modules::flow::instance::resume_instance,
        crate::modules::flow::instance::suspend_instance,
        crate::modules::flow::instance::get_instance_details,
        // ===== Flow module - approval =====
        crate::modules::flow::approval::list_approval_tasks,
        crate::modules::flow::approval::get_approval_task,
        crate::modules::flow::approval::list_pending_approvals,
        crate::modules::flow::approval::approve_task,
        crate::modules::flow::approval::reject_task,
        crate::modules::flow::approval::claim_task,
        crate::modules::flow::approval::unclaim_task,
        crate::modules::flow::approval::delegate_task,
        crate::modules::flow::approval::reassign_task,
        crate::modules::flow::approval::list_approvals,
        crate::modules::flow::approval::get_approval,
        crate::modules::flow::approval::create_approval,
        crate::modules::flow::approval::process_approval,
        // ===== Flow module - template =====
        crate::modules::flow::template::list_templates,
        crate::modules::flow::template::create_template,
        crate::modules::flow::template::delete_template,
        crate::modules::flow::template::copy_template,
        crate::modules::flow::template::import_template,
        crate::modules::flow::template::export_template,
        // ===== Flow module - history =====
        crate::modules::flow::history::list_history,
        crate::modules::flow::history::get_history,
        crate::modules::flow::history::get_instance_history,
        crate::modules::flow::history::get_workflow_history,
        // ===== Flow module - record =====
        crate::modules::flow::record::list_records,
        crate::modules::flow::record::get_record,
        // ===== Flow module - setting/statistics =====
        crate::modules::flow::setting::list_settings,
        crate::modules::flow::setting::get_setting,
        crate::modules::flow::setting::get_setting_by_key,
        crate::modules::flow::setting::update_setting,
        crate::modules::flow::setting::reset_setting,
        crate::modules::flow::setting::batch_update_settings,
        crate::modules::flow::statistics::get_statistics,
        // ===== Doc module =====
        crate::modules::doc::handlers::list_documents,
        crate::modules::doc::handlers::list_shared_with_me,
        crate::modules::doc::handlers::list_my_checkouts,
        crate::modules::doc::handlers::get_document,
        crate::modules::doc::handlers::create_document,
        crate::modules::doc::handlers::update_document,
        crate::modules::doc::handlers::delete_document,
        crate::modules::doc::handlers::checkout_document,
        crate::modules::doc::handlers::release_checkout,
        crate::modules::doc::handlers::list_templates,
        crate::modules::doc::handlers::list_template_categories,
        crate::modules::doc::handlers::create_template,
        crate::modules::doc::handlers::delete_template,
        crate::modules::doc::handlers::list_folders,
        crate::modules::doc::handlers::get_folder,
        crate::modules::doc::handlers::create_folder,
        crate::modules::doc::handlers::update_folder,
        crate::modules::doc::handlers::delete_folder,
        crate::modules::doc::handlers::get_dashboard_handler,
        // ===== File module - download =====
        // ===== File module - manage =====
        // ===== File module - upload =====

        crate::modules::flow::category::list_categories,
        crate::modules::flow::category::get_category,
        crate::modules::flow::category::create_category,
        crate::modules::flow::category::update_category,
        crate::modules::flow::category::delete_category,
        crate::modules::flow::category::list_active_categories,
        crate::modules::flow::category::get_category_workflows,
        crate::modules::flow::category::get_category_tree,
        crate::modules::flow::category::sort_categories,
        crate::modules::flow::delegate::list_delegates,
        crate::modules::flow::delegate::get_delegate,
        crate::modules::flow::delegate::create_delegate,
        crate::modules::flow::delegate::update_delegate,
        crate::modules::flow::delegate::delete_delegate,
        crate::modules::flow::delegate::activate_delegate,
        crate::modules::flow::delegate::deactivate_delegate,
        crate::modules::flow::delegate::get_my_delegates,
        crate::modules::flow::delegate::get_my_attorneys,
        crate::modules::flow::delegate::get_active_delegate,
        crate::modules::flow::delegate::get_delegate_workflows,
        crate::modules::flow::delegate::check_delegation,
        crate::modules::flow::monitor::list_monitor_instances,
        crate::modules::flow::monitor::running_instances,
        crate::modules::flow::monitor::completed_instances,
        crate::modules::flow::monitor::rejected_instances,
        crate::modules::flow::monitor::suspended_instances,
        crate::modules::flow::monitor::get_monitor_statistics,
        crate::modules::flow::monitor::get_workflow_analysis,
        crate::modules::flow::monitor::get_node_statistics,
        crate::modules::flow::monitor::get_bottleneck_analysis,
        crate::modules::flow::monitor::get_efficiency_analysis,
        crate::modules::flow::monitor::get_trend_data,
        crate::modules::flow::monitor::get_user_stats,
        crate::modules::flow::monitor::get_department_stats,
        crate::modules::flow::monitor::list_logs,
        crate::modules::flow::monitor::get_log,
        crate::modules::flow::monitor::get_logs_by_instance,
        crate::modules::flow::monitor::get_logs_by_workflow,
        crate::modules::flow::monitor::get_logs_by_node,
        crate::modules::flow::monitor::get_logs_by_user,
        crate::modules::flow::monitor::get_realtime_stats,
        crate::modules::flow::monitor::get_dashboard_data,
        crate::modules::flow::monitor::get_performance_metrics,
        crate::modules::flow::monitor::get_sla_compliance,
        crate::modules::flow::monitor::skip_node,
        crate::modules::flow::monitor::force_complete,
        crate::modules::flow::monitor::force_terminate,
        crate::modules::flow::rule::get_rules_by_workflow,
        crate::modules::flow::rule::get_rules_by_node,
        crate::modules::flow::rule::get_rules_by_type,
        crate::modules::flow::rule::activate_rule,
        crate::modules::flow::rule::deactivate_rule,
        crate::modules::flow::variable::list_instance_variables,
        crate::modules::flow::variable::get_instance_variable,
        crate::modules::flow::variable::set_instance_variable,
        crate::modules::flow::variable::set_instance_variables_batch,
        crate::modules::flow::variable::delete_instance_variable,
        crate::modules::flow::variable::get_variables_by_scope,
        crate::modules::flow::variable::get_variable_history,
        crate::modules::flow::variable::list_task_variables,
        crate::modules::flow::variable::set_task_variable,
        crate::modules::flow::variable::set_global_variable,
        crate::modules::doc::handlers::get_template,
        crate::modules::doc::handlers::update_template,
        crate::modules::doc::handlers::doc_health,
        crate::modules::doc::handlers::list_collaborators,
        crate::modules::doc::handlers::add_collaborators,
        crate::modules::doc::handlers::remove_collaborator_stub,
        crate::modules::doc::handlers::list_comments_stub,
        crate::modules::doc::handlers::delete_comment_stub,
        crate::modules::doc::handlers::list_activities_stub,
        crate::modules::doc::handlers::list_shares_stub,
        crate::modules::doc::handlers::delete_share_stub,
        crate::modules::doc::handlers::get_lock_stub,
        crate::modules::doc::handlers::release_lock_stub,
        crate::modules::doc::handlers::list_workspaces_stub,
        crate::modules::doc::handlers::delete_workspace_stub,
        crate::modules::doc::handlers::get_workspace_tree_stub,
        crate::modules::doc::handlers::move_items_stub,
        crate::modules::doc::handlers::copy_items_stub,
        crate::modules::doc::handlers::sort_items_stub,
        crate::modules::doc::handlers::list_trash_stub,
        crate::modules::doc::handlers::delete_from_trash_stub,
        crate::modules::doc::handlers::empty_trash_stub,
        crate::modules::doc::handlers::search_workspace_stub,
        crate::modules::doc::handlers::get_workspace_stats_stub,
        crate::modules::doc::handlers::list_template_approvals_stub,
        crate::modules::doc::handlers::list_pending_approvals_stub,
        crate::modules::doc::handlers::list_my_pending_stub,
        crate::modules::doc::handlers::list_my_submitted_stub,
        crate::modules::doc::handlers::list_my_history_stub,
        crate::modules::doc::handlers::list_assignments_stub,
        crate::modules::doc::handlers::delete_assignment_stub,
        crate::modules::doc::handlers::get_usage_stats_stub,
        crate::modules::doc::handlers::get_top_templates_stub,
        crate::modules::doc::handlers::list_dependencies_stub,
        crate::modules::doc::handlers::remove_dependency_stub,
        crate::modules::doc::handlers::list_template_versions_stub,
        crate::modules::doc::handlers::delete_template_version_stub,
        crate::modules::doc::handlers::get_version_history_stub,
        crate::modules::doc::handlers::get_changelog_stub,
        crate::modules::openapi::_doc_business_tools_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_cleanup_post,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_restorable_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_restore_post,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_stats_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_filename_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_archives_filename_delete,
        crate::modules::openapi::_doc_business_tools_audit_logs_retention_cleanup_post,
        crate::modules::openapi::_doc_business_tools_audit_logs_retention_policy_get,
        crate::modules::openapi::_doc_business_tools_audit_logs_retention_policy_put,
        crate::modules::openapi::_doc_business_tools_audit_logs_retention_stats_get,
        crate::modules::openapi::_doc_business_tools_health_all_get,
        crate::modules::openapi::_doc_business_tools_permissions_post,
        crate::modules::openapi::_doc_business_tools_permissions_audit_logs_get,
        crate::modules::openapi::_doc_business_tools_permissions_audit_logs_count_get,
        crate::modules::openapi::_doc_business_tools_permissions_audit_logs_export_get,
        crate::modules::openapi::_doc_business_tools_permissions_audit_logs_id_get,
        crate::modules::openapi::_doc_business_tools_permissions_batch_post,
        crate::modules::openapi::_doc_business_tools_permissions_batch_put,
        crate::modules::openapi::_doc_business_tools_permissions_batch_delete,
        crate::modules::openapi::_doc_business_tools_permissions_bulk_post,
        crate::modules::openapi::_doc_business_tools_permissions_bulk_put,
        crate::modules::openapi::_doc_business_tools_permissions_bulk_delete,
        crate::modules::openapi::_doc_business_tools_permissions_check_post,
        crate::modules::openapi::_doc_business_tools_permissions_count_get,
        crate::modules::openapi::_doc_business_tools_permissions_export_get,
        crate::modules::openapi::_doc_business_tools_permissions_import_post,
        crate::modules::openapi::_doc_business_tools_permissions_tenant_tenant_id_get,
        crate::modules::openapi::_doc_business_tools_permissions_user_user_id_get,
        crate::modules::openapi::_doc_business_tools_permissions_tenant_id_user_id_get,
        crate::modules::openapi::_doc_business_tools_permissions_tenant_id_user_id_put,
        crate::modules::openapi::_doc_business_tools_permissions_tenant_id_user_id_delete,
        crate::modules::openapi::_doc_business_tools_tool_get,
        crate::modules::openapi::_doc_business_tools_tool_execute_post,
        crate::modules::openapi::_doc_login_log_logs_get,
        crate::modules::openapi::_doc_login_log_logs_post,
        crate::modules::openapi::_doc_login_log_logs_batch_delete_post,
        crate::modules::openapi::_doc_login_log_logs_id_get,
        crate::modules::openapi::_doc_login_log_logs_id_delete,
        crate::modules::openapi::_doc_system_cache_clear_post,
        crate::modules::openapi::_doc_system_cache_config_get,
        crate::modules::openapi::_doc_system_cache_config_put,
        crate::modules::openapi::_doc_system_cache_stats_get,
        crate::modules::openapi::_doc_system_config_get,
        crate::modules::openapi::_doc_system_config_put,
        crate::modules::openapi::_doc_system_log_config_get,
        crate::modules::openapi::_doc_system_log_config_put,
        crate::modules::openapi::_doc_system_mdm_dlq_get,
        crate::modules::openapi::_doc_system_mdm_dlq_events_event_id_get,
        crate::modules::openapi::_doc_system_mdm_dlq_events_event_id_replay_post,
        crate::modules::openapi::_doc_system_params_get,
        crate::modules::openapi::_doc_system_params_put,
        crate::modules::openapi::_doc_system_v1_cache_clear_post,
        crate::modules::openapi::_doc_system_v1_cache_config_get,
        crate::modules::openapi::_doc_system_v1_cache_config_put,
        crate::modules::openapi::_doc_system_v1_cache_stats_get,
        crate::modules::openapi::_doc_system_v1_config_get,
        crate::modules::openapi::_doc_system_v1_config_put,
        crate::modules::openapi::_doc_system_v1_log_config_get,
        crate::modules::openapi::_doc_system_v1_log_config_put,
        crate::modules::openapi::_doc_system_v1_params_get,
        crate::modules::openapi::_doc_system_v1_params_put,
        crate::modules::openapi::_doc_versions_get,
        crate::modules::openapi::_doc_versions_post,
        crate::modules::openapi::_doc_versions_statistics_get,
        crate::modules::openapi::_doc_versions_version_get,
        crate::modules::openapi::_doc_versions_version_put,
        crate::modules::openapi::_doc_versions_version_delete,
        crate::modules::openapi::_doc_core_file_images_thumbnail_post,
        crate::modules::openapi::_doc_core_file_images_id_thumbnails_get,
        crate::modules::openapi::_doc_core_file_images_id_thumbnails_tid_delete,
        crate::modules::openapi::_doc_core_file_images_id_convert_post,
        crate::modules::openapi::_doc_core_file_images_id_compress_post,
        crate::modules::openapi::_doc_core_file_images_id_crop_post,
        crate::modules::openapi::_doc_core_file_images_id_resize_post,
        crate::modules::openapi::_doc_core_file_images_batch_process_post,
        crate::modules::openapi::_doc_core_file_images_formats_get,
        crate::modules::openapi::_doc_core_file_images_id_metadata_get,
        crate::modules::openapi::_doc_core_file_files_id_permissions_revoke_pt_pid_perm_delete,
        crate::modules::openapi::_doc_core_file_health_get,
        crate::modules::openapi::_doc_core_file_scan_id_post,
        crate::modules::openapi::_doc_core_file_scan_id_get,
        crate::modules::openapi::_doc_core_file_scan_id_history_get,
        crate::modules::openapi::_doc_core_file_scan_batch_post,
        crate::modules::openapi::_doc_core_file_scan_rules_get,
        crate::modules::openapi::_doc_core_file_scan_rules_post,
        crate::modules::openapi::_doc_core_file_scan_rules_id_put,
        crate::modules::openapi::_doc_core_file_scan_rules_id_delete,
        crate::modules::openapi::_doc_core_file_scan_quarantine_get,
        crate::modules::openapi::_doc_core_file_scan_quarantine_id_release_post,
        crate::modules::openapi::_doc_core_file_scan_quarantine_id_delete,
        crate::modules::openapi::_doc_core_file_scan_stats_get,
        crate::modules::openapi::_doc_core_file_storage_buckets_get,
        crate::modules::openapi::_doc_core_file_storage_buckets_post,
        crate::modules::openapi::_doc_core_file_storage_buckets_id_get,
        crate::modules::openapi::_doc_core_file_storage_buckets_id_put,
        crate::modules::openapi::_doc_core_file_storage_buckets_id_delete,
        crate::modules::openapi::_doc_core_file_storage_buckets_id_files_get,
        crate::modules::openapi::_doc_core_file_storage_categories_get,
        crate::modules::openapi::_doc_core_file_storage_categories_post,
        crate::modules::openapi::_doc_core_file_storage_categories_id_put,
        crate::modules::openapi::_doc_core_file_storage_categories_id_delete,
        crate::modules::openapi::_doc_core_file_storage_usage_get,
        crate::modules::openapi::_doc_core_file_storage_cleanup_post,
        crate::modules::openapi::_doc_core_file_storage_retention_policies_get,
        crate::modules::openapi::_doc_core_file_storage_retention_policies_post,
        crate::modules::openapi::_doc_core_file_attachments_get,
        crate::modules::openapi::_doc_core_file_attachments_id_get,
        crate::modules::openapi::_doc_core_file_attachments_id_delete,
        crate::modules::openapi::_doc_core_file_attachments_id_download_get,
        crate::modules::openapi::_doc_bf_api_core_doc_templates_categories_id_get,
        _doc_core_iam_auth_verify_delete,
        _doc_core_flow_form_definitions_id_delete,
        _doc_core_flow_form_instances_id_delete,
        _doc_core_flow_tasks_id_attachments_sub_delete,
        _doc_core_iam_auth_verify_get,
        _doc_core_business_tools_tool_health_get,
        _doc_core_flow_form_definitions_get,
        _doc_core_flow_form_definitions_categories_get,
        _doc_core_flow_form_definitions_workflow_id_get,
        _doc_core_flow_form_definitions_id_get,
        _doc_core_flow_form_definitions_id_export_get,
        _doc_core_flow_form_definitions_id_versions_get,
        _doc_core_flow_form_definitions_id_versions_sub_get,
        _doc_core_flow_form_instances_get,
        _doc_core_flow_form_instances_form_definition_id_get,
        _doc_core_flow_form_instances_my_get,
        _doc_core_flow_form_instances_my_drafts_get,
        _doc_core_flow_form_instances_workflow_instance_id_get,
        _doc_core_flow_form_instances_id_get,
        _doc_core_flow_form_instances_id_data_get,
        _doc_core_flow_form_instances_id_export_get,
        _doc_core_flow_form_instances_id_history_get,
        _doc_core_flow_instances_id_diagram_get,
        _doc_core_flow_instances_id_history_get,
        _doc_core_flow_instances_id_logs_get,
        _doc_core_flow_instances_id_tasks_get,
        _doc_core_flow_instances_id_variables_get,
        _doc_core_flow_monitor_instances_id_diagram_get,
        _doc_core_flow_monitor_instances_id_history_get,
        _doc_core_flow_monitor_instances_id_tasks_get,
        _doc_core_flow_monitor_instances_id_variables_get,
        _doc_core_flow_performance_get,
        _doc_core_flow_tasks_id_attachments_get,
        _doc_core_flow_tasks_id_comments_get,
        _doc_core_flow_tasks_id_form_get,
        _doc_core_flow_tasks_id_history_get,
        _doc_core_flow_tasks_id_timeline_get,
        _doc_core_flow_tasks_id_variables_get,
        _doc_core_iam_users_user_id_login_history_tail_get,
        _doc_core_iam_v1_rate_limit_config_get,
        _doc_core_iam_v1_rate_limit_config_anti_replay_get,
        _doc_core_flow_workflows_id_compare_sub_extra_get,
        _doc_core_flow_workflows_id_export_get,
        _doc_core_iam_auth_verify_patch,
        _doc_core_iam_auth_verify_post,
        _doc_core_flow_form_definitions_post,
        _doc_core_flow_form_definitions_import_post,
        _doc_core_flow_form_definitions_id_activate_post,
        _doc_core_flow_form_definitions_id_copy_post,
        _doc_core_flow_form_definitions_id_deactivate_post,
        _doc_core_flow_form_definitions_id_preview_post,
        _doc_core_flow_form_definitions_id_publish_post,
        _doc_core_flow_form_definitions_id_validate_post,
        _doc_core_flow_form_definitions_id_versions_sub_rollback_post,
        _doc_core_flow_form_instances_post,
        _doc_core_flow_form_instances_id_draft_post,
        _doc_core_flow_form_instances_id_submit_post,
        _doc_core_flow_instances_id_activate_post,
        _doc_core_flow_instances_id_terminate_post,
        _doc_core_flow_instances_id_variables_post,
        _doc_core_flow_performance_reset_post,
        _doc_core_flow_rules_id_test_post,
        _doc_core_flow_tasks_id_add_sign_post,
        _doc_core_flow_tasks_id_attachments_post,
        _doc_core_flow_tasks_id_comments_post,
        _doc_core_flow_tasks_id_counter_sign_post,
        _doc_core_flow_tasks_id_form_post,
        _doc_core_flow_tasks_id_jump_post,
        _doc_core_flow_tasks_id_reassign_post,
        _doc_core_flow_tasks_id_return_post,
        _doc_core_flow_tasks_id_transfer_post,
        _doc_core_flow_tasks_id_urge_post,
        _doc_core_flow_tasks_id_variables_post,
        _doc_core_flow_tasks_id_withdraw_post,
        _doc_core_flow_workflows_id_copy_post,
        _doc_core_iam_auth_verify_put,
        _doc_core_flow_form_definitions_id_put,
        _doc_core_flow_form_instances_id_put,
        _doc_core_flow_form_instances_id_data_put,
        _doc_core_iam_v1_rate_limit_config_put,
        _doc_core_iam_v1_rate_limit_config_anti_replay_put,
        crate::modules::migration::handlers::apply_migration,
        crate::modules::migration::handlers::list_services,
        crate::modules::migration::handlers::rollback_migration,
        crate::modules::openapi::_doc_api_core_automation_dashboard_stats_get,
        crate::modules::openapi::_doc_api_core_automation_designer_resources_get,
        crate::modules::openapi::_doc_api_core_file_files_stats_get,
        crate::modules::openapi::_doc_api_core_flow_approval_tasks_id_approve_post,
        crate::modules::openapi::_doc_api_core_flow_approval_tasks_id_reject_post,
        crate::modules::openapi::_doc_api_core_flow_monitor_analysis_departments_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_analysis_trend_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_analysis_users_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_instances_id_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_instances_id_force_complete_post,
        crate::modules::openapi::_doc_api_core_flow_monitor_instances_id_force_terminate_post,
        crate::modules::openapi::_doc_api_core_flow_monitor_sla_compliance_get,
        crate::modules::openapi::_doc_api_core_flow_tasks_my_cc_get,
        crate::modules::openapi::_doc_api_core_flow_tasks_my_count_get,
        crate::modules::openapi::_doc_api_core_flow_tasks_my_created_get,
        crate::modules::openapi::_doc_api_core_flow_tasks_my_involved_get,
        crate::modules::openapi::_doc_api_core_iam_v1_audit_logs_export_get,
        crate::modules::openapi::_doc_api_core_tenant_tenants_get,
        crate::modules::openapi::_doc_api_core_tenant_tenants_post,
        crate::modules::openapi::_doc_api_core_tenant_tenants_id_get,
        crate::modules::openapi::_doc_api_core_tenant_tenants_id_put,
        crate::modules::openapi::_doc_api_core_tenant_tenants_id_activate_post,
        crate::modules::openapi::_doc_api_core_tenant_tenants_id_suspend_post,
        crate::modules::openapi::_doc_api_core_tenant_id_billing_invoices_get,
        crate::modules::openapi::_doc_api_core_tenant_id_metrics_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_analysis_bottleneck_get,
        crate::modules::openapi::_doc_api_core_flow_monitor_analysis_nodes_get,
        crate::modules::openapi::_doc_api_core_iam_auth_forgot_password_post,
        crate::modules::openapi::_doc_api_core_iam_auth_logout_post,
        crate::modules::openapi::_doc_api_core_iam_auth_refresh_post,
        crate::modules::openapi::_doc_api_core_iam_auth_reset_password_post,
        crate::modules::openapi::_doc_api_core_iam_v1_audit_logs_get,
        crate::modules::openapi::_doc_api_core_iam_v1_audit_logs_stats_get,
        crate::modules::openapi::_doc_api_core_iam_v1_audit_sources_get,
    ),
    tags(
        (name = "IAM", description = "身份与访问管理 - 用户、角色、权限管理"),
        (name = "IAM-Auth", description = "认证接口 - 登录、注册、Token刷新"),
        (name = "IAM-Role", description = "角色管理 - 角色CRUD"),
        (name = "IAM-Permission", description = "权限管理 - 权限验证、权限查询"),
        (name = "Flow", description = "工作流 - 流程定义、实例、任务管理"),
        (name = "Flow-Task", description = "任务管理 - 任务查询、认领、审批"),
        (name = "Flow-Workflow", description = "流程管理 - 流程定义CRUD"),
        (name = "Flow-Instance", description = "实例管理 - 流程实例CRUD"),
        (name = "Flow-Approval", description = "审批管理 - 审批任务处理"),
        (name = "Flow-Template", description = "模板管理 - 流程模板CRUD"),
        (name = "Flow-History", description = "历史记录 - 流程历史查询"),
        (name = "Flow-Monitor", description = "流程监控 - 运行监控、统计分析"),
        (name = "Doc", description = "文档管理 - 文档、模板、文件夹CRUD"),
        (name = "File", description = "文件管理 - 文件上传、下载、共享"),
        (name = "Doc-Compat", description = "Doc 前端兼容 OpenAPI 注解"),
        (name = "IM-Compat", description = "IM 前端兼容 OpenAPI 注解"),
        (name = "Notification-Compat", description = "Notification 前端兼容 OpenAPI 注解"),
        (name = "Mail-Compat", description = "Mail 前端兼容 OpenAPI 注解"),
    ),
    info(
        title = "TOPEMS unified-core API",
        version = "1.0.0",
        description = "TOPEMS 统一核心服务 API - 包含 IAM、Flow、Doc、File 模块"
    )
)]
pub struct IamApiDoc;

/// 文档用：GET /api/core/doc/templates/categories/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/doc/templates/categories/{id}",
    tag = "Core-Doc",
    responses((status = 200, description = "get /api/core/doc/templates/categories/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_core_doc_templates_categories_id_get() {}

/// 文档用：POST /api/core/file/images/thumbnail
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/thumbnail",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/thumbnail"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_thumbnail_post() {}

/// 文档用：GET /api/core/file/images/{id}/thumbnails
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/thumbnails",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/images/{id}/thumbnails"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_thumbnails_get() {}

/// 文档用：DELETE /api/core/file/images/{id}/thumbnails/{tid}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/thumbnails/{tid}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/images/{id}/thumbnails/{tid}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_thumbnails_tid_delete() {}

/// 文档用：POST /api/core/file/images/{id}/convert
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/convert",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/{id}/convert"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_convert_post() {}

/// 文档用：POST /api/core/file/images/{id}/compress
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/compress",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/{id}/compress"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_compress_post() {}

/// 文档用：POST /api/core/file/images/{id}/crop
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/crop",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/{id}/crop"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_crop_post() {}

/// 文档用：POST /api/core/file/images/{id}/resize
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/resize",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/{id}/resize"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_resize_post() {}

/// 文档用：POST /api/core/file/images/batch-process
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/batch-process",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/images/batch-process"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_batch_process_post() {}

/// 文档用：GET /api/core/file/images/formats
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/formats",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/images/formats"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_formats_get() {}

/// 文档用：GET /api/core/file/images/{id}/metadata
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/images/{id}/metadata",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/images/{id}/metadata"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_images_id_metadata_get() {}

/// 文档用：DELETE /api/core/file/files/{id}/permissions/revoke/{pt}/{pid}/{perm}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/files/{id}/permissions/revoke/{pt}/{pid}/{perm}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/files/{id}/permissions/revoke/{pt}/{pid}/{perm}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_files_id_permissions_revoke_pt_pid_perm_delete() {}

/// 文档用：GET /api/core/file/health
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/health",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/health"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_health_get() {}

/// 文档用：POST /api/core/file/scan/{id}
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/{id}",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/scan/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_id_post() {}

/// 文档用：GET /api/core/file/scan/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/{id}",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/scan/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_id_get() {}

/// 文档用：GET /api/core/file/scan/{id}/history
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/{id}/history",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/scan/{id}/history"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_id_history_get() {}

/// 文档用：POST /api/core/file/scan/batch
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/batch",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/scan/batch"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_batch_post() {}

/// 文档用：GET /api/core/file/scan/rules
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/rules",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/scan/rules"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_rules_get() {}

/// 文档用：POST /api/core/file/scan/rules
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/rules",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/scan/rules"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_rules_post() {}

/// 文档用：PUT /api/core/file/scan/rules/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/rules/{id}",
    tag = "Core-File",
    responses((status = 200, description = "put /api/core/file/scan/rules/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_rules_id_put() {}

/// 文档用：DELETE /api/core/file/scan/rules/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/rules/{id}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/scan/rules/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_rules_id_delete() {}

/// 文档用：GET /api/core/file/scan/quarantine
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/quarantine",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/scan/quarantine"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_quarantine_get() {}

/// 文档用：POST /api/core/file/scan/quarantine/{id}/release
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/quarantine/{id}/release",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/scan/quarantine/{id}/release"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_quarantine_id_release_post() {}

/// 文档用：DELETE /api/core/file/scan/quarantine/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/quarantine/{id}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/scan/quarantine/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_quarantine_id_delete() {}

/// 文档用：GET /api/core/file/scan/stats
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/scan/stats",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/scan/stats"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_scan_stats_get() {}

/// 文档用：GET /api/core/file/storage/buckets
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/buckets"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_get() {}

/// 文档用：POST /api/core/file/storage/buckets
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/storage/buckets"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_post() {}

/// 文档用：GET /api/core/file/storage/buckets/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets/{id}",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/buckets/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_id_get() {}

/// 文档用：PUT /api/core/file/storage/buckets/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets/{id}",
    tag = "Core-File",
    responses((status = 200, description = "put /api/core/file/storage/buckets/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_id_put() {}

/// 文档用：DELETE /api/core/file/storage/buckets/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets/{id}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/storage/buckets/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_id_delete() {}

/// 文档用：GET /api/core/file/storage/buckets/{id}/files
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/buckets/{id}/files",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/buckets/{id}/files"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_buckets_id_files_get() {}

/// 文档用：GET /api/core/file/storage/categories
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/categories",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/categories"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_categories_get() {}

/// 文档用：POST /api/core/file/storage/categories
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/categories",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/storage/categories"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_categories_post() {}

/// 文档用：PUT /api/core/file/storage/categories/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/categories/{id}",
    tag = "Core-File",
    responses((status = 200, description = "put /api/core/file/storage/categories/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_categories_id_put() {}

/// 文档用：DELETE /api/core/file/storage/categories/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/categories/{id}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/storage/categories/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_categories_id_delete() {}

/// 文档用：GET /api/core/file/storage/usage
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/usage",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/usage"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_usage_get() {}

/// 文档用：POST /api/core/file/storage/cleanup
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/cleanup",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/storage/cleanup"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_cleanup_post() {}

/// 文档用：GET /api/core/file/storage/retention-policies
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/retention-policies",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/storage/retention-policies"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_retention_policies_get() {}

/// 文档用：POST /api/core/file/storage/retention-policies
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/file/storage/retention-policies",
    tag = "Core-File",
    responses((status = 200, description = "post /api/core/file/storage/retention-policies"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_storage_retention_policies_post() {}

/// 文档用：GET /api/core/file/attachments
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/attachments",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/attachments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_attachments_get() {}

/// 文档用：GET /api/core/file/attachments/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/attachments/{id}",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/attachments/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_attachments_id_get() {}

/// 文档用：DELETE /api/core/file/attachments/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/file/attachments/{id}",
    tag = "Core-File",
    responses((status = 200, description = "delete /api/core/file/attachments/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_attachments_id_delete() {}

/// 文档用：GET /api/core/file/attachments/{id}/download
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/file/attachments/{id}/download",
    tag = "Core-File",
    responses((status = 200, description = "get /api/core/file/attachments/{id}/download"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_file_attachments_id_download_get() {}

/// 文档用：/api/core/business-tools（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_get() {}
/// 文档用：/api/core/business-tools/audit-logs/archives（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/archives",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_get() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/cleanup（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/audit-logs/archives/cleanup",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_cleanup_post() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/restorable（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/archives/restorable",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_restorable_get() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/restore（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/audit-logs/archives/restore",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_restore_post() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/stats（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/archives/stats",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_stats_get() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/{filename}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/archives/{filename}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_filename_get() {}
/// 文档用：/api/core/business-tools/audit-logs/archives/{filename}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/business-tools/audit-logs/archives/{filename}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_archives_filename_delete() {}
/// 文档用：/api/core/business-tools/audit-logs/retention/cleanup（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/audit-logs/retention/cleanup",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_retention_cleanup_post() {}
/// 文档用：/api/core/business-tools/audit-logs/retention/policy（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/retention/policy",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_retention_policy_get() {}
/// 文档用：/api/core/business-tools/audit-logs/retention/policy（PUT）
#[utoipa::path(
    put,
    path = "/api/core/business-tools/audit-logs/retention/policy",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_retention_policy_put() {}
/// 文档用：/api/core/business-tools/audit-logs/retention/stats（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/audit-logs/retention/stats",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_audit_logs_retention_stats_get() {}
/// 文档用：/api/core/business-tools/health/all（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/health/all",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_health_all_get() {}
/// 文档用：/api/core/business-tools/permissions（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/permissions",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_post() {}
/// 文档用：/api/core/business-tools/permissions/audit-logs（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/audit-logs",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_audit_logs_get() {}
/// 文档用：/api/core/business-tools/permissions/audit-logs/count（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/audit-logs/count",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_audit_logs_count_get() {}
/// 文档用：/api/core/business-tools/permissions/audit-logs/export（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/audit-logs/export",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_audit_logs_export_get() {}
/// 文档用：/api/core/business-tools/permissions/audit-logs/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/audit-logs/{id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_audit_logs_id_get() {}
/// 文档用：/api/core/business-tools/permissions/batch（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/permissions/batch",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_batch_post() {}
/// 文档用：/api/core/business-tools/permissions/batch（PUT）
#[utoipa::path(
    put,
    path = "/api/core/business-tools/permissions/batch",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_batch_put() {}
/// 文档用：/api/core/business-tools/permissions/batch（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/business-tools/permissions/batch",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_batch_delete() {}
/// 文档用：/api/core/business-tools/permissions/bulk（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/permissions/bulk",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_bulk_post() {}
/// 文档用：/api/core/business-tools/permissions/bulk（PUT）
#[utoipa::path(
    put,
    path = "/api/core/business-tools/permissions/bulk",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_bulk_put() {}
/// 文档用：/api/core/business-tools/permissions/bulk（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/business-tools/permissions/bulk",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_bulk_delete() {}
/// 文档用：/api/core/business-tools/permissions/check（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/permissions/check",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_check_post() {}
/// 文档用：/api/core/business-tools/permissions/count（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/count",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_count_get() {}
/// 文档用：/api/core/business-tools/permissions/export（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/export",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_export_get() {}
/// 文档用：/api/core/business-tools/permissions/import（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/permissions/import",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_import_post() {}
/// 文档用：/api/core/business-tools/permissions/tenant/{tenant_id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/tenant/{tenant_id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_tenant_tenant_id_get() {}
/// 文档用：/api/core/business-tools/permissions/user/{user_id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/user/{user_id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_user_user_id_get() {}
/// 文档用：/api/core/business-tools/permissions/{tenant_id}/{user_id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/permissions/{tenant_id}/{user_id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_tenant_id_user_id_get() {}
/// 文档用：/api/core/business-tools/permissions/{tenant_id}/{user_id}（PUT）
#[utoipa::path(
    put,
    path = "/api/core/business-tools/permissions/{tenant_id}/{user_id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_tenant_id_user_id_put() {}
/// 文档用：/api/core/business-tools/permissions/{tenant_id}/{user_id}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/business-tools/permissions/{tenant_id}/{user_id}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_permissions_tenant_id_user_id_delete() {}
/// 文档用：/api/core/business-tools/{tool}（GET）
#[utoipa::path(
    get,
    path = "/api/core/business-tools/{tool}",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_tool_get() {}
/// 文档用：/api/core/business-tools/{tool}/execute（POST）
#[utoipa::path(
    post,
    path = "/api/core/business-tools/{tool}/execute",
    tag = "Core-BusinessTools",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_business_tools_tool_execute_post() {}
/// 文档用：/api/core/login-log/logs（GET）
#[utoipa::path(
    get,
    path = "/api/core/login-log/logs",
    tag = "Core-LoginLog",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_login_log_logs_get() {}
/// 文档用：/api/core/login-log/logs（POST）
#[utoipa::path(
    post,
    path = "/api/core/login-log/logs",
    tag = "Core-LoginLog",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_login_log_logs_post() {}
/// 文档用：/api/core/login-log/logs/batch-delete（POST）
#[utoipa::path(
    post,
    path = "/api/core/login-log/logs/batch-delete",
    tag = "Core-LoginLog",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_login_log_logs_batch_delete_post() {}
/// 文档用：/api/core/login-log/logs/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/login-log/logs/{id}",
    tag = "Core-LoginLog",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_login_log_logs_id_get() {}
/// 文档用：/api/core/login-log/logs/{id}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/login-log/logs/{id}",
    tag = "Core-LoginLog",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_login_log_logs_id_delete() {}
/// 文档用：/api/core/system/cache/clear（POST）
#[utoipa::path(
    post,
    path = "/api/core/system/cache/clear",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_cache_clear_post() {}
/// 文档用：/api/core/system/cache/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/cache/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_cache_config_get() {}
/// 文档用：/api/core/system/cache/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/cache/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_cache_config_put() {}
/// 文档用：/api/core/system/cache/stats（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/cache/stats",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_cache_stats_get() {}
/// 文档用：/api/core/system/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_config_get() {}
/// 文档用：/api/core/system/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_config_put() {}
/// 文档用：/api/core/system/log/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/log/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_log_config_get() {}
/// 文档用：/api/core/system/log/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/log/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_log_config_put() {}
/// 文档用：/api/core/system/mdm-dlq（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/mdm-dlq",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_mdm_dlq_get() {}
/// 文档用：/api/core/system/mdm-dlq/events/{event_id}（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/mdm-dlq/events/{event_id}",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_mdm_dlq_events_event_id_get() {}
/// 文档用：/api/core/system/mdm-dlq/events/{event_id}/replay（POST）
#[utoipa::path(
    post,
    path = "/api/core/system/mdm-dlq/events/{event_id}/replay",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_mdm_dlq_events_event_id_replay_post() {}
/// 文档用：/api/core/system/params（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/params",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_params_get() {}
/// 文档用：/api/core/system/params（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/params",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_params_put() {}
/// 文档用：/api/core/system/v1/cache/clear（POST）
#[utoipa::path(
    post,
    path = "/api/core/system/v1/cache/clear",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_cache_clear_post() {}
/// 文档用：/api/core/system/v1/cache/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/v1/cache/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_cache_config_get() {}
/// 文档用：/api/core/system/v1/cache/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/v1/cache/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_cache_config_put() {}
/// 文档用：/api/core/system/v1/cache/stats（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/v1/cache/stats",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_cache_stats_get() {}
/// 文档用：/api/core/system/v1/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/v1/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_config_get() {}
/// 文档用：/api/core/system/v1/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/v1/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_config_put() {}
/// 文档用：/api/core/system/v1/log/config（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/v1/log/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_log_config_get() {}
/// 文档用：/api/core/system/v1/log/config（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/v1/log/config",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_log_config_put() {}
/// 文档用：/api/core/system/v1/params（GET）
#[utoipa::path(
    get,
    path = "/api/core/system/v1/params",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_params_get() {}
/// 文档用：/api/core/system/v1/params（PUT）
#[utoipa::path(
    put,
    path = "/api/core/system/v1/params",
    tag = "Core-System",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_system_v1_params_put() {}
/// 文档用：/api/core/versions（GET）
#[utoipa::path(
    get,
    path = "/api/core/versions",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_get() {}
/// 文档用：/api/core/versions（POST）
#[utoipa::path(
    post,
    path = "/api/core/versions",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_post() {}
/// 文档用：/api/core/versions/statistics（GET）
#[utoipa::path(
    get,
    path = "/api/core/versions/statistics",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_statistics_get() {}
/// 文档用：/api/core/versions/{version}（GET）
#[utoipa::path(
    get,
    path = "/api/core/versions/{version}",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_version_get() {}
/// 文档用：/api/core/versions/{version}（PUT）
#[utoipa::path(
    put,
    path = "/api/core/versions/{version}",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_version_put() {}
/// 文档用：/api/core/versions/{version}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/core/versions/{version}",
    tag = "Core-Versions",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_versions_version_delete() {}

/// 文档用：DELETE /api/core/iam/auth/verify
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/auth/verify",
    tag = "Core-LoginLog",
    responses((status = 200, description = "delete /api/core/iam/auth/verify"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_auth_verify_delete() {}

/// 文档用：DELETE /api/core/flow/form-definitions/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "delete /api/core/flow/form-definitions/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_delete() {}

/// 文档用：DELETE /api/core/flow/form-instances/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "delete /api/core/flow/form-instances/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_delete() {}

/// 文档用：DELETE /api/core/flow/tasks/{id}/attachments/{sub}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/attachments/{sub}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "delete /api/core/flow/tasks/{id}/attachments/{sub}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_attachments_sub_delete() {}

/// 文档用：GET /api/core/iam/auth/verify
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/auth/verify",
    tag = "Core-LoginLog",
    responses((status = 200, description = "get /api/core/iam/auth/verify"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_auth_verify_get() {}

/// 文档用：GET /api/core/business-tools/{tool}/health
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/business-tools/{tool}/health",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/business-tools/{tool}/health"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_business_tools_tool_health_get() {}

/// 文档用：GET /api/core/flow/form-definitions
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_get() {}

/// 文档用：GET /api/core/flow/form-definitions/categories
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/categories",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/categories"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_categories_get() {}

/// 文档用：GET /api/core/flow/form-definitions/workflow/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/workflow/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/workflow/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_workflow_id_get() {}

/// 文档用：GET /api/core/flow/form-definitions/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_get() {}

/// 文档用：GET /api/core/flow/form-definitions/{id}/export
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/export",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/{id}/export"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_export_get() {}

/// 文档用：GET /api/core/flow/form-definitions/{id}/versions
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/versions",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/{id}/versions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_versions_get() {}

/// 文档用：GET /api/core/flow/form-definitions/{id}/versions/{sub}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/versions/{sub}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-definitions/{id}/versions/{sub}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_versions_sub_get() {}

/// 文档用：GET /api/core/flow/form-instances
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_get() {}

/// 文档用：GET /api/core/flow/form-instances/form-definition/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/form-definition/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/form-definition/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_form_definition_id_get() {}

/// 文档用：GET /api/core/flow/form-instances/my
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/my",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/my"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_my_get() {}

/// 文档用：GET /api/core/flow/form-instances/my/drafts
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/my/drafts",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/my/drafts"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_my_drafts_get() {}

/// 文档用：GET /api/core/flow/form-instances/workflow-instance/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/workflow-instance/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/workflow-instance/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_workflow_instance_id_get() {}

/// 文档用：GET /api/core/flow/form-instances/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_get() {}

/// 文档用：GET /api/core/flow/form-instances/{id}/data
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/data",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/{id}/data"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_data_get() {}

/// 文档用：GET /api/core/flow/form-instances/{id}/export
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/export",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/{id}/export"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_export_get() {}

/// 文档用：GET /api/core/flow/form-instances/{id}/history
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/history",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/form-instances/{id}/history"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_history_get() {}

/// 文档用：GET /api/core/flow/instances/{id}/diagram
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/diagram",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/instances/{id}/diagram"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_diagram_get() {}

/// 文档用：GET /api/core/flow/instances/{id}/history
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/history",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/instances/{id}/history"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_history_get() {}

/// 文档用：GET /api/core/flow/instances/{id}/logs
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/logs",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/instances/{id}/logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_logs_get() {}

/// 文档用：GET /api/core/flow/instances/{id}/tasks
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/tasks",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/instances/{id}/tasks"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_tasks_get() {}

/// 文档用：GET /api/core/flow/instances/{id}/variables
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/variables",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/instances/{id}/variables"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_variables_get() {}

/// 文档用：GET /api/core/flow/monitor/instances/{id}/diagram
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/monitor/instances/{id}/diagram",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/{id}/diagram"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_monitor_instances_id_diagram_get() {}

/// 文档用：GET /api/core/flow/monitor/instances/{id}/history
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/monitor/instances/{id}/history",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/{id}/history"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_monitor_instances_id_history_get() {}

/// 文档用：GET /api/core/flow/monitor/instances/{id}/tasks
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/monitor/instances/{id}/tasks",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/{id}/tasks"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_monitor_instances_id_tasks_get() {}

/// 文档用：GET /api/core/flow/monitor/instances/{id}/variables
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/monitor/instances/{id}/variables",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/{id}/variables"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_monitor_instances_id_variables_get() {}

/// 文档用：GET /api/core/flow/performance
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/performance",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/performance"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_performance_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/attachments
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/attachments",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/attachments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_attachments_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/comments
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/comments",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/comments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_comments_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/form
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/form",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/form"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_form_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/history
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/history",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/history"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_history_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/timeline
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/timeline",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/timeline"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_timeline_get() {}

/// 文档用：GET /api/core/flow/tasks/{id}/variables
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/variables",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/tasks/{id}/variables"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_variables_get() {}

/// 文档用：GET /api/core/iam/users/{user_id}/login-history/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/users/{user_id}/login-history/{tail}",
    tag = "Core-LoginLog",
    responses((status = 200, description = "get /api/core/iam/users/{user_id}/login-history/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_users_user_id_login_history_tail_get() {}

/// 文档用：GET /api/core/iam/v1/rate-limit/config
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/v1/rate-limit/config",
    tag = "Core-LoginLog",
    responses((status = 200, description = "get /api/core/iam/v1/rate-limit/config"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_v1_rate_limit_config_get() {}

/// 文档用：GET /api/core/iam/v1/rate-limit/config/anti-replay
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/v1/rate-limit/config/anti-replay",
    tag = "Core-LoginLog",
    responses((status = 200, description = "get /api/core/iam/v1/rate-limit/config/anti-replay"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_v1_rate_limit_config_anti_replay_get() {}

/// 文档用：GET /api/core/flow/workflows/{id}/compare/{sub}/{extra}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/workflows/{id}/compare/{sub}/{extra}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/workflows/{id}/compare/{sub}/{extra}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_workflows_id_compare_sub_extra_get() {}

/// 文档用：GET /api/core/flow/workflows/{id}/export
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/workflows/{id}/export",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/flow/workflows/{id}/export"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_workflows_id_export_get() {}

/// 文档用：PATCH /api/core/iam/auth/verify
#[utoipa::path(
    patch,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/auth/verify",
    tag = "Core-LoginLog",
    responses((status = 200, description = "patch /api/core/iam/auth/verify"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_auth_verify_patch() {}

/// 文档用：POST /api/core/iam/auth/verify
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/auth/verify",
    tag = "Core-LoginLog",
    responses((status = 200, description = "post /api/core/iam/auth/verify"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_auth_verify_post() {}

/// 文档用：POST /api/core/flow/form-definitions
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_post() {}

/// 文档用：POST /api/core/flow/form-definitions/import
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/import",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/import"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_import_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/activate
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/activate",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/activate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_activate_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/copy
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/copy",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/copy"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_copy_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/deactivate
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/deactivate",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/deactivate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_deactivate_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/preview
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/preview",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/preview"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_preview_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/publish
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/publish",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/publish"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_publish_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/validate
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/validate",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/validate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_validate_post() {}

/// 文档用：POST /api/core/flow/form-definitions/{id}/versions/{sub}/rollback
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}/versions/{sub}/rollback",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-definitions/{id}/versions/{sub}/rollback"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_versions_sub_rollback_post() {}

/// 文档用：POST /api/core/flow/form-instances
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-instances"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_post() {}

/// 文档用：POST /api/core/flow/form-instances/{id}/draft
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/draft",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-instances/{id}/draft"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_draft_post() {}

/// 文档用：POST /api/core/flow/form-instances/{id}/submit
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/submit",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/form-instances/{id}/submit"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_submit_post() {}

/// 文档用：POST /api/core/flow/instances/{id}/activate
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/activate",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/instances/{id}/activate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_activate_post() {}

/// 文档用：POST /api/core/flow/instances/{id}/terminate
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/terminate",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/instances/{id}/terminate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_terminate_post() {}

/// 文档用：POST /api/core/flow/instances/{id}/variables
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/instances/{id}/variables",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/instances/{id}/variables"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_instances_id_variables_post() {}

/// 文档用：POST /api/core/flow/performance/reset
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/performance/reset",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/performance/reset"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_performance_reset_post() {}

/// 文档用：POST /api/core/flow/rules/{id}/test
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/rules/{id}/test",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/rules/{id}/test"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_rules_id_test_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/add-sign
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/add-sign",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/add-sign"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_add_sign_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/attachments
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/attachments",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/attachments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_attachments_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/comments
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/comments",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/comments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_comments_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/counter-sign
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/counter-sign",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/counter-sign"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_counter_sign_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/form
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/form",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/form"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_form_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/jump
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/jump",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/jump"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_jump_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/reassign
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/reassign",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/reassign"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_reassign_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/return
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/return",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/return"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_return_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/transfer
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/transfer",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/transfer"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_transfer_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/urge
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/urge",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/urge"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_urge_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/variables
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/variables",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/variables"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_variables_post() {}

/// 文档用：POST /api/core/flow/tasks/{id}/withdraw
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/tasks/{id}/withdraw",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/tasks/{id}/withdraw"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_tasks_id_withdraw_post() {}

/// 文档用：POST /api/core/flow/workflows/{id}/copy
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/workflows/{id}/copy",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "post /api/core/flow/workflows/{id}/copy"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_workflows_id_copy_post() {}

/// 文档用：PUT /api/core/iam/auth/verify
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/auth/verify",
    tag = "Core-LoginLog",
    responses((status = 200, description = "put /api/core/iam/auth/verify"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_auth_verify_put() {}

/// 文档用：PUT /api/core/flow/form-definitions/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-definitions/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "put /api/core/flow/form-definitions/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_definitions_id_put() {}

/// 文档用：PUT /api/core/flow/form-instances/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "put /api/core/flow/form-instances/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_put() {}

/// 文档用：PUT /api/core/flow/form-instances/{id}/data
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/flow/form-instances/{id}/data",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "put /api/core/flow/form-instances/{id}/data"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_flow_form_instances_id_data_put() {}

/// 文档用：PUT /api/core/iam/v1/rate-limit/config
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/v1/rate-limit/config",
    tag = "Core-LoginLog",
    responses((status = 200, description = "put /api/core/iam/v1/rate-limit/config"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_v1_rate_limit_config_put() {}

/// 文档用：PUT /api/core/iam/v1/rate-limit/config/anti-replay
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/core/iam/v1/rate-limit/config/anti-replay",
    tag = "Core-LoginLog",
    responses((status = 200, description = "put /api/core/iam/v1/rate-limit/config/anti-replay"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_iam_v1_rate_limit_config_anti_replay_put() {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = IamApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-unified-core-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}

/// 文档用：GET /api/core/automation/dashboard/stats（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/automation/dashboard/stats",
    tag = "automation",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_automation_dashboard_stats_get() {}

/// 文档用：GET /api/core/automation/designer/resources（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/automation/designer/resources",
    tag = "automation",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_automation_designer_resources_get() {}

/// 文档用：GET /api/core/file/files/stats（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/file/files/stats",
    tag = "file",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_file_files_stats_get() {}

/// 文档用：POST /api/core/flow/approval-tasks/{id}/approve（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/approval-tasks/{id}/approve",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_approval_tasks_id_approve_post() {}

/// 文档用：POST /api/core/flow/approval-tasks/{id}/reject（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/approval-tasks/{id}/reject",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_approval_tasks_id_reject_post() {}

/// 文档用：GET /api/core/flow/monitor/analysis/departments（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/analysis/departments",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_analysis_departments_get() {}

/// 文档用：GET /api/core/flow/monitor/analysis/trend（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/analysis/trend",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_analysis_trend_get() {}

/// 文档用：GET /api/core/flow/monitor/analysis/users（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/analysis/users",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_analysis_users_get() {}

/// 文档用：GET /api/core/flow/monitor/instances/{id}（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/instances/{id}",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_instances_id_get() {}

/// 文档用：POST /api/core/flow/monitor/instances/{id}/force-complete（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/instances/{id}/force-complete",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_instances_id_force_complete_post() {}

/// 文档用：POST /api/core/flow/monitor/instances/{id}/force-terminate（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/instances/{id}/force-terminate",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_instances_id_force_terminate_post() {}

/// 文档用：GET /api/core/flow/monitor/sla-compliance（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/sla-compliance",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_sla_compliance_get() {}

/// 文档用：GET /api/core/flow/tasks/my/cc（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/tasks/my/cc",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_tasks_my_cc_get() {}

/// 文档用：GET /api/core/flow/tasks/my/count（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/tasks/my/count",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_tasks_my_count_get() {}

/// 文档用：GET /api/core/flow/tasks/my/created（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/tasks/my/created",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_tasks_my_created_get() {}

/// 文档用：GET /api/core/flow/tasks/my/involved（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/tasks/my/involved",
    tag = "flow",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_tasks_my_involved_get() {}

/// 文档用：GET /api/core/iam/v1/audit/logs/export（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/v1/audit/logs/export",
    tag = "iam",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_v1_audit_logs_export_get() {}

/// 文档用：GET /api/core/tenant/tenants（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_get() {}

/// 文档用：POST /api/core/tenant/tenants（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_post() {}

/// 文档用：GET /api/core/tenant/tenants/{id}（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants/{id}",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_id_get() {}

/// 文档用：PUT /api/core/tenant/tenants/{id}（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants/{id}",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_id_put() {}

/// 文档用：POST /api/core/tenant/tenants/{id}/activate（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants/{id}/activate",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_id_activate_post() {}

/// 文档用：POST /api/core/tenant/tenants/{id}/suspend（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/tenants/{id}/suspend",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_tenants_id_suspend_post() {}

/// 文档用：GET /api/core/tenant/{id}/billing/invoices（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/{id}/billing/invoices",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_id_billing_invoices_get() {}

/// 文档用：GET /api/core/tenant/{id}/metrics（别名/兼容路径，实际 handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/tenant/{id}/metrics",
    tag = "tenant",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_tenant_id_metrics_get() {}

/// 文档用：GET /api/core/flow/monitor/analysis/bottleneck（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/analysis/bottleneck",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_analysis_bottleneck_get() {}

/// 文档用：GET /api/core/flow/monitor/analysis/nodes（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/flow/monitor/analysis/nodes",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_flow_monitor_analysis_nodes_get() {}

/// 文档用：POST /api/core/iam/auth/forgot-password（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/auth/forgot-password",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_auth_forgot_password_post() {}

/// 文档用：POST /api/core/iam/auth/logout（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/auth/logout",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_auth_logout_post() {}

/// 文档用：POST /api/core/iam/auth/refresh（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/auth/refresh",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_auth_refresh_post() {}

/// 文档用：POST /api/core/iam/auth/reset-password（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/auth/reset-password",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_auth_reset_password_post() {}

/// 文档用：GET /api/core/iam/v1/audit/logs（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/v1/audit/logs",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_v1_audit_logs_get() {}

/// 文档用：GET /api/core/iam/v1/audit/logs/stats（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/v1/audit/logs/stats",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_v1_audit_logs_stats_get() {}

/// 文档用：GET /api/core/iam/v1/audit/sources（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["core:read"])),
    path = "/api/core/iam/v1/audit/sources",
    tag = "core",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_core_iam_v1_audit_sources_get() {}
