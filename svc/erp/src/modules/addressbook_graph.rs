// ERP · 通讯录社交层（分组 / 收藏 / 标签 / 导入导出任务）
//
// 背景：addressbook.rs 的读路径（联系人列表/详情/搜索/部门树/导出）已真读 HRM，
// 但社交层 40 个端点此前统一返回 `{"items":[],"total":0}` 的空信封 —— 调用方无法
// 区分「没有数据」与「功能不存在」。本模块把能落到 ERP 侧数据模型的部分接真：
//
//   真实现：分组（父子/成员/排序/复制/移动）、收藏（按用户/排序）、标签（含关联）、
//           批量打标签/批量入组、导入模板与校验、导出任务（真生成 CSV）、重复检测
//   501   ：共享授权（shared / sharees / share）、导入执行与批量改删、合并重复
//           —— 这些需要「写 HRM 员工主数据」或「跨服务的用户授权模型」，ERP 侧
//           没有相应写能力，不能假装成功。
//
// 联系人本体（姓名/电话/邮箱/部门）始终来自 HRM，本模块只存 contact_id 软引用。

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;

// ─────────────────────────── 通用工具 ───────────────────────────

/// 请求事务已经由中间件注入；缺失属于服务端装配问题，不是客户端错误。
fn txn_missing() -> TopemsError {
    TopemsError::Internal("数据库事务上下文缺失：请求事务未注入".to_string())
}

fn internal(context: &str, e: impl std::fmt::Display) -> TopemsError {
    TopemsError::internal(context, e)
}

fn bad_request(msg: &str) -> TopemsError {
    TopemsError::ValidationFailed(msg.to_string())
}

fn not_found(msg: &str) -> TopemsError {
    TopemsError::ResourceNotFound(msg.to_string())
}

fn conflict(msg: &str) -> TopemsError {
    TopemsError::ResourceAlreadyExists(msg.to_string())
}

fn not_implemented(reason: &str) -> ApiResponse<Value> {
    ApiResponse::error(
        501,
        &format!(
            "{}（ERP 通讯录社交层：该项依赖外部写能力，已停止返回空信封）",
            reason
        ),
    )
}

fn ok(data: Value, msg: &str) -> ApiResponse<Value> {
    ApiResponse::success(data, msg)
}

fn field_str(body: &Value, key: &str) -> Option<String> {
    body.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn field_uuid(body: &Value, key: &str) -> Option<Uuid> {
    field_str(body, key).and_then(|s| Uuid::parse_str(&s).ok())
}

fn field_strings(body: &Value, key: &str) -> Vec<String> {
    body.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn field_uuid_list(body: &Value, key: &str) -> Vec<Uuid> {
    field_strings(body, key)
        .iter()
        .filter_map(|s| Uuid::parse_str(s).ok())
        .collect()
}

fn parse_uuid(raw: &str, what: &str) -> Result<Uuid, TopemsError> {
    Uuid::parse_str(raw.trim()).map_err(|_| bad_request(&format!("{}不是合法 UUID", what)))
}

fn contact_type_of(body: &Value) -> String {
    field_str(body, "contact_type").unwrap_or_else(|| "employee".to_string())
}

/// 请求事务 + 租户作用域包装。
/// 宏内提供 `scope`（`ScopedTxn`），body 需产出 `Result<ApiResponse<Value>, TopemsError>`；
/// 成功才提交，失败自动回滚（`Transaction` drop）。
macro_rules! in_scope {
    ($state:expr, $txn:expr, $scope:ident, $body:block) => {{
        let mut guard = $txn.lock().await;
        let Some(txn) = guard.as_mut() else {
            return ApiResponse::from(txn_missing());
        };
        let mut $scope = match $state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(e) => return ApiResponse::from(internal("开启事务失败", e)),
        };
        let out: Result<ApiResponse<Value>, TopemsError> = async { $body }.await;
        match out {
            Ok(resp) => match $scope.commit().await {
                Ok(()) => resp,
                Err(e) => ApiResponse::from(internal("提交事务失败", e)),
            },
            Err(e) => ApiResponse::from(e),
        }
    }};
}

/// HRM 联系人速查表：contact_id -> (name, phone/email)，用于给本地关联补显示名。
/// HRM 不可用时返回空表，关联仍可用（只是名字为空），不让读路径被上游拖死。
async fn hrm_lookup(
    state: &ApiState,
    headers: &HeaderMap,
) -> std::collections::HashMap<String, (String, String)> {
    let mut map = std::collections::HashMap::new();
    let mut hrm = (*state.hrm_client).clone();
    if let Some(tid) = headers
        .get("x-tenant-id")
        .and_then(|h| h.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        hrm.add_header("x-tenant-id", tid);
    }
    if let Ok(employees) = hrm.list_employees().await {
        for e in employees {
            let hint = e
                .phone
                .clone()
                .or_else(|| e.email.clone())
                .unwrap_or_default();
            map.insert(e.id.to_string(), (e.name.clone(), hint));
        }
    }
    if let Ok(departments) = hrm.list_departments().await {
        for d in departments {
            map.insert(d.id.to_string(), (d.name.clone(), String::new()));
        }
    }
    map
}

fn display_name(map: &std::collections::HashMap<String, (String, String)>, id: &str) -> String {
    map.get(id).map(|(n, _)| n.clone()).unwrap_or_default()
}

fn display_hint(map: &std::collections::HashMap<String, (String, String)>, id: &str) -> String {
    map.get(id).map(|(_, h)| h.clone()).unwrap_or_default()
}

// ─────────────────────────── 分组 ───────────────────────────

#[derive(Deserialize)]
pub struct GroupQuery {
    include_contacts: Option<bool>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "创建分组"), (status = 400, description = "参数错误"), (status = 409, description = "同级重名"))
)]
pub async fn create_group(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let name = match field_str(&body, "name") {
        Some(n) => n,
        None => return ApiResponse::from(bad_request("分组名称不能为空")),
    };
    let parent_id = match field_str(&body, "parent_id") {
        Some(raw) => match parse_uuid(&raw, "父分组 ID") {
            Ok(id) => Some(id),
            Err(e) => return ApiResponse::from(e),
        },
        None => None,
    };
    let description = field_str(&body, "description");
    let sort_order = i32::try_from(body.get("sort_order").and_then(Value::as_i64).unwrap_or(0))
        .unwrap_or(i32::MAX);

    in_scope!(state, txn_arc, scope, {
        if let Some(pid) = parent_id {
            let exists: Option<Uuid> =
                sqlx::query_scalar("SELECT id FROM erp.addressbook_groups WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL")
                    .bind(pid)
                    .bind(tenant_id)
                    .fetch_optional(&mut scope)
                    .await
                    .map_err(|e| internal("校验父分组失败", e))?;
            if exists.is_none() {
                return Err(not_found("父分组不存在"));
            }
        }
        let row = sqlx::query(
            r#"INSERT INTO erp.addressbook_groups
                   (tenant_id, parent_id, name, description, sort_order, created_by)
               VALUES ($1, $2, $3, $4, $5, $6)
               RETURNING id, name, parent_id, description, sort_order, is_shared, created_at"#,
        )
        .bind(tenant_id)
        .bind(parent_id)
        .bind(&name)
        .bind(description)
        .bind(sort_order)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await;
        match row {
            Ok(r) => Ok(ok(group_row_json(&r), "创建分组成功")),
            Err(e) if is_unique_violation(&e) => Err(conflict("同级下已存在同名分组")),
            Err(e) => Err(internal("创建分组失败", e)),
        }
    })
}

fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

fn group_row_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.try_get::<Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
        "name": row.try_get::<String, _>("name").unwrap_or_default(),
        "parent_id": row.try_get::<Option<Uuid>, _>("parent_id").ok().flatten().map(|v| v.to_string()),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "sort_order": row.try_get::<i32, _>("sort_order").unwrap_or(0),
        "is_shared": row.try_get::<bool, _>("is_shared").unwrap_or(false),
        "member_count": row.try_get::<i64, _>("member_count").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok().map(|v| v.to_rfc3339()),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/groups/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    responses((status = 200, description = "分组详情"), (status = 404, description = "不存在"))
)]
pub async fn get_group(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"SELECT g.id, g.name, g.parent_id, g.description, g.sort_order, g.is_shared, g.created_at,
                      (SELECT count(*) FROM erp.addressbook_group_contacts c
                        WHERE c.group_id = g.id AND c.tenant_id = g.tenant_id) AS member_count
               FROM erp.addressbook_groups g
               WHERE g.id = $1 AND g.tenant_id = $2 AND g.deleted_at IS NULL"#,
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("查询分组失败", e))?;
        match row {
            Some(r) => Ok(ok(group_row_json(&r), "查询分组成功")),
            None => Err(not_found("分组不存在")),
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/groups/tree",
    tag = "AddressBook",
    responses((status = 200, description = "分组树"))
)]
pub async fn group_tree(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT g.id, g.name, g.parent_id, g.description, g.sort_order, g.is_shared, g.created_at,
                      (SELECT count(*) FROM erp.addressbook_group_contacts c
                        WHERE c.group_id = g.id AND c.tenant_id = g.tenant_id) AS member_count
               FROM erp.addressbook_groups g
               WHERE g.tenant_id = $1 AND g.deleted_at IS NULL
               ORDER BY g.sort_order, g.name"#,
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询分组树失败", e))?;

        let mut nodes: Vec<(Option<Uuid>, Value)> = Vec::new();
        for r in &rows {
            let mut v = group_row_json(r);
            if let Value::Object(ref mut m) = v {
                m.insert("children".into(), json!([]));
            }
            nodes.push((r.try_get::<Option<Uuid>, _>("parent_id").ok().flatten(), v));
        }
        // 自底向上挂载：按「能被挂上的层数」迭代，直到不再变化（深度通常 < 10）。
        let mut children_of: std::collections::HashMap<Uuid, Vec<Value>> =
            std::collections::HashMap::new();
        let mut roots: Vec<Value> = Vec::new();
        let ids: std::collections::HashSet<Uuid> = rows
            .iter()
            .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
            .collect();
        for (parent, v) in nodes {
            let self_id = v
                .get("id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            match (parent, self_id) {
                (Some(pid), Some(sid)) if ids.contains(&pid) && pid != sid => {
                    children_of.entry(pid).or_default().push(v);
                }
                _ => roots.push(v),
            }
        }
        fn attach(v: &mut Value, children: &mut std::collections::HashMap<Uuid, Vec<Value>>) {
            let Some(id) = v
                .get("id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                return;
            };
            if let Some(mut kids) = children.remove(&id) {
                for k in kids.iter_mut() {
                    attach(k, children);
                }
                if let Value::Object(ref mut m) = v {
                    m.insert("children".into(), Value::Array(kids));
                }
            }
        }
        for r in roots.iter_mut() {
            attach(r, &mut children_of);
        }
        Ok(ok(
            json!({ "items": roots, "total": roots.len() }),
            "查询分组树成功",
        ))
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    request_body = Value,
    responses((status = 200, description = "更新成功"), (status = 404, description = "不存在"), (status = 409, description = "同级重名"))
)]
pub async fn update_group(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let name = field_str(&body, "name");
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    let sort_order = body
        .get("sort_order")
        .and_then(Value::as_i64)
        .map(|v| i32::try_from(v).unwrap_or(i32::MAX));
    let parent_id = match body.get("parent_id") {
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) if !s.trim().is_empty() => match parse_uuid(s, "父分组 ID") {
            Ok(v) => Some(Some(v)),
            Err(e) => return ApiResponse::from(e),
        },
        _ => None,
    };

    in_scope!(state, txn_arc, scope, {
        let current: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM erp.addressbook_groups WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("校验分组失败", e))?;
        if current.is_none() {
            return Err(not_found("分组不存在"));
        }
        if let Some(Some(pid)) = parent_id {
            if pid == gid {
                return Err(bad_request("分组不能挂在自己下面"));
            }
        }
        let row = sqlx::query(
            r#"UPDATE erp.addressbook_groups
                  SET name = COALESCE($3, name),
                      description = COALESCE($4, description),
                      sort_order = COALESCE($5, sort_order),
                      parent_id = CASE WHEN $6::boolean THEN $7::uuid ELSE parent_id END,
                      updated_at = now()
                WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
                RETURNING id, name, parent_id, description, sort_order, is_shared, created_at"#,
        )
        .bind(gid)
        .bind(tenant_id)
        .bind(name)
        .bind(description)
        .bind(sort_order)
        .bind(parent_id.is_some())
        .bind(parent_id.flatten())
        .fetch_one(&mut scope)
        .await;
        match row {
            Ok(r) => Ok(ok(group_row_json(&r), "更新分组成功")),
            Err(e) if is_unique_violation(&e) => Err(conflict("同级下已存在同名分组")),
            Err(e) => Err(internal("更新分组失败", e)),
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    responses((status = 200, description = "删除成功"), (status = 404, description = "不存在"))
)]
pub async fn delete_group(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        // 子分组上移一层，避免删除父组时把子树一起藏掉。
        sqlx::query(
            "UPDATE erp.addressbook_groups SET parent_id = (SELECT parent_id FROM erp.addressbook_groups WHERE id = $1), updated_at = now()
              WHERE parent_id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(gid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("上移子分组失败", e))?;

        let done = sqlx::query(
            "UPDATE erp.addressbook_groups SET deleted_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(gid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("删除分组失败", e))?;
        if done.rows_affected() == 0 {
            return Err(not_found("分组不存在"));
        }
        Ok(ok(
            json!({ "id": gid.to_string(), "deleted": true }),
            "删除分组成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/move",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "移动成功"))
)]
pub async fn move_groups(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut ids = field_uuid_list(&body, "group_ids");
    if ids.is_empty() {
        if let Some(one) = field_uuid(&body, "id") {
            ids.push(one);
        }
    }
    if ids.is_empty() {
        return ApiResponse::from(bad_request("group_ids 不能为空"));
    }
    let parent_id = match body.get("parent_id") {
        Some(Value::Null) => None,
        Some(Value::String(s)) if !s.trim().is_empty() => match parse_uuid(s, "目标父分组 ID")
        {
            Ok(v) => Some(v),
            Err(e) => return ApiResponse::from(e),
        },
        _ => None,
    };

    in_scope!(state, txn_arc, scope, {
        if let Some(pid) = parent_id {
            let exists: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM erp.addressbook_groups WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
            )
            .bind(pid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await
            .map_err(|e| internal("校验目标分组失败", e))?;
            if exists.is_none() {
                return Err(not_found("目标父分组不存在"));
            }
            if ids.contains(&pid) {
                return Err(bad_request("不能把分组移动到它自己下面"));
            }
        }
        let affected = sqlx::query(
            "UPDATE erp.addressbook_groups SET parent_id = $1, updated_at = now()
              WHERE id = ANY($2) AND tenant_id = $3 AND deleted_at IS NULL",
        )
        .bind(parent_id)
        .bind(&ids)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("移动分组失败", e))?
        .rows_affected();
        Ok(ok(json!({ "moved": affected }), "移动分组成功"))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/copy",
    tag = "AddressBook",
    params(("id" = String, Path, description = "源分组 ID")),
    request_body = Value,
    responses((status = 200, description = "复制成功"), (status = 404, description = "源分组不存在"))
)]
pub async fn copy_group(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let new_name = field_str(&body, "name");
    let parent_id = field_uuid(&body, "parent_id");

    in_scope!(state, txn_arc, scope, {
        let src = sqlx::query(
            "SELECT name, description, parent_id FROM erp.addressbook_groups
              WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("查询源分组失败", e))?;
        let Some(src) = src else {
            return Err(not_found("源分组不存在"));
        };
        let src_name: String = src.try_get("name").unwrap_or_default();
        let name = new_name.unwrap_or_else(|| format!("{} - 副本", src_name));
        let desc: Option<String> = src.try_get("description").ok().flatten();
        let new_parent: Option<Uuid> =
            parent_id.or_else(|| src.try_get::<Option<Uuid>, _>("parent_id").ok().flatten());

        let new_id: Uuid = sqlx::query_scalar(
            r#"INSERT INTO erp.addressbook_groups (tenant_id, parent_id, name, description, created_by)
               VALUES ($1, $2, $3, $4, $5) RETURNING id"#,
        )
        .bind(tenant_id)
        .bind(new_parent)
        .bind(&name)
        .bind(desc)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                conflict("同级下已存在同名分组")
            } else {
                internal("复制分组失败", e)
            }
        })?;

        let copied = sqlx::query(
            r#"INSERT INTO erp.addressbook_group_contacts (tenant_id, group_id, contact_id, contact_type, sort_order, added_by)
               SELECT tenant_id, $1, contact_id, contact_type, sort_order, $3
                 FROM erp.addressbook_group_contacts
                WHERE group_id = $2 AND tenant_id = $4
               ON CONFLICT (group_id, contact_id, contact_type) DO NOTHING"#,
        )
        .bind(new_id)
        .bind(gid)
        .bind(created_by)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("复制分组成员失败", e))?
        .rows_affected();

        Ok(ok(
            json!({ "id": new_id.to_string(), "name": name, "copied_members": copied }),
            "复制分组成功",
        ))
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/sort",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    request_body = Value,
    responses((status = 200, description = "组内成员排序成功"))
)]
pub async fn sort_group_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let order = field_strings(&body, "contact_ids");
    if order.is_empty() {
        return ApiResponse::from(bad_request("contact_ids 不能为空"));
    }
    in_scope!(state, txn_arc, scope, {
        let mut affected = 0u64;
        for (idx, cid) in order.iter().enumerate() {
            affected += sqlx::query(
                "UPDATE erp.addressbook_group_contacts SET sort_order = $1
                  WHERE group_id = $2 AND tenant_id = $3 AND contact_id = $4",
            )
            .bind(i32::try_from(idx).unwrap_or(i32::MAX))
            .bind(gid)
            .bind(tenant_id)
            .bind(cid)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("组内成员排序失败", e))?
            .rows_affected();
        }
        Ok(ok(json!({ "updated": affected }), "组内成员排序成功"))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/sort-batch",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "分组排序成功"))
)]
pub async fn sort_groups_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 支持 {"items":[{"id":"..","sort_order":1}]} 与 {"ids":[".."]}（按数组顺序）
    let mut pairs: Vec<(Uuid, i32)> = Vec::new();
    if let Some(items) = body.get("items").and_then(Value::as_array) {
        for item in items {
            if let (Some(id), Some(ord)) = (
                field_uuid(item, "id"),
                item.get("sort_order").and_then(Value::as_i64),
            ) {
                pairs.push((id, i32::try_from(ord).unwrap_or(i32::MAX)));
            }
        }
    }
    if pairs.is_empty() {
        for (idx, id) in field_uuid_list(&body, "ids").into_iter().enumerate() {
            pairs.push((id, i32::try_from(idx).unwrap_or(i32::MAX)));
        }
    }
    if pairs.is_empty() {
        return ApiResponse::from(bad_request("items 或 ids 不能为空"));
    }
    in_scope!(state, txn_arc, scope, {
        let mut affected = 0u64;
        for (id, ord) in pairs {
            affected += sqlx::query(
                "UPDATE erp.addressbook_groups SET sort_order = $1, updated_at = now()
                  WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL",
            )
            .bind(ord)
            .bind(id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("分组排序失败", e))?
            .rows_affected();
        }
        Ok(ok(json!({ "updated": affected }), "分组排序成功"))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/groups/{id}/contacts",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    responses((status = 200, description = "分组成员"))
)]
pub async fn list_group_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let lookup = hrm_lookup(&state, &headers).await;
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT c.contact_id, c.contact_type, c.sort_order, c.created_at
                 FROM erp.addressbook_group_contacts c
                 JOIN erp.addressbook_groups g ON g.id = c.group_id
                WHERE c.group_id = $1 AND c.tenant_id = $2 AND g.deleted_at IS NULL
                ORDER BY c.sort_order, c.created_at"#,
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询分组成员失败", e))?;
        let items: Vec<Value> = rows
            .iter()
            .map(|r| {
                let cid: String = r.try_get("contact_id").unwrap_or_default();
                json!({
                    "id": cid,
                    "contact_id": cid,
                    "contact_type": r.try_get::<String, _>("contact_type").unwrap_or_default(),
                    "name": display_name(&lookup, &cid),
                    "phone": display_hint(&lookup, &cid),
                    "sort_order": r.try_get::<i32, _>("sort_order").unwrap_or(0),
                })
            })
            .collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询分组成员成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/contacts",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    request_body = Value,
    responses((status = 200, description = "加入成功"))
)]
pub async fn add_group_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let added_by = Uuid::parse_str(&claims.sub).ok();
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let mut contact_ids = field_strings(&body, "contact_ids");
    if contact_ids.is_empty() {
        if let Some(one) = field_str(&body, "contact_id") {
            contact_ids.push(one);
        }
    }
    if contact_ids.is_empty() {
        return ApiResponse::from(bad_request("contact_ids 不能为空"));
    }
    let ctype = contact_type_of(&body);

    in_scope!(state, txn_arc, scope, {
        let exists: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM erp.addressbook_groups WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("校验分组失败", e))?;
        if exists.is_none() {
            return Err(not_found("分组不存在"));
        }
        // sort_order 追加到组末尾，保持手工排序稳定。
        let base: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM erp.addressbook_group_contacts WHERE group_id = $1 AND tenant_id = $2",
        )
        .bind(gid)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "base 统计失败，按 0 展示");
            0
        });

        let mut added = 0u64;
        for (idx, cid) in contact_ids.iter().enumerate() {
            added += sqlx::query(
                r#"INSERT INTO erp.addressbook_group_contacts (tenant_id, group_id, contact_id, contact_type, sort_order, added_by)
                   VALUES ($1, $2, $3, $4, $5, $6)
                   ON CONFLICT (group_id, contact_id, contact_type) DO NOTHING"#,
            )
            .bind(tenant_id)
            .bind(gid)
            .bind(cid)
            .bind(&ctype)
            .bind(base.saturating_add(i32::try_from(idx).unwrap_or(i32::MAX)))
            .bind(added_by)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("加入分组成员失败", e))?
            .rows_affected();
        }
        Ok(ok(
            json!({ "added": added, "skipped": u64::try_from(contact_ids.len()).unwrap_or(u64::MAX).saturating_sub(added) }),
            "加入分组成员成功",
        ))
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/contacts",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    responses((status = 200, description = "移除成功"))
)]
pub async fn remove_group_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Query(q): Query<ContactQuery>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let cids: Vec<String> = q
        .contact_ids
        .as_deref()
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let Some(one) = q.contact_id.clone().or_else(|| cids.first().cloned()) else {
        return ApiResponse::from(bad_request("需要 contact_id 或 contact_ids=id1,id2"));
    };
    let targets: Vec<String> = if cids.is_empty() { vec![one] } else { cids };

    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_group_contacts
              WHERE group_id = $1 AND tenant_id = $2 AND contact_id = ANY($3)",
        )
        .bind(gid)
        .bind(tenant_id)
        .bind(&targets)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("移除分组成员失败", e))?
        .rows_affected();
        Ok(ok(json!({ "removed": removed }), "移除分组成员成功"))
    })
}

