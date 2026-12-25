use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::models::{CreateDepartmentRequest, Department, UpdateDepartmentRequest};
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_event::event::MasterDataAction;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/departments",
            get(list_departments).post(create_department),
        )
        .route("/departments/tree", get(get_department_tree))
        .route(
            "/departments/{id}",
            get(get_department)
                .put(update_department)
                .delete(delete_department),
        )
}

#[derive(Debug, Deserialize)]
pub struct DepartmentPaginationParams {
    pub page: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub org_id: Option<Uuid>,
}

/// 部门树查询参数（树接口一次性返回全量，只允许按公司/状态过滤）。
#[derive(Debug, Deserialize)]
pub struct DepartmentTreeParams {
    pub status: Option<String>,
    pub org_id: Option<Uuid>,
}

/// GET /departments/tree —— 部门树。
///
/// 背景：erp 的 `/api/erp/hr/departments/tree` 一直是把请求原样代理到
/// `/api/hrm/departments/tree`，而 HRM 侧只有 `/departments/{id}`，于是
/// `tree` 被当成 UUID 解析直接 400（erp 侧再把失败吞成空数组）。
/// 前端 `getDepartmentTree()` 要的是 `data: 节点数组（含 children）`，
/// 所以这里在服务端一次性取全量部门后按 `parent_id` 组装。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments/tree",
    tag = "departments",
    params(
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("org_id" = Option<Uuid>, Query, description = "公司ID过滤"),
    ),
    responses(
        (status = 200, description = "部门树", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_department_tree(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DepartmentTreeParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentRead).await {
        Ok(_) => {}
        Err(e) => return e,
    }

    // 请求事务内统一走 scope_with 复用 RLS 上下文（request-txn 门禁：禁止裸 txn 直用）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::from(e)),
    };

    let status_filter = params.status.clone();
    let org_id_filter = params.org_id;
    let rows = sqlx::query_as::<_, Department>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT id, tenant_id, org_id,
               CASE WHEN $3 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
               code, parent_id, manager_id, description, status, created_at, updated_at
        FROM hrm.departments
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR status = $1)
          AND ($2::uuid IS NULL OR org_id = $2)
        ORDER BY created_at ASC
        "#
    ))
    .bind(&status_filter)
    .bind(org_id_filter)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "部门树读作用域提交失败");
        return ApiResponse::server_error(&format!("部门树读作用域提交失败: {e}"));
    }

    match rows {
        Ok(departments) => {
            let total = departments.len();
            let tree = build_department_tree(departments);
            ApiResponse::success(
                serde_json::json!({ "items": tree, "total": total }),
                "获取部门树成功",
            )
        }
        Err(e) => {
            tracing::error!("获取部门树失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取部门树失败".to_string()))
        }
    }
}

