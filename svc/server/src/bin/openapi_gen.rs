//! OpenAPI 文档生成器
//!
//! 合并策略：
//! - 以 docs/api/openapi.json 手工基线（31 端点/27 域）为 base（base 优先，避免注解覆盖手工精选描述）
//! - 合并各域 crate 的 utoipa ApiDoc（pm / lims / crm / erp / finance，后续域接入时在此追加）
//! - 路径规范化：注解 path 若缺 /api/<域> 前缀，按来源域自动补齐（/finance/... → /api/finance/...，
//!   相对路径 /projects/... → /api/pm/projects/...；已带 /api/ 前缀的保留原样）
//! - 输出写回 docs/api/openapi.json（registry.rs include_str! 编译期内嵌，改后需重编译重启生效）
//!
//! 用法：cargo run -p topems-server --bin openapi-gen

use serde_json::{Map, Value};
use utoipa::OpenApi;

/// 进程内模块契约文档登记：真实 handler 上的 `#[utoipa::path]` 注解在此集中引用。
///
/// 覆盖 dashboard（进程内 trait 调用 finance）、平台模块（server/modules、server/ready）、
/// 注册表 canary 配置、订阅模块与 search 尾斜杠别名。原 `_doc_*` 影子占位已全部迁到
/// 真实 handler 上（2026-12-08）。
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    topems_server::modules::dashboard_module::financial_summary,
    topems_server::modules::dashboard_module::account_balance,
    topems_server::modules::dashboard_module::dashboard_info,
    topems_server::platform_module::server_modules,
    topems_server::platform_module::server_ready,
    topems_server::registry::canary_config,
    topems_server::modules::subscription_module::upsert_subscription,
    topems_server::modules::subscription_module::get_current_subscription,
    topems_server::modules::subscription_module::cancel_subscription,
))]
struct DashboardDoc;

fn normalize_path(path: &str, domain: &str) -> String {
    // 已带完整前缀（/api/... 或非域路径如 /mcp）保留
    if path.starts_with("/api/") || !path.starts_with('/') {
        return path.to_string();
    }
    // 域前缀匹配：/finance/vouchers → /api/finance/vouchers；/finance-v59/alerts → /api/finance-v59/alerts
    // 注意：必须按“路径段”判断前缀，不能用裸 strip_prefix——`/tickets` 会被 `/ticket` 剥成 `s`，
    // 生成出 `/api/tickets` 这种与实际挂载点（`/api/ticket`）不符的幻影路径。
    let seg_prefix = format!("/{domain}");
    if path == seg_prefix {
        format!("/api/{domain}")
    } else if let Some(rest) = path.strip_prefix(&format!("{seg_prefix}/")) {
        format!("/api/{domain}/{rest}")
    } else {
        // 相对路径：/projects/... → /api/pm/projects/...
        format!("/api/{domain}{path}")
    }
}

static REFRESH_META: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn is_shadow_operation_id(s: &str) -> bool {
    s.trim().is_empty() || s.contains("_doc_") || s.starts_with("_doc")
}

fn is_shadow_summary(s: &str) -> bool {
    s.trim().is_empty() || s.starts_with("文档用：")
}

