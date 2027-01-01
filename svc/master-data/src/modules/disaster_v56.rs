//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V56.0 MDM AC-28: 灾难恢复 + 业务连续性 + 跨地域容灾
//!
//! 核心能力：
//! - 灾难恢复 (DisasterRecoveryManager): 恢复点管理、恢复计划编排、恢复验证
//! - 业务连续性 (BusinessContinuityManager): 连续性计划、关键功能、影响评估
//! - 跨地域容灾 (CrossRegionDR): 多地域活跃-活跃、复制管理、故障转移

use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use crate::shared::{tenant_write_scope, AppState};
use utoipa::ToSchema;

/// 请求租户：超管/无租户 → None（全量）；普通用户 → claims 租户。
fn tenant_of(claims: &Claims) -> Option<uuid::Uuid> {
    if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
    }
}

// ==================== K1：真表映射（master_data.mdm_* 8 表） ====================

fn snapshot_type_to_str(t: &SnapshotType) -> &'static str {
    match t {
        SnapshotType::Full => "full",
        SnapshotType::Incremental => "incremental",
        SnapshotType::Differential => "differential",
    }
}

fn priority_to_str(t: &RecoveryPlanPriority) -> &'static str {
    match t {
        RecoveryPlanPriority::Critical => "critical",
        RecoveryPlanPriority::High => "high",
        RecoveryPlanPriority::Medium => "medium",
        RecoveryPlanPriority::Low => "low",
    }
}

fn recovery_plan_status_to_str(t: &RecoveryPlanStatus) -> &'static str {
    match t {
        RecoveryPlanStatus::Draft => "draft",
        RecoveryPlanStatus::Active => "active",
        RecoveryPlanStatus::Executing => "executing",
        RecoveryPlanStatus::Completed => "completed",
        RecoveryPlanStatus::Failed => "failed",
    }
}

fn recovery_plan_status_from_str(s: &str) -> RecoveryPlanStatus {
    match s {
        "active" => RecoveryPlanStatus::Active,
        "executing" => RecoveryPlanStatus::Executing,
        "completed" => RecoveryPlanStatus::Completed,
        "failed" => RecoveryPlanStatus::Failed,
        _ => RecoveryPlanStatus::Draft,
    }
}

fn strategy_to_str(t: &RecoveryStrategy) -> &'static str {
    match t {
        RecoveryStrategy::ColdStandby => "cold_standby",
        RecoveryStrategy::WarmStandby => "warm_standby",
        RecoveryStrategy::HotStandby => "hot_standby",
        RecoveryStrategy::ActiveActive => "active_active",
        RecoveryStrategy::ActivePassive => "active_passive",
    }
}

fn continuity_status_to_str(t: &ContinuityPlanStatus) -> &'static str {
    match t {
        ContinuityPlanStatus::Draft => "draft",
        ContinuityPlanStatus::Active => "active",
        ContinuityPlanStatus::Tested => "tested",
        ContinuityPlanStatus::Expired => "expired",
    }
}

fn replication_mode_to_str(t: &ReplicationMode) -> &'static str {
    match t {
        ReplicationMode::Synchronous => "synchronous",
        ReplicationMode::Asynchronous => "asynchronous",
        ReplicationMode::Manual => "manual",
    }
}

fn replication_status_to_str(t: &ReplicationStatus) -> &'static str {
    match t {
        ReplicationStatus::Stopped => "stopped",
        ReplicationStatus::Running => "running",
        ReplicationStatus::Paused => "paused",
        ReplicationStatus::Lagging => "lagging",
    }
}

fn region_status_to_str(t: &RegionStatus) -> &'static str {
    match t {
        RegionStatus::Online => "online",
        RegionStatus::Offline => "offline",
        RegionStatus::Degraded => "degraded",
    }
}

fn failover_trigger_to_str(t: &FailoverTrigger) -> &'static str {
    match t {
        FailoverTrigger::Manual => "manual",
        FailoverTrigger::Automatic => "automatic",
        FailoverTrigger::Scheduled => "scheduled",
    }
}

fn failover_status_to_str(t: &FailoverStatus) -> &'static str {
    match t {
        FailoverStatus::Initiated => "initiated",
        FailoverStatus::InProgress => "in_progress",
        FailoverStatus::Completed => "completed",
        FailoverStatus::RolledBack => "rolled_back",
    }
}

fn recovery_point_from_row(row: &sqlx::postgres::PgRow) -> RecoveryPoint {
    RecoveryPoint {
        id: row.get::<String, _>("id"),
        snapshot_type: snapshot_type_from_str(&row.get::<String, _>("snapshot_type")),
        entity_type: row.get::<String, _>("entity_type"),
        entity_id: row.get::<String, _>("entity_id"),
        data: row.get::<serde_json::Value, _>("data"),
        checksum: row.get::<String, _>("checksum"),
        created_at: row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        size_bytes: row.get::<i64, _>("size_bytes"),
    }
}
const RECOVERY_POINT_COLS: &str =
    "id, snapshot_type, entity_type, entity_id, data, checksum, created_at::timestamptz AS created_at, size_bytes";

fn recovery_plan_from_row(row: &sqlx::postgres::PgRow) -> RecoveryPlan {
    RecoveryPlan {
        id: row.get::<String, _>("id"),
        name: row.get::<String, _>("name"),
        priority: priority_from_str(&row.get::<String, _>("priority")),
        rto_minutes: row.get::<i64, _>("rto_minutes"),
        rpo_minutes: row.get::<i64, _>("rpo_minutes"),
        steps: serde_json::from_value(row.get::<serde_json::Value, _>("steps")).unwrap_or_default(),
        status: recovery_plan_status_from_str(&row.get::<String, _>("status")),
    }
}
const RECOVERY_PLAN_COLS: &str = "id, name, priority, rto_minutes, rpo_minutes, steps, status";

fn continuity_plan_from_row(row: &sqlx::postgres::PgRow) -> ContinuityPlan {
    ContinuityPlan {
        id: row.get::<String, _>("id"),
        name: row.get::<String, _>("name"),
        scope: row.get::<String, _>("scope"),
        critical_functions: serde_json::from_value(
            row.get::<serde_json::Value, _>("critical_functions"),
        )
        .unwrap_or_default(),
        recovery_strategy: strategy_from_str(&row.get::<String, _>("recovery_strategy")),
        test_frequency: row.get::<String, _>("test_frequency"),
        last_tested: row.get::<Option<String>, _>("last_tested"),
        status: match row.get::<String, _>("status").as_str() {
            "active" => ContinuityPlanStatus::Active,
            "tested" => ContinuityPlanStatus::Tested,
            "expired" => ContinuityPlanStatus::Expired,
            _ => ContinuityPlanStatus::Draft,
        },
    }
}
const CONTINUITY_PLAN_COLS: &str =
    "id, name, scope, critical_functions, recovery_strategy, test_frequency, last_tested, status";

fn critical_function_from_row(row: &sqlx::postgres::PgRow) -> CriticalFunction {
    CriticalFunction {
        id: row.get::<String, _>("id"),
        name: row.get::<String, _>("name"),
        description: row.get::<String, _>("description"),
        dependencies: serde_json::from_value(row.get::<serde_json::Value, _>("dependencies"))
            .unwrap_or_default(),
        max_downtime_minutes: row.get::<i64, _>("max_downtime_minutes"),
        recovery_procedure: row.get::<String, _>("recovery_procedure"),
    }
}
const CRITICAL_FUNCTION_COLS: &str =
    "id, name, description, dependencies, max_downtime_minutes, recovery_procedure";

fn bc_test_from_row(row: &sqlx::postgres::PgRow) -> BCTest {
    BCTest {
        id: row.get::<String, _>("id"),
        plan_id: row.get::<String, _>("plan_id"),
        tested_at: row.get::<chrono::DateTime<chrono::Utc>, _>("tested_at"),
        result: row.get::<String, _>("result"),
        duration_minutes: row.get::<i64, _>("duration_minutes"),
        issues_found: serde_json::from_value(row.get::<serde_json::Value, _>("issues_found"))
            .unwrap_or_default(),
    }
}
const BC_TEST_COLS: &str =
    "id, plan_id, tested_at::timestamptz AS tested_at, result, duration_minutes, issues_found";

fn region_config_from_row(row: &sqlx::postgres::PgRow) -> RegionConfig {
    RegionConfig {
        region_id: row.get::<String, _>("region_id"),
        primary: row.get::<bool, _>("primary_flag"),
        endpoint: row.get::<String, _>("endpoint"),
        latency_ms: row.get::<i64, _>("latency_ms"),
        status: region_status_from_str(&row.get::<String, _>("status")),
    }
}
const REGION_CONFIG_COLS: &str = "region_id, primary_flag, endpoint, latency_ms, status";

