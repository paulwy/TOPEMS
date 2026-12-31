//! 供应商权威主数据（mdm_suppliers）—— 供 erp 全局搜索与前端选用，并提供完整 CRUD。
//!
//! 数据源：`master_data.mdm_suppliers`（scm/srm 两来源已汇入的权威主数据，
//! 表内已按 supplier_no+tenant_id 去重，含唯一约束）。
//!
//! 本模块为完整 CRUD：list / get / create / patch / delete。
//! 写入路径全部由本 MDM 权威表收口，`source_system` 强制写死为 `'mdm'`，
//! `source_id` 为 NULL（用户在权威表上直接创建，无上游来源系统）；
//! scm/srm 老的写入路径暂未切换，仍走各自模块汇入，后续批次再收口。
//! 客户端请求体不允许覆盖 `source_system` / `source_id`（溯源字段只由系统写）。
//!
//! 租户隔离：与同服务 master_data.rs 公共主数据域一致——直连 `state.db`，
//! 请求级从 `x-tenant-id` 头取租户；nil/全零视为超管放行，其余按 tenant_id 过滤。
//! RLS（FORCE + tenant_isolation_mdm_suppliers）在连接层兜底，与手动过滤双保险。
//!
//! ── 批 35 · category 自由文本收敛 ─────────────────────────────────────────
//! `mdm_suppliers.category` 是自由文本列（可 NULL），与 `category_code` 并存。
//! 取证结论（2026-11-07，全量 287 行）：
//!   * 287/287 行同时有 category_code 与 category；仅自由文本无 code 的行 = 0。
//!   * category 实际是反向同步镜像：scm 来源写 'raw_material'（195 行），
//!     srm 来源写 '原材料'（92 行），category_code 均为 'raw_material'。
//!   * 数据库侧无索引/视图/触发器依赖 category；RLS 只依赖 tenant_id。
//!   * 前端展示 fallback 永不触发（所有行 category_code 非 NULL）。
//! 处置（走向 B：仍有消费 → 统一走 category_code）：
//!   * list filter 从 `category = $2` 改为 `category_code = $2`（修复漏数据 bug）。
//!   * create/update 仍写 category：为 srm.suppliers.category NOT NULL 兼容保留，
//!     前端 `fillCategoryFromCode` 会从字典补 name_zh；后端 `supplier_sync.rs`
//!     翻译 srm 侧时也用 category 作兜底。
//!   * category 列不删除（删列需独立迁移，且要先把 srm NOT NULL 兜底改由同步
//!     管道内部生成，风险大；当前保留写兼容）。
//!   * 下一步（待拍板）：若确认零读零写，迁移 0035+ 可 DROP COLUMN。

use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::BindTenantScope;
use topems_shared_core::response::{api_success, ApiResponse};
use topems_shared_core::TopemsError;
use topems_shared_event::event::MasterDataAction;
use uuid::Uuid;

use crate::modules::supplier_status::SupplierStatus;
use crate::modules::supplier_sync::{spawn_mdm_to_downstream, SupplierSyncPayload, SyncOp};
use crate::shared::{tenant_read_scope, tenant_write_scope, AppState};
use utoipa::ToSchema;

/// 请求级租户上下文（对齐 rls_middleware 同源：读 x-tenant-id 头；缺失/非法 → nil 全放行）

