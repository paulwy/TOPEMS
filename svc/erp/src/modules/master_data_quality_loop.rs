//! V42.0 AC-14: 主数据质量闭环管理
//!
//! 提供质量工单、自动修复工作流、数据所有权管理、质量闭环统计功能。
//! 使用内存存储（非持久化）。从 master_data_refs.rs 拆分。

use axum::extract::{Extension, Path, Query, State};
use axum::Json;
use serde::Deserialize;
use sqlx::Row as _;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::ScopedTxn;
use uuid::Uuid;

use super::ApiState;

// --- 质量工单状态枚举 ---

/// 质量工单状态
/// - Open: 待处理
/// - Assigned: 已分配
/// - InProgress: 处理中
/// - PendingReview: 待审核
/// - Resolved: 已解决
/// - Verified: 已验证
/// - Closed: 已关闭
/// - Rejected: 已驳回
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QualityTicketStatus {
    Open,
    Assigned,
    InProgress,
    PendingReview,
    Resolved,
    Verified,
    Closed,
    Rejected,
}

impl QualityTicketStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Assigned => "assigned",
            Self::InProgress => "in_progress",
            Self::PendingReview => "pending_review",
            Self::Resolved => "resolved",
            Self::Verified => "verified",
            Self::Closed => "closed",
            Self::Rejected => "rejected",
        }
    }
    fn from_str(s: &str) -> Self {
        match s {
            "assigned" => Self::Assigned,
            "in_progress" => Self::InProgress,
            "pending_review" => Self::PendingReview,
            "resolved" => Self::Resolved,
            "verified" => Self::Verified,
            "closed" => Self::Closed,
            "rejected" => Self::Rejected,
            _ => Self::Open,
        }
    }
}

// --- 工单历史记录 ---

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TicketHistoryEntry {
    pub action: String,
    pub actor: String,
    pub comment: Option<String>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

// --- 质量工单 ---

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityTicket {
    pub id: String,
    pub issue_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub rule_id: String,
    pub severity: String,
    pub status: QualityTicketStatus,
    pub assigned_to: Option<String>,
    pub assigned_at: Option<chrono::DateTime<chrono::Utc>>,
    pub resolution: Option<String>,
    pub resolved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub verified_by: Option<String>,
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub history: Vec<TicketHistoryEntry>,
}

// --- 质量工单请求/查询类型 ---

#[derive(Debug, Deserialize)]
pub struct CreateQualityTicketRequest {
    pub issue_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub rule_id: String,
    pub severity: String,
    pub assigned_to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AssignTicketRequest {
    pub assigned_to: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SubmitTicketRequest {
    pub resolution: String,
    pub actor: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct VerifyTicketRequest {
    pub verified_by: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RejectTicketRequest {
    pub actor: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CloseTicketRequest {
    pub actor: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListQualityTicketsQuery {
    pub status: Option<String>,
    pub severity: Option<String>,
    pub entity_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct EscalateTicketRequest {
    pub actor: String,
    pub comment: Option<String>,
}

// --- 自动修复工作流类型 ---

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairStrategy {
    AutoFix,
    ManualFix,
    Escalate,
    Ignore,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepairStep {
    pub step_id: String,
    pub step_name: String,
    pub action: String,
    pub target_field: String,
    pub new_value: Option<serde_json::Value>,
    pub status: String,
    pub error_message: Option<String>,
    pub executed_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepairResult {
    pub success: bool,
    pub fields_changed: u32,
    pub before_value: serde_json::Value,
    pub after_value: serde_json::Value,
    pub verification_passed: bool,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepairWorkflow {
    pub id: String,
    pub ticket_id: String,
    pub strategy: RepairStrategy,
    pub status: String,
    pub steps: Vec<RepairStep>,
    pub current_step: i32,
    pub auto_execute: bool,
    pub requires_approval: bool,
    pub approved_by: Option<String>,
    pub approved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub executed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub result: Option<RepairResult>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

// --- 修复工作流请求类型 ---

#[derive(Debug, Deserialize)]
pub struct CreateRepairStepRequest {
    pub step_name: String,
    pub action: String,
    pub target_field: String,
    pub new_value: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRepairWorkflowRequest {
    pub ticket_id: String,
    pub strategy: RepairStrategy,
    pub steps: Vec<CreateRepairStepRequest>,
    pub auto_execute: Option<bool>,
    pub requires_approval: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ApproveRepairRequest {
    pub approved_by: String,
    pub comment: Option<String>,
}

// --- 数据所有权管理类型 ---

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DataDomain {
    pub id: String,
    pub name: String,
    pub description: String,
    pub owner: String,
    pub owner_email: Option<String>,
    pub stewards: Vec<String>,
    pub entities: Vec<String>,
    pub sla_hours: u32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DataOwnershipMatrix {
    pub entity_type: String,
    pub data_domain: String,
    pub data_owner: String,
    pub data_steward: String,
    pub approvers: Vec<String>,
    pub viewers: Vec<String>,
    pub auto_repair_enabled: bool,
    pub escalation_path: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDataDomainRequest {
    pub name: String,
    pub description: Option<String>,
    pub owner: String,
    pub owner_email: Option<String>,
    pub stewards: Option<Vec<String>>,
    pub entities: Option<Vec<String>>,
    pub sla_hours: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDataDomainRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub owner: Option<String>,
    pub owner_email: Option<String>,
    pub stewards: Option<Vec<String>>,
    pub entities: Option<Vec<String>>,
    pub sla_hours: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct SetOwnershipMatrixRequest {
    pub data_domain: String,
    pub data_owner: String,
    pub data_steward: String,
    pub approvers: Vec<String>,
    pub viewers: Vec<String>,
    pub auto_repair_enabled: Option<bool>,
    pub escalation_path: Vec<String>,
}

// --- 质量闭环统计 ---

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityLoopStats {
    pub total_tickets: u64,
    pub open_tickets: u64,
    pub in_progress: u64,
    pub resolved: u64,
    pub verified: u64,
    pub closed: u64,
    pub rejected: u64,
    pub auto_repair_count: u64,
    pub auto_repair_success_rate: f64,
    pub avg_resolution_time_hours: f64,
    pub sla_compliance_rate: f64,
    pub tickets_by_severity: HashMap<String, u64>,
    pub tickets_by_domain: HashMap<String, u64>,
}

// ==================== 质量工单 Handlers（B8 落库：erp.quality_tickets / quality_ticket_history） ====================

fn quality_tenant_id(claims: &Claims) -> Result<Uuid, String> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| "缺少租户上下文，无法操作质量闭环".to_string())
}

fn json_string_list(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn ticket_from_row(row: &sqlx::postgres::PgRow, history: Vec<TicketHistoryEntry>) -> QualityTicket {
    let status_text: String = row.try_get("status").unwrap_or_else(|_| "open".to_string());
    QualityTicket {
        id: row
            .try_get::<Uuid, _>("id")
            .map(|v| v.to_string())
            .unwrap_or_default(),
        issue_id: row.try_get("issue_id").unwrap_or_default(),
        entity_type: row.try_get("entity_type").unwrap_or_default(),
        entity_id: row.try_get("entity_id").unwrap_or_default(),
        rule_id: row.try_get("rule_id").unwrap_or_default(),
        severity: row.try_get("severity").unwrap_or_default(),
        status: QualityTicketStatus::from_str(&status_text),
        assigned_to: row.try_get("assigned_to").ok(),
        assigned_at: row.try_get("assigned_at").ok(),
        resolution: row.try_get("resolution").ok(),
        resolved_at: row.try_get("resolved_at").ok(),
        verified_by: row.try_get("verified_by").ok(),
        verified_at: row.try_get("verified_at").ok(),
        created_at: row
            .try_get("created_at")
            .unwrap_or_else(|_| chrono::Utc::now()),
        updated_at: row
            .try_get("updated_at")
            .unwrap_or_else(|_| chrono::Utc::now()),
        history,
    }
}

async fn load_ticket_history(
    scope: &mut ScopedTxn<'_>,
    ticket_id: Uuid,
) -> Result<Vec<TicketHistoryEntry>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT action, actor, comment, created_at
         FROM erp.quality_ticket_history
         WHERE ticket_id = $1
         ORDER BY created_at ASC"
    ))
    .bind(ticket_id)
    .fetch_all(&mut *scope)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| TicketHistoryEntry {
            action: r.try_get("action").unwrap_or_default(),
            actor: r.try_get("actor").unwrap_or_default(),
            comment: r.try_get("comment").ok(),
            timestamp: r
                .try_get("created_at")
                .unwrap_or_else(|_| chrono::Utc::now()),
        })
        .collect())
}

async fn load_ticket(
    scope: &mut ScopedTxn<'_>,
    tenant_id: Uuid,
    ticket_id: Uuid,
) -> Result<Option<QualityTicket>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, issue_id, entity_type, entity_id, rule_id, severity, status,
                assigned_to, assigned_at, resolution, resolved_at, verified_by, verified_at,
                created_at, updated_at
         FROM erp.quality_tickets
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(ticket_id)
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let history = load_ticket_history(scope, ticket_id).await?;
    Ok(Some(ticket_from_row(&row, history)))
}

async fn append_ticket_history(
    scope: &mut ScopedTxn<'_>,
    tenant_id: Uuid,
    ticket_id: Uuid,
    action: &str,
    actor: &str,
    comment: Option<String>,
) -> Result<(), sqlx::Error> {
    sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.quality_ticket_history (id, tenant_id, ticket_id, action, actor, comment)
         VALUES ($1, $2, $3, $4, $5, $6)"
    ))
    .bind(Uuid::new_v4())
    .bind(tenant_id)
    .bind(ticket_id)
    .bind(action)
    .bind(actor)
    .bind(comment)
    .execute(&mut *scope)
    .await
    .map(|_| ())
}

/// V42.0 AC-14: 创建质量工单（从质量检测结果创建闭环工单）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/master-data/quality/tickets",
    tag = "Master Data",
    responses((status = 200, description = "创建质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn create_quality_ticket(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateQualityTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let ticket_id = Uuid::new_v4();
    let initial_status = if req.assigned_to.is_some() {
        "assigned"
    } else {
        "open"
    };
    let assigned_at = req.assigned_to.as_ref().map(|_| chrono::Utc::now());

    let insert = sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.quality_tickets
             (id, tenant_id, issue_id, entity_type, entity_id, rule_id, severity, status,
              assigned_to, assigned_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"
    ))
    .bind(ticket_id)
    .bind(tenant_id)
    .bind(&req.issue_id)
    .bind(&req.entity_type)
    .bind(&req.entity_id)
    .bind(&req.rule_id)
    .bind(&req.severity)
    .bind(initial_status)
    .bind(&req.assigned_to)
    .bind(assigned_at)
    .execute(&mut scope)
    .await;

    if let Err(e) = insert {
        tracing::error!(error = %e, "创建质量工单失败");
        return ApiResponse::server_error("创建质量工单失败");
    }

    let created_comment = format!("质量工单创建，关联问题: {}", req.issue_id);
    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "created",
        "system",
        Some(created_comment),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单创建轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单创建轨迹失败");
    }

    if let Some(assignee) = req.assigned_to.as_deref() {
        if let Err(e) = append_ticket_history(
            &mut scope,
            tenant_id,
            ticket_id,
            "assigned",
            "system",
            Some(format!("自动分配给: {assignee}")),
        )
        .await
        {
            tracing::error!(error = %e, "写入工单分配轨迹失败");
            drop(scope);
            guard.take();
            return ApiResponse::server_error("写入工单分配轨迹失败");
        }
    }

    match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(Some(ticket)) => ApiResponse::success(ticket, "质量工单创建成功"),
        Ok(None) => ApiResponse::server_error("工单创建后读取失败"),
        Err(e) => {
            tracing::error!(error = %e, "创建后读取工单失败");
            ApiResponse::server_error("创建后读取工单失败")
        }
    }
}

/// V42.0 AC-14: 列出质量工单（支持状态/严重级别/实体类型筛选）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/tickets",
    tag = "Master Data",
    responses((status = 200, description = "获取质量工单列表成功", body = ApiResponse<serde_json::Value>))
)]
#[allow(
    clippy::cast_sign_loss,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
pub async fn list_quality_tickets(
    Query(params): Query<ListQualityTicketsQuery>,
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, issue_id, entity_type, entity_id, rule_id, severity, status,
                assigned_to, assigned_at, resolution, resolved_at, verified_by, verified_at,
                created_at, updated_at
         FROM erp.quality_tickets
         WHERE deleted_at IS NULL
           AND ($1::text IS NULL OR status = $1)
           AND ($2::text IS NULL OR severity = $2)
           AND ($3::text IS NULL OR entity_type = $3)
         ORDER BY created_at DESC
         LIMIT $4 OFFSET $5"
    ))
    .bind(&params.status)
    .bind(&params.severity)
    .bind(&params.entity_type)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "查询质量工单列表失败");
            return ApiResponse::server_error("查询质量工单列表失败");
        }
    };

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*) FROM erp.quality_tickets
         WHERE deleted_at IS NULL
           AND ($1::text IS NULL OR status = $1)
           AND ($2::text IS NULL OR severity = $2)
           AND ($3::text IS NULL OR entity_type = $3)"
    ))
    .bind(&params.status)
    .bind(&params.severity)
    .bind(&params.entity_type)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计质量工单失败");
            return ApiResponse::server_error("统计质量工单失败");
        }
    };

    let mut items: Vec<QualityTicket> = Vec::with_capacity(rows.len());
    for row in &rows {
        let ticket_id: Uuid = row.try_get("id").unwrap_or(Uuid::nil());
        let history = match load_ticket_history(&mut scope, ticket_id).await {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(error = %e, "读取工单轨迹失败，返回空轨迹");
                Vec::new()
            }
        };
        items.push(ticket_from_row(row, history));
    }

    ApiResponse::success(
        serde_json::json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
        }),
        "质量工单列表",
    )
}

