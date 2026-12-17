//! integration 子域写门映射（B2-1b 第十八批）。
//!
//! 切门前写门是 `require_module_write("integration")`——只认「模块内任一写码」。
//! 34 条码里 connection / mapping / event / 三个 *_sync 域各有 c/u/d，但
//! `mes_qms_sync` 与通用 `sync`（任务/日志/统计算）两个域完全没有码：
//! 持 `integration:event:create` 就能建同步任务、改任务状态、重试失败批次、
//! 触发跨系统同步。
//!
//! 本映射把写门下沉到域。未命中映射时退回模块级门
//! （`has_module_write_permission`，即持任一 `integration:` 写码），纯收紧。
//!
//! 路由来源：`routes.rs` 是唯一的装配点（`external_erp` 以
//! `.nest("/external-erp", ...)` 挂进来），因此棘轮按「文件 → nest 前缀」表
//! 展开成运行时绝对路径。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖或
//! 在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ── 连接 / 端点 ─────────────────────────────────────────────
    ("/connections", "connection"),
    ("/endpoints", "connection"),
    ("/erp/connections", "connection"),
    ("/external-erp/connections", "connection"),
    // `/external-erp` 根（connections 列表所在的 "/" 子路由）
    ("/external-erp", "connection"),
    // ── 映射 / 转换规则 ─────────────────────────────────────────
    ("/erp/mappings", "mapping"),
    ("/conversion-rules", "mapping"),
    ("/rules", "mapping"),
    ("/external-erp/mappings", "mapping"),
    ("/external-erp/preview", "mapping"),
    // ── 事件 ────────────────────────────────────────────────────
    ("/events", "event"),
    // ── 通用同步（任务 / 日志 / 统计 / 触发） ────────────────────
    ("/sync", "sync"),
    ("/sync-logs", "sync"),
    ("/sync-stats", "sync"),
    ("/sync-statistics", "sync"),
    ("/sync-status", "sync"),
    ("/export", "sync"),
    ("/external-erp/sync", "sync"),
    ("/external-erp/sync-logs", "sync"),
    ("/external-erp/sync-statistics", "sync"),
    ("/external-erp/sync-status", "sync"),
    ("/external-erp/export", "sync"),
    // ── 专项同步 ────────────────────────────────────────────────
    ("/lims-qms", "lims_qms_sync"),
    ("/mes-erp", "mes_erp_sync"),
    ("/mes-qms", "mes_qms_sync"),
    ("/wms-scm", "wms_scm_sync"),
    // ── 看板 ────────────────────────────────────────────────────
    ("/stats", "dashboard"),
];

