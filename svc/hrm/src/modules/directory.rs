//! 企业通讯录只读目录（供 IM 等协作服务消费）。
//!
//! 与 `/employees`（HRM 管理端，要求 `hrm:employee:read`、返回解密全字段）的区别：
//! - 仅返回发起会话所需的最小非敏感字段（姓名/部门/职位），不含手机、邮箱、证件、薪资、地址；
//! - 仅返回已绑定系统账号（`user_id IS NOT NULL`）的员工，IM 会话以 IAM user_id 为准；
//! - 默认仅在职员工，可通过 `include_inactive=true` 放开；
//! - 认证即可读，不要求 `hrm:employee:read` 模块权限（企业通讯录是全员基础能力），
//!   但仍走租户 RLS / 超管跨租户口径，且不调用字段解密。
//!
//! 该路由在 `main.rs` 中单独挂载 `tenant_middleware`，不经过 `require_module_access`
//! 与 `require_scope_write`（GET 本就不触发写门）。

use axum::{extract::Extension, routing::get, Router};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::require_tenant;
use topems_shared_core::response::{ApiResponse, ListResponse};

use super::ApiState;

/// 通讯录条目（字段白名单，禁止加入任何敏感 PII）。
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DirectoryEntry {
    /// IAM 用户 ID；SQL 侧已过滤 `user_id IS NOT NULL`，列本身可空故按 Option 解码。
    pub user_id: Option<Uuid>,
    pub employee_id: Uuid,
    pub name: String,
    pub department_id: Option<Uuid>,
    pub department_name: Option<String>,
    pub position: Option<String>,
    /// HRM 暂无头像列，固定为 `null`；前端可用姓名首字占位。
    pub avatar_url: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct DirectoryQuery {
    /// 姓名/工号模糊搜索。
    #[param(example = "张三")]
    pub keyword: Option<String>,
    pub department_id: Option<Uuid>,
    #[param(example = 1)]
    pub page: Option<i64>,
    #[param(example = 20)]
    pub page_size: Option<i64>,
    /// 是否包含离职/停用员工；默认 `false`（仅在职）。
    pub include_inactive: Option<bool>,
    /// 精确按 IAM 用户过滤（供 `GET /im/contacts/{user_id}` 单人查询）。
    pub user_id: Option<Uuid>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/directory", get(list_directory))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/directory",
    tag = "directory",
    params(DirectoryQuery),
    responses(
        (status = 200, description = "获取企业通讯录成功", body = ListResponse<DirectoryEntry>),
        (status = 400, description = "缺少租户上下文"),
        (status = 401, description = "未授权"),
    )
)]
pub async fn list_directory(
    axum::extract::State(_state): axum::extract::State<ApiState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Query(q): axum::extract::Query<DirectoryQuery>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ListResponse<DirectoryEntry>> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");

    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let tenant_id = if claims.is_superuser {
        Uuid::nil()
    } else {
        match require_tenant(&claims, &headers) {
            Ok(tenant) => tenant,
            Err((code, msg)) => return ApiResponse::error(code, &msg),
        }
    };

    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let include_inactive = q.include_inactive.unwrap_or(false);

    let rows = sqlx::query_as::<_, DirectoryEntry>(
        r#"
        SELECT e.user_id,
               e.id AS employee_id,
               CASE WHEN $8 = 'en' THEN COALESCE(e.name_en, e.name) ELSE e.name END AS name,
               e.department_id,
               d.name AS department_name,
               e.position,
               NULL::text AS avatar_url
        FROM hrm.employees e
        LEFT JOIN hrm.departments d ON e.department_id = d.id
        WHERE e.deleted_at IS NULL
          AND e.user_id IS NOT NULL
          AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $1)
          AND ($2::bool OR e.status = 'active')
          AND ($3::text IS NULL OR e.name ILIKE $3 OR e.employee_number ILIKE $3)
          AND ($4::uuid IS NULL OR e.department_id = $4)
          AND ($5::uuid IS NULL OR e.user_id = $5)
        ORDER BY e.name ASC
        LIMIT $6 OFFSET $7
        "#,
    )
    .bind(tenant_id)
    .bind(include_inactive)
    .bind(&keyword)
    .bind(q.department_id)
    .bind(q.user_id)
    .bind(page_size)
    .bind(offset)
    .bind(topems_shared_core::locale::Locale::from_headers(&headers).as_sql())
    .fetch_all(&mut **txn)
    .await;

    let total = match sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM hrm.employees e
        WHERE e.deleted_at IS NULL
          AND e.user_id IS NOT NULL
          AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $1)
          AND ($2::bool OR e.status = 'active')
          AND ($3::text IS NULL OR e.name ILIKE $3 OR e.employee_number ILIKE $3)
          AND ($4::uuid IS NULL OR e.department_id = $4)
          AND ($5::uuid IS NULL OR e.user_id = $5)
        "#,
    )
    .bind(tenant_id)
    .bind(include_inactive)
    .bind(&keyword)
    .bind(q.department_id)
    .bind(q.user_id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("获取企业通讯录总数失败: {}", e);
            return ApiResponse::server_error("获取企业通讯录总数失败");
        }
    };

    match rows {
        Ok(items) => ApiResponse::success(
            ListResponse::with_pagination(items, total, page, page_size),
            "获取企业通讯录成功",
        ),
        Err(e) => {
            tracing::error!("查询企业通讯录失败: {e}");
            ApiResponse::from(topems_shared_core::TopemsError::Internal(
                "获取企业通讯录失败".to_string(),
            ))
        }
    }
}
