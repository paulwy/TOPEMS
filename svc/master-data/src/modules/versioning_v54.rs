//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V54.0 MDM AC-26: 版本控制升级 + 审计日志 + 数据权限矩阵
//!
//! 核心能力：
//! - 版本控制升级 (AdvancedVersionControl): 快照、分支、Cherry-pick、合并、Diff
//! - 审计日志 (MDMAuditLogger): 不可变追加日志、事件分类、合规审计
//! - 数据权限矩阵 (PermissionMatrix): RLS、列级脱敏、角色继承

use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use serde::Deserialize;
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;

use crate::shared::{tenant_write_scope, AppState};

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

// ==================== K1：真表映射（master_data.mdm_version_snapshots） ====================

/// 把一行 PgRow 映射回 VersionSnapshot（列类型与结构字段一一对齐，避免 derive FromRow 对枚举的限制）。
fn snapshot_from_row(row: &sqlx::postgres::PgRow) -> VersionSnapshot {
    VersionSnapshot {
        id: row.get::<String, _>("id"),
        entity_type: row.get::<String, _>("entity_type"),
        entity_id: row.get::<String, _>("entity_id"),
        version: row.get::<String, _>("version"),
        data: row.get::<serde_json::Value, _>("data"),
        hash: row.get::<String, _>("hash"),
        created_by: row.get::<String, _>("created_by"),
        created_at: row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        comment: row.get::<String, _>("comment"),
    }
}

const SNAPSHOT_COLS: &str =
    "id, entity_type, entity_id, version, data, hash, created_by, created_at::timestamptz AS created_at, comment";

// ==================== 纯函数（无副作用，可单测） ====================

/// 语义版本比较：按 `.` 分隔的数字段逐段比较。
/// 非数字段按字符串字典序比较；缺失的段视为 0。
/// 支持常见的 `1.2.3`、`v1.2`、`2.0.0-beta` 等格式（后者只比较数字部分）。
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ra = a.trim_start_matches('v').trim_start_matches('V');
    let mut rb = b.trim_start_matches('v').trim_start_matches('V');

    loop {
        let (na, rest_a) = parse_segment(ra);
        let (nb, rest_b) = parse_segment(rb);
        match (na, nb) {
            (Some(x), Some(y)) => {
                match x.cmp(&y) {
                    Ordering::Equal => {
                        // 跳过分隔符
                        ra = rest_a.trim_start_matches('.');
                        rb = rest_b.trim_start_matches('.');
                        // 若两侧都空则相等；否则继续比较（缺失段视为 0）
                        if ra.is_empty() && rb.is_empty() {
                            return Ordering::Equal;
                        }
                    }
                    other => return other,
                }
            }
            (Some(x), None) => {
                // b 没有数字段；若 b 已耗尽则比较 a 剩余是否全为 0
                if rb.is_empty() {
                    return if x == 0 && all_remaining_zero(ra) {
                        Ordering::Equal
                    } else {
                        Ordering::Greater
                    };
                }
                // b 还有非数字内容，按字典序比较
                return Ordering::Greater;
            }
            (None, Some(y)) => {
                if ra.is_empty() {
                    return if y == 0 && all_remaining_zero(rb) {
                        Ordering::Equal
                    } else {
                        Ordering::Less
                    };
                }
                return Ordering::Less;
            }
            (None, None) => {
                // 都没有数字段，按字典序比较剩余字符串
                return ra.cmp(rb);
            }
        }
    }
}

/// 检查剩余字符串中的所有数字段是否都为 0（用于版本比较时判定缺失段等价于 0）。
fn all_remaining_zero(s: &str) -> bool {
    let mut cur = s;
    loop {
        if cur.is_empty() {
            return true;
        }
        let (n, rest) = parse_segment(cur);
        match n {
            Some(0) => {
                cur = rest.trim_start_matches('.');
            }
            Some(_) => return false,
            None => return true, // 非数字段忽略，视为相等
        }
    }
}

/// 取出字符串开头的数字段，返回 (解析后的数字, 剩余字符串)。
/// 若开头非数字，返回 (None, 原字符串)。
fn parse_segment(s: &str) -> (Option<u64>, &str) {
    let idx = s
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let (num_str, rest) = s.split_at(idx);
    if num_str.is_empty() {
        (None, s)
    } else {
        (num_str.parse::<u64>().ok(), rest)
    }
}

/// 计算两组 (key, value) 元数据集合的差异，返回变更描述字符串列表。
/// 每个变更以 `+`/`-`/`~` 前缀表示新增/删除/修改。
pub fn diff_metadata(a: &[(&str, &str)], b: &[(&str, &str)]) -> Vec<String> {
    use std::collections::HashMap;
    let map_a: HashMap<&str, &str> = a.iter().copied().collect();
    let map_b: HashMap<&str, &str> = b.iter().copied().collect();

    let mut diffs = Vec::new();

    // 删除的 key（在 a 但不在 b）
    let mut removed: Vec<&str> = map_a
        .keys()
        .filter(|&k| !map_b.contains_key(k))
        .copied()
        .collect();
    removed.sort();
    for k in removed {
        diffs.push(format!("- {}: {}", k, map_a[k]));
    }

    // 新增的 key（在 b 但不在 a）
    let mut added: Vec<&str> = map_b
        .keys()
        .filter(|&k| !map_a.contains_key(k))
        .copied()
        .collect();
    added.sort();
    for k in added {
        diffs.push(format!("+ {}: {}", k, map_b[k]));
    }

    // 修改的 key（在 a 和 b 中都有，但值不同）
    let mut changed: Vec<&str> = map_a
        .keys()
        .filter(|&k| map_b.get(k).is_some() && map_a[*k] != map_b[*k])
        .copied()
        .collect();
    changed.sort();
    for k in changed {
        diffs.push(format!("~ {}: {} -> {}", k, map_a[k], map_b[k]));
    }

    diffs
}