#[derive(Deserialize)]
pub struct ContactQuery {
    contact_id: Option<String>,
    contact_ids: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/contacts/batch",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID")),
    request_body = Value,
    responses((status = 200, description = "批量加入成功"))
)]
pub async fn batch_add_group_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    add_group_contacts(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Path(id),
        Json(body),
    )
    .await
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/groups/{id}/contacts/{cid}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "分组 ID"), ("cid" = String, Path, description = "联系人 ID")),
    responses((status = 200, description = "移除成功"))
)]
pub async fn remove_group_contact(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, cid)): Path<(String, String)>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let gid = match parse_uuid(&id, "分组 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_group_contacts WHERE group_id = $1 AND tenant_id = $2 AND contact_id = $3",
        )
        .bind(gid)
        .bind(tenant_id)
        .bind(&cid)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("移除分组成员失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("该联系人不在分组内"));
        }
        Ok(ok(json!({ "removed": removed }), "移除分组成员成功"))
    })
}

// ─────────────────────────── 收藏 ───────────────────────────

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/favorites",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "收藏成功"), (status = 400, description = "参数错误"))
)]
pub async fn add_favorite(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(bad_request("当前登录用户不是合法 UUID，无法建立收藏")),
    };
    let contact_id = match field_str(&body, "contact_id") {
        Some(v) => v,
        None => return ApiResponse::from(bad_request("contact_id 不能为空")),
    };
    let ctype = contact_type_of(&body);
    let sort_order = i32::try_from(body.get("sort_order").and_then(Value::as_i64).unwrap_or(0))
        .unwrap_or(i32::MAX);

    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"INSERT INTO erp.addressbook_favorites (tenant_id, user_id, contact_id, contact_type, sort_order)
               VALUES ($1, $2, $3, $4, $5)
               ON CONFLICT (tenant_id, user_id, contact_id, contact_type)
               DO UPDATE SET sort_order = EXCLUDED.sort_order
               RETURNING id, contact_id, contact_type, sort_order"#,
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(&contact_id)
        .bind(&ctype)
        .bind(sort_order)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| internal("添加收藏失败", e))?;
        Ok(ok(
            json!({
                "id": row.try_get::<Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
                "contact_id": row.try_get::<String, _>("contact_id").unwrap_or_default(),
                "contact_type": row.try_get::<String, _>("contact_type").unwrap_or_default(),
                "sort_order": row.try_get::<i32, _>("sort_order").unwrap_or(0),
            }),
            "添加收藏成功",
        ))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/favorites",
    tag = "AddressBook",
    responses((status = 200, description = "收藏列表"))
)]
pub async fn list_favorites(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Ok(user_id) = Uuid::parse_str(&claims.sub) else {
        return ok(json!({ "items": [], "total": 0 }), "当前用户无收藏");
    };
    let lookup = hrm_lookup(&state, &headers).await;
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT id, contact_id, contact_type, sort_order FROM erp.addressbook_favorites
                WHERE tenant_id = $1 AND user_id = $2 ORDER BY sort_order, created_at"#,
        )
        .bind(tenant_id)
        .bind(user_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询收藏失败", e))?;
        let items: Vec<Value> = rows
            .iter()
            .map(|r| {
                let cid: String = r.try_get("contact_id").unwrap_or_default();
                json!({
                    "id": r.try_get::<Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
                    "contact_id": cid,
                    "contact_type": r.try_get::<String, _>("contact_type").unwrap_or_default(),
                    "name": display_name(&lookup, &cid),
                    "sort_order": r.try_get::<i32, _>("sort_order").unwrap_or(0),
                })
            })
            .collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询收藏成功",
        ))
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/favorites/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "收藏 ID")),
    responses((status = 200, description = "取消收藏"), (status = 404, description = "不存在"))
)]
pub async fn delete_favorite(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Ok(user_id) = Uuid::parse_str(&claims.sub) else {
        return ApiResponse::from(bad_request("当前登录用户不是合法 UUID"));
    };
    let fid = match parse_uuid(&id, "收藏 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_favorites WHERE id = $1 AND tenant_id = $2 AND user_id = $3",
        )
        .bind(fid)
        .bind(tenant_id)
        .bind(user_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("取消收藏失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("收藏不存在"));
        }
        Ok(ok(json!({ "removed": removed }), "取消收藏成功"))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/favorites/sort",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "收藏排序成功"))
)]
pub async fn sort_favorites(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let Ok(user_id) = Uuid::parse_str(&claims.sub) else {
        return ApiResponse::from(bad_request("当前登录用户不是合法 UUID"));
    };
    let ids = field_uuid_list(&body, "ids");
    if ids.is_empty() {
        return ApiResponse::from(bad_request("ids 不能为空"));
    }
    in_scope!(state, txn_arc, scope, {
        let mut updated = 0u64;
        for (idx, fid) in ids.iter().enumerate() {
            updated += sqlx::query(
                "UPDATE erp.addressbook_favorites SET sort_order = $1 WHERE id = $2 AND tenant_id = $3 AND user_id = $4",
            )
            .bind(i32::try_from(idx).unwrap_or(i32::MAX))
            .bind(fid)
            .bind(tenant_id)
            .bind(user_id)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("收藏排序失败", e))?
            .rows_affected();
        }
        Ok(ok(json!({ "updated": updated }), "收藏排序成功"))
    })
}