/// V42.0 AC-14: 获取质量工单详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/tickets/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "获取质量工单详情成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(Some(ticket)) => ApiResponse::success(ticket, "质量工单详情"),
        Ok(None) => ApiResponse::not_found("未找到质量工单"),
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            ApiResponse::server_error("读取质量工单失败")
        }
    }
}

/// V42.0 AC-14: 获取质量工单历史记录
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/tickets/{id}/history",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "获取质量工单历史成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_quality_ticket_history(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<TicketHistoryEntry>> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(Some(ticket)) => ApiResponse::success(ticket.history, "工单历史记录"),
        Ok(None) => ApiResponse::not_found("未找到质量工单"),
        Err(e) => {
            tracing::error!(error = %e, "读取工单历史失败");
            ApiResponse::server_error("读取工单历史失败")
        }
    }
}

/// V42.0 AC-14: 分配质量工单责任人
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/assign",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "分配质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn assign_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AssignTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status == QualityTicketStatus::Closed
        || ticket.status == QualityTicketStatus::Rejected
    {
        return ApiResponse::bad_request("已关闭或已驳回的工单不能重新分配");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET assigned_to = $1, assigned_at = $2, status = 'assigned', updated_at = now()
          WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL"
    ))
    .bind(&req.assigned_to)
    .bind(now)
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "分配质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("分配质量工单失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "assigned",
        &req.assigned_to,
        req.comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单分配轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单分配轨迹失败");
    }

    ticket.assigned_to = Some(req.assigned_to.clone());
    ticket.assigned_at = Some(now);
    ticket.status = QualityTicketStatus::Assigned;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "assigned".to_string(),
        actor: req.assigned_to,
        comment: req.comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "工单已分配")
}

/// V42.0 AC-14: 开始处理质量工单
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/start",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "启动质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn start_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AssignTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status != QualityTicketStatus::Open && ticket.status != QualityTicketStatus::Assigned
    {
        return ApiResponse::bad_request("当前状态不可开始处理");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET status = 'in_progress',
                assigned_to = COALESCE(assigned_to, $1),
                assigned_at = COALESCE(assigned_at, $2),
                updated_at = now()
          WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL"
    ))
    .bind(&req.assigned_to)
    .bind(now)
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "开始处理质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("开始处理质量工单失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "started",
        &req.assigned_to,
        req.comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单开始轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单开始轨迹失败");
    }

    if ticket.assigned_to.is_none() {
        ticket.assigned_to = Some(req.assigned_to.clone());
        ticket.assigned_at = Some(now);
    }
    ticket.status = QualityTicketStatus::InProgress;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "started".to_string(),
        actor: req.assigned_to,
        comment: req.comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "工单处理已开始")
}