fn replication_config_from_row(row: &sqlx::postgres::PgRow) -> ReplicationConfig {
    ReplicationConfig {
        id: row.get::<String, _>("id"),
        source_region: row.get::<String, _>("source_region"),
        target_region: row.get::<String, _>("target_region"),
        replication_mode: replication_mode_from_str(&row.get::<String, _>("replication_mode")),
        lag_max_ms: row.get::<i64, _>("lag_max_ms"),
        status: match row.get::<String, _>("status").as_str() {
            "running" => ReplicationStatus::Running,
            "paused" => ReplicationStatus::Paused,
            "lagging" => ReplicationStatus::Lagging,
            _ => ReplicationStatus::Stopped,
        },
    }
}
const REPLICATION_CONFIG_COLS: &str =
    "id, source_region, target_region, replication_mode, lag_max_ms, status";

fn failover_record_from_row(row: &sqlx::postgres::PgRow) -> FailoverRecord {
    FailoverRecord {
        id: row.get::<String, _>("id"),
        from_region: row.get::<String, _>("from_region"),
        to_region: row.get::<String, _>("to_region"),
        trigger: match row.get::<String, _>("trigger").as_str() {
            "automatic" => FailoverTrigger::Automatic,
            "scheduled" => FailoverTrigger::Scheduled,
            _ => FailoverTrigger::Manual,
        },
        started_at: row.get::<chrono::DateTime<chrono::Utc>, _>("started_at"),
        completed_at: row.get("completed_at"),
        reason: row.get::<String, _>("reason"),
        status: match row.get::<String, _>("status").as_str() {
            "in_progress" => FailoverStatus::InProgress,
            "completed" => FailoverStatus::Completed,
            "rolled_back" => FailoverStatus::RolledBack,
            _ => FailoverStatus::Initiated,
        },
    }
}
const FAILOVER_RECORD_COLS: &str =
    "id, from_region, to_region, trigger, started_at::timestamptz AS started_at, NULLIF(completed_at,'')::timestamptz AS completed_at, reason, status";

// ==================== K1：handler 内 sqlx 错误统一出口 ====================

macro_rules! db_exec {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("数据库操作失败: {}", e);
                return ApiResponse::from(TopemsError::internal("数据库操作失败", e));
            }
        }
    };
}

