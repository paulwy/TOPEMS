// ==================== 核心 CRUD 类型定义 ====================
//!
//! 主数据引用（`erp.erp_master_data_refs`）的读取侧：列表 / 详情 / 按编码查询，
//! 以及供生命周期、质量规则、治理等模块复用的行类型 `MasterDataRow`。
//!
//! 本轮修复（静态巡检 ERP 域 · 主数据引用）：
//! 1. 分页总数用的是「当前页条数」（`total = data.len()`），永远 ≤ page_size，
//!    前端分页器拿不到真实总数；改为独立 `COUNT(*)`，筛选条件与列表完全一致。
//! 2. 列表/详情/按编码都不过滤 `deleted_at`，已软删的主数据仍返回给调用方；
//!    三条查询统一补 `deleted_at IS NULL`（`destroyed` 是业务状态，仍保留可见）。
//! 3. 列表 DB 错误被吞成 200 + 空数组（还带一句「列表（空）」的提示），把故障伪装成「没有数据」；
//!    改为 500 + error 日志。
//! 4. `SELECT` 从不取生命周期 8 列（archived_at / archived_by / archive_reason /
//!    destroy_scheduled_at / destroy_reason / destroy_scheduled_by / destroyed_at / destroyed_by），
//!    而行映射又用 `.ok().flatten()` 把「列不存在」吞成 `None`，导致归档/销毁信息永久为空。
//!    现补列，并把行解码改为严格 `try_get`，缺列直接暴露成 500 而不是静默 `null`。
//! 5. `page_size` 没有下界，`page_size=-5` 会让 SQL 报错再被吞成空列表；改为 `clamp(1, 100)`。
//! 6. `ORDER BY updated_at DESC` 无 tiebreaker，同一时间戳的行在翻页时会重复或漏行；
//!    补 `, master_data_id`。按编码查询补 `ORDER BY updated_at DESC, master_data_id LIMIT 1`，
//!    避免同 domain+code 多行时结果不确定。
//! 7. `domain` / `master_data_id` / `code` 参数不 trim，空白参数静默查空或 404；统一 trim 并校验空值。

use axum::extract::{Extension, Path, Query, State};
use serde::Deserialize;
use sqlx::Row;
use std::fmt::{Display, Formatter, Result as FmtResult};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;

use topems_shared_auth::auth::Claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

use super::ApiState;

/// 默认每页条数
const DEFAULT_PAGE_SIZE: i64 = 20;
/// 每页条数上限（与前端契约一致）
const MAX_PAGE_SIZE: i64 = 100;