/// operationId 去重：OpenAPI 要求全局唯一，但同一 service 内不同模块常有同名 handler
/// （`classify`/`generate`/`history` 等）。重名项统一改为 `<原 id>__<path 派生后缀>`，
/// 仅在重名集合内生效，唯一 id 保持原样，避免无谓 churn。
fn dedupe_operation_ids(paths: &mut Map<String, Value>) -> (usize, usize) {
    use std::collections::{HashMap, HashSet};
    let methods = [
        "get", "post", "put", "delete", "patch", "head", "options", "trace",
    ];
    let mut owners: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (path, ops) in paths.iter() {
        if let Some(obj) = ops.as_object() {
            for m in methods {
                if let Some(op) = obj.get(m) {
                    if let Some(id) = op.get("operationId").and_then(|v| v.as_str()) {
                        owners
                            .entry(id.to_string())
                            .or_default()
                            .push((path.clone(), m.to_string()));
                    }
                }
            }
        }
    }
    let dups: HashMap<String, Vec<(String, String)>> =
        owners.into_iter().filter(|(_, v)| v.len() > 1).collect();
    if dups.is_empty() {
        return (0, 0);
    }
    // 固定顺序，保证多次生成结果稳定
    let mut groups: Vec<(String, Vec<(String, String)>)> = dups.into_iter().collect();
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    let mut used: HashSet<String> = {
        let mut h = HashSet::new();
        for (path, ops) in paths.iter() {
            if let Some(obj) = ops.as_object() {
                for m in methods {
                    if let Some(id) = obj
                        .get(m)
                        .and_then(|o| o.get("operationId"))
                        .and_then(|v| v.as_str())
                    {
                        if !id.is_empty() {
                            h.insert(id.to_string());
                        }
                    }
                }
            }
        }
        h
    };
    let group_count = groups.len();
    let mut renamed = 0usize;
    for (orig, members) in groups {
        let mut members = members;
        members.sort();
        for (path, method) in members {
            let base_id = format!("{orig}__{}", path_slug(&path));
            let mut candidate = base_id.clone();
            let mut n = 2;
            while used.contains(&candidate) {
                candidate = format!("{base_id}_{n}");
                n += 1;
            }
            used.insert(candidate.clone());
            if let Some(op) = paths
                .get_mut(&path)
                .and_then(|v| v.as_object_mut())
                .and_then(|o| o.get_mut(&method))
            {
                op["operationId"] = Value::String(candidate);
                renamed += 1;
            }
        }
    }
    (group_count, renamed)
}

/// 路径派生后缀：/api/ai/documents/{id}/classify → ai_documents_by_id_classify
fn path_slug(path: &str) -> String {
    let mut s = path.trim_start_matches('/').to_string();
    if let Some(rest) = s.strip_prefix("api/") {
        s = rest.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                out.push_str("by_");
                while let Some(&n) = chars.peek() {
                    if n == '}' {
                        chars.next();
                        break;
                    }
                    let n = chars.next().unwrap();
                    if n.is_ascii_alphanumeric() {
                        out.push(n);
                    }
                }
            }
            '/' | '-' | '.' => out.push('_'),
            _ if c.is_ascii_alphanumeric() => out.push(c),
            _ => out.push('_'),
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "root".to_string()
    } else {
        trimmed
    }
}

