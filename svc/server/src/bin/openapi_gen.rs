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

/// `--refresh-contract`：把「代码事实」字段（requestBody / responses）改为以注解为准。
/// 默认关闭以保持历史产出稳定；开启后 base 只保留注解没声明的键。
static REFRESH_CONTRACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 契约字段变动明细（仅 `--refresh-contract` 下写入，退出前统一打印）。
static CONTRACT_LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// 明细去重集合：同一 path+method 会被多个域 ApiDoc 重复登记（`/plugins/health`
/// 等被多个服务同时收录），不去重会把同一处变动记十几遍、把计数放大成噪音。
static CONTRACT_SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

fn contract_log(msg: String) {
    let seen_cell =
        CONTRACT_SEEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    if let Ok(mut seen) = seen_cell.lock() {
        if !seen.insert(msg.clone()) {
            return;
        }
    }
    if let Ok(mut g) = CONTRACT_LOG.lock() {
        g.push(msg);
    }
}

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
        for ops in paths.values() {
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

/// 对比 base 与注解的 responses 状态码集合。
///
/// 返回 `(注解独有码, base 独有码)`。纯函数，便于对账测试。
fn diff_response_codes(
    base: Option<&Map<String, Value>>,
    doc: &Map<String, Value>,
) -> (Vec<String>, Vec<String>) {
    let mut doc_only: Vec<String> = Vec::new();
    let mut base_only: Vec<String> = Vec::new();
    for code in doc.keys() {
        if base.is_none_or(|b| !b.contains_key(code)) {
            doc_only.push(code.clone());
        }
    }
    if let Some(b) = base {
        for code in b.keys() {
            if !doc.contains_key(code) {
                base_only.push(code.clone());
            }
        }
    }
    doc_only.sort();
    base_only.sort();
    (doc_only, base_only)
}

/// 未进 spec 的契约缺口计数（默认模式下只统计不改写，退出前提示）。
static MISSING_CONTRACT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MISSING_SAMPLES: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> =
    std::sync::OnceLock::new();
/// 缺口去重集合：同一 path+method 会被多域 ApiDoc 重复登记，不去重会把 300 报成几千。
static MISSING_SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

fn note_missing_contract(msg: String) {
    let seen = MISSING_SEEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    if let Ok(mut seen) = seen.lock() {
        if !seen.insert(msg.clone()) {
            return;
        }
    }
    MISSING_CONTRACT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let cell = MISSING_SAMPLES.get_or_init(|| std::sync::Mutex::new(Vec::new()));
    if let Ok(mut g) = cell.lock() {
        if g.len() < 10 {
            g.push(msg);
        }
    }
}

/// 合并单个操作的「代码事实」字段：`requestBody` 与 `responses`。
///
/// 两类信息规则不同：
/// - **结构/事实**（requestBody、responses 的状态码与 schema）来自真实 handler，
///   注解是唯一可靠来源；手工 base 里的同名字段只是历史快照。
/// - **文案**（summary / description / operationId / tags）是人工精修资产，
///   仍由 base 优先（见 `REFRESH_META` 分支，只替换影子模板）。
///
/// `refresh = false`（默认）保持历史产出不变：requestBody 只在 base 缺时补，
/// responses 一个字节都不动 —— 这既是历史行为，也是「给已有端点新增状态码、
/// 重跑生成器仍不生效」的成因。此时**只统计**注解有、base 没有的状态码，
/// 退出前以一行提示报出缺口规模，让缺口不再静默。
///
/// `refresh = true`（`--refresh-contract`）时：
/// - requestBody：注解有就覆盖（代码删了请求体也能落地）；
/// - responses：**按状态码逐码合并** —— 注解声明的码以注解为准，注解没声明的码
///   保留 base。401/403/500 这类通用错误码多由中间件产生、注解通常不写，
///   整段替换会把它们抹掉；逐码合并既能让新增的 400/409 进来，也不误删通用码。
fn merge_operation_contract(
    existing: &mut Map<String, Value>,
    op: &Value,
    path: &str,
    method: &str,
    refresh: bool,
) {
    // ---- requestBody ----
    if let Some(rb) = op.get("requestBody") {
        match existing.get("requestBody") {
            None => {
                existing.insert("requestBody".to_string(), rb.clone());
            }
            Some(cur) if refresh => {
                if cur != rb {
                    existing.insert("requestBody".to_string(), rb.clone());
                    contract_log(format!("~ {method} {path} requestBody 以注解为准"));
                }
            }
            Some(_) => {}
        }
    }

    // ---- responses ----
    let Some(doc_resp) = op.get("responses").and_then(|v| v.as_object()) else {
        return;
    };
    let base_resp_snapshot = existing
        .get("responses")
        .and_then(|v| v.as_object())
        .cloned();

    if !refresh {
        let (doc_only, _) = diff_response_codes(base_resp_snapshot.as_ref(), doc_resp);
        for code in doc_only {
            note_missing_contract(format!("{method} {path} responses[{code}]"));
        }
        return;
    }

    let entry = existing
        .entry("responses".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    let Some(base_resp) = entry.as_object_mut() else {
        return;
    };
    let (doc_only, base_only) = diff_response_codes(Some(base_resp), doc_resp);
    for code in &doc_only {
        contract_log(format!("+ {method} {path} responses[{code}] 注解新增"));
    }
    // 注解未声明、仅 base 有的码：保留并登记，便于人工判断是否为幽灵码。
    for code in &base_only {
        contract_log(format!(
            "· {method} {path} responses[{code}] 仅 base 有（保留，请人工确认是否幽灵码）"
        ));
    }
    for (code, spec) in doc_resp {
        match base_resp.get(code) {
            Some(cur) if cur == spec => {}
            Some(_) => {
                contract_log(format!("~ {method} {path} responses[{code}] 以注解为准"));
                base_resp.insert(code.clone(), spec.clone());
            }
            None => {
                base_resp.insert(code.clone(), spec.clone());
            }
        }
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
            let path_for_log = final_path.clone();
            base.entry(final_path)
                .and_modify(|v| {
                    if let (Some(b), Some(d)) = (v.as_object_mut(), ops.as_object()) {
                        for (m, op) in d {
                            match b.get_mut(m) {
                                Some(Value::Object(existing)) => {
                                    merge_operation_contract(
                                        existing,
                                        op,
                                        &path_for_log,
                                        m,
                                        REFRESH_CONTRACT.load(std::sync::atomic::Ordering::Relaxed),
                                    );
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
            // 必须走 wms_openapi()：WmsApiDoc::openapi() 不展开 impl utoipa::Modify，
            // BearerAuth 安全方案会丢，合并后的 spec 里 wms 的 security 全是悬空引用。
            serde_json::to_value(topems_wms::modules::openapi::wms_openapi())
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
    // --refresh-contract：requestBody / responses 以注解为准（默认关闭，历史产出不变）
    let refresh_contract = args.iter().any(|a| a == "--refresh-contract");
    REFRESH_CONTRACT.store(refresh_contract, std::sync::atomic::Ordering::Relaxed);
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
        &serde_json::to_value(topems_wms::modules::openapi::wms_openapi())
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
    if !refresh_contract {
        let missing = MISSING_CONTRACT.load(std::sync::atomic::Ordering::Relaxed);
        if missing > 0 {
            println!(
                "提示：{missing} 处 responses 状态码仅存在于注解、未进 spec（要落地跑 --refresh-contract）"
            );
            if let Some(samples) = MISSING_SAMPLES.get() {
                if let Ok(g) = samples.lock() {
                    for m in g.iter() {
                        println!("  ? {m}");
                    }
                }
            }
        }
    }
    if refresh_contract {
        let entries = CONTRACT_LOG.lock().map(|g| g.clone()).unwrap_or_default();
        let (added, replaced) = entries.iter().fold((0usize, 0usize), |(a, r), l| {
            if l.starts_with("+ ") {
                (a + 1, r)
            } else if l.starts_with("~ ") {
                (a, r + 1)
            } else {
                (a, r)
            }
        });
        let base_only = entries.iter().filter(|l| l.starts_with("· ")).count();
        println!(
            "契约字段刷新（--refresh-contract）：注解新增 {} 处、覆盖 {} 处、仅 base 保留 {} 处",
            added, replaced, base_only
        );
        for l in entries.iter().take(200) {
            println!("  {l}");
        }
        if entries.len() > 200 {
            println!("  ...（另有 {} 处未展开）", entries.len() - 200);
        }
    }
    println!("已写入 {out_path}");
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod contract_tests {
    use super::*;
    use serde_json::json;

    fn obj(v: serde_json::Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn default_mode_leaves_existing_responses_untouched() {
        let mut existing = obj(json!({"responses": {"200": {"description": "base 旧"}}}));
        let op =
            json!({"responses": {"200": {"description": "注解新"}, "400": {"description": "bad"}}});
        merge_operation_contract(&mut existing, &op, "/api/x", "post", false);
        assert_eq!(
            existing["responses"],
            json!({"200": {"description": "base 旧"}})
        );
    }

    #[test]
    fn default_mode_still_backfills_missing_request_body() {
        let mut existing = obj(json!({"responses": {}}));
        let op = json!({"requestBody": {"required": true}});
        merge_operation_contract(&mut existing, &op, "/api/x", "post", false);
        assert_eq!(existing["requestBody"], json!({"required": true}));
    }

    #[test]
    fn refresh_adds_codes_declared_only_in_annotations() {
        let mut existing = obj(json!({"responses": {"200": {"description": "ok"}}}));
        let op = json!({"responses": {"200": {"description": "ok"}, "400": {"description": "invalid status"}}});
        merge_operation_contract(&mut existing, &op, "/api/x", "post", true);
        let codes: Vec<&String> = existing["responses"].as_object().unwrap().keys().collect();
        assert!(
            codes.contains(&&"400".to_string()),
            "缺少注解新增的 400：{codes:?}"
        );
    }

    #[test]
    fn refresh_overrides_same_code_but_keeps_base_only_codes() {
        let mut existing = obj(json!({
            "responses": {
                "200": {"description": "旧描述"},
                "401": {"description": "未认证（中间件产生，注解不写）"},
                "500": {"description": "兜底"}
            }
        }));
        let op = json!({"responses": {"200": {"description": "新描述"}, "409": {"description": "冲突"}}});
        merge_operation_contract(&mut existing, &op, "/api/x", "put", true);
        let resp = existing["responses"].as_object().unwrap();
        assert_eq!(
            resp["200"]["description"],
            json!("新描述"),
            "同码应以注解为准"
        );
        assert!(resp.contains_key("409"), "注解新增码应并入");
        assert!(resp.contains_key("401"), "仅 base 有的通用码不得被抹掉");
        assert!(resp.contains_key("500"), "仅 base 有的兜底码不得被抹掉");
    }

    #[test]
    fn refresh_overrides_request_body_so_code_deletion_lands() {
        let mut existing = obj(json!({"requestBody": {"required": true, "old": true}}));
        let op = json!({"requestBody": {"required": false}});
        merge_operation_contract(&mut existing, &op, "/api/x", "post", true);
        assert_eq!(existing["requestBody"], json!({"required": false}));
    }

    #[test]
    fn diff_response_codes_separates_doc_only_and_base_only() {
        let doc = obj(json!({"200": {}, "400": {}}));
        let base = obj(json!({"200": {}, "401": {}}));
        let (doc_only, base_only) = diff_response_codes(Some(&base), &doc);
        assert_eq!(doc_only, vec!["400".to_string()]);
        assert_eq!(base_only, vec!["401".to_string()]);
    }

    #[test]
    fn diff_response_codes_without_base_reports_all_as_doc_only() {
        let doc = obj(json!({"200": {}, "500": {}}));
        let (doc_only, base_only) = diff_response_codes(None, &doc);
        assert_eq!(doc_only, vec!["200".to_string(), "500".to_string()]);
        assert!(base_only.is_empty());
    }

    #[test]
    fn contract_log_dedupes_repeated_entries() {
        // 同一 operation 被多域 ApiDoc 重复登记时只应记一条
        let msg = "~ get /api/__dedupe_probe responses[200] 以注解为准".to_string();
        contract_log(msg.clone());
        contract_log(msg.clone());
        contract_log(msg.clone());
        let entries = CONTRACT_LOG.lock().unwrap();
        let hits = entries.iter().filter(|e| **e == msg).count();
        assert_eq!(hits, 1, "同一变动应只登记一条，实际 {hits}");
    }

    #[test]
    fn refresh_without_annotation_responses_keeps_base_intact() {
        let mut existing = obj(json!({"responses": {"200": {"description": "ok"}}}));
        let op = json!({"summary": "没有 responses 注解"});
        merge_operation_contract(&mut existing, &op, "/api/x", "get", true);
        assert_eq!(existing["responses"], json!({"200": {"description": "ok"}}));
    }
}
