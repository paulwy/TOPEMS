use axum::extract::{Extension, Query, State};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_core::TopemsError;
use topems_shared_db::scope::{Db, ScopedTxn};
use topems_shared_db::PLATFORM_TENANT_ID;
use uuid::Uuid;

use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::api_success;
use topems_shared_core::response::ApiResponse;

use crate::models::{
    SearchRequest, SearchResponse, SearchResult, SearchSuggestion, SuggestionKind,
};

use crate::scoring::{
    calculate_pagination, calculate_relevance, compare_search_results, count_facets,
    deduplicate_results, detect_search_type, extract_snippet, highlight_term, matches_filter,
    normalize_query, tokenize,
};

use std::collections::HashSet;

/// 请求链路的租户来源：缺、空、非法 UUID、nil 一律 400，不降级为 nil 租户。
/// 本服务改用 `tenant_middleware_no_txn` 后，handler 自开作用域需要显式租户。
fn require_tenant<T>(claims: &Claims) -> Result<Uuid, ApiResponse<T>> {
    let raw = claims
        .tenant_id
        .as_deref()
        .ok_or_else(|| ApiResponse::bad_request("缺少租户上下文：请提供 x-tenant-id"))?;
    let tenant = Uuid::parse_str(raw.trim())
        .map_err(|_| ApiResponse::bad_request("租户上下文非法：x-tenant-id 不是合法 UUID"))?;
    if tenant.is_nil() {
        return Err(ApiResponse::bad_request(
            "租户上下文非法：x-tenant-id 不能是 nil UUID",
        ));
    }
    Ok(tenant)
}

#[derive(Debug, Clone, FromRow)]
struct UserSearchRow {
    id: Uuid,
    username: String,
    email: String,
    full_name: Option<String>,
    status: String,
}

#[derive(Debug, Clone, FromRow)]
struct DocumentSearchRow {
    id: Uuid,
    name: String,
    #[allow(dead_code)]
    path: String,
    mime_type: Option<String>,
}

/// 实体投影行（public.search_entity_projections，B1/F-37 终态本地读模型）
#[derive(Debug, Clone, FromRow)]
struct ProjectionRow {
    entity_id: Uuid,
    name: Option<String>,
    contact_person: Option<String>,
    contact_phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    status: Option<String>,
    remark: Option<String>,
    /// 供应商分类（MDM 权威源）；其他实体为 NULL
    category: Option<String>,
    /// 供应商信用等级；其他实体为 NULL
    credit_rating: Option<String>,
}

/// 公共数据归属：投影表 `tenant_id NOT NULL DEFAULT 零租户`，超管创建的公共行（erp 侧 NULL 归属）
/// 与历史数据在投影里都落成 PLATFORM_TENANT_ID，语义等价于"平台公共/无归属"，对任意租户可见。
/// 显式引用共享常量而非裸零 UUID 字面量，避免绕过租户门禁的隐式全局读。

/// 关键词 → LIKE 模式；`match_all` 为类别检索（如直接搜「物料」），命中该模块全部行。
fn like_pattern(keyword: &str, match_all: bool) -> String {
    if match_all {
        "%".to_string()
    } else {
        format!("%{}%", keyword)
    }
}

/// 按实体类型检索本地投影（tenant 隔离 + ILIKE）。失败降级为空结果。
///
/// 可见性口径：请求租户自己的行 + 公共行（零租户）。erp 侧超管创建的公共主数据（如物料）
/// 落 `tenant_id IS NULL`，投影里归一为 PLATFORM_TENANT_ID，若不给公共行开口子，这类行对所有
/// 业务租户都检索不到（与 erp RLS 允许 `tenant_id IS NULL` 可见的口径不一致）。
async fn query_projection(
    conn: &mut ScopedTxn<'_>,
    entity_type: &str,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<ProjectionRow> {
    let kw = like_pattern(keyword, match_all);
    match sqlx::query_as::<_, ProjectionRow>(
        r#"SELECT entity_id, name, contact_person, contact_phone, email, address, status, remark,
                  category, credit_rating
           FROM public.search_entity_projections
           WHERE entity_type = $1
             AND (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::UUID OR tenant_id = $4::UUID)
             AND (
                $5::BOOL
                OR name ILIKE $2 OR contact_person ILIKE $2 OR contact_phone ILIKE $2
                OR email ILIKE $2 OR address ILIKE $2 OR status ILIKE $2 OR remark ILIKE $2
                OR category ILIKE $2 OR credit_rating ILIKE $2
             )
           ORDER BY source_updated_at DESC NULLS LAST
           LIMIT $3"#,
    )
    .bind(entity_type)
    .bind(kw)
    .bind(limit)
    .bind(PLATFORM_TENANT_ID)
    .bind(match_all)
    .fetch_all(&mut *conn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("搜索投影({})失败: {}", entity_type, e);
            Vec::new()
        }
    }
}

