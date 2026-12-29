// ERP · 资产分类管理模块
//
// 表：erp.asset_categories（20260908000002 建表，20261121100000 canonical 对齐补列）
// - `ux_asset_categories_306104_active`：code 在 `deleted_at IS NULL` 范围内唯一（20261221205000 建立）
// - `asset_categories_parent_id_fkey`：parent_id 自引用，ON DELETE SET NULL（软删不级联）
// - `ck_asset_categories_status_sc`：status 受 8 值 CHECK 约束（20261202000007）
// 响应层把 parent_id 映射为前端契约字段 parentId。
//
// 本轮修复（静态巡检 ERP 域 · 资产分类）：
// 1. status 不再原样入库：非法值原先直接撞 CHECK 约束变成 500，现按约束白名单校验返回 400；
//    列表的非法 status 不再静默退化成「全量」。
// 2. 分类编码唯一性预检：重复编码原先直接 500，现 409 并给明确文案；并发下的唯一冲突同样映射 409。
// 3. name / code / name_en 做 trim + 非空 + 长度校验；空白 code 原先可入库并绕过唯一索引语义。
// 4. parent_id 三态：缺省保持、null 或空串清空、有效 UUID 变更；
//    原先 COALESCE($4, parent_id) 导致子分类永远无法移回根节点。
// 5. 上级分类做存在性、自身、成环校验；树被写成环后前端 buildTree 会丢节点，递归渲染还有死循环风险。
// 6. 删除前检查未删除的子分类，避免软删父级留下孤儿节点（父级不在列表里，子节点跟着消失）。
// 7. 列表支持 parentId 子树筛选（前端分类树点选原来点了不生效），search trim，ORDER BY 补 id 兜底稳定分页。
// 8. 事务提交失败返回 500（原实现返回 HTTP 200 + code 500 的错误体）。

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use sqlx::{PgConnection, Row};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;

/// 与 `ck_asset_categories_status_sc` 完全对齐，避免非法值只在数据库层炸成 500
const ASSET_CATEGORY_STATUSES: [&str; 8] = [
    "accepted",
    "active",
    "archived",
    "destroyed",
    "inactive",
    "pending",
    "pending_destruction",
    "rejected",
];

const DEFAULT_ASSET_CATEGORY_STATUS: &str = "active";

/// 前端 code 字段 maxLength 为 64，后端对齐同一口径
const MAX_CODE_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 255;
/// name_en 列类型为 varchar(255)，超长会直接 500
const MAX_NAME_EN_CHARS: usize = 255;

type ApiResult = ApiResponse<serde_json::Value>;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/asset-categories",
            get(list_asset_categories).post(create_asset_category),
        )
        .route(
            "/asset-categories/{id}",
            get(get_asset_category)
                .put(update_asset_category)
                .delete(delete_asset_category),
        )
}

#[derive(Debug, Deserialize)]
pub struct ListAssetCategoriesQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    /// 分类子树筛选：传选中节点 id 时返回该节点及其全部后代
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateAssetCategoryRequest {
    pub name: String,
    pub name_en: Option<String>,
    pub code: String,
    /// 前端传空串 / null 均视为「无上级」
    #[serde(rename = "parentId")]
    pub parent_id: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateAssetCategoryRequest {
    pub name: Option<String>,
    pub name_en: Option<String>,
    pub code: Option<String>,
    /// 三态：字段缺省＝保持原值；null 或空串＝清空上级；有效 UUID＝改挂到该上级
    #[serde(rename = "parentId", default)]
    pub parent_id: Option<Option<String>>,
    pub description: Option<String>,
    pub status: Option<String>,
}

fn internal_error(msg: &str) -> ApiResult {
    ApiResponse::server_error(msg)
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

fn normalize_status(raw: Option<&str>) -> Result<String, String> {
    let value = match raw.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => v,
        None => return Ok(DEFAULT_ASSET_CATEGORY_STATUS.to_string()),
    };
    if ASSET_CATEGORY_STATUSES.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!("无效的分类状态：{}", value))
    }
}