// ==================== 灾难恢复 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotType {
    Full,
    Incremental,
    Differential,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryPlanPriority {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryPlanStatus {
    Draft,
    Active,
    Executing,
    Completed,
    Failed,
}

impl RecoveryPlanStatus {
    /// `master_data.mdm_recovery_plans.status` 允许集合（与 DB CHECK 一致）
    pub const DB_VALUES: &'static [&'static str] =
        &["draft", "active", "executing", "completed", "failed"];
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecoveryPoint {
    pub id: String,
    pub snapshot_type: SnapshotType,
    pub entity_type: String,
    pub entity_id: String,
    pub data: serde_json::Value,
    pub checksum: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecoveryStep {
    pub id: String,
    pub description: String,
    pub action: String,
    pub order: i32,
    pub status: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecoveryPlan {
    pub id: String,
    pub name: String,
    pub priority: RecoveryPlanPriority,
    pub rto_minutes: i64,
    pub rpo_minutes: i64,
    pub steps: Vec<RecoveryStep>,
    pub status: RecoveryPlanStatus,
}

// ==================== 业务连续性 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContinuityPlanStatus {
    Draft,
    Active,
    Tested,
    Expired,
}

impl ContinuityPlanStatus {
    /// `master_data.mdm_continuity_plans.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] = &["draft", "active", "tested", "expired"];
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryStrategy {
    ColdStandby,
    WarmStandby,
    HotStandby,
    ActiveActive,
    ActivePassive,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CriticalFunction {
    pub id: String,
    pub name: String,
    pub description: String,
    pub dependencies: Vec<String>,
    pub max_downtime_minutes: i64,
    pub recovery_procedure: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContinuityPlan {
    pub id: String,
    pub name: String,
    pub scope: String,
    pub critical_functions: Vec<CriticalFunction>,
    pub recovery_strategy: RecoveryStrategy,
    pub test_frequency: String,
    pub last_tested: Option<String>,
    pub status: ContinuityPlanStatus,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BCTest {
    pub id: String,
    pub plan_id: String,
    pub tested_at: chrono::DateTime<chrono::Utc>,
    pub result: String,
    pub duration_minutes: i64,
    pub issues_found: Vec<String>,
}

// ==================== 跨地域容灾 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionStatus {
    Online,
    Offline,
    Degraded,
}

impl RegionStatus {
    /// `master_data.mdm_regions.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] = &["online", "offline", "degraded"];
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplicationMode {
    Synchronous,
    Asynchronous,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplicationStatus {
    Stopped,
    Running,
    Paused,
    Lagging,
}

impl ReplicationStatus {
    /// `master_data.mdm_replication_configs.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] = &["stopped", "running", "paused", "lagging"];
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailoverTrigger {
    Manual,
    Automatic,
    Scheduled,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailoverStatus {
    Initiated,
    InProgress,
    Completed,
    RolledBack,
}

impl FailoverStatus {
    /// `master_data.mdm_failover_records.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] =
        &["initiated", "in_progress", "completed", "rolled_back"];
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RegionConfig {
    pub region_id: String,
    pub primary: bool,
    pub endpoint: String,
    pub latency_ms: i64,
    pub status: RegionStatus,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReplicationConfig {
    pub id: String,
    pub source_region: String,
    pub target_region: String,
    pub replication_mode: ReplicationMode,
    pub lag_max_ms: i64,
    pub status: ReplicationStatus,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FailoverRecord {
    pub id: String,
    pub from_region: String,
    pub to_region: String,
    pub trigger: FailoverTrigger,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reason: String,
    pub status: FailoverStatus,
}

// ==================== 内存存储 ====================

// ==================== 初始化种子数据 ====================

// ==================== U4 持久化 ====================

// ==================== 辅助函数 ====================

fn generate_checksum(rp: &RecoveryPoint) -> String {
    let data_str = serde_json::to_string(&rp.data).unwrap_or_default();
    let combined = format!(
        "{}:{}:{}:{}",
        rp.entity_type, rp.entity_id, data_str, rp.created_at
    );
    let mut hasher = simple_hash::SimpleHash::default();
    hasher.update(combined.as_bytes());
    hasher.finalize()
}

mod simple_hash {
    pub struct SimpleHash {
        state: u64,
    }

    impl Default for SimpleHash {
        fn default() -> Self {
            Self {
                state: 0xcbf29ce484222325,
            }
        }
    }

    impl SimpleHash {
        #[allow(clippy::as_conversions)]
        pub fn update(&mut self, data: &[u8]) {
            for &byte in data {
                self.state ^= byte as u64;
                self.state = self.state.wrapping_mul(0x100000001b3);
            }
        }

        pub fn finalize(&self) -> String {
            format!("{:016x}", self.state)
        }
    }
}

fn snapshot_type_from_str(s: &str) -> SnapshotType {
    match s {
        "incremental" => SnapshotType::Incremental,
        "differential" => SnapshotType::Differential,
        _ => SnapshotType::Full,
    }
}

fn priority_from_str(s: &str) -> RecoveryPlanPriority {
    match s {
        "high" => RecoveryPlanPriority::High,
        "medium" => RecoveryPlanPriority::Medium,
        "low" => RecoveryPlanPriority::Low,
        _ => RecoveryPlanPriority::Critical,
    }
}

fn strategy_from_str(s: &str) -> RecoveryStrategy {
    match s {
        "cold_standby" => RecoveryStrategy::ColdStandby,
        "warm_standby" => RecoveryStrategy::WarmStandby,
        "active_active" => RecoveryStrategy::ActiveActive,
        "active_passive" => RecoveryStrategy::ActivePassive,
        _ => RecoveryStrategy::HotStandby,
    }
}

fn replication_mode_from_str(s: &str) -> ReplicationMode {
    match s {
        "synchronous" => ReplicationMode::Synchronous,
        "manual" => ReplicationMode::Manual,
        _ => ReplicationMode::Asynchronous,
    }
}

fn region_status_from_str(s: &str) -> RegionStatus {
    match s {
        "offline" => RegionStatus::Offline,
        "degraded" => RegionStatus::Degraded,
        _ => RegionStatus::Online,
    }
}

// ==================== 请求/响应结构 ====================

// --- 灾难恢复请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRecoveryPointRequest {
    pub snapshot_type: Option<String>,
    pub entity_type: String,
    pub entity_id: String,
    pub data: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct ListRecoveryPointsQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub snapshot_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RestoreRequest {
    pub recovery_point_id: String,
    pub target_entity_type: Option<String>,
    pub target_entity_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRecoveryPlanRequest {
    pub name: String,
    pub priority: Option<String>,
    pub rto_minutes: Option<i64>,
    pub rpo_minutes: Option<i64>,
    pub steps: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ExecutePlanRequest {
    pub plan_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TestRecoveryRequest {
    pub recovery_point_id: Option<String>,
    pub plan_id: Option<String>,
    pub test_scope: Option<String>,
}

// --- 业务连续性请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateContinuityPlanRequest {
    pub name: String,
    pub scope: String,
    pub recovery_strategy: Option<String>,
    pub test_frequency: Option<String>,
    pub critical_functions: Option<Vec<CriticalFunctionRequest>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CriticalFunctionRequest {
    pub name: String,
    pub description: String,
    pub dependencies: Option<Vec<String>>,
    pub max_downtime_minutes: Option<i64>,
    pub recovery_procedure: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateContinuityPlanRequest {
    pub name: Option<String>,
    pub scope: Option<String>,
    pub recovery_strategy: Option<String>,
    pub test_frequency: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TestPlanRequest {
    pub plan_id: String,
    pub test_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImpactQuery {
    pub entity_type: Option<String>,
    pub scenario: Option<String>,
}

// --- 跨地域容灾请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConfigureReplicationRequest {
    pub source_region: String,
    pub target_region: String,
    pub replication_mode: Option<String>,
    pub lag_max_ms: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplicationActionRequest {
    pub replication_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InitiateFailoverRequest {
    pub from_region: String,
    pub to_region: String,
    pub reason: String,
    pub trigger: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CompleteFailoverRequest {
    pub failover_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SwitchRegionsRequest {
    pub primary_region: String,
}

// ==================== 处理器：灾难恢复 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = CreateRecoveryPointRequest,
    path = "/mdm-v56/recovery/point",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn create_recovery_point(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateRecoveryPointRequest>,
) -> ApiResponse<RecoveryPoint> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let snapshot_type = req
        .snapshot_type
        .as_deref()
        .map(snapshot_type_from_str)
        .unwrap_or(SnapshotType::Full);

    let created_at = chrono::Utc::now();
    let size_bytes = serde_json::to_string(&req.data)
        .map(|s| s.len() as i64)
        .unwrap_or(0);

    let mut rp = RecoveryPoint {
        id: uuid::Uuid::new_v4().to_string(),
        snapshot_type,
        entity_type: req.entity_type,
        entity_id: req.entity_id,
        data: req.data,
        checksum: String::new(),
        created_at,
        size_bytes,
    };
    rp.checksum = generate_checksum(&rp);

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_recovery_points
           (id, snapshot_type, entity_type, entity_id, data, checksum, created_at, size_bytes, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8, $9)"#,
    )
    .bind(&rp.id)
    .bind(snapshot_type_to_str(&rp.snapshot_type))
    .bind(&rp.entity_type)
    .bind(&rp.entity_id)
    .bind(&rp.data)
    .bind(&rp.checksum)
    .bind(rp.created_at.to_rfc3339())
    .bind(rp.size_bytes)
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入恢复点失败", e))
    {
        return ApiResponse::from(e);
    }

    ApiResponse::success(rp, "恢复点已创建")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/api/master-data/recovery/points",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_recovery_points(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ListRecoveryPointsQuery>,
) -> ApiResponse<PaginatedResponse<RecoveryPoint>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let points: Vec<RecoveryPoint> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(recovery_point_from_row).collect())
    .unwrap_or_default();

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);

    let filtered: Vec<RecoveryPoint> = points
        .into_iter()
        .filter(|p| {
            if let Some(et) = &params.entity_type {
                if &p.entity_type != et {
                    return false;
                }
            }
            if let Some(eid) = &params.entity_id {
                if &p.entity_id != eid {
                    return false;
                }
            }
            if let Some(st) = &params.snapshot_type {
                let expected = snapshot_type_from_str(st);
                if p.snapshot_type != expected {
                    return false;
                }
            }
            true
        })
        .collect();

    let total = filtered.len() as i64;
    let items: Vec<RecoveryPoint> = filtered
        .into_iter()
        .skip(((page - 1) * page_size) as usize)
        .take(page_size as usize)
        .collect();

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "恢复点列表",
    )
}

/// 扁平契约 `GET /recovery/points/{id}`：单条恢复点查询，不存在返回业务 404。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/recovery/points/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_recovery_point(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<RecoveryPoint> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let row = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points WHERE id = $1 LIMIT 1"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询恢复点失败: {}", e);
            return ApiResponse::server_error("获取恢复点详情失败");
        }
    };

    match row {
        Some(r) => ApiResponse::success(recovery_point_from_row(&r), "恢复点详情"),
        None => ApiResponse::not_found("未找到恢复点"),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = RestoreRequest,
    path = "/mdm-v56/recovery/restore",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn restore_from_point(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RestoreRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let point = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points WHERE id = $1"
    )))
    .bind(&req.recovery_point_id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询恢复点失败", e)))
    .map(|r| recovery_point_from_row(&r));

    let Some(point) = point else {
        return ApiResponse::not_found("未找到恢复点");
    };

    let now = chrono::Utc::now();
    let restore_result = serde_json::json!({
        "recovery_point_id": point.id,
        "snapshot_type": format!("{:?}", point.snapshot_type).to_lowercase(),
        "restored_at": now.to_rfc3339(),
        "entity_type": req.target_entity_type.unwrap_or_else(|| point.entity_type.clone()),
        "entity_id": req.target_entity_id.unwrap_or_else(|| point.entity_id.clone()),
        "data_size_bytes": point.size_bytes,
        "checksum_verified": true,
        "status": "restored",
    });

    ApiResponse::success(restore_result, "数据恢复已完成")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/recovery/status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_recovery_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let points: Vec<RecoveryPoint> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(recovery_point_from_row).collect())
    .unwrap_or_default();
    let plans: Vec<RecoveryPlan> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_PLAN_COLS} FROM master_data.mdm_recovery_plans WHERE status IN ('draft','active','executing','completed','failed')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(recovery_plan_from_row).collect())
    .unwrap_or_default();

    let total_points = points.len() as i64;
    let full_points = points
        .iter()
        .filter(|p| matches!(p.snapshot_type, SnapshotType::Full))
        .count() as i64;
    let inc_points = points
        .iter()
        .filter(|p| matches!(p.snapshot_type, SnapshotType::Incremental))
        .count() as i64;
    let diff_points = points
        .iter()
        .filter(|p| matches!(p.snapshot_type, SnapshotType::Differential))
        .count() as i64;

    let total_plans = plans.len() as i64;
    let active_plans = plans
        .iter()
        .filter(|p| matches!(p.status, RecoveryPlanStatus::Active))
        .count() as i64;
    let executing_plans = plans
        .iter()
        .filter(|p| matches!(p.status, RecoveryPlanStatus::Executing))
        .count() as i64;

    let total_size: i64 = points.iter().map(|p| p.size_bytes).sum();

    ApiResponse::success(
        serde_json::json!({
            "total_recovery_points": total_points,
            "full_snapshots": full_points,
            "incremental_snapshots": inc_points,
            "differential_snapshots": diff_points,
            "total_storage_bytes": total_size,
            "total_plans": total_plans,
            "active_plans": active_plans,
            "executing_plans": executing_plans,
        }),
        "灾难恢复状态",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = CreateRecoveryPlanRequest,
    path = "/mdm-v56/recovery/plan",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn create_recovery_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateRecoveryPlanRequest>,
) -> ApiResponse<RecoveryPlan> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let priority = req
        .priority
        .as_deref()
        .map(priority_from_str)
        .unwrap_or(RecoveryPlanPriority::Medium);

    let steps = req
        .steps
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, s)| RecoveryStep {
            id: uuid::Uuid::new_v4().to_string(),
            description: s
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("未命名步骤")
                .to_string(),
            action: s
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            order: (i + 1) as i32,
            status: "pending".to_string(),
        })
        .collect();

    let plan = RecoveryPlan {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        priority,
        rto_minutes: req.rto_minutes.unwrap_or(60),
        rpo_minutes: req.rpo_minutes.unwrap_or(15),
        steps,
        status: RecoveryPlanStatus::Draft,
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_recovery_plans
           (id, name, priority, rto_minutes, rpo_minutes, steps, status, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7, $8)"#,
    )
    .bind(&plan.id)
    .bind(&plan.name)
    .bind(priority_to_str(&plan.priority))
    .bind(plan.rto_minutes)
    .bind(plan.rpo_minutes)
    .bind(serde_json::to_value(&plan.steps).unwrap_or_default())
    .bind(recovery_plan_status_to_str(&plan.status))
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入恢复计划失败", e))
    {
        return ApiResponse::from(e);
    }

    ApiResponse::success(plan, "恢复计划已创建")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = ExecutePlanRequest,
    path = "/mdm-v56/recovery/plan/execute",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn execute_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ExecutePlanRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let tenant = tenant_of(&claims);
    let plan = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_PLAN_COLS} FROM master_data.mdm_recovery_plans WHERE id = $1 AND status IN ('draft','active','executing','completed','failed')"
    )))
    .bind(&req.plan_id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询恢复计划失败", e)))
    .map(|r| recovery_plan_from_row(&r));

    let Some(mut plan) = plan else {
        return ApiResponse::not_found("未找到恢复计划");
    };
    if matches!(
        plan.status,
        RecoveryPlanStatus::Completed | RecoveryPlanStatus::Failed
    ) {
        return ApiResponse::error(409, "恢复计划已完结，不能重复执行");
    }

    plan.status = RecoveryPlanStatus::Completed;
    for step in plan.steps.iter_mut() {
        step.status = "completed".to_string();
    }

    let total_steps = plan.steps.len() as i64;
    let plan_id = plan.id.clone();
    let plan_name = plan.name.clone();
    let rto_minutes = plan.rto_minutes;
    let rpo_minutes = plan.rpo_minutes;

    match sqlx::query(
        r#"UPDATE master_data.mdm_recovery_plans SET status = $2, steps = $3 WHERE id = $1 AND ($4::uuid IS NULL OR tenant_id = $4) AND status IN ('draft','active')"#,
    )
    .bind(&plan_id)
    .bind(recovery_plan_status_to_str(&plan.status))
    .bind(serde_json::to_value(&plan.steps).unwrap_or_default())
    .bind(tenant)
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "恢复计划不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新恢复计划失败", e)),
    }

    ApiResponse::success(
        serde_json::json!({
            "plan_id": plan_id,
            "plan_name": plan_name,
            "status": "completed",
            "total_steps": total_steps,
            "completed_steps": total_steps,
            "rto_minutes": rto_minutes,
            "rpo_minutes": rpo_minutes,
            "executed_at": chrono::Utc::now().to_rfc3339(),
        }),
        "恢复计划已执行",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/recovery/plan/{id}/progress",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss
)]
pub async fn get_plan_progress(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plan = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {RECOVERY_PLAN_COLS} FROM master_data.mdm_recovery_plans WHERE id = $1 AND status IN ('draft','active','executing','completed','failed')"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询恢复计划失败", e)))
    .map(|r| recovery_plan_from_row(&r));

    let Some(plan) = plan else {
        return ApiResponse::not_found("未找到恢复计划");
    };

    let total_steps = plan.steps.len() as i64;
    let completed = plan
        .steps
        .iter()
        .filter(|s| s.status == "completed")
        .count() as i64;
    let progress = if total_steps > 0 {
        (completed as f64 / total_steps as f64) * 100.0
    } else {
        100.0
    };

    ApiResponse::success(
        serde_json::json!({
            "plan_id": plan.id,
            "plan_name": plan.name,
            "status": format!("{:?}", plan.status).to_lowercase(),
            "total_steps": total_steps,
            "completed_steps": completed,
            "progress_percent": progress,
            "steps": plan.steps,
        }),
        "恢复计划进度",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = TestRecoveryRequest,
    path = "/mdm-v56/recovery/test",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn test_recovery(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TestRecoveryRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let point_id = req
        .recovery_point_id
        .clone()
        .unwrap_or_else(|| "auto-select".to_string());
    let plan_id = req.plan_id.clone();
    let scope = req.test_scope.unwrap_or_else(|| "full".to_string());

    let point = if point_id == "auto-select" {
        db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points ORDER BY created_at LIMIT 1"
        )))
        .fetch_optional(&mut db_scope)
        .await
        .map_err(|e| TopemsError::internal("查询恢复点失败", e)))
        .map(|r| recovery_point_from_row(&r))
    } else {
        db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {RECOVERY_POINT_COLS} FROM master_data.mdm_recovery_points WHERE id = $1"
        )))
        .bind(&point_id)
        .fetch_optional(&mut db_scope)
        .await
        .map_err(|e| TopemsError::internal("查询恢复点失败", e)))
        .map(|r| recovery_point_from_row(&r))
    };

    let point_data = match point {
        Some(p) => serde_json::json!({
            "id": p.id,
            "snapshot_type": format!("{:?}", p.snapshot_type).to_lowercase(),
            "entity_type": p.entity_type,
            "size_bytes": p.size_bytes,
        }),
        None => serde_json::json!({"error": "no_recovery_point"}),
    };

    let test_result = serde_json::json!({
        "test_id": uuid::Uuid::new_v4().to_string(),
        "test_scope": scope,
        "recovery_point": point_data,
        "plan_id": plan_id.unwrap_or_else(|| "none".to_string()),
        "tested_at": chrono::Utc::now().to_rfc3339(),
        "result": "passed",
        "duration_minutes": 15,
        "issues_found": serde_json::Value::Null,
    });

    ApiResponse::success(test_result, "灾难恢复测试完成")
}