/// 供应商权威行（list/get/create/patch 共用同一形状；uuid 列 ::text 化为字符串对外）。
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Supplier {
    pub id: String,
    pub supplier_no: String,
    pub name: String,
    pub legal_name: Option<String>,
    pub category: Option<String>,
    pub category_code: Option<String>,
    pub status: String,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub website: Option<String>,
    pub credit_rating: Option<String>,
    pub risk_level: String,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub remarks: Option<String>,
    pub name_en: Option<String>,
    pub lead_time_days: Option<i32>,
    pub source_system: Option<String>,
    pub source_id: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct SupplierQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    /// 关键词：模糊匹配 supplier_no / name / contact_person / phone / email
    pub keyword: Option<String>,
    pub status: Option<String>,
    /// DEPRECATED：参数名保留兼容，实际按 category_code 过滤（见 SUPPLIER_FILTER 注释）。
    pub category: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SupplierListResponse {
    pub items: Vec<Supplier>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

const SUPPLIER_COLUMNS: &str = r#"id::text, supplier_no, name, legal_name,
       category, category_code,  -- category 自由文本已废弃：仅作展示兜底（前端 fallback 到历史值），读取/过滤一律走 category_code
       status,
       tax_id, address, contact_person, phone, email, website,
       -- risk_level 库里可空（历史导入行没有该列值），实体层是非 Option<String>；
       -- 直接读会 `decoding column "risk_level": unexpected null`，一条空值行打挂整页列表，
       -- 故读路径统一兜到 'low'（与创建路径的默认值一致）。
       credit_rating, COALESCE(risk_level, 'low') AS risk_level, bank_name, bank_account, remarks,
       name_en, lead_time_days, source_system, source_id::text,
       created_at, updated_at"#;

// 批 35：category 自由文本已废弃（详见模块头注释）。
// filter 参数名仍叫 `category`（兼容前端 query param），但实际按 category_code 过滤。
// 旧实现 `category = $2` 会漏数据：mdm.category 是反向同步镜像（scm 来源写 'raw_material'、
// srm 来源写 '原材料'），同一 category_code 对应两种自由文本值，按自由文本过滤必然漏一半。
const SUPPLIER_FILTER: &str = r#"deleted_at IS NULL
  AND ($1::text IS NULL OR status = $1)
  AND ($2::text IS NULL OR category_code = $2)
  AND ($3::text IS NULL OR supplier_no ILIKE '%' || $3 || '%'
       OR name ILIKE '%' || $3 || '%'
       OR contact_person ILIKE '%' || $3 || '%'
       OR COALESCE(phone, '') ILIKE '%' || $3 || '%'
       OR COALESCE(email, '') ILIKE '%' || $3 || '%')"#;

/// GET /api/master-data/suppliers —— 分页只读列表（可选 keyword/status/category 过滤）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/suppliers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn list_suppliers(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<SupplierQuery>,
) -> ApiResponse<SupplierListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(
        &claims,
        "master-data.suppliers.list",
        "master_data.mdm_suppliers",
    ) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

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

    let status_filter = match query.status.as_deref() {
        None | Some("" | "all") => None,
        Some(raw) => match SupplierStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商状态".to_string(),
                ))
            }
        },
    };
    let count_sql = format!(
        r#"SELECT COUNT(*) FROM master_data.mdm_suppliers
           WHERE {}
             AND {}"#,
        SUPPLIER_FILTER,
        scope.sql_predicate("tenant_id", "$4")
    );
    let total: i64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql))
        .bind(status_filter)
        .bind(query.category.clone())
        .bind(query.keyword.clone())
        .bind_tenant_scope(&scope)
        .fetch_one(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询供应商总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询供应商总数失败".to_string()));
        }
    };

    let list_sql = format!(
        r#"SELECT {} FROM master_data.mdm_suppliers
           WHERE {}
             AND {}
           ORDER BY updated_at DESC NULLS LAST, supplier_no
           LIMIT $4 OFFSET $5"#,
        SUPPLIER_COLUMNS,
        SUPPLIER_FILTER,
        scope.sql_predicate("tenant_id", "$6")
    );
    let items: Vec<Supplier> = match sqlx::query_as(sqlx::AssertSqlSafe(list_sql))
        .bind(status_filter)
        .bind(query.category)
        .bind(query.keyword)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询供应商列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询供应商列表失败".to_string()));
        }
    };

    api_success(SupplierListResponse {
        items,
        total,
        page,
        page_size,
    })
}

/// GET /api/master-data/suppliers/:id —— 按主键读单条
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/suppliers/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn get_supplier(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Supplier> {
    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(
        &claims,
        "master-data.suppliers.get",
        "master_data.mdm_suppliers",
    ) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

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

    let sql = format!(
        r#"SELECT {} FROM master_data.mdm_suppliers
           WHERE deleted_at IS NULL AND id = $1
             AND {}"#,
        SUPPLIER_COLUMNS,
        scope.sql_predicate("tenant_id", "$2")
    );
    let row: Option<Supplier> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind_tenant_scope(&scope)
        .fetch_optional(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询供应商详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询供应商详情失败".to_string()));
        }
    };
    match row {
        Some(s) => api_success(s),
        None => ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
    }
}