/// V42.0 AC-14: 提交修复方案
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/submit",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "提交质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn submit_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SubmitTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status != QualityTicketStatus::InProgress {
        return ApiResponse::bad_request("只有处理中的工单才能提交修复");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET resolution = $1, resolved_at = $2, status = 'pending_review', updated_at = now()
          WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL"
    ))
    .bind(&req.resolution)
    .bind(now)
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "提交修复方案失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("提交修复方案失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "submitted",
        &req.actor,
        Some(format!("修复方案: {}", req.resolution)),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单提交轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单提交轨迹失败");
    }

    ticket.resolution = Some(req.resolution.clone());
    ticket.resolved_at = Some(now);
    ticket.status = QualityTicketStatus::PendingReview;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "submitted".to_string(),
        actor: req.actor,
        comment: Some(format!("修复方案: {}", req.resolution)),
        timestamp: now,
    });
    ApiResponse::success(ticket, "修复方案已提交，等待审核")
}

/// V42.0 AC-14: 验证修复结果
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/verify",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "验证质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn verify_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<VerifyTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status != QualityTicketStatus::PendingReview
        && ticket.status != QualityTicketStatus::Resolved
    {
        return ApiResponse::bad_request("只有待审核或已解决的工单才能验证");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET verified_by = $1, verified_at = $2, status = 'verified', updated_at = now()
          WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL"
    ))
    .bind(&req.verified_by)
    .bind(now)
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "验证质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("验证质量工单失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "verified",
        &req.verified_by,
        req.comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单验证轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单验证轨迹失败");
    }

    ticket.verified_by = Some(req.verified_by.clone());
    ticket.verified_at = Some(now);
    ticket.status = QualityTicketStatus::Verified;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "verified".to_string(),
        actor: req.verified_by,
        comment: req.comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "修复结果已验证通过")
}

/// V42.0 AC-14: 关闭质量工单
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/close",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "关闭质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn close_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CloseTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status != QualityTicketStatus::Verified
        && ticket.status != QualityTicketStatus::Resolved
    {
        return ApiResponse::bad_request("只有已验证或已解决的工单才能关闭");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET status = 'closed', updated_at = now()
          WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "关闭质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("关闭质量工单失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "closed",
        &req.actor,
        req.comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单关闭轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单关闭轨迹失败");
    }

    ticket.status = QualityTicketStatus::Closed;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "closed".to_string(),
        actor: req.actor,
        comment: req.comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "工单已关闭")
}

/// V42.0 AC-14: 驳回质量工单
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/reject",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "驳回质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn reject_quality_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RejectTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };
    if ticket.status != QualityTicketStatus::PendingReview {
        return ApiResponse::bad_request("只有待审核的工单才能驳回");
    }

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET status = 'rejected', updated_at = now()
          WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "驳回质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("驳回质量工单失败");
    }

    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "rejected",
        &req.actor,
        req.comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单驳回轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单驳回轨迹失败");
    }

    ticket.status = QualityTicketStatus::Rejected;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "rejected".to_string(),
        actor: req.actor,
        comment: req.comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "工单已驳回")
}

/// V42.0 AC-14: 升级质量工单（按升级路径逐级升级）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/tickets/{id}/escalate",
    tag = "Master Data",
    params(("id" = String, Path, description = "质量工单ID")),
    responses((status = 200, description = "升级质量工单成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn escalate_ticket(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<EscalateTicketRequest>,
) -> ApiResponse<QualityTicket> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(ticket_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工单 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let Some(mut ticket) = (match load_ticket(&mut scope, tenant_id, ticket_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(error = %e, "读取质量工单失败");
            return ApiResponse::server_error("读取质量工单失败");
        }
    }) else {
        return ApiResponse::not_found("未找到质量工单");
    };

    // 升级路径优先取库内责任矩阵，未配置时回落到默认三级
    let matrix_path: Option<serde_json::Value> = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT escalation_path FROM erp.quality_ownership_matrices
         WHERE tenant_id = $1 AND entity_type = $2"
    ))
    .bind(tenant_id)
    .bind(&ticket.entity_type)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "读取责任矩阵升级路径失败，使用默认路径");
            None
        }
    };

    let escalation_path: Vec<String> = matrix_path
        .as_ref()
        .map(json_string_list)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                "data_steward".to_string(),
                "data_owner".to_string(),
                "cto".to_string(),
            ]
        });

    let current_assignee = ticket.assigned_to.clone().unwrap_or_default();
    let current_idx = escalation_path
        .iter()
        .position(|p| *p == current_assignee)
        .unwrap_or(0);
    let Some(next_assignee) = escalation_path.get(current_idx + 1).cloned() else {
        return ApiResponse::bad_request("已达到最高升级级别，无法继续升级");
    };

    let now = chrono::Utc::now();
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.quality_tickets
            SET assigned_to = $1, assigned_at = $2, status = 'assigned', updated_at = now()
          WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL"
    ))
    .bind(&next_assignee)
    .bind(now)
    .bind(ticket_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = update {
        tracing::error!(error = %e, "升级质量工单失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("升级质量工单失败");
    }

    let prev_assignee = if current_assignee.is_empty() {
        "未分配".to_string()
    } else {
        current_assignee
    };
    let comment = req
        .comment
        .clone()
        .or_else(|| Some(format!("工单升级: {prev_assignee} → {next_assignee}")));
    if let Err(e) = append_ticket_history(
        &mut scope,
        tenant_id,
        ticket_id,
        "escalated",
        &req.actor,
        comment.clone(),
    )
    .await
    {
        tracing::error!(error = %e, "写入工单升级轨迹失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("写入工单升级轨迹失败");
    }

    ticket.assigned_to = Some(next_assignee);
    ticket.assigned_at = Some(now);
    ticket.status = QualityTicketStatus::Assigned;
    ticket.updated_at = now;
    ticket.history.push(TicketHistoryEntry {
        action: "escalated".to_string(),
        actor: req.actor,
        comment,
        timestamp: now,
    });
    ApiResponse::success(ticket, "工单已升级")
}

// ==================== 自动修复工作流 Handlers ====================

// ==================== 修复工作流（B7 落库：erp.repair_workflows / erp.repair_steps） ====================
//
// 2026-12-04：工作流与步骤落库，替代进程内 `Mutex<Vec<..>>`。审批人、审批时间、
// 执行状态与步骤轨迹跨实例/重启保留、可追溯；执行引擎仍未接入，execute 与单步执行
// 保持 501，但会如实把状态写成 failed（不伪造 completed）。

fn repair_strategy_from_text(value: &str) -> RepairStrategy {
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .unwrap_or(RepairStrategy::ManualFix)
}

fn repair_strategy_to_text(strategy: &RepairStrategy) -> String {
    serde_json::to_value(strategy)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "manual_fix".to_string())
}

fn repair_tenant_id(claims: &Claims) -> Result<Uuid, String> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| "缺少租户上下文，无法操作质量修复工作流".to_string())
}

async fn load_repair_steps(
    scope: &mut ScopedTxn<'_>,
    workflow_id: Uuid,
) -> Result<Vec<RepairStep>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, step_name, action, target_field, new_value, status, error_message, executed_at
         FROM erp.repair_steps
         WHERE workflow_id = $1
         ORDER BY seq ASC"
    ))
    .bind(workflow_id)
    .fetch_all(&mut *scope)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| RepairStep {
            step_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            step_name: r.try_get("step_name").unwrap_or_default(),
            action: r.try_get("action").unwrap_or_default(),
            target_field: r.try_get("target_field").unwrap_or_default(),
            new_value: r.try_get("new_value").ok(),
            status: r.try_get("status").unwrap_or_default(),
            error_message: r.try_get("error_message").ok(),
            executed_at: r.try_get("executed_at").ok(),
        })
        .collect())
}