async fn search_users(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    let keyword_like = like_pattern(keyword, match_all);

    // 表归属（DB 分片侦察）：unqualified `iam.users` 命中 iam.users（认证身份权威表，
    // 2026-10-28 双身份表收敛后 core_users 已废弃）。全局身份目录按设计全局检索，
    // 不做 tenant 过滤——避免"假过滤"。
    let rows: Vec<UserSearchRow> = match sqlx::query_as(only_own_schema_query!(
        "public",
        r#"SELECT id, username, email, full_name, status
           FROM iam.users
           WHERE username ILIKE $1 OR email ILIKE $1 OR full_name ILIKE $1
           ORDER BY created_at DESC
           LIMIT $2"#,
        "iam"
    ))
    .bind(keyword_like)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("搜索用户失败: {}", e);
            return Vec::new();
        }
    };

    rows.into_iter()
        .map(|r| SearchResult {
            id: r.id.to_string(),
            title: r.full_name.unwrap_or_else(|| r.username.clone()),
            description: Some(format!("{} | {}", r.email, r.status)),
            module: "user".to_string(),
            // Web 端没有用户详情路由（/system/users/:id 不存在），落到 IAM 用户列表
            path: "/iam/user".to_string(),
            type_name: "用户".to_string(),
            relevance: None,
            snippet: None,
        })
        .collect()
}

async fn search_customers(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    // B1/F-37 终态：只读本地实体投影（erp 事件维护），不再 query-time 调 erp HTTP API
    let rows = query_projection(&mut *conn, "customer", keyword, limit, match_all).await;

    rows.into_iter()
        .map(|r| {
            let description = match (
                r.contact_person.as_ref(),
                r.contact_phone.as_ref(),
                r.address.as_ref(),
            ) {
                (Some(cp), Some(p), Some(a)) => Some(format!("{} | {} | {}", cp, p, a)),
                (Some(cp), Some(p), None) => Some(format!("{} | {}", cp, p)),
                (Some(cp), None, Some(a)) => Some(format!("{} | {}", cp, a)),
                (None, Some(p), Some(a)) => Some(format!("{} | {}", p, a)),
                (Some(cp), None, None) => Some(cp.clone()),
                (None, Some(p), None) => Some(p.clone()),
                (None, None, Some(a)) => Some(a.clone()),
                _ => None,
            };
            SearchResult {
                id: r.entity_id.to_string(),
                title: r.name.unwrap_or_default(),
                description,
                module: "customer".to_string(),
                // erp 客户无详情页（Web 端只有列表 /erp/customer-management），
                // 原 /crm/customers/{id} 指向 crm 域，erp 客户必 404。
                path: "/erp/customer-management".to_string(),
                type_name: "客户".to_string(),
                relevance: None,
                snippet: None,
            }
        })
        .collect()
}