// ==================== 版本控制 ====================

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct VersionSnapshot {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub version: String,
    pub data: serde_json::Value,
    pub hash: String,
    pub created_by: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub comment: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct VersionDiff {
    pub from_version: String,
    pub to_version: String,
    pub added_fields: Vec<String>,
    pub removed_fields: Vec<String>,
    pub changed_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BranchType {
    Main,
    Feature,
    Release,
    Hotfix,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct VersionBranch {
    pub id: String,
    pub name: String,
    pub branch_type: BranchType,
    pub parent_branch: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: String,
    pub merged_at: Option<chrono::DateTime<chrono::Utc>>,
    pub merged_by: Option<String>,
    pub status: String,
}

// ==================== 审计日志 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventType {
    Create,
    Read,
    Update,
    Delete,
    Export,
    Import,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventCategory {
    DataAccess,
    Modification,
    Administration,
    Security,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct AuditEvent {
    pub id: String,
    pub event_type: AuditEventType,
    pub category: AuditEventCategory,
    pub entity_type: String,
    pub entity_id: String,
    pub user_id: String,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
    pub ip_address: String,
    pub timestamp: String,
    pub session_id: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct AuditExportLog {
    pub id: String,
    pub user_id: String,
    pub export_type: String,
    pub record_count: i64,
    pub exported_at: chrono::DateTime<chrono::Utc>,
    pub ip_address: String,
}

// ==================== 数据权限矩阵 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionAction {
    Read,
    Write,
    Delete,
    Admin,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct DataPermission {
    pub id: String,
    pub role_id: String,
    pub resource_type: String,
    pub resource_id: String,
    pub action: PermissionAction,
    pub condition: Option<serde_json::Value>,
    pub inherited: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct PermissionRole {
    pub id: String,
    pub name: String,
    pub description: String,
    pub inherited_from: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct UserRoleAssignment {
    pub id: String,
    pub user_id: String,
    pub role_id: String,
    pub assigned_at: chrono::DateTime<chrono::Utc>,
}

// ==================== 内存存储 ====================

// ==================== 初始化种子数据 ====================

// ==================== U4 持久化 ====================

// ==================== 请求/响应结构 ====================

// --- 版本控制请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSnapshotRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub data: serde_json::Value,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VersionQuery {
    pub version: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VersionDiffQuery {
    pub entity_type: String,
    pub entity_id: String,
    pub from_version: String,
    pub to_version: String,
}

/// 扁平契约 `/version/diff` 兼容查询：四个参数均可选；缺失时返回空差异（不抛 400）。
#[derive(Debug, Deserialize, ToSchema)]
pub struct CompatVersionDiffQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RestoreVersionRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub version: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VersionHistoryQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBranchRequest {
    pub name: String,
    pub branch_type: Option<String>,
    pub parent_branch: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MergeBranchRequest {
    pub source_branch: String,
    pub target_branch: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CherryPickRequest {
    pub branch_name: String,
    pub version: String,
}

// --- 审计日志请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct AuditLogQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub event_type: Option<String>,
    pub category: Option<String>,
    pub user_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserActivityQuery {
    pub event_type: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EntityHistoryQuery {
    pub event_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ExportAuditLogRequest {
    pub entity_type: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ComplianceAuditQuery {
    pub framework: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

// --- 数据权限请求 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct GrantPermissionRequest {
    pub role_id: String,
    pub resource_type: String,
    pub resource_id: String,
    pub action: String,
    pub condition: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RevokePermissionRequest {
    pub id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CheckPermissionQuery {
    pub user_id: String,
    pub resource_type: String,
    pub resource_id: String,
    pub action: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserPermissionsQuery {
    pub resource_type: Option<String>,
    pub action: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResourcePermissionsQuery {
    pub resource_type: Option<String>,
    pub action: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRoleRequest {
    pub name: String,
    pub description: Option<String>,
    pub inherited_from: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssignRoleRequest {
    pub user_id: String,
    pub role_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RevokeRoleRequest {
    pub user_id: String,
    pub role_id: String,
}

// ==================== 内部辅助函数 ====================

fn audit_event_type_from_str(s: &str) -> AuditEventType {
    match s {
        "read" => AuditEventType::Read,
        "update" => AuditEventType::Update,
        "delete" => AuditEventType::Delete,
        "export" => AuditEventType::Export,
        "import" => AuditEventType::Import,
        _ => AuditEventType::Create,
    }
}

fn audit_category_from_str(s: &str) -> AuditEventCategory {
    match s {
        "modification" => AuditEventCategory::Modification,
        "administration" => AuditEventCategory::Administration,
        "security" => AuditEventCategory::Security,
        _ => AuditEventCategory::DataAccess,
    }
}

fn permission_action_from_str(s: &str) -> PermissionAction {
    match s {
        "write" => PermissionAction::Write,
        "delete" => PermissionAction::Delete,
        "admin" => PermissionAction::Admin,
        _ => PermissionAction::Read,
    }
}

fn branch_type_from_str(s: &str) -> BranchType {
    match s {
        "feature" => BranchType::Feature,
        "release" => BranchType::Release,
        "hotfix" => BranchType::Hotfix,
        _ => BranchType::Main,
    }
}

#[allow(clippy::as_conversions)]
fn compute_hash(data: &serde_json::Value) -> String {
    let serialized = serde_json::to_string(data).unwrap_or_default();
    format!("{:x}", {
        let mut hasher = 0u64;
        for byte in serialized.bytes() {
            hasher = hasher.wrapping_mul(31).wrapping_add(byte as u64);
        }
        hasher
    })
}

fn generate_version(existing: &[VersionSnapshot], entity_type: &str, entity_id: &str) -> String {
    let mut max_ver: i32 = 0;
    for s in existing {
        if s.entity_type == entity_type && s.entity_id == entity_id {
            if let Some(ver_str) = s.version.strip_prefix('v') {
                if let Ok(v) = ver_str.parse::<i32>() {
                    max_ver = max_ver.max(v);
                }
            }
        }
    }
    format!("v{}.0.0", max_ver + 1)
}

fn compute_diff(from: &serde_json::Value, to: &serde_json::Value) -> VersionDiff {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();

    if let (Some(from_obj), Some(to_obj)) = (from.as_object(), to.as_object()) {
        let from_keys: std::collections::HashSet<_> = from_obj.keys().collect();
        let to_keys: std::collections::HashSet<_> = to_obj.keys().collect();

        for key in &to_keys {
            if !from_keys.contains(key) {
                added.push(key.to_string());
            }
        }
        for key in &from_keys {
            if !to_keys.contains(key) {
                removed.push(key.to_string());
            }
        }
        for key in from_keys.intersection(&to_keys) {
            if from_obj.get(*key) != to_obj.get(*key) {
                changed.push(key.to_string());
            }
        }
    }

    VersionDiff {
        from_version: String::new(),
        to_version: String::new(),
        added_fields: added,
        removed_fields: removed,
        changed_fields: changed,
    }
}

// ==================== 处理器：版本控制 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/version/snapshot",
    request_body = CreateSnapshotRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn create_snapshot(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateSnapshotRequest>,
) -> ApiResponse<VersionSnapshot> {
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
    // K1：版本号基于真表现有快照推导（不再读内存 Store）。
    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2"
    )))
    .bind(&req.entity_type)
    .bind(&req.entity_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_version_snapshots 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_version_snapshots 失败".to_string(),
            ));
        }
    };
    let existing: Vec<VersionSnapshot> = rows.iter().map(snapshot_from_row).collect();

    let version = generate_version(&existing, &req.entity_type, &req.entity_id);
    let hash = compute_hash(&req.data);
    let now = chrono::Utc::now();

    let snapshot = VersionSnapshot {
        id: uuid::Uuid::new_v4().to_string(),
        entity_type: req.entity_type,
        entity_id: req.entity_id,
        version,
        data: req.data,
        hash,
        created_by: "current_user".to_string(),
        created_at: now,
        comment: req.comment.unwrap_or_default(),
    };

    // 写真表（权威存储）。
    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_version_snapshots
           (id, entity_type, entity_id, version, data, hash, created_by, created_at, comment, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, $10)"#,
    )
    .bind(&snapshot.id)
    .bind(&snapshot.entity_type)
    .bind(&snapshot.entity_id)
    .bind(&snapshot.version)
    .bind(&snapshot.data)
    .bind(&snapshot.hash)
    .bind(&snapshot.created_by)
    .bind(snapshot.created_at.to_rfc3339())
    .bind(&snapshot.comment)
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("写入版本快照失败: {e}"));
    }

    // 审计事件写真表（权威存储）。
    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_audit_events (id, event_type, category, entity_type, entity_id, user_id, old_value, new_value, ip_address, timestamp, session_id, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11, $12)",
    )
    .bind(&snapshot.id)
    .bind("create")
    .bind("modification")
    .bind(&snapshot.entity_type)
    .bind(&snapshot.entity_id)
    .bind(&snapshot.created_by)
    .bind(Option::<serde_json::Value>::None)
    .bind(&snapshot.data)
    .bind("127.0.0.1")
    .bind(snapshot.created_at.to_rfc3339())
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("写入审计事件失败: {e}"));
    }

    ApiResponse::success(snapshot, "版本快照已创建")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/version/{entity_type}/{entity_id}",
    params(
        ("entity_type" = String, Path, description = "entity_type"),
        ("entity_id" = String, Path, description = "entity_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn get_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((entity_type, entity_id)): Path<(String, String)>,
    Query(params): Query<VersionQuery>,
) -> ApiResponse<VersionSnapshot> {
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

    // K1：真表读取。
    let row = if let Some(ref ver) = params.version {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
             WHERE entity_type = $1 AND entity_id = $2 AND version = $3
             LIMIT 1"
        )))
        .bind(&entity_type)
        .bind(&entity_id)
        .bind(ver)
        .fetch_optional(&mut db_scope)
        .await
    } else {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
             WHERE entity_type = $1 AND entity_id = $2
             ORDER BY version DESC, created_at DESC LIMIT 1"
        )))
        .bind(&entity_type)
        .bind(&entity_id)
        .fetch_optional(&mut db_scope)
        .await
    };
    let row = match row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "查询版本快照失败");
            return ApiResponse::from(TopemsError::internal("查询版本快照失败", e));
        }
    };

    match row {
        Some(r) => ApiResponse::success(snapshot_from_row(&r), "版本快照详情"),
        None => ApiResponse::not_found("未找到版本快照"),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/api/master-data/version/diff",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn diff_versions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<VersionDiffQuery>,
) -> ApiResponse<VersionDiff> {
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

    run_version_diff(
        &mut db_scope,
        &params.entity_type,
        &params.entity_id,
        &params.from_version,
        &params.to_version,
    )
    .await
}

/// 扁平契约 `GET /version/diff`：查询参数全部可选；缺参时返回空差异，不抛 400。
pub async fn diff_versions_compat(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<CompatVersionDiffQuery>,
) -> ApiResponse<VersionDiff> {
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

    let (Some(entity_type), Some(entity_id), Some(from_version), Some(to_version)) = (
        params.entity_type,
        params.entity_id,
        params.from_version,
        params.to_version,
    ) else {
        return ApiResponse::success(
            VersionDiff {
                from_version: "-".to_string(),
                to_version: "-".to_string(),
                added_fields: Vec::new(),
                removed_fields: Vec::new(),
                changed_fields: Vec::new(),
            },
            "版本差异（参数缺失，返回空差异）",
        );
    };
    run_version_diff(
        &mut db_scope,
        &entity_type,
        &entity_id,
        &from_version,
        &to_version,
    )
    .await
}

/// 版本差异核心查询（严格参数版与扁平兼容版共用）。
async fn run_version_diff(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    entity_type: &str,
    entity_id: &str,
    from_version: &str,
    to_version: &str,
) -> ApiResponse<VersionDiff> {
    // K1：真表读取两个版本。
    let from_row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2 AND version = $3 LIMIT 1"
    )))
    .bind(entity_type)
    .bind(entity_id)
    .bind(from_version)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_version_snapshots 失败，按不存在处理");
        None
    });
    let to_row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2 AND version = $3 LIMIT 1"
    )))
    .bind(entity_type)
    .bind(entity_id)
    .bind(to_version)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_version_snapshots 失败，按不存在处理");
        None
    });

    match (from_row, to_row) {
        (Some(from), Some(to)) => {
            let mut diff =
                compute_diff(&snapshot_from_row(&from).data, &snapshot_from_row(&to).data);
            diff.from_version = from_version.to_string();
            diff.to_version = to_version.to_string();
            ApiResponse::success(diff, "版本差异")
        }
        _ => ApiResponse::not_found("未找到指定版本"),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/version/restore",
    request_body = RestoreVersionRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn restore_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RestoreVersionRequest>,
) -> ApiResponse<VersionSnapshot> {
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
    // K1：目标版本从真表读取。
    let target_row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2 AND version = $3 LIMIT 1"
    )))
    .bind(&req.entity_type)
    .bind(&req.entity_id)
    .bind(&req.version)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_version_snapshots 失败，按不存在处理");
        None
    });

    let Some(target) = target_row.map(|r| snapshot_from_row(&r)) else {
        return ApiResponse::not_found("未找到指定版本");
    };

    // 新版本号基于真表现有快照推导。
    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2"
    )))
    .bind(&target.entity_type)
    .bind(&target.entity_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_version_snapshots 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_version_snapshots 失败".to_string(),
            ));
        }
    };
    let existing: Vec<VersionSnapshot> = rows.iter().map(snapshot_from_row).collect();

    let new_version = generate_version(&existing, &target.entity_type, &target.entity_id);
    let now = chrono::Utc::now();

    let restored = VersionSnapshot {
        id: uuid::Uuid::new_v4().to_string(),
        entity_type: target.entity_type,
        entity_id: target.entity_id,
        version: new_version,
        data: target.data,
        hash: target.hash,
        created_by: "restored_by_system".to_string(),
        created_at: now,
        comment: format!("从版本 {} 恢复", target.version),
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO master_data.mdm_version_snapshots
           (id, entity_type, entity_id, version, data, hash, created_by, created_at, comment, tenant_id)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, $10)"#,
    )
    .bind(&restored.id)
    .bind(&restored.entity_type)
    .bind(&restored.entity_id)
    .bind(&restored.version)
    .bind(&restored.data)
    .bind(&restored.hash)
    .bind(&restored.created_by)
    .bind(restored.created_at.to_rfc3339())
    .bind(&restored.comment)
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("写回版本快照失败: {e}"));
    }

    // 审计事件写真表（权威存储）。
    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_audit_events (id, event_type, category, entity_type, entity_id, user_id, old_value, new_value, ip_address, timestamp, session_id, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11, $12)",
    )
    .bind(&restored.id)
    .bind("update")
    .bind("modification")
    .bind(&restored.entity_type)
    .bind(&restored.entity_id)
    .bind(&restored.created_by)
    .bind(Option::<serde_json::Value>::None)
    .bind(&restored.data)
    .bind("127.0.0.1")
    .bind(restored.created_at.to_rfc3339())
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("写入审计事件失败: {e}"));
    }

    ApiResponse::success(restored, "版本已恢复")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/version/history/{entity_type}/{entity_id}",
    params(
        ("entity_type" = String, Path, description = "entity_type"),
        ("entity_id" = String, Path, description = "entity_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((entity_type, entity_id)): Path<(String, String)>,
    Query(params): Query<VersionHistoryQuery>,
) -> ApiResponse<PaginatedResponse<VersionSnapshot>> {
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // K1：真表分页查询。
    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SNAPSHOT_COLS} FROM master_data.mdm_version_snapshots
         WHERE entity_type = $1 AND entity_id = $2
         ORDER BY created_at DESC, version DESC
         LIMIT $3 OFFSET $4"
    )))
    .bind(&entity_type)
    .bind(&entity_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_version_snapshots 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_version_snapshots 失败".to_string(),
            ));
        }
    };
    let items: Vec<VersionSnapshot> = rows.iter().map(snapshot_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_version_snapshots WHERE entity_type = $1 AND entity_id = $2",
    )
    .bind(&entity_type)
    .bind(&entity_id)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_version_snapshots 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "版本历史",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/version/branch",
    request_body = CreateBranchRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn create_branch(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateBranchRequest>,
) -> ApiResponse<VersionBranch> {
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
    let branch_type = match req.branch_type.as_deref() {
        Some(t) => branch_type_from_str(t),
        None => BranchType::Feature,
    };
    let now = chrono::Utc::now();

    let branch = VersionBranch {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        branch_type,
        parent_branch: req.parent_branch,
        created_at: now,
        created_by: "current_user".to_string(),
        merged_at: None,
        merged_by: None,
        status: "active".to_string(),
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_version_branches (id, name, branch_type, parent_branch, created_at, created_by, merged_at, merged_by, status, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, $10)",
    )
    .bind(&branch.id)
    .bind(&branch.name)
    .bind(branch_type_to_str(&branch.branch_type))
    .bind(&branch.parent_branch)
    .bind(branch.created_at.to_rfc3339())
    .bind(&branch.created_by)
    .bind(branch.merged_at.map(|t| t.to_rfc3339()))
    .bind(&branch.merged_by)
    .bind(&branch.status)
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("创建分支失败: {e}"));
    }

    ApiResponse::success(branch, "分支已创建")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/version/merge",
    request_body = MergeBranchRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn merge_branch(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<MergeBranchRequest>,
) -> ApiResponse<VersionBranch> {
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
    let source_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM master_data.mdm_version_branches WHERE name = $1")
            .bind(&req.source_branch)
            .fetch_one(&mut db_scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "统计 mdm_version_branches 失败，总数按 0 展示");
                0
            });
    if source_exists == 0 {
        return ApiResponse::not_found("源分支不存在");
    }

    let now = chrono::Utc::now().to_rfc3339();
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE master_data.mdm_version_branches
         SET merged_at = $1, merged_by = $2, status = 'merged'
         WHERE name = $3 AND ($4::uuid IS NULL OR tenant_id = $4)
         RETURNING {BRANCH_COLS}"
    )))
    .bind(&now)
    .bind("current_user")
    .bind(&req.target_branch)
    .bind(tenant)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_version_branches 失败，按不存在处理");
        None
    });

    let Some(row) = row else {
        return ApiResponse::not_found("目标分支不存在");
    };
    let merged = version_branch_from_row(&row);

    ApiResponse::success(merged, "分支已合并")
}