// ─────────────────────────── 标签 ───────────────────────────

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/tags",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "创建标签"), (status = 409, description = "重名"))
)]
pub async fn create_tag(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let name = match field_str(&body, "name") {
        Some(v) => v,
        None => return ApiResponse::from(bad_request("标签名称不能为空")),
    };
    let color = field_str(&body, "color");
    let description = field_str(&body, "description");
    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"INSERT INTO erp.addressbook_tags (tenant_id, name, color, description, created_by)
               VALUES ($1, $2, $3, $4, $5)
               RETURNING id, name, color, description, created_at"#,
        )
        .bind(tenant_id)
        .bind(&name)
        .bind(color)
        .bind(description)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await;
        match row {
            Ok(r) => Ok(ok(tag_row_json(&r), "创建标签成功")),
            Err(e) if is_unique_violation(&e) => Err(conflict("标签名称已存在")),
            Err(e) => Err(internal("创建标签失败", e)),
        }
    })
}

fn tag_row_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.try_get::<Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
        "name": row.try_get::<String, _>("name").unwrap_or_default(),
        "color": row.try_get::<Option<String>, _>("color").ok().flatten(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "contact_count": row.try_get::<i64, _>("contact_count").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok().map(|v| v.to_rfc3339()),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/tags",
    tag = "AddressBook",
    responses((status = 200, description = "标签列表"))
)]
pub async fn list_tags(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT t.id, t.name, t.color, t.description, t.created_at,
                      (SELECT count(*) FROM erp.addressbook_contact_tags ct WHERE ct.tag_id = t.id) AS contact_count
                 FROM erp.addressbook_tags t
                WHERE t.tenant_id = $1 AND t.deleted_at IS NULL
                ORDER BY t.name"#,
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询标签失败", e))?;
        let items: Vec<Value> = rows.iter().map(tag_row_json).collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询标签成功",
        ))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/tags/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID")),
    responses((status = 200, description = "标签详情"), (status = 404, description = "不存在"))
)]
pub async fn get_tag(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"SELECT t.id, t.name, t.color, t.description, t.created_at,
                      (SELECT count(*) FROM erp.addressbook_contact_tags ct WHERE ct.tag_id = t.id) AS contact_count
                 FROM erp.addressbook_tags t
                WHERE t.id = $1 AND t.tenant_id = $2 AND t.deleted_at IS NULL"#,
        )
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("查询标签失败", e))?;
        match row {
            Some(r) => Ok(ok(tag_row_json(&r), "查询标签成功")),
            None => Err(not_found("标签不存在")),
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/tags/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID")),
    request_body = Value,
    responses((status = 200, description = "更新成功"), (status = 404, description = "不存在"))
)]
pub async fn update_tag(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let name = field_str(&body, "name");
    let color = body
        .get("color")
        .and_then(Value::as_str)
        .map(str::to_string);
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"UPDATE erp.addressbook_tags
                  SET name = COALESCE($3, name),
                      color = COALESCE($4, color),
                      description = COALESCE($5, description),
                      updated_at = now()
                WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
                RETURNING id, name, color, description, created_at"#,
        )
        .bind(tid)
        .bind(tenant_id)
        .bind(name)
        .bind(color)
        .bind(description)
        .fetch_optional(&mut scope)
        .await;
        match row {
            Ok(Some(r)) => Ok(ok(tag_row_json(&r), "更新标签成功")),
            Ok(None) => Err(not_found("标签不存在")),
            Err(e) if is_unique_violation(&e) => Err(conflict("标签名称已存在")),
            Err(e) => Err(internal("更新标签失败", e)),
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/tags/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID")),
    responses((status = 200, description = "删除成功"), (status = 404, description = "不存在"))
)]
pub async fn delete_tag(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "UPDATE erp.addressbook_tags SET deleted_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(tid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("删除标签失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("标签不存在"));
        }
        // 软删标签即解除其全部关联，避免标签复活时带出旧关系。
        sqlx::query(
            "DELETE FROM erp.addressbook_contact_tags WHERE tag_id = $1 AND tenant_id = $2",
        )
        .bind(tid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("清理标签关联失败", e))?;
        Ok(ok(
            json!({ "id": tid.to_string(), "deleted": true }),
            "删除标签成功",
        ))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/tags/{id}/contacts",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID")),
    responses((status = 200, description = "标签下的联系人"))
)]
pub async fn list_tag_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let lookup = hrm_lookup(&state, &headers).await;
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            "SELECT contact_id, contact_type, created_at FROM erp.addressbook_contact_tags
              WHERE tag_id = $1 AND tenant_id = $2 ORDER BY created_at",
        )
        .bind(tid)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询标签联系人失败", e))?;
        let items: Vec<Value> = rows
            .iter()
            .map(|r| {
                let cid: String = r.try_get("contact_id").unwrap_or_default();
                json!({
                    "id": cid,
                    "contact_id": cid,
                    "contact_type": r.try_get::<String, _>("contact_type").unwrap_or_default(),
                    "name": display_name(&lookup, &cid),
                    "phone": display_hint(&lookup, &cid),
                })
            })
            .collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询标签联系人成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/tags/{id}/contacts",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID")),
    request_body = Value,
    responses((status = 200, description = "打标签成功"))
)]
pub async fn add_tag_contacts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let mut contact_ids = field_strings(&body, "contact_ids");
    if contact_ids.is_empty() {
        if let Some(one) = field_str(&body, "contact_id") {
            contact_ids.push(one);
        }
    }
    if contact_ids.is_empty() {
        return ApiResponse::from(bad_request("contact_ids 不能为空"));
    }
    let ctype = contact_type_of(&body);
    in_scope!(state, txn_arc, scope, {
        let exists: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM erp.addressbook_tags WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("校验标签失败", e))?;
        if exists.is_none() {
            return Err(not_found("标签不存在"));
        }
        let mut added = 0u64;
        for cid in &contact_ids {
            added += sqlx::query(
                r#"INSERT INTO erp.addressbook_contact_tags (tenant_id, tag_id, contact_id, contact_type)
                   VALUES ($1, $2, $3, $4)
                   ON CONFLICT (tag_id, contact_id, contact_type) DO NOTHING"#,
            )
            .bind(tenant_id)
            .bind(tid)
            .bind(cid)
            .bind(&ctype)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("打标签失败", e))?
            .rows_affected();
        }
        Ok(ok(
            json!({ "added": added, "skipped": u64::try_from(contact_ids.len()).unwrap_or(u64::MAX).saturating_sub(added) }),
            "打标签成功",
        ))
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/tags/{id}/contacts/{cid}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "标签 ID"), ("cid" = String, Path, description = "联系人 ID")),
    responses((status = 200, description = "移除成功"))
)]
pub async fn remove_tag_contact(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, cid)): Path<(String, String)>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_contact_tags WHERE tag_id = $1 AND tenant_id = $2 AND contact_id = $3",
        )
        .bind(tid)
        .bind(tenant_id)
        .bind(&cid)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("移除标签关联失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("该联系人没有此标签"));
        }
        Ok(ok(json!({ "removed": removed }), "移除标签关联成功"))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/contacts/{id}/tags",
    tag = "AddressBook",
    params(("id" = String, Path, description = "联系人 ID")),
    responses((status = 200, description = "联系人标签"))
)]
pub async fn list_contact_tags(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT t.id, t.name, t.color, t.description, t.created_at
                 FROM erp.addressbook_contact_tags ct
                 JOIN erp.addressbook_tags t ON t.id = ct.tag_id AND t.deleted_at IS NULL
                WHERE ct.tenant_id = $1 AND ct.contact_id = $2
                ORDER BY t.name"#,
        )
        .bind(tenant_id)
        .bind(&id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询联系人标签失败", e))?;
        let items: Vec<Value> = rows.iter().map(tag_row_json).collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询联系人标签成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/contacts/{id}/tags",
    tag = "AddressBook",
    params(("id" = String, Path, description = "联系人 ID")),
    request_body = Value,
    responses((status = 200, description = "打标签成功"))
)]
pub async fn add_contact_tags(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut tag_ids = field_uuid_list(&body, "tag_ids");
    if tag_ids.is_empty() {
        if let Some(one) = field_uuid(&body, "tag_id") {
            tag_ids.push(one);
        }
    }
    if tag_ids.is_empty() {
        return ApiResponse::from(bad_request("tag_ids 不能为空"));
    }
    let ctype = contact_type_of(&body);
    in_scope!(state, txn_arc, scope, {
        let mut added = 0u64;
        for tid in &tag_ids {
            let exists: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM erp.addressbook_tags WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
            )
            .bind(tid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await
            .map_err(|e| internal("校验标签失败", e))?;
            if exists.is_none() {
                continue;
            }
            added += sqlx::query(
                r#"INSERT INTO erp.addressbook_contact_tags (tenant_id, tag_id, contact_id, contact_type)
                   VALUES ($1, $2, $3, $4)
                   ON CONFLICT (tag_id, contact_id, contact_type) DO NOTHING"#,
            )
            .bind(tenant_id)
            .bind(tid)
            .bind(&id)
            .bind(&ctype)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("打标签失败", e))?
            .rows_affected();
        }
        Ok(ok(json!({ "added": added }), "打标签成功"))
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/contacts/{id}/tags",
    tag = "AddressBook",
    params(("id" = String, Path, description = "联系人 ID")),
    responses((status = 200, description = "清空标签"))
)]
pub async fn clear_contact_tags(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Query(q): Query<TagQuery>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    in_scope!(state, txn_arc, scope, {
        let removed = match q.tag_id.as_deref() {
            Some(raw) => {
                let tid = parse_uuid(raw, "标签 ID")?;
                sqlx::query("DELETE FROM erp.addressbook_contact_tags WHERE tenant_id = $1 AND contact_id = $2 AND tag_id = $3")
                    .bind(tenant_id)
                    .bind(&id)
                    .bind(tid)
                    .execute(&mut scope)
                    .await
                    .map_err(|e| internal("移除标签关联失败", e))?
                    .rows_affected()
            }
            None => sqlx::query(
                "DELETE FROM erp.addressbook_contact_tags WHERE tenant_id = $1 AND contact_id = $2",
            )
            .bind(tenant_id)
            .bind(&id)
            .execute(&mut scope)
            .await
            .map_err(|e| internal("清空标签失败", e))?
            .rows_affected(),
        };
        Ok(ok(json!({ "removed": removed }), "移除标签关联成功"))
    })
}

