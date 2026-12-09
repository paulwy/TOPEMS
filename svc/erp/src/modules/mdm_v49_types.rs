//! V49.0 MDM AC-21: 主数据全生命周期自动化
//! V49.0 MDM AC-22: 主数据退役管理
//! V49.0 MDM AC-23: 主数据归档策略
//!
//! 核心能力：
//! - 生命周期阶段自动化：需求 → 设计 → 开发 → 测试 → 上线 → 运维 → 退役 → 归档
//! - 阶段任务编排：每个阶段支持任务清单、审批、SLA、自动推进
//! - 退役（Sunset）管理：退役计划、影响评估、通知、灰度下线、强制下线
//! - 归档策略：按域/实体/年龄分层归档、冷热分离、归档保留周期、归档索引
//! - 归档恢复：从归档恢复到活跃状态（带版本重建）
//! - 生命周期仪表盘：各阶段实体数、SLA 达成率、退役趋势、归档体量
//!
//! 设计风格：ApiResponse + LazyLock 内存存储（与 master_data_refs.rs 保持一致）

use serde::Deserialize;

// ==================== 生命周期阶段枚举 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleStage {
    Proposed,
    Designed,
    InDevelopment,
    Testing,
    Released,
    Operative,
    Sunset,
    Archived,
    Destroyed,
}

impl LifecycleStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Designed => "designed",
            Self::InDevelopment => "in_development",
            Self::Testing => "testing",
            Self::Released => "released",
            Self::Operative => "operative",
            Self::Sunset => "sunset",
            Self::Archived => "archived",
            Self::Destroyed => "destroyed",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "designed" => Self::Designed,
            "in_development" => Self::InDevelopment,
            "testing" => Self::Testing,
            "released" => Self::Released,
            "operative" => Self::Operative,
            "sunset" => Self::Sunset,
            "archived" => Self::Archived,
            "destroyed" => Self::Destroyed,
            _ => Self::Proposed,
        }
    }

    pub fn order(&self) -> u8 {
        match self {
            Self::Proposed => 0,
            Self::Designed => 1,
            Self::InDevelopment => 2,
            Self::Testing => 3,
            Self::Released => 4,
            Self::Operative => 5,
            Self::Sunset => 6,
            Self::Archived => 7,
            Self::Destroyed => 8,
        }
    }

    pub fn all() -> Vec<LifecycleStage> {
        vec![
            Self::Proposed,
            Self::Designed,
            Self::InDevelopment,
            Self::Testing,
            Self::Released,
            Self::Operative,
            Self::Sunset,
            Self::Archived,
            Self::Destroyed,
        ]
    }
}

// ==================== 生命周期任务 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LifecycleTask {
    pub id: String,
    pub stage: LifecycleStage,
    pub name: String,
    pub description: String,
    pub owner: Option<String>,
    pub status: TaskStatus,
    pub due_at: Option<chrono::DateTime<chrono::Utc>>,
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub approved_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    InProgress,
    Blocked,
    InReview,
    Done,
}

// ==================== 生命周期实体 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LifecycleEntity {
    pub id: String,
    pub master_data_id: String,
    pub domain: String,
    pub entity_type: String,
    pub entity_code: String,
    pub entity_name: String,
    pub stage: LifecycleStage,
    pub owner: Option<String>,
    pub steward: Option<String>,
    pub stage_entered_at: chrono::DateTime<chrono::Utc>,
    pub last_transition_at: chrono::DateTime<chrono::Utc>,
    pub tasks: Vec<LifecycleTask>,
    pub transition_count: i32,
    pub sla_deadline: Option<String>,
    pub sla_breached: bool,
    pub tags: Vec<String>,
}

// ==================== 退役计划 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RetirementPlan {
    pub id: String,
    pub master_data_id: String,
    pub entity_type: String,
    pub entity_code: String,
    pub entity_name: String,
    pub planned_sunset_at: chrono::DateTime<chrono::Utc>,
    pub planned_archived_at: Option<chrono::DateTime<chrono::Utc>>,
    pub impact_assessment: ImpactAssessment,
    pub notify_channels: Vec<String>,
    pub notify_status: String,
    pub status: RetirementStatus,
    pub initiated_by: String,
    pub initiated_at: chrono::DateTime<chrono::Utc>,
    pub confirmed_by: Option<String>,
    pub confirmed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub executed_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 实际执行退役的操作人（来自 RetirementExecuteRequest.executed_by）
    pub executed_by: Option<String>,
    /// 实际执行回滚的操作人（来自 RetirementRollbackRequest.rollback_by）
    pub rolled_back_by: Option<String>,
    /// 回滚原因（来自 RetirementRollbackRequest.reason）
    pub rollback_reason: Option<String>,
    pub rolled_back_at: Option<chrono::DateTime<chrono::Utc>>,
    pub rollback_window_days: i32,
    pub post_retirement_review_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ImpactAssessment {
    pub total_references: i64,
    pub referencing_services: Vec<String>,
    pub dependent_workflows: Vec<String>,
    pub affected_reports: Vec<String>,
    pub data_loss_risk: String,
    pub rollback_possible: bool,
    pub mitigation_steps: Vec<String>,
    pub risk_level: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetirementStatus {
    Draft,
    ImpactAssessed,
    StakeholderNotified,
    Confirmed,
    Executing,
    Completed,
    RolledBack,
    Cancelled,
}

// ==================== 归档策略 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ArchivePolicy {
    pub id: String,
    pub domain: String,
    pub entity_type: String,
    pub policy_name: String,
    pub description: String,
    pub archive_age_days: i32,
    pub archive_tier: ArchiveTier,
    pub retention_days: i32,
    pub index_archived: bool,
    pub restore_window_days: i32,
    pub auto_archive: bool,
    pub notify_on_archive: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveTier {
    Hot,
    Warm,
    Cold,
    Glacier,
}

impl ArchiveTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hot => "hot",
            Self::Warm => "warm",
            Self::Cold => "cold",
            Self::Glacier => "glacier",
        }
    }

    pub fn access_days(&self) -> i32 {
        match self {
            Self::Hot => 0,
            Self::Warm => 3,
            Self::Cold => 7,
            Self::Glacier => 30,
        }
    }

    pub fn retention_default_days(&self) -> i32 {
        match self {
            Self::Hot => 90,
            Self::Warm => 365,
            Self::Cold => 1095,
            Self::Glacier => 2555,
        }
    }
}