// ==================== 处理器：审计日志 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/audit/log",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn query_audit_log(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<AuditLogQuery>,
) -> ApiResponse<PaginatedResponse<AuditEvent>> {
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUDIT_EVENT_COLS} FROM master_data.mdm_audit_events
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND event_type = COALESCE($3, event_type)
           AND category = COALESCE($4, category)
           AND user_id = COALESCE($5, user_id)
         ORDER BY timestamp DESC
         LIMIT $6 OFFSET $7"
    )))
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(params.event_type.as_deref())
    .bind(params.category.as_deref())
    .bind(params.user_id.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_audit_events 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_audit_events 失败".to_string(),
            ));
        }
    };
    let items: Vec<AuditEvent> = rows.iter().map(audit_event_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_audit_events
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND event_type = COALESCE($3, event_type)
           AND category = COALESCE($4, category)
           AND user_id = COALESCE($5, user_id)",
    )
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(params.event_type.as_deref())
    .bind(params.category.as_deref())
    .bind(params.user_id.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_audit_events 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "审计日志",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/audit/user/{user_id}",
    params(
        ("user_id" = String, Path, description = "user_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn get_user_activity(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(user_id): Path<String>,
    Query(params): Query<UserActivityQuery>,
) -> ApiResponse<PaginatedResponse<AuditEvent>> {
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUDIT_EVENT_COLS} FROM master_data.mdm_audit_events
         WHERE user_id = $1 AND event_type = COALESCE($2, event_type)
         ORDER BY timestamp DESC
         LIMIT $3 OFFSET $4"
    )))
    .bind(&user_id)
    .bind(params.event_type.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_audit_events 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_audit_events 失败".to_string(),
            ));
        }
    };
    let items: Vec<AuditEvent> = rows.iter().map(audit_event_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_audit_events WHERE user_id = $1 AND event_type = COALESCE($2, event_type)",
    )
    .bind(&user_id)
    .bind(params.event_type.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_audit_events 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "用户活动记录",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/audit/entity/{entity_type}/{entity_id}",
    params(
        ("entity_type" = String, Path, description = "entity_type"),
        ("entity_id" = String, Path, description = "entity_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn get_entity_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((entity_type, entity_id)): Path<(String, String)>,
    Query(params): Query<EntityHistoryQuery>,
) -> ApiResponse<PaginatedResponse<AuditEvent>> {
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUDIT_EVENT_COLS} FROM master_data.mdm_audit_events
         WHERE entity_type = $1 AND entity_id = $2 AND event_type = COALESCE($3, event_type)
         ORDER BY timestamp DESC
         LIMIT $4 OFFSET $5"
    )))
    .bind(&entity_type)
    .bind(&entity_id)
    .bind(params.event_type.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_audit_events 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_audit_events 失败".to_string(),
            ));
        }
    };
    let items: Vec<AuditEvent> = rows.iter().map(audit_event_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_audit_events WHERE entity_type = $1 AND entity_id = $2 AND event_type = COALESCE($3, event_type)",
    )
    .bind(&entity_type)
    .bind(&entity_id)
    .bind(params.event_type.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_audit_events 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "实体操作历史",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/audit/export",
    request_body = ExportAuditLogRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn export_audit_log(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Json(req): Json<ExportAuditLogRequest>,
) -> ApiResponse<serde_json::Value> {
    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let write_scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };

    // 连接级租户上下文：复用请求级 RLS 事务，裸池写入在严格 RLS 策略下会被拒绝。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUDIT_EVENT_COLS} FROM master_data.mdm_audit_events
         WHERE entity_type = COALESCE($1, entity_type)
         ORDER BY timestamp DESC"
    )))
    .bind(req.entity_type.as_deref())
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_audit_events 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_audit_events 失败".to_string(),
            ));
        }
    };
    let filtered: Vec<AuditEvent> = rows.iter().map(audit_event_from_row).collect();

    let record_count = filtered.len() as i64;
    let now = chrono::Utc::now();
    let export_id = uuid::Uuid::new_v4().to_string();

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_audit_export_logs (id, user_id, export_type, record_count, exported_at, ip_address, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(&export_id)
    .bind("current_user")
    .bind(req.format.unwrap_or_else(|| "json".to_string()))
    .bind(record_count)
    .bind(now.to_rfc3339())
    .bind("127.0.0.1")
    .bind(write_scope.create_tenant_id())
    .execute(&mut scope)
    .await
    {
        return ApiResponse::server_error(&format!("写入导出日志失败: {e}"));
    }

    ApiResponse::success(
        serde_json::json!({
            "export_id": export_id,
            "record_count": record_count,
            "format": "json",
            "exported_at": now,
            "data": filtered,
        }),
        "审计日志已导出",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/audit/compliance",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_compliance_audit(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ComplianceAuditQuery>,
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

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUDIT_EVENT_COLS} FROM master_data.mdm_audit_events ORDER BY timestamp DESC"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_audit_events 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_audit_events 失败".to_string(),
            ));
        }
    };
    let events: Vec<AuditEvent> = rows.iter().map(audit_event_from_row).collect();

    let framework = params.framework.unwrap_or_else(|| "SOC2".to_string());

    let mut by_category: HashMap<String, i64> = HashMap::new();
    let mut by_event_type: HashMap<String, i64> = HashMap::new();
    let mut high_risk_count: i64 = 0;

    for e in events.iter() {
        *by_category
            .entry(audit_event_category_to_str(&e.category).to_string())
            .or_insert(0) += 1;
        *by_event_type
            .entry(audit_event_type_to_str(&e.event_type).to_string())
            .or_insert(0) += 1;
        if matches!(
            e.event_type,
            AuditEventType::Delete | AuditEventType::Export
        ) {
            high_risk_count += 1;
        }
    }

    let report = serde_json::json!({
        "framework": framework,
        "audit_period": {
            "start": params.start_time.as_deref().unwrap_or("epoch"),
            "end": params.end_time.as_deref().unwrap_or("now"),
        },
        "summary": {
            "total_events": events.len() as i64,
            "high_risk_events": high_risk_count,
            "by_category": by_category,
            "by_event_type": by_event_type,
        },
        "compliance_status": if high_risk_count > events.len() as i64 / 10 {
            "needs_review"
        } else {
            "passing"
        },
        "generated_at": chrono::Utc::now().to_rfc3339(),
    });

    ApiResponse::success(report, "合规审计报告")
}