#[derive(Deserialize)]
pub struct TagQuery {
    tag_id: Option<String>,
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/contacts/{id}/tags/{tid}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "联系人 ID"), ("tid" = String, Path, description = "标签 ID")),
    responses((status = 200, description = "移除成功"))
)]
pub async fn remove_contact_tag(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, tid)): Path<(String, String)>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tag_id = match parse_uuid(&tid, "标签 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_contact_tags WHERE tenant_id = $1 AND contact_id = $2 AND tag_id = $3",
        )
        .bind(tenant_id)
        .bind(&id)
        .bind(tag_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("移除标签关联失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("该联系人没有此标签"));
        }
        Ok(ok(json!({ "removed": removed }), "移除标签关联成功"))
    })
}

// ─────────────────────────── 批量 ───────────────────────────

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/batch/tags",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "批量打/摘标签"))
)]
pub async fn batch_tags(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let contact_ids = field_strings(&body, "contact_ids");
    let tag_ids = field_uuid_list(&body, "tag_ids");
    if contact_ids.is_empty() || tag_ids.is_empty() {
        return ApiResponse::from(bad_request("contact_ids 与 tag_ids 均不能为空"));
    }
    let remove = field_str(&body, "action").as_deref() == Some("remove");
    let ctype = contact_type_of(&body);
    in_scope!(state, txn_arc, scope, {
        let mut affected = 0u64;
        for tid in &tag_ids {
            if remove {
                affected += sqlx::query(
                    "DELETE FROM erp.addressbook_contact_tags WHERE tenant_id = $1 AND tag_id = $2 AND contact_id = ANY($3)",
                )
                .bind(tenant_id)
                .bind(tid)
                .bind(&contact_ids)
                .execute(&mut scope)
                .await
                .map_err(|e| internal("批量移除标签失败", e))?
                .rows_affected();
            } else {
                affected += sqlx::query(
                    r#"INSERT INTO erp.addressbook_contact_tags (tenant_id, tag_id, contact_id, contact_type)
                       SELECT $1, $2, cid, $4 FROM UNNEST($3::text[]) AS cid
                       ON CONFLICT (tag_id, contact_id, contact_type) DO NOTHING"#,
                )
                .bind(tenant_id)
                .bind(tid)
                .bind(&contact_ids)
                .bind(&ctype)
                .execute(&mut scope)
                .await
                .map_err(|e| internal("批量打标签失败", e))?
                .rows_affected();
            }
        }
        Ok(ok(
            json!({ "affected": affected, "action": if remove { "remove" } else { "add" } }),
            "批量标签操作成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/batch/groups",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "批量入/出组"))
)]
pub async fn batch_groups(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let added_by = Uuid::parse_str(&claims.sub).ok();
    let contact_ids = field_strings(&body, "contact_ids");
    let group_ids = field_uuid_list(&body, "group_ids");
    if contact_ids.is_empty() || group_ids.is_empty() {
        return ApiResponse::from(bad_request("contact_ids 与 group_ids 均不能为空"));
    }
    let remove = field_str(&body, "action").as_deref() == Some("remove");
    let ctype = contact_type_of(&body);
    in_scope!(state, txn_arc, scope, {
        let mut affected = 0u64;
        for gid in &group_ids {
            if remove {
                affected += sqlx::query(
                    "DELETE FROM erp.addressbook_group_contacts WHERE tenant_id = $1 AND group_id = $2 AND contact_id = ANY($3)",
                )
                .bind(tenant_id)
                .bind(gid)
                .bind(&contact_ids)
                .execute(&mut scope)
                .await
                .map_err(|e| internal("批量移出分组失败", e))?
                .rows_affected();
            } else {
                affected += sqlx::query(
                    r#"INSERT INTO erp.addressbook_group_contacts (tenant_id, group_id, contact_id, contact_type, added_by)
                       SELECT $1, $2, cid, $4, $5 FROM UNNEST($3::text[]) AS cid
                       ON CONFLICT (group_id, contact_id, contact_type) DO NOTHING"#,
                )
                .bind(tenant_id)
                .bind(gid)
                .bind(&contact_ids)
                .bind(&ctype)
                .bind(added_by)
                .execute(&mut scope)
                .await
                .map_err(|e| internal("批量入组失败", e))?
                .rows_affected();
            }
        }
        Ok(ok(
            json!({ "affected": affected, "action": if remove { "remove" } else { "add" } }),
            "批量分组操作成功",
        ))
    })
}

// ─────────────────────────── 导入 / 导出任务 ───────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/import/template",
    tag = "AddressBook",
    responses((status = 200, description = "导入模板 CSV"))
)]
pub async fn import_template() -> ApiResponse<Value> {
    let header = "name,employee_no,phone,email,department,position";
    let sample = "张三,EMP001,13800000000,zhangsan@example.com,研发部,工程师";
    ok(
        json!({
            "format": "csv",
            "columns": ["name","employee_no","phone","email","department","position"],
            "required": ["name"],
            "content": format!("{}\n{}\n", header, sample),
        }),
        "获取导入模板成功",
    )
}