async fn load_repair_workflow(
    scope: &mut ScopedTxn<'_>,
    workflow_id: Uuid,
) -> Result<Option<RepairWorkflow>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, ticket_id, strategy, status, current_step, auto_execute, requires_approval,
                approved_by, approved_at, executed_at, result, created_at
         FROM erp.repair_workflows
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(workflow_id)
    .fetch_optional(&mut *scope)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let steps = load_repair_steps(scope, workflow_id).await?;
    let strategy_text: String = row.try_get("strategy").unwrap_or_default();
    Ok(Some(RepairWorkflow {
        id: workflow_id.to_string(),
        ticket_id: row.try_get("ticket_id").unwrap_or_default(),
        strategy: repair_strategy_from_text(&strategy_text),
        status: row.try_get("status").unwrap_or_default(),
        steps,
        current_step: row.try_get("current_step").unwrap_or_default(),
        auto_execute: row.try_get("auto_execute").unwrap_or_default(),
        requires_approval: row.try_get("requires_approval").unwrap_or_default(),
        approved_by: row.try_get("approved_by").ok(),
        approved_at: row.try_get("approved_at").ok(),
        executed_at: row.try_get("executed_at").ok(),
        result: row
            .try_get::<Option<serde_json::Value>, _>("result")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value::<RepairResult>(v).ok()),
        created_at: row
            .try_get("created_at")
            .unwrap_or_else(|_| chrono::Utc::now()),
    }))
}

/// V42.0 AC-14: 创建修复工作流
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/master-data/quality/repair-workflows",
    tag = "Master Data",
    responses((status = 200, description = "创建修复工作流成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn create_repair_workflow(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateRepairWorkflowRequest>,
) -> ApiResponse<RepairWorkflow> {
    let tenant_id = match repair_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    // 关联工单必须存在（B8 起工单已落库，按库校验，不再看进程内缓存）
    let ticket_exists: bool = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT EXISTS(SELECT 1 FROM erp.quality_tickets
                       WHERE (id)::text = $1 AND tenant_id = $2 AND deleted_at IS NULL)"
    ))
    .bind(&req.ticket_id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "校验关联质量工单失败");
            return ApiResponse::server_error("校验关联质量工单失败");
        }
    };
    if !ticket_exists {
        return ApiResponse::not_found("关联的质量工单不存在");
    }

    let workflow_id = Uuid::new_v4();
    let requires_approval = req.requires_approval.unwrap_or(false);
    let auto_execute = req.auto_execute.unwrap_or(false);
    // 自动执行但没有执行引擎：创建即置 failed 并写明原因，不回 pending 假装还能跑
    let initial_status = if auto_execute && !requires_approval {
        "failed"
    } else {
        "pending"
    };

    let insert_workflow = sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.repair_workflows
             (id, tenant_id, ticket_id, strategy, status, current_step, auto_execute,
              requires_approval, executed_at, result)
         VALUES ($1, $2, $3, $4, $5, 0, $6, $7,
                 CASE WHEN $5 = 'failed' THEN now() ELSE NULL END,
                 CASE WHEN $5 = 'failed'
                      THEN jsonb_build_object('success', false, 'fields_changed', 0,
                           'before_value', NULL, 'after_value', NULL,
                           'verification_passed', false,
                           'message', '自动修复引擎未接入，工作流未执行')
                      ELSE NULL END)"
    ))
    .bind(workflow_id)
    .bind(tenant_id)
    .bind(&req.ticket_id)
    .bind(repair_strategy_to_text(&req.strategy))
    .bind(initial_status)
    .bind(auto_execute)
    .bind(requires_approval)
    .execute(&mut scope)
    .await;

    if let Err(e) = insert_workflow {
        tracing::error!(error = %e, "创建修复工作流失败");
        return ApiResponse::server_error("创建修复工作流失败");
    }

    for (i, step) in req.steps.iter().enumerate() {
        let insert_step = sqlx::query(only_own_schema_query!(
            "erp",
            "INSERT INTO erp.repair_steps
                 (id, workflow_id, tenant_id, seq, step_name, action, target_field, new_value, status)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending')"
        ))
        .bind(Uuid::new_v4())
        .bind(workflow_id)
        .bind(tenant_id)
        .bind(i32::try_from(i + 1).unwrap_or(i32::MAX))
        .bind(&step.step_name)
        .bind(&step.action)
        .bind(&step.target_field)
        .bind(step.new_value.clone())
        .execute(&mut scope)
        .await;

        if let Err(e) = insert_step {
            tracing::error!(error = %e, "创建修复步骤失败");
            return ApiResponse::server_error("创建修复步骤失败，工作流已回滚");
        }
    }

    match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(workflow)) => {
            let message = if initial_status == "failed" {
                "修复工作流创建成功（自动修复未启用：执行引擎未接入，状态置 failed）"
            } else {
                "修复工作流创建成功"
            };
            ApiResponse::success(workflow, message)
        }
        Ok(None) => ApiResponse::server_error("工作流创建后读取失败"),
        Err(e) => {
            tracing::error!(error = %e, "创建后读取修复工作流失败");
            ApiResponse::server_error("创建后读取修复工作流失败")
        }
    }
}