/// 按 `parent_id` 组装树；找不到父节点的挂到根上（脏数据不至于丢失）。
fn build_department_tree(departments: Vec<Department>) -> Vec<serde_json::Value> {
    let ids: std::collections::HashSet<Uuid> = departments.iter().map(|d| d.id).collect();
    let mut children: std::collections::HashMap<Option<Uuid>, Vec<Department>> =
        std::collections::HashMap::new();
    for dept in departments {
        let key = dept.parent_id.filter(|p| ids.contains(p));
        children.entry(key).or_default().push(dept);
    }
    fn assemble(
        parent: Option<Uuid>,
        children: &mut std::collections::HashMap<Option<Uuid>, Vec<Department>>,
        depth: usize,
    ) -> Vec<serde_json::Value> {
        if depth > 32 {
            return Vec::new();
        }
        let nodes = children.remove(&parent).unwrap_or_default();
        nodes
            .into_iter()
            .map(|dept| {
                let mut value = serde_json::to_value(&dept).unwrap_or(serde_json::Value::Null);
                let kids = assemble(Some(dept.id), children, depth + 1);
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("children".to_string(), serde_json::Value::Array(kids));
                }
                value
            })
            .collect()
    }
    assemble(None, &mut children, 0)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments",
    tag = "departments",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("org_id" = Option<Uuid>, Query, description = "公司ID过滤"),
    ),
    responses(
        (status = 200, description = "部门列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_departments(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DepartmentPaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentRead).await {
        Ok(_) => {}
        Err(e) => return e,
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = params.status.clone();
    let org_id_filter = params.org_id;

    let result = sqlx::query_as::<_, Department>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT d.id, d.tenant_id, d.org_id,
               CASE WHEN $6 = 'en' THEN COALESCE(d.name_en, d.name) ELSE d.name END AS name,
               d.code, d.parent_id, d.manager_id, d.description, d.status, c.name AS company_name,
               d.created_at, d.updated_at
        FROM hrm.departments d
        LEFT JOIN hrm.companies c ON c.id = d.org_id AND c.deleted_at IS NULL
        WHERE d.deleted_at IS NULL
          AND ($1::text IS NULL OR d.name ILIKE $1 OR d.code ILIKE $1)
          AND ($2::text IS NULL OR d.status = $2)
          AND ($3::uuid IS NULL OR d.org_id = $3)
        ORDER BY d.created_at DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(org_id_filter)
    .bind(page_size)
    .bind(offset)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(departments) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*) FROM hrm.departments
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::uuid IS NULL OR org_id = $3)
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(org_id_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": departments,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取部门列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取部门列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取部门列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments",
    tag = "departments",
    request_body = CreateDepartmentRequest,
    responses(
        (status = 200, description = "部门创建成功", body = ApiResponse<Department>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_department(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateDepartmentRequest>,
) -> ApiResponse<Department> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentWrite).await {
        Ok(_) => {}
        Err(e) => return e,
    }
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 从 JWT claims 自动填充 tenant_id 和 org_id：写操作必须携带有效租户，
    // 缺失或零租户时返回 400，禁止把部门写入零 UUID 区间。
    let claims_tenant = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|t| !t.is_nil())
    {
        Some(t) => t,
        None => return ApiResponse::error(400, "缺少租户上下文：拒绝创建部门"),
    };
    let tenant_id = req.tenant_id.unwrap_or(claims_tenant);
    let org_id = req.org_id.unwrap_or(claims_tenant);

    let result = sqlx::query_as::<_, Department>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.departments (
            id, tenant_id, org_id, name, code, parent_id, manager_id, description, status, created_at, updated_at, name_en
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', $9, $10, $11)
        RETURNING id, tenant_id, org_id,
                  CASE WHEN $12 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                  code, parent_id, manager_id, description, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(tenant_id)
    .bind(org_id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(req.parent_id)
    .bind(req.manager_id)
    .bind(&req.description)
    .bind(now)
    .bind(now)
    .bind(&req.name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(department) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            // 发布 MDM 主数据事件
            let mdm_service = crate::services::mdm_event_service::MdmEventService::new();
            let dept_id = department.id;
            let dept_code = department.code.clone();
            let dept_name = department.name.clone();
            let parent_id = department.parent_id;
            let manager_id = department.manager_id;
            let org_id = department.org_id;
            let status = department.status.clone();
            tokio::spawn(async move {
                mdm_service
                    .publish_department_event(
                        claims
                            .tenant_id
                            .as_deref()
                            .and_then(|s| Uuid::parse_str(s).ok())
                            .unwrap_or(Uuid::nil()),
                        dept_id,
                        dept_code.as_deref(),
                        &dept_name,
                        parent_id,
                        manager_id,
                        org_id,
                        &status,
                        MasterDataAction::Created,
                        None,
                    )
                    .await;
            });

            ApiResponse::success(department, "部门创建成功")
        }
        Err(e) => {
            tracing::error!("创建部门失败: {}", e);
            ApiResponse::from(TopemsError::Internal("部门创建失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments/{id}",
    tag = "departments",
    params(
        ("id" = Uuid, Path, description = "部门ID"),
    ),
    responses(
        (status = 200, description = "部门详情", body = ApiResponse<Department>),
        (status = 404, description = "部门不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_department(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Department> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentRead).await {
        Ok(_) => {}
        Err(e) => return e,
    }
    let result = sqlx::query_as::<_, Department>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT id, tenant_id, org_id,
               CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
               code, parent_id, manager_id, description, status, created_at, updated_at
        FROM hrm.departments WHERE deleted_at IS NULL AND id = $1
        "#
    ))
    .bind(id)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(department)) => ApiResponse::success(department, "获取部门成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("部门不存在".to_string())),
        Err(e) => {
            tracing::error!("获取部门失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取部门失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments/{id}",
    tag = "departments",
    params(
        ("id" = Uuid, Path, description = "部门ID"),
    ),
    request_body = UpdateDepartmentRequest,
    responses(
        (status = 200, description = "部门更新成功", body = ApiResponse<Department>),
        (status = 404, description = "部门不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_department(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateDepartmentRequest>,
) -> ApiResponse<Department> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentWrite).await {
        Ok(_) => {}
        Err(e) => return e,
    }
    let existing = sqlx::query_as::<_, Department>(
        only_own_schema_query!("hrm", "SELECT id, tenant_id, org_id, name, code, parent_id, manager_id, description, status, created_at, updated_at FROM hrm.departments WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(d)) => d,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("部门不存在".to_string()))
        }
        Err(_) => return ApiResponse::from(TopemsError::Internal("查询部门失败".to_string())),
    };

    let name = req.name.unwrap_or(existing.name);
    let code = req.code.or(existing.code);
    let manager_id = req.manager_id.or(existing.manager_id);
    let description = req.description.or(existing.description);
    let status = req.status.unwrap_or(existing.status);
    let now = Utc::now();

    // 如果没有提供 org_id，使用 existing 的值
    let org_id = req.org_id.or(existing.org_id);

    // 如果没有提供 parent_id，使用 existing 的值
    let parent_id = req.parent_id.or(existing.parent_id);

    // 父节点不能是自己，也不能是自己的子孙：否则整枝从树里断开（build_department_tree 靠深度截断兜底，
    // 成环节点根本挂不到根上，页面上直接消失）。
    if let Some(new_parent) = parent_id {
        if new_parent == id {
            return ApiResponse::bad_request("上级部门不能是自己");
        }
        let cycle = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
            "hrm",
            r#"
            WITH RECURSIVE up AS (
                SELECT id, parent_id FROM hrm.departments
                WHERE id = $1 AND deleted_at IS NULL
                UNION ALL
                SELECT d.id, d.parent_id FROM hrm.departments d
                JOIN up ON d.id = up.parent_id
                WHERE d.deleted_at IS NULL
            )
            SELECT EXISTS (SELECT 1 FROM up WHERE id = $2)
            "#
        ))
        .bind(new_parent)
        .bind(id)
        .fetch_one(&mut **txn)
        .await;
        match cycle {
            Ok(true) => return ApiResponse::bad_request("上级部门不能是自己的下级部门"),
            Ok(false) => {}
            Err(e) => {
                tracing::error!("校验部门层级失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("校验部门层级失败".to_string()));
            }
        }
    }

    let result = sqlx::query_as::<_, Department>(only_own_schema_query!(
        "hrm",
        r#"
        UPDATE hrm.departments SET
            tenant_id = $2, org_id = $3, name = $4, code = $5, parent_id = $6, manager_id = $7,
            description = $8, status = $9, updated_at = $10, name_en = COALESCE($11, name_en)
        WHERE id = $1
        RETURNING id, tenant_id, org_id,
                  CASE WHEN $12 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                  code, parent_id, manager_id, description, status, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(existing.tenant_id)
    .bind(org_id)
    .bind(&name)
    .bind(&code)
    .bind(parent_id)
    .bind(manager_id)
    .bind(&description)
    .bind(&status)
    .bind(now)
    .bind(&req.name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(department) => {
            // D6（对齐 erp c843ad423）：先 commit——此前缺显式提交，UPDATE 随 Drop 回滚
            // 而 MDM 事件已发=幽灵事件。commit 成功后再发布。
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("更新部门事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            // 发布 MDM 主数据事件
            let mdm_service = crate::services::mdm_event_service::MdmEventService::new();
            let dept_id = department.id;
            let dept_code = department.code.clone();
            let dept_name = department.name.clone();
            let parent_id = department.parent_id;
            let manager_id = department.manager_id;
            let org_id = department.org_id;
            let status = department.status.clone();
            tokio::spawn(async move {
                mdm_service
                    .publish_department_event(
                        claims
                            .tenant_id
                            .as_deref()
                            .and_then(|s| Uuid::parse_str(s).ok())
                            .unwrap_or(Uuid::nil()),
                        dept_id,
                        dept_code.as_deref(),
                        &dept_name,
                        parent_id,
                        manager_id,
                        org_id,
                        &status,
                        MasterDataAction::Updated,
                        None,
                    )
                    .await;
            });

            ApiResponse::success(department, "部门更新成功")
        }
        Err(e) => {
            tracing::error!("更新部门失败: {}", e);
            ApiResponse::from(TopemsError::Internal("部门更新失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["hrm:department:read"])),
    path = "/departments/{id}",
    tag = "departments",
    params(
        ("id" = Uuid, Path, description = "部门ID"),
    ),
    responses(
        (status = 200, description = "部门删除成功"),
        (status = 404, description = "部门不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_department(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    match check_permission(&state.db, &claims, &ModulePermission::DepartmentWrite).await {
        Ok(_) => {}
        Err(e) => return e,
    }
    // 有下级部门或在职员工时不允许删除：软删父节点会让下级挂空（树里整枝消失）、
    // 员工 department_id 悬空。
    let children = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "hrm",
        "SELECT COUNT(*) FROM hrm.departments WHERE parent_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await;
    match children {
        Ok(0) => {}
        Ok(_) => return ApiResponse::error(409, "该部门下还有子部门，请先处理子部门"),
        Err(e) => {
            tracing::error!("校验部门子节点失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("校验部门子节点失败".to_string()));
        }
    }
    let members = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "hrm",
        "SELECT COUNT(*) FROM hrm.employees WHERE department_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await;
    match members {
        Ok(0) => {}
        Ok(_) => return ApiResponse::error(409, "该部门下还有员工，请先调整员工部门"),
        Err(e) => {
            tracing::error!("校验部门员工失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("校验部门员工失败".to_string()));
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "hrm",
        "UPDATE hrm.departments SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            // D6（对齐 erp c843ad423）：先 commit——此前缺显式提交，软删随 Drop 回滚
            // 而 MDM 删除事件已发=幽灵事件。commit 成功后再发布。
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("删除部门事务提交失败: {}", e);
                    return ApiResponse::<String>::server_error("事务提交失败");
                }
            }
            // 发布 MDM 主数据事件
            let mdm_service = crate::services::mdm_event_service::MdmEventService::new();
            let dept_id = id;
            tokio::spawn(async move {
                mdm_service
                    .publish_department_event(
                        claims
                            .tenant_id
                            .as_deref()
                            .and_then(|s| Uuid::parse_str(s).ok())
                            .unwrap_or(Uuid::nil()),
                        dept_id,
                        None,
                        "DELETED",
                        None,
                        None,
                        None,
                        "deleted",
                        MasterDataAction::Deleted,
                        None,
                    )
                    .await;
            });

            ApiResponse::success("".to_string(), "部门删除成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("部门不存在".to_string())),
        Err(e) => {
            tracing::error!("删除部门失败: {}", e);
            ApiResponse::from(TopemsError::Internal("部门删除失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_routes_returns_router() {
        let _router = create_routes();
    }

    #[test]
    fn test_department_pagination_params_deserialize_all_none() {
        let json = r#"{}"#;
        let params: DepartmentPaginationParams = serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.org_id.is_none());
    }

    #[test]
    fn test_department_pagination_params_deserialize_all_some() {
        let org_id = Uuid::new_v4();
        let json = format!(
            r#"{{"page":2,"page_size":50,"search":"研发","status":"active","org_id":"{}"}}"#,
            org_id
        );
        let params: DepartmentPaginationParams = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(params.page, Some(2));
        assert_eq!(params.page_size, Some(50));
        assert_eq!(params.search.as_deref(), Some("研发"));
        assert_eq!(params.status.as_deref(), Some("active"));
        assert_eq!(params.org_id, Some(org_id));
    }

    #[test]
    fn test_department_pagination_params_deserialize_partial() {
        let json = r#"{"search":"工程","status":"inactive"}"#;
        let params: DepartmentPaginationParams = serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert_eq!(params.search.as_deref(), Some("工程"));
        assert_eq!(params.status.as_deref(), Some("inactive"));
        assert!(params.org_id.is_none());
    }

    #[test]
    fn test_department_pagination_params_deserialize_empty_search() {
        let json = r#"{"search":""}"#;
        let params: DepartmentPaginationParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(params.search.as_deref(), Some(""));
    }
}