// ==================== 写端点（create / patch / delete） ====================

/// POST 创建请求体。
/// `source_system` / `source_id` 故意不在这里暴露——溯源字段由系统强制写死，
/// 客户端即使在 body 里塞了这两个字段也会被 serde 忽略（unknown 字段默认忽略）。
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSupplierRequest {
    /// 选填；缺失/空串时由 handler 自动生成 `SUP-xxxxxxxx`。
    #[serde(default)]
    pub supplier_no: Option<String>,
    /// 必填（handler 内校验，缺失/空串 → 400 "name 为必填字段"）。
    #[serde(default)]
    pub name: Option<String>,
    pub status: Option<String>,
    pub risk_level: Option<String>,
    pub legal_name: Option<String>,
    pub category: Option<String>,
    pub category_code: Option<String>,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub website: Option<String>,
    pub credit_rating: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub remarks: Option<String>,
    pub name_en: Option<String>,
    pub lead_time_days: Option<i32>,
    /// 仅当调用方为超管（x-tenant-id 缺失/全零）时才生效；非超管一律强制使用请求头租户，
    /// 不允许跨租户创建。
    pub tenant_id: Option<Uuid>,
}

/// PATCH 部分更新请求体——所有字段都可选，只更新请求里给出的字段。
/// `source_system` / `source_id` / `supplier_no` 不允许通过 PATCH 修改（溯源与业务主键保持稳定）。
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSupplierRequest {
    pub name: Option<String>,
    pub status: Option<String>,
    pub risk_level: Option<String>,
    pub legal_name: Option<String>,
    pub category: Option<String>,
    pub category_code: Option<String>,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub website: Option<String>,
    pub credit_rating: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub remarks: Option<String>,
    pub name_en: Option<String>,
    pub lead_time_days: Option<i32>,
}

/// 信用等级取值域（与前端 credit_rating options、DB CHECK 约束三处对齐）。
const CREDIT_RATING_VALUES: [&str; 5] = ["AAA", "AA", "A", "BBB", "BB"];

/// 新建时未填信用等级的默认档位。选 A 而不是最高档：默认值只是「未评级」的占位，
/// 给 AAA 会让新建供应商看起来都已过最高评级，与实际不符。
const CREDIT_RATING_DEFAULT: &str = "A";

/// 规范化并校验信用等级：去空白、大写；缺失/空串返回 None。
/// 非法取值直接 400，不落库（避免出现 'aa'、'AAA ' 这类脏值）。
fn normalize_credit_rating(input: Option<&str>) -> Result<Option<String>, TopemsError> {
    let raw = match input {
        Some(v) if !v.trim().is_empty() => v.trim().to_ascii_uppercase(),
        _ => return Ok(None),
    };
    if !CREDIT_RATING_VALUES.contains(&raw.as_str()) {
        return Err(TopemsError::ValidationFailed(format!(
            "无效的信用等级 '{}'，可选值：{}",
            raw,
            CREDIT_RATING_VALUES.join(" / ")
        )));
    }
    Ok(Some(raw))
}

/// 校验 category_code 在字典表中存在且启用；不存在则返回 400。
/// 若 category_code 为 None（请求没给），直接放行——允许写入但留 NULL，不在 Rust 里硬编码中英文映射。
async fn validate_category_code(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    category_code: &Option<String>,
) -> Result<(), TopemsError> {
    let code = match category_code {
        Some(c) if !c.trim().is_empty() => c.clone(),
        _ => return Ok(()),
    };
    let exists: Option<(i64,)> = sqlx::query_as(
        r#"SELECT 1::bigint FROM master_data.mdm_supplier_categories
           WHERE code = $1 AND status = 'active' AND deleted_at IS NULL
           LIMIT 1"#,
    )
    .bind(&code)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| {
        tracing::error!("校验供应商类别字典失败: {}", e);
        TopemsError::Internal("校验供应商类别字典失败".to_string())
    })?;
    if exists.is_some() {
        Ok(())
    } else {
        Err(TopemsError::ValidationFailed(format!(
            "供应商类别编码 '{}' 在字典表中不存在或未启用",
            code
        )))
    }
}