// 注：`only_own_schema_query!` 是编译期字面量检查，无法拼接常量，
// 因此列表 / 详情 / 按编码 / 生命周期各处的 `SELECT` 手写同一份列清单，
// 必须与 `MasterDataRow::from_row` 的字段一一对应，改动时同步。

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct MasterDataRefQuery {
    pub domain: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// V38.0 AC-10: 主数据生命周期状态枚举
/// 主数据生命周期状态
/// - Active: 活跃状态，正常使用
/// - Archived: 已归档，不可编辑但可查询
/// - PendingDestruction: 待销毁，已安排销毁计划
/// - Destroyed: 已销毁（软删除），数据保留但标记为已销毁
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleStatus {
    Active,
    Archived,
    PendingDestruction,
    Destroyed,
}

impl Display for LifecycleStatus {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            LifecycleStatus::Active => f.write_str("active"),
            LifecycleStatus::Archived => f.write_str("archived"),
            LifecycleStatus::PendingDestruction => f.write_str("pending_destruction"),
            LifecycleStatus::Destroyed => f.write_str("destroyed"),
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub struct MasterDataRef {
    pub master_data_id: String,
    pub tenant_id: String,
    pub domain: String,
    pub code: String,
    pub name: Option<String>,
    pub status: String,
    pub source_service: String,
    pub local_entity_type: Option<String>,
    pub local_entity_id: Option<String>,
    pub last_synced_at: chrono::DateTime<chrono::Utc>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    // V38.0 AC-10: 生命周期管理字段
    /// 归档时间
    pub archived_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 归档操作人
    pub archived_by: Option<String>,
    /// 归档原因
    pub archive_reason: Option<String>,
    /// 销毁计划时间
    pub destroy_scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 销毁原因
    pub destroy_reason: Option<String>,
    /// 销毁计划制定人
    pub destroy_scheduled_by: Option<String>,
    /// 实际销毁时间（软删除）
    pub destroyed_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 销毁操作人
    pub destroyed_by: Option<String>,
}

// ==================== 内部行映射 ====================

pub struct MasterDataRow {
    pub master_data_id: String,
    pub tenant_id: uuid::Uuid,
    pub domain: String,
    pub code: String,
    pub name: Option<String>,
    pub status: String,
    pub source_service: String,
    pub local_entity_type: Option<String>,
    pub local_entity_id: Option<uuid::Uuid>,
    pub last_synced_at: chrono::DateTime<chrono::Utc>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    // V38.0 AC-10: 生命周期管理字段
    pub archived_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 列类型是 uuid（`erp.erp_master_data_refs.archived_by`），此前声明成 Option<String>
    /// 会在有归档记录时解码失败；对外 JSON 仍以字符串形式返回，转换在 From 里做。
    pub archived_by: Option<uuid::Uuid>,
    pub archive_reason: Option<String>,
    pub destroy_scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    pub destroy_reason: Option<String>,
    pub destroy_scheduled_by: Option<uuid::Uuid>,
    pub destroyed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub destroyed_by: Option<uuid::Uuid>,
}

impl From<MasterDataRow> for MasterDataRef {
    fn from(row: MasterDataRow) -> Self {
        Self {
            master_data_id: row.master_data_id,
            tenant_id: row.tenant_id.to_string(),
            domain: row.domain,
            code: row.code,
            name: row.name,
            status: row.status,
            source_service: row.source_service,
            local_entity_type: row.local_entity_type,
            local_entity_id: row.local_entity_id.map(|id| id.to_string()),
            last_synced_at: row.last_synced_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            archived_at: row.archived_at,
            archived_by: row.archived_by.map(|id| id.to_string()),
            archive_reason: row.archive_reason,
            destroy_scheduled_at: row.destroy_scheduled_at,
            destroy_reason: row.destroy_reason,
            destroy_scheduled_by: row.destroy_scheduled_by.map(|id| id.to_string()),
            destroyed_at: row.destroyed_at,
            destroyed_by: row.destroyed_by.map(|id| id.to_string()),
        }
    }
}

impl<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> for MasterDataRow {
    fn from_row(row: &'r sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        // 严格解码：生命周期列缺失应当报错，而不是被 `.ok().flatten()` 吞成 None
        // （历史缺陷：SELECT 从不取这些列，导致归档/销毁信息永久返回 null 且无人察觉）
        Ok(Self {
            master_data_id: row.try_get("master_data_id")?,
            tenant_id: row.try_get("tenant_id")?,
            domain: row.try_get("domain")?,
            code: row.try_get("code")?,
            name: row.try_get("name")?,
            status: row.try_get("status")?,
            source_service: row.try_get("source_service")?,
            local_entity_type: row.try_get("local_entity_type")?,
            local_entity_id: row.try_get("local_entity_id")?,
            last_synced_at: row.try_get("last_synced_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            archived_at: row.try_get("archived_at")?,
            archived_by: row.try_get("archived_by")?,
            archive_reason: row.try_get("archive_reason")?,
            destroy_scheduled_at: row.try_get("destroy_scheduled_at")?,
            destroy_reason: row.try_get("destroy_reason")?,
            destroy_scheduled_by: row.try_get("destroy_scheduled_by")?,
            destroyed_at: row.try_get("destroyed_at")?,
            destroyed_by: row.try_get("destroyed_by")?,
        })
    }
}

// ==================== 查询参数归一 ====================

/// 空白查询参数视同未筛选（`?domain=%20` 不应静默查空）
pub(super) fn normalize_filter(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// 分页归一：页码 ≥ 1，每页 1..=100
pub(super) fn normalize_pagination(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    (page, page_size)
}

// ==================== 核心 CRUD Handlers ====================

/// 列出本地主数据引用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs",
    tag = "Master Data",
    operation_id = "list_master_data_refs",
    params(MasterDataRefQuery),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_master_data_refs(
    State(_state): State<ApiState>,
    Query(params): Query<MasterDataRefQuery>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<MasterDataRef>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    let offset = (page - 1).saturating_mul(page_size);
    let domain = normalize_filter(params.domain.as_deref());

    // 总数必须是「筛选后的全部行数」，不能拿当前页条数充数
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        r#"SELECT COUNT(*) FROM erp.erp_master_data_refs
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR domain = $1)"#
    ))
    .bind(domain.as_deref())
    .fetch_one(&mut **txn)
    .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("[erp-mdm] 统计本地主数据引用失败: {}", e);
            return ApiResponse::server_error("统计本地主数据引用失败");
        }
    };

    let rows = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status,
                  source_service, local_entity_type, local_entity_id,
                  last_synced_at, created_at, updated_at,
                  archived_at, archived_by, archive_reason,
                  destroy_scheduled_at, destroy_reason, destroy_scheduled_by,
                  destroyed_at, destroyed_by
           FROM erp.erp_master_data_refs
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR domain = $1)
           ORDER BY updated_at DESC, master_data_id
           LIMIT $2 OFFSET $3"#
    ))
    .bind(domain.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(data) => {
            let items: Vec<MasterDataRef> = data.into_iter().map(Into::into).collect();
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "本地主数据引用列表",
            )
        }
        Err(e) => {
            tracing::error!("[erp-mdm] 查询本地主数据引用失败: {}", e);
            ApiResponse::server_error("查询本地主数据引用失败")
        }
    }
}