/// V42.0 AC-14: 执行修复工作流
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/repair-workflows/{id}/execute",
    tag = "Master Data",
    params(("id" = String, Path, description = "修复工作流ID")),
    responses((status = 200, description = "执行修复工作流成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn execute_repair_workflow(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RepairWorkflow> {
    let tenant_id = match repair_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(workflow_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工作流 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let wf = match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(w)) => w,
        Ok(None) => return ApiResponse::not_found("未找到修复工作流"),
        Err(e) => {
            tracing::error!(error = %e, "读取修复工作流失败");
            return ApiResponse::server_error("读取修复工作流失败");
        }
    };

    if wf.requires_approval && wf.approved_by.is_none() {
        return ApiResponse::bad_request("该工作流需要审批后才能执行");
    }
    if wf.status == "completed" || wf.status == "executing" {
        return ApiResponse::bad_request("工作流已执行或正在执行中");
    }

    // 执行引擎未接入：如实落 failed + 原因，不伪造 completed
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.repair_workflows
            SET status = 'failed', executed_at = now(), updated_at = now(),
                result = jsonb_build_object('success', false, 'fields_changed', 0,
                    'verification_passed', false,
                    'message', '自动修复引擎未接入，工作流未执行')
          WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(workflow_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = update {
        tracing::error!(error = %e, "执行修复工作流失败");
        return ApiResponse::server_error("记录工作流执行状态失败");
    }

    ApiResponse::not_implemented(
        "自动修复暂不可用：工作流状态与步骤轨迹已落库，但修复执行引擎尚未接入，请联系管理员手动处理",
    )
}

/// V42.0 AC-14: 执行单个修复步骤
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/master-data/quality/repair-workflows/{id}/steps/{step_index}/execute",
    tag = "Master Data",
    params(
        ("workflowId" = String, Path, description = "修复工作流ID"),
        ("stepIndex" = usize, Path, description = "步骤序号")
    ),
    responses((status = 200, description = "执行修复步骤成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn execute_repair_step(
    Path((workflow_id, step_index)): Path<(String, usize)>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RepairStep> {
    let tenant_id = match repair_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(workflow_uuid) = Uuid::parse_str(&workflow_id) else {
        return ApiResponse::bad_request("工作流 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let steps = match load_repair_steps(&mut scope, workflow_uuid).await {
        Ok(s) if s.is_empty() => return ApiResponse::not_found("未找到修复工作流"),
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "读取修复步骤失败");
            return ApiResponse::server_error("读取修复步骤失败");
        }
    };

    let Some(step) = steps.get(step_index) else {
        return ApiResponse::bad_request("步骤索引超出范围");
    };
    let Ok(step_uuid) = Uuid::parse_str(&step.step_id) else {
        return ApiResponse::server_error("步骤标识损坏");
    };

    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.repair_steps
            SET status = 'failed', executed_at = now(),
                error_message = '单步修复未启用：修复执行引擎未接入（501 degraded）'
          WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(step_uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = update {
        tracing::error!(error = %e, "记录步骤执行状态失败");
        return ApiResponse::server_error("记录步骤执行状态失败");
    }

    ApiResponse::not_implemented(
        "单步修复暂不可用：步骤轨迹已落库，但修复执行引擎尚未接入，请联系管理员手动处理",
    )
}

/// V42.0 AC-14: 审批修复工作流
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/repair-workflows/{id}/approve",
    tag = "Master Data",
    params(("id" = String, Path, description = "修复工作流ID")),
    responses((status = 200, description = "审批修复工作流成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn approve_repair_workflow(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApproveRepairRequest>,
) -> ApiResponse<RepairWorkflow> {
    let tenant_id = match repair_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(workflow_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工作流 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let wf = match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(w)) => w,
        Ok(None) => return ApiResponse::not_found("未找到修复工作流"),
        Err(e) => {
            tracing::error!(error = %e, "读取修复工作流失败");
            return ApiResponse::server_error("读取修复工作流失败");
        }
    };
    if wf.approved_by.is_some() {
        return ApiResponse::bad_request("该工作流已被审批");
    }

    // 写入后不再有其他失败分支：审批结果直接基于写入前读到的快照返回
    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.repair_workflows
            SET approved_by = $1, approved_at = now(), updated_at = now()
          WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL AND approved_by IS NULL"
    ))
    .bind(&req.approved_by)
    .bind(workflow_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match update {
        Ok(result) if result.rows_affected() == 1 => {
            let mut approved = wf;
            approved.approved_by = Some(req.approved_by);
            approved.approved_at = Some(chrono::Utc::now());
            ApiResponse::success(approved, "修复工作流已审批通过")
        }
        Ok(_) => ApiResponse::bad_request("该工作流已被审批"),
        Err(e) => {
            tracing::error!(error = %e, "审批修复工作流失败");
            // 写入失败时把事务从请求上下文取出并丢弃（Drop 即回滚），
            // 避免请求事务带着半截状态返回非 2xx 后被中间件提交
            drop(scope);
            // 取出并丢弃请求事务（Drop 即回滚），避免非 2xx 后中间件提交半截写入
            guard.take();
            ApiResponse::server_error("审批修复工作流失败")
        }
    }
}

/// V42.0 AC-14: 获取修复工作流详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/repair-workflows/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "修复工作流ID")),
    responses((status = 200, description = "获取修复工作流详情成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_repair_workflow(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RepairWorkflow> {
    let Ok(workflow_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工作流 ID 不是合法 UUID");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(wf)) => ApiResponse::success(wf, "修复工作流详情"),
        Ok(None) => ApiResponse::not_found("未找到修复工作流"),
        Err(e) => {
            tracing::error!(error = %e, "读取修复工作流失败");
            ApiResponse::server_error("读取修复工作流失败")
        }
    }
}

/// V42.0 AC-14: 列出修复工作流
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/repair-workflows",
    tag = "Master Data",
    responses((status = 200, description = "获取修复工作流列表成功", body = ApiResponse<serde_json::Value>))
)]
#[allow(
    clippy::cast_sign_loss,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
pub async fn list_repair_workflows(
    Query(params): Query<ListQualityTicketsQuery>,
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, ticket_id, strategy, status, current_step, auto_execute, requires_approval,
                approved_by, approved_at, executed_at, result, created_at
         FROM erp.repair_workflows
         WHERE deleted_at IS NULL
           AND ($1::text IS NULL OR status = $1)
         ORDER BY created_at DESC
         LIMIT $2 OFFSET $3"
    ))
    .bind(&params.status)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*) FROM erp.repair_workflows
         WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1)"
    ))
    .bind(&params.status)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计修复工作流失败");
            return ApiResponse::server_error("统计修复工作流失败");
        }
    };

    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "查询修复工作流列表失败");
            return ApiResponse::server_error("查询修复工作流列表失败");
        }
    };

    let mut items: Vec<RepairWorkflow> = Vec::with_capacity(rows.len());
    for row in &rows {
        let workflow_id: Uuid = row.try_get("id").unwrap_or(Uuid::nil());
        let steps = match load_repair_steps(&mut scope, workflow_id).await {
            Ok(s) => s,
            Err(e) => {
                tracing::error!(error = %e, "读取工作流步骤失败");
                Vec::new()
            }
        };
        let strategy_text: String = row.try_get("strategy").unwrap_or_default();
        items.push(RepairWorkflow {
            id: workflow_id.to_string(),
            ticket_id: row.try_get("ticket_id").unwrap_or_default(),
            strategy: repair_strategy_from_text(&strategy_text),
            status: row.try_get("status").unwrap_or_default(),
            steps,
            current_step: row.try_get("current_step").unwrap_or_default(),
            auto_execute: row.try_get("auto_execute").unwrap_or_default(),
            requires_approval: row.try_get("requires_approval").unwrap_or_default(),
            approved_by: row.try_get("approved_by").ok(),
            approved_at: row.try_get("approved_at").ok(),
            executed_at: row.try_get("executed_at").ok(),
            result: row
                .try_get::<Option<serde_json::Value>, _>("result")
                .ok()
                .flatten()
                .and_then(|v| serde_json::from_value::<RepairResult>(v).ok()),
            created_at: row
                .try_get("created_at")
                .unwrap_or_else(|_| chrono::Utc::now()),
        });
    }

    ApiResponse::success(
        serde_json::json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
        }),
        "修复工作流列表",
    )
}

/// V42.0 AC-14: 验证修复结果（重新运行质量规则）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality/repair-workflows/{id}/verify",
    tag = "Master Data",
    params(("id" = String, Path, description = "修复工作流ID")),
    responses((status = 200, description = "验证修复工作流成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn verify_repair(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RepairWorkflow> {
    let tenant_id = match repair_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(workflow_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("工作流 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let wf = match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(w)) => w,
        Ok(None) => return ApiResponse::not_found("未找到修复工作流"),
        Err(e) => {
            tracing::error!(error = %e, "读取修复工作流失败");
            return ApiResponse::server_error("读取修复工作流失败");
        }
    };
    if wf.status != "completed" {
        return ApiResponse::bad_request("只有已完成的工作流才能验证");
    }

    let verification_passed = wf.result.as_ref().map(|r| r.success).unwrap_or(false);
    let mut result = wf.result.unwrap_or(RepairResult {
        success: verification_passed,
        fields_changed: 0,
        before_value: serde_json::Value::Null,
        after_value: serde_json::Value::Null,
        verification_passed,
        message: String::new(),
    });
    result.verification_passed = verification_passed;
    result.message = if verification_passed {
        "修复验证通过，质量问题已解决".to_string()
    } else {
        "修复验证未通过，质量问题仍存在".to_string()
    };

    let update = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.repair_workflows SET result = $1, updated_at = now()
          WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL"
    ))
    .bind(serde_json::to_value(&result).unwrap_or(serde_json::Value::Null))
    .bind(workflow_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = update {
        tracing::error!(error = %e, "写入修复验证结果失败");
        return ApiResponse::server_error("写入修复验证结果失败");
    }

    match load_repair_workflow(&mut scope, workflow_id).await {
        Ok(Some(wf)) => ApiResponse::success(wf, "修复验证完成"),
        Ok(None) => ApiResponse::not_found("未找到修复工作流"),
        Err(e) => {
            tracing::error!(error = %e, "验证后读取工作流失败");
            ApiResponse::server_error("验证后读取工作流失败")
        }
    }
}

// ==================== 数据所有权管理 Handlers（B8 落库：erp.data_domains / quality_ownership_matrices） ====================

fn domain_from_row(row: &sqlx::postgres::PgRow) -> DataDomain {
    DataDomain {
        id: row
            .try_get::<Uuid, _>("id")
            .map(|v| v.to_string())
            .unwrap_or_default(),
        name: row.try_get("name").unwrap_or_default(),
        description: row.try_get("description").unwrap_or_default(),
        owner: row.try_get("owner").unwrap_or_default(),
        owner_email: row.try_get("owner_email").ok(),
        stewards: row
            .try_get::<serde_json::Value, _>("stewards")
            .map(|v| json_string_list(&v))
            .unwrap_or_default(),
        entities: row
            .try_get::<serde_json::Value, _>("entities")
            .map(|v| json_string_list(&v))
            .unwrap_or_default(),
        sla_hours: u32::try_from(row.try_get::<i32, _>("sla_hours").unwrap_or(48).max(0))
            .unwrap_or(48),
        created_at: row
            .try_get("created_at")
            .unwrap_or_else(|_| chrono::Utc::now()),
    }
}

async fn load_domain(
    scope: &mut ScopedTxn<'_>,
    tenant_id: Uuid,
    domain_id: Uuid,
) -> Result<Option<DataDomain>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, name, description, owner, owner_email, stewards, entities, sla_hours, created_at
         FROM erp.data_domains
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(domain_id)
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await?;
    Ok(row.as_ref().map(domain_from_row))
}

