//! rd 子域写门映射（B2-1b：研发管理域）。
//!
//! 切门前写门是 `require_module_write("rd")`——只认 `rd:admin`，57 条细码里
//! formula 走了一条侧门（`require_permission("rd:formula:write")`），其余全部沉睡。
//! 89 条路由中 6 个域有写端点却完全没有码：ai（`/ai/analyses`、`/ai/chat`）、
//! change（`/change-orders`、`/change-requests`）、members、patents、phases、
//! research-costs；`/audit-logs` 只有读，但也没有码。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`。
//!
//! `/entities/{type}` 是 RBAC 通用实体接口，归 `project` 域——它操作的对象就是
//! 项目内的实体，不单开域名；`/batch-trace` 是批次追溯，归 `formula`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 研发项目
    ("/projects", "project"),
    ("/entities", "project"),
    ("/members", "member"),
    ("/phases", "phase"),
    ("/milestones", "milestone"),
    // 配方 / 试验 / 物料
    ("/formulas", "formula"),
    ("/batch-trace", "formula"),
    ("/experiments", "experiment"),
    ("/material-tests", "material"),
    // 变更
    ("/change-orders", "change"),
    ("/change-requests", "change"),
    // 成果与知识产权
    ("/patents", "patent"),
    ("/documents", "doc"),
    // 成本与交付
    ("/research-costs", "research_cost"),
    ("/builds", "build"),
    ("/deploys", "deploy"),
    ("/bugs", "bug"),
    ("/tests", "test"),
    // AI 与审计
    ("/ai", "ai"),
    ("/audit-logs", "audit"),
    // 只读统计（写门对 GET 放行）
    ("/reports", "report"),
    ("/statistics", "dashboard"),
    ("/metrics", "dashboard"),
    ("/settings", "settings"),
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
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for entry in fs::read_dir(&d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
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
        }
        out
    }

    fn head_of(path: &str) -> String {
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
        let seg: Vec<&str> = out.split('/').filter(|s| !s.is_empty()).collect();
        match seg.first() {
            Some(s) => format!("/{s}"),
            None => "/".to_string(),
        }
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
            if pick(&head_of(&path)).is_none() {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 rd 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins_and_boundary_respected() {
        assert_eq!(pick("/projects/1"), Some("project"));
        assert_eq!(pick("/projects/import"), Some("project"));
        assert_eq!(pick("/members/project"), Some("member"));
        assert_eq!(pick("/formulas/2"), Some("formula"));
        assert_eq!(pick("/batch-trace/9"), Some("formula"));
        assert_eq!(pick("/ai/chat"), Some("ai"));
        assert_eq!(pick("/audit-logs/export"), Some("audit"));
        assert_eq!(pick("/research-costs/statistics"), Some("research_cost"));
        assert_eq!(pick("/change-requests/3"), Some("change"));
        assert_eq!(pick("/unknown"), None);
    }
}
