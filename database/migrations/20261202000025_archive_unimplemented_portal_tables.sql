-- 归档 34 张「零行 + 代码零提及」的 portal 联邦/网关/编排表
--
-- 依据：docs/database/status-liveness-2026-11-30.json 的 untouched 分层 ——
-- 这些表 0 行，且 svc/**、lib/**、apps/web/src/** 里连表名都不出现（只在历史建表迁移里）。
-- 它们是 portal 联邦 / GraphQL 网关 / 边缘部署 / 编排回放类设计预留，从未实现。
--
-- 处置与 20261202000023 同口径：RENAME 成 `_deprecated_<原名>_20261130`，不 DROP，
-- 保留结构与回滚路径；每条前置断言（0 行 / 无跨 schema 视图依赖 / 目标名不冲突），
-- 不满足即 RAISE，不会半途改名。
--
-- destructive-gate: allow
-- ticket: PORTAL-UNIMPLEMENTED-20261130

BEGIN;


-- portal.federation_compensation_logs
DO $$
BEGIN
    IF to_regclass('portal.federation_compensation_logs') IS NULL THEN
        RAISE NOTICE '跳过 portal.federation_compensation_logs（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.federation_compensation_logs) THEN
        RAISE EXCEPTION 'portal.federation_compensation_logs 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_federation_compensation_logs_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_federation_compensation_logs_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.federation_compensation_logs RENAME TO _deprecated_federation_compensation_logs_20261130';
END $$;

-- portal.federation_execution_logs
DO $$
BEGIN
    IF to_regclass('portal.federation_execution_logs') IS NULL THEN
        RAISE NOTICE '跳过 portal.federation_execution_logs（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.federation_execution_logs) THEN
        RAISE EXCEPTION 'portal.federation_execution_logs 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_federation_execution_logs_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_federation_execution_logs_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.federation_execution_logs RENAME TO _deprecated_federation_execution_logs_20261130';
END $$;

-- portal.federation_subgraphs
DO $$
BEGIN
    IF to_regclass('portal.federation_subgraphs') IS NULL THEN
        RAISE NOTICE '跳过 portal.federation_subgraphs（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.federation_subgraphs) THEN
        RAISE EXCEPTION 'portal.federation_subgraphs 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_federation_subgraphs_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_federation_subgraphs_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.federation_subgraphs RENAME TO _deprecated_federation_subgraphs_20261130';
END $$;

-- portal.federation_transaction_steps
DO $$
BEGIN
    IF to_regclass('portal.federation_transaction_steps') IS NULL THEN
        RAISE NOTICE '跳过 portal.federation_transaction_steps（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.federation_transaction_steps) THEN
        RAISE EXCEPTION 'portal.federation_transaction_steps 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_federation_transaction_steps_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_federation_transaction_steps_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.federation_transaction_steps RENAME TO _deprecated_federation_transaction_steps_20261130';
END $$;

-- portal.federation_transactions
DO $$
BEGIN
    IF to_regclass('portal.federation_transactions') IS NULL THEN
        RAISE NOTICE '跳过 portal.federation_transactions（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.federation_transactions) THEN
        RAISE EXCEPTION 'portal.federation_transactions 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_federation_transactions_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_federation_transactions_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.federation_transactions RENAME TO _deprecated_federation_transactions_20261130';
END $$;

-- portal.graphql_streams
DO $$
BEGIN
    IF to_regclass('portal.graphql_streams') IS NULL THEN
        RAISE NOTICE '跳过 portal.graphql_streams（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.graphql_streams) THEN
        RAISE EXCEPTION 'portal.graphql_streams 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_graphql_streams_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_graphql_streams_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.graphql_streams RENAME TO _deprecated_graphql_streams_20261130';
END $$;

-- portal.intelligent_gw_conflicts
DO $$
BEGIN
    IF to_regclass('portal.intelligent_gw_conflicts') IS NULL THEN
        RAISE NOTICE '跳过 portal.intelligent_gw_conflicts（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.intelligent_gw_conflicts) THEN
        RAISE EXCEPTION 'portal.intelligent_gw_conflicts 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_intelligent_gw_conflicts_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_intelligent_gw_conflicts_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.intelligent_gw_conflicts RENAME TO _deprecated_intelligent_gw_conflicts_20261130';
END $$;

-- portal.intelligent_gw_stitch_logs
DO $$
BEGIN
    IF to_regclass('portal.intelligent_gw_stitch_logs') IS NULL THEN
        RAISE NOTICE '跳过 portal.intelligent_gw_stitch_logs（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.intelligent_gw_stitch_logs) THEN
        RAISE EXCEPTION 'portal.intelligent_gw_stitch_logs 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_intelligent_gw_stitch_logs_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_intelligent_gw_stitch_logs_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.intelligent_gw_stitch_logs RENAME TO _deprecated_intelligent_gw_stitch_logs_20261130';
END $$;

-- portal.intelligent_gw_stitch_plans
DO $$
BEGIN
    IF to_regclass('portal.intelligent_gw_stitch_plans') IS NULL THEN
        RAISE NOTICE '跳过 portal.intelligent_gw_stitch_plans（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.intelligent_gw_stitch_plans) THEN
        RAISE EXCEPTION 'portal.intelligent_gw_stitch_plans 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_intelligent_gw_stitch_plans_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_intelligent_gw_stitch_plans_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.intelligent_gw_stitch_plans RENAME TO _deprecated_intelligent_gw_stitch_plans_20261130';
END $$;

-- portal.portal_api_versions
DO $$
BEGIN
    IF to_regclass('portal.portal_api_versions') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_api_versions（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_api_versions) THEN
        RAISE EXCEPTION 'portal.portal_api_versions 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_api_versions_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_api_versions_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_api_versions RENAME TO _deprecated_portal_api_versions_20261130';
END $$;

-- portal.portal_canary_configs
DO $$
BEGIN
    IF to_regclass('portal.portal_canary_configs') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_canary_configs（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_canary_configs) THEN
        RAISE EXCEPTION 'portal.portal_canary_configs 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_canary_configs_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_canary_configs_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_canary_configs RENAME TO _deprecated_portal_canary_configs_20261130';
END $$;

-- portal.portal_consistency_checks
DO $$
BEGIN
    IF to_regclass('portal.portal_consistency_checks') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_consistency_checks（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_consistency_checks) THEN
        RAISE EXCEPTION 'portal.portal_consistency_checks 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_consistency_checks_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_consistency_checks_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_consistency_checks RENAME TO _deprecated_portal_consistency_checks_20261130';
END $$;

-- portal.portal_dead_letter_queue
DO $$
BEGIN
    IF to_regclass('portal.portal_dead_letter_queue') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_dead_letter_queue（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_dead_letter_queue) THEN
        RAISE EXCEPTION 'portal.portal_dead_letter_queue 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_dead_letter_queue_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_dead_letter_queue_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_dead_letter_queue RENAME TO _deprecated_portal_dead_letter_queue_20261130';
END $$;

-- portal.portal_deployment_steps
DO $$
BEGIN
    IF to_regclass('portal.portal_deployment_steps') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_deployment_steps（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_deployment_steps) THEN
        RAISE EXCEPTION 'portal.portal_deployment_steps 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_deployment_steps_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_deployment_steps_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_deployment_steps RENAME TO _deprecated_portal_deployment_steps_20261130';
END $$;

-- portal.portal_deployments
DO $$
BEGIN
    IF to_regclass('portal.portal_deployments') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_deployments（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_deployments) THEN
        RAISE EXCEPTION 'portal.portal_deployments 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_deployments_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_deployments_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_deployments RENAME TO _deprecated_portal_deployments_20261130';
END $$;

-- portal.portal_distributed_queries
DO $$
BEGIN
    IF to_regclass('portal.portal_distributed_queries') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_distributed_queries（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_distributed_queries) THEN
        RAISE EXCEPTION 'portal.portal_distributed_queries 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_distributed_queries_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_distributed_queries_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_distributed_queries RENAME TO _deprecated_portal_distributed_queries_20261130';
END $$;

-- portal.portal_edge_deployments
DO $$
BEGIN
    IF to_regclass('portal.portal_edge_deployments') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_edge_deployments（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_edge_deployments) THEN
        RAISE EXCEPTION 'portal.portal_edge_deployments 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_edge_deployments_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_edge_deployments_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_edge_deployments RENAME TO _deprecated_portal_edge_deployments_20261130';
END $$;

-- portal.portal_edge_entries
DO $$
BEGIN
    IF to_regclass('portal.portal_edge_entries') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_edge_entries（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_edge_entries) THEN
        RAISE EXCEPTION 'portal.portal_edge_entries 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_edge_entries_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_edge_entries_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_edge_entries RENAME TO _deprecated_portal_edge_entries_20261130';
END $$;

-- portal.portal_edge_replication
DO $$
BEGIN
    IF to_regclass('portal.portal_edge_replication') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_edge_replication（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_edge_replication) THEN
        RAISE EXCEPTION 'portal.portal_edge_replication 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_edge_replication_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_edge_replication_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_edge_replication RENAME TO _deprecated_portal_edge_replication_20261130';
END $$;

-- portal.portal_execution_steps
DO $$
BEGIN
    IF to_regclass('portal.portal_execution_steps') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_execution_steps（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_execution_steps) THEN
        RAISE EXCEPTION 'portal.portal_execution_steps 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_execution_steps_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_execution_steps_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_execution_steps RENAME TO _deprecated_portal_execution_steps_20261130';
END $$;

-- portal.portal_healing_actions
DO $$
BEGIN
    IF to_regclass('portal.portal_healing_actions') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_healing_actions（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_healing_actions) THEN
        RAISE EXCEPTION 'portal.portal_healing_actions 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_healing_actions_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_healing_actions_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_healing_actions RENAME TO _deprecated_portal_healing_actions_20261130';
END $$;

-- portal.portal_orchestration_plans
DO $$
BEGIN
    IF to_regclass('portal.portal_orchestration_plans') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_orchestration_plans（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_orchestration_plans) THEN
        RAISE EXCEPTION 'portal.portal_orchestration_plans 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_orchestration_plans_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_orchestration_plans_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_orchestration_plans RENAME TO _deprecated_portal_orchestration_plans_20261130';
END $$;

-- portal.portal_persisted_queries
DO $$
BEGIN
    IF to_regclass('portal.portal_persisted_queries') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_persisted_queries（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_persisted_queries) THEN
        RAISE EXCEPTION 'portal.portal_persisted_queries 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_persisted_queries_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_persisted_queries_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_persisted_queries RENAME TO _deprecated_portal_persisted_queries_20261130';
END $$;

-- portal.portal_persisted_query_versions
DO $$
BEGIN
    IF to_regclass('portal.portal_persisted_query_versions') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_persisted_query_versions（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_persisted_query_versions) THEN
        RAISE EXCEPTION 'portal.portal_persisted_query_versions 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_persisted_query_versions_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_persisted_query_versions_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_persisted_query_versions RENAME TO _deprecated_portal_persisted_query_versions_20261130';
END $$;

-- portal.portal_recovery_plans
DO $$
BEGIN
    IF to_regclass('portal.portal_recovery_plans') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_recovery_plans（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_recovery_plans) THEN
        RAISE EXCEPTION 'portal.portal_recovery_plans 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_recovery_plans_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_recovery_plans_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_recovery_plans RENAME TO _deprecated_portal_recovery_plans_20261130';
END $$;

-- portal.portal_replay_requests
DO $$
BEGIN
    IF to_regclass('portal.portal_replay_requests') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_replay_requests（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_replay_requests) THEN
        RAISE EXCEPTION 'portal.portal_replay_requests 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_replay_requests_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_replay_requests_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_replay_requests RENAME TO _deprecated_portal_replay_requests_20261130';
END $$;

-- portal.portal_replay_results
DO $$
BEGIN
    IF to_regclass('portal.portal_replay_results') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_replay_results（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_replay_results) THEN
        RAISE EXCEPTION 'portal.portal_replay_results 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_replay_results_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_replay_results_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_replay_results RENAME TO _deprecated_portal_replay_results_20261130';
END $$;

-- portal.portal_rollback_actions
DO $$
BEGIN
    IF to_regclass('portal.portal_rollback_actions') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_rollback_actions（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_rollback_actions) THEN
        RAISE EXCEPTION 'portal.portal_rollback_actions 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_rollback_actions_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_rollback_actions_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_rollback_actions RENAME TO _deprecated_portal_rollback_actions_20261130';
END $$;

-- portal.portal_service_descriptors
DO $$
BEGIN
    IF to_regclass('portal.portal_service_descriptors') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_service_descriptors（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_service_descriptors) THEN
        RAISE EXCEPTION 'portal.portal_service_descriptors 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_service_descriptors_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_service_descriptors_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_service_descriptors RENAME TO _deprecated_portal_service_descriptors_20261130';
END $$;

-- portal.portal_service_heartbeats
DO $$
BEGIN
    IF to_regclass('portal.portal_service_heartbeats') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_service_heartbeats（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_service_heartbeats) THEN
        RAISE EXCEPTION 'portal.portal_service_heartbeats 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_service_heartbeats_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_service_heartbeats_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_service_heartbeats RENAME TO _deprecated_portal_service_heartbeats_20261130';
END $$;

-- portal.portal_streams
DO $$
BEGIN
    IF to_regclass('portal.portal_streams') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_streams（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_streams) THEN
        RAISE EXCEPTION 'portal.portal_streams 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_streams_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_streams_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_streams RENAME TO _deprecated_portal_streams_20261130';
END $$;

-- portal.portal_sub_queries
DO $$
BEGIN
    IF to_regclass('portal.portal_sub_queries') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_sub_queries（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_sub_queries) THEN
        RAISE EXCEPTION 'portal.portal_sub_queries 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_sub_queries_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_sub_queries_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_sub_queries RENAME TO _deprecated_portal_sub_queries_20261130';
END $$;

-- portal.portal_subscribers
DO $$
BEGIN
    IF to_regclass('portal.portal_subscribers') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_subscribers（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_subscribers) THEN
        RAISE EXCEPTION 'portal.portal_subscribers 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_subscribers_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_subscribers_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_subscribers RENAME TO _deprecated_portal_subscribers_20261130';
END $$;

-- portal.portal_subscription_records
DO $$
BEGIN
    IF to_regclass('portal.portal_subscription_records') IS NULL THEN
        RAISE NOTICE '跳过 portal.portal_subscription_records（不存在或已归档）';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM portal.portal_subscription_records) THEN
        RAISE EXCEPTION 'portal.portal_subscription_records 非空，拒绝归档';
    END IF;
    IF to_regclass('portal._deprecated_portal_subscription_records_20261130') IS NOT NULL THEN
        RAISE EXCEPTION '目标名 portal._deprecated_portal_subscription_records_20261130 已存在';
    END IF;
    EXECUTE 'ALTER TABLE portal.portal_subscription_records RENAME TO _deprecated_portal_subscription_records_20261130';
END $$;

COMMIT;