// ==================== 处理器：数据权限矩阵 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/permissions/grant",
    request_body = GrantPermissionRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn grant_permission(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<GrantPermissionRequest>,
) -> ApiResponse<DataPermission> {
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
    let perm = DataPermission {
        id: uuid::Uuid::new_v4().to_string(),
        role_id: req.role_id,
        resource_type: req.resource_type,
        resource_id: req.resource_id,
        action: permission_action_from_str(&req.action),
        condition: req.condition,
        inherited: false,
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_data_permissions (id, role_id, resource_type, resource_id, action, condition, inherited, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7, $8)",
    )
    .bind(&perm.id)
    .bind(&perm.role_id)
    .bind(&perm.resource_type)
    .bind(&perm.resource_id)
    .bind(permission_action_to_str(&perm.action))
    .bind(&perm.condition)
    .bind(perm.inherited)
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("授予权限失败: {e}"));
    }

    ApiResponse::success(perm, "权限已授予")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/permissions/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn revoke_permission(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<()> {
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
    let result = sqlx::query("DELETE FROM master_data.mdm_data_permissions WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)")
        .bind(&id)
        .bind(tenant)
        .execute(&mut db_scope)
        .await
        .unwrap_or_default();

    if result.rows_affected() == 0 {
        return ApiResponse::not_found("未找到权限");
    }

    ApiResponse::success_no_data("权限已撤销")
}

// gate: admin-only
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/permissions/check",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn check_permission(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<CheckPermissionQuery>,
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

    let assignment_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_ROLE_ASSIGNMENT_COLS} FROM master_data.mdm_user_role_assignments WHERE user_id = $1"
    )))
    .bind(&params.user_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_user_role_assignments 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_user_role_assignments 失败".to_string()));
        }
    };
    let user_roles: Vec<String> = assignment_rows
        .iter()
        .map(user_role_assignment_from_row)
        .map(|a| a.role_id)
        .collect();

    let role_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {PERMISSION_ROLE_COLS} FROM master_data.mdm_permission_roles"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_permission_roles 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_permission_roles 失败".to_string(),
            ));
        }
    };
    let roles: Vec<PermissionRole> = role_rows.iter().map(permission_role_from_row).collect();

    let mut all_role_ids = user_roles.clone();
    for role in roles.iter() {
        if let Some(ref parent) = role.inherited_from {
            if user_roles.contains(parent) {
                all_role_ids.push(role.id.clone());
            }
        }
    }

    let perm_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DATA_PERMISSION_COLS} FROM master_data.mdm_data_permissions"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_data_permissions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_data_permissions 失败".to_string(),
            ));
        }
    };
    let perms: Vec<DataPermission> = perm_rows.iter().map(data_permission_from_row).collect();

    let action = permission_action_from_str(&params.action);

    let has_permission = perms.iter().any(|p| {
        all_role_ids.contains(&p.role_id)
            && p.resource_type == params.resource_type
            && (p.resource_id == params.resource_id || p.resource_id == "*")
            && match (&p.action, &action) {
                (PermissionAction::Admin, _) => true,
                (PermissionAction::Write, PermissionAction::Read) => true,
                (PermissionAction::Write, PermissionAction::Write) => true,
                (PermissionAction::Delete, PermissionAction::Read) => true,
                (PermissionAction::Delete, PermissionAction::Delete) => true,
                _ => p.action == action,
            }
    });

    ApiResponse::success(
        serde_json::json!({
            "user_id": params.user_id,
            "resource_type": params.resource_type,
            "resource_id": params.resource_id,
            "action": params.action,
            "has_permission": has_permission,
            "roles_checked": all_role_ids,
        }),
        if has_permission {
            "权限检查通过"
        } else {
            "权限不足"
        },
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/mdm-v54/permissions/user/{user_id}",
    params(
        ("user_id" = String, Path, description = "user_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn get_user_permissions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(user_id): Path<String>,
    Query(params): Query<UserPermissionsQuery>,
) -> ApiResponse<Vec<DataPermission>> {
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

    let assignment_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_ROLE_ASSIGNMENT_COLS} FROM master_data.mdm_user_role_assignments WHERE user_id = $1"
    )))
    .bind(&user_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_user_role_assignments 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_user_role_assignments 失败".to_string()));
        }
    };
    let user_roles: Vec<String> = assignment_rows
        .iter()
        .map(user_role_assignment_from_row)
        .map(|a| a.role_id)
        .collect();

    let role_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {PERMISSION_ROLE_COLS} FROM master_data.mdm_permission_roles"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_permission_roles 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_permission_roles 失败".to_string(),
            ));
        }
    };
    let roles: Vec<PermissionRole> = role_rows.iter().map(permission_role_from_row).collect();

    let mut all_role_ids = user_roles.clone();
    for role in roles.iter() {
        if let Some(ref parent) = role.inherited_from {
            if user_roles.contains(parent) {
                all_role_ids.push(role.id.clone());
            }
        }
    }

    let perm_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DATA_PERMISSION_COLS} FROM master_data.mdm_data_permissions"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_data_permissions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_data_permissions 失败".to_string(),
            ));
        }
    };
    let perms: Vec<DataPermission> = perm_rows.iter().map(data_permission_from_row).collect();

    let mut filtered: Vec<DataPermission> = perms
        .into_iter()
        .filter(|p| {
            if !all_role_ids.contains(&p.role_id) {
                return false;
            }
            if let Some(rt) = &params.resource_type {
                if &p.resource_type != rt {
                    return false;
                }
            }
            if let Some(act) = &params.action {
                if permission_action_to_str(&p.action) != act.as_str() {
                    return false;
                }
            }
            true
        })
        .collect();

    filtered.sort_by(|a, b| a.role_id.cmp(&b.role_id));

    ApiResponse::success(filtered, "用户权限列表")
}