fn csv_split(line: &str) -> Vec<String> {
    // 极简 CSV：支持双引号包裹与 "" 转义，足以覆盖通讯录导入。
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/import/validate",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "校验结果"), (status = 400, description = "缺少内容"))
)]
pub async fn validate_import(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let content = field_str(&body, "content")
        .or_else(|| body.get("csv").and_then(Value::as_str).map(str::to_string));
    let rows_in = body.get("rows").and_then(Value::as_array).cloned();
    if content.is_none() && rows_in.is_none() {
        return ApiResponse::from(bad_request("需要 content（CSV 文本）或 rows（行数组）"));
    }

    // 解析成 (name, employee_no, phone, email, department, position)
    let mut rows: Vec<Vec<String>> = Vec::new();
    if let Some(text) = content {
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            if i == 0 && line.to_lowercase().contains("name") {
                continue; // 跳过表头
            }
            rows.push(csv_split(line));
        }
    } else if let Some(arr) = rows_in {
        for v in arr {
            rows.push(vec![
                field_str(&v, "name").unwrap_or_default(),
                field_str(&v, "employee_no").unwrap_or_default(),
                field_str(&v, "phone").unwrap_or_default(),
                field_str(&v, "email").unwrap_or_default(),
                field_str(&v, "department").unwrap_or_default(),
                field_str(&v, "position").unwrap_or_default(),
            ]);
        }
    }

    // 与 HRM 现有联系人比对：同名+同手机/邮箱视为疑似重复。
    let lookup = hrm_lookup(&state, &headers).await;
    let mut existing: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (name, hint) in lookup.values() {
        if !hint.is_empty() {
            existing.insert(format!("{}|{}", name, hint));
        }
    }

    let mut errors: Vec<Value> = Vec::new();
    let mut duplicates: Vec<Value> = Vec::new();
    let mut valid = 0usize;
    for (idx, r) in rows.iter().enumerate() {
        let name = r.first().cloned().unwrap_or_default();
        if name.is_empty() {
            errors.push(json!({ "row": idx + 1, "message": "name 必填" }));
            continue;
        }
        let phone = r.get(2).cloned().unwrap_or_default();
        let email = r.get(3).cloned().unwrap_or_default();
        let dup_hit = (!phone.is_empty() && existing.contains(&format!("{}|{}", name, phone)))
            || (!email.is_empty() && existing.contains(&format!("{}|{}", name, email)));
        if dup_hit {
            duplicates.push(json!({ "row": idx + 1, "name": name }));
        } else {
            valid += 1;
        }
    }

    ok(
        json!({
            "total": rows.len(),
            "valid": valid,
            "duplicates": duplicates,
            "errors": errors,
            "can_execute": errors.is_empty(),
        }),
        "导入校验完成",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/import/tasks",
    tag = "AddressBook",
    responses((status = 200, description = "导入任务列表"))
)]
pub async fn list_import_tasks(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Value> {
    list_tasks_of(state, claims, txn_arc, "import").await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/export/tasks",
    tag = "AddressBook",
    responses((status = 200, description = "导出任务列表"))
)]
pub async fn list_export_tasks(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Value> {
    list_tasks_of(state, claims, txn_arc, "export").await
}

async fn list_tasks_of(
    state: ApiState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    task_type: &str,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tt = task_type.to_string();
    in_scope!(state, txn_arc, scope, {
        let rows = sqlx::query(
            r#"SELECT id, task_type, status, total, success_count, failed_count, error_message, created_at, finished_at
                 FROM erp.addressbook_tasks
                WHERE tenant_id = $1 AND task_type = $2
                ORDER BY created_at DESC LIMIT 100"#,
        )
        .bind(tenant_id)
        .bind(&tt)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| internal("查询任务列表失败", e))?;
        let items: Vec<Value> = rows.iter().map(task_row_json).collect();
        Ok(ok(
            json!({ "items": items, "total": items.len() }),
            "查询任务列表成功",
        ))
    })
}

