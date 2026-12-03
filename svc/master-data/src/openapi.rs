// Master Data 服务 OpenAPI 文档
//
// 说明：master-data 有 9 个版本化模块（V51-V60），schemas 数量庞大。
// 此处注册 quality_v51、lineage_v52、knowledge_v53、versioning_v54 的核心实体，
// 使 /api-docs/openapi.json 端点可用。后续可逐步在各模块中添加 #[utoipa::path] 并注册 paths。
use utoipa::OpenApi;

use crate::modules::knowledge_v53::{
    AddKGEdgeRequest, AddKGNodeRequest, AssetCatalog, AssetCategory, AssetStats, AssetType,
    DataAsset, ExportKGQuery, InteractionRecord, KGEdge, KGNode, KGNodeType, KGRelationType,
    KnowledgeGraph, PathQuery, Recommendation, RecommendationQuery, RecommendationSource,
    RecordInteractionRequest, RegisterAssetRequest, SearchAssetsQuery, SimilarItemsQuery,
    SimilarQuery, SubgraphQuery, TrendingQuery, UpdateAssetRequest,
};
use crate::modules::lineage_v52::{
    AddPropagationRuleRequest, AffectedNode, AffectedScopeQuery, AffectedService,
    AnalyzeImpactRequest, ChainReaction, ChangeEvent, ChangeType, DeleteLineageRequest, EdgeType,
    ExportQuery, ImpactAnalysisRequest, ImpactAnalysisResult, ImpactSimulation, LineageEdge,
    LineageGraph, LineageNode, LineageQuery, PropagateChangeRequest, PropagationAction,
    PropagationLog, PropagationLogQuery, PropagationRule, RegisterLineageRequest, RiskLevel,
    RollbackPropagationRequest, SimulateChangeRequest,
};
use crate::modules::quality_v51::{
    AutoFixAction, AutoFixRequest, CreateQualityRuleRequest, GenerateSuggestionsRequest,
    GovernanceInsight, GovernanceSuggestion, QualityCheckV51, QualityDashboard, QualityRule,
    QualityScore, QualityStatus, RunQualityCheckRequest,
};
use crate::modules::schema_registry::{
    CreateSchemaRequest, ListDataQuery, ListSchemaQuery, SchemaDefinition, UpdateSchemaRequest,
};
use crate::modules::versioning_v54::{
    AssignRoleRequest, AuditEvent, AuditEventCategory, AuditEventType, AuditExportLog,
    AuditLogQuery, BranchType, CheckPermissionQuery, CherryPickRequest, ComplianceAuditQuery,
    CreateBranchRequest, CreateRoleRequest, CreateSnapshotRequest, DataPermission,
    EntityHistoryQuery, ExportAuditLogRequest, GrantPermissionRequest, MergeBranchRequest,
    PermissionAction, PermissionRole, ResourcePermissionsQuery, RestoreVersionRequest,
    RevokePermissionRequest, RevokeRoleRequest, UserActivityQuery, UserPermissionsQuery,
    UserRoleAssignment, VersionBranch, VersionDiff, VersionDiffQuery, VersionHistoryQuery,
    VersionQuery, VersionSnapshot,
};

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// （home / health / detailed_health 定义在 main.rs，lib 无法直接引用，仅用于
//   生成 OpenAPI spec，运行期不会被调用）
// =============================================================================

fn _home() {}

fn _health() {}

fn _detailed_health() {}