// ==================== 归档记录 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ArchiveRecord {
    pub id: String,
    pub master_data_id: String,
    pub domain: String,
    pub entity_type: String,
    pub entity_code: String,
    pub entity_name: String,
    pub archive_tier: ArchiveTier,
    pub archived_at: chrono::DateTime<chrono::Utc>,
    pub archived_by: String,
    pub archive_reason: String,
    pub policy_id: Option<String>,
    pub retention_until: String,
    pub restore_count: i32,
    pub last_restored_at: Option<chrono::DateTime<chrono::Utc>>,
    pub status: String,
    pub record_size_bytes: i64,
    pub checksum: String,
}

// ==================== 生命周期事件 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LifecycleEvent {
    pub id: String,
    pub master_data_id: String,
    pub entity_type: String,
    pub from_stage: Option<LifecycleStage>,
    pub to_stage: LifecycleStage,
    pub reason: String,
    pub triggered_by: String,
    pub triggered_by_type: String,
    pub metadata: Option<serde_json::Value>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

// 本模块全部端点原为进程内 LazyLock<LifecycleStore>（entities / retirement_plans /
// archive_policies / archive_records / events 五个容器，初始空），启动时由
// ensure_initialized() 现编种子（财务凭证 3 年→Glacier、客户主数据 5 年→Cold、
// 阿里集团 C0001 / zhangsan / lisi 等）。入库检查：本家族 5 个文件 sqlx 出现 0 次，
// 库里没有生命周期/退役/归档表。现全部诚实 501，store、种子与状态机删除。

// ==================== 请求/响应结构 ====================

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct LifecycleEntityQuery {
    pub domain: Option<String>,
    pub stage: Option<String>,
    pub entity_type: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TransitionRequest {
    pub target_stage: String,
    pub reason: String,
    pub triggered_by: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct TaskUpdateRequest {
    pub task_id: String,
    pub status: Option<String>,
    pub owner: Option<String>,
    pub due_at: Option<String>,
    pub approved_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RetirementPlanRequest {
    pub entity_type: String,
    pub entity_code: String,
    pub entity_name: String,
    pub master_data_id: String,
    pub planned_sunset_at: String,
    pub planned_archived_at: Option<String>,
    pub notify_channels: Option<Vec<String>>,
    pub rollback_window_days: Option<i32>,
    pub initiated_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RetirementConfirmRequest {
    pub confirmed_by: String,
}

#[derive(Debug, Deserialize)]
pub struct RetirementExecuteRequest {
    pub executed_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RetirementRollbackRequest {
    pub reason: String,
    pub rollback_by: String,
}

#[derive(Debug, Deserialize)]
pub struct ArchivePolicyRequest {
    pub domain: String,
    pub entity_type: String,
    pub policy_name: String,
    pub description: Option<String>,
    pub archive_age_days: i32,
    pub archive_tier: String,
    pub retention_days: Option<i32>,
    pub index_archived: Option<bool>,
    pub restore_window_days: Option<i32>,
    pub auto_archive: Option<bool>,
    pub notify_on_archive: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ArchiveRunRequest {
    pub domain: Option<String>,
    pub entity_type: Option<String>,
    pub max_age_days: Option<i32>,
    pub dry_run: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ArchiveRestoreRequest {
    pub restored_by: String,
    pub reason: String,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArchiveRecordQuery {
    pub domain: Option<String>,
    pub entity_type: Option<String>,
    pub tier: Option<String>,
    pub status: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, serde::Serialize)]
pub struct LifecycleStats {
    pub by_stage: Vec<(String, i64)>,
    pub total_entities: i64,
    pub transition_this_period: i64,
    pub sla_breaches: i64,
    pub sunset_count: i64,
    pub archived_count: i64,
    pub destroyed_count: i64,
}

#[derive(Debug, serde::Serialize)]
pub struct ArchiveStats {
    pub total_records: i64,
    pub total_size_bytes: i64,
    pub by_tier: Vec<(String, i64)>,
    pub by_domain: Vec<(String, i64)>,
    pub restored_last_30d: i64,
    pub pending_retention_expiry: i64,
}