fn task_row_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.try_get::<Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
        "task_type": row.try_get::<String, _>("task_type").unwrap_or_default(),
        "status": row.try_get::<String, _>("status").unwrap_or_default(),
        "total": row.try_get::<i32, _>("total").unwrap_or(0),
        "success_count": row.try_get::<i32, _>("success_count").unwrap_or(0),
        "failed_count": row.try_get::<i32, _>("failed_count").unwrap_or(0),
        "error_message": row.try_get::<Option<String>, _>("error_message").ok().flatten(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok().map(|v| v.to_rfc3339()),
        "finished_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("finished_at").ok().flatten().map(|v| v.to_rfc3339()),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/import/tasks/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "任务详情"), (status = 404, description = "不存在"))
)]
pub async fn get_import_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    get_task_of(state, claims, txn_arc, id, "import").await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/export/tasks/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "任务详情（含 CSV 内容）"), (status = 404, description = "不存在"))
)]
pub async fn get_export_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    get_task_of(state, claims, txn_arc, id, "export").await
}

async fn get_task_of(
    state: ApiState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    id: String,
    task_type: &str,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "任务 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let tt = task_type.to_string();
    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"SELECT id, task_type, status, total, success_count, failed_count, error_message,
                      params, result, created_at, finished_at
                 FROM erp.addressbook_tasks
                WHERE id = $1 AND tenant_id = $2 AND task_type = $3"#,
        )
        .bind(tid)
        .bind(tenant_id)
        .bind(&tt)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| internal("查询任务失败", e))?;
        match row {
            Some(r) => {
                let mut v = task_row_json(&r);
                if let Value::Object(ref mut m) = v {
                    m.insert(
                        "params".into(),
                        r.try_get::<Value, _>("params").unwrap_or(Value::Null),
                    );
                    m.insert(
                        "result".into(),
                        r.try_get::<Option<Value>, _>("result")
                            .ok()
                            .flatten()
                            .unwrap_or(Value::Null),
                    );
                }
                Ok(ok(v, "查询任务成功"))
            }
            None => Err(not_found("任务不存在")),
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/import/tasks/{id}",
    tag = "AddressBook",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "删除成功"), (status = 404, description = "不存在"))
)]
pub async fn delete_import_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tid = match parse_uuid(&id, "任务 ID") {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    in_scope!(state, txn_arc, scope, {
        let removed = sqlx::query(
            "DELETE FROM erp.addressbook_tasks WHERE id = $1 AND tenant_id = $2 AND task_type = 'import'",
        )
        .bind(tid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| internal("删除任务失败", e))?
        .rows_affected();
        if removed == 0 {
            return Err(not_found("任务不存在"));
        }
        Ok(ok(
            json!({ "id": tid.to_string(), "deleted": true }),
            "删除任务成功",
        ))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/export/contacts",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 200, description = "导出任务已生成（含 CSV 内容）"))
)]
pub async fn export_contacts_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let contact_type = field_str(&body, "contact_type");
    let format = field_str(&body, "format").unwrap_or_else(|| "csv".to_string());

    // 真数据：复用 addressbook.rs 的 HRM 聚合（员工/部门/公司），不编造行。
    let entries =
        super::addressbook::fetch_entries_by_type(&state, contact_type.as_deref(), &headers).await;
    let mut csv = String::from("name,code,type,email,phone,department,position,status\n");
    for e in &entries {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            super::addressbook::escape_csv_pub(&e.name),
            super::addressbook::escape_csv_pub(e.code.as_deref().unwrap_or("")),
            super::addressbook::escape_csv_pub(&e.contact_type),
            super::addressbook::escape_csv_pub(e.email.as_deref().unwrap_or("")),
            super::addressbook::escape_csv_pub(e.phone.as_deref().unwrap_or("")),
            super::addressbook::escape_csv_pub(e.department_name.as_deref().unwrap_or("")),
            super::addressbook::escape_csv_pub(e.position.as_deref().unwrap_or("")),
            super::addressbook::escape_csv_pub(&e.status),
        ));
    }
    let total = i32::try_from(entries.len()).unwrap_or(i32::MAX);
    let filename = format!(
        "addressbook-{}-{}.csv",
        format,
        chrono::Utc::now().format("%Y%m%d%H%M%S")
    );
    let result = json!({
        "filename": filename,
        "format": format,
        "row_count": total,
        "content": csv,
    });
    let params = json!({ "contact_type": contact_type, "format": format });

    in_scope!(state, txn_arc, scope, {
        let row = sqlx::query(
            r#"INSERT INTO erp.addressbook_tasks
                   (tenant_id, task_type, status, total, success_count, failed_count, params, result, created_by, finished_at)
               VALUES ($1, 'export', 'completed', $2, $2, 0, $3, $4, $5, now())
               RETURNING id, task_type, status, total, success_count, failed_count, error_message, created_at, finished_at"#,
        )
        .bind(tenant_id)
        .bind(total)
        .bind(&params)
        .bind(&result)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| internal("创建导出任务失败", e))?;
        let mut v = task_row_json(&row);
        if let Value::Object(ref mut m) = v {
            m.insert("result".into(), result);
        }
        Ok(ok(v, "导出任务已完成"))
    })
}

