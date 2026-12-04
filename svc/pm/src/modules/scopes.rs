//! pm 子域写门映射（B2-1b pm 前置项：二级段匹配能力已就绪，门未切）。
//!
//! **状态：映射与棘轮先行，main.rs 仍挂 `require_module_write("pm")`。**
//! 原因见排期表「B2-1b pm 前置项」：pm 的写端点 28/35 落在 `/projects/{id}/...`
//! 资源树里，必须靠整段通配（`/projects/*/tasks`）才能切开；同时码字典只覆盖
//! project / contract / report / resource / task / template / dashboard 七个域，
//! 其余二级段（risks / budgets / expenses / members / milestones / phases /
//! acceptance / documents / quality-checks / defects / settlements / notifications）
//! 无码，切门前必须补码，否则会把 pm_manager 的写能力砍掉。
//!
//! 当前映射对无码二级段统一兜底到 `project` 域（pm_manager 持 project 全动作码），
//! 保证「一旦切换，零削减」；补码批次再把它们拆成独立域。

/// 路径模式 → 资源域。支持整段通配 `*`（见 shared-auth `write_scope_for_path`）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ---- 项目资源树二级段（段数多的先匹配，顺序无关但保持可读）----
    ("/projects/milestones/timeline", "project"),
    ("/projects/kanban-board", "dashboard"),
    ("/projects/*/contracts", "contract"),
    ("/projects/*/tasks", "task"),
    ("/projects/*/reports", "report"),
    ("/projects/*/resources", "resource"),
    ("/projects/*/dashboard", "dashboard"),
    ("/projects/*/gantt", "project"),
    ("/projects/*/risks", "project"),
    ("/projects/*/budgets", "project"),
    ("/projects/*/expenses", "project"),
    ("/projects/*/benefits", "project"),
    ("/projects/*/members", "project"),
    ("/projects/*/milestones", "project"),
    ("/projects/*/phases", "project"),
    ("/projects/*/approval", "project"),
    ("/projects/*/settlements", "project"),
    ("/projects/*/acceptance-plans", "project"),
    ("/projects/*/acceptance-records", "project"),
    ("/projects/*/quality-checks", "project"),
    ("/projects/*/defects", "project"),
    ("/projects/*/documents", "project"),
    ("/projects/*/folders", "project"),
    ("/projects/*/notifications", "project"),
    ("/projects/*/notification-settings", "project"),
    ("/projects", "project"),
    // ---- 顶层资源 ----
    ("/contracts", "contract"),
    ("/contract-templates", "template"),
    ("/budgets", "project"),
    ("/settlements", "project"),
    ("/settlement-items", "project"),
    ("/acceptance-plans", "project"),
    ("/acceptance-items", "project"),
    ("/acceptance-records", "project"),
    ("/documents", "project"),
    ("/folders", "project"),
    ("/risks", "project"),
    ("/quality-checks", "project"),
    ("/defects", "project"),
    ("/tasks", "task"),
    ("/report-templates", "template"),
    ("/reports", "report"),
    ("/project-types", "project"),
    ("/notification-settings", "project"),
    ("/notification-types", "project"),
    ("/service-integrations", "project"),
    // ---- 统计/分析归 dashboard ----
    ("/statistics", "dashboard"),
    ("/analytics", "dashboard"),
];

/// 插件信息与健康检查走 public 路由。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;

    /// 与 shared-auth `write_scope_for_path` 同口径：段数多者优先，`*` 吃掉任意单段，
    /// 路径可以比模式更长。
    fn pick(path: &str) -> Option<&'static str> {
        let mut best: Option<(&'static str, usize)> = None;
        for &(pattern, scope) in WRITE_SCOPES {
            let score = if pattern.contains('*') {
                let mut ps = pattern.split('/');
                let mut xs = path.split('/');
                let mut ok = true;
                for p in ps.by_ref() {
                    match xs.next() {
                        Some(x) if p == "*" || p == x => {}
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                ok.then_some(pattern.split('/').count() * 1_000_000 + pattern.len())
            } else if path == pattern
                || (path.starts_with(pattern) && path.as_bytes().get(pattern.len()) == Some(&b'/'))
            {
                Some(pattern.split('/').count() * 1_000_000 + pattern.len())
            } else {
                None
            };
            if let Some(s) = score {
                if best.is_none_or(|(_, b)| s > b) {
                    best = Some((scope, s));
                }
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

    #[test]
    fn every_route_maps_to_a_scope() {
        let mut unmapped = Vec::new();
        for path in all_route_paths() {
            if EXEMPT_PREFIXES.iter().any(|p| {
                path == *p || (path.starts_with(p) && path.as_bytes().get(p.len()) == Some(&b'/'))
            }) {
                continue;
            }
            // 路由里的 `{id}` 占位按 `*` 处理后再匹配
            let normalized: String = {
                let mut s = String::new();
                let mut depth = 0;
                for ch in path.chars() {
                    match ch {
                        '{' => depth += 1,
                        '}' => depth = 0,
                        _ if depth > 0 => {}
                        _ => s.push(ch),
                    }
                }
                s.replace("//", "/*/")
            };
            if pick(&normalized).is_none() && pick(&path).is_none() {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 pm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn nested_resources_split_correctly() {
        assert_eq!(pick("/projects/9"), Some("project"));
        assert_eq!(pick("/projects/9/tasks"), Some("task"));
        assert_eq!(pick("/projects/9/tasks/3"), Some("task"));
        assert_eq!(pick("/projects/9/contracts/2"), Some("contract"));
        assert_eq!(pick("/projects/9/risks"), Some("project"));
        assert_eq!(pick("/projects/kanban-board"), Some("dashboard"));
        assert_eq!(pick("/projects/milestones/timeline"), Some("project"));
        assert_eq!(pick("/contracts/5"), Some("contract"));
        assert_eq!(pick("/report-templates/2"), Some("template"));
        assert_eq!(pick("/tasks"), Some("task"));
        assert_eq!(pick("/unknown"), None);
    }
}