/// 通过 master_data_id 查找本地主数据引用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/{master_data_id}",
    tag = "Master Data",
    operation_id = "get_master_data_ref",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "主数据引用不存在"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn get_master_data_ref(
    State(_state): State<ApiState>,
    Path(master_data_id): Path<String>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<MasterDataRef> {
    let master_data_id = master_data_id.trim().to_string();
    if master_data_id.is_empty() {
        return ApiResponse::bad_request("主数据ID不能为空");
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    match sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status,
                  source_service, local_entity_type, local_entity_id,
                  last_synced_at, created_at, updated_at,
                  archived_at, archived_by, archive_reason,
                  destroy_scheduled_at, destroy_reason, destroy_scheduled_by,
                  destroyed_at, destroyed_by
           FROM erp.erp_master_data_refs
           WHERE master_data_id = $1
             AND deleted_at IS NULL"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => ApiResponse::success(row.into(), "本地主数据引用"),
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::error!("[erp-mdm] 查询主数据引用失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// 通过 domain + code 查找本地主数据引用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/by-code/{domain}/{code}",
    tag = "Master Data",
    operation_id = "get_master_data_ref_by_code",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "主数据引用不存在"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn get_master_data_ref_by_code(
    State(_state): State<ApiState>,
    Path((domain, code)): Path<(String, String)>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<MasterDataRef> {
    let domain = domain.trim().to_string();
    let code = code.trim().to_string();
    if domain.is_empty() || code.is_empty() {
        return ApiResponse::bad_request("主数据域与编码不能为空");
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 表上只有 master_data_id 幂等唯一约束，domain+code 可能命中多行；
    // 显式排序 + LIMIT 1 保证多次调用结果一致（取最近更新的一条）
    match sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status,
                  source_service, local_entity_type, local_entity_id,
                  last_synced_at, created_at, updated_at,
                  archived_at, archived_by, archive_reason,
                  destroy_scheduled_at, destroy_reason, destroy_scheduled_by,
                  destroyed_at, destroyed_by
           FROM erp.erp_master_data_refs
           WHERE domain = $1 AND code = $2
             AND deleted_at IS NULL
           ORDER BY updated_at DESC, master_data_id
           LIMIT 1"#
    ))
    .bind(&domain)
    .bind(&code)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => ApiResponse::success(row.into(), "本地主数据引用"),
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::error!("[erp-mdm] 按编码查询主数据引用失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_filter() {
        assert_eq!(normalize_filter(None), None);
        assert_eq!(normalize_filter(Some("")), None);
        assert_eq!(normalize_filter(Some("   ")), None);
        assert_eq!(
            normalize_filter(Some(" customer ")),
            Some("customer".to_string())
        );
    }

    #[test]
    fn test_normalize_pagination_defaults() {
        assert_eq!(normalize_pagination(None, None), (1, DEFAULT_PAGE_SIZE));
    }

    #[test]
    fn test_normalize_pagination_guards() {
        // 页码 0/负数归一到 1；每页 0/负数归一到 1，超过上限截到 100
        assert_eq!(normalize_pagination(Some(0), Some(0)), (1, 1));
        assert_eq!(normalize_pagination(Some(-3), Some(-5)), (1, 1));
        assert_eq!(normalize_pagination(Some(2), Some(500)), (2, MAX_PAGE_SIZE));
    }

    #[test]
    fn test_lifecycle_status_display() {
        assert_eq!(LifecycleStatus::Active.to_string(), "active");
        assert_eq!(LifecycleStatus::Archived.to_string(), "archived");
        assert_eq!(
            LifecycleStatus::PendingDestruction.to_string(),
            "pending_destruction"
        );
        assert_eq!(LifecycleStatus::Destroyed.to_string(), "destroyed");
    }

    #[test]
    fn test_master_data_ref_serializes_lifecycle_fields() {
        let now = chrono::Utc::now();
        let actor_id = uuid::Uuid::new_v4();
        let row = MasterDataRow {
            master_data_id: "md-1".to_string(),
            tenant_id: uuid::Uuid::nil(),
            domain: "customer".to_string(),
            code: "C001".to_string(),
            name: Some("示例客户".to_string()),
            status: "archived".to_string(),
            source_service: "crm".to_string(),
            local_entity_type: Some("customer".to_string()),
            local_entity_id: Some(uuid::Uuid::nil()),
            last_synced_at: now,
            created_at: now,
            updated_at: now,
            archived_at: Some(now),
            // 列是 uuid，行结构按 uuid 存；对外 JSON 由 From 转成字符串
            archived_by: Some(actor_id),
            archive_reason: Some("数据过期".to_string()),
            destroy_scheduled_at: None,
            destroy_reason: None,
            destroy_scheduled_by: None,
            destroyed_at: None,
            destroyed_by: None,
        };
        let json = serde_json::to_value(MasterDataRef::from(row)).unwrap();
        // 生命周期字段必须真实出现在响应里（历史缺陷：永远 null）
        assert_eq!(json["status"], "archived");
        assert!(!json["archived_at"].is_null());
        assert_eq!(json["archived_by"], actor_id.to_string());
        assert_eq!(json["archive_reason"], "数据过期");
        assert!(json["destroy_scheduled_at"].is_null());
    }

    #[test]
    fn test_master_data_ref_query_deserialize() {
        let params: MasterDataRefQuery =
            serde_urlencoded::from_str("domain=product&page=2&page_size=50").unwrap();
        assert_eq!(params.domain.as_deref(), Some("product"));
        assert_eq!(params.page, Some(2));
        assert_eq!(params.page_size, Some(50));
    }
}