/// 列表筛选：空值与 `all` 均表示不筛选，非法值报错而不是静默返回全量
fn normalize_status_filter(raw: Option<&str>) -> Result<Option<String>, String> {
    let value = match raw.map(str::trim).filter(|v| !v.is_empty() && *v != "all") {
        Some(v) => v,
        None => return Ok(None),
    };
    if ASSET_CATEGORY_STATUSES.contains(&value) {
        Ok(Some(value.to_string()))
    } else {
        Err(format!("无效的分类状态：{}", value))
    }
}

fn normalize_code(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("分类编码不能为空".to_string());
    }
    if value.chars().count() > MAX_CODE_CHARS {
        return Err(format!("分类编码长度不能超过 {} 个字符", MAX_CODE_CHARS));
    }
    Ok(value.to_string())
}

fn normalize_name(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("分类名称不能为空".to_string());
    }
    if value.chars().count() > MAX_NAME_CHARS {
        return Err(format!("分类名称长度不能超过 {} 个字符", MAX_NAME_CHARS));
    }
    Ok(value.to_string())
}

fn normalize_name_en(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > MAX_NAME_EN_CHARS {
        return Err(format!("英文名称长度不能超过 {} 个字符", MAX_NAME_EN_CHARS));
    }
    Ok(Some(value.to_string()))
}

fn blank_to_none(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn parse_optional_uuid(raw: Option<&str>) -> Result<Option<Uuid>, String> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => Uuid::parse_str(value)
            .map(Some)
            .map_err(|_| "上级分类 id 格式无效".to_string()),
    }
}

/// 更新时的上级分类变更意图
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParentChange {
    Keep,
    Clear,
    Set(Uuid),
}

fn parse_parent_change(raw: &Option<Option<String>>) -> Result<ParentChange, String> {
    match raw {
        None => Ok(ParentChange::Keep),
        // JSON null：显式清空
        Some(None) => Ok(ParentChange::Clear),
        Some(Some(text)) => match parse_optional_uuid(Some(text))? {
            Some(id) => Ok(ParentChange::Set(id)),
            None => Ok(ParentChange::Clear),
        },
    }
}

fn row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.get::<Uuid, _>("id").to_string(),
        "name": row.get::<String, _>("name"),
        "code": row.get::<String, _>("code"),
        "parentId": row.get::<Option<Uuid>, _>("parent_id").map(|v| v.to_string()),
        "description": row.get::<Option<String>, _>("description"),
        "status": row.get::<String, _>("status"),
        "created_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
        "updated_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at"),
    })
}

/// 分类编码在未删除范围内唯一（对齐 `ux_asset_categories_306104_active`）
async fn ensure_code_unique(
    conn: &mut PgConnection,
    code: &str,
    self_id: Option<Uuid>,
) -> Result<(), ApiResult> {
    let existing = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "erp",
        "SELECT id FROM erp.asset_categories \
         WHERE code = $1 AND deleted_at IS NULL \
           AND ($2::uuid IS NULL OR id <> $2) \
         LIMIT 1"
    ))
    .bind(code)
    .bind(self_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| {
        tracing::error!("校验分类编码唯一性失败: {}", e);
        internal_error("校验分类编码失败")
    })?;

    if existing.is_some() {
        return Err(ApiResponse::conflict(&format!("分类编码 {} 已存在", code)));
    }
    Ok(())
}