// gate: admin-only
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    path = "/api/master-data/permissions/resource",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn get_resource_permissions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ResourcePermissionsQuery>,
) -> ApiResponse<Vec<DataPermission>> {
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

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DATA_PERMISSION_COLS} FROM master_data.mdm_data_permissions
         WHERE resource_type = COALESCE($1, resource_type)
           AND action = COALESCE($2, action)
         ORDER BY role_id"
    )))
    .bind(params.resource_type.as_deref())
    .bind(params.action.as_deref())
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_data_permissions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_data_permissions 失败".to_string(),
            ));
        }
    };
    let filtered: Vec<DataPermission> = rows.iter().map(data_permission_from_row).collect();

    ApiResponse::success(filtered, "资源权限列表")
}

/// 扁平契约 `GET /permissions/resource/{id}`：单条资源权限查询，不存在返回业务 404。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/master-data/permissions/resource/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_resource_permission(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<DataPermission> {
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

    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DATA_PERMISSION_COLS} FROM master_data.mdm_data_permissions WHERE id = $1 LIMIT 1"
    )))
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_data_permissions 失败，按不存在处理");
        None
    });

    match row {
        Some(r) => ApiResponse::success(data_permission_from_row(&r), "资源权限"),
        None => ApiResponse::not_found("未找到资源权限"),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/roles",
    request_body = CreateRoleRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn create_role(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateRoleRequest>,
) -> ApiResponse<PermissionRole> {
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
    let now = chrono::Utc::now();

    let role = PermissionRole {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        description: req.description.unwrap_or_default(),
        inherited_from: req.inherited_from,
        created_at: now,
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_permission_roles (id, name, description, inherited_from, created_at, tenant_id)
         VALUES ($1,$2,$3,$4,$5, $6)",
    )
    .bind(&role.id)
    .bind(&role.name)
    .bind(&role.description)
    .bind(&role.inherited_from)
    .bind(role.created_at.to_rfc3339())
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("创建角色失败: {e}"));
    }

    ApiResponse::success(role, "角色已创建")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/roles/assign",
    request_body = AssignRoleRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn assign_role(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AssignRoleRequest>,
) -> ApiResponse<UserRoleAssignment> {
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
    let now = chrono::Utc::now();

    let assignment = UserRoleAssignment {
        id: uuid::Uuid::new_v4().to_string(),
        user_id: req.user_id,
        role_id: req.role_id,
        assigned_at: now,
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_user_role_assignments (id, user_id, role_id, assigned_at, tenant_id)
         VALUES ($1,$2,$3,$4, $5)",
    )
    .bind(&assignment.id)
    .bind(&assignment.user_id)
    .bind(&assignment.role_id)
    .bind(assignment.assigned_at.to_rfc3339())
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("分配角色失败: {e}"));
    }

    ApiResponse::success(assignment, "角色已分配")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:versioning:write"])),
    path = "/mdm-v54/roles/revoke",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "versioning_v54"
)]
pub async fn revoke_role(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RevokeRoleRequest>,
) -> ApiResponse<()> {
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
    let result = sqlx::query(
        "DELETE FROM master_data.mdm_user_role_assignments WHERE user_id = $1 AND role_id = $2 AND ($3::uuid IS NULL OR tenant_id = $3)",
    )
    .bind(&req.user_id)
    .bind(&req.role_id)
    .bind(tenant)
    .execute(&mut db_scope)
    .await
    .unwrap_or_default();

    if result.rows_affected() == 0 {
        return ApiResponse::not_found("未找到角色分配记录");
    }

    ApiResponse::success_no_data("角色已撤销")
}

// ==================== K1：真表映射层（versioning_v54 分支/审计/权限/角色） ====================

const BRANCH_COLS: &str =
    "id, name, branch_type, parent_branch, created_at::timestamptz AS created_at, created_by, merged_at::timestamptz AS merged_at, merged_by, status";
const AUDIT_EVENT_COLS: &str = "id, event_type, category, entity_type, entity_id, user_id, old_value, new_value, ip_address, timestamp, session_id";
const AUDIT_EXPORT_LOG_COLS: &str =
    "id, user_id, export_type, record_count, exported_at::timestamptz AS exported_at, ip_address";
const PERMISSION_ROLE_COLS: &str =
    "id, name, description, inherited_from, created_at::timestamptz AS created_at";
const DATA_PERMISSION_COLS: &str =
    "id, role_id, resource_type, resource_id, action, condition, inherited";
const USER_ROLE_ASSIGNMENT_COLS: &str =
    "id, user_id, role_id, assigned_at::timestamptz AS assigned_at";

fn branch_type_to_str(t: &BranchType) -> &'static str {
    match t {
        BranchType::Main => "main",
        BranchType::Feature => "feature",
        BranchType::Release => "release",
        BranchType::Hotfix => "hotfix",
    }
}

fn audit_event_type_to_str(t: &AuditEventType) -> &'static str {
    match t {
        AuditEventType::Create => "create",
        AuditEventType::Read => "read",
        AuditEventType::Update => "update",
        AuditEventType::Delete => "delete",
        AuditEventType::Export => "export",
        AuditEventType::Import => "import",
    }
}

fn audit_event_category_to_str(c: &AuditEventCategory) -> &'static str {
    match c {
        AuditEventCategory::DataAccess => "data_access",
        AuditEventCategory::Modification => "modification",
        AuditEventCategory::Administration => "administration",
        AuditEventCategory::Security => "security",
    }
}

fn permission_action_to_str(a: &PermissionAction) -> &'static str {
    match a {
        PermissionAction::Read => "read",
        PermissionAction::Write => "write",
        PermissionAction::Delete => "delete",
        PermissionAction::Admin => "admin",
    }
}

fn version_branch_from_row(r: &sqlx::postgres::PgRow) -> VersionBranch {
    VersionBranch {
        id: r.get("id"),
        name: r.get("name"),
        branch_type: branch_type_from_str(r.get::<String, _>("branch_type").as_str()),
        parent_branch: r.get("parent_branch"),
        created_at: r.get("created_at"),
        created_by: r.get("created_by"),
        merged_at: r.get("merged_at"),
        merged_by: r.get("merged_by"),
        status: r.get("status"),
    }
}

fn audit_event_from_row(r: &sqlx::postgres::PgRow) -> AuditEvent {
    let old_value: Option<serde_json::Value> = r.get("old_value");
    let new_value: Option<serde_json::Value> = r.get("new_value");
    AuditEvent {
        id: r.get("id"),
        event_type: audit_event_type_from_str(r.get::<String, _>("event_type").as_str()),
        category: audit_category_from_str(r.get::<String, _>("category").as_str()),
        entity_type: r.get("entity_type"),
        entity_id: r.get("entity_id"),
        user_id: r.get("user_id"),
        old_value,
        new_value,
        ip_address: r.get("ip_address"),
        timestamp: r.get("timestamp"),
        session_id: r.get("session_id"),
    }
}

fn audit_export_log_from_row(r: &sqlx::postgres::PgRow) -> AuditExportLog {
    AuditExportLog {
        id: r.get("id"),
        user_id: r.get("user_id"),
        export_type: r.get("export_type"),
        record_count: r.get("record_count"),
        exported_at: r.get("exported_at"),
        ip_address: r.get("ip_address"),
    }
}

fn permission_role_from_row(r: &sqlx::postgres::PgRow) -> PermissionRole {
    PermissionRole {
        id: r.get("id"),
        name: r.get("name"),
        description: r.get("description"),
        inherited_from: r.get("inherited_from"),
        created_at: r.get("created_at"),
    }
}

fn data_permission_from_row(r: &sqlx::postgres::PgRow) -> DataPermission {
    let condition: Option<serde_json::Value> = r.get("condition");
    DataPermission {
        id: r.get("id"),
        role_id: r.get("role_id"),
        resource_type: r.get("resource_type"),
        resource_id: r.get("resource_id"),
        action: permission_action_from_str(r.get::<String, _>("action").as_str()),
        condition,
        inherited: r.get("inherited"),
    }
}