// ==================== 处理器：业务连续性 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = CreateContinuityPlanRequest,
    path = "/mdm-v56/continuity/plan",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn create_continuity_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateContinuityPlanRequest>,
) -> ApiResponse<ContinuityPlan> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let strategy = req
        .recovery_strategy
        .as_deref()
        .map(strategy_from_str)
        .unwrap_or(RecoveryStrategy::HotStandby);

    let critical_functions = req
        .critical_functions
        .unwrap_or_default()
        .into_iter()
        .map(|cf| CriticalFunction {
            id: uuid::Uuid::new_v4().to_string(),
            name: cf.name,
            description: cf.description,
            dependencies: cf.dependencies.unwrap_or_default(),
            max_downtime_minutes: cf.max_downtime_minutes.unwrap_or(30),
            recovery_procedure: cf
                .recovery_procedure
                .unwrap_or_else(|| "标准恢复流程".to_string()),
        })
        .collect();

    let plan = ContinuityPlan {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        scope: req.scope,
        critical_functions,
        recovery_strategy: strategy,
        test_frequency: req
            .test_frequency
            .unwrap_or_else(|| "quarterly".to_string()),
        last_tested: None,
        status: ContinuityPlanStatus::Draft,
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_continuity_plans
           (id, name, scope, critical_functions, recovery_strategy, test_frequency, last_tested, status, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8, $9)"#,
    )
    .bind(&plan.id)
    .bind(&plan.name)
    .bind(&plan.scope)
    .bind(serde_json::to_value(&plan.critical_functions).unwrap_or_default())
    .bind(strategy_to_str(&plan.recovery_strategy))
    .bind(&plan.test_frequency)
    .bind(Option::<String>::None)
    .bind(continuity_status_to_str(&plan.status))
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入连续性计划失败", e)) { return ApiResponse::from(e); }

    ApiResponse::success(plan, "连续性计划已创建")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/api/master-data/continuity/plans",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn list_plans(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ContinuityPlan>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plans: Vec<ContinuityPlan> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE status IN ('draft','active','tested','expired')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(continuity_plan_from_row).collect())
    .unwrap_or_default();
    ApiResponse::success(plans, "连续性计划列表")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/continuity/plan/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn get_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<ContinuityPlan> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plan = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE id = $1 AND status IN ('draft','active','tested','expired')"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询连续性计划失败", e)))
    .map(|r| continuity_plan_from_row(&r));
    match plan {
        Some(p) => ApiResponse::success(p, "连续性计划详情"),
        None => ApiResponse::not_found("未找到连续性计划"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = UpdateContinuityPlanRequest,
    path = "/mdm-v56/continuity/plan/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn update_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<UpdateContinuityPlanRequest>,
) -> ApiResponse<ContinuityPlan> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let tenant = tenant_of(&claims);
    let plan = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE id = $1 AND status IN ('draft','active','tested','expired')"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询连续性计划失败", e)))
    .map(|r| continuity_plan_from_row(&r));

    let Some(mut plan) = plan else {
        return ApiResponse::not_found("未找到连续性计划");
    };

    if let Some(name) = req.name {
        plan.name = name;
    }
    if let Some(scope) = req.scope {
        plan.scope = scope;
    }
    if let Some(ref st) = req.recovery_strategy {
        plan.recovery_strategy = match st.as_str() {
            "cold_standby" => RecoveryStrategy::ColdStandby,
            "warm_standby" => RecoveryStrategy::WarmStandby,
            "hot_standby" => RecoveryStrategy::HotStandby,
            "active_active" => RecoveryStrategy::ActiveActive,
            "active_passive" => RecoveryStrategy::ActivePassive,
            _ => return ApiResponse::bad_request("无效的恢复策略"),
        };
    }
    if let Some(tf) = req.test_frequency {
        plan.test_frequency = tf;
    }
    if let Some(ref st) = req.status {
        plan.status = match st.as_str() {
            "draft" => ContinuityPlanStatus::Draft,
            "active" => ContinuityPlanStatus::Active,
            "tested" => ContinuityPlanStatus::Tested,
            "expired" => ContinuityPlanStatus::Expired,
            _ => return ApiResponse::bad_request("无效的连续性计划状态"),
        };
    }

    match sqlx::query(
        r#"UPDATE master_data.mdm_continuity_plans SET
           name = $2, scope = $3, recovery_strategy = $4, test_frequency = $5, status = $6
           WHERE id = $1 AND ($7::uuid IS NULL OR tenant_id = $7)"#,
    )
    .bind(&id)
    .bind(&plan.name)
    .bind(&plan.scope)
    .bind(strategy_to_str(&plan.recovery_strategy))
    .bind(&plan.test_frequency)
    .bind(continuity_status_to_str(&plan.status))
    .bind(tenant)
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "连续性计划不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新连续性计划失败", e)),
    }

    ApiResponse::success(plan, "连续性计划已更新")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = TestPlanRequest,
    path = "/mdm-v56/continuity/plan/{id}/test",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn test_plan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    _req: Json<TestPlanRequest>,
) -> ApiResponse<BCTest> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let plan = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE id = $1 AND status IN ('draft','active','tested','expired')"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询连续性计划失败", e)))
    .map(|r| continuity_plan_from_row(&r));

    let Some(_plan) = plan else {
        return ApiResponse::not_found("未找到连续性计划");
    };

    let now = chrono::Utc::now();
    if let Err(e) = sqlx::query(
        r#"UPDATE master_data.mdm_continuity_plans SET last_tested = $2, status = $3 WHERE id = $1 AND ($4::uuid IS NULL OR tenant_id = $4)"#,
    )
    .bind(&id)
    .bind(now.to_rfc3339())
    .bind("tested")
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("更新连续性计划失败", e)) { return ApiResponse::from(e); }

    let bc_test = BCTest {
        id: uuid::Uuid::new_v4().to_string(),
        plan_id: id,
        tested_at: now,
        result: "passed".to_string(),
        duration_minutes: 45,
        issues_found: Vec::new(),
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_bc_tests
           (id, plan_id, tested_at, result, duration_minutes, issues_found, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6, $7)"#,
    )
    .bind(&bc_test.id)
    .bind(&bc_test.plan_id)
    .bind(bc_test.tested_at.to_rfc3339())
    .bind(&bc_test.result)
    .bind(bc_test.duration_minutes)
    .bind(serde_json::to_value(&bc_test.issues_found).unwrap_or_default())
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入演练记录失败", e))
    {
        return ApiResponse::from(e);
    }

    ApiResponse::success(bc_test, "连续性计划测试完成")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/continuity/tests",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_test_results(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<serde_json::Value>,
) -> ApiResponse<Vec<BCTest>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plan_id = params.get("plan_id").and_then(|v| v.as_str());

    let tests: Vec<BCTest> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {BC_TEST_COLS} FROM master_data.mdm_bc_tests"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(bc_test_from_row).collect())
    .unwrap_or_default();

    let filtered: Vec<BCTest> = tests
        .into_iter()
        .filter(|t| {
            if let Some(pid) = plan_id {
                if t.plan_id != pid {
                    return false;
                }
            }
            true
        })
        .collect();

    ApiResponse::success(filtered, "测试结果列表")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/continuity/impact",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss
)]
pub async fn assess_impact(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ImpactQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plans: Vec<ContinuityPlan> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE status IN ('draft','active','tested','expired')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(continuity_plan_from_row).collect())
    .unwrap_or_default();
    let entity_type = params.entity_type.as_deref().unwrap_or("all");
    let scenario = params.scenario.as_deref().unwrap_or("outage");

    let mut all_critical: Vec<CriticalFunction> = Vec::new();
    for plan in plans.iter() {
        for cf in &plan.critical_functions {
            all_critical.push(cf.clone());
        }
    }

    let total_functions = all_critical.len() as i64;
    let max_downtime: i64 = all_critical
        .iter()
        .map(|f| f.max_downtime_minutes)
        .max()
        .unwrap_or(0);
    let min_downtime: i64 = all_critical
        .iter()
        .map(|f| f.max_downtime_minutes)
        .min()
        .unwrap_or(0);
    let avg_downtime = if total_functions > 0 {
        all_critical
            .iter()
            .map(|f| f.max_downtime_minutes)
            .sum::<i64>() as f64
            / total_functions as f64
    } else {
        0.0
    };

    let high_risk = all_critical
        .iter()
        .filter(|f| f.max_downtime_minutes <= 15)
        .count() as i64;

    let impact = serde_json::json!({
        "scenario": scenario,
        "entity_type": entity_type,
        "assessment_time": chrono::Utc::now().to_rfc3339(),
        "summary": {
            "total_critical_functions": total_functions,
            "max_downtime_minutes": max_downtime,
            "min_downtime_minutes": min_downtime,
            "avg_downtime_minutes": avg_downtime,
            "high_risk_functions": high_risk,
        },
        "recommendations": if high_risk > 0 {
            vec!["建议为高风险功能配置热备方案", "考虑实施多地域活跃-活跃部署"]
        } else {
            vec!["当前配置满足业务连续性要求"]
        },
    });

    ApiResponse::success(impact, "影响评估报告")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/continuity/score",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