#[derive(OpenApi)]
#[openapi(
    components(
        schemas(
            // ===== quality_v51 =====
            QualityStatus,
            QualityCheckV51,
            QualityRule,
            AutoFixAction,
            GovernanceSuggestion,
            GovernanceInsight,
            QualityScore,
            QualityDashboard,
            RunQualityCheckRequest,
            CreateQualityRuleRequest,
            AutoFixRequest,
            GenerateSuggestionsRequest,
            // ===== schema_registry =====
            SchemaDefinition,
            CreateSchemaRequest,
            UpdateSchemaRequest,
            ListSchemaQuery,
            ListDataQuery,
            // ===== lineage_v52 =====
            EdgeType,
            LineageNode,
            LineageEdge,
            LineageGraph,
            ChangeType,
            ImpactAnalysisRequest,
            RiskLevel,
            AffectedNode,
            AffectedService,
            ChainReaction,
            ImpactAnalysisResult,
            ImpactSimulation,
            ChangeEvent,
            PropagationAction,
            PropagationRule,
            PropagationLog,
            RegisterLineageRequest,
            LineageQuery,
            ExportQuery,
            DeleteLineageRequest,
            AnalyzeImpactRequest,
            SimulateChangeRequest,
            AffectedScopeQuery,
            PropagateChangeRequest,
            AddPropagationRuleRequest,
            PropagationLogQuery,
            RollbackPropagationRequest,
            // ===== knowledge_v53 =====
            KGNodeType,
            KGNode,
            KGRelationType,
            KGEdge,
            KnowledgeGraph,
            RecommendationSource,
            Recommendation,
            InteractionRecord,
            AssetType,
            DataAsset,
            AssetCategory,
            AssetCatalog,
            AssetStats,
            AddKGNodeRequest,
            AddKGEdgeRequest,
            SubgraphQuery,
            PathQuery,
            SimilarQuery,
            ExportKGQuery,
            RecommendationQuery,
            RecordInteractionRequest,
            SimilarItemsQuery,
            TrendingQuery,
            RegisterAssetRequest,
            SearchAssetsQuery,
            UpdateAssetRequest,
            // ===== versioning_v54 =====
            VersionSnapshot,
            VersionDiff,
            BranchType,
            VersionBranch,
            AuditEventType,
            AuditEventCategory,
            AuditEvent,
            AuditExportLog,
            PermissionAction,
            DataPermission,
            PermissionRole,
            UserRoleAssignment,
            CreateSnapshotRequest,
            VersionQuery,
            VersionDiffQuery,
            RestoreVersionRequest,
            VersionHistoryQuery,
            CreateBranchRequest,
            MergeBranchRequest,
            CherryPickRequest,
            AuditLogQuery,
            UserActivityQuery,
            EntityHistoryQuery,
            ExportAuditLogRequest,
            ComplianceAuditQuery,
            GrantPermissionRequest,
            RevokePermissionRequest,
            CheckPermissionQuery,
            UserPermissionsQuery,
            ResourcePermissionsQuery,
            CreateRoleRequest,
            AssignRoleRequest,
            RevokeRoleRequest,
        ),
    ),
    paths(
        crate::modules::quality_v51::run_quality_check,
        crate::modules::quality_v51::list_quality_checks,
        crate::modules::quality_v51::list_quality_rules,
        crate::modules::quality_v51::create_quality_rule,
        crate::modules::quality_v51::get_quality_score,
        crate::modules::quality_v51::get_quality_dashboard,
        crate::modules::quality_v51::apply_auto_fix,
        crate::modules::quality_v51::generate_suggestions,
        // ===== Dict module =====
        crate::modules::dict::handlers::list_dict_types,
        crate::modules::dict::handlers::get_dict_type,
        crate::modules::dict::handlers::create_dict_type,
        crate::modules::dict::handlers::update_dict_type,
        crate::modules::dict::handlers::delete_dict_type,
        crate::modules::dict::handlers::list_dict_items,
        crate::modules::dict::handlers::get_dict_item,
        crate::modules::dict::handlers::create_dict_item,
        crate::modules::dict::handlers::update_dict_item,
        crate::modules::dict::handlers::delete_dict_item,
        crate::modules::dict::handlers::batch_create_dict_items,
        crate::modules::dict::handlers::export_dict_items,
        // ===== Schema Registry =====
        crate::modules::schema_registry::create_schema,
        crate::modules::schema_registry::list_schemas,
        crate::modules::schema_registry::get_schema,
        crate::modules::schema_registry::update_schema,
        crate::modules::schema_registry::delete_schema,
        crate::modules::schema_registry::create_data,
        crate::modules::schema_registry::list_data,
        crate::modules::schema_registry::get_data,
        crate::modules::schema_registry::update_data,
        crate::modules::schema_registry::delete_data,
        crate::modules::ai_governance_v59::analyze,
        crate::modules::ai_governance_v59::get_entity_suggestions,
        crate::modules::ai_governance_v59::apply_suggestion,
        crate::modules::ai_governance_v59::dismiss_suggestion,
        crate::modules::ai_governance_v59::get_models,
        crate::modules::ai_governance_v59::train_model,
        crate::modules::ai_governance_v59::create_match_rule,
        crate::modules::ai_governance_v59::get_match_rules,
        crate::modules::ai_governance_v59::match_entities,
        crate::modules::ai_governance_v59::get_match_results,
        crate::modules::ai_governance_v59::review_match,
        crate::modules::ai_governance_v59::confirm_match,
        crate::modules::ai_governance_v59::reject_match,
        crate::modules::ai_governance_v59::get_match_stats,
        crate::modules::ai_governance_v59::create_classifier,
        crate::modules::ai_governance_v59::get_classifiers,
        crate::modules::ai_governance_v59::classify_entity,
        crate::modules::ai_governance_v59::get_classification,
        crate::modules::ai_governance_v59::get_entity_categories,
        crate::modules::ai_governance_v59::review_classification,
        crate::modules::ai_governance_v59::get_classification_stats,
        crate::modules::ai_governance_v59::update_classifier_rules,
        crate::modules::commercial_v55::create_api_product,
        crate::modules::commercial_v55::list_api_products,
        crate::modules::commercial_v55::get_api_product,
        crate::modules::commercial_v55::subscribe_tenant,
        crate::modules::commercial_v55::get_subscription,
        crate::modules::commercial_v55::list_subscriptions,
        crate::modules::commercial_v55::cancel_subscription,
        crate::modules::commercial_v55::upgrade_tier,
        crate::modules::commercial_v55::record_usage,
        crate::modules::commercial_v55::get_usage_summary,
        crate::modules::commercial_v55::generate_bill,
        crate::modules::commercial_v55::get_billing_history,
        crate::modules::commercial_v55::create_rate_card,
        crate::modules::commercial_v55::get_rate_cards,
        crate::modules::commercial_v55::mark_bill_paid,
        crate::modules::commercial_v55::configure_sla,
        crate::modules::commercial_v55::measure_sla,
        crate::modules::commercial_v55::get_sla_status,
        crate::modules::commercial_v55::get_sla_history,
        crate::modules::commercial_v55::calculate_penalty,
        crate::modules::commercial_v55::create_incident,
        crate::modules::commercial_v55::get_incidents,
        crate::modules::commercial_v55::generate_sla_report,
        crate::modules::disaster_v56::create_recovery_point,
        crate::modules::disaster_v56::list_recovery_points,
        crate::modules::disaster_v56::restore_from_point,
        crate::modules::disaster_v56::get_recovery_status,
        crate::modules::disaster_v56::create_recovery_plan,
        crate::modules::disaster_v56::execute_plan,
        crate::modules::disaster_v56::get_plan_progress,
        crate::modules::disaster_v56::test_recovery,
        crate::modules::disaster_v56::create_continuity_plan,
        crate::modules::disaster_v56::list_plans,
        crate::modules::disaster_v56::get_plan,
        crate::modules::disaster_v56::update_plan,
        crate::modules::disaster_v56::test_plan,
        crate::modules::disaster_v56::assess_impact,
        crate::modules::disaster_v56::get_continuity_score,
        crate::modules::disaster_v56::configure_replication,
        crate::modules::disaster_v56::start_replication,
        crate::modules::disaster_v56::stop_replication,
        crate::modules::disaster_v56::get_replication_status,
        crate::modules::disaster_v56::initiate_failover,
        crate::modules::disaster_v56::complete_failover,
        crate::modules::disaster_v56::get_failover_history,
        crate::modules::disaster_v56::switch_regions,
        crate::modules::disaster_v56::get_region_health,
        crate::modules::governance_v58::assess_maturity,
        crate::modules::governance_v58::get_assessment,
        crate::modules::governance_v58::get_dimension_scores,
        crate::modules::governance_v58::create_improvement_plan,
        crate::modules::governance_v58::track_progress,
        crate::modules::governance_v58::get_maturity_history,
        crate::modules::governance_v58::get_benchmark,
        crate::modules::governance_v58::create_workflow,
        crate::modules::governance_v58::start_workflow,
        crate::modules::governance_v58::advance_step,
        crate::modules::governance_v58::get_workflow_status,
        crate::modules::governance_v58::list_workflows,
        crate::modules::governance_v58::get_workflow_templates,
        crate::modules::governance_v58::approve_step,
        crate::modules::governance_v58::reject_step,
        crate::modules::governance_v58::create_data_product,
        crate::modules::governance_v58::get_data_product,
        crate::modules::governance_v58::list_data_products,
        crate::modules::governance_v58::update_contract,
        crate::modules::governance_v58::get_contract_status,
        crate::modules::governance_v58::expose_as_api,
        crate::modules::governance_v58::get_consumers,
        crate::modules::governance_v58::get_product_lineage,
        crate::modules::knowledge_v53::add_kg_node,
        crate::modules::knowledge_v53::add_kg_edge,
        crate::modules::knowledge_v53::find_path,
        crate::modules::knowledge_v53::get_similar,
        crate::modules::knowledge_v53::export_kg,
        crate::modules::knowledge_v53::get_recommendations,
        crate::modules::knowledge_v53::record_interaction,
        crate::modules::knowledge_v53::get_similar_items,
        crate::modules::knowledge_v53::get_trending_items,
        crate::modules::knowledge_v53::register_asset,
        crate::modules::knowledge_v53::search_assets,
        crate::modules::knowledge_v53::get_asset,
        crate::modules::knowledge_v53::update_asset,
        crate::modules::knowledge_v53::get_asset_stats,
        crate::modules::lineage_v52::register_lineage,
        crate::modules::lineage_v52::delete_lineage,
        crate::modules::lineage_v52::analyze_impact,
        crate::modules::lineage_v52::get_impact_report,
        crate::modules::lineage_v52::simulate_change,
        crate::modules::lineage_v52::get_affected_scope,
        crate::modules::lineage_v52::propagate_change,
        crate::modules::lineage_v52::get_propagation_rules,
        crate::modules::lineage_v52::add_propagation_rule,
        crate::modules::lineage_v52::get_propagation_log,
        crate::modules::lineage_v52::rollback_propagation,
        crate::modules::metadata_v60::create_metadata,
        crate::modules::metadata_v60::get_metadata,
        crate::modules::metadata_v60::list_metadata,
        crate::modules::metadata_v60::search_metadata,
        crate::modules::metadata_v60::update_metadata,
        crate::modules::metadata_v60::delete_metadata,
        crate::modules::metadata_v60::add_attribute,
        crate::modules::metadata_v60::add_tag,
        crate::modules::metadata_v60::get_metadata_stats,
        crate::modules::metadata_v60::build_lineage_graph,
        crate::modules::metadata_v60::get_path,
        crate::modules::metadata_v60::get_lineage_impact,
        crate::modules::metadata_v60::get_lineage_dashboard,
        crate::modules::metadata_v60::get_current_stage,
        crate::modules::metadata_v60::transition_stage,
        crate::modules::metadata_v60::get_lifecycle_history,
        crate::modules::metadata_v60::create_policy,
        crate::modules::metadata_v60::get_policies,
        crate::modules::metadata_v60::auto_transition,
        crate::modules::metadata_v60::get_lifecycle_dashboard,
        crate::modules::metadata_v60::bulk_transition,
        crate::modules::quality_v51::get_quality_check_results,
        crate::modules::quality_v51::delete_quality_rule,
        crate::modules::quality_v51::revert_fix_action,
        crate::modules::quality_v51::get_fix_history,
        crate::modules::quality_v51::run_fix_workflow,
        crate::modules::quality_v51::approve_suggestion,
        crate::modules::quality_v51::reject_suggestion,
        crate::modules::quality_v51::get_governance_insights,
        crate::modules::quality_v51::predict_quality_trend,
        crate::modules::semantic_v57::add_graph_node,
        crate::modules::semantic_v57::add_graph_edge,
        crate::modules::semantic_v57::get_neighbors,
        crate::modules::semantic_v57::get_community,
        crate::modules::semantic_v57::find_shortest_path_handler,
        crate::modules::semantic_v57::detect_communities_handler,
        crate::modules::semantic_v57::index_entity,
        crate::modules::semantic_v57::search_semantic_handler,
        crate::modules::semantic_v57::search_hybrid_handler,
        crate::modules::semantic_v57::reindex_all,
        crate::modules::semantic_v57::get_search_stats,
        crate::modules::semantic_v57::remove_from_index,
        crate::modules::semantic_v57::create_tag,
        crate::modules::semantic_v57::apply_tag,
        crate::modules::semantic_v57::auto_tag,
        crate::modules::semantic_v57::get_tags_for_entity,
        crate::modules::semantic_v57::get_entities_by_tag,
        crate::modules::semantic_v57::remove_tag_handler,
        crate::modules::semantic_v57::list_tags,
        crate::modules::semantic_v57::suggest_tags,
        crate::modules::versioning_v54::create_snapshot,
        crate::modules::versioning_v54::get_version,
        crate::modules::versioning_v54::diff_versions,
        crate::modules::versioning_v54::restore_version,
        crate::modules::versioning_v54::list_history,
        crate::modules::versioning_v54::create_branch,
        crate::modules::versioning_v54::merge_branch,
        crate::modules::versioning_v54::query_audit_log,
        crate::modules::versioning_v54::get_user_activity,
        crate::modules::versioning_v54::get_entity_history,
        crate::modules::versioning_v54::export_audit_log,
        crate::modules::versioning_v54::get_compliance_audit,
        crate::modules::versioning_v54::grant_permission,
        crate::modules::versioning_v54::revoke_permission,
        crate::modules::versioning_v54::check_permission,
        crate::modules::versioning_v54::get_user_permissions,
        crate::modules::versioning_v54::get_resource_permissions,
        crate::modules::versioning_v54::create_role,
        crate::modules::versioning_v54::assign_role,
        crate::modules::versioning_v54::revoke_role,
            crate::modules::ai_governance_v59::get_suggestions,
        crate::modules::knowledge_v53::get_subgraph,
        crate::modules::lineage_v52::export_lineage,
        crate::modules::lineage_v52::get_downstream,
        crate::modules::lineage_v52::get_lineage_graph,
        crate::modules::lineage_v52::get_upstream,
        crate::modules::quality_v51::get_fix_actions,
        crate::modules::quality_v51::get_quality_rule,
        crate::modules::quality_v51::update_quality_rule,
        crate::modules::master_plugin::get_plugin_info,
        crate::modules::master_plugin::plugin_health_check,
        crate::modules::metadata_v60::export_lineage,
        crate::modules::metadata_v60::get_downstream,
        crate::modules::metadata_v60::get_lineage_graph,
        crate::modules::metadata_v60::get_upstream,
        crate::modules::quality_v51::get_suggestions,
        crate::modules::semantic_v57::get_subgraph,

        crate::modules::knowledge_v53::list_categories,
        crate::modules::master_data::list_materials,
        crate::modules::master_data::get_material,
        crate::modules::master_data::create_material,
        crate::modules::master_data::update_material,
        crate::modules::master_data::delete_material,
        crate::modules::master_data::list_uoms,
        crate::modules::master_data::get_uom,
        crate::modules::master_data::create_uom,
        crate::modules::master_data::update_uom,
        crate::modules::master_data::delete_uom,
        crate::modules::master_data::list_samples,
        crate::modules::master_data::get_sample,
        crate::modules::master_data::create_sample,
        crate::modules::master_data::update_sample,
        crate::modules::master_data::delete_sample,
        crate::modules::semantic_v57::compute_embeddings,
        crate::modules::supplier_category_dict::list_supplier_categories,
        crate::modules::supplier_master::list_suppliers,
        crate::modules::supplier_master::get_supplier,
        crate::modules::supplier_master::create_supplier,
        crate::modules::supplier_master::update_supplier,
        crate::modules::supplier_master::delete_supplier,
        crate::openapi::_doc_ai_predict_post,
        crate::openapi::_doc_continuity_plans_get,
        crate::openapi::_doc_continuity_tests_get,
        crate::openapi::_doc_dashboard_recent_get,
        crate::openapi::_doc_dashboard_recent_id_get,
        crate::openapi::_doc_data_product_post,
        crate::openapi::_doc_data_products_get,
        crate::openapi::_doc_dict_types_get,
        crate::openapi::_doc_dict_types_dict_type_id_items_get,
        crate::openapi::_doc_export_post,
        crate::openapi::_doc_lifecycle_policies_get,
        crate::openapi::_doc_lifecycle_policies_id_get,
        crate::openapi::_doc_lineage_export_post,
        crate::openapi::_doc_lineage_refresh_post,
        crate::openapi::_doc_lineage_refresh_id_post,
        crate::openapi::_doc_metadata_post,
        crate::openapi::_doc_metadata_search_get,
        crate::openapi::_doc_metadata_search_id_get,
        crate::openapi::_doc_permissions_resource_get,
        crate::openapi::_doc_permissions_resource_id_get,
        crate::openapi::_doc_recovery_points_get,
        crate::openapi::_doc_recovery_points_id_get,
        crate::openapi::_doc_samples_id_get,
        crate::openapi::_doc_score_get,
        crate::openapi::_doc_search_reindex_post,
        crate::openapi::_doc_trending_get,
        crate::openapi::_doc_uoms_get,
        crate::openapi::_doc_uoms_post,
        crate::openapi::_doc_uoms_id_get,
        crate::openapi::_doc_uoms_id_put,
        crate::openapi::_doc_uoms_id_delete,
        crate::openapi::_doc_version_diff_get,
        crate::openapi::_doc_bf_api_master_data_kg_v53_export_id_get,
        crate::openapi::_doc_bf_api_master_data_kg_v53_similar_id_id2_get,
        crate::openapi::_doc_bf_api_master_data_kg_v53_subgraph_id_id2_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v54_audit_log_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v54_audit_user_id_id2_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v54_permissions_resource_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v54_version_history_id_id2_id3_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v54_version_id_id2_id3_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v56_continuity_plans_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v56_dr_failover_history_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v56_recovery_points_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v57_graph_neighbors_id_id2_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v57_graph_subgraph_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v57_tags_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v60_lifecycle_policies_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v60_lineage_export_id_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v60_lineage_id_downstream_id2_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v60_lineage_id_upstream_id2_get,
        crate::openapi::_doc_bf_api_master_data_mdm_v60_metadata_search_id_get,
        crate::openapi::_doc_api_master_data_mdm_v59_governance_entity_entity_type_entity_id_get,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_bulk_patch,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_bulk_delete_post,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_export_get,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_import_post,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_id_columns_get,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_id_columns_put,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_id_tags_delete,
        crate::openapi::_doc_api_master_data_mdm_v66_assets_id_tags_post,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_get,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_post,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_tree_get,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_id_get,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_id_delete,
        crate::openapi::_doc_api_master_data_mdm_v66_categories_id_put,
        crate::openapi::_doc_api_master_data_mdm_v66_dashboard_orphans_get,
        crate::openapi::_doc_api_master_data_mdm_v66_dashboard_recent_get,
        crate::openapi::_doc_api_master_data_mdm_v66_dashboard_recent_id_get,
        crate::openapi::_doc_api_master_data_mdm_v66_lineage_get,
        crate::openapi::_doc_api_master_data_mdm_v66_lineage_column_get,
        crate::openapi::_doc_api_master_data_mdm_v66_lineage_refresh_post,
        crate::openapi::_doc_api_master_data_mdm_v66_lineage_refresh_id_post,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_get,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_post,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_id_get,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_id_delete,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_id_put,
        crate::openapi::_doc_api_master_data_mdm_v66_maps_id_export_get,
        crate::openapi::_doc_api_master_data_mdm_v66_search_suggestions_get,
        crate::openapi::_doc_api_master_data_mdm_v66_tags_get,
        crate::openapi::_doc_api_master_data_mdm_v66_tags_post,
        crate::openapi::_doc_api_master_data_mdm_v66_tags_id_get,
        crate::openapi::_doc_api_master_data_mdm_v66_tags_id_delete,
        crate::openapi::_doc_api_master_data_mdm_v66_tags_id_put,
    ),
    tags(
        (name = "quality_v51", description = "数据质量闭环 + 自动修复 + AI 治理 API"),
        (name = "lineage_v52", description = "数据血缘 + 影响分析 API"),
        (name = "knowledge_v53", description = "知识图谱 + 推荐系统 API"),
        (name = "versioning_v54", description = "版本管理 + 审计 + 权限 API"),
        (name = "commercial_v55", description = "API 商业化 + 计量计费 + SLA 保障 API"),
        (name = "disaster_v56", description = "灾难恢复 + 业务连续性 + 跨地域容灾 API"),
        (name = "semantic_v57", description = "语义搜索 + 图谱增强 + 智能标签 API"),
        (name = "governance_v58", description = "治理成熟度 + 自动化工作流 + 数据产品化 API"),
        (name = "ai_governance_v59", description = "AI 治理 + 智能匹配 + 自动分类 API"),
        (name = "metadata_v60", description = "元数据管理 + 血缘增强 + 生命周期 API"),
        (name = "Dict", description = "字典管理 - 字典类型与字典项CRUD"),
        (name = "Schema Registry", description = "Schema Registry - 元数据驱动动态 API"),
    ),
    info(
        title = "TOPEMS Master Data API",
        version = "1.0.0",
        description = "主数据管理服务 API - 包含数据质量、血缘、知识图谱、版本管理、商业化、灾备、语义搜索、治理、AI 治理、元数据等 10 个子模块"
    )
)]
pub struct MasterDataApiDoc;