fn user_role_assignment_from_row(r: &sqlx::postgres::PgRow) -> UserRoleAssignment {
    UserRoleAssignment {
        id: r.get("id"),
        user_id: r.get("user_id"),
        role_id: r.get("role_id"),
        assigned_at: r.get("assigned_at"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    // ---------- compare_versions ----------

    #[test]
    fn test_compare_equal_versions() {
        assert_eq!(compare_versions("1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_versions("0.0.0", "0.0.0"), Ordering::Equal);
    }

    #[test]
    fn test_compare_major_version_difference() {
        assert_eq!(compare_versions("2.0.0", "1.9.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0", "2.0.0"), Ordering::Less);
    }

    #[test]
    fn test_compare_minor_version_difference() {
        assert_eq!(compare_versions("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("1.2.0", "1.10.0"), Ordering::Less);
    }

    #[test]
    fn test_compare_patch_version_difference() {
        assert_eq!(compare_versions("1.2.5", "1.2.4"), Ordering::Greater);
        assert_eq!(compare_versions("1.2.3", "1.2.10"), Ordering::Less);
    }

    #[test]
    fn test_compare_different_segment_counts() {
        // 1.2 vs 1.2.0 -> 缺失段视为 0，相等
        assert_eq!(compare_versions("1.2", "1.2.0"), Ordering::Equal);
        // 1.2.1 vs 1.2 -> 1.2.1 更大
        assert_eq!(compare_versions("1.2.1", "1.2"), Ordering::Greater);
        assert_eq!(compare_versions("1.2", "1.2.1"), Ordering::Less);
    }

    #[test]
    fn test_compare_with_v_prefix() {
        assert_eq!(compare_versions("v1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_versions("V1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_versions("v2.0.0", "v1.0.0"), Ordering::Greater);
    }

    #[test]
    fn test_compare_with_prerelease_suffix() {
        // 数字部分相同（1.0.0），剩余字符串按字典序比较
        // "-beta" > "-alpha" (b > a)
        assert_eq!(
            compare_versions("1.0.0-beta", "1.0.0-alpha"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("1.0.0-alpha", "1.0.0-beta"),
            Ordering::Less
        );
        // 主版本号不同时直接看数字
        assert_eq!(
            compare_versions("2.0.0-rc1", "1.9.9-stable"),
            Ordering::Greater
        );
    }

    #[test]
    fn test_compare_empty_strings() {
        assert_eq!(compare_versions("", ""), Ordering::Equal);
        // 空字符串与非空比较：空字符串视为较小
        assert_eq!(compare_versions("", "1.0.0"), Ordering::Less);
    }

    #[test]
    fn test_compare_large_versions() {
        assert_eq!(compare_versions("10.20.30", "9.99.99"), Ordering::Greater);
        assert_eq!(compare_versions("100.0.0", "99.99.99"), Ordering::Greater);
    }

    // ---------- diff_metadata ----------

    #[test]
    fn test_diff_empty_inputs() {
        let diffs = diff_metadata(&[], &[]);
        assert!(diffs.is_empty());
    }

    #[test]
    fn test_diff_identical_metadata() {
        let a = &[("name", "alice"), ("age", "30")][..];
        let b = &[("name", "alice"), ("age", "30")][..];
        let diffs = diff_metadata(a, b);
        assert!(diffs.is_empty());
    }

    #[test]
    fn test_diff_added_field() {
        let a = &[("name", "alice")][..];
        let b = &[("name", "alice"), ("email", "a@b.com")][..];
        let diffs = diff_metadata(a, b);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].starts_with("+ email:"));
    }

    #[test]
    fn test_diff_removed_field() {
        let a = &[("name", "alice"), ("email", "a@b.com")][..];
        let b = &[("name", "alice")][..];
        let diffs = diff_metadata(a, b);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].starts_with("- email:"));
    }

    #[test]
    fn test_diff_changed_value() {
        let a = &[("name", "alice")][..];
        let b = &[("name", "bob")][..];
        let diffs = diff_metadata(a, b);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].starts_with("~ name:"));
        assert!(diffs[0].contains("alice -> bob"));
    }

    #[test]
    fn test_diff_all_three_change_types() {
        let a = &[("k1", "v1"), ("k2", "old"), ("k3", "removed")][..];
        let b = &[("k1", "v1"), ("k2", "new"), ("k4", "added")][..];
        let diffs = diff_metadata(a, b);
        // 应包含：- k3, + k4, ~ k2
        assert_eq!(diffs.len(), 3);
        let joined = diffs.join("\n");
        assert!(joined.contains("- k3: removed"));
        assert!(joined.contains("+ k4: added"));
        assert!(joined.contains("~ k2: old -> new"));
    }

    #[test]
    fn test_diff_results_are_sorted() {
        let a = &[("z", "1"), ("a", "1")][..];
        let b = &[][..];
        let diffs = diff_metadata(a, b);
        // 删除项应按 key 字典序排序：a 在 z 之前
        assert!(diffs[0].contains("a:"));
        assert!(diffs[1].contains("z:"));
    }

    #[test]
    fn test_diff_with_empty_value() {
        let a = &[("name", "")][..];
        let b = &[("name", "alice")][..];
        let diffs = diff_metadata(a, b);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("name:"));
        assert!(diffs[0].contains(" -> alice"));
    }

    // ---------- parse_segment ----------

    #[test]
    fn test_parse_segment_leading_digits() {
        let (n, rest) = parse_segment("123abc");
        assert_eq!(n, Some(123));
        assert_eq!(rest, "abc");
    }

    #[test]
    fn test_parse_segment_all_digits() {
        let (n, rest) = parse_segment("456");
        assert_eq!(n, Some(456));
        assert_eq!(rest, "");
    }

    #[test]
    fn test_parse_segment_no_digits() {
        let (n, rest) = parse_segment("abc123");
        assert_eq!(n, None);
        assert_eq!(rest, "abc123");
    }

    #[test]
    fn test_parse_segment_empty_string() {
        let (n, rest) = parse_segment("");
        assert_eq!(n, None);
        assert_eq!(rest, "");
    }

    #[test]
    fn test_parse_segment_single_digit() {
        let (n, rest) = parse_segment("7.0.0");
        assert_eq!(n, Some(7));
        assert_eq!(rest, ".0.0");
    }

    #[test]
    fn test_parse_segment_large_number() {
        let (n, _rest) = parse_segment("9999999999");
        assert_eq!(n, Some(9999999999));
    }

    #[test]
    fn test_parse_segment_zero() {
        let (n, rest) = parse_segment("0.1.0");
        assert_eq!(n, Some(0));
        assert_eq!(rest, ".1.0");
    }

    // ---------- all_remaining_zero ----------

    #[test]
    fn test_all_remaining_zero_empty() {
        assert!(all_remaining_zero(""));
    }

    #[test]
    fn test_all_remaining_zero_single_zero() {
        assert!(all_remaining_zero("0"));
    }

    #[test]
    fn test_all_remaining_zero_multiple_zeros() {
        assert!(all_remaining_zero("0.0.0"));
    }

    #[test]
    fn test_all_remaining_zero_with_dot_prefix() {
        assert!(all_remaining_zero(".0.0"));
    }

    #[test]
    fn test_all_remaining_zero_non_zero() {
        assert!(!all_remaining_zero("1.0.0"));
        assert!(!all_remaining_zero("0.1"));
    }

    #[test]
    fn test_all_remaining_zero_non_numeric() {
        // 非数字段忽略，视为相等
        assert!(all_remaining_zero("-beta"));
    }

    #[test]
    fn test_all_remaining_zero_mixed() {
        // 0 后跟非数字段
        assert!(all_remaining_zero("0-beta"));
    }

    // ---------- audit_event_type_from_str ----------

    #[test]
    fn test_audit_event_type_from_str_read() {
        assert_eq!(audit_event_type_from_str("read"), AuditEventType::Read);
    }

    #[test]
    fn test_audit_event_type_from_str_update() {
        assert_eq!(audit_event_type_from_str("update"), AuditEventType::Update);
    }

    #[test]
    fn test_audit_event_type_from_str_delete() {
        assert_eq!(audit_event_type_from_str("delete"), AuditEventType::Delete);
    }

    #[test]
    fn test_audit_event_type_from_str_export() {
        assert_eq!(audit_event_type_from_str("export"), AuditEventType::Export);
    }

    #[test]
    fn test_audit_event_type_from_str_import() {
        assert_eq!(audit_event_type_from_str("import"), AuditEventType::Import);
    }

    #[test]
    fn test_audit_event_type_from_str_create_default() {
        assert_eq!(audit_event_type_from_str("create"), AuditEventType::Create);
        assert_eq!(audit_event_type_from_str("unknown"), AuditEventType::Create);
        assert_eq!(audit_event_type_from_str(""), AuditEventType::Create);
    }

    // ---------- audit_category_from_str ----------

    #[test]
    fn test_audit_category_from_str_modification() {
        assert_eq!(
            audit_category_from_str("modification"),
            AuditEventCategory::Modification
        );
    }

    #[test]
    fn test_audit_category_from_str_administration() {
        assert_eq!(
            audit_category_from_str("administration"),
            AuditEventCategory::Administration
        );
    }

    #[test]
    fn test_audit_category_from_str_security() {
        assert_eq!(
            audit_category_from_str("security"),
            AuditEventCategory::Security
        );
    }

    #[test]
    fn test_audit_category_from_str_data_access_default() {
        assert_eq!(
            audit_category_from_str("data_access"),
            AuditEventCategory::DataAccess
        );
        assert_eq!(
            audit_category_from_str("unknown"),
            AuditEventCategory::DataAccess
        );
        assert_eq!(audit_category_from_str(""), AuditEventCategory::DataAccess);
    }

    // ---------- permission_action_from_str ----------

    #[test]
    fn test_permission_action_from_str_write() {
        assert_eq!(permission_action_from_str("write"), PermissionAction::Write);
    }

    #[test]
    fn test_permission_action_from_str_delete() {
        assert_eq!(
            permission_action_from_str("delete"),
            PermissionAction::Delete
        );
    }

    #[test]
    fn test_permission_action_from_str_admin() {
        assert_eq!(permission_action_from_str("admin"), PermissionAction::Admin);
    }

    #[test]
    fn test_permission_action_from_str_read_default() {
        assert_eq!(permission_action_from_str("read"), PermissionAction::Read);
        assert_eq!(
            permission_action_from_str("unknown"),
            PermissionAction::Read
        );
        assert_eq!(permission_action_from_str(""), PermissionAction::Read);
    }

    // ---------- branch_type_from_str ----------

    #[test]
    fn test_branch_type_from_str_feature() {
        assert_eq!(branch_type_from_str("feature"), BranchType::Feature);
    }

    #[test]
    fn test_branch_type_from_str_release() {
        assert_eq!(branch_type_from_str("release"), BranchType::Release);
    }

    #[test]
    fn test_branch_type_from_str_hotfix() {
        assert_eq!(branch_type_from_str("hotfix"), BranchType::Hotfix);
    }

    #[test]
    fn test_branch_type_from_str_main_default() {
        assert_eq!(branch_type_from_str("main"), BranchType::Main);
        assert_eq!(branch_type_from_str("unknown"), BranchType::Main);
        assert_eq!(branch_type_from_str(""), BranchType::Main);
    }

    // ---------- compute_hash ----------

    #[test]
    fn test_compute_hash_deterministic() {
        let data = serde_json::json!({"name": "test", "value": 123});
        let h1 = compute_hash(&data);
        let h2 = compute_hash(&data);
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_compute_hash_different_data_different_hash() {
        let a = serde_json::json!({"name": "alice"});
        let b = serde_json::json!({"name": "bob"});
        assert_ne!(compute_hash(&a), compute_hash(&b));
    }

    #[test]
    fn test_compute_hash_empty_object() {
        let h = compute_hash(&serde_json::json!({}));
        assert!(!h.is_empty());
    }

    #[test]
    fn test_compute_hash_is_hex_string() {
        let h = compute_hash(&serde_json::json!({"k": "v"}));
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_compute_hash_null() {
        let h = compute_hash(&serde_json::Value::Null);
        assert!(!h.is_empty());
    }

    // ---------- generate_version ----------

    #[test]
    fn test_generate_version_empty_snapshots() {
        let snapshots: Vec<VersionSnapshot> = vec![];
        let v = generate_version(&snapshots, "customer", "C001");
        assert_eq!(v, "v1.0.0");
    }

    #[test]
    fn test_generate_version_increments_max() {
        let snapshots = vec![VersionSnapshot {
            id: "s1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: "v3".to_string(),
            data: serde_json::json!({}),
            hash: "h".to_string(),
            created_by: "u".to_string(),
            created_at: chrono::Utc::now(),
            comment: "".to_string(),
        }];
        let v = generate_version(&snapshots, "customer", "C001");
        assert_eq!(v, "v4.0.0");
    }

    #[test]
    fn test_generate_version_different_entity() {
        let snapshots = vec![VersionSnapshot {
            id: "s1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: "v5.0.0".to_string(),
            data: serde_json::json!({}),
            hash: "h".to_string(),
            created_by: "u".to_string(),
            created_at: chrono::Utc::now(),
            comment: "".to_string(),
        }];
        // 不同实体应从 v1 开始
        let v = generate_version(&snapshots, "supplier", "S001");
        assert_eq!(v, "v1.0.0");
    }

    #[test]
    fn test_generate_version_ignores_non_numeric_versions() {
        let snapshots = vec![VersionSnapshot {
            id: "s1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: "vabc.0.0".to_string(),
            data: serde_json::json!({}),
            hash: "h".to_string(),
            created_by: "u".to_string(),
            created_at: chrono::Utc::now(),
            comment: "".to_string(),
        }];
        // 非数字版本被忽略，从 v1 开始
        let v = generate_version(&snapshots, "customer", "C001");
        assert_eq!(v, "v1.0.0");
    }

    #[test]
    fn test_generate_version_multiple_snapshots() {
        let make_snap = |ver: &str| VersionSnapshot {
            id: format!("s-{}", ver),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: ver.to_string(),
            data: serde_json::json!({}),
            hash: "h".to_string(),
            created_by: "u".to_string(),
            created_at: chrono::Utc::now(),
            comment: "".to_string(),
        };
        let snapshots = vec![make_snap("v1"), make_snap("v2"), make_snap("v5")];
        let v = generate_version(&snapshots, "customer", "C001");
        assert_eq!(v, "v6.0.0");
    }

    // ---------- compute_diff ----------

    #[test]
    fn test_compute_diff_identical_objects() {
        let a = serde_json::json!({"name": "alice", "age": 30});
        let b = serde_json::json!({"name": "alice", "age": 30});
        let diff = compute_diff(&a, &b);
        assert!(diff.added_fields.is_empty());
        assert!(diff.removed_fields.is_empty());
        assert!(diff.changed_fields.is_empty());
    }

    #[test]
    fn test_compute_diff_added_field() {
        let a = serde_json::json!({"name": "alice"});
        let b = serde_json::json!({"name": "alice", "email": "a@b.com"});
        let diff = compute_diff(&a, &b);
        assert_eq!(diff.added_fields, vec!["email"]);
        assert!(diff.removed_fields.is_empty());
        assert!(diff.changed_fields.is_empty());
    }

    #[test]
    fn test_compute_diff_removed_field() {
        let a = serde_json::json!({"name": "alice", "email": "a@b.com"});
        let b = serde_json::json!({"name": "alice"});
        let diff = compute_diff(&a, &b);
        assert!(diff.added_fields.is_empty());
        assert_eq!(diff.removed_fields, vec!["email"]);
        assert!(diff.changed_fields.is_empty());
    }

    #[test]
    fn test_compute_diff_changed_field() {
        let a = serde_json::json!({"name": "alice"});
        let b = serde_json::json!({"name": "bob"});
        let diff = compute_diff(&a, &b);
        assert!(diff.added_fields.is_empty());
        assert!(diff.removed_fields.is_empty());
        assert_eq!(diff.changed_fields, vec!["name"]);
    }

    #[test]
    fn test_compute_diff_all_three_changes() {
        let a = serde_json::json!({"k1": "v1", "k2": "old", "k3": "removed"});
        let b = serde_json::json!({"k1": "v1", "k2": "new", "k4": "added"});
        let diff = compute_diff(&a, &b);
        assert_eq!(diff.added_fields, vec!["k4"]);
        assert_eq!(diff.removed_fields, vec!["k3"]);
        assert_eq!(diff.changed_fields, vec!["k2"]);
    }

    #[test]
    fn test_compute_diff_empty_objects() {
        let a = serde_json::json!({});
        let b = serde_json::json!({});
        let diff = compute_diff(&a, &b);
        assert!(diff.added_fields.is_empty());
        assert!(diff.removed_fields.is_empty());
        assert!(diff.changed_fields.is_empty());
    }

    #[test]
    fn test_compute_diff_non_object_inputs() {
        let a = serde_json::json!([1, 2, 3]);
        let b = serde_json::json!([1, 2, 3]);
        let diff = compute_diff(&a, &b);
        // 非对象输入不产生 diff
        assert!(diff.added_fields.is_empty());
        assert!(diff.removed_fields.is_empty());
        assert!(diff.changed_fields.is_empty());
    }

    #[test]
    fn test_compute_diff_returns_empty_versions() {
        // compute_diff 内部不设置 from_version/to_version
        let a = serde_json::json!({"k": "v"});
        let b = serde_json::json!({"k": "v2"});
        let diff = compute_diff(&a, &b);
        assert_eq!(diff.from_version, "");
        assert_eq!(diff.to_version, "");
    }

    // ---------- 枚举 serde 往返 ----------

    #[test]
    fn test_branch_type_serde_roundtrip() {
        for v in [
            BranchType::Main,
            BranchType::Feature,
            BranchType::Release,
            BranchType::Hotfix,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: BranchType = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_audit_event_type_serde_roundtrip() {
        for v in [
            AuditEventType::Create,
            AuditEventType::Read,
            AuditEventType::Update,
            AuditEventType::Delete,
            AuditEventType::Export,
            AuditEventType::Import,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: AuditEventType = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_audit_event_category_serde_roundtrip() {
        for v in [
            AuditEventCategory::DataAccess,
            AuditEventCategory::Modification,
            AuditEventCategory::Administration,
            AuditEventCategory::Security,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: AuditEventCategory = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_permission_action_serde_roundtrip() {
        for v in [
            PermissionAction::Read,
            PermissionAction::Write,
            PermissionAction::Delete,
            PermissionAction::Admin,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: PermissionAction = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_branch_type_serde_snake_case() {
        assert_eq!(
            serde_json::to_string(&BranchType::Main).unwrap(),
            "\"main\""
        );
        assert_eq!(
            serde_json::to_string(&BranchType::Hotfix).unwrap(),
            "\"hotfix\""
        );
    }

    #[test]
    fn test_audit_event_type_serde_snake_case() {
        assert_eq!(
            serde_json::to_string(&AuditEventType::Create).unwrap(),
            "\"create\""
        );
        assert_eq!(
            serde_json::to_string(&AuditEventType::Export).unwrap(),
            "\"export\""
        );
    }

    // ---------- 结构体 serde 往返 ----------

    #[test]
    fn test_version_snapshot_serde_roundtrip() {
        let s = VersionSnapshot {
            id: "snap-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: "v1.0.0".to_string(),
            data: serde_json::json!({"name": "alice"}),
            hash: "abc123".to_string(),
            created_by: "admin".to_string(),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            comment: "初始版本".to_string(),
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: VersionSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "snap-1");
        assert_eq!(back.version, "v1.0.0");
        assert_eq!(back.hash, "abc123");
    }

    #[test]
    fn test_version_diff_serde_roundtrip() {
        let d = VersionDiff {
            from_version: "v1.0.0".to_string(),
            to_version: "v2.0.0".to_string(),
            added_fields: vec!["email".to_string()],
            removed_fields: vec!["phone".to_string()],
            changed_fields: vec!["name".to_string()],
        };
        let json = serde_json::to_string(&d).unwrap();
        let back: VersionDiff = serde_json::from_str(&json).unwrap();
        assert_eq!(back.from_version, "v1.0.0");
        assert_eq!(back.added_fields.len(), 1);
        assert_eq!(back.removed_fields.len(), 1);
    }

    #[test]
    fn test_version_branch_serde_roundtrip() {
        let b = VersionBranch {
            id: "br-1".to_string(),
            name: "feature/x".to_string(),
            branch_type: BranchType::Feature,
            parent_branch: Some("main".to_string()),
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            created_by: "admin".to_string(),
            merged_at: None,
            merged_by: None,
            status: "active".to_string(),
        };
        let json = serde_json::to_string(&b).unwrap();
        let back: VersionBranch = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "br-1");
        assert_eq!(back.branch_type, BranchType::Feature);
        assert!(back.merged_at.is_none());
    }

    #[test]
    fn test_audit_event_serde_roundtrip() {
        let e = AuditEvent {
            id: "ae-1".to_string(),
            event_type: AuditEventType::Update,
            category: AuditEventCategory::Modification,
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            user_id: "admin".to_string(),
            old_value: Some(serde_json::json!({"k": "old"})),
            new_value: Some(serde_json::json!({"k": "new"})),
            ip_address: "127.0.0.1".to_string(),
            timestamp: "2024-01-01T00:00:00Z".to_string(),
            session_id: "sess-1".to_string(),
        };
        let json = serde_json::to_string(&e).unwrap();
        let back: AuditEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "ae-1");
        assert_eq!(back.event_type, AuditEventType::Update);
        assert!(back.old_value.is_some());
    }

    #[test]
    fn test_audit_export_log_serde_roundtrip() {
        let l = AuditExportLog {
            id: "el-1".to_string(),
            user_id: "admin".to_string(),
            export_type: "json".to_string(),
            record_count: 100,
            exported_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            ip_address: "127.0.0.1".to_string(),
        };
        let json = serde_json::to_string(&l).unwrap();
        let back: AuditExportLog = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "el-1");
        assert_eq!(back.record_count, 100);
    }

    #[test]
    fn test_data_permission_serde_roundtrip() {
        let p = DataPermission {
            id: "dp-1".to_string(),
            role_id: "role-1".to_string(),
            resource_type: "customer".to_string(),
            resource_id: "*".to_string(),
            action: PermissionAction::Read,
            condition: Some(serde_json::json!({"tenant": "t1"})),
            inherited: false,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: DataPermission = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "dp-1");
        assert_eq!(back.action, PermissionAction::Read);
        assert!(!back.inherited);
    }

    #[test]
    fn test_permission_role_serde_roundtrip() {
        let r = PermissionRole {
            id: "role-1".to_string(),
            name: "admin".to_string(),
            description: "管理员".to_string(),
            inherited_from: None,
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        };
        let json = serde_json::to_string(&r).unwrap();
        let back: PermissionRole = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "role-1");
        assert_eq!(back.name, "admin");
    }

    #[test]
    fn test_user_role_assignment_serde_roundtrip() {
        let a = UserRoleAssignment {
            id: "ua-1".to_string(),
            user_id: "user-001".to_string(),
            role_id: "role-1".to_string(),
            assigned_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        };
        let json = serde_json::to_string(&a).unwrap();
        let back: UserRoleAssignment = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "ua-1");
        assert_eq!(back.user_id, "user-001");
    }

    // ---------- Clone/Eq trait ----------

    #[test]
    fn test_branch_type_clone_eq() {
        assert_eq!(BranchType::Main, BranchType::Main);
        assert_ne!(BranchType::Main, BranchType::Feature);
        let cloned = BranchType::Release.clone();
        assert_eq!(cloned, BranchType::Release);
    }

    #[test]
    fn test_audit_event_type_clone_eq() {
        assert_eq!(AuditEventType::Create, AuditEventType::Create);
        assert_ne!(AuditEventType::Create, AuditEventType::Delete);
    }

    #[test]
    fn test_audit_event_category_clone_eq() {
        assert_eq!(
            AuditEventCategory::DataAccess,
            AuditEventCategory::DataAccess
        );
        assert_ne!(AuditEventCategory::DataAccess, AuditEventCategory::Security);
    }

    #[test]
    fn test_permission_action_clone_eq() {
        assert_eq!(PermissionAction::Read, PermissionAction::Read);
        assert_ne!(PermissionAction::Read, PermissionAction::Write);
    }

    #[test]
    fn test_version_snapshot_clone() {
        let s = VersionSnapshot {
            id: "snap-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            version: "v1.0.0".to_string(),
            data: serde_json::json!({"k": "v"}),
            hash: "h".to_string(),
            created_by: "u".to_string(),
            created_at: chrono::Utc::now(),
            comment: "c".to_string(),
        };
        let cloned = s.clone();
        assert_eq!(cloned.id, s.id);
        assert_eq!(cloned.version, s.version);
    }

    #[test]
    fn test_version_branch_clone() {
        let b = VersionBranch {
            id: "br-1".to_string(),
            name: "main".to_string(),
            branch_type: BranchType::Main,
            parent_branch: None,
            created_at: chrono::Utc::now(),
            created_by: "u".to_string(),
            merged_at: None,
            merged_by: None,
            status: "active".to_string(),
        };
        let cloned = b.clone();
        assert_eq!(cloned.id, b.id);
        assert_eq!(cloned.branch_type, b.branch_type);
    }

    #[test]
    fn test_audit_event_clone() {
        let e = AuditEvent {
            id: "ae-1".to_string(),
            event_type: AuditEventType::Create,
            category: AuditEventCategory::Modification,
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            user_id: "admin".to_string(),
            old_value: None,
            new_value: None,
            ip_address: "127.0.0.1".to_string(),
            timestamp: "t".to_string(),
            session_id: "s".to_string(),
        };
        let cloned = e.clone();
        assert_eq!(cloned.id, e.id);
        assert_eq!(cloned.event_type, e.event_type);
    }
}

/// 契约别名：GET `/api/master-data/mdm-v54/permissions/resource`（与 `get_resource_permissions` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "`/mdm-v54` 版本前缀别名，同源 `get_resource_permissions`。",
    path = "/api/master-data/mdm-v54/permissions/resource",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_resource_permissions_v54_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ResourcePermissionsQuery>,
) -> ApiResponse<Vec<DataPermission>> {
    get_resource_permissions(State(state), Extension(txn_arc), Query(params)).await
}

/// 契约别名：GET `/api/master-data/mdm-v54/version/diff`（与 `diff_versions` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:versioning:read"])),
    description = "`/mdm-v54` 版本前缀别名，同源 `diff_versions`。",
    path = "/api/master-data/mdm-v54/version/diff",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn diff_versions_v54_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<VersionDiffQuery>,
) -> ApiResponse<VersionDiff> {
    diff_versions(State(state), Extension(txn_arc), Query(params)).await
}