async fn search_orders(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    // B1/F-37 终态：销售/采购订单均读本地投影
    let mut results: Vec<SearchResult> = Vec::new();

    let half = (limit / 2).max(1);
    let sales_hits = query_projection(&mut *conn, "sales_order", keyword, half, match_all).await;
    results.extend(sales_hits.into_iter().map(|r| SearchResult {
        id: r.entity_id.to_string(),
        title: r.name.unwrap_or_default(),
        description: r.remark.or(r.status),
        module: "order".to_string(),
        path: "/erp/sales-orders".to_string(),
        type_name: "订单".to_string(),
        relevance: None,
        snippet: None,
    }));

    let purchase_hits =
        query_projection(&mut *conn, "purchase_order", keyword, half, match_all).await;
    results.extend(purchase_hits.into_iter().map(|r| SearchResult {
        id: r.entity_id.to_string(),
        title: r.name.unwrap_or_default(),
        description: r.remark.or(r.status),
        module: "order".to_string(),
        path: "/erp/purchase-order".to_string(),
        type_name: "订单".to_string(),
        relevance: None,
        snippet: None,
    }));

    results
}

/// 物料（erp.materials 投影，entity_type = "material"）。
/// 前端物料列表页 `/rd/material` 直接读 erp /materials，与投影同源，故结果落到该页。
async fn search_materials(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    let rows = query_projection(&mut *conn, "material", keyword, limit, match_all).await;

    rows.into_iter()
        .map(|r| {
            let mut desc_parts: Vec<String> = Vec::new();
            if let Some(cp) = r.contact_person.as_ref().filter(|v| !v.trim().is_empty()) {
                // 投影里 contact_person 复用为物料编码
                desc_parts.push(format!("编码 {}", cp));
            }
            if let Some(addr) = r.address.as_ref().filter(|v| !v.trim().is_empty()) {
                // 投影里 address 复用为规格型号
                desc_parts.push(addr.clone());
            }
            if let Some(status) = r.status.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(status.clone());
            }
            SearchResult {
                id: r.entity_id.to_string(),
                title: r.name.unwrap_or_default(),
                description: if desc_parts.is_empty() {
                    r.remark
                } else {
                    Some(desc_parts.join(" | "))
                },
                module: "product".to_string(),
                path: "/rd/material".to_string(),
                type_name: "物料".to_string(),
                relevance: None,
                snippet: None,
            }
        })
        .collect()
}

/// 供应商（erp.suppliers 投影，entity_type = "supplier"）。
/// 投影里 remark 复用为供应商编码；Web 端只有供应商列表页 `/erp/supplier-management`。
async fn search_suppliers(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    let rows = query_projection(&mut *conn, "supplier", keyword, limit, match_all).await;

    rows.into_iter()
        .map(|r| {
            let mut desc_parts: Vec<String> = Vec::new();
            if let Some(code) = r.remark.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(format!("编码 {}", code));
            }
            if let Some(cat) = r.category.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(format!("分类 {}", cat));
            }
            if let Some(cr) = r.credit_rating.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(format!("信用 {}", cr));
            }
            if let Some(cp) = r.contact_person.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(cp.clone());
            }
            if let Some(status) = r.status.as_ref().filter(|v| !v.trim().is_empty()) {
                desc_parts.push(status.clone());
            }
            SearchResult {
                id: r.entity_id.to_string(),
                title: r.name.unwrap_or_default(),
                description: if desc_parts.is_empty() {
                    None
                } else {
                    Some(desc_parts.join(" | "))
                },
                module: "supplier".to_string(),
                path: "/erp/supplier-management".to_string(),
                type_name: "供应商".to_string(),
                relevance: None,
                snippet: None,
            }
        })
        .collect()
}

/// 类别检索：关键词本身就是模块名/模块别称时，直接列出该模块的（租户内）最近数据，
/// 而不是拿"物料"两个字去做 ILIKE 文本匹配（那儿命中率几乎为零）。
fn category_of(keyword: &str) -> Option<&'static str> {
    let k = keyword.trim();
    let module = match k {
        "客户" | "客户管理" | "客户列表" | "customer" | "customers" | "crm" => "customer",
        "订单" | "销售订单" | "采购订单" | "订单列表" | "order" | "orders" => "order",
        "物料" | "物料主数据" | "物料管理" | "商品" | "material" | "materials" | "product" => {
            "product"
        }
        "文档" | "文件" | "附件" | "document" | "documents" | "file" | "files" => "document",
        "供应商" | "供应商管理" | "供货商" | "厂商" | "supplier" | "suppliers" => {
            "supplier"
        }
        "用户" | "用户管理" | "员工" | "人员" | "user" | "users" => "user",
        _ => return None,
    };
    Some(module)
}