fn matrix_from_row(row: &sqlx::postgres::PgRow) -> DataOwnershipMatrix {
    DataOwnershipMatrix {
        entity_type: row.try_get("entity_type").unwrap_or_default(),
        data_domain: row.try_get("data_domain").unwrap_or_default(),
        data_owner: row.try_get("data_owner").unwrap_or_default(),
        data_steward: row.try_get("data_steward").unwrap_or_default(),
        approvers: row
            .try_get::<serde_json::Value, _>("approvers")
            .map(|v| json_string_list(&v))
            .unwrap_or_default(),
        viewers: row
            .try_get::<serde_json::Value, _>("viewers")
            .map(|v| json_string_list(&v))
            .unwrap_or_default(),
        auto_repair_enabled: row.try_get("auto_repair_enabled").unwrap_or_default(),
        escalation_path: row
            .try_get::<serde_json::Value, _>("escalation_path")
            .map(|v| json_string_list(&v))
            .unwrap_or_default(),
    }
}

async fn load_matrix(
    scope: &mut ScopedTxn<'_>,
    tenant_id: Uuid,
    entity_type: &str,
) -> Result<Option<DataOwnershipMatrix>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT entity_type, data_domain, data_owner, data_steward, approvers, viewers,
                auto_repair_enabled, escalation_path
         FROM erp.quality_ownership_matrices
         WHERE tenant_id = $1 AND entity_type = $2"
    ))
    .bind(tenant_id)
    .bind(entity_type)
    .fetch_optional(&mut *scope)
    .await?;
    Ok(row.as_ref().map(matrix_from_row))
}

/// V42.0 AC-14: 创建数据域
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/master-data/domains",
    tag = "Master Data",
    responses((status = 200, description = "创建数据域成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn create_data_domain(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateDataDomainRequest>,
) -> ApiResponse<DataDomain> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let domain_id = Uuid::new_v4();
    let stewards = serde_json::json!(req.stewards.unwrap_or_default());
    let entities = serde_json::json!(req.entities.unwrap_or_default());
    let insert = sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.data_domains
             (id, tenant_id, name, description, owner, owner_email, stewards, entities, sla_hours)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"
    ))
    .bind(domain_id)
    .bind(tenant_id)
    .bind(&req.name)
    .bind(req.description.clone().unwrap_or_default())
    .bind(&req.owner)
    .bind(&req.owner_email)
    .bind(&stewards)
    .bind(&entities)
    .bind(i64::from(req.sla_hours.unwrap_or(48)))
    .execute(&mut scope)
    .await;

    if let Err(e) = insert {
        tracing::error!(error = %e, "创建数据域失败");
        let is_dup = e
            .as_database_error()
            .map(|d| d.code().as_deref() == Some("23505"))
            .unwrap_or(false);
        if is_dup {
            return ApiResponse::bad_request("同名数据域已存在");
        }
        return ApiResponse::server_error("创建数据域失败");
    }

    match load_domain(&mut scope, tenant_id, domain_id).await {
        Ok(Some(domain)) => ApiResponse::success(domain, "数据域创建成功"),
        Ok(None) => ApiResponse::server_error("数据域创建后读取失败"),
        Err(e) => {
            tracing::error!(error = %e, "创建后读取数据域失败");
            ApiResponse::server_error("创建后读取数据域失败")
        }
    }
}

/// V42.0 AC-14: 列出数据域
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/domains",
    tag = "Master Data",
    responses((status = 200, description = "获取数据域列表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn list_data_domains(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<DataDomain>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, name, description, owner, owner_email, stewards, entities, sla_hours, created_at
         FROM erp.data_domains
         WHERE deleted_at IS NULL
         ORDER BY created_at DESC"
    ))
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => ApiResponse::success(
            rows.iter().map(domain_from_row).collect::<Vec<_>>(),
            "数据域列表",
        ),
        Err(e) => {
            tracing::error!(error = %e, "查询数据域列表失败");
            ApiResponse::server_error("查询数据域列表失败")
        }
    }
}

/// V42.0 AC-14: 获取数据域详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/domains/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "数据域ID")),
    responses((status = 200, description = "获取数据域详情成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_data_domain(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DataDomain> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(domain_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("数据域 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    match load_domain(&mut scope, tenant_id, domain_id).await {
        Ok(Some(domain)) => ApiResponse::success(domain, "数据域详情"),
        Ok(None) => ApiResponse::not_found("未找到数据域"),
        Err(e) => {
            tracing::error!(error = %e, "读取数据域失败");
            ApiResponse::server_error("读取数据域失败")
        }
    }
}

/// V42.0 AC-14: 更新数据域
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/master-data/domains/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "数据域ID")),
    responses((status = 200, description = "更新数据域成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn update_data_domain(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateDataDomainRequest>,
) -> ApiResponse<DataDomain> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };
    let Ok(domain_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("数据域 ID 不是合法 UUID");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let exists = match load_domain(&mut scope, tenant_id, domain_id).await {
        Ok(Some(_)) => true,
        Ok(None) => return ApiResponse::not_found("未找到数据域"),
        Err(e) => {
            tracing::error!(error = %e, "读取数据域失败");
            return ApiResponse::server_error("读取数据域失败");
        }
    };

    let stewards = req.stewards.clone().map(|v| serde_json::json!(v));
    let entities = req.entities.clone().map(|v| serde_json::json!(v));
    let sla_hours = req.sla_hours.map(i64::from);

    if exists {
        let update = sqlx::query(only_own_schema_query!(
            "erp",
            "UPDATE erp.data_domains
                SET name = COALESCE($1, name),
                    description = COALESCE($2, description),
                    owner = COALESCE($3, owner),
                    owner_email = COALESCE($4, owner_email),
                    stewards = COALESCE($5, stewards),
                    entities = COALESCE($6, entities),
                    sla_hours = COALESCE($7, sla_hours),
                    updated_at = now()
              WHERE id = $8 AND tenant_id = $9 AND deleted_at IS NULL"
        ))
        .bind(&req.name)
        .bind(&req.description)
        .bind(&req.owner)
        .bind(&req.owner_email)
        .bind(&stewards)
        .bind(&entities)
        .bind(sla_hours)
        .bind(domain_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;

        if let Err(e) = update {
            tracing::error!(error = %e, "更新数据域失败");
            drop(scope);
            guard.take();
            return ApiResponse::server_error("更新数据域失败");
        }
    }

    match load_domain(&mut scope, tenant_id, domain_id).await {
        Ok(Some(domain)) => ApiResponse::success(domain, "数据域更新成功"),
        Ok(None) => ApiResponse::not_found("未找到数据域"),
        Err(e) => {
            tracing::error!(error = %e, "更新后读取数据域失败");
            ApiResponse::server_error("更新后读取数据域失败")
        }
    }
}

/// V42.0 AC-14: 获取责任矩阵（RACI）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/ownership-matrix/{entity_type}",
    tag = "Master Data",
    params(("entityType" = String, Path, description = "实体类型")),
    responses((status = 200, description = "获取责任矩阵成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_ownership_matrix(
    Path(entity_type): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DataOwnershipMatrix> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    match load_matrix(&mut scope, tenant_id, &entity_type).await {
        Ok(Some(matrix)) => ApiResponse::success(matrix, "责任矩阵"),
        Ok(None) => ApiResponse::not_found("未找到该实体的责任矩阵"),
        Err(e) => {
            tracing::error!(error = %e, "读取责任矩阵失败");
            ApiResponse::server_error("读取责任矩阵失败")
        }
    }
}

/// V42.0 AC-14: 设置责任矩阵
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/master-data/ownership-matrix/{entity_type}",
    tag = "Master Data",
    params(("entityType" = String, Path, description = "实体类型")),
    responses((status = 200, description = "设置责任矩阵成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn set_ownership_matrix(
    Path(entity_type): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SetOwnershipMatrixRequest>,
) -> ApiResponse<DataOwnershipMatrix> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let approvers = serde_json::json!(req.approvers);
    let viewers = serde_json::json!(req.viewers);
    let escalation_path = serde_json::json!(req.escalation_path);
    let auto_repair_enabled = req.auto_repair_enabled.unwrap_or(false);

    let upsert = sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.quality_ownership_matrices
             (tenant_id, entity_type, data_domain, data_owner, data_steward, approvers, viewers,
              auto_repair_enabled, escalation_path)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (tenant_id, entity_type) DO UPDATE
            SET data_domain = EXCLUDED.data_domain,
                data_owner = EXCLUDED.data_owner,
                data_steward = EXCLUDED.data_steward,
                approvers = EXCLUDED.approvers,
                viewers = EXCLUDED.viewers,
                auto_repair_enabled = EXCLUDED.auto_repair_enabled,
                escalation_path = EXCLUDED.escalation_path,
                updated_at = now()"
    ))
    .bind(tenant_id)
    .bind(&entity_type)
    .bind(&req.data_domain)
    .bind(&req.data_owner)
    .bind(&req.data_steward)
    .bind(&approvers)
    .bind(&viewers)
    .bind(auto_repair_enabled)
    .bind(&escalation_path)
    .execute(&mut scope)
    .await;

    if let Err(e) = upsert {
        tracing::error!(error = %e, "设置责任矩阵失败");
        drop(scope);
        guard.take();
        return ApiResponse::server_error("设置责任矩阵失败");
    }

    match load_matrix(&mut scope, tenant_id, &entity_type).await {
        Ok(Some(matrix)) => ApiResponse::success(matrix, "责任矩阵设置成功"),
        Ok(None) => ApiResponse::server_error("责任矩阵写入后读取失败"),
        Err(e) => {
            tracing::error!(error = %e, "设置后读取责任矩阵失败");
            ApiResponse::server_error("设置后读取责任矩阵失败")
        }
    }
}