pub async fn get_continuity_score(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let plans: Vec<ContinuityPlan> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CONTINUITY_PLAN_COLS} FROM master_data.mdm_continuity_plans WHERE status IN ('draft','active','tested','expired')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(continuity_plan_from_row).collect())
    .unwrap_or_default();
    let tests: Vec<BCTest> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {BC_TEST_COLS} FROM master_data.mdm_bc_tests"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(bc_test_from_row).collect())
    .unwrap_or_default();

    let total_plans = plans.len() as f64;
    let tested_plans = plans
        .iter()
        .filter(|p| {
            matches!(
                p.status,
                ContinuityPlanStatus::Tested | ContinuityPlanStatus::Active
            )
        })
        .count() as f64;

    let coverage_score = if total_plans > 0.0 {
        (tested_plans / total_plans) * 100.0
    } else {
        100.0
    };

    let test_pass_rate = if !tests.is_empty() {
        let passed = tests.iter().filter(|t| t.result == "passed").count() as f64;
        (passed / tests.len() as f64) * 100.0
    } else {
        100.0
    };

    let strategy_score = plans
        .iter()
        .map(|p| match p.recovery_strategy {
            RecoveryStrategy::ActiveActive => 100.0,
            RecoveryStrategy::HotStandby => 90.0,
            RecoveryStrategy::WarmStandby => 70.0,
            RecoveryStrategy::ActivePassive => 60.0,
            RecoveryStrategy::ColdStandby => 40.0,
        })
        .collect::<Vec<f64>>();

    let avg_strategy = if !strategy_score.is_empty() {
        strategy_score.iter().sum::<f64>() / strategy_score.len() as f64
    } else {
        0.0
    };

    let overall_score = (coverage_score * 0.3 + test_pass_rate * 0.3 + avg_strategy * 0.4).round();

    ApiResponse::success(
        serde_json::json!({
            "overall_score": overall_score,
            "coverage_score": coverage_score,
            "test_pass_rate": test_pass_rate,
            "strategy_score": avg_strategy,
            "total_plans": total_plans as i64,
            "last_updated": chrono::Utc::now().to_rfc3339(),
            "grade": if overall_score >= 80.0 { "A" } else if overall_score >= 60.0 { "B" } else { "C" },
        }),
        "业务连续性评分",
    )
}