/// 把唯一约束冲突（SQLSTATE 23505）翻译为 400 业务错误；其它错误原样包装为 500。
fn map_write_error(e: sqlx::Error, ctx: &str) -> TopemsError {
    if let Some(db_err) = e.as_database_error() {
        if db_err.code().as_deref() == Some("23505") {
            return TopemsError::ValidationFailed("供应商编号已存在".to_string());
        }
    }
    tracing::error!("{}: {}", ctx, e);
    TopemsError::Internal(format!("{}失败", ctx))
}

/// POST /api/master-data/suppliers —— 创建一条 MDM 权威供应商。
/// `source_system` 强制写死为 `'mdm'`，`source_id` 为 NULL（本接口直接在权威表建档）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = CreateSupplierRequest,
    path = "/api/master-data/suppliers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn create_supplier(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateSupplierRequest>,
) -> ApiResponse<Supplier> {
    // 必填字段校验（与表 NOT NULL 对齐，提前返回 400，不撞 DB 约束报 500）
    // 供应商编码留空由后端自动生成 SUP-xxxxxxxx（与既有 mdm 编码格式一致），避免前端留空即 400
    let supplier_no = match req.supplier_no.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("SUP-{}", &Uuid::new_v4().simple().to_string()[..8]),
    };
    let name = req
        .name
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("name 为必填字段".to_string()));
    }
    let status = match req.status.as_deref() {
        None | Some("") => SupplierStatus::DEFAULT,
        Some(raw) => match SupplierStatus::from_db_str(raw) {
            Some(status) => status,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商状态".to_string(),
                ))
            }
        },
    };
    let risk_level = req
        .risk_level
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "low".to_string());

    // 信用等级：非法值 400；未填落默认档，避免新建供应商的「信用等级」列长期为空
    let credit_rating = match normalize_credit_rating(req.credit_rating.as_deref()) {
        Ok(Some(v)) => v,
        Ok(None) => CREDIT_RATING_DEFAULT.to_string(),
        Err(e) => return ApiResponse::from(e),
    };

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

    // category_code 一致性：给了就查字典；不在字典里 → 400
    if let Err(e) = validate_category_code(&mut db_scope, &req.category_code).await {
        return ApiResponse::from(e);
    }

    // D 类写路径：只允许租户通道，缺失/非法/nil 租户即 400；body 里的
    // tenant_id 不参与解析（不允许跨租户创建）。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };

    let row: Result<Option<Supplier>, sqlx::Error> = sqlx::query_as(
        r#"INSERT INTO master_data.mdm_suppliers
             (supplier_no, name, legal_name, category, category_code, status, risk_level,
              tax_id, address, contact_person, phone, email, website,
              credit_rating, bank_name, bank_account, remarks, name_en, lead_time_days,
              tenant_id, source_system, source_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7,
                   $8, $9, $10, $11, $12, $13,
                   $14, $15, $16, $17, $18, $19,
                   $20, 'mdm', NULL)
           RETURNING id::text, supplier_no, name, legal_name, category, category_code, status,
                     tax_id, address, contact_person, phone, email, website,
                     credit_rating, risk_level, bank_name, bank_account, remarks,
                     name_en, lead_time_days, source_system, source_id::text,
                     created_at, updated_at"#,
    )
    .bind(&supplier_no)
    .bind(&name)
    .bind(&req.legal_name)
    .bind(&req.category)
    .bind(&req.category_code)
    .bind(status.as_db_str())
    .bind(&risk_level)
    .bind(&req.tax_id)
    .bind(&req.address)
    .bind(&req.contact_person)
    .bind(&req.phone)
    .bind(&req.email)
    .bind(&req.website)
    .bind(&credit_rating)
    .bind(&req.bank_name)
    .bind(&req.bank_account)
    .bind(&req.remarks)
    .bind(&req.name_en)
    .bind(req.lead_time_days)
    .bind(scope.create_tenant_id())
    .fetch_optional(&mut db_scope)
    .await;

    match row {
        Ok(Some(s)) => {
            // 主写入已提交（本接口无显式事务，单条 INSERT 即提交），后台异步同步到 scm/srm。
            // 同步失败只落死信，不影响主请求返回。
            let payload = SupplierSyncPayload {
                supplier_no: s.supplier_no.clone(),
                name: s.name.clone(),
                legal_name: s.legal_name.clone(),
                category: s.category.clone(),
                category_code: s.category_code.clone(),
                status: s.status.clone(),
                tax_id: s.tax_id.clone(),
                address: s.address.clone(),
                contact_person: s.contact_person.clone(),
                phone: s.phone.clone(),
                email: s.email.clone(),
                website: s.website.clone(),
                credit_rating: s.credit_rating.clone(),
                risk_level: s.risk_level.clone(),
                bank_name: s.bank_name.clone(),
                bank_account: s.bank_account.clone(),
                remarks: s.remarks.clone(),
                name_en: s.name_en.clone(),
                lead_time_days: s.lead_time_days,
                tenant_id: None,
            };
            // 补 tenant_id：从 s 里没有，单独查一次（轻量，仅后台同步用）
            let db = state.db.clone();
            let sno = s.supplier_no.clone();
            let tenant_id = match sqlx::query_scalar::<_, Option<Uuid>>(
                "SELECT tenant_id FROM master_data.mdm_suppliers WHERE supplier_no = $1 AND deleted_at IS NULL",
            )
            .bind(&sno)
            .fetch_optional(&mut db_scope)
            .await
            {
                Ok(v) => v.flatten(),
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        supplier_no = %sno,
                        "补 tenant_id 失败，下游同步将不带租户"
                    );
                    None
                }
            };
            let mut payload = payload;
            payload.tenant_id = tenant_id;
            let event_tenant = payload.tenant_id;
            spawn_mdm_to_downstream(db, payload, SyncOp::Create);
            if let Ok(uid) = Uuid::parse_str(&s.id) {
                defer_searchable_emit(&state, uid);
            }
            crate::modules::mdm_event_publish::defer_supplier_event(
                MasterDataAction::Created,
                &s.id,
                &s.supplier_no,
                &s.name,
                &s.status,
                event_tenant,
                vec!["supplier_no".to_string(), "name".to_string()],
            );
            api_success(s)
        }
        Ok(None) => ApiResponse::from(TopemsError::Internal("创建供应商失败".to_string())),
        Err(e) => ApiResponse::from(map_write_error(e, "创建供应商")),
    }
}

