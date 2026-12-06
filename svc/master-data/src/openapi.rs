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
        crate::openapi::_doc_api_master_data_mdm_v59_governance_entity_entity_type_entity_id_get,
        _doc_gap_t215_7a940d5cef,
        _doc_gap_t215_bcfbfbd7bc,
        _doc_gap_t215_db1f84f77d,
        _doc_gap_t215_ec25f7d33f,
        _doc_gap_t215_c76f4e1632,
        _doc_gap_t215_91b271bca7,
        _doc_gap_t215_ae8eeb0712,
        _doc_gap_t215_d0b5807577,
        _doc_gap_t215_30d198370e,
        _doc_gap_t215_8b76934752,
        _doc_gap_t215_ce2ba2440d,
        _doc_gap_t215_fac63d2a0d,
        _doc_gap_t215_6678679b46,
        _doc_gap_t215_61f0439625,
        _doc_gap_t215_80d6dd7d4d,
        _doc_gap_t215_31e75a429a,
        _doc_gap_t215_d79b6b8a3e,
        _doc_gap_t215_5cfaf5fc59,
        _doc_gap_t215_e55dcc7341,
        _doc_gap_t215_a9c72703e0,
        _doc_gap_t215_868ff87646,
        _doc_gap_t215_ba1391b8b0,
        _doc_gap_t215_4a7b802442,
        _doc_gap_t215_a6eac17922,
        _doc_gap_t215_ffd61f7acb,
        _doc_gap_t215_f14efb6fee,
        _doc_gap_t215_9b467b8429,
        _doc_gap_t215_45d5bb2631,
        _doc_gap_t215_bf779aea27,
        _doc_gap_t215_aa463c779e,
        _doc_gap_t215_da338cc9e1,
        _doc_gap_t215_18981f9088,
        _doc_gap_t215_d2e8adb10c,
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

/// 文档用：DELETE /api/master-data/uoms/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_7a940d5cef() {}

/// 文档用：GET /api/master-data/continuity/plans（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/continuity/plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_bcfbfbd7bc() {}

/// 文档用：GET /api/master-data/continuity/tests（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/continuity/tests",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_db1f84f77d() {}

/// 文档用：GET /api/master-data/dashboard/recent（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:data-asset:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/dashboard/recent",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_ec25f7d33f() {}

/// 文档用：GET /api/master-data/dashboard/recent/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:data-asset:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/dashboard/recent/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_c76f4e1632() {}

/// 文档用：GET /api/master-data/data-products（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:governance:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/data-products",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_91b271bca7() {}

/// 文档用：GET /api/master-data/dict-types（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/dict-types",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_ae8eeb0712() {}

/// 文档用：GET /api/master-data/dict-types/{dict_type_id}/items（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/dict-types/{dict_type_id}/items",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_d0b5807577() {}

/// 文档用：GET /api/master-data/lifecycle/policies（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:schema:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/lifecycle/policies",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_30d198370e() {}

/// 文档用：GET /api/master-data/lifecycle/policies/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:schema:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/lifecycle/policies/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_8b76934752() {}

/// 文档用：GET /api/master-data/mdm-v60/lifecycle/policies/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:schema:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/mdm-v60/lifecycle/policies/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_ce2ba2440d() {}

/// 文档用：GET /api/master-data/metadata/search（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:schema:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/metadata/search",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_fac63d2a0d() {}

/// 文档用：GET /api/master-data/metadata/search/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:schema:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/metadata/search/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_6678679b46() {}

/// 文档用：GET /api/master-data/permissions/resource（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/permissions/resource",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_61f0439625() {}

/// 文档用：GET /api/master-data/permissions/resource/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/permissions/resource/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_80d6dd7d4d() {}

/// 文档用：GET /api/master-data/recovery/points（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/recovery/points",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_31e75a429a() {}

/// 文档用：GET /api/master-data/recovery/points/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/recovery/points/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_d79b6b8a3e() {}

/// 文档用：GET /api/master-data/samples/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/samples/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_5cfaf5fc59() {}

/// 文档用：GET /api/master-data/score（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/score",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_e55dcc7341() {}

/// 文档用：GET /api/master-data/trending（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:knowledge:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/trending",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_a9c72703e0() {}

/// 文档用：GET /api/master-data/uoms（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/uoms",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_868ff87646() {}

/// 文档用：GET /api/master-data/uoms/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_ba1391b8b0() {}

/// 文档用：GET /api/master-data/version/diff（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/version/diff",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_4a7b802442() {}

/// 文档用：POST /api/master-data/ai/predict（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/ai/predict",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_a6eac17922() {}

/// 文档用：POST /api/master-data/data-product（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:governance:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/data-product",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_ffd61f7acb() {}

/// 文档用：POST /api/master-data/export（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:data-asset:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/export",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_f14efb6fee() {}

/// 文档用：POST /api/master-data/lineage/export（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:lineage:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/lineage/export",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_9b467b8429() {}

/// 文档用：POST /api/master-data/lineage/refresh（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:lineage:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/lineage/refresh",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_45d5bb2631() {}

/// 文档用：POST /api/master-data/lineage/refresh/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:lineage:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/lineage/refresh/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_bf779aea27() {}

/// 文档用：POST /api/master-data/metadata（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:schema:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/metadata",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_aa463c779e() {}

/// 文档用：POST /api/master-data/search/reindex（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:semantic:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/search/reindex",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_da338cc9e1() {}

/// 文档用：POST /api/master-data/uoms（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/uoms",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_18981f9088() {}

/// 文档用：PUT /api/master-data/uoms/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_d2e8adb10c() {}