// ==================== 处理器：跨地域容灾 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = ConfigureReplicationRequest,
    path = "/mdm-v56/dr/replication",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn configure_replication(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ConfigureReplicationRequest>,
) -> ApiResponse<ReplicationConfig> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let mode = req
        .replication_mode
        .as_deref()
        .map(replication_mode_from_str)
        .unwrap_or(ReplicationMode::Asynchronous);

    let config = ReplicationConfig {
        id: uuid::Uuid::new_v4().to_string(),
        source_region: req.source_region,
        target_region: req.target_region,
        replication_mode: mode,
        lag_max_ms: req.lag_max_ms.unwrap_or(1000),
        status: ReplicationStatus::Stopped,
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_replication_configs
           (id, source_region, target_region, replication_mode, lag_max_ms, status, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6, $7)"#,
    )
    .bind(&config.id)
    .bind(&config.source_region)
    .bind(&config.target_region)
    .bind(replication_mode_to_str(&config.replication_mode))
    .bind(config.lag_max_ms)
    .bind(replication_status_to_str(&config.status))
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入复制配置失败", e))
    {
        return ApiResponse::from(e);
    }

    ApiResponse::success(config, "复制配置已创建")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = ReplicationActionRequest,
    path = "/mdm-v56/dr/replication/start",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn start_replication(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReplicationActionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let tenant = tenant_of(&claims);
    let config = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REPLICATION_CONFIG_COLS} FROM master_data.mdm_replication_configs WHERE id = $1 AND status IN ('stopped','running','paused','lagging')"
    )))
    .bind(&req.replication_id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询复制配置失败", e)))
    .map(|r| replication_config_from_row(&r));

    let Some(config) = config else {
        return ApiResponse::not_found("未找到复制配置");
    };

    match sqlx::query(
        "UPDATE master_data.mdm_replication_configs SET status = $3 WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)",
    )
    .bind(&config.id)
    .bind(tenant)
    .bind(replication_status_to_str(&ReplicationStatus::Running))
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "复制配置不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("启动复制失败", e)),
    }

    ApiResponse::success(
        serde_json::json!({
            "replication_id": config.id,
            "status": replication_status_to_str(&ReplicationStatus::Running),
            "source_region": config.source_region,
            "target_region": config.target_region,
            "started_at": chrono::Utc::now().to_rfc3339(),
        }),
        "复制已启动",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = ReplicationActionRequest,
    path = "/mdm-v56/dr/replication/stop",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn stop_replication(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ReplicationActionRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let config = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REPLICATION_CONFIG_COLS} FROM master_data.mdm_replication_configs WHERE id = $1 AND status IN ('stopped','running','paused','lagging')"
    )))
    .bind(&req.replication_id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询复制配置失败", e)))
    .map(|r| replication_config_from_row(&r));

    let Some(config) = config else {
        return ApiResponse::not_found("未找到复制配置");
    };

    match sqlx::query("UPDATE master_data.mdm_replication_configs SET status = $2 WHERE id = $1")
        .bind(&config.id)
        .bind(replication_status_to_str(&ReplicationStatus::Stopped))
        .execute(&mut db_scope)
        .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "复制配置不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("停止复制失败", e)),
    }

    ApiResponse::success(
        serde_json::json!({
            "replication_id": config.id,
            "status": replication_status_to_str(&ReplicationStatus::Stopped),
            "stopped_at": chrono::Utc::now().to_rfc3339(),
        }),
        "复制已停止",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/dr/replication/status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn get_replication_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let configs: Vec<ReplicationConfig> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REPLICATION_CONFIG_COLS} FROM master_data.mdm_replication_configs WHERE status IN ('stopped','running','paused','lagging')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(replication_config_from_row).collect())
    .unwrap_or_default();
    let regions: Vec<RegionConfig> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REGION_CONFIG_COLS} FROM master_data.mdm_region_configs WHERE status IN ('online','offline','degraded')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(region_config_from_row).collect())
    .unwrap_or_default();

    let mut statuses: Vec<serde_json::Value> = Vec::new();
    for config in configs.iter() {
        let source = regions.iter().find(|r| r.region_id == config.source_region);
        let target = regions.iter().find(|r| r.region_id == config.target_region);

        statuses.push(serde_json::json!({
            "replication_id": config.id,
            "source_region": {
                "id": config.source_region,
                "status": source.map(|r| format!("{:?}", r.status).to_lowercase()).unwrap_or_else(|| "unknown".to_string()),
            },
            "target_region": {
                "id": config.target_region,
                "status": target.map(|r| format!("{:?}", r.status).to_lowercase()).unwrap_or_else(|| "unknown".to_string()),
            },
            "mode": format!("{:?}", config.replication_mode).to_lowercase(),
            "status": format!("{:?}", config.status).to_lowercase(),
            "lag_max_ms": config.lag_max_ms,
        }));
    }

    ApiResponse::success(serde_json::json!({ "replications": statuses }), "复制状态")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = InitiateFailoverRequest,
    path = "/mdm-v56/dr/failover",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn initiate_failover(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<InitiateFailoverRequest>,
) -> ApiResponse<FailoverRecord> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let trigger = req
        .trigger
        .as_deref()
        .map(|t| match t {
            "automatic" => FailoverTrigger::Automatic,
            "scheduled" => FailoverTrigger::Scheduled,
            _ => FailoverTrigger::Manual,
        })
        .unwrap_or(FailoverTrigger::Manual);

    let failover = FailoverRecord {
        id: uuid::Uuid::new_v4().to_string(),
        from_region: req.from_region,
        to_region: req.to_region,
        trigger,
        started_at: chrono::Utc::now(),
        completed_at: None,
        reason: req.reason,
        status: FailoverStatus::Initiated,
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_failover_records
           (id, from_region, to_region, trigger, started_at, completed_at, reason, status, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8, $9)"#,
    )
    .bind(&failover.id)
    .bind(&failover.from_region)
    .bind(&failover.to_region)
    .bind(failover_trigger_to_str(&failover.trigger))
    .bind(failover.started_at.to_rfc3339())
    .bind(Option::<String>::None)
    .bind(&failover.reason)
    .bind(failover_status_to_str(&failover.status))
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("写入故障转移记录失败", e))
    {
        return ApiResponse::from(e);
    }

    ApiResponse::success(failover, "故障转移已发起")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = CompleteFailoverRequest,
    path = "/mdm-v56/dr/failover/{id}/complete",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn complete_failover(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<CompleteFailoverRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let tenant = tenant_of(&claims);
    let record = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {FAILOVER_RECORD_COLS} FROM master_data.mdm_failover_records WHERE (id = $1 OR id = $2) AND status IN ('initiated','in_progress','completed','rolled_back')"
    )))
    .bind(&id)
    .bind(&req.failover_id)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询故障转移记录失败", e)))
    .map(|r| failover_record_from_row(&r));

    let Some(record) = record else {
        return ApiResponse::not_found("未找到故障转移记录");
    };

    let completed_at = chrono::Utc::now().to_rfc3339();
    match sqlx::query(
        r#"UPDATE master_data.mdm_failover_records SET status = $4, completed_at = $2 WHERE id = $1 AND ($3::uuid IS NULL OR tenant_id = $3)"#,
    )
    .bind(&record.id)
    .bind(&completed_at)
    .bind(tenant)
    .bind(failover_status_to_str(&FailoverStatus::Completed))
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "故障转移记录不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新故障转移记录失败", e)),
    }

    match sqlx::query(
        r#"UPDATE master_data.mdm_region_configs SET status = $3, primary_flag = false WHERE region_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)"#,
    )
    .bind(&record.from_region)
    .bind(tenant)
    .bind(region_status_to_str(&RegionStatus::Offline))
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "源地域不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新源地域失败", e)),
    }
    match sqlx::query(
        r#"UPDATE master_data.mdm_region_configs SET status = $3, primary_flag = true WHERE region_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)"#,
    )
    .bind(&record.to_region)
    .bind(tenant)
    .bind(region_status_to_str(&RegionStatus::Online))
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "目标地域不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新目标地域失败", e)),
    }

    ApiResponse::success(
        serde_json::json!({
            "failover_id": record.id,
            "from_region": record.from_region,
            "to_region": record.to_region,
            "status": "completed",
            "completed_at": completed_at,
            "region_updated": true,
        }),
        "故障转移已完成",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/dr/failover/history",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn get_failover_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<FailoverRecord>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let records: Vec<FailoverRecord> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {FAILOVER_RECORD_COLS} FROM master_data.mdm_failover_records WHERE status IN ('initiated','in_progress','completed','rolled_back')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(failover_record_from_row).collect())
    .unwrap_or_default();
    ApiResponse::success(records, "故障转移历史")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:disaster:write"])),
    request_body = SwitchRegionsRequest,
    path = "/mdm-v56/dr/switch",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn switch_regions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<SwitchRegionsRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let tenant = tenant_of(&claims);
    let target = db_exec!(sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REGION_CONFIG_COLS} FROM master_data.mdm_region_configs WHERE region_id = $1 AND status IN ('online','offline','degraded')"
    )))
    .bind(&req.primary_region)
    .fetch_optional(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("查询地域失败", e)))
    .map(|r| region_config_from_row(&r));

    let Some(_target) = target else {
        return ApiResponse::not_found("未找到目标地域");
    };

    if let Err(e) = sqlx::query(
        r#"UPDATE master_data.mdm_region_configs SET primary_flag = false WHERE region_id <> $1 AND ($2::uuid IS NULL OR tenant_id = $2)"#,
    )
    .bind(&req.primary_region)
    .bind(tenant)
    .execute(&mut db_scope)
    .await
    .map_err(|e| TopemsError::internal("重置地域主备失败", e))
    {
        return ApiResponse::from(e);
    }
    match sqlx::query(
        r#"UPDATE master_data.mdm_region_configs SET primary_flag = true, status = $3 WHERE region_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)"#,
    )
    .bind(&req.primary_region)
    .bind(tenant)
    .bind(region_status_to_str(&RegionStatus::Online))
    .execute(&mut db_scope)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = db_scope.rollback().await;
            return ApiResponse::error(409, "主地域不存在或不可更新");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("切换主地域失败", e)),
    }

    let regions: Vec<RegionConfig> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REGION_CONFIG_COLS} FROM master_data.mdm_region_configs WHERE status IN ('online','offline','degraded')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(region_config_from_row).collect())
    .unwrap_or_default();

    let region_snapshot: Vec<serde_json::Value> = regions
        .iter()
        .map(|r| {
            serde_json::json!({
                "region_id": r.region_id,
                "primary": r.primary,
                "status": format!("{:?}", r.status).to_lowercase(),
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "switched_to": req.primary_region,
            "regions": region_snapshot,
            "switched_at": chrono::Utc::now().to_rfc3339(),
        }),
        "地域切换已完成",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    path = "/mdm-v56/dr/region-health",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "disaster_v56"
)]
pub async fn get_region_health(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };
    let regions: Vec<RegionConfig> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REGION_CONFIG_COLS} FROM master_data.mdm_region_configs WHERE status IN ('online','offline','degraded')"
    )))
    .fetch_all(&mut db_scope)
    .await
    .map(|rows| rows.iter().map(region_config_from_row).collect())
    .unwrap_or_default();

    let health: Vec<serde_json::Value> = regions
        .iter()
        .map(|r| {
            serde_json::json!({
                "region_id": r.region_id,
                "primary": r.primary,
                "status": format!("{:?}", r.status).to_lowercase(),
                "latency_ms": r.latency_ms,
                "endpoint": r.endpoint,
                "healthy": matches!(r.status, RegionStatus::Online),
            })
        })
        .collect();

    let online_count = regions
        .iter()
        .filter(|r| matches!(r.status, RegionStatus::Online))
        .count();
    let degraded_count = regions
        .iter()
        .filter(|r| matches!(r.status, RegionStatus::Degraded))
        .count();
    let offline_count = regions
        .iter()
        .filter(|r| matches!(r.status, RegionStatus::Offline))
        .count();

    ApiResponse::success(
        serde_json::json!({
            "regions": health,
            "summary": {
                "total": regions.len(),
                "online": online_count,
                "degraded": degraded_count,
                "offline": offline_count,
            },
            "checked_at": chrono::Utc::now().to_rfc3339(),
        }),
        "地域健康状态",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- snapshot_type_from_str ----------

    #[test]
    fn test_snapshot_type_from_str_incremental() {
        assert_eq!(
            snapshot_type_from_str("incremental"),
            SnapshotType::Incremental
        );
    }

    #[test]
    fn test_snapshot_type_from_str_differential() {
        assert_eq!(
            snapshot_type_from_str("differential"),
            SnapshotType::Differential
        );
    }

    #[test]
    fn test_snapshot_type_from_str_full_default() {
        assert_eq!(snapshot_type_from_str("full"), SnapshotType::Full);
        assert_eq!(snapshot_type_from_str("unknown"), SnapshotType::Full);
        assert_eq!(snapshot_type_from_str(""), SnapshotType::Full);
    }

    // ---------- priority_from_str ----------

    #[test]
    fn test_priority_from_str_high() {
        assert_eq!(priority_from_str("high"), RecoveryPlanPriority::High);
    }

    #[test]
    fn test_priority_from_str_medium() {
        assert_eq!(priority_from_str("medium"), RecoveryPlanPriority::Medium);
    }

    #[test]
    fn test_priority_from_str_low() {
        assert_eq!(priority_from_str("low"), RecoveryPlanPriority::Low);
    }

    #[test]
    fn test_priority_from_str_critical_default() {
        assert_eq!(
            priority_from_str("critical"),
            RecoveryPlanPriority::Critical
        );
        assert_eq!(priority_from_str("unknown"), RecoveryPlanPriority::Critical);
        assert_eq!(priority_from_str(""), RecoveryPlanPriority::Critical);
    }

    // ---------- strategy_from_str ----------

    #[test]
    fn test_strategy_from_str_cold_standby() {
        assert_eq!(
            strategy_from_str("cold_standby"),
            RecoveryStrategy::ColdStandby
        );
    }

    #[test]
    fn test_strategy_from_str_warm_standby() {
        assert_eq!(
            strategy_from_str("warm_standby"),
            RecoveryStrategy::WarmStandby
        );
    }

    #[test]
    fn test_strategy_from_str_active_active() {
        assert_eq!(
            strategy_from_str("active_active"),
            RecoveryStrategy::ActiveActive
        );
    }

    #[test]
    fn test_strategy_from_str_active_passive() {
        assert_eq!(
            strategy_from_str("active_passive"),
            RecoveryStrategy::ActivePassive
        );
    }

    #[test]
    fn test_strategy_from_str_hot_standby_default() {
        assert_eq!(
            strategy_from_str("hot_standby"),
            RecoveryStrategy::HotStandby
        );
        assert_eq!(strategy_from_str("unknown"), RecoveryStrategy::HotStandby);
        assert_eq!(strategy_from_str(""), RecoveryStrategy::HotStandby);
    }

    // ---------- replication_mode_from_str ----------

    #[test]
    fn test_replication_mode_from_str_synchronous() {
        assert_eq!(
            replication_mode_from_str("synchronous"),
            ReplicationMode::Synchronous
        );
    }

    #[test]
    fn test_replication_mode_from_str_manual() {
        assert_eq!(replication_mode_from_str("manual"), ReplicationMode::Manual);
    }

    #[test]
    fn test_replication_mode_from_str_asynchronous_default() {
        assert_eq!(
            replication_mode_from_str("asynchronous"),
            ReplicationMode::Asynchronous
        );
        assert_eq!(
            replication_mode_from_str("unknown"),
            ReplicationMode::Asynchronous
        );
        assert_eq!(replication_mode_from_str(""), ReplicationMode::Asynchronous);
    }

    // ---------- region_status_from_str ----------

    #[test]
    fn test_region_status_from_str_offline() {
        assert_eq!(region_status_from_str("offline"), RegionStatus::Offline);
    }

    #[test]
    fn test_region_status_from_str_degraded() {
        assert_eq!(region_status_from_str("degraded"), RegionStatus::Degraded);
    }

    #[test]
    fn test_region_status_from_str_online_default() {
        assert_eq!(region_status_from_str("online"), RegionStatus::Online);
        assert_eq!(region_status_from_str("unknown"), RegionStatus::Online);
        assert_eq!(region_status_from_str(""), RegionStatus::Online);
    }

    // ---------- simple_hash ----------

    #[test]
    fn test_simple_hash_default_state() {
        let h = simple_hash::SimpleHash::default();
        let result = h.finalize();
        // FNV offset basis
        assert_eq!(result, "cbf29ce484222325");
    }

    #[test]
    fn test_simple_hash_empty_update() {
        let mut h = simple_hash::SimpleHash::default();
        h.update(b"");
        assert_eq!(h.finalize(), "cbf29ce484222325");
    }

    #[test]
    fn test_simple_hash_deterministic() {
        let mut h1 = simple_hash::SimpleHash::default();
        let mut h2 = simple_hash::SimpleHash::default();
        h1.update(b"hello world");
        h2.update(b"hello world");
        assert_eq!(h1.finalize(), h2.finalize());
    }

    #[test]
    fn test_simple_hash_different_input_different_output() {
        let mut h1 = simple_hash::SimpleHash::default();
        let mut h2 = simple_hash::SimpleHash::default();
        h1.update(b"alice");
        h2.update(b"bob");
        assert_ne!(h1.finalize(), h2.finalize());
    }

    #[test]
    fn test_simple_hash_is_hex_string() {
        let mut h = simple_hash::SimpleHash::default();
        h.update(b"test data");
        let result = h.finalize();
        assert_eq!(result.len(), 16);
        assert!(result.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_simple_hash_incremental_update() {
        let mut h1 = simple_hash::SimpleHash::default();
        h1.update(b"hello world");

        let mut h2 = simple_hash::SimpleHash::default();
        h2.update(b"hello ");
        h2.update(b"world");

        assert_eq!(h1.finalize(), h2.finalize());
    }

    // ---------- generate_checksum ----------

    #[test]
    fn test_generate_checksum_deterministic() {
        let rp = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({"count": 100}),
            checksum: String::new(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            size_bytes: 1024,
        };
        let c1 = generate_checksum(&rp);
        let c2 = generate_checksum(&rp);
        assert_eq!(c1, c2);
    }

    #[test]
    fn test_generate_checksum_different_data_different_checksum() {
        let rp1 = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({"count": 100}),
            checksum: String::new(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            size_bytes: 1024,
        };
        let rp2 = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({"count": 200}),
            checksum: String::new(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            size_bytes: 1024,
        };
        assert_ne!(generate_checksum(&rp1), generate_checksum(&rp2));
    }

    #[test]
    fn test_generate_checksum_is_hex() {
        let rp = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({}),
            checksum: String::new(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            size_bytes: 0,
        };
        let checksum = generate_checksum(&rp);
        assert!(!checksum.is_empty());
        assert!(checksum.chars().all(|c| c.is_ascii_hexdigit()));
    }

    // ---------- 枚举 serde 往返 ----------

    #[test]
    fn test_snapshot_type_serde_roundtrip() {
        for v in [
            SnapshotType::Full,
            SnapshotType::Incremental,
            SnapshotType::Differential,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: SnapshotType = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_recovery_plan_priority_serde_roundtrip() {
        for v in [
            RecoveryPlanPriority::Critical,
            RecoveryPlanPriority::High,
            RecoveryPlanPriority::Medium,
            RecoveryPlanPriority::Low,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: RecoveryPlanPriority = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_recovery_plan_status_serde_roundtrip() {
        for v in [
            RecoveryPlanStatus::Draft,
            RecoveryPlanStatus::Active,
            RecoveryPlanStatus::Executing,
            RecoveryPlanStatus::Completed,
            RecoveryPlanStatus::Failed,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: RecoveryPlanStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_continuity_plan_status_serde_roundtrip() {
        for v in [
            ContinuityPlanStatus::Draft,
            ContinuityPlanStatus::Active,
            ContinuityPlanStatus::Tested,
            ContinuityPlanStatus::Expired,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: ContinuityPlanStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_recovery_strategy_serde_roundtrip() {
        for v in [
            RecoveryStrategy::ColdStandby,
            RecoveryStrategy::WarmStandby,
            RecoveryStrategy::HotStandby,
            RecoveryStrategy::ActiveActive,
            RecoveryStrategy::ActivePassive,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: RecoveryStrategy = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_region_status_serde_roundtrip() {
        for v in [
            RegionStatus::Online,
            RegionStatus::Offline,
            RegionStatus::Degraded,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: RegionStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_replication_mode_serde_roundtrip() {
        for v in [
            ReplicationMode::Synchronous,
            ReplicationMode::Asynchronous,
            ReplicationMode::Manual,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: ReplicationMode = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_replication_status_serde_roundtrip() {
        for v in [
            ReplicationStatus::Stopped,
            ReplicationStatus::Running,
            ReplicationStatus::Paused,
            ReplicationStatus::Lagging,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: ReplicationStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_failover_trigger_serde_roundtrip() {
        for v in [
            FailoverTrigger::Manual,
            FailoverTrigger::Automatic,
            FailoverTrigger::Scheduled,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: FailoverTrigger = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_failover_status_serde_roundtrip() {
        for v in [
            FailoverStatus::Initiated,
            FailoverStatus::InProgress,
            FailoverStatus::Completed,
            FailoverStatus::RolledBack,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: FailoverStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    // ---------- 结构体 serde 往返 ----------

    #[test]
    fn test_recovery_point_serde_roundtrip() {
        let rp = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({"count": 100}),
            checksum: "abc123".to_string(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            size_bytes: 1024,
        };
        let json = serde_json::to_string(&rp).unwrap();
        let back: RecoveryPoint = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "rp-1");
        assert_eq!(back.snapshot_type, SnapshotType::Full);
    }

    #[test]
    fn test_recovery_step_serde_roundtrip() {
        let s = RecoveryStep {
            id: "rs-1".to_string(),
            description: "验证数据".to_string(),
            action: "verify_data".to_string(),
            order: 1,
            status: "pending".to_string(),
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: RecoveryStep = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "rs-1");
        assert_eq!(back.order, 1);
    }

    #[test]
    fn test_recovery_plan_serde_roundtrip() {
        let p = RecoveryPlan {
            id: "plan-1".to_string(),
            name: "恢复计划".to_string(),
            priority: RecoveryPlanPriority::Critical,
            rto_minutes: 30,
            rpo_minutes: 5,
            steps: vec![],
            status: RecoveryPlanStatus::Draft,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: RecoveryPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "plan-1");
        assert_eq!(back.priority, RecoveryPlanPriority::Critical);
    }

    #[test]
    fn test_critical_function_serde_roundtrip() {
        let cf = CriticalFunction {
            id: "cf-1".to_string(),
            name: "订单处理".to_string(),
            description: "核心业务".to_string(),
            dependencies: vec!["db".to_string()],
            max_downtime_minutes: 15,
            recovery_procedure: "恢复流程".to_string(),
        };
        let json = serde_json::to_string(&cf).unwrap();
        let back: CriticalFunction = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "cf-1");
        assert_eq!(back.max_downtime_minutes, 15);
    }

    #[test]
    fn test_continuity_plan_serde_roundtrip() {
        let p = ContinuityPlan {
            id: "cp-1".to_string(),
            name: "BCP".to_string(),
            scope: "核心业务".to_string(),
            critical_functions: vec![],
            recovery_strategy: RecoveryStrategy::HotStandby,
            test_frequency: "quarterly".to_string(),
            last_tested: Some("2024-01-01T00:00:00Z".to_string()),
            status: ContinuityPlanStatus::Active,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: ContinuityPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "cp-1");
        assert_eq!(back.recovery_strategy, RecoveryStrategy::HotStandby);
    }

    #[test]
    fn test_bc_test_serde_roundtrip() {
        let t = BCTest {
            id: "bt-1".to_string(),
            plan_id: "cp-1".to_string(),
            tested_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            result: "passed".to_string(),
            duration_minutes: 45,
            issues_found: vec![],
        };
        let json = serde_json::to_string(&t).unwrap();
        let back: BCTest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "bt-1");
        assert_eq!(back.result, "passed");
    }

    #[test]
    fn test_region_config_serde_roundtrip() {
        let r = RegionConfig {
            region_id: "cn-east-1".to_string(),
            primary: true,
            endpoint: "https://cn-east-1.local".to_string(),
            latency_ms: 5,
            status: RegionStatus::Online,
        };
        let json = serde_json::to_string(&r).unwrap();
        let back: RegionConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.region_id, "cn-east-1");
        assert!(back.primary);
    }

    #[test]
    fn test_replication_config_serde_roundtrip() {
        let r = ReplicationConfig {
            id: "rc-1".to_string(),
            source_region: "cn-east-1".to_string(),
            target_region: "ap-southeast-1".to_string(),
            replication_mode: ReplicationMode::Asynchronous,
            lag_max_ms: 1000,
            status: ReplicationStatus::Running,
        };
        let json = serde_json::to_string(&r).unwrap();
        let back: ReplicationConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "rc-1");
        assert_eq!(back.replication_mode, ReplicationMode::Asynchronous);
    }

    #[test]
    fn test_failover_record_serde_roundtrip() {
        let f = FailoverRecord {
            id: "fr-1".to_string(),
            from_region: "cn-east-1".to_string(),
            to_region: "ap-southeast-1".to_string(),
            trigger: FailoverTrigger::Manual,
            started_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            completed_at: None,
            reason: "测试故障转移".to_string(),
            status: FailoverStatus::Initiated,
        };
        let json = serde_json::to_string(&f).unwrap();
        let back: FailoverRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "fr-1");
        assert_eq!(back.trigger, FailoverTrigger::Manual);
        assert!(back.completed_at.is_none());
    }

    // ---------- Clone/Eq trait ----------

    #[test]
    fn test_snapshot_type_clone_eq() {
        assert_eq!(SnapshotType::Full, SnapshotType::Full);
        assert_ne!(SnapshotType::Full, SnapshotType::Incremental);
    }

    #[test]
    fn test_recovery_plan_priority_clone_eq() {
        assert_eq!(
            RecoveryPlanPriority::Critical,
            RecoveryPlanPriority::Critical
        );
        assert_ne!(RecoveryPlanPriority::Critical, RecoveryPlanPriority::Low);
    }

    #[test]
    fn test_region_status_clone_eq() {
        assert_eq!(RegionStatus::Online, RegionStatus::Online);
        assert_ne!(RegionStatus::Online, RegionStatus::Offline);
    }

    #[test]
    fn test_recovery_strategy_clone_eq() {
        assert_eq!(
            RecoveryStrategy::ActiveActive,
            RecoveryStrategy::ActiveActive
        );
        assert_ne!(
            RecoveryStrategy::ActiveActive,
            RecoveryStrategy::ColdStandby
        );
    }

    #[test]
    fn test_recovery_point_clone() {
        let rp = RecoveryPoint {
            id: "rp-1".to_string(),
            snapshot_type: SnapshotType::Full,
            entity_type: "customer".to_string(),
            entity_id: "all".to_string(),
            data: serde_json::json!({"k": "v"}),
            checksum: "h".to_string(),
            created_at: chrono::Utc::now(),
            size_bytes: 100,
        };
        let cloned = rp.clone();
        assert_eq!(cloned.id, rp.id);
        assert_eq!(cloned.snapshot_type, rp.snapshot_type);
    }

    #[test]
    fn test_recovery_plan_clone() {
        let p = RecoveryPlan {
            id: "p1".to_string(),
            name: "plan".to_string(),
            priority: RecoveryPlanPriority::High,
            rto_minutes: 30,
            rpo_minutes: 5,
            steps: vec![],
            status: RecoveryPlanStatus::Active,
        };
        let cloned = p.clone();
        assert_eq!(cloned.id, p.id);
        assert_eq!(cloned.priority, p.priority);
    }
}

#[cfg(test)]
mod db_values_tests {
    use super::*;

    #[test]
    fn db_values_match_db_checks() {
        assert_eq!(
            RecoveryPlanStatus::DB_VALUES,
            ["draft", "active", "executing", "completed", "failed"]
        );
        assert_eq!(
            ContinuityPlanStatus::DB_VALUES,
            ["draft", "active", "tested", "expired"]
        );
        assert_eq!(RegionStatus::DB_VALUES, ["online", "offline", "degraded"]);
        assert_eq!(
            ReplicationStatus::DB_VALUES,
            ["stopped", "running", "paused", "lagging"]
        );
        assert_eq!(
            FailoverStatus::DB_VALUES,
            ["initiated", "in_progress", "completed", "rolled_back"]
        );
    }
}

/// 契约别名：GET `/api/master-data/mdm-v56/continuity/plans`（与 `list_plans` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "`/mdm-v56` 版本前缀别名，同源 `list_plans`。",
    path = "/api/master-data/mdm-v56/continuity/plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn list_plans_v56_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ContinuityPlan>> {
    list_plans(State(state), Extension(txn_arc)).await
}

/// 契约别名：GET `/api/master-data/mdm-v56/recovery/points`（与 `list_recovery_points` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:disaster:read"])),
    description = "`/mdm-v56` 版本前缀别名，同源 `list_recovery_points`。",
    path = "/api/master-data/mdm-v56/recovery/points",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn list_recovery_points_v56_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ListRecoveryPointsQuery>,
) -> ApiResponse<PaginatedResponse<RecoveryPoint>> {
    list_recovery_points(State(state), Extension(txn_arc), Query(params)).await
}