/// PATCH /api/master-data/suppliers/:id —— 部分更新（只更新请求里给出的字段）。
#[utoipa::path(
    patch,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = UpdateSupplierRequest,
    path = "/api/master-data/suppliers/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn update_supplier(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateSupplierRequest>,
) -> ApiResponse<Supplier> {
    // 必填字段若在请求中给出但为空字符串，提前 400（不允许把 NOT NULL 列清空）
    if let Some(v) = req.name.as_ref() {
        if v.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "name 不能为空字符串".to_string(),
            ));
        }
    }
    if let Some(v) = req.status.as_ref() {
        if v.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "status 不能为空字符串".to_string(),
            ));
        }
    }
    let status = match req.status.as_deref() {
        None | Some("") => None,
        Some(raw) => match SupplierStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的供应商状态".to_string(),
                ))
            }
        },
    };
    if let Some(v) = req.risk_level.as_ref() {
        if v.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "risk_level 不能为空字符串".to_string(),
            ));
        }
    }
    // 信用等级：给了就校验（非法 400）；没给/空串表示不改，SQL 侧 COALESCE 保留原值
    let credit_rating = match normalize_credit_rating(req.credit_rating.as_deref()) {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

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

    // category_code 一致性：若请求给了新值，校验字典
    if let Err(e) = validate_category_code(&mut db_scope, &req.category_code).await {
        return ApiResponse::from(e);
    }

    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };
    let row: Result<Option<Supplier>, sqlx::Error> = sqlx::query_as(
        r#"UPDATE master_data.mdm_suppliers SET
             name = COALESCE($2, name),
             status = COALESCE($3, status),
             risk_level = COALESCE($4, risk_level),
             legal_name = COALESCE($5, legal_name),
             category = COALESCE($6, category),
             category_code = COALESCE($7, category_code),
             tax_id = COALESCE($8, tax_id),
             address = COALESCE($9, address),
             contact_person = COALESCE($10, contact_person),
             phone = COALESCE($11, phone),
             email = COALESCE($12, email),
             website = COALESCE($13, website),
             credit_rating = COALESCE($14, credit_rating, 'A'),
             bank_name = COALESCE($15, bank_name),
             bank_account = COALESCE($16, bank_account),
             remarks = COALESCE($17, remarks),
             name_en = COALESCE($18, name_en),
             lead_time_days = COALESCE($19, lead_time_days),
             updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL
             AND tenant_id = $20::uuid
           RETURNING id::text, supplier_no, name, legal_name, category, category_code, status,
                     tax_id, address, contact_person, phone, email, website,
                     credit_rating, risk_level, bank_name, bank_account, remarks,
                     name_en, lead_time_days, source_system, source_id::text,
                     created_at, updated_at"#,
    )
    .bind(id)
    .bind(req.name)
    .bind(status)
    .bind(req.risk_level)
    .bind(req.legal_name)
    .bind(req.category)
    .bind(req.category_code)
    .bind(req.tax_id)
    .bind(req.address)
    .bind(req.contact_person)
    .bind(req.phone)
    .bind(req.email)
    .bind(req.website)
    .bind(&credit_rating)
    .bind(req.bank_name)
    .bind(req.bank_account)
    .bind(req.remarks)
    .bind(req.name_en)
    .bind(req.lead_time_days)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await;

    match row {
        Ok(Some(s)) => {
            // 主写入已提交，后台同步到 scm/srm
            let db = state.db.clone();
            let sno = s.supplier_no.clone();
            let tenant_id = sqlx::query_scalar::<_, Option<Uuid>>(
                "SELECT tenant_id FROM master_data.mdm_suppliers WHERE supplier_no = $1 AND deleted_at IS NULL",
            )
            .bind(&sno)
            .fetch_optional(&mut db_scope)
            .await;
            let tenant_id = match tenant_id {
                Ok(v) => v.flatten(),
                Err(e) => {
                    tracing::error!(error = %e, "查询供应商租户失败，下游同步将不带 tenant_id");
                    None
                }
            };
            let payload = SupplierSyncPayload {
                supplier_no: s.supplier_no.clone(),
                name: s.name.clone(),
                legal_name: s.legal_name.clone(),
                category: s.category.clone(),
                category_code: s.category_code.clone(),
                status: s.status.clone(),
                tax_id: s.tax_id.clone(),
                address: s.address.clone(),
                contact_person: s.contact_person.clone(),
                phone: s.phone.clone(),
                email: s.email.clone(),
                website: s.website.clone(),
                credit_rating: s.credit_rating.clone(),
                risk_level: s.risk_level.clone(),
                bank_name: s.bank_name.clone(),
                bank_account: s.bank_account.clone(),
                remarks: s.remarks.clone(),
                name_en: s.name_en.clone(),
                lead_time_days: s.lead_time_days,
                tenant_id,
            };
            let event_tenant = payload.tenant_id;
            spawn_mdm_to_downstream(db, payload, SyncOp::Update);
            if let Ok(uid) = Uuid::parse_str(&s.id) {
                defer_searchable_emit(&state, uid);
            }
            crate::modules::mdm_event_publish::defer_supplier_event(
                MasterDataAction::Updated,
                &s.id,
                &s.supplier_no,
                &s.name,
                &s.status,
                event_tenant,
                Vec::new(),
            );
            api_success(s)
        }
        Ok(None) => ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
        Err(e) => ApiResponse::from(map_write_error(e, "更新供应商")),
    }
}

