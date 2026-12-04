//! tms 子域写门映射（B2-1b：运输管理域）。
//!
//! 切门前写门是 `require_module_write("tms")`——只认 `tms:admin`，细码从未被调用；
//! 21 条 tms 码里 shipment 只有 read，assignments / freight 两段完全没有码，
//! 而 `/shipments` 有 7 个 POST、`/assignments/plan` 与 `/freight/quote` 各 1 个。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 主数据
    ("/vehicles", "vehicle"),
    ("/carriers", "carrier"),
    ("/drivers", "driver"),
    // 运输执行
    ("/routes", "route"),
    ("/shipments", "shipment"),
    ("/assignments", "assignment"),
    ("/freight", "freight"),
    // 只读分析（写门对 GET 放行，此处仍登记以保证全覆盖）
    ("/analytics", "analytics"),
    ("/dashboard", "dashboard"),
];

/// 插件信息与健康检查走 public 路由。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;

    /// 与 shared-auth `require_scope_write` 同口径：最长前缀优先，边界必须是 `/`。
    fn pick(path: &str) -> Option<&'static str> {
        let mut best: Option<(&'static str, usize)> = None;
        for &(pattern, scope) in WRITE_SCOPES {
            let hit = path == pattern
                || (path.starts_with(pattern) && path.as_bytes().get(pattern.len()) == Some(&b'/'));
            if hit && best.is_none_or(|(_, b)| pattern.len() > b) {
                best = Some((scope, pattern.len()));
            }
        }
        best.map(|(s, _)| s)
    }

    fn all_route_paths() -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/modules");
        let mut out = Vec::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("scopes.rs") {
                continue;
            }
            let src = fs::read_to_string(&path).unwrap();
            let mut rest = src.as_str();
            while let Some(idx) = rest.find(".route(") {
                rest = &rest[idx + ".route(".len()..];
                let Some(q1) = rest.find('"') else { break };
                let after = &rest[q1 + 1..];
                let Some(q2) = after.find('"') else { break };
                out.push(after[..q2].to_string());
            }
        }
        out
    }

    fn strip_placeholders(path: &str) -> String {
        let mut out = String::new();
        let mut depth = 0;
        for ch in path.chars() {
            match ch {
                '{' => depth += 1,
                '}' => depth = 0,
                _ if depth > 0 => {}
                _ => out.push(ch),
            }
        }
        out.split('/')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("/")
    }

    #[test]
    fn every_route_maps_to_a_scope() {
        let mut unmapped = Vec::new();
        for path in all_route_paths() {
            if EXEMPT_PREFIXES.iter().any(|p| {
                path == *p || (path.starts_with(p) && path.as_bytes().get(p.len()) == Some(&b'/'))
            }) {
                continue;
            }
            let stripped = strip_placeholders(&path);
            let segs: Vec<&str> = stripped.split('/').collect();
            let head = format!("/{}", segs.first().copied().unwrap_or(""));
            if pick(&head).is_none() {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 tms 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins_and_boundary_respected() {
        assert_eq!(pick("/vehicles"), Some("vehicle"));
        assert_eq!(pick("/vehicles/3"), Some("vehicle"));
        assert_eq!(pick("/vehicles/3/approve"), Some("vehicle"));
        assert_eq!(pick("/shipments"), Some("shipment"));
        assert_eq!(pick("/assignments/plan"), Some("assignment"));
        assert_eq!(pick("/freight/quote"), Some("freight"));
        assert_eq!(pick("/routes/optimize"), Some("route"));
        assert_eq!(pick("/unknown"), None);
    }
}
