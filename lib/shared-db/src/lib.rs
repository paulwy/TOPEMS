//! # TOPEMS Shared Database
//!
//! 数据库相关模块，提供数据库连接、迁移、仓储模式、Schema 管理等能力。

pub mod approval;
pub mod audit;
pub mod audit_soft_delete;
pub mod backup;
pub mod data_governance;
pub mod database;
pub mod datetime_text;
pub mod decimal;
pub mod document_no;
pub mod master_data_refs;
pub mod metrics;
pub mod query_optimizer;
pub mod reconciliation_log;
pub mod repository;
pub mod rls;
pub mod schema;
pub mod storage;
pub mod tenant;
pub mod tenant_ctx;

pub use audit::{
    is_valid_audit_log_status, set_system_channel, AuditLog, AuditLogQuery, AuditLogService,
    AuditOrigin, CreateAuditLogRequest, SchemaAwareAuditLogService, AUDIT_LOG_STATUS_STANDARD,
};
pub use backup::{
    BackupConfig, BackupError, BackupManager, BackupMetadata, BackupRequest, BackupSchedule,
    BackupStatistics, BackupStatus, BackupType, CompressionType, RestoreRequest,
};
pub use data_governance::{
    BuiltInMaskingRules, ClassificationEngine, ClassificationRule, ComplianceAuditEvent,
    ComplianceAuditor, ComplianceConfig, ComplianceEventType, ComplianceReport,
    ComplianceReportGenerator, ComplianceReportType, ComplianceRequirement, ComplianceSummary,
    DataClassification, DataErasureResult, DataExportResult, DataMaskingEngine, DataSubject,
    DataSubjectRight, DataSubjectRightsManager, DataTag, DsrRequest, DsrRequestStatus, DsrSummary,
    EntityAccessStats, EntityDataTags, MaskingRule, MaskingStrategy,
};
pub use database::{
    check_pool_health, create_database_pool, ensure_master_data_refs_table,
    test_database_connection, HealthCheckResult, ReadWriteConfig, ReadWritePool,
};
pub use document_no::next_daily_serial;
pub mod scope;
pub mod tenant_sweep;
pub use database::budget::{
    snapshot as connection_budget_snapshot, BudgetConfig, BudgetSnapshot, Ledger, PoolReservation,
    DEFAULT_TOTAL_CONNECTION_BUDGET,
};
pub use master_data_refs::{
    CreateMasterDataRefRequest, DuplicateRecord, MasterDataRef, MasterDataRefService, StaleRecord,
    UpdateMasterDataRefRequest, UpsertLocalMasterDataRefRequest,
};
pub use query_optimizer::{
    suggest_query_optimization, BatchOperations, IndexRecommendation, NPlusOneDetector,
    NPlusOneWarning, PaginationOptimizer, QueryOptimizationSuggestion,
};
pub use reconciliation_log::{
    CreateReconciliationLogRequest, ReconciliationLog, ReconciliationLogService,
};
pub use repository::{
    PaginatedQuery, PaginatedResult as RepoPaginatedResult, QueryBuilder, Repository,
};
pub use rls::rls_middleware;
pub use schema::{
    ai_table, bi_table, crm_table, ehs_table, erp_table, gis_table, hrm_table, im_table,
    integration_table, lims_table, mail_table, mes_table, mobile_table, pdm_table, pm_table,
    portal_table, qms_table, rs_table, scm_table, srm_table, with_schema, wms_table, AI_SCHEMA,
    BI_SCHEMA, CRM_SCHEMA, EHS_SCHEMA, ERP_SCHEMA, GIS_SCHEMA, HRM_SCHEMA, IM_SCHEMA,
    INTEGRATION_SCHEMA, LIMS_SCHEMA, MAIL_SCHEMA, MES_SCHEMA, MOBILE_SCHEMA, PDM_SCHEMA, PM_SCHEMA,
    PORTAL_SCHEMA, QMS_SCHEMA, RS_SCHEMA, SCM_SCHEMA, SRM_SCHEMA, WMS_SCHEMA,
};
pub use scope::{Db, ScopedTxn, PLATFORM_TENANT_ID};
pub use storage::{FileMetadata, LocalStorage, StorageConfig, StorageService};
pub use tenant_ctx::{apply_pool_hooks, TenantScopeCtx};