/// V42.0 AC-14: 获取实体所有者信息
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/entities/{entity_type}/owner",
    tag = "Master Data",
    params(("entityType" = String, Path, description = "实体类型")),
    responses((status = 200, description = "获取实体负责人成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn get_entity_owner(
    Path(entity_type): Path<String>,
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match quality_tenant_id(&claims) {
        Ok(id) => id,
        Err(message) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let matrix = match load_matrix(&mut scope, tenant_id, &entity_type).await {
        Ok(Some(m)) => m,
        Ok(None) => return ApiResponse::not_found("未找到该实体的所有权配置"),
        Err(e) => {
            tracing::error!(error = %e, "读取责任矩阵失败");
            return ApiResponse::server_error("读取责任矩阵失败");
        }
    };

    let domain_info = match sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, name, description, owner, owner_email, stewards, entities, sla_hours, created_at
         FROM erp.data_domains
         WHERE tenant_id = $1 AND name = $2 AND deleted_at IS NULL
         LIMIT 1"
    ))
    .bind(tenant_id)
    .bind(&matrix.data_domain)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => Some(domain_from_row(&row)),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "读取数据域信息失败，返回空域信息");
            None
        }
    };

    ApiResponse::success(
        serde_json::json!({
            "entity_type": matrix.entity_type,
            "data_owner": matrix.data_owner,
            "data_steward": matrix.data_steward,
            "data_domain": matrix.data_domain,
            "domain_info": domain_info,
            "auto_repair_enabled": matrix.auto_repair_enabled,
            "escalation_path": matrix.escalation_path,
        }),
        "实体所有者信息",
    )
}

// ==================== 质量闭环统计 ====================