/// 登记「请求事务提交后」发布供应商可搜索快照事件。
///
/// MDM 写路径复用请求级 RLS 事务（中间件在 2xx 后统一提交），因此不能在 handler 内
/// 直接读快照（此时未提交，读到的是旧行）；用 `defer_post_commit` 把发布推迟到提交成功之后，
/// 事务回滚/非 2xx 时整队丢弃，不会产生幻影事件。
fn defer_searchable_emit(state: &AppState, supplier_id: Uuid) {
    let db = state.system_pool.clone();
    let publisher = state.event_publisher.clone();
    topems_shared_auth::middleware::tenant::defer_post_commit(Box::new(move || {
        Box::pin(async move {
            crate::modules::searchable_projection::emit_after_commit(&db, &publisher, supplier_id)
                .await;
        })
    }));
}

/// DELETE /api/master-data/suppliers/:id —— 软删（只置 deleted_at，绝不物理删除）。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/suppliers/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn delete_supplier(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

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

    // RETURNING 拿到 supplier_no + tenant_id，用于后台同步软删 scm/srm
    let deleted: Result<Option<(String, Option<Uuid>)>, sqlx::Error> = sqlx::query_as(
        r#"UPDATE master_data.mdm_suppliers
           SET deleted_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL
             AND tenant_id = $2::uuid
           RETURNING supplier_no, tenant_id"#,
    )
    .bind(id)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await;

    match deleted {
        Ok(Some((supplier_no, tenant_id))) => {
            // 主写入已提交，后台同步软删 scm/srm
            let db = state.db.clone();
            crate::modules::mdm_event_publish::defer_supplier_event(
                MasterDataAction::Deleted,
                &id.to_string(),
                &supplier_no,
                "",
                "deleted",
                tenant_id,
                Vec::new(),
            );
            let payload = SupplierSyncPayload {
                supplier_no,
                name: String::new(),
                legal_name: None,
                category: None,
                category_code: None,
                status: String::new(),
                tax_id: None,
                address: None,
                contact_person: None,
                phone: None,
                email: None,
                website: None,
                credit_rating: None,
                risk_level: String::new(),
                bank_name: None,
                bank_account: None,
                remarks: None,
                name_en: None,
                lead_time_days: None,
                tenant_id,
            };
            spawn_mdm_to_downstream(db, payload, SyncOp::Delete);
            defer_searchable_emit(&state, id);
            api_success("删除成功".to_string())
        }
        Ok(None) => ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
        Err(e) => {
            tracing::error!("删除供应商失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除供应商失败".to_string()))
        }
    }
}