pub(crate) async fn search_documents(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    limit: i64,
    match_all: bool,
) -> Vec<SearchResult> {
    let keyword_like = like_pattern(keyword, match_all);

    // 表归属：unqualified `core_files` 命中 public.core_files（tenant_id uuid NOT NULL，
    // 业务租户隔离表）。显式按 app.tenant_id 过滤，与 query_projection 同款 COALESCE 语义；
    // 未设置租户上下文时回退零 UUID（仅命中全局/无归属文件）。
    let rows: Vec<DocumentSearchRow> = match sqlx::query_as(
        r#"SELECT id, name, path, mime_type
           FROM public.core_files
           WHERE ($3::BOOL OR name ILIKE $1 OR path ILIKE $1)
             AND (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::UUID OR tenant_id = $4::UUID)
           ORDER BY created_at DESC
           LIMIT $2"#,
    )
    .bind(keyword_like)
    .bind(limit)
    .bind(match_all)
    .bind(PLATFORM_TENANT_ID)
    .fetch_all(&mut *conn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("搜索文档失败: {}", e);
            return Vec::new();
        }
    };

    rows.into_iter()
        .map(|r| SearchResult {
            id: r.id.to_string(),
            title: r.name,
            description: r.mime_type.clone(),
            module: "document".to_string(),
            // 文档详情页是 /doc/documents/:id，/files/:id 在 Web 端没有对应页面
            path: format!("/doc/documents/{}", r.id),
            type_name: "文档".to_string(),
            relevance: None,
            snippet: None,
        })
        .collect()
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(crate) async fn search_all(
    conn: &mut ScopedTxn<'_>,
    keyword: &str,
    modules: &Option<Vec<String>>,
    limit: i64,
) -> Vec<SearchResult> {
    let mut results: Vec<SearchResult> = Vec::new();
    // 单模块配额下限 3：limit 小时（如 page_size=10 → 10/6=1）仍能给出可用列表；
    // 类别检索时命中模块独占整份 limit，避免"搜『订单』只回 1 条"。
    let per_module_limit = (limit / 6).max(3);

    // 类别检索：关键词等于模块名（"物料"/"订单"/"客户"…）时，直接列出该模块数据。
    let category = category_of(keyword);

    let should_search = |module: &str| {
        modules
            .as_ref()
            .is_none_or(|mods| mods.iter().any(|m| matches_filter(module, m)))
    };

    let category_hits = |module: &str| category.is_some_and(|c| c == module);
    let module_limit = |module: &str| {
        if category_hits(module) {
            limit
        } else {
            per_module_limit
        }
    };

    if should_search("user") {
        results.extend(
            search_users(
                &mut *conn,
                keyword,
                module_limit("user"),
                category_hits("user"),
            )
            .await,
        );
    }

    if should_search("customer") {
        results.extend(
            search_customers(
                &mut *conn,
                keyword,
                module_limit("customer"),
                category_hits("customer"),
            )
            .await,
        );
    }

    if should_search("order") {
        results.extend(
            search_orders(
                &mut *conn,
                keyword,
                module_limit("order"),
                category_hits("order"),
            )
            .await,
        );
    }

    if should_search("product") {
        results.extend(
            search_materials(
                &mut *conn,
                keyword,
                module_limit("product"),
                category_hits("product"),
            )
            .await,
        );
    }

    if should_search("supplier") {
        results.extend(
            search_suppliers(
                &mut *conn,
                keyword,
                module_limit("supplier"),
                category_hits("supplier"),
            )
            .await,
        );
    }

    if should_search("document") {
        results.extend(
            search_documents(
                &mut *conn,
                keyword,
                module_limit("document"),
                category_hits("document"),
            )
            .await,
        );
    }

    results.sort_by(|a, b| b.title.cmp(&a.title));
    results.into_iter().take(limit as usize).collect()
}