/// V42.0 AC-14: 质量闭环统计
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality/loop-stats",
    tag = "Master Data",
    responses((status = 200, description = "获取质量闭环统计成功", body = ApiResponse<serde_json::Value>))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_quality_loop_stats(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityLoopStats> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::error(500, "数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "开启请求事务作用域失败");
            return ApiResponse::server_error("开启请求事务作用域失败");
        }
    };

    let counts = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*) AS total,
                COUNT(*) FILTER (WHERE status IN ('open', 'assigned')) AS open_cnt,
                COUNT(*) FILTER (WHERE status IN ('in_progress', 'pending_review')) AS in_progress_cnt,
                COUNT(*) FILTER (WHERE status = 'resolved') AS resolved_cnt,
                COUNT(*) FILTER (WHERE status = 'verified') AS verified_cnt,
                COUNT(*) FILTER (WHERE status = 'closed') AS closed_cnt,
                COUNT(*) FILTER (WHERE status = 'rejected') AS rejected_cnt
         FROM erp.quality_tickets
         WHERE deleted_at IS NULL"
    ))
    .fetch_one(&mut scope)
    .await;

    let (total_tickets, open_tickets, in_progress, resolved, verified, closed, rejected) =
        match counts {
            Ok(row) => (
                u64::try_from(row.try_get::<i64, _>("total").unwrap_or(0).max(0)).unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("open_cnt").unwrap_or(0).max(0)).unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("in_progress_cnt").unwrap_or(0).max(0))
                    .unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("resolved_cnt").unwrap_or(0).max(0))
                    .unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("verified_cnt").unwrap_or(0).max(0))
                    .unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("closed_cnt").unwrap_or(0).max(0)).unwrap_or(0),
                u64::try_from(row.try_get::<i64, _>("rejected_cnt").unwrap_or(0).max(0))
                    .unwrap_or(0),
            ),
            Err(e) => {
                tracing::error!(error = %e, "统计质量工单失败");
                return ApiResponse::server_error("统计质量工单失败");
            }
        };

    // 自动修复统计：工作流已落库（erp.repair_workflows），按库内真实计数
    let (auto_repair_count, auto_repair_success): (i64, i64) = {
        let total = sqlx::query_scalar(only_own_schema_query!(
            "erp",
            "SELECT COUNT(*) FROM erp.repair_workflows WHERE deleted_at IS NULL"
        ))
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "统计修复工作流总数失败，降级为 0");
            0
        });
        let done = sqlx::query_scalar(only_own_schema_query!(
            "erp",
            "SELECT COUNT(*) FROM erp.repair_workflows
             WHERE deleted_at IS NULL AND status = 'completed'"
        ))
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "统计已完成工作流失败，降级为 0");
            0
        });
        (total, done)
    };
    let auto_repair_count = u64::try_from(auto_repair_count.max(0)).unwrap_or(0);
    let auto_repair_success = u64::try_from(auto_repair_success.max(0)).unwrap_or(0);
    let auto_repair_success_rate = if auto_repair_count > 0 {
        (auto_repair_success as f64) / (auto_repair_count as f64) * 100.0
    } else {
        0.0
    };

    let severity_rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT severity, COUNT(*) AS cnt FROM erp.quality_tickets
         WHERE deleted_at IS NULL GROUP BY severity"
    ))
    .fetch_all(&mut scope)
    .await;

    let mut tickets_by_severity: HashMap<String, u64> = HashMap::new();
    match severity_rows {
        Ok(rows) => {
            for row in &rows {
                let severity: String = row.try_get("severity").unwrap_or_default();
                let cnt =
                    u64::try_from(row.try_get::<i64, _>("cnt").unwrap_or(0).max(0)).unwrap_or(0);
                tickets_by_severity.insert(severity, cnt);
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "统计工单严重级别失败，降级为空");
        }
    }

    let entity_rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT entity_type, COUNT(*) AS cnt FROM erp.quality_tickets
         WHERE deleted_at IS NULL GROUP BY entity_type"
    ))
    .fetch_all(&mut scope)
    .await;

    let mut tickets_by_domain: HashMap<String, u64> = HashMap::new();
    match entity_rows {
        Ok(rows) => {
            for row in &rows {
                let entity_type: String = row.try_get("entity_type").unwrap_or_default();
                let cnt =
                    u64::try_from(row.try_get::<i64, _>("cnt").unwrap_or(0).max(0)).unwrap_or(0);
                tickets_by_domain.insert(entity_type, cnt);
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "统计工单实体类型失败，降级为空");
        }
    }

    // 平均解决时间与 SLA 合规率：基于 created_at → resolved_at 与矩阵/域配置
    let resolution_rows = sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT entity_type, created_at, resolved_at FROM erp.quality_tickets
         WHERE deleted_at IS NULL AND resolved_at IS NOT NULL"
    ))
    .fetch_all(&mut scope)
    .await;

    let matrices: Vec<DataOwnershipMatrix> = match sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT entity_type, data_domain, data_owner, data_steward, approvers, viewers,
                auto_repair_enabled, escalation_path
         FROM erp.quality_ownership_matrices"
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows.iter().map(matrix_from_row).collect(),
        Err(e) => {
            tracing::warn!(error = %e, "读取责任矩阵失败，SLA 按默认 48 小时计");
            Vec::new()
        }
    };

    let domains: Vec<DataDomain> = match sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, name, description, owner, owner_email, stewards, entities, sla_hours, created_at
         FROM erp.data_domains WHERE deleted_at IS NULL"
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows.iter().map(domain_from_row).collect(),
        Err(e) => {
            tracing::warn!(error = %e, "读取数据域失败，SLA 按默认 48 小时计");
            Vec::new()
        }
    };

    let mut resolution_times: Vec<f64> = Vec::new();
    let mut sla_compliant: u64 = 0;
    let mut sla_total: u64 = 0;
    match resolution_rows {
        Ok(rows) => {
            for row in &rows {
                let created_at: chrono::DateTime<chrono::Utc> = row
                    .try_get("created_at")
                    .unwrap_or_else(|_| chrono::Utc::now());
                let Some(resolved_at) = row
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("resolved_at")
                    .ok()
                    .flatten()
                else {
                    continue;
                };
                let duration = resolved_at - created_at;
                let hours = duration.num_hours();
                resolution_times.push(hours as f64);

                sla_total += 1;
                let entity_type: String = row.try_get("entity_type").unwrap_or_default();
                let sla_hours = i64::from(
                    matrices
                        .iter()
                        .find(|m| m.entity_type == entity_type)
                        .and_then(|m| domains.iter().find(|d| d.name == m.data_domain))
                        .map(|d| d.sla_hours)
                        .unwrap_or(48),
                );
                if hours <= sla_hours {
                    sla_compliant += 1;
                }
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "统计解决时长失败，降级为 0");
        }
    }

    let avg_resolution_time_hours = if resolution_times.is_empty() {
        0.0
    } else {
        resolution_times.iter().sum::<f64>() / resolution_times.len() as f64
    };
    let sla_compliance_rate = if sla_total > 0 {
        (sla_compliant as f64) / (sla_total as f64) * 100.0
    } else {
        100.0
    };

    ApiResponse::success(
        QualityLoopStats {
            total_tickets,
            open_tickets,
            in_progress,
            resolved,
            verified,
            closed,
            rejected,
            auto_repair_count,
            auto_repair_success_rate,
            avg_resolution_time_hours,
            sla_compliance_rate,
            tickets_by_severity,
            tickets_by_domain,
        },
        "质量闭环统计数据",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_quality_ticket_status_serialization() {
        let status = QualityTicketStatus::Open;
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json, "open");
    }

    #[test]
    fn test_quality_ticket_status_in_progress() {
        let status = QualityTicketStatus::InProgress;
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json, "in_progress");
    }

    #[test]
    fn test_quality_ticket_status_closed() {
        let status = QualityTicketStatus::Closed;
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json, "closed");
    }

    #[test]
    fn test_quality_ticket_status_deserialize() {
        let status: QualityTicketStatus = serde_json::from_str("\"assigned\"").unwrap();
        assert!(matches!(status, QualityTicketStatus::Assigned));
    }

    #[test]
    fn test_quality_ticket_status_deserialize_resolved() {
        let status: QualityTicketStatus = serde_json::from_str("\"resolved\"").unwrap();
        assert!(matches!(status, QualityTicketStatus::Resolved));
    }

    #[test]
    fn test_quality_ticket_serialization() {
        let ticket = QualityTicket {
            id: "ticket1".to_string(),
            issue_id: "issue1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "cust001".to_string(),
            rule_id: "rule1".to_string(),
            severity: "high".to_string(),
            status: QualityTicketStatus::Open,
            assigned_to: None,
            assigned_at: None,
            resolution: None,
            resolved_at: None,
            verified_by: None,
            verified_at: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            history: vec![],
        };
        let json = serde_json::to_value(&ticket).unwrap();
        assert_eq!(json["id"], "ticket1");
        assert_eq!(json["issue_id"], "issue1");
        assert_eq!(json["entity_type"], "customer");
        assert_eq!(json["entity_id"], "cust001");
        assert_eq!(json["severity"], "high");
        assert_eq!(json["status"], "open");
    }

    #[test]
    fn test_create_quality_ticket_request_deserialize() {
        let json = r#"{
            "issue_id": "issue1",
            "entity_type": "customer",
            "entity_id": "cust001",
            "rule_id": "rule1",
            "severity": "high",
            "assigned_to": "admin"
        }"#;
        let request: CreateQualityTicketRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.issue_id, "issue1");
        assert_eq!(request.entity_type, "customer");
        assert_eq!(request.entity_id, "cust001");
        assert_eq!(request.rule_id, "rule1");
        assert_eq!(request.severity, "high");
        assert_eq!(request.assigned_to.as_deref(), Some("admin"));
    }

    #[test]
    fn test_assign_ticket_request_deserialize() {
        let json = r#"{"assigned_to": "admin", "comment": "分配给管理员"}"#;
        let request: AssignTicketRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.assigned_to, "admin");
        assert_eq!(request.comment.as_deref(), Some("分配给管理员"));
    }

    #[test]
    fn test_repair_strategy_serialization() {
        let strategy = RepairStrategy::AutoFix;
        let json = serde_json::to_value(&strategy).unwrap();
        assert_eq!(json, "auto_fix");
    }

    #[test]
    fn test_repair_step_serialization() {
        let step = RepairStep {
            step_id: "step1".to_string(),
            step_name: "修复名称".to_string(),
            action: "update".to_string(),
            target_field: "name".to_string(),
            new_value: Some(serde_json::json!("新名称")),
            status: "pending".to_string(),
            error_message: None,
            executed_at: None,
        };
        let json = serde_json::to_value(&step).unwrap();
        assert_eq!(json["step_id"], "step1");
        assert_eq!(json["step_name"], "修复名称");
        assert_eq!(json["action"], "update");
        assert_eq!(json["target_field"], "name");
        assert_eq!(json["status"], "pending");
    }

    #[test]
    fn test_data_domain_serialization() {
        let domain = DataDomain {
            id: "domain1".to_string(),
            name: "客户域".to_string(),
            description: "客户数据域".to_string(),
            owner: "admin".to_string(),
            owner_email: Some("admin@example.com".to_string()),
            stewards: vec!["steward1".to_string()],
            entities: vec!["customer".to_string()],
            sla_hours: 24,
            created_at: chrono::Utc::now(),
        };
        let json = serde_json::to_value(&domain).unwrap();
        assert_eq!(json["id"], "domain1");
        assert_eq!(json["name"], "客户域");
        assert_eq!(json["description"], "客户数据域");
        assert_eq!(json["owner"], "admin");
        assert_eq!(json["sla_hours"], 24);
    }

    #[test]
    fn test_quality_loop_stats_serialization() {
        let stats = QualityLoopStats {
            total_tickets: 100,
            open_tickets: 10,
            in_progress: 20,
            resolved: 40,
            verified: 10,
            closed: 15,
            rejected: 5,
            auto_repair_count: 30,
            auto_repair_success_rate: 85.0,
            avg_resolution_time_hours: 24.5,
            sla_compliance_rate: 92.0,
            tickets_by_severity: HashMap::new(),
            tickets_by_domain: HashMap::new(),
        };
        let json = serde_json::to_value(&stats).unwrap();
        assert_eq!(json["total_tickets"], 100);
        assert_eq!(json["open_tickets"], 10);
        assert_eq!(json["in_progress"], 20);
        assert_eq!(json["resolved"], 40);
        assert_eq!(json["verified"], 10);
        assert_eq!(json["closed"], 15);
        assert_eq!(json["rejected"], 5);
        assert_eq!(json["auto_repair_count"], 30);
        assert_eq!(json["auto_repair_success_rate"], 85.0);
        assert_eq!(json["avg_resolution_time_hours"], 24.5);
        assert_eq!(json["sla_compliance_rate"], 92.0);
    }
}