// ─────────────────────────── 重复检测 ───────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/addressbook/contacts/duplicates",
    tag = "AddressBook",
    responses((status = 200, description = "疑似重复联系人分组"))
)]
pub async fn find_duplicates(
    State(state): State<ApiState>,
    headers: HeaderMap,
) -> ApiResponse<Value> {
    let entries = super::addressbook::fetch_entries_by_type(&state, None, &headers).await;
    // 判重键：手机号优先，其次邮箱；都没有则跳过（不按姓名猜，避免误报）。
    let mut buckets: std::collections::HashMap<String, Vec<Value>> =
        std::collections::HashMap::new();
    for e in &entries {
        let key = e
            .phone
            .as_ref()
            .map(|p| p.trim().to_string())
            .filter(|p| p.len() >= 7)
            .map(|p| format!("phone:{}", p))
            .or_else(|| {
                e.email
                    .as_ref()
                    .map(|m| m.trim().to_lowercase())
                    .filter(|m| m.contains('@'))
                    .map(|m| format!("email:{}", m))
            });
        if let Some(k) = key {
            buckets.entry(k).or_default().push(json!({
                "id": e.id,
                "name": e.name,
                "contact_type": e.contact_type,
                "phone": e.phone,
                "email": e.email,
                "department": e.department_name,
            }));
        }
    }
    let groups: Vec<Value> = buckets
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(key, items)| json!({ "match_key": key, "count": items.len(), "items": items }))
        .collect();
    let total = groups.len();
    ok(json!({ "items": groups, "total": total }), "重复检测完成")
}

// ─────────────────────────── 501：依赖外部写能力 ───────────────────────────

/// 共享对象读取：需要「谁把哪个联系人共享给了谁」的授权模型，ERP 侧无此表也无 HRM 支持。
pub async fn list_shared() -> ApiResponse<Value> {
    not_implemented("共享清单需要跨服务授权模型（联系人 → 接收人的共享记录），当前无数据源")
}

pub async fn revoke_shared() -> ApiResponse<Value> {
    not_implemented("撤销共享需要先有共享关系存储，当前无数据源")
}

pub async fn shared_with() -> ApiResponse<Value> {
    not_implemented("「共享给了谁」需要共享关系表，当前无数据源")
}

pub async fn group_sharees() -> ApiResponse<Value> {
    not_implemented("分组的共享接收人需要共享关系表，当前无数据源")
}

pub async fn share_group() -> ApiResponse<Value> {
    not_implemented("分组共享需要跨服务授权模型，当前无数据源")
}

pub async fn unshare_group() -> ApiResponse<Value> {
    not_implemented("取消分组共享需要先有共享关系存储，当前无数据源")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/import/execute",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 501, description = "需要写 HRM 员工主数据"))
)]
pub async fn import_execute() -> ApiResponse<Value> {
    not_implemented("导入执行需要写 HRM 员工主数据，HRM 当前未提供写入接口；校验与模板已可用")
}

pub async fn batch_update() -> ApiResponse<Value> {
    not_implemented("批量修改联系人需要写 HRM 员工主数据，HRM 当前未提供写入接口")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/addressbook/batch/delete",
    tag = "AddressBook",
    request_body = Value,
    responses((status = 501, description = "通讯录主数据归 HRM"))
)]
pub async fn batch_delete() -> ApiResponse<Value> {
    not_implemented("通讯录员工主数据归 HRM，ERP 不可删除员工；如需停用请在 HRM 侧操作")
}

pub async fn merge_contacts() -> ApiResponse<Value> {
    not_implemented("合并重复联系人需要写 HRM 员工主数据，HRM 当前未提供合并接口；重复检测已可用")
}