/// 文档用：GET /api/master-data/kg-v53/export/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/kg-v53/export/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/kg-v53/export/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_kg_v53_export_id_get() {}

/// 文档用：GET /api/master-data/kg-v53/similar/{id}/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/kg-v53/similar/{id}/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/kg-v53/similar/{id}/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_kg_v53_similar_id_id2_get() {}

/// 文档用：GET /api/master-data/kg-v53/subgraph/{id}/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/kg-v53/subgraph/{id}/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/kg-v53/subgraph/{id}/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_kg_v53_subgraph_id_id2_get() {}

/// 文档用：GET /api/master-data/mdm-v54/audit/log/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v54/audit/log/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v54/audit/log/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v54_audit_log_id_get() {}

/// 文档用：GET /api/master-data/mdm-v54/audit/user/{id}/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v54/audit/user/{id}/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v54/audit/user/{id}/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v54_audit_user_id_id2_get() {}

/// 文档用：GET /api/master-data/mdm-v54/permissions/resource/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v54/permissions/resource/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v54/permissions/resource/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v54_permissions_resource_id_get() {}

/// 文档用：GET /api/master-data/mdm-v54/version/history/{id}/{id2}/{id3}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v54/version/history/{id}/{id2}/{id3}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v54/version/history/{id}/{id2}/{id3}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v54_version_history_id_id2_id3_get() {}