fn merge_paths(
    base: &mut Map<String, Value>,
    doc_paths: Option<&Map<String, Value>>,
    domain: &str,
) {
    if let Some(dp) = doc_paths {
        for (path, ops) in dp {
            let final_path = normalize_path(path, domain);
            // 同路径按 method 合并（base 已有 method 保留，新增 method 并入）：
            // 此前"base 优先整体跳过"会吞掉给已有路径补的新 method（如 POST /tickets/{id}/sla）
            // 已有 method 仍以 base 为准，但 requestBody 缺失时用注解补齐：
            // 否则补了 request_body 注解重跑生成器，契约里依旧没有请求体。
            base.entry(final_path)
                .and_modify(|v| {
                    if let (Some(b), Some(d)) = (v.as_object_mut(), ops.as_object()) {
                        for (m, op) in d {
                            match b.get_mut(m) {
                                Some(Value::Object(existing)) => {
                                    if let Some(rb) = op.get("requestBody") {
                                        existing
                                            .entry("requestBody".to_string())
                                            .or_insert_with(|| rb.clone());
                                    }
                                    if REFRESH_META.load(std::sync::atomic::Ordering::Relaxed) {
                                        // 仅替换"影子/空"operationId，保持既有手工/历史命名稳定
                                        let cur_oid = existing
                                            .get("operationId")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("");
                                        if is_shadow_operation_id(cur_oid) {
                                            if let Some(oid) = op.get("operationId") {
                                                existing
                                                    .insert("operationId".to_string(), oid.clone());
                                            }
                                        }
                                        if let Some(sum) =
                                            op.get("summary").and_then(|v| v.as_str())
                                        {
                                            let cur = existing
                                                .get("summary")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("");
                                            if is_shadow_summary(cur) && !is_shadow_summary(sum) {
                                                existing.insert(
                                                    "summary".to_string(),
                                                    Value::String(sum.to_string()),
                                                );
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    b.insert(m.clone(), op.clone());
                                }
                            }
                        }
                    }
                })
                .or_insert_with(|| ops.clone());
        }
    }
}

fn merge_components(base: &mut Map<String, Value>, doc_components: Option<&Map<String, Value>>) {
    if let Some(dc) = doc_components {
        for (comp_key, comp_val) in dc {
            let entry = base
                .entry(comp_key.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if let (Some(base_obj), Some(doc_obj)) = (entry.as_object_mut(), comp_val.as_object()) {
                // schemas / securitySchemes 等子对象逐 key 合并（base 优先）
                for (sub_key, sub_val) in doc_obj {
                    base_obj
                        .entry(sub_key.clone())
                        .or_insert_with(|| sub_val.clone());
                }
            } else if !base.contains_key(comp_key) {
                base.insert(comp_key.clone(), comp_val.clone());
            }
        }
    }
}

fn merge_doc(
    merged_paths: &mut Map<String, Value>,
    merged_components: &mut Map<String, Value>,
    doc: &Value,
    domain: &str,
) {
    merge_paths(
        merged_paths,
        doc.get("paths").and_then(|v| v.as_object()),
        domain,
    );
    merge_components(
        merged_components,
        doc.get("components").and_then(|v| v.as_object()),
    );
}

// 各域 ApiDoc 聚合（按需追加后续域；domain 用于路径前缀规范化）。
// 先收集注解全集（anno_paths/anno_components），用于：
// 1) base 旧 key 修剪：仅保留 ∈ 注解集 或 SERVER_OWNED 白名单的路径，根治"只增不删"历史幽灵复发；
// 2) 随后并入 merged_paths（base 优先 + 注解补 method/新路径）。
fn collect_docs() -> Vec<(&'static str, Value)> {
    vec![
        (
            "pm",
            serde_json::to_value(topems_pm::modules::openapi::ApiDoc::openapi())
                .expect("pm ApiDoc 序列化失败"),
        ),
        (
            "lims",
            serde_json::to_value(topems_lims::openapi::LimsApiDoc::openapi())
                .expect("lims ApiDoc 序列化失败"),
        ),
        (
            "crm",
            serde_json::to_value(topems_crm::modules::openapi::CrmApiDoc::openapi())
                .expect("crm ApiDoc 序列化失败"),
        ),
        (
            "erp",
            serde_json::to_value(topems_erp::modules::openapi::ErpApiDoc::openapi())
                .expect("erp ApiDoc 序列化失败"),
        ),
        (
            "finance",
            serde_json::to_value(topems_finance::openapi::ApiDoc::openapi())
                .expect("finance ApiDoc 序列化失败"),
        ),
        (
            "qms",
            serde_json::to_value(topems_qms::openapi::QmsApiDoc::openapi())
                .expect("qms ApiDoc 序列化失败"),
        ),
        (
            "scm",
            serde_json::to_value(topems_scm::modules::openapi::ScmApiDoc::openapi())
                .expect("scm ApiDoc 序列化失败"),
        ),
        (
            "wms",
            serde_json::to_value(topems_wms::modules::openapi::WmsApiDoc::openapi())
                .expect("wms ApiDoc 序列化失败"),
        ),
        (
            "hrm",
            serde_json::to_value(topems_hrm::modules::openapi::ApiDoc::openapi())
                .expect("hrm ApiDoc 序列化失败"),
        ),
        (
            "mes",
            serde_json::to_value(topems_mes::modules::openapi::MesApiDoc::openapi())
                .expect("mes ApiDoc 序列化失败"),
        ),
        (
            "tms",
            serde_json::to_value(topems_tms::modules::openapi::TmsApiDoc::openapi())
                .expect("tms ApiDoc 序列化失败"),
        ),
        (
            "ticket",
            serde_json::to_value(topems_ticket::openapi::TicketApiDoc::openapi())
                .expect("ticket ApiDoc 序列化失败"),
        ),
        (
            "rd",
            serde_json::to_value(topems_rd::modules::openapi::ApiDoc::openapi())
                .expect("rd ApiDoc 序列化失败"),
        ),
        (
            "srm",
            serde_json::to_value(topems_srm::modules::openapi::SrmApiDoc::openapi())
                .expect("srm ApiDoc 序列化失败"),
        ),
        (
            "gis",
            serde_json::to_value(topems_gis::modules::openapi::GisApiDoc::openapi())
                .expect("gis ApiDoc 序列化失败"),
        ),
        (
            "portal",
            serde_json::to_value(topems_portal::openapi::ApiDoc::openapi())
                .expect("portal ApiDoc 序列化失败"),
        ),
        (
            "bi",
            serde_json::to_value(topems_analytics::openapi::ApiDoc::openapi())
                .expect("analytics ApiDoc 序列化失败"),
        ),
        (
            "ehs",
            serde_json::to_value(topems_ehs::modules::openapi::ApiDoc::openapi())
                .expect("ehs ApiDoc 序列化失败"),
        ),
        (
            "pdm",
            serde_json::to_value(topems_pdm::modules::openapi::ApiDoc::openapi())
                .expect("pdm ApiDoc 序列化失败"),
        ),
        (
            "monitor",
            serde_json::to_value(topems_monitor::openapi::MonitorApiDoc::openapi())
                .expect("monitor ApiDoc 序列化失败"),
        ),
        (
            "search",
            serde_json::to_value(topems_search::openapi::SearchApiDoc::openapi())
                .expect("search ApiDoc 序列化失败"),
        ),
        (
            "communication",
            serde_json::to_value(topems_communication::openapi::CommunicationApiDoc::openapi())
                .expect("communication ApiDoc 序列化失败"),
        ),
        (
            "integration",
            serde_json::to_value(topems_integration::openapi::ApiDoc::openapi())
                .expect("integration ApiDoc 序列化失败"),
        ),
        (
            "master-data",
            serde_json::to_value(topems_master_data::openapi::MasterDataApiDoc::openapi())
                .expect("master-data ApiDoc 序列化失败"),
        ),
        (
            "ai",
            serde_json::to_value(topems_ai::modules::openapi::ApiDoc::openapi())
                .expect("ai ApiDoc 序列化失败"),
        ),
        (
            "plugins",
            serde_json::to_value(topems_plugin_registry::openapi::PluginRegistryApiDoc::openapi())
                .expect("plugin-registry ApiDoc 序列化失败"),
        ),
        (
            "mobile",
            serde_json::to_value(topems_mobile::services::openapi::MobileApiDoc::openapi())
                .expect("mobile ApiDoc 序列化失败"),
        ),
        (
            "core",
            serde_json::to_value(topems_unified_core::ApiDoc::openapi())
                .expect("unified-core ApiDoc 序列化失败"),
        ),
    ]
}

// server 根层自有路由（无 crate 注解来源，但属真实端点，修剪时必须保留）
const SERVER_OWNED: &[&str] = &["/api/openapi.json", "/api/docs"];

// 历史遗留清单：spec 里存在、但注解集不覆盖的路径（线上真实存在）。
// 修剪时与注解集、SERVER_OWNED 一起视为保留项；逐 crate 补注册后从清单删除即可清零。
const LEGACY_FILE: &str = "docs/api/spec-legacy-paths.json";

fn load_legacy() -> std::collections::HashSet<String> {
    std::fs::read_to_string(LEGACY_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| {
            v.get("paths").and_then(|p| p.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn main() {
    // 默认开启修剪：保留「注解集 ∪ SERVER_OWNED ∪ legacy 清单」，其余未注解路径一律裁掉，
    // 根治「只增不减」导致的历史幽灵路径复发。传 --no-prune 可回退到旧的只增不减行为
    // （legacy 清单一律保留，不会误删真实但未注解的端点）。
    let args: Vec<String> = std::env::args().skip(1).collect();
    let prune = !args.iter().any(|a| a == "--no-prune");
    // --refresh-meta：base 已有 method 的 operationId 用注解覆盖；summary 仅在
    // base 为空或仍是「文档用：」影子模板时替换，保留人工精选描述。
    // --no-dedupe-operation-ids：关闭 operationId 去重（默认开启，OpenAPI 要求全局唯一）
    let dedupe = !args.iter().any(|a| a == "--no-dedupe-operation-ids");
    REFRESH_META.store(
        args.iter().any(|a| a == "--refresh-meta"),
        std::sync::atomic::Ordering::Relaxed,
    );
    let legacy = load_legacy();
    let out_path = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_else(|| "docs/api/openapi.json".to_string());

    let base_path = "docs/api/openapi.json";
    let base: Value = serde_json::from_str(
        &std::fs::read_to_string(base_path).expect("读取 base openapi.json 失败"),
    )
    .expect("base openapi.json 非法 JSON");

    let base_keys: std::collections::HashSet<String> = base
        .get("paths")
        .and_then(|v| v.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();

    let docs = collect_docs();
    // 1) 注解全集（normalize 后）
    let mut anno_paths: Map<String, Value> = Map::new();
    let mut anno_components: Map<String, Value> = Map::new();
    for (domain, doc) in &docs {
        merge_doc(&mut anno_paths, &mut anno_components, doc, domain);
    }

    let mut merged = base;
    // 2) 重建 paths：仅保留 ∈ 注解集 或 SERVER_OWNED 白名单的既有 /api/ 前缀 key
    //    （历史幽灵路径不再随旧文档残留，重跑生成器不复发）
    let mut merged_paths: Map<String, Value> = merged
        .get("paths")
        .and_then(|v| v.as_object())
        .map(|m| {
            m.iter()
                .filter(|(k, _)| {
                    if prune {
                        k.starts_with("/api/")
                            && (anno_paths.contains_key(k.as_str())
                                || SERVER_OWNED.contains(&k.as_str())
                                || legacy.contains(k.as_str()))
                    } else {
                        // 只增不减：base 全保留，注解集仅通过 merge_doc 补新路径/新 method
                        k.starts_with("/api/") || SERVER_OWNED.contains(&k.as_str())
                    }
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut merged_components = merged
        .get("components")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    // 各域 ApiDoc 聚合（base 优先 + 注解补 method/新路径）
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_pm::modules::openapi::ApiDoc::openapi())
            .expect("pm ApiDoc 序列化失败"),
        "pm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_lims::openapi::LimsApiDoc::openapi())
            .expect("lims ApiDoc 序列化失败"),
        "lims",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_crm::modules::openapi::CrmApiDoc::openapi())
            .expect("crm ApiDoc 序列化失败"),
        "crm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_erp::modules::openapi::ErpApiDoc::openapi())
            .expect("erp ApiDoc 序列化失败"),
        "erp",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_finance::openapi::ApiDoc::openapi())
            .expect("finance ApiDoc 序列化失败"),
        "finance",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_qms::openapi::QmsApiDoc::openapi())
            .expect("qms ApiDoc 序列化失败"),
        "qms",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_scm::modules::openapi::ScmApiDoc::openapi())
            .expect("scm ApiDoc 序列化失败"),
        "scm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_wms::modules::openapi::WmsApiDoc::openapi())
            .expect("wms ApiDoc 序列化失败"),
        "wms",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_hrm::modules::openapi::ApiDoc::openapi())
            .expect("hrm ApiDoc 序列化失败"),
        "hrm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_mes::modules::openapi::MesApiDoc::openapi())
            .expect("mes ApiDoc 序列化失败"),
        "mes",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_tms::modules::openapi::TmsApiDoc::openapi())
            .expect("tms ApiDoc 序列化失败"),
        "tms",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_ticket::openapi::TicketApiDoc::openapi())
            .expect("ticket ApiDoc 序列化失败"),
        "ticket",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_rd::modules::openapi::ApiDoc::openapi())
            .expect("rd ApiDoc 序列化失败"),
        "rd",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_srm::modules::openapi::SrmApiDoc::openapi())
            .expect("srm ApiDoc 序列化失败"),
        "srm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_gis::modules::openapi::GisApiDoc::openapi())
            .expect("gis ApiDoc 序列化失败"),
        "gis",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_portal::openapi::ApiDoc::openapi())
            .expect("portal ApiDoc 序列化失败"),
        "portal",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_analytics::openapi::ApiDoc::openapi())
            .expect("analytics ApiDoc 序列化失败"),
        "bi",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_ehs::modules::openapi::ApiDoc::openapi())
            .expect("ehs ApiDoc 序列化失败"),
        "ehs",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_pdm::modules::openapi::ApiDoc::openapi())
            .expect("pdm ApiDoc 序列化失败"),
        "pdm",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_monitor::openapi::MonitorApiDoc::openapi())
            .expect("monitor ApiDoc 序列化失败"),
        "monitor",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_search::openapi::SearchApiDoc::openapi())
            .expect("search ApiDoc 序列化失败"),
        "search",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_communication::openapi::CommunicationApiDoc::openapi())
            .expect("communication ApiDoc 序列化失败"),
        "communication",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_integration::openapi::ApiDoc::openapi())
            .expect("integration ApiDoc 序列化失败"),
        "integration",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_master_data::openapi::MasterDataApiDoc::openapi())
            .expect("master-data ApiDoc 序列化失败"),
        "master-data",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_ai::modules::openapi::ApiDoc::openapi())
            .expect("ai ApiDoc 序列化失败"),
        "ai",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_plugin_registry::openapi::PluginRegistryApiDoc::openapi())
            .expect("plugin-registry ApiDoc 序列化失败"),
        "plugins",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_mobile::services::openapi::MobileApiDoc::openapi())
            .expect("mobile ApiDoc 序列化失败"),
        "mobile",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(topems_unified_core::ApiDoc::openapi())
            .expect("unified-core ApiDoc 序列化失败"),
        "core",
    );
    merge_doc(
        &mut merged_paths,
        &mut merged_components,
        &serde_json::to_value(DashboardDoc::openapi()).expect("dashboard ApiDoc 序列化失败"),
        "dashboard",
    );

    // 未交付端点：源码已有注解但线上尚未部署，默认不写入 spec。
    // 清单 docs/api/spec-undelivered.json（与 --out 同目录），{"paths": ["/api/..."]}。
    // 部署完成后从清单删除并重跑生成器即可回归。
    // 清单固定从仓库根的 docs/api 读取（生成到 /tmp 时行为也一致），退回 --out 同目录
    let mut cands = vec![std::path::PathBuf::from("docs/api/spec-undelivered.json")];
    if let Some(dir) = std::path::Path::new(&out_path).parent() {
        cands.push(dir.join("spec-undelivered.json"));
    }
    for f in cands {
        if let Ok(txt) = std::fs::read_to_string(&f) {
            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                if let Some(arr) = v.get("paths").and_then(|p| p.as_array()) {
                    for p in arr.iter().filter_map(|x| x.as_str()) {
                        if merged_paths.remove(p).is_some() {
                            println!("  - {p}（未交付，按 spec-undelivered.json 剔除）");
                        }
                    }
                }
            }
        }
    }

    if dedupe {
        let (groups, renamed) = dedupe_operation_ids(&mut merged_paths);
        if renamed > 0 {
            println!("operationId 去重：{groups} 组同名、{renamed} 个端点已改为路径派生 id");
        }
    }
    merged["paths"] = Value::Object(merged_paths);
    merged["components"] = Value::Object(merged_components);

    let out = serde_json::to_string(&merged).expect("输出序列化失败");
    std::fs::write(&out_path, out).expect("写入 openapi.json 失败");

    let count = merged["paths"].as_object().map(|p| p.len()).unwrap_or(0);
    let full = merged["paths"]
        .as_object()
        .map(|p| p.keys().filter(|k| k.starts_with("/api/")).count())
        .unwrap_or(0);

    let mut added: Vec<&String> = merged["paths"]
        .as_object()
        .map(|p| p.keys().filter(|k| !base_keys.contains(*k)).collect())
        .unwrap_or_default();
    added.sort();
    println!(
        "openapi.json 合并完成（{}）：共 {} 端点（完整前缀 {} 个），相对 base 新增 {} 条",
        if prune {
            "prune 模式"
        } else {
            "只增不减"
        },
        count,
        full,
        added.len()
    );
    for k in &added {
        println!("  + {k}");
    }
    println!("已写入 {out_path}");
}