/// 尾斜杠别名：`GET /api/search/`（axum 严格匹配，前端带斜杠调用需要独立挂载）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:query:read"])),
    path = "/api/search/",
    tag = "fulltext",
    params(
        ("keyword" = String, Query, description = "搜索关键词"),
        ("page" = Option<i64>, Query, description = "页码（默认 1）"),
        ("page_size" = Option<i64>, Query, description = "每页数量（默认 20，最大 100）"),
        ("modules" = Option<Vec<String>>, Query, description = "限定搜索模块列表，如 user/customer/order/document"),
    ),
    responses(
        (status = 200, description = "搜索结果（尾斜杠别名，语义同 /api/search）"),
        (status = 400, description = "搜索关键词为空"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn search_trailing_slash_handler(
    State(db): State<Db>,
    Query(req): Query<SearchRequest>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<SearchResponse> {
    search_handler(State(db), Query(req), Extension(claims)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:query:read"])),
    path = "/api/search",
    tag = "fulltext",
    params(
        ("keyword" = String, Query, description = "搜索关键词"),
        ("page" = Option<i64>, Query, description = "页码（默认 1）"),
        ("page_size" = Option<i64>, Query, description = "每页数量（默认 20，最大 100）"),
        ("modules" = Option<Vec<String>>, Query, description = "限定搜索模块列表，如 user/customer/order/document"),
    ),
    responses(
        (status = 200, description = "搜索结果"),
        (status = 400, description = "搜索关键词为空"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn search_handler(
    State(db): State<Db>,
    Query(req): Query<SearchRequest>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<SearchResponse> {
    // 服务端处理耗时口径：本 handler 内的处理时间（不含后台双写与网络传输）。
    let started_at = std::time::Instant::now();

    let keyword = normalize_query(&req.keyword);
    if keyword.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "搜索关键词不能为空".to_string(),
        ));
    }

    let tenant = match require_tenant(&claims) {
        Ok(tenant) => tenant,
        Err(resp) => return resp,
    };
    // 中间件不再注入请求事务，按显式租户开只读作用域。
    // scope-exempt: no-request-txn
    let mut scope = match db.scope_read_for_tenant(tenant).await {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::server_error(&format!("scope begin failed: {e}")),
    };

    let search_type = detect_search_type(&req.keyword).to_string();

    let page = req.page.unwrap_or(1).max(1);
    let page_size = req.page_size.unwrap_or(20).min(100);

    let query_terms = tokenize(&keyword);

    let mut results = search_all(&mut scope, &keyword, &req.modules, page_size).await;

    for r in &mut results {
        let doc_fields = vec![
            r.title.clone(),
            r.description.clone().unwrap_or_default(),
            r.module.clone(),
            r.type_name.clone(),
        ];
        r.relevance = Some(calculate_relevance(&query_terms, &doc_fields));
    }

    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    results.sort_by(|a, b| {
        compare_search_results(
            a.relevance.unwrap_or(0.0),
            now_ts,
            b.relevance.unwrap_or(0.0),
            now_ts,
        )
    });

    let ids: Vec<String> = results.iter().map(|r| r.id.clone()).collect();
    if deduplicate_results(&ids).len() != ids.len() {
        let seen: HashSet<String> = ids.into_iter().collect();
        results.retain(|r| seen.contains(&r.id));
    }

    let highlight_term_kw = query_terms.first().map(|s| s.as_str()).unwrap_or(&keyword);
    for r in &mut results {
        r.title = highlight_term(&r.title, highlight_term_kw);
    }

    for r in &mut results {
        if let Some(desc) = &r.description {
            r.snippet = Some(extract_snippet(desc, highlight_term_kw, 50));
        }
    }

    let facet_pairs: Vec<(&str, &str)> = results
        .iter()
        .map(|r| (r.module.as_str(), r.type_name.as_str()))
        .collect();
    let facets = count_facets(&facet_pairs);

    let suggestions: Vec<SearchSuggestion> = results
        .iter()
        .take(5)
        .filter_map(|r| {
            r.title.split_whitespace().next().map(|w| SearchSuggestion {
                text: w.to_string(),
                kind: SuggestionKind::Entity,
                score: r.relevance.unwrap_or(0.0),
                highlight: None,
            })
        })
        .collect();

    let total = results.len() as i64;

    let (_offset, _total_pages, current_page) = calculate_pagination(page, page_size, total);

    // 双写（fire-and-forget，不阻塞响应）：
    //   public.search_recent — 用户级最近搜索，(user_id, keyword) 去重，支撑 /search/recent 读回
    //   public.search_logs   — 聚合搜索日志，按 query 聚合频次，支撑 /suggestions 词频排序
    // 两表已在迁移 20261115141800/142400 补齐所需列。
    let recent_user_id: Uuid = claims.sub.parse().unwrap_or_else(|_| Uuid::nil());
    let recent_tenant_id = topems_shared_auth::get_tenant_id_from_claims(&claims);
    let recent_keyword = keyword.clone();
    let recent_db = db.clone();
    let total_count = total;
    // 服务端处理耗时（毫秒整数），在调度后台写之前定格；未采集时写 NULL，不写 0。
    let elapsed_ms: i64 = i64::try_from(started_at.elapsed().as_millis()).unwrap_or(i64::MAX);
    tokio::spawn(async move {
        // 后台任务无请求事务：按显式租户短事务写入。
        let Ok(mut scope) = recent_db.scope_for_tenant(recent_tenant_id).await else {
            return;
        };
        // 1) 用户级：ON CONFLICT DO UPDATE 刷新 searched_at
        if let Err(e) = sqlx::query(
            "INSERT INTO public.search_recent (user_id, keyword, searched_at) VALUES ($1, $2, now()) \
             ON CONFLICT (user_id, keyword) DO UPDATE SET searched_at = now()",
        )
        .bind(recent_user_id)
        .bind(recent_keyword.as_str())
        .execute(&mut scope)
        .await
        {
            tracing::warn!(error = %e, "最近搜索写入失败（后台 fire-and-forget）");
        }

        // 2) 聚合级：append-only，无去重（suggestions 侧 GROUP BY 自行聚合）
        // duration_ms 记服务端处理耗时（毫秒整数）；created_at 用列默认值 CURRENT_TIMESTAMP
        if let Err(e) = sqlx::query(
            "INSERT INTO public.search_logs (tenant_id, user_id, query, result_count, duration_ms) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(recent_user_id)
        .bind(recent_keyword.as_str())
        .bind(i32::try_from(total_count).unwrap_or(i32::MAX))
        .bind(elapsed_ms)
        .execute(&mut scope)
        .await
        {
            tracing::warn!(error = %e, "搜索日志写入失败（后台 fire-and-forget）");
        }

        if let Err(e) = scope.commit().await {
            tracing::warn!(error = %e, "最近搜索后台事务提交失败");
        }
    });

    api_success(SearchResponse {
        items: results,
        total,
        page: current_page,
        page_size,
        search_type,
        facets,
        suggestions,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:read"])),
    path = "/health",
    tag = "health",
    responses(
        (status = 200, description = "服务健康"),
    ),
)]
pub async fn health_handler() -> &'static str {
    "OK"
}

// ==================== /suggestions ====================

#[derive(Debug, Deserialize)]
pub struct SuggestionsQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SuggestionsResponse {
    pub suggestions: Vec<String>,
}

/// GET /suggestions — 从 search_logs 聚合热门搜索词，支持按前缀过滤
#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:read"])),
    path = "/api/search/suggestions",
    tag = "search",
    responses(
        (status = 200, description = "搜索建议"),
    ),
)]
/// 搜索建议词聚合（供 HTTP handler 与 MCP 工具共用）：有前缀匹配历史搜索词 ILIKE，
/// 无前缀返回最近 7 天热门搜索词；按频次排序。查询失败返回空列表（best-effort）。
pub(crate) async fn suggest_terms(
    scope: &mut ScopedTxn<'_>,
    q: Option<&str>,
    limit: i64,
) -> Vec<String> {
    if let Some(q) = q.map(str::trim).filter(|s| !s.is_empty()) {
        // 有前缀：匹配历史搜索词中以该前缀开头的，按频次排序
        match sqlx::query_scalar::<_, String>(
            "SELECT query FROM public.search_logs
             WHERE query ILIKE $1
             GROUP BY query
             ORDER BY COUNT(*) DESC, MAX(created_at) DESC
             LIMIT $2",
        )
        .bind(format!("{}%", q))
        .bind(limit)
        .fetch_all(&mut *scope)
        .await
        {
            Ok(rows) => rows,
            Err(_) => Vec::new(),
        }
    } else {
        // 无前缀：返回最近 7 天热门搜索词
        match sqlx::query_scalar::<_, String>(
            "SELECT query FROM public.search_logs
             WHERE created_at >= NOW() - INTERVAL '7 days'
             GROUP BY query
             ORDER BY COUNT(*) DESC, MAX(created_at) DESC
             LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&mut *scope)
        .await
        {
            Ok(rows) => rows,
            Err(_) => Vec::new(),
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:read"])),
    path = "/api/search/suggestions",
    tag = "search",
    responses((status = 200, description = "OK"))
)]
pub async fn suggestions_handler(
    State(db): State<Db>,
    Query(params): Query<SuggestionsQuery>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<SuggestionsResponse> {
    let limit = params.limit.unwrap_or(10).clamp(1, 50);

    let tenant = match require_tenant(&claims) {
        Ok(tenant) => tenant,
        Err(resp) => return resp,
    };
    // 中间件不再注入请求事务，按显式租户开只读作用域。
    // scope-exempt: no-request-txn
    let mut scope = match db.scope_read_for_tenant(tenant).await {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::server_error(&format!("scope begin failed: {e}")),
    };
    let suggestions = suggest_terms(&mut scope, params.q.as_deref(), limit).await;

    api_success(SuggestionsResponse { suggestions })
}

// ==================== /search/recent（最近搜索，用户级） ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["search:read"])),
    path = "/api/search/recent",
    tag = "fulltext",
    responses(
        (status = 200, description = "当前用户最近搜索关键词列表"),
    ),
)]
pub async fn list_recent(
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<String>> {
    let user_id: Uuid = claims.sub.parse().unwrap_or_else(|_| Uuid::nil());
    let Ok(tenant) = require_tenant::<Vec<String>>(&claims) else {
        // 最近搜索为 best-effort 读：缺租户上下文时返回空列表。
        return api_success(Vec::new());
    };
    // 中间件不再注入请求事务，按显式租户开只读作用域。
    // scope-exempt: no-request-txn
    let Ok(mut scope) = db.scope_read_for_tenant(tenant).await else {
        return api_success(Vec::new());
    };
    // best-effort 展示列表：失败返回空，但必须显形。
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT keyword FROM public.search_recent \
         WHERE user_id = $1 ORDER BY searched_at DESC LIMIT 10",
    )
    .bind(user_id)
    .fetch_all(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::error!(error = %e, "查询最近搜索关键词失败，按空列表返回");
        Vec::new()
    });
    api_success(rows.into_iter().map(|(k,)| k).collect())
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["search:read"])),
    path = "/api/search/recent",
    tag = "fulltext",
    responses(
        (status = 200, description = "清空当前用户最近搜索"),
        (status = 500, description = "清空失败（作用域/删除/提交异常）"),
    ),
)]
pub async fn clear_recent(
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let user_id: Uuid = claims.sub.parse().unwrap_or_else(|_| Uuid::nil());
    let tenant = match require_tenant(&claims) {
        Ok(tenant) => tenant,
        Err(resp) => return resp,
    };
    // 中间件不再注入请求事务，写作用域在此显式提交。
    // scope-exempt: no-request-txn
    let mut scope = match db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "清空最近搜索作用域创建失败");
            return ApiResponse::server_error("清空最近搜索失败");
        }
    };
    if let Err(e) = sqlx::query("DELETE FROM public.search_recent WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut scope)
        .await
    {
        tracing::error!(error = %e, "清空最近搜索删除失败");
        // 就地中止：丢弃作用域即回滚，不让 5xx 看起来像一次成功的清理。
        drop(scope);
        return ApiResponse::server_error("清空最近搜索失败");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "清空最近搜索提交失败");
        return ApiResponse::server_error("清空最近搜索失败");
    }
    api_success("cleared".to_string())
}
