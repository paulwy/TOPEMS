//! master-data 子域写门映射（B2-1b 第十七批）。
//!
//! 切门前写门是 `require_module_write("master-data")`：要求单一的
//! `master-data:write`（或 `master-data:admin`）。11 个读域（quality / lineage /
//! knowledge / versioning / commercial / disaster / semantic / governance /
//! ai_governance / schema / data-asset）各有自己的 `:read`，写却共用一个全局
//! write——主数据录入员一旦拿到 write，就能同时删血缘、启停容灾切换、改计费规则、
//! 授权限。
//!
//! 本映射把写门下沉到域：每个域补一条 `<域>:write`，与既有 `<域>:read` 配对。
//! 未命中映射时退回模块级门（`has_module_write_permission`，即 `master-data:write`），
//! 因此是纯收紧、不削减。
//!
//! 划域口径：按 `modules/mod.rs` 的 `nest` 分组（一个 nest = 一个域），顶层平铺
//! 路由按语义归属其来源模块的 nest。唯一新建域是 `master_data`（物料/供应商/
//! UOM/分类/字典这些主数据本体，此前只有模块级 read/write，没有自己的域）。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ── v51 质量（含 /ai 建议式质检） ───────────────────────────
    ("/quality-v51", "quality"),
    ("/score", "quality"),
    ("/ai", "quality"),
    // ── v52 血缘 ────────────────────────────────────────────────
    ("/lineage-v52", "lineage"),
    ("/lineage", "lineage"),
    // ── v53 知识图谱 ────────────────────────────────────────────
    ("/kg-v53", "knowledge"),
    ("/trending", "knowledge"),
    // ── v54 版本化（含 audit / permissions / roles） ─────────────
    ("/mdm-v54", "versioning"),
    ("/version", "versioning"),
    ("/permissions", "versioning"),
    // ── v55 商业化（API 产品 / 订阅 / 计费 / SLA） ───────────────
    ("/mdm-v55", "commercial"),
    // ── v56 容灾 ────────────────────────────────────────────────
    ("/mdm-v56", "disaster"),
    ("/continuity", "disaster"),
    ("/recovery", "disaster"),
    // ── v57 语义（标签 / 检索 / 图计算） ────────────────────────
    ("/mdm-v57", "semantic"),
    ("/search", "semantic"),
    // ── v58 治理（数据产品 / 成熟度 / 工作流） ───────────────────
    ("/mdm-v58", "governance"),
    ("/data-product", "governance"),
    ("/data-products", "governance"),
    // ── v59 AI 治理（分类 / 匹配 / 治理建议） ────────────────────
    ("/mdm-v59", "ai_governance"),
    // ── v60 元数据（模型 / 元数据 / 生命周期 / 血缘视图） ────────
    ("/mdm-v60", "schema"),
    ("/schema-registry", "schema"),
    ("/metadata", "schema"),
    ("/lifecycle", "schema"),
    // ── v66 数据资产 ────────────────────────────────────────────
    ("/mdm-v66", "data-asset"),
    ("/dashboard", "data-asset"),
    ("/export", "data-asset"),
    // ── 主数据本体 ──────────────────────────────────────────────
    ("/master-data", "master_data"),
    ("/dict", "master_data"),
    ("/dict-types", "master_data"),
    ("/suppliers", "master_data"),
    ("/supplier-categories", "master_data"),
    ("/uoms", "master_data"),
    ("/samples", "master_data"),
];

/// 不参与子域写门判定的前缀：public 路由、OpenAPI 文档、内部快照端点。
pub const EXEMPT_PREFIXES: &[&str] = &[
    "/",
    "/health",
    "/metrics",
    "/api-docs",
    "/internal",
    // master_plugin 的插件信息与健康检查（无状态、只读）
    "/api/plugins",
];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;

    fn matches_prefix(path: &str, prefix: &str) -> bool {
        path == prefix
            || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
    }

    fn match_paren(src: &str, open: usize) -> usize {
        let mut depth = 0usize;
        for (offset, ch) in src[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return open + offset;
                    }
                }
                _ => {}
            }
        }
        src.len() - 1
    }

    fn collect_routes(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_routes(&path, out);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("scopes.rs") {
                continue;
            }
            let src = fs::read_to_string(&path).unwrap();
            walk(&src, "", out);
        }
    }

    /// 递归下钻 `.nest("<prefix>", ...)`，产出运行时的绝对路径
    /// （layer 内 `req.uri().path()` 已 strip 掉服务 api_prefix）。
    fn walk(src: &str, prefix: &str, out: &mut Vec<String>) {
        let mut idx = 0usize;
        while idx < src.len() {
            let rest = &src[idx..];
            let Some(pos) = rest.find(".nest(").or_else(|| rest.find(".route(")) else {
                return;
            };
            let is_nest = rest[pos..].starts_with(".nest(");
            let open = idx + pos + ".nest(".len() - 1;
            let close = match_paren(src, open);
            let call = &src[open..=close];
            if is_nest {
                if let Some(q1) = call.find('"') {
                    if let Some(q2) = call[q1 + 1..].find('"') {
                        let nest_prefix = &call[q1 + 1..q1 + 1 + q2];
                        let after = q1 + 1 + q2 + 1;
                        walk(&call[after..], &format!("{prefix}{nest_prefix}"), out);
                    }
                }
            } else if let Some(q1) = call.find('"') {
                if let Some(q2) = call[q1 + 1..].find('"') {
                    let path = &call[q1 + 1..q1 + 1 + q2];
                    let looks_like_route = path.starts_with('/')
                        && !path.contains(' ')
                        && !path.contains('\n')
                        && !path.contains('\t');
                    if looks_like_route {
                        out.push(format!("{prefix}{path}"));
                    }
                }
            }
            idx = close + 1;
        }
    }

    fn all_route_paths() -> Vec<String> {
        let mut out = Vec::new();
        collect_routes(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out
    }

    #[test]
    fn every_route_maps_to_a_scope() {
        let paths = all_route_paths();
        assert!(!paths.is_empty(), "未扫到任何路由，检查扫描路径");
        assert!(paths.iter().any(|p| p.contains("mdm-v")), "nest 前缀未展开");
        let mut unmapped = Vec::new();
        for path in paths {
            if EXEMPT_PREFIXES.iter().any(|p| matches_prefix(&path, p)) {
                continue;
            }
            if !WRITE_SCOPES.iter().any(|(p, _)| matches_prefix(&path, p)) {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 master-data 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins() {
        let pick = |path: &str| -> Option<&'static str> {
            let mut best = None;
            let mut best_len = 0;
            for (prefix, scope) in WRITE_SCOPES {
                if prefix.len() > best_len && matches_prefix(path, prefix) {
                    best = Some(*scope);
                    best_len = prefix.len();
                }
            }
            best
        };
        assert_eq!(pick("/quality-v51/checks"), Some("quality"));
        assert_eq!(pick("/lineage-v52/delete"), Some("lineage"));
        assert_eq!(pick("/mdm-v56/dr/switch"), Some("disaster"));
        assert_eq!(pick("/mdm-v66/assets/bulk"), Some("data-asset"));
        assert_eq!(pick("/master-data/materials"), Some("master_data"));
        assert_eq!(pick("/dict-types/7"), Some("master_data"));
        assert_eq!(pick("/supplier-categories"), Some("master_data"));
        assert_eq!(pick("/data-products"), Some("governance"));
        assert_eq!(pick("/data-product/9"), Some("governance"));
        assert_eq!(pick("/quality-v51x"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