/// 不参与子域写门判定的前缀：public 路由、OpenAPI、内部端点、插件信息。
pub const EXEMPT_PREFIXES: &[&str] = &[
    "/",
    "/health",
    "/metrics",
    "/api-docs",
    "/api/internal",
    "/api/plugins",
];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;

    /// 文件 → 它在装配点被 nest 的前缀。
    /// routes.rs 是唯一装配点；external_erp.rs 以 `.nest("/external-erp", ...)`
    /// 挂入，plugin.rs 的端点直接挂在 `/api/plugins` 下。
    fn base_prefix(file: &str) -> &'static str {
        match file {
            "external_erp.rs" => "/external-erp",
            "plugin.rs" => "/api/plugins",
            _ => "",
        }
    }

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

    /// 收集 `let NAME = <Router 表达式>;`，用于展开 `.nest("prefix", NAME)`。
    /// axum 的 nest 第二个参数常是局部变量（同一装配函数内定义），静态扫描
    /// 必须先把变量体取出来，否则变量内的路由会被错记到父级前缀上。
    fn collect_lets(src: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut idx = 0usize;
        while let Some(pos) = src[idx..].find("let ") {
            let start = idx + pos;
            let eq = match src[start..].find('=') {
                Some(e) => start + e,
                None => break,
            };
            let name: String = src[start + 4..eq]
                .trim()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                // 表达式起点：'=' 之后第一个 '{'（如 `let r = Router::new()...`）
                let body_start = eq + 1;
                let end = match src[body_start..].find(';') {
                    Some(e) => body_start + e,
                    None => src.len(),
                };
                out.push((name, src[body_start..end].to_string()));
                idx = end;
            } else {
                idx = eq + 1;
            }
        }
        out
    }

    fn walk(src: &str, prefix: &str, lets: &[(String, String)], out: &mut Vec<String>) {
        let mut idx = 0usize;
        while idx < src.len() {
            let rest = &src[idx..];
            let nest_pos = rest.find(".nest(");
            let route_pos = rest.find(".route(");
            let (pos, is_nest) = match (nest_pos, route_pos) {
                (Some(n), Some(r)) if n < r => (n, true),
                (Some(_), Some(r)) => (r, false),
                (Some(n), None) => (n, true),
                (None, Some(r)) => (r, false),
                (None, None) => return,
            };
            let open = idx + pos + if is_nest { 5 } else { 6 };
            let close = match_paren(src, open);
            let call = &src[open..=close];
            if is_nest {
                if let Some(q1) = call.find('"') {
                    if let Some(q2) = call[q1 + 1..].find('"') {
                        let nest_prefix = &call[q1 + 1..q1 + 1 + q2];
                        let after = q1 + 1 + q2 + 1;
                        let arg = call[after..].trim().trim_end_matches(')').trim();
                        let child = format!("{prefix}{nest_prefix}");
                        if arg.starts_with(char::is_alphabetic) && !arg.contains("::") {
                            // 变量 nest：用 let 表里的表达式展开
                            if let Some((_, body)) = lets.iter().find(|(n, _)| n == arg) {
                                walk(body, &child, lets, out);
                            }
                        } else {
                            walk(&call[after..], &child, lets, out);
                        }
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

    /// 这一行是否 `#[cfg(test)]` 一族（含 `#[cfg(all(test, …))]`）。
    fn is_test_cfg_line(line: &str) -> bool {
        let head = line.trim();
        head.starts_with("#[cfg(test)]") || head.starts_with("#[cfg(all(test")
    }

    /// 剥掉行首 `#[cfg(…)]` 属性本体，返回同一行剩下的内容（`]` 也一并剥掉）。
    fn strip_cfg_attr(line: &str) -> &str {
        let head = line.trim();
        let mut depth = 0usize;
        for (offset, ch) in head.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let rest = head[offset + 1..].trim();
                        return match rest.strip_prefix(']') {
                            Some(after) => after.trim(),
                            None => rest,
                        };
                    }
                }
                _ => {}
            }
        }
        ""
    }

    /// `mod` 项（`mod tests {` / `mod tests;` / `pub(crate) mod x;`）。
    fn is_mod_item(line: &str) -> bool {
        let mut rest = line.trim();
        if let Some(after_pub) = rest.strip_prefix("pub") {
            rest = after_pub.trim();
            if let Some(after_paren) = rest.strip_prefix('(') {
                match after_paren.find(')') {
                    Some(close) => rest = after_paren[close + 1..].trim(),
                    None => return false,
                }
            }
        }
        rest == "mod" || rest.starts_with("mod ") || rest.starts_with("mod{")
    }

    /// 第一个「修饰 `mod` 项」的 `#[cfg(test)]` 属性的起始偏移。
    ///
    /// 判据刻意收紧到「属性确实在修饰模块声明」，而不是「这一行恰好写着
    /// `#[cfg(test)]`」：后者会把条件编译的 `use` / 常量 / 内联夹具当成测试模块起点，
    /// 从而把后面**真实**的路由装配整段丢掉，而棘轮永远不会红。
    /// 1. 属性行是 `#[cfg(test)]` 或 `#[cfg(all(test, …))]`；
    /// 2. 属性行之后最多看 4 行，允许夹空行、`//` 注释与其它属性（`#[allow(...)]`）；
    /// 3. 第一条有效行必须是 `mod` 项；
    /// 4. 同一行内联写的 `#[cfg(test)] mod tests {` 同样命中。
    fn test_module_start(src: &str) -> Option<usize> {
        let mut lines: Vec<(usize, &str)> = Vec::new();
        let mut offset = 0usize;
        for line in src.split_inclusive('\n') {
            lines.push((offset, line));
            offset += line.len();
        }
        for (index, (start, line)) in lines.iter().enumerate() {
            if !is_test_cfg_line(line) {
                continue;
            }
            let tail = strip_cfg_attr(line);
            if !tail.is_empty() {
                if is_mod_item(tail) {
                    return Some(*start);
                }
                continue;
            }
            let mut guarded_mod = false;
            for (_, follow) in lines.iter().skip(index + 1).take(4) {
                let text = follow.trim();
                if text.is_empty() || text.starts_with("//") || text.starts_with("#[") {
                    continue;
                }
                guarded_mod = is_mod_item(text);
                break;
            }
            if guarded_mod {
                return Some(*start);
            }
        }
        None
    }

    /// 去掉 `#[cfg(test)]` 测试模块及其后的全部内容。
    ///
    /// 测试里的 axum 桩服务同样会 `.route("/...")`，那不是本服务的路由：`qms_lims_ehs.rs`
    /// 的 mock EHS 注册了 `/api/ehs/api/internal/ehs/{alerts,hazards}/integration`，
    /// 被 [`walk`] 当成真实路由后 `every_route_maps_to_a_scope` 恒红
    /// （#1719 的 run 49167986741）。路由装配点都在测试模块之前，所以截到
    /// [`test_module_start`] 命中的那个属性处即止。
    fn strip_test_modules(src: &str) -> &str {
        match test_module_start(src) {
            Some(offset) => &src[..offset],
            None => src,
        }
    }

    /// `src/*.rs` 逐个读出（跳过本文件），返回 (文件名, 原文)。
    fn source_files() -> Vec<(String, String)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        for entry in fs::read_dir(&root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "scopes.rs" {
                continue;
            }
            out.push((name.to_string(), fs::read_to_string(&path).unwrap()));
        }
        out
    }

    fn all_route_paths() -> Vec<String> {
        let mut out = Vec::new();
        for (name, raw) in source_files() {
            let src = strip_test_modules(&raw);
            let lets = collect_lets(src);
            walk(src, base_prefix(&name), &lets, &mut out);
        }
        out
    }

    /// 截断判据的自证：只认「修饰 `mod` 的 `#[cfg(test)]`」。
    #[test]
    fn strip_test_modules_only_truncates_test_mods() {
        let cases: &[(&str, bool)] = &[
            ("fn a() {}\n#[cfg(test)]\nmod tests {\n}\n", true),
            ("fn a() {}\n#[cfg(test)] mod tests { }\n", true),
            (
                "fn a() {}\n#[cfg(test)]\n#[allow(clippy::unwrap_used)]\nmod tests {\n}\n",
                true,
            ),
            (
                "fn a() {}\n#[cfg(all(test, feature = \"pg\"))]\nmod pg_tests;\n",
                true,
            ),
            ("fn a() {}\n#[cfg(test)]\nuse std::fs;\nfn b() {}\n", false),
            (
                "fn a() {}\n#[cfg(all(test, feature = \"pg\"))]\nconst DSN: &str = \"pg://\";\n",
                false,
            ),
            ("fn a() {}\nconst CFG: &str = \"#[cfg(test)]\";\n", false),
            ("fn a() {}\n#[cfg(not(test))]\nmod prod {\n}\n", false),
        ];
        for (src, expect) in cases {
            assert_eq!(
                test_module_start(src).is_some(),
                *expect,
                "截断判据判错：{src:?}"
            );
        }
    }

    /// 不变式：截断只允许丢掉「测试模块及其之后的尾巴」。尾巴里若还有 `.nest(`，
    /// 说明真实装配点被丢进了测试模块之后，路由会被静默漏扫，棘轮却永远绿。
    #[test]
    fn truncation_never_cuts_route_assembly() {
        let mut offenders = Vec::new();
        for (name, raw) in source_files() {
            let kept = strip_test_modules(&raw);
            let dropped = &raw[kept.len()..];
            let nests = dropped.matches(".nest(").count();
            if nests > 0 {
                offenders.push(format!("{name}（尾巴内 {nests} 处 .nest(）"));
            }
        }
        assert!(
            offenders.is_empty(),
            "截断把装配点丢进了测试模块之后：{offenders:?}；请改截断点或把装配点前置"
        );
    }

    #[test]
    fn every_route_maps_to_a_scope() {
        let paths = all_route_paths();
        assert!(!paths.is_empty(), "未扫到任何路由，检查扫描路径");
        assert!(
            paths.iter().any(|p| p.starts_with("/external-erp/")),
            "external_erp 的 nest 前缀未展开"
        );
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
            "以下 integration 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(
            pick("/external-erp/connections/3/toggle"),
            Some("connection")
        );
        assert_eq!(pick("/external-erp/mappings/erp/batch"), Some("mapping"));
        assert_eq!(pick("/external-erp/sync-logs"), Some("sync"));
        assert_eq!(pick("/sync/trigger/scm-to-wms"), Some("sync"));
        assert_eq!(pick("/sync-statistics"), Some("sync"));
        assert_eq!(pick("/mes-qms/7/retry"), Some("mes_qms_sync"));
        assert_eq!(pick("/connections"), Some("connection"));
        assert_eq!(pick("/connectionsx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