/// 上级分类校验：存在、非自身、不成环
async fn ensure_parent_valid(
    conn: &mut PgConnection,
    parent_id: Uuid,
    self_id: Option<Uuid>,
) -> Result<(), ApiResult> {
    if Some(parent_id) == self_id {
        return Err(ApiResponse::bad_request("不能把分类的上级设置为自己"));
    }

    let parent_exists = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "erp",
        "SELECT id FROM erp.asset_categories WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(parent_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| {
        tracing::error!("校验上级分类失败: {}", e);
        internal_error("校验上级分类失败")
    })?;

    if parent_exists.is_none() {
        return Err(ApiResponse::bad_request("上级分类不存在或已删除"));
    }

    // 新建时不存在成环可能（自身还没落库）
    let Some(self_id) = self_id else {
        return Ok(());
    };

    // 从新上级沿 parent_id 向上回溯，能走到自己说明保存后会形成环。
    // 用 UNION（去重）而不是 UNION ALL，即使库里已有脏环也不会无限递归。
    let cyclic = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        "WITH RECURSIVE ancestors AS ( \
           SELECT id, parent_id FROM erp.asset_categories \
             WHERE id = $1 AND deleted_at IS NULL \
           UNION \
           SELECT c.id, c.parent_id FROM erp.asset_categories c \
             JOIN ancestors a ON c.id = a.parent_id \
             WHERE c.deleted_at IS NULL \
         ) SELECT COUNT(*) FROM ancestors WHERE id = $2"
    ))
    .bind(parent_id)
    .bind(self_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| {
        tracing::error!("校验分类层级成环失败: {}", e);
        internal_error("校验分类层级失败")
    })?;

    if cyclic > 0 {
        return Err(ApiResponse::bad_request(
            "不能把分类挂到自己的下级分类下（会形成循环层级）",
        ));
    }
    Ok(())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/asset-categories",
    responses(
        (status = 200, description = "list_asset_categories OK")
    ),
    tag = "ERP/asset_category"
)]
pub async fn list_asset_categories(
    State(_state): State<ApiState>,
    Query(params): Query<ListAssetCategoriesQuery>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResult {
    let status = match normalize_status_filter(params.status.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let search = blank_to_none(params.search.as_deref());
    let parent_filter = match parse_optional_uuid(params.parent_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };

    // 子树筛选：$3 为选中节点，CTE 收集自身 + 全部后代（UNION 去重，脏环也不会无限递归）
    let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        "WITH RECURSIVE sub AS ( \
           SELECT id FROM erp.asset_categories WHERE id = $3::uuid \
           UNION \
           SELECT c.id FROM erp.asset_categories c JOIN sub ON c.parent_id = sub.id \
         ) \
         SELECT COUNT(*) FROM erp.asset_categories \
         WHERE deleted_at IS NULL \
           AND ($3::uuid IS NULL OR id IN (SELECT id FROM sub)) \
           AND ($1::text IS NULL OR status = $1) \
           AND ($2::text IS NULL OR name ILIKE '%' || $2 || '%' \
             OR code ILIKE '%' || $2 || '%')"
    ))
    .bind(&status)
    .bind(&search)
    .bind(parent_filter)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("统计资产分类失败: {}", e);
            return internal_error("统计资产分类失败");
        }
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "erp",
        "WITH RECURSIVE sub AS ( \
           SELECT id FROM erp.asset_categories WHERE id = $3::uuid \
           UNION \
           SELECT c.id FROM erp.asset_categories c JOIN sub ON c.parent_id = sub.id \
         ) \
         SELECT id, CASE WHEN $6 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, \
                code, parent_id, description, status, created_at, updated_at \
         FROM erp.asset_categories \
         WHERE deleted_at IS NULL \
           AND ($3::uuid IS NULL OR id IN (SELECT id FROM sub)) \
           AND ($1::text IS NULL OR status = $1) \
           AND ($2::text IS NULL OR name ILIKE '%' || $2 || '%' \
             OR code ILIKE '%' || $2 || '%') \
         ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
    ))
    .bind(&status)
    .bind(&search)
    .bind(parent_filter)
    .bind(page_size)
    .bind(offset)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询资产分类失败: {}", e);
            return internal_error("查询资产分类失败");
        }
    };

    let items: Vec<serde_json::Value> = rows.iter().map(row_to_json).collect();

    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "获取资产分类列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/asset-categories/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_asset_category OK")
    ),
    tag = "ERP/asset_category"
)]
pub async fn get_asset_category(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResult {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let row = match sqlx::query(only_own_schema_query!(
        "erp",
        "SELECT id, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, \
                code, parent_id, description, status, created_at, updated_at \
         FROM erp.asset_categories WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("资产分类不存在"),
        Err(e) => {
            tracing::error!("查询资产分类失败: {}", e);
            return internal_error("查询资产分类失败");
        }
    };

    ApiResponse::success(row_to_json(&row), "获取资产分类成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/asset-categories",
    tag = "ERP",
    request_body = CreateAssetCategoryRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad Request"),
        (status = 404, description = "Not Found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn create_asset_category(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Json(req): Json<CreateAssetCategoryRequest>,
) -> ApiResult {
    let name = match normalize_name(&req.name) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let code = match normalize_code(&req.code) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let name_en = match normalize_name_en(req.name_en.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let status = match normalize_status(req.status.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let parent_id = match parse_optional_uuid(req.parent_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let description = blank_to_none(req.description.as_deref());

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };

    if let Some(parent_id) = parent_id {
        if let Err(resp) = ensure_parent_valid(&mut **txn, parent_id, None).await {
            return resp;
        }
    }
    if let Err(resp) = ensure_code_unique(&mut **txn, &code, None).await {
        return resp;
    }

    let row = match sqlx::query(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.asset_categories (name, code, parent_id, description, status, name_en) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, CASE WHEN $7 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, \
                  code, parent_id, description, status, created_at, updated_at"
    ))
    .bind(&name)
    .bind(&code)
    .bind(parent_id)
    .bind(&description)
    .bind(&status)
    .bind(&name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_one(&mut **txn)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            if is_unique_violation(&e) {
                return ApiResponse::conflict(&format!("分类编码 {} 已存在", code));
            }
            tracing::error!("创建资产分类失败: {}", e);
            return internal_error("创建资产分类失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return internal_error("事务提交失败");
        }
    }
    ApiResponse::success(row_to_json(&row), "创建资产分类成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:write"])),
    path = "/asset-categories/{id}",
    tag = "ERP",
    request_body = UpdateAssetCategoryRequest,
    params(("id" = Uuid, Path, description = "")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad Request"),
        (status = 404, description = "Not Found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn update_asset_category(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateAssetCategoryRequest>,
) -> ApiResult {
    let name = match req.name.as_deref().map(normalize_name).transpose() {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let code = match req.code.as_deref().map(normalize_code).transpose() {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let name_en = match normalize_name_en(req.name_en.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let status = match req
        .status
        .as_deref()
        .map(|raw| normalize_status(Some(raw)))
        .transpose()
    {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let parent_change = match parse_parent_change(&req.parent_id) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };

    let (clear_parent, parent_value) = match parent_change {
        ParentChange::Keep => (false, None),
        ParentChange::Clear => (true, None),
        ParentChange::Set(parent_id) => {
            if let Err(resp) = ensure_parent_valid(&mut **txn, parent_id, Some(id)).await {
                return resp;
            }
            (false, Some(parent_id))
        }
    };

    if let Some(code) = code.as_deref() {
        if let Err(resp) = ensure_code_unique(&mut **txn, code, Some(id)).await {
            return resp;
        }
    }

    let row = match sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.asset_categories SET \
         name = COALESCE($2, name), \
         code = COALESCE($3, code), \
         parent_id = CASE WHEN $4::boolean THEN NULL \
                          WHEN $5::uuid IS NOT NULL THEN $5::uuid \
                          ELSE parent_id END, \
         description = COALESCE($6, description), \
         status = COALESCE($7, status), \
         name_en = COALESCE($8, name_en), \
         updated_at = NOW() \
         WHERE id = $1 AND deleted_at IS NULL \
         RETURNING id, CASE WHEN $9 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, \
                  code, parent_id, description, status, created_at, updated_at"
    ))
    .bind(id)
    .bind(&name)
    .bind(&code)
    .bind(clear_parent)
    .bind(parent_value)
    .bind(&req.description)
    .bind(&status)
    .bind(&name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("资产分类不存在"),
        Err(e) => {
            if is_unique_violation(&e) {
                return ApiResponse::conflict("分类编码已存在");
            }
            tracing::error!("更新资产分类失败: {}", e);
            return internal_error("更新资产分类失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return internal_error("事务提交失败");
        }
    }
    ApiResponse::success(row_to_json(&row), "更新资产分类成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:write"])),
    path = "/asset-categories/{id}",
    tag = "ERP",
    params(("id" = Uuid, Path, description = "")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad Request"),
        (status = 404, description = "Not Found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn delete_asset_category(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResult {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };

    // 有未删除子分类时拒绝删除：软删父级会让子节点在树里失去挂点（父级不在列表 → buildTree 丢弃）
    let child_count = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*) FROM erp.asset_categories WHERE parent_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(count) => count,
        Err(e) => {
            tracing::error!("校验子分类失败: {}", e);
            return internal_error("校验子分类失败");
        }
    };
    if child_count > 0 {
        return ApiResponse::bad_request(&format!(
            "该分类下还有 {} 个子分类，请先处理子分类",
            child_count
        ));
    }

    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.asset_categories SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(res) => {
            if res.rows_affected() == 0 {
                return ApiResponse::not_found("资产分类不存在");
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return internal_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({ "deleted": true, "id": id.to_string() }),
                "删除资产分类成功",
            )
        }
        Err(e) => {
            tracing::error!("删除资产分类失败: {}", e);
            internal_error("删除资产分类失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn normalize_status_defaults_to_active() {
        assert_eq!(normalize_status(None).unwrap(), "active");
        assert_eq!(normalize_status(Some("  ")).unwrap(), "active");
    }

    #[test]
    fn normalize_status_accepts_constraint_values() {
        for value in ASSET_CATEGORY_STATUSES {
            assert_eq!(normalize_status(Some(value)).unwrap(), value);
        }
        assert_eq!(normalize_status(Some(" active ")).unwrap(), "active");
    }

    #[test]
    fn normalize_status_rejects_unknown_value() {
        let err = normalize_status(Some("enabled")).unwrap_err();
        assert!(err.contains("enabled"), "错误文案应带出非法值: {err}");
    }

    #[test]
    fn status_filter_treats_all_and_blank_as_no_filter() {
        assert_eq!(normalize_status_filter(None).unwrap(), None);
        assert_eq!(normalize_status_filter(Some("")).unwrap(), None);
        assert_eq!(normalize_status_filter(Some(" all ")).unwrap(), None);
        assert_eq!(
            normalize_status_filter(Some("inactive")).unwrap(),
            Some("inactive".to_string())
        );
        assert!(normalize_status_filter(Some("bogus")).is_err());
    }

    #[test]
    fn normalize_code_trims_and_rejects_blank() {
        assert_eq!(normalize_code("  0101 ").unwrap(), "0101");
        assert!(normalize_code("").is_err());
        assert!(normalize_code("   ").is_err());
    }

    #[test]
    fn normalize_code_enforces_max_length() {
        assert!(normalize_code(&"a".repeat(MAX_CODE_CHARS)).is_ok());
        assert!(normalize_code(&"a".repeat(MAX_CODE_CHARS + 1)).is_err());
    }

    #[test]
    fn normalize_name_trims_and_rejects_blank() {
        assert_eq!(normalize_name(" 房屋及构筑物 ").unwrap(), "房屋及构筑物");
        assert!(normalize_name("").is_err());
        assert!(normalize_name(" \t ").is_err());
        assert!(normalize_name(&"名".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn normalize_name_en_blank_becomes_none() {
        assert_eq!(normalize_name_en(None).unwrap(), None);
        assert_eq!(normalize_name_en(Some("  ")).unwrap(), None);
        assert_eq!(
            normalize_name_en(Some(" Buildings ")).unwrap(),
            Some("Buildings".to_string())
        );
        assert!(normalize_name_en(Some(&"a".repeat(MAX_NAME_EN_CHARS + 1))).is_err());
    }

    #[test]
    fn parse_optional_uuid_handles_blank_and_invalid() {
        assert_eq!(parse_optional_uuid(None).unwrap(), None);
        assert_eq!(parse_optional_uuid(Some("  ")).unwrap(), None);
        let id = Uuid::new_v4();
        assert_eq!(
            parse_optional_uuid(Some(&id.to_string())).unwrap(),
            Some(id)
        );
        assert!(parse_optional_uuid(Some("not-a-uuid")).is_err());
    }

    #[test]
    fn parent_change_three_states() {
        assert_eq!(parse_parent_change(&None).unwrap(), ParentChange::Keep);
        assert_eq!(
            parse_parent_change(&Some(None)).unwrap(),
            ParentChange::Clear
        );
        assert_eq!(
            parse_parent_change(&Some(Some(String::new()))).unwrap(),
            ParentChange::Clear
        );
        assert_eq!(
            parse_parent_change(&Some(Some("   ".to_string()))).unwrap(),
            ParentChange::Clear
        );
        let id = Uuid::new_v4();
        assert_eq!(
            parse_parent_change(&Some(Some(id.to_string()))).unwrap(),
            ParentChange::Set(id)
        );
        assert!(parse_parent_change(&Some(Some("x".to_string()))).is_err());
    }

    #[test]
    fn unique_violation_detects_postgres_23505_only() {
        // 非数据库错误不应当被判成唯一冲突
        assert!(!is_unique_violation(&sqlx::Error::RowNotFound));
    }
}