/// 文档用：GET /api/master-data/mdm-v54/version/{id}/{id2}/{id3}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v54/version/{id}/{id2}/{id3}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v54/version/{id}/{id2}/{id3}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v54_version_id_id2_id3_get() {}

/// 文档用：GET /api/master-data/mdm-v56/continuity/plans/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v56/continuity/plans/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v56/continuity/plans/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v56_continuity_plans_id_get() {}

/// 文档用：GET /api/master-data/mdm-v56/dr/failover/history/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v56/dr/failover/history/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v56/dr/failover/history/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v56_dr_failover_history_id_get() {}

/// 文档用：GET /api/master-data/mdm-v56/recovery/points/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v56/recovery/points/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v56/recovery/points/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v56_recovery_points_id_get() {}

/// 文档用：GET /api/master-data/mdm-v57/graph/neighbors/{id}/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v57/graph/neighbors/{id}/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v57/graph/neighbors/{id}/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v57_graph_neighbors_id_id2_get() {}

/// 文档用：GET /api/master-data/mdm-v57/graph/subgraph/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v57/graph/subgraph/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v57/graph/subgraph/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v57_graph_subgraph_id_get() {}

/// 文档用：GET /api/master-data/mdm-v57/tags/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v57/tags/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v57/tags/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v57_tags_id_get() {}

