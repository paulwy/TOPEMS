//! route-graph — 用 AST 追踪 TOPEMS 的 axum Router 变量流向，输出实际挂载路径。
//!
//! 与 `scripts/dev/extract-live-routes.py`（正则 + 作用域）相比，本工具：
//!   - 解析 `let x = Router::new()...` 的定义与 `.nest("/seg", x)` / `.merge(x)` 的引用关系
//!   - 解析跨文件、跨函数（`mod::create_routes()`）的挂载，逐层叠加前缀
//!   - 从每个 crate 的「入度为 0」的 router 函数出发做 DFS，未被任何链引用的函数单独列出
//!
//! 用法：
//!   cargo run --release --manifest-path tools/route-graph/Cargo.toml -- --repo . --out /tmp/routes.csv
//!   （加 --unmounted /tmp/unmounted.txt 输出未挂载的 router）

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::Span;
use syn::{Expr, Item, Lit, Stmt};
use walkdir::WalkDir;

// ─── crate → 对外 API 前缀（与 extract-live-routes.py 同口径，经实测校验） ───
fn crate_prefix(c: &str) -> &'static str {
    match c {
        "ai" => "/api/ai",
        "analytics" => "/api/bi",
        "communication" => "/api/communication",
        "crm" => "/api/crm",
        "ehs" => "/api/ehs",
        "erp" => "/api/erp",
        "finance" => "/api/finance",
        "gis" => "/api/gis",
        "hrm" => "/api/hrm",
        "integration" => "/api/integration",
        // lims 混写：部分 route 自带 `/lims/...`，部分只写模块段，见 walk_chain 特判
        "lims" => "/api/lims",
        "master-data" => "/api/master-data",
        "mes" => "/api/mes",
        "mobile" => "/api/mobile",
        "monitor" => "/api/monitor",
        "pdm" => "/api/pdm",
        "plugin-registry" => "/api",
        "pm" => "/api/pm",
        "portal" => "/api/portal",
        "qms" => "/api/qms",
        "rd" => "/api/rd",
        "scm" => "/api/scm",
        "search" => "/api/search",
        "server" => "/api",
        "srm" => "/api/srm",
        "ticket" => "/api/ticket",
        "tms" => "/api/tms",
        "unified-core" => "/api/core",
        "wms" => "/api/wms",
        _ => "",
    }
}

const VERBS: &[&str] = &["get", "post", "put", "delete", "patch", "head", "options"];