#[cfg(test)]
mod credit_rating_tests {
    use super::*;

    #[test]
    fn default_is_a_member_of_values() {
        assert!(CREDIT_RATING_VALUES.contains(&CREDIT_RATING_DEFAULT));
        // 默认值必须是中性档：给 AAA 会让未评级供应商看起来已过最高评级
        assert_eq!(CREDIT_RATING_DEFAULT, "A");
    }

    #[test]
    fn missing_or_blank_returns_none() {
        assert!(normalize_credit_rating(None).unwrap().is_none());
        assert!(normalize_credit_rating(Some("")).unwrap().is_none());
        assert!(normalize_credit_rating(Some("   ")).unwrap().is_none());
    }

    #[test]
    fn trims_and_upcases_valid_values() {
        for v in CREDIT_RATING_VALUES {
            assert_eq!(
                normalize_credit_rating(Some(v)).unwrap().as_deref(),
                Some(v)
            );
        }
        assert_eq!(
            normalize_credit_rating(Some("aaa")).unwrap().as_deref(),
            Some("AAA")
        );
        assert_eq!(
            normalize_credit_rating(Some(" bb ")).unwrap().as_deref(),
            Some("BB")
        );
    }

    #[test]
    fn rejects_unknown_values_with_actionable_message() {
        for bad in ["XYZ", "a+", "AA-", "aaa a"] {
            let err = normalize_credit_rating(Some(bad)).unwrap_err();
            match err {
                TopemsError::ValidationFailed(msg) => {
                    assert!(msg.contains("无效的信用等级"), "msg={msg}");
                    // 回显可选值，前端/调用方无需查文档
                    for v in CREDIT_RATING_VALUES {
                        assert!(msg.contains(v), "msg 缺少可选值 {v}: {msg}");
                    }
                }
                other => panic!("期望 ValidationFailed，实际 {other:?}"),
            }
        }
    }
}