/// 文档用：GET /api/master-data/mdm-v60/lifecycle/policies/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v60/lifecycle/policies/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v60/lifecycle/policies/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v60_lifecycle_policies_id_get() {}

/// 文档用：GET /api/master-data/mdm-v60/lineage/export/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v60/lineage/export/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v60/lineage/export/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v60_lineage_export_id_get() {}

/// 文档用：GET /api/master-data/mdm-v60/lineage/{id}/downstream/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v60/lineage/{id}/downstream/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v60/lineage/{id}/downstream/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v60_lineage_id_downstream_id2_get() {}

/// 文档用：GET /api/master-data/mdm-v60/lineage/{id}/upstream/{id2}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v60/lineage/{id}/upstream/{id2}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v60/lineage/{id}/upstream/{id2}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v60_lineage_id_upstream_id2_get() {}

/// 文档用：GET /api/master-data/mdm-v60/metadata/search/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/master-data/mdm-v60/metadata/search/{id}",
    tag = "Master Data",
    responses((status = 200, description = "get /api/master-data/mdm-v60/metadata/search/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_master_data_mdm_v60_metadata_search_id_get() {}

/// 文档用：/api/master-data/ai/predict（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/ai/predict",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_ai_predict_post() {}

/// 文档用：/api/master-data/continuity/plans（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/continuity/plans",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_continuity_plans_get() {}

/// 文档用：/api/master-data/continuity/tests（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/continuity/tests",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_continuity_tests_get() {}

/// 文档用：/api/master-data/dashboard/recent（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/dashboard/recent",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_dashboard_recent_get() {}

/// 文档用：/api/master-data/dashboard/recent/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/dashboard/recent/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_dashboard_recent_id_get() {}

/// 文档用：/api/master-data/data-product（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/data-product",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_data_product_post() {}

/// 文档用：/api/master-data/data-products（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/data-products",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_data_products_get() {}

/// 文档用：/api/master-data/dict-types（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/dict-types",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_dict_types_get() {}

/// 文档用：/api/master-data/dict-types/{dict_type_id}/items（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/dict-types/{dict_type_id}/items",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_dict_types_dict_type_id_items_get() {}

/// 文档用：/api/master-data/export（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/export",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_export_post() {}

/// 文档用：/api/master-data/lifecycle/policies（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/lifecycle/policies",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_lifecycle_policies_get() {}

/// 文档用：/api/master-data/lifecycle/policies/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/lifecycle/policies/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_lifecycle_policies_id_get() {}

/// 文档用：/api/master-data/lineage/export（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/lineage/export",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_lineage_export_post() {}

/// 文档用：/api/master-data/lineage/refresh（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/lineage/refresh",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_lineage_refresh_post() {}

/// 文档用：/api/master-data/lineage/refresh/{id}（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/lineage/refresh/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_lineage_refresh_id_post() {}

/// 文档用：/api/master-data/metadata（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/metadata",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_metadata_post() {}

/// 文档用：/api/master-data/metadata/search（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/metadata/search",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_metadata_search_get() {}

/// 文档用：/api/master-data/metadata/search/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/metadata/search/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_metadata_search_id_get() {}

/// 文档用：/api/master-data/permissions/resource（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/permissions/resource",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_permissions_resource_get() {}

/// 文档用：/api/master-data/permissions/resource/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/permissions/resource/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_permissions_resource_id_get() {}

/// 文档用：/api/master-data/recovery/points（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/recovery/points",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_recovery_points_get() {}

/// 文档用：/api/master-data/recovery/points/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/recovery/points/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_recovery_points_id_get() {}

/// 文档用：/api/master-data/samples/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/samples/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_samples_id_get() {}

/// 文档用：/api/master-data/score（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/score",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_score_get() {}

/// 文档用：/api/master-data/search/reindex（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/search/reindex",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_search_reindex_post() {}

/// 文档用：/api/master-data/trending（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/trending",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_trending_get() {}

/// 文档用：/api/master-data/uoms（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/uoms",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_uoms_get() {}

/// 文档用：/api/master-data/uoms（POST）
#[utoipa::path(
    post,
    path = "/api/master-data/uoms",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_uoms_post() {}

/// 文档用：/api/master-data/uoms/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/uoms/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_uoms_id_get() {}

/// 文档用：/api/master-data/uoms/{id}（PUT）
#[utoipa::path(
    put,
    path = "/api/master-data/uoms/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_uoms_id_put() {}

/// 文档用：/api/master-data/uoms/{id}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/master-data/uoms/{id}",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_uoms_id_delete() {}

/// 文档用：/api/master-data/version/diff（GET）
#[utoipa::path(
    get,
    path = "/api/master-data/version/diff",
    tag = "MasterData",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_version_diff_get() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = MasterDataApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-master-data-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}

/// 文档用：GET /api/master-data/mdm-v59/governance/entity/{entity_type}/{entity_id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v59/governance/entity/{entity_type}/{entity_id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v59_governance_entity_entity_type_entity_id_get() {}

/// 文档用：PATCH /api/master-data/mdm-v66/assets/bulk（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    patch,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/bulk",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_bulk_patch() {}

/// 文档用：POST /api/master-data/mdm-v66/assets/bulk-delete（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/bulk-delete",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_bulk_delete_post() {}

/// 文档用：GET /api/master-data/mdm-v66/assets/export（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/export",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_export_get() {}

/// 文档用：POST /api/master-data/mdm-v66/assets/import（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/import",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_import_post() {}

/// 文档用：GET /api/master-data/mdm-v66/assets/{id}/columns（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/{id}/columns",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_id_columns_get() {}

/// 文档用：PUT /api/master-data/mdm-v66/assets/{id}/columns（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/{id}/columns",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_id_columns_put() {}

/// 文档用：DELETE /api/master-data/mdm-v66/assets/{id}/tags（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/{id}/tags",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_id_tags_delete() {}

/// 文档用：POST /api/master-data/mdm-v66/assets/{id}/tags（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/assets/{id}/tags",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_assets_id_tags_post() {}

/// 文档用：GET /api/master-data/mdm-v66/categories（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_get() {}

/// 文档用：POST /api/master-data/mdm-v66/categories（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_post() {}

/// 文档用：GET /api/master-data/mdm-v66/categories/tree（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories/tree",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_tree_get() {}

/// 文档用：GET /api/master-data/mdm-v66/categories/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_id_get() {}

/// 文档用：DELETE /api/master-data/mdm-v66/categories/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_id_delete() {}

/// 文档用：PUT /api/master-data/mdm-v66/categories/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/categories/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_categories_id_put() {}

/// 文档用：GET /api/master-data/mdm-v66/dashboard/orphans（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/dashboard/orphans",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_dashboard_orphans_get() {}

/// 文档用：GET /api/master-data/mdm-v66/dashboard/recent（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/dashboard/recent",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_dashboard_recent_get() {}

/// 文档用：GET /api/master-data/mdm-v66/dashboard/recent/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/dashboard/recent/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_dashboard_recent_id_get() {}

/// 文档用：GET /api/master-data/mdm-v66/lineage（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/lineage",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_lineage_get() {}

/// 文档用：GET /api/master-data/mdm-v66/lineage/column（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/lineage/column",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_lineage_column_get() {}

/// 文档用：POST /api/master-data/mdm-v66/lineage/refresh（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/lineage/refresh",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_lineage_refresh_post() {}

/// 文档用：POST /api/master-data/mdm-v66/lineage/refresh/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/lineage/refresh/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_lineage_refresh_id_post() {}

/// 文档用：GET /api/master-data/mdm-v66/maps（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_get() {}

/// 文档用：POST /api/master-data/mdm-v66/maps（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_post() {}

/// 文档用：GET /api/master-data/mdm-v66/maps/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_id_get() {}

/// 文档用：DELETE /api/master-data/mdm-v66/maps/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_id_delete() {}

/// 文档用：PUT /api/master-data/mdm-v66/maps/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_id_put() {}

/// 文档用：GET /api/master-data/mdm-v66/maps/{id}/export（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/maps/{id}/export",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_maps_id_export_get() {}

/// 文档用：GET /api/master-data/mdm-v66/search/suggestions（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/search/suggestions",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_search_suggestions_get() {}

/// 文档用：GET /api/master-data/mdm-v66/tags（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/tags",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_tags_get() {}

/// 文档用：POST /api/master-data/mdm-v66/tags（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/tags",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_tags_post() {}

/// 文档用：GET /api/master-data/mdm-v66/tags/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/tags/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_tags_id_get() {}

/// 文档用：DELETE /api/master-data/mdm-v66/tags/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/tags/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_tags_id_delete() {}

/// 文档用：PUT /api/master-data/mdm-v66/tags/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/mdm-v66/tags/{id}",
    tag = "master-data",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_master_data_mdm_v66_tags_id_put() {}