/// 当前函数里 `ServiceConfig { api_prefix: "..." }` 的字面量值。
static API_PREFIX: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn file_api_prefix(f: &syn::File) -> Option<String> {
    fn from_items(items: &[Item]) -> Option<String> {
        for it in items {
            match it {
                Item::Fn(fun) => {
                    if let Some(v) = find_struct_field(&fun.block, "api_prefix") {
                        return Some(v);
                    }
                }
                Item::Mod(m) => {
                    if let Some((_, inner)) = &m.content {
                        if let Some(v) = from_items(inner) {
                            return Some(v);
                        }
                    }
                }
                Item::Impl(i) => {
                    for it2 in &i.items {
                        if let syn::ImplItem::Fn(fun) = it2 {
                            if let Some(v) = find_struct_field(&fun.block, "api_prefix") {
                                return Some(v);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }
    from_items(&f.items)
}

fn find_struct_field(block: &syn::Block, field: &str) -> Option<String> {
    let mut found = None;
    for stmt in &block.stmts {
        match stmt {
            Stmt::Local(l) => {
                if let Some(i) = &l.init {
                    scan_struct_field(&i.expr, field, &mut found);
                }
            }
            Stmt::Expr(e, _) => scan_struct_field(e, field, &mut found),
            _ => {}
        }
    }
    found
}

fn scan_struct_field(e: &Expr, field: &str, out: &mut Option<String>) {
    if out.is_some() {
        return;
    }
    match e {
        Expr::Struct(s) => {
            for f in &s.fields {
                if let syn::Member::Named(n) = &f.member {
                    if n == field {
                        if let Some(v) = lit_str(&f.expr) {
                            *out = Some(v);
                            return;
                        }
                    }
                }
            }
            for f in &s.fields {
                scan_struct_field(&f.expr, field, out);
            }
        }
        Expr::Call(c) => {
            for a in &c.args {
                scan_struct_field(a, field, out);
            }
        }
        Expr::MethodCall(m) => {
            scan_struct_field(&m.receiver, field, out);
            for a in &m.args {
                scan_struct_field(a, field, out);
            }
        }
        Expr::Block(b) => {
            for s in &b.block.stmts {
                match s {
                    Stmt::Local(l) => {
                        if let Some(i) = &l.init {
                            scan_struct_field(&i.expr, field, out);
                        }
                    }
                    Stmt::Expr(e2, _) => scan_struct_field(e2, field, out),
                    _ => {}
                }
            }
        }
        Expr::Let(l) => scan_struct_field(&l.expr, field, out),
        Expr::If(i) => {
            for s in &i.then_branch.stmts {
                if let Stmt::Expr(e2, _) = s {
                    scan_struct_field(e2, field, out);
                }
            }
            if let Some((_, els)) = &i.else_branch {
                scan_struct_field(els, field, out);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Debug, Default)]
struct Chain {
    routes: Vec<Route>,
    children: Vec<Child>,
}

#[derive(Clone, Debug)]
struct Route {
    verbs: Vec<String>,
    path: String,
    line: usize,
    handler: String,
    /// 该路由被哪些权限层包裹（`require_permission` / `require_any_permission` /
    /// `require_module_*` / `guarded(.., "code", ..)` / `admin_only()`）。
    perm: Vec<String>,
}

#[derive(Clone, Debug)]
struct Child {
    kind: ChildKind,
    seg: Option<String>,
    target: RefT,
    /// 该子链被外层权限层包裹时记录的码（`merge(x).layer(p)` 时 x 也受 p 约束）。
    perm: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ChildKind {
    Nest,
    Merge,
    /// 根链节点：当前解析路径不构造（根链直接当 Chain 处理），保留分支以表达「无父链」语义。
    #[allow(dead_code)]
    Root,
}

#[derive(Clone, Debug)]
enum RefT {
    /// 局部绑定（`let x = create_routes(); Router::new().nest("/x", x)`）。
    /// 匹配分支已就位，但当前遍历不构造：局部变量在 `Stmt::Local` 分支里直接展开。
    #[allow(dead_code)]
    Local(String),
    FnPath(String),
    Inline(Box<Chain>),
    Unknown(String),
}

// ─── AST 解析 ────────────────────────────────────────────────────────────

fn lit_str(e: &Expr) -> Option<String> {
    if let Expr::Lit(l) = e {
        if let Lit::Str(s) = &l.lit {
            return Some(s.value());
        }
    }
    None
}

/// 权限码形态校验：`module:action` 或 `module:sub:action`，各段由小写字母/数字/下划线/
/// 连字符组成，至少两段。拒绝 `http://x` 这类 URL 或其他含冒号字面量被误记成码
/// （评审建议 7：旧实现只判「字符串含冒号」）。
fn looks_perm_code(v: &str) -> bool {
    if v == "admin-only" {
        return true;
    }
    let segs: Vec<&str> = v.split(':').collect();
    if segs.len() < 2 {
        return false;
    }
    segs.iter().all(|seg| {
        !seg.is_empty()
            && seg
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    })
}

// ─── 常量路由表展开（审计用，默认关闭） ──────────────────────────────────
// 大量 stub 路由写成 `for p in NOTIF_STUB_GET { r = r.route(p, get(..)) }`，
// 路径来自 `const NOTIF_STUB_GET: &[&str] = &[...]`。默认行为不展开（保持历史输出稳定，
// 避免一次性引入上百条新路径打乱基线）；设 RG_EXPAND_CONSTS=1 才展开，用于人工审计盲区规模。
static CONST_ARRAYS: std::sync::Mutex<Option<HashMap<String, Vec<String>>>> =
    std::sync::Mutex::new(None);
/// 当前正在展开的 `for` 循环变量 → 常量值列表（栈式，支持嵌套）。
static LOOP_VARS: std::sync::Mutex<Vec<(String, Vec<String>)>> = std::sync::Mutex::new(Vec::new());

/// 这些 crate 内部写的 `/api/...` 不是全路径，而是挂在自身前缀下的子路径。
///
/// 依据：用 docs/api/openapi.json 做命中率校准（2026-12-03）——通用口径下 finance
/// 命中 509/529（96.2%），改为拼接后 528/529（99.8%）；其余所有 crate 拼接后命中率
/// 反而下降（ai 92.7%→90.9%、portal 92.1%→50.5%），因此只对下列 crate 生效。
/// 例：`settlement_center/routes.rs` 写 `.route("/api/core/settlement-center/...")`，
/// nest 到 `/api/finance` 后线上真实是 `/api/finance/api/core/settlement-center/...`。
const ABS_JOIN_CRATES: &[&str] = &["finance"];

/// 常量数组展开默认开启（2026-12-03 起）；`RG_EXPAND_CONSTS=0` 可临时关闭做对比。
/// 需要把「写成 /api/… 的绝对路径」再拼一次当前前缀的情形。
///
/// 通用规则（整体命中率打分）只有 finance；unified-core 的 migration 路由是第二个：
/// `routes/migration.rs` 用 `/api/migrations/services`，但挂载方式是
/// `.merge(migration_routes(state))` 到 `/api/core`，线上真实是
/// `/api/core/api/migrations/services`（routes/mod.rs V514-2 注释亦如此说明）。
/// 不能把整个 unified-core 加进来——它绝大多数路由本身就写完整 `/api/core/...`。
fn needs_prefix_join(crate_name: &str, path: &str) -> bool {
    ABS_JOIN_CRATES.contains(&crate_name)
        || (crate_name == "unified-core" && path.starts_with("/api/migrations/"))
}

fn expand_consts_enabled() -> bool {
    std::env::var("RG_EXPAND_CONSTS")
        .map(|v| v != "0")
        .unwrap_or(true)
}

fn file_const_arrays(f: &syn::File) -> HashMap<String, Vec<String>> {
    fn walk(items: &[Item], out: &mut HashMap<String, Vec<String>>) {
        for it in items {
            match it {
                Item::Const(c) => {
                    let arr = match &*c.expr {
                        Expr::Reference(r) => match &*r.expr {
                            Expr::Array(a) => Some(a),
                            _ => None,
                        },
                        Expr::Array(a) => Some(a),
                        _ => None,
                    };
                    if let Some(a) = arr {
                        let vals: Vec<String> = a.elems.iter().filter_map(lit_str).collect();
                        if !vals.is_empty() {
                            out.insert(c.ident.to_string(), vals);
                        }
                    }
                }
                Item::Mod(m) => {
                    if let Some((_, inner)) = &m.content {
                        walk(inner, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = HashMap::new();
    walk(&f.items, &mut out);
    out
}

/// `.route(p, ...)` 的路径参数：字面量直取；变量名在开启展开时从常量表回溯。
fn route_paths(e: &Expr) -> Vec<String> {
    if let Some(p) = lit_str(e) {
        return vec![p];
    }
    if expand_consts_enabled() {
        if let Expr::Path(pe) = e {
            if let Some(ident) = pe.path.segments.last().map(|s| s.ident.to_string()) {
                let guard = CONST_ARRAYS.lock().unwrap();
                if let Some(vals) = guard.as_ref().and_then(|m| m.get(&ident)) {
                    return vals.clone();
                }
                drop(guard);
                for (name, vals) in LOOP_VARS.lock().unwrap().iter().rev() {
                    if name == &ident {
                        return vals.clone();
                    }
                }
            }
        }
    }
    Vec::new()
}

/// 从 `get(h).post(h2)` 这类表达式里收集 HTTP 方法。
fn collect_verbs(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Call(c) => {
            if let Some(last) = path_last(&c.func) {
                if VERBS.contains(&last.as_str()) {
                    out.push(last);
                    return;
                }
                if last == "any" {
                    out.extend(["get", "post", "put", "delete", "patch"].map(String::from));
                    return;
                }
            }
            for a in &c.args {
                collect_verbs(a, out);
            }
        }
        Expr::MethodCall(m) => {
            let name = m.method.to_string();
            if VERBS.contains(&name.as_str()) {
                out.push(name);
            }
            collect_verbs(&m.receiver, out);
        }
        Expr::Paren(p) => collect_verbs(&p.expr, out),
        Expr::Reference(r) => collect_verbs(&r.expr, out),
        _ => {}
    }
}

/// 从 `get(handler)` / `post(stub_action)` / `get(|| async {})` 里取出 handler 名。
fn handler_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Call(c) => c.args.first().and_then(handler_name),
        Expr::MethodCall(mt) => handler_name(&mt.receiver),
        Expr::Path(_) => path_last(e),
        Expr::Reference(r) => handler_name(&r.expr),
        Expr::Paren(p) => handler_name(&p.expr),
        _ => None,
    }
}

fn path_last(e: &Expr) -> Option<String> {
    if let Expr::Path(p) = e {
        return p.path.segments.last().map(|s| s.ident.to_string());
    }
    None
}

/// 取表达式的末段标识符：`config.api_prefix` 在 AST 里是 Expr::Field，不是 Path。
fn expr_last_ident(e: &Expr) -> Option<String> {
    match e {
        Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        Expr::Field(f) => match &f.member {
            syn::Member::Named(n) => Some(n.to_string()),
            syn::Member::Unnamed(_) => None,
        },
        Expr::Reference(r) => expr_last_ident(&r.expr),
        Expr::Paren(p) => expr_last_ident(&p.expr),
        _ => None,
    }
}

fn path_string(e: &Expr) -> Option<String> {
    if let Expr::Path(p) = e {
        let mut parts = Vec::new();
        let mut qualified = false;
        for (i, seg) in p.path.segments.iter().enumerate() {
            let s = seg.ident.to_string();
            if i == 0 && matches!(s.as_str(), "crate" | "super" | "self") {
                qualified = true;
            }
            if matches!(s.as_str(), "crate" | "super" | "self") {
                continue;
            }
            parts.push(s);
        }
        if parts.is_empty() {
            return None;
        }
        if qualified {
            parts.push("-q".into());
        }
        return Some(parts.join("::"));
    }
    None
}

fn line_of(sp: Span) -> usize {
    sp.start().line
}

fn const_array_values(name: &str) -> Option<Vec<String>> {
    CONST_ARRAYS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(name))
        .cloned()
}

/// 从表达式中抽取权限码，追加到 `out`（保序去重由调用方处理）。
fn perm_marks(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Call(c) => {
            let fname = path_last(&c.func).unwrap_or_default();
            let lit0 = c.args.first().and_then(lit_str);
            match fname.as_str() {
                "require_permission" => {
                    if let Some(v) = lit0 {
                        out.push(v);
                    }
                }
                "require_any_permission" => {
                    // `require_any_permission([A, B])` / `require_any_permission(&[A, B])`
                    // / `require_any_permission(&PERMS_CONST)`
                    //
                    // 2027-01-01：先前只认 `Expr::Array` 与裸 ident，`&[..]` 是 `Expr::Reference`，
                    // 因此 `.layer(from_fn_with_state(state, require_any_permission(&[..])))`
                    // 整块的 perm 为空 → Gate AG 把「注解有码、真实有门」全判成
                    // annotated_no_gate（#2581 tenant_self 组 2 条即此形态）。这里先剥引用/括号再判。
                    let mut arg = c.args.first();
                    while let Some(Expr::Reference(r)) = arg {
                        arg = Some(&r.expr);
                    }
                    while let Some(Expr::Paren(p)) = arg {
                        arg = Some(&p.expr);
                    }
                    if let Some(Expr::Array(a)) = arg {
                        out.extend(a.elems.iter().filter_map(lit_str));
                    } else if let Some(name) = arg.and_then(expr_last_ident) {
                        if let Some(vals) = const_array_values(&name) {
                            out.extend(vals);
                        }
                    }
                }
                "require_module_access" | "require_module_write" => {
                    if let Some(v) = lit0 {
                        let kind = if fname == "require_module_access" {
                            "module"
                        } else {
                            "module-write"
                        };
                        out.push(format!("{kind}:{v}"));
                    }
                }
                // 方法分流门：`require_permission_rw(read, write)`（读走第一个码、写走第二个）。
                // 不识别它时整块路由的 perm 为空，Gate AG 会把「注解有码、真实有门」的路由
                // 全判成 annotated_no_gate（rate_limit_config.rs 5 条即此形态）。
                "require_permission_rw" => {
                    for a in &c.args {
                        if let Some(v) = lit_str(a) {
                            out.push(v);
                        }
                    }
                }
                "require_mobile_write" => out.push("module-write:mobile".into()),
                "admin_only" | "require_admin" => out.push("admin-only".into()),
                "guarded" => {
                    // `guarded(&state, "bi:report:read", router)`：码是冒号分段的权限码，
                    // 形态校验后再盖章，避免 URL 等含冒号字面量被误记成权限码。
                    for a in &c.args {
                        if let Some(v) = lit_str(a) {
                            if looks_perm_code(&v) {
                                out.push(v);
                            }
                        }
                    }
                }
                _ => {
                    // 中间件包装形态：
                    // `.layer(axum::middleware::from_fn_with_state(state, require_permission("x")))`
                    // —— 码藏在外层调用的参数里，递归找权限函数
                    for a in &c.args {
                        perm_marks(a, out);
                    }
                }
            }
        }
        Expr::Paren(p) => perm_marks(&p.expr, out),
        Expr::Reference(r) => perm_marks(&r.expr, out),
        _ => {}
    }
}

/// 把权限码整体套到一个链上（`guarded(..)` 这类包装函数直接包住 router）。
fn apply_marks(ch: &mut Chain, marks: &[String]) {
    for r in ch.routes.iter_mut() {
        for k in marks {
            if !r.perm.contains(k) {
                r.perm.push(k.clone());
            }
        }
    }
    for c in ch.children.iter_mut() {
        for k in marks {
            if !c.perm.contains(k) {
                c.perm.push(k.clone());
            }
        }
    }
    // 注意：axum 的 `Router::layer` 只作用于调用时已存在的 routes/children；
    // 之后再 `.route()` / `.nest()` 加进来的路由不在该层内。因此这里不向
    // 「后续追加的 route」传播 marks（旧实现的 pending_perm 是 fail-open）。
}
/// 把表达式解析成 Chain；env 用于内联同作用域的 let 变量。
fn parse_expr(e: &Expr, env: &HashMap<String, Chain>) -> Chain {
    match e {
        Expr::MethodCall(m) => {
            let mut base = parse_expr(&m.receiver, env);
            let name = m.method.to_string();
            match name.as_str() {
                "route" => {
                    let paths = m.args.first().map(route_paths).unwrap_or_default();
                    let mut verbs = Vec::new();
                    for a in m.args.iter().skip(1) {
                        collect_verbs(a, &mut verbs);
                    }
                    let handler = m
                        .args
                        .iter()
                        .skip(1)
                        .filter_map(handler_name)
                        .collect::<Vec<_>>()
                        .join(",");
                    if verbs.is_empty() {
                        verbs.push("any".into());
                    }
                    verbs.sort();
                    verbs.dedup();
                    // MethodRouter 粒度的权限层：`.route("/x", admin_only(post(h)))`
                    let mut marks = Vec::new();
                    for a in m.args.iter().skip(1) {
                        perm_marks(a, &mut marks);
                    }
                    // 仅本次 MethodRouter 参数内的层（如 admin_only(post(h))）；
                    // 链上更早的 `.layer(..)` 不覆盖本路由（axum 语义，见 apply_marks）。
                    let pending = marks;
                    for p in paths {
                        base.routes.push(Route {
                            verbs: verbs.clone(),
                            path: p,
                            line: line_of(m.method.span()),
                            handler: handler.clone(),
                            perm: pending.clone(),
                        });
                    }
                }
                "nest" | "nest_service" => {
                    let seg = m.args.first().and_then(lit_str).or_else(|| {
                        // `.nest(config.api_prefix, ...)`：段是变量，用同文件里的字面量兜底
                        m.args
                            .first()
                            .and_then(expr_last_ident)
                            .filter(|n| n == "api_prefix")
                            .and_then(|_| API_PREFIX.lock().unwrap().clone())
                    });
                    if let Some(inner) = m.args.get(1) {
                        if std::env::var("RG_DEBUG").is_ok() {
                            eprintln!("DBG nest line={} seg={:?}", line_of(m.method.span()), seg);
                        }
                        base.children.push(Child {
                            kind: ChildKind::Nest,
                            seg,
                            target: parse_ref(inner, env),
                            perm: Vec::new(),
                        });
                    }
                }
                "merge" => {
                    if let Some(inner) = m.args.first() {
                        base.children.push(Child {
                            kind: ChildKind::Merge,
                            seg: None,
                            target: parse_ref(inner, env),
                            perm: Vec::new(),
                        });
                    }
                }
                // 权限层（axum layer 语义）：码只盖章调用时已存在的 routes/children，
                // 不向其后再追加的 route 传播（旧实现 pending_perm 传播属 fail-open）。
                "layer" | "route_layer" => {
                    let mut marks = Vec::new();
                    for a in &m.args {
                        perm_marks(a, &mut marks);
                    }
                    if !marks.is_empty() {
                        apply_marks(&mut base, &marks);
                    }
                }
                // 这些方法不影响路径也不影响权限，直接透传 receiver
                "with_state" | "fallback" | "fallback_service" | "route_service" | "boxed"
                | "into_make_service" => {}
                _ => {
                    // 未知方法：仍透传 receiver，避免丢链
                    for a in &m.args {
                        if let Some(seg) = lit_str(a) {
                            let _ = seg;
                        }
                    }
                }
            }
            base
        }
        Expr::Call(c) => {
            // 包装函数：`guarded(&state, "code", Router::new()...)` / `layer(x, router)`。
            // 参数里的内联 router 链要提取出来；纯标识符/字面量参数跳过，
            // 避免把 `run(app)` 里的 app 再算一遍（它已作为独立根输出）。
            let mut ch = Chain::default();
            for a in &c.args {
                if let Expr::Lit(_) = a {
                    continue;
                }
                let sub = parse_expr(a, env);
                merge_chain(&mut ch, sub);
            }
            // `guarded(.., "code", ..)`：包装函数把权限码套在参数里的 router 上
            let mut marks = Vec::new();
            perm_marks(e, &mut marks);
            if !marks.is_empty() {
                apply_marks(&mut ch, &marks);
            }
            ch
        }
        Expr::Path(_) => {
            if let Some(p) = path_string(e) {
                if !p.contains("::") {
                    if let Some(c) = env.get(&p) {
                        return c.clone();
                    }
                }
            }
            // 未知标识符：普通参数/外部值，不是 router
            Chain::default()
        }
        Expr::Block(b) => parse_block(&b.block, env),
        Expr::Paren(p) => parse_expr(&p.expr, env),
        Expr::Reference(r) => parse_expr(&r.expr, env),
        Expr::Try(t) => parse_expr(&t.expr, env),
        Expr::If(i) => {
            let mut c = parse_block(&i.then_branch, env);
            if let Some((_, els)) = &i.else_branch {
                let mut e2 = parse_expr(els, env);
                c.routes.append(&mut e2.routes);
                c.children.append(&mut e2.children);
            }
            c
        }
        Expr::Match(m) => {
            let mut c = Chain::default();
            for arm in &m.arms {
                let mut a = parse_expr(&arm.body, env);
                c.routes.append(&mut a.routes);
                c.children.append(&mut a.children);
            }
            c
        }
        // `for p in CONST_ARRAY { r = r.route(p, ..) }`：循环变量绑定到常量表，逐值展开。
        Expr::ForLoop(f) => {
            let mut bound: Option<String> = None;
            if expand_consts_enabled() {
                if let (syn::Pat::Ident(pi), Expr::Path(pe)) = (&*f.pat, &*f.expr) {
                    let vname = pi.ident.to_string();
                    if let Some(cname) = pe.path.segments.last().map(|s| s.ident.to_string()) {
                        let vals = CONST_ARRAYS
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|m| m.get(&cname))
                            .cloned();
                        if let Some(vals) = vals {
                            LOOP_VARS.lock().unwrap().push((vname.clone(), vals));
                            bound = Some(vname);
                        }
                    }
                }
            }
            let c = parse_block(&f.body, env);
            if bound.is_some() {
                LOOP_VARS.lock().unwrap().pop();
            }
            c
        }
        Expr::While(w) => parse_block(&w.body, env),
        Expr::Loop(l) => parse_block(&l.body, env),
        _ => Chain::default(),
    }
}

fn parse_ref(e: &Expr, env: &HashMap<String, Chain>) -> RefT {
    match e {
        Expr::Path(_) => {
            if let Some(p) = path_string(e) {
                if !p.contains("::") {
                    // 同作用域 let 变量：直接内联其链，不能留成未解析引用
                    if let Some(c) = env.get(&p) {
                        return RefT::Inline(Box::new(c.clone()));
                    }
                }
                return RefT::FnPath(p);
            }
            RefT::Unknown("path".into())
        }
        Expr::Call(c) => RefT::FnPath(
            path_string(&c.func).unwrap_or_else(|| path_last(&c.func).unwrap_or_default()),
        ),
        Expr::MethodCall(_) | Expr::Block(_) | Expr::Paren(_) | Expr::Reference(_) => {
            RefT::Inline(Box::new(parse_expr(e, env)))
        }
        other => RefT::Unknown(quote_kind(other).to_string()),
    }
}

fn quote_kind(e: &Expr) -> &'static str {
    match e {
        Expr::Await(_) => "await",
        Expr::Field(_) => "field",
        Expr::Index(_) => "index",
        Expr::Lit(_) => "lit",
        Expr::Macro(_) => "macro",
        Expr::Struct(_) => "struct",
        Expr::Tuple(_) => "tuple",
        _ => "expr",
    }
}

/// 解析 block：收集 let 绑定、重赋值（`r = r.route(...)`）与所有表达式语句。
///
/// router 组装最常见两种写法：
///   `Router::new().route(..).route(..)`            —— 单条链，尾表达式
///   `let mut r = Router::new(); r = r.route(..); r` —— 重赋值，必须逐句累加
/// 只取 tail 会把第二种的后半截全部丢掉。
fn parse_block(block: &syn::Block, outer: &HashMap<String, Chain>) -> Chain {
    parse_block_full(block, outer).0
}

/// 返回（尾链/累积链，本 block 的 let 变量表）
fn parse_block_full(
    block: &syn::Block,
    outer: &HashMap<String, Chain>,
) -> (Chain, HashMap<String, Chain>) {
    let mut env = outer.clone();
    let mut acc = Chain::default();
    let mut last_is_tail = false;
    let n = block.stmts.len();

    for (idx, stmt) in block.stmts.iter().enumerate() {
        match stmt {
            Stmt::Local(l) => {
                if let Some(init) = &l.init {
                    let c = parse_expr(&init.expr, &env);
                    if let Some(name) = pattern_ident(&l.pat) {
                        env.insert(name, c);
                    }
                }
            }
            Stmt::Expr(e, semi) => {
                if semi.is_none() && idx + 1 == n {
                    // 尾表达式：作为本 block 的返回值
                    let c = parse_expr(e, &env);
                    merge_chain(&mut acc, c);
                    last_is_tail = true;
                } else if let Expr::Assign(a) = e {
                    // r = r.route(...)：把右侧累加进左侧变量
                    if let Some(name) = assign_target(&a.left) {
                        let rhs = parse_expr(&a.right, &env);
                        if let Some(existing) = env.get_mut(&name) {
                            let mut merged = existing.clone();
                            merge_chain(&mut merged, rhs);
                            *existing = merged;
                        }
                        // 同时把 rhs 的 routes 计入本 block（幂等，去重在后）
                        let again = parse_expr(&a.right, &env);
                        merge_chain(&mut acc, again);
                    }
                } else {
                    let c = parse_expr(e, &env);
                    merge_chain(&mut acc, c);
                }
            }
            Stmt::Macro(_) => {}
            Stmt::Item(_) => {}
        }
    }
    if !last_is_tail {
        // 没有尾表达式时，返回累积链
        return (acc, env);
    }
    (acc, env)
}

fn merge_chain(into: &mut Chain, from: Chain) {
    into.routes.extend(from.routes);
    into.children.extend(from.children);
}

fn assign_target(e: &Expr) -> Option<String> {
    match e {
        Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        Expr::Field(f) => match &*f.base {
            Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn pattern_ident(p: &syn::Pat) -> Option<String> {
    match p {
        syn::Pat::Ident(i) => Some(i.ident.to_string()),
        syn::Pat::Type(t) => pattern_ident(&t.pat),
        _ => None,
    }
}

// ─── 符号表 ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
struct FnUnit {
    crate_name: String,
    file: String,
    name: String,
    chain: Chain,
}

struct Index {
    units: Vec<FnUnit>,
    by_name: HashMap<String, Vec<usize>>,
}

impl Index {
    fn new(units: Vec<FnUnit>) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, u) in units.iter().enumerate() {
            by_name.entry(u.name.clone()).or_default().push(i);
        }
        Index { units, by_name }
    }

    /// 解析 `mod::create_routes` / `create_routes` 到具体单元。先同 crate，再全局。
    fn resolve(&self, path: &str, crate_name: &str, _from_file: &str) -> Vec<usize> {
        let segs: Vec<&str> = path.split("::").collect();
        let name = segs.last().copied().unwrap_or("");
        let all: Vec<usize> = self.by_name.get(name).cloned().unwrap_or_default();
        let mut cands: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&i| self.units[i].crate_name == crate_name)
            .collect();
        // 跨 crate 挂载（server 组装其它模块的 create_routes）时，同 crate 找不到就放宽
        if cands.is_empty() {
            cands = all;
        }
        if cands.is_empty() {
            return cands;
        }
        if cands.len() <= 1 {
            return cands;
        }
        // 多候选：用倒数第二个段（模块名）与文件目录做匹配
        if segs.len() >= 2 {
            let module = segs[segs.len() - 2];
            let by_mod: Vec<usize> = cands
                .iter()
                .copied()
                .filter(|&i| self.units[i].file.contains(&format!("/{module}/")))
                .collect();
            if !by_mod.is_empty() {
                return by_mod;
            }
        }
        // 再退一步：同 crate 全部保留（宁多勿漏）
        let same: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&i| self.units[i].crate_name == crate_name)
            .collect();
        if !same.is_empty() {
            return same;
        }
        cands
    }
}

// ─── 遍历产物 ────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct OutRoute {
    verb: String,
    full_path: String,
    path: String,
    handler: String,
    crate_name: String,
    file: String,
    line: usize,
    /// 该路由经的权限门（逗号分隔）：具体码 / `module:<crate>` / `module-write:<crate>` /
    /// `admin-only`；空表示只经认证中间件或无鉴权。
    perm: String,
}

fn normalize(seg: &str) -> String {
    if seg.starts_with('/') {
        seg.to_string()
    } else {
        format!("/{seg}")
    }
}

struct Walker<'a> {
    index: &'a Index,
    src: &'a str,
    out: Vec<OutRoute>,
    visited: HashSet<(usize, String)>,
    reached: HashSet<usize>,
    warn: Vec<String>,
}

impl<'a> Walker<'a> {
    fn walk_chain(
        &mut self,
        chain: &Chain,
        prefix: &str,
        crate_name: &str,
        file: &str,
        owner: usize,
        perms_in: &[String],
    ) {
        for r in &chain.routes {
            let full = if (r.path == "/api" || r.path.starts_with("/api/"))
                && !needs_prefix_join(crate_name, &r.path)
            {
                // 源码里直接写全路径（`/api/portal/graphql`、`/api/core/iam/...`）
                r.path.clone()
            } else if crate_name == "lims" && (r.path == "/lims" || r.path.starts_with("/lims/")) {
                // lims 的 main.rs 里有一半路由写死 `/lims/...`，一半只写模块段
                format!("/api{}", r.path)
            } else {
                join(prefix, &r.path)
            };
            let perm = {
                let mut p = perms_in.to_vec();
                for k in &r.perm {
                    if !p.contains(k) {
                        p.push(k.clone());
                    }
                }
                p.join(",")
            };
            for v in &r.verbs {
                self.out.push(OutRoute {
                    verb: v.to_uppercase(),
                    full_path: full.clone(),
                    path: r.path.clone(),
                    handler: r.handler.clone(),
                    crate_name: crate_name.to_string(),
                    file: file.to_string(),
                    line: r.line,
                    perm: perm.clone(),
                });
            }
        }
        for ch in &chain.children {
            // 子链继承外层权限层（`merge(x).layer(p)` 时 x 也被 p 包住），再加上 child 自身的层
            let mut child_perms = perms_in.to_vec();
            for k in &ch.perm {
                if !child_perms.contains(k) {
                    child_perms.push(k.clone());
                }
            }
            match &ch.target {
                RefT::Inline(inner) => {
                    let next = match ch.kind {
                        ChildKind::Nest => nest_prefix(prefix, ch.seg.as_deref().unwrap_or("")),
                        _ => prefix.to_string(),
                    };
                    self.walk_chain(inner, &next, crate_name, file, owner, &child_perms);
                }
                RefT::Local(name) => {
                    // 局部变量已在解析期内联，走到这里说明跨函数引用，标记告警
                    self.warn.push(format!("{file}: 未解析的局部变量 {name}"));
                }
                RefT::FnPath(p) => {
                    let targets = self.index.resolve(p, crate_name, file);
                    if targets.is_empty() {
                        self.warn
                            .push(format!("{file}: 未找到函数 {p}（crate {crate_name}）"));
                        continue;
                    }
                    for ti in targets {
                        if ti == owner {
                            continue;
                        }
                        let tu = &self.index.units[ti];
                        // 目标模块在全仓零 `module::` 引用 → 死代码，不参与路径拼接
                        let stem = Path::new(&tu.file)
                            .file_stem()
                            .map(|x| x.to_string_lossy().to_string())
                            .unwrap_or_default();
                        if !is_assembly_file(&stem) && count_qual_ref(self.src, &stem) == 0 {
                            self.warn.push(format!(
                                "{}: 跳过零引用模块 {}::{}({})",
                                file, tu.crate_name, tu.name, tu.file
                            ));
                            continue;
                        }
                        let crossing = tu.crate_name != crate_name;
                        let seg = ch.seg.as_deref().unwrap_or("");
                        let next = if crossing {
                            // 跨 crate：外面前缀由引用方决定。
                            // `nest("/api/lims", lims::create_routes())` → 前缀就是 /api/lims；
                            // `merge(x::create_routes())` 不改变前缀（x 内部已注册完整前缀时才这么写，
                            // 如 ai_real_module 的 merge，注释明确"不可再 nest"）。
                            if seg.starts_with("/api") {
                                seg.to_string()
                            } else if seg.is_empty() {
                                crate_prefix(&tu.crate_name).to_string()
                            } else {
                                join(crate_prefix(&tu.crate_name), seg)
                            }
                        } else {
                            match ch.kind {
                                ChildKind::Nest => nest_prefix(prefix, seg),
                                _ => prefix.to_string(),
                            }
                        };
                        let key = (ti, next.clone());
                        if !self.visited.insert(key) {
                            continue;
                        }
                        self.reached.insert(ti);
                        let u = tu.clone();
                        self.walk_chain(&u.chain, &next, &u.crate_name, &u.file, ti, &child_perms);
                    }
                }
                RefT::Unknown(k) => {
                    self.warn.push(format!("{file}: 未解析的挂载目标类型 {k}"));
                }
            }
        }
    }
}

/// nest 段若本身已是 /api 开头的绝对前缀（`nest(config.api_prefix, ..)`），不再叠加。
fn nest_prefix(base: &str, seg: &str) -> String {
    if seg == "/api" || seg.starts_with("/api/") {
        seg.to_string()
    } else {
        join(base, seg)
    }
}

fn join(base: &str, seg: &str) -> String {
    let s = normalize(seg);
    if base.is_empty() {
        return s;
    }
    let b = base.trim_end_matches('/');
    if s == "/" {
        // axum 的 nest(prefix) + 子路由 route("/") 实际匹配裸前缀
        // （线上 /api 200、/api/ 404；/api/subscriptions POST 存在、/api/subscriptions/ 404）
        b.to_string()
    } else {
        format!("{b}{s}")
    }
}

// ─── 主流程 ──────────────────────────────────────────────────────────────

fn crate_of(file: &str) -> Option<String> {
    let p = Path::new(file);
    let parts: Vec<String> = p
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    if parts.len() >= 3 && (parts[0] == "svc" || parts[0] == "lib") {
        return Some(parts[1].clone());
    }
    None
}

fn collect_fn(
    name: String,
    file: &str,
    crate_name: &str,
    block: &syn::Block,
    out: &mut Vec<FnUnit>,
) {
    // `.nest(config.api_prefix, router)` 的段是变量，值来自同 crate 的
    // `ServiceConfig { api_prefix: "/api/communication", .. }`，但定义和使用常在不同函数，
    // 所以按文件级预扫描（见 file_api_prefix），这里不再逐函数设置。
    let (chain, env) = parse_block_full(block, &HashMap::new());
    if !chain.routes.is_empty() || !chain.children.is_empty() {
        out.push(FnUnit {
            crate_name: crate_name.to_string(),
            file: file.to_string(),
            name: name.clone(),
            chain,
        });
    }
    // 函数体里 local 变量自己持有 router 时（`let app = Router::new()...` 然后交给 run），
    // 若该变量没有被 .nest/.merge 挂进别的链，它就是一个独立根。
    let mounted = scan_mounts(block);
    for (var, c) in &env {
        if mounted.contains(var) {
            continue;
        }
        if c.routes.is_empty() && c.children.is_empty() {
            continue;
        }
        out.push(FnUnit {
            crate_name: crate_name.to_string(),
            file: file.to_string(),
            name: format!("{name}::{var}"),
            chain: c.clone(),
        });
    }
}

/// 收集本 block 内被 `.nest(_, x)` / `.merge(x)` 引用的标识符。
fn scan_mounts(block: &syn::Block) -> HashSet<String> {
    let mut out = HashSet::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Local(l) => {
                if let Some(i) = &l.init {
                    scan_expr_mounts(&i.expr, &mut out);
                }
            }
            Stmt::Expr(e, _) => scan_expr_mounts(e, &mut out),
            _ => {}
        }
    }
    out
}

fn scan_expr_mounts(e: &Expr, out: &mut HashSet<String>) {
    match e {
        Expr::MethodCall(m) => {
            let n = m.method.to_string();
            if matches!(n.as_str(), "nest" | "merge" | "nest_service") {
                let idx = if n == "merge" { 0 } else { 1 };
                if let Some(Expr::Path(p)) = m.args.get(idx) {
                    if let Some(s) = p.path.segments.last() {
                        out.insert(s.ident.to_string());
                    }
                }
            }
            // receiver 也是链的一部分：`read.merge(write)` 里的 read 已通过父链输出，
            // 不能把它再当成独立根（否则会重复产出一条缺层的假路径）。
            if matches!(
                n.as_str(),
                "merge"
                    | "nest"
                    | "nest_service"
                    | "layer"
                    | "route_layer"
                    | "with_state"
                    | "route"
                    | "fallback"
                    | "fallback_service"
                    | "route_service"
            ) {
                if let Expr::Path(p) = &*m.receiver {
                    if let Some(s) = p.path.segments.last() {
                        out.insert(s.ident.to_string());
                    }
                }
            }
            scan_expr_mounts(&m.receiver, out);
            for a in &m.args {
                scan_expr_mounts(a, out);
            }
        }
        Expr::Call(c) => {
            for a in &c.args {
                scan_expr_mounts(a, out);
            }
        }
        Expr::Block(b) => {
            for s in &b.block.stmts {
                match s {
                    Stmt::Local(l) => {
                        if let Some(i) = &l.init {
                            scan_expr_mounts(&i.expr, out);
                        }
                    }
                    Stmt::Expr(e2, _) => scan_expr_mounts(e2, out),
                    _ => {}
                }
            }
        }
        Expr::Paren(p) => scan_expr_mounts(&p.expr, out),
        Expr::Reference(r) => scan_expr_mounts(&r.expr, out),
        Expr::Assign(a) => {
            scan_expr_mounts(&a.left, out);
            scan_expr_mounts(&a.right, out);
        }
        Expr::If(i) => {
            for s in &i.then_branch.stmts {
                match s {
                    Stmt::Local(l) => {
                        if let Some(i2) = &l.init {
                            scan_expr_mounts(&i2.expr, out);
                        }
                    }
                    Stmt::Expr(e2, _) => scan_expr_mounts(e2, out),
                    _ => {}
                }
            }
            if let Some((_, els)) = &i.else_branch {
                scan_expr_mounts(els, out);
            }
        }
        _ => {}
    }
}

fn walk_items(items: &[Item], file: &str, crate_name: &str, out: &mut Vec<FnUnit>) {
    for it in items {
        match it {
            Item::Fn(f) => {
                let name = f.sig.ident.to_string();
                collect_fn(name, file, crate_name, &f.block, out);
            }
            Item::Mod(m) => {
                // 跳过 #[cfg(test)] 模块：测试里的 axum Router 只是断言夹具（如 /protected），
                // 不是线上路由，漏进来会变成"live 有 / spec 无"的假漂移。
                let is_test = m
                    .attrs
                    .iter()
                    .any(|a| a.path().is_ident("cfg") && format!("{:?}", a.meta).contains("test"));
                if !is_test {
                    if let Some((_, inner)) = &m.content {
                        walk_items(inner, file, crate_name, out);
                    }
                }
            }
            Item::Impl(i) => {
                for it2 in &i.items {
                    if let syn::ImplItem::Fn(f) = it2 {
                        let name = f.sig.ident.to_string();
                        collect_fn(name, file, crate_name, &f.block, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let mut repo = PathBuf::from(".");
    let mut out = PathBuf::from("/tmp/routes.csv");
    let mut unmounted_out: Option<PathBuf> = None;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                repo = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--out" => {
                out = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--unmounted" => {
                unmounted_out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            _ => i += 1,
        }
    }

    let mut files: Vec<PathBuf> = Vec::new();
    for root in ["svc", "lib"] {
        for e in WalkDir::new(repo.join(root)).into_iter().flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "rs").unwrap_or(false) {
                if p.to_string_lossy().contains("/target/") {
                    continue;
                }
                files.push(p.to_path_buf());
            }
        }
    }

    let mut units: Vec<FnUnit> = Vec::new();
    let mut all_src = String::new();
    let mut parse_fail = 0usize;
    for f in &files {
        let rel = f
            .strip_prefix(&repo)
            .unwrap_or(f)
            .to_string_lossy()
            .to_string();
        let Some(crate_name) = crate_of(&rel) else {
            continue;
        };
        let Ok(src) = fs::read_to_string(f) else {
            continue;
        };
        all_src.push_str(&src);
        all_src.push('\n');
        let Ok(ast) = syn::parse_file(&src) else {
            parse_fail += 1;
            continue;
        };
        if let Some(v) = file_api_prefix(&ast) {
            if std::env::var("RG_DEBUG").is_ok() {
                eprintln!("DBG file {} api_prefix={}", rel, v);
            }
            *API_PREFIX.lock().unwrap() = Some(v);
        }
        let consts = file_const_arrays(&ast);
        if std::env::var("RG_DEBUG").is_ok() && !consts.is_empty() {
            eprintln!("DBG file {} const_arrays={}", rel, consts.len());
        }
        *CONST_ARRAYS.lock().unwrap() = Some(consts);
        walk_items(&ast.items, &rel, &crate_name, &mut units);
    }

    let index = Index::new(units);
    // 入度：被引用的函数
    let mut referenced: HashSet<usize> = HashSet::new();
    for (i, u) in index.units.iter().enumerate() {
        let mut stack = vec![&u.chain];
        while let Some(c) = stack.pop() {
            for ch in &c.children {
                if let RefT::FnPath(p) = &ch.target {
                    for t in index.resolve(p, &u.crate_name, &u.file) {
                        if t != i {
                            referenced.insert(t);
                        }
                    }
                }
                if let RefT::Inline(inner) = &ch.target {
                    stack.push(inner);
                }
            }
        }
    }

    let mut walker = Walker {
        index: &index,
        src: &all_src,
        out: Vec::new(),
        visited: HashSet::new(),
        reached: HashSet::new(),
        warn: Vec::new(),
    };

    // 根：入度为 0 的 router 单元。不能从 main 做严格可达性——多数 crate 的 router
    // 经 shared-bootstrap 的通用装配函数传入，AST 追不到参数流动，会大面积漏。
    let all_roots: Vec<usize> = (0..index.units.len())
        .filter(|i| !referenced.contains(i))
        .collect();
    let roots: Vec<usize> = all_roots
        .iter()
        .copied()
        .filter(|&i| {
            let u = &index.units[i];
            let stem = Path::new(&u.file)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if is_assembly_file(&stem) {
                return true;
            }
            count_qual_ref(&all_src, &stem) > 0
        })
        .collect();
    for &r in &roots {
        let u = &index.units[r];
        let prefix = crate_prefix(&u.crate_name).to_string();
        walker.walk_chain(&u.chain, &prefix, &u.crate_name, &u.file, r, &[]);
    }

    // 输出 CSV（去重）
    let mut seen = BTreeSet::new();
    let mut rows: Vec<&OutRoute> = Vec::new();
    for r in &walker.out {
        let key = (r.verb.clone(), r.full_path.clone(), r.file.clone(), r.line);
        if seen.insert(key) {
            rows.push(r);
        }
    }
    rows.sort_by(|a, b| (&a.full_path, &a.verb).cmp(&(&b.full_path, &b.verb)));

    // 剔除不在 API 契约面的路由（判据见 non_contract_reason），明细落旁文件供台账溯源
    let mut dropped: Vec<(&'static str, &OutRoute)> = Vec::new();
    rows.retain(|r| match non_contract_reason(r) {
        Some(reason) => {
            dropped.push((reason, *r));
            false
        }
        None => true,
    });
    let mut dropped_txt = String::new();
    for (reason, r) in &dropped {
        dropped_txt.push_str(&format!(
            "{}\t{}\t{}\t{}:{}\n",
            reason, r.verb, r.full_path, r.file, r.line
        ));
    }
    let dropped_path = PathBuf::from(format!("{}.non-contract.txt", out.display()));
    fs::write(&dropped_path, &dropped_txt).expect("write non-contract list");
    eprintln!(
        "非契约面剔除：{} 条 → {}",
        dropped.len(),
        dropped_path.display()
    );

    let mut csv = String::from("method,full_path,path,handler,crate,file,line,perm\n");
    for r in &rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            r.verb,
            csv_escape(&r.full_path),
            csv_escape(&r.path),
            csv_escape(&r.handler),
            r.crate_name,
            csv_escape(&r.file),
            r.line,
            csv_escape(&r.perm)
        ));
    }
    fs::write(&out, csv).expect("write csv");
    eprintln!(
        "AST 抽取完成：{} 文件（解析失败 {}），{} 个 router 单元，{} 条路由 → {}",
        files.len(),
        parse_fail,
        index.units.len(),
        rows.len(),
        out.display()
    );

    if let Some(p) = unmounted_out {
        let mut lines = String::new();
        // 入度为 0 但不在 main 链路里：定义了 router 却没人挂载（死代码）
        for &i in &all_roots {
            if roots.contains(&i) {
                continue;
            }
            let u = &index.units[i];
            lines.push_str(&format!(
                "unmounted\t{}::{}({})\n",
                u.crate_name, u.name, u.file
            ));
        }
        // 被引用但 DFS 从未走到
        for (i, u) in index.units.iter().enumerate() {
            if referenced.contains(&i) && !walker.reached.contains(&i) {
                lines.push_str(&format!(
                    "unreached\t{}::{}({})\n",
                    u.crate_name, u.name, u.file
                ));
            }
        }
        fs::write(&p, lines).expect("write unmounted");
        eprintln!(
            "未挂载 {} 个 / 未到达 {} 个 → {}",
            all_roots.iter().filter(|i| !roots.contains(i)).count(),
            index
                .units
                .iter()
                .enumerate()
                .filter(|(i, _)| referenced.contains(i) && !walker.reached.contains(i))
                .count(),
            p.display()
        );
    }

    for w in walker.warn.iter().take(40) {
        eprintln!("WARN {}", w);
    }
    if walker.warn.len() > 40 {
        eprintln!("... 另有 {} 条告警", walker.warn.len() - 40);
    }
}

/// 进程根的系统端点：挂在 app 根部（不经 `nest(api_prefix, ..)`），不属于 `/api/{svc}` 契约面。
/// 多见于各服务 `main.rs` / `routes/mod.rs` 的 `system_routes`，由
/// `register_routes_with_legacy_alias(router, prefix, legacy, inner)` 的第一个参数原样挂载。
const SYSTEM_ROOT_TAILS: &[&str] = &[
    "/metrics",
    "/metrics/json",
    "/health",
    "/health/detailed",
    "/healthz",
    "/api-docs/openapi.json",
];

/// 装配层挂在进程根的完整路径（AST 已拼上 crate 前缀后仍能确认是系统端点的白名单）。
/// `shared-bootstrap` 的 `create_health_router` 直接注册 `/api/health/detailed`、`/api/metrics`；
/// ai / unified-core 的 `public_routes` 只写 `/health/detailed`、`/metrics`，由 `main.rs` 挂根。
/// 业务健康检查（`/api/{svc}/health`）与 analytics 的 `/api/bi/health/detailed` 不在其中。
const ROOT_SYSTEM_FULL: &[&str] = &[
    "/api/health/detailed",
    "/api/metrics",
    "/api/ai/health/detailed",
    "/api/ai/metrics",
    "/api/core/metrics",
];

/// AST 在「根级装配 router 与 nest 段」之间误拼出来的路径白名单（源码里不存在对应端点）。
/// - ai 的 MCP：`routes.rs:1069` 把 `create_mcp_routes()` `.merge()` 到 `build_application()`
///   返回的根 router（`ai/src/modules/openapi.rs:11-13` 注释亦写明「/mcp、/mcp/sse 挂载在进程根，
///   不在 /api/ai 下」），真实是 `/mcp`、`/mcp/sse`；
/// - search 的 MCP：`main.rs:120` 同样 merge 到根 router，启动日志写明 `mcp: /mcp`；
/// - integration 的 `/external-erp`：`external_erp::create_routes()`（`external_erp.rs:2258-2310`）
///   只有 `/connections`、`/sync` 等子路由，没有 `/` 与 `/health`；AST 把 `public_routes` 的
///   `/`、`/health`（`routes.rs:29-30`）误拼到 `.nest("/external-erp", ..)` 段上。
const ROOT_ARTIFACT_FULL: &[&str] = &[
    "/api/ai/mcp",
    "/api/ai/mcp/sse",
    "/api/search/mcp",
    "/api/integration/external-erp",
    "/api/integration/external-erp/health",
];

/// AST 认为存在、但实际不在 API 契约面的路由，返回剔除理由。
///
/// 两类判据都可从源码结构确定，不依赖线上探测：
/// 1. `system-root`：`{crate_prefix}/metrics|health|health/detailed|healthz|api-docs/openapi.json`，
///    且来源文件是装配层（main/mod/routes/embedded/lib）——这些端点挂在进程根，nginx 与网关都不按
///    `/api/{svc}` 暴露，写进契约只会制造永远对不上的缺口。
/// 2. `cross-crate-prefix`：本 crate 的路由路径以**另一个服务**的 crate 前缀开头（典型是历史迁移
///    残留，如 ai crate 里写死 `/api/core/ai-form/*`），该前缀在本服务上并不存在。
fn non_contract_reason(r: &OutRoute) -> Option<&'static str> {
    // 4. root-system：装配层把健康/指标/文档入口挂进程根，AST 拼出的 `{prefix}/metrics`、
    //    `{prefix}/api-docs/openapi.json` 与根级 `/audit-logs` 都不是 `{svc}` 契约面。
    //    白名单式，避免误伤业务端点：`/api/{svc}/health`（各服务业务健康检查，spec 已收录）、
    //    `/api/bi/health/detailed`（analytics 真实端点，spec 已收录）、`/api/{svc}/audit-logs`
    //    （crm/erp/hrm/lims/mes/rd/scm/wms 的审计查询，均在 spec）都不命中。
    if ROOT_SYSTEM_FULL.contains(&r.full_path.as_str())
        || r.full_path.ends_with("/api-docs/openapi.json")
        || r.full_path == "/audit-logs"
        || r.full_path.starts_with("/audit-logs/")
    {
        return Some("root-system");
    }
    // 5. root-artifact：根级 merge 与 nest 段之间误拼（MCP 挂根、integration `/external-erp` 无根路由）
    if ROOT_ARTIFACT_FULL.contains(&r.full_path.as_str()) {
        return Some("root-artifact");
    }
    // 3. root-ws：unified-core 的 public_routes 与 server 聚合面的 `/ws/*` 直接挂进程根
    //    （`auth_middleware` 亦按 `/ws/` 前缀豁免鉴权），AST 拼出的 `{prefix}/ws/*` 是假阳性。
    //    2026-12-06 实测 :8000（topems-unified-core）：`/ws/healthz` → 200、`/ws/core/notifications` → 400
    //    （需 upgrade）、`/api/core/ws/*` 与 `/api/ws/*` → 404。业务服务自己的 ws（gis/mes/bi）
    //    写在各自 `/api/{svc}` 前缀下，不受影响。
    if matches!(
        r.crate_name.as_str(),
        "unified-core" | "server" | "mes" | "analytics"
    ) && r.path.starts_with("/ws/")
        && r.full_path != r.path
    {
        return Some("root-ws");
    }
    let prefix = crate_prefix(&r.crate_name);
    let stem = Path::new(&r.file)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    // 装配入口 main.rs 里的 metrics/health/healthz/api-docs 一律挂进程根：
    // 这类端点由网关与监控直连 `http://svc:port/metrics`，不经 `nest(api_prefix, ..)`，
    // 业务 router 自身的同名路由（modules/mod.rs 等）不受影响。
    if stem == "main" && !prefix.is_empty() && r.full_path.starts_with(prefix) {
        let tail = &r.full_path[prefix.len()..];
        if SYSTEM_ROOT_TAILS.contains(&tail) {
            return Some("system-root");
        }
    }
    // 聚合入口（server）与根装载 crate（plugin-registry，prefix=/api）天然承载各服务前缀，跳过。
    if r.crate_name == "server" || prefix == "/api" {
        return None;
    }
    if let Some(seg) = r.full_path.strip_prefix("/api/").and_then(|s| {
        let head = s.split('/').next().unwrap_or("");
        if head.is_empty() {
            None
        } else {
            Some(head)
        }
    }) {
        let own = prefix.strip_prefix("/api/");
        // unified-core 的 `/api/monitor/health` 是 core 提供的 monitor 健康聚合（已在 spec），
        // 属设计如此，不是跨服务前缀误拼。
        if r.crate_name == "unified-core" && seg == "monitor" {
            return None;
        }
        if own != Some(seg) && foreign_crate_seg(seg) {
            return Some("cross-crate-prefix");
        }
    }
    None
}

/// `/api/<seg>` 的 `<seg>` 是否是某个**服务 crate** 的前缀段（用于识别跨服务前缀误拼）。
/// 只认有独立 svc 的段，`ws` / `sse` / `migrations` / `plugins` 等共享段不算。
fn foreign_crate_seg(seg: &str) -> bool {
    matches!(
        seg,
        "ai" | "bi"
            | "communication"
            | "crm"
            | "ehs"
            | "erp"
            | "finance"
            | "gis"
            | "hrm"
            | "integration"
            | "lims"
            | "master-data"
            | "mes"
            | "mobile"
            | "monitor"
            | "pdm"
            | "pm"
            | "portal"
            | "qms"
            | "rd"
            | "scm"
            | "search"
            | "srm"
            | "ticket"
            | "tms"
            | "core"
            | "wms"
    )
}

/// 统计 `name::` 这种限定引用的出现次数，用于判定模块是否真的被别处调用。
fn count_qual_ref(src: &str, name: &str) -> usize {
    let pat = format!("{}::", name);
    src.match_indices(&pat)
        .filter(|(i, _)| {
            // 前一个字符不能是标识符字符，避免子串误匹配
            let bytes = src.as_bytes();
            if *i == 0 {
                return true;
            }
            let c = bytes[i - 1] as char;
            !(c.is_alphanumeric() || c == '_')
        })
        .count()
}

/// 这些文件名是装配入口，不该用「模块是否被 :: 引用」来判定死代码。
fn is_assembly_file(stem: &str) -> bool {
    matches!(
        stem,
        "mod" | "lib" | "main" | "routes" | "embedded" | "openapi" | "router"
    )
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod non_contract_tests {
    use super::*;

    fn route(crate_name: &str, path: &str, full_path: &str, file: &str) -> OutRoute {
        OutRoute {
            verb: "GET".into(),
            full_path: full_path.into(),
            path: path.into(),
            handler: "h".into(),
            crate_name: crate_name.into(),
            file: file.into(),
            line: 1,
            perm: String::new(),
        }
    }

    #[test]
    fn root_ws_only_for_known_mounts() {
        for c in ["unified-core", "server", "mes", "analytics"] {
            let r = route(
                c,
                "/ws/mes/dashboard",
                "/api/core/ws/mes/dashboard",
                "svc/mes/src/main.rs",
            );
            assert_eq!(non_contract_reason(&r), Some("root-ws"), "crate={c}");
        }
        // gis 的 ws 真实挂在 /api/gis 下，不能剔除
        let gis = route(
            "gis",
            "/ws/gis",
            "/api/gis/ws/gis",
            "svc/gis/src/embedded.rs",
        );
        assert_eq!(non_contract_reason(&gis), None);
    }

    #[test]
    fn root_system_keeps_business_health_and_audit() {
        let detail = route(
            "shared-bootstrap",
            "/api/health/detailed",
            "/api/health/detailed",
            "lib/shared-bootstrap/src/lib.rs",
        );
        assert_eq!(non_contract_reason(&detail), Some("root-system"));
        let audit = route(
            "shared-bootstrap",
            "/audit-logs",
            "/audit-logs",
            "lib/shared-bootstrap/src/audit.rs",
        );
        assert_eq!(non_contract_reason(&audit), Some("root-system"));
        // 业务健康检查 / per-svc audit-logs 已在 spec，不能剔除
        let svc_health = route(
            "ai",
            "/health",
            "/api/ai/health",
            "svc/ai/src/modules/mod.rs",
        );
        assert_eq!(non_contract_reason(&svc_health), None);
        let svc_audit = route(
            "crm",
            "/audit-logs",
            "/api/crm/audit-logs",
            "svc/crm/src/modules/audit.rs",
        );
        assert_eq!(non_contract_reason(&svc_audit), None);
        let bi_detail = route(
            "analytics",
            "/health/detailed",
            "/api/bi/health/detailed",
            "svc/analytics/src/routes.rs",
        );
        assert_eq!(non_contract_reason(&bi_detail), None);
    }

    #[test]
    fn root_artifact_vs_plain_business() {
        let mcp = route("ai", "/mcp", "/api/ai/mcp", "svc/ai/src/dsh/mcp/handler.rs");
        assert_eq!(non_contract_reason(&mcp), Some("root-artifact"));
        let biz = route(
            "ai",
            "/agent/run",
            "/api/ai/agent/run",
            "svc/ai/src/modules/agent.rs",
        );
        assert_eq!(non_contract_reason(&biz), None);
    }

    #[test]
    fn system_root_only_from_assembly_main() {
        // /api/core/metrics 同时在 ROOT_SYSTEM_FULL 白名单里，按判定顺序先命中 root-system；
        // 这里用未进白名单的 crate 验证 system-root 的装配层判据。
        let m = route(
            "lims",
            "/metrics",
            "/api/lims/metrics",
            "svc/lims/src/main.rs",
        );
        assert_eq!(non_contract_reason(&m), Some("system-root"));
        let core = route(
            "unified-core",
            "/metrics",
            "/api/core/metrics",
            "svc/unified-core/src/main.rs",
        );
        assert_eq!(non_contract_reason(&core), Some("root-system"));
        let mods = route(
            "unified-core",
            "/health",
            "/api/core/health",
            "svc/unified-core/src/modules/mod.rs",
        );
        assert_eq!(non_contract_reason(&mods), None);
    }
    #[test]
    fn guarded_code_shape_rejects_url_and_accepts_code() {
        assert!(looks_perm_code("bi:report:read"));
        assert!(looks_perm_code("iam:user:read"));
        assert!(looks_perm_code("admin-only"));
        assert!(!looks_perm_code("http://example.com/x"));
        assert!(!looks_perm_code("bi"));
        assert!(!looks_perm_code("bi:"));
        assert!(!looks_perm_code("BI:read"));
    }

    #[test]
    fn router_layer_only_covers_routes_present_at_call_time() {
        // axum 语义：`Router::layer` 只作用于调用时已存在的 routes/children；
        // 其后再 `.route()` 追加的路由不在该中间件内。旧实现把 layer 码经
        // pending_perm 传播给后续 route，属于 fail-open（无门被判成有门）。
        let expr: Expr = syn::parse_str(
            r#"Router::new()
                .route("/before", get(h_before))
                .layer(require_permission("x:read"))
                .route("/after", get(h_after))"#,
        )
        .expect("parse chain");
        let chain = parse_expr(&expr, &HashMap::new());
        let perm_of = |path: &str| {
            chain
                .routes
                .iter()
                .find(|r| r.path == path)
                .map(|r| r.perm.clone())
        };
        let before = perm_of("/before").expect("/before route");
        assert!(
            before.contains(&"x:read".to_string()),
            "layer 前已注册的路由应被盖章，实际 {before:?}"
        );
        let after = perm_of("/after").expect("/after route");
        assert!(
            !after.contains(&"x:read".to_string()),
            "layer 之后追加的路由不得继承层码（fail-open），实际 {after:?}"
        );
    }
}
