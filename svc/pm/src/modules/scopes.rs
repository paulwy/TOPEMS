//! pm 子域写门映射（B2-1b：`/projects/{id}/...` 资源树 + 顶层资源域）。
//!
//! 与 qms / crm / scm / srm / wms 同构：每条 route 必须被映射，最长（段数最多）模式优先。
//! pm 的特殊点在于一半以上的资源挂在 `/projects/{id}/` 之下，必须靠整段通配
//! （`/projects/*/tasks`）表达；通配语义见 shared-auth `write_scope_for_path`。
//!
//! 码字典配套：`20261204180000_pm_scope_write_permissions.sql` 补齐 43 条域写码，
//! 覆盖 task / report / template / acceptance / budget / risk / settlement / expense /
//! benefit / member / phase / quality / defect / document / folder / notification /
//! service_integration。仍复用既有码的域：project、contract、resource、dashboard。

/// 路径模式 → 资源域。支持整段通配 `*`。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ---- 项目资源树二级段 ----
    ("/projects/milestones/timeline", "project"),
    ("/projects/kanban-board", "dashboard"),
    ("/projects/*/contracts", "contract"),
    ("/projects/*/tasks", "task"),
    ("/projects/*/reports", "report"),
    ("/projects/*/resources", "resource"),
    ("/projects/*/dashboard", "dashboard"),
    ("/projects/*/gantt", "project"),
    ("/projects/*/risks", "risk"),
    ("/projects/*/budgets", "budget"),
    ("/projects/*/expenses", "expense"),
    ("/projects/*/benefits", "benefit"),
    ("/projects/*/members", "member"),
    ("/projects/*/milestones", "project"),
    ("/projects/*/phases", "phase"),
    ("/projects/*/approval", "project"),
    ("/projects/*/settlements", "settlement"),
    ("/projects/*/acceptance-plans", "acceptance"),
    ("/projects/*/acceptance-records", "acceptance"),
    ("/projects/*/quality-checks", "quality"),
    ("/projects/*/defects", "defect"),
    ("/projects/*/documents", "document"),
    ("/projects/*/folders", "folder"),
    ("/projects/*/notifications", "notification"),
    ("/projects/*/notification-settings", "notification"),
    ("/projects", "project"),
    // ---- 顶层资源 ----
    ("/contracts", "contract"),
    ("/contract-templates", "template"),
    ("/budgets", "budget"),
    ("/settlements", "settlement"),
    ("/settlement-items", "settlement"),
    ("/acceptance-plans", "acceptance"),
    ("/acceptance-items", "acceptance"),
    ("/acceptance-records", "acceptance"),
    ("/documents", "document"),
    ("/folders", "folder"),
    ("/risks", "risk"),
    ("/quality-checks", "quality"),
    ("/defects", "defect"),
    ("/tasks", "task"),
    ("/report-templates", "template"),
    ("/reports", "report"),
    ("/project-types", "project"),
    ("/notification-settings", "notification"),
    ("/notification-types", "notification"),
    ("/service-integrations", "service_integration"),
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
                let mut xs = path.split('/');
                let mut ok = true;
                for p in pattern.split('/') {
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

    /// `/projects/{id}/tasks/{task_id}` → `/projects/*/tasks/*`
    fn collapse_placeholders(path: &str) -> String {
        let mut out = String::new();
        let mut in_brace = false;
        for ch in path.chars() {
            match ch {
                '{' => {
                    in_brace = true;
                    out.push('*');
                }
                '}' => in_brace = false,
                _ if in_brace => {}
                _ => out.push(ch),
            }
        }
        out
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
            let candidate = collapse_placeholders(&path);
            if pick(&candidate).is_none() && pick(&path).is_none() {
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
        assert_eq!(pick("/projects/9/risks"), Some("risk"));
        assert_eq!(pick("/projects/9/budgets/4"), Some("budget"));
        assert_eq!(pick("/projects/9/members"), Some("member"));
        assert_eq!(pick("/projects/9/quality-checks"), Some("quality"));
        assert_eq!(pick("/projects/9/defects/7"), Some("defect"));
        assert_eq!(
            pick("/projects/9/notification-settings"),
            Some("notification")
        );
        assert_eq!(pick("/projects/kanban-board"), Some("dashboard"));
        assert_eq!(pick("/projects/milestones/timeline"), Some("project"));
        assert_eq!(pick("/contracts/5"), Some("contract"));
        assert_eq!(pick("/report-templates/2"), Some("template"));
        assert_eq!(pick("/tasks"), Some("task"));
        assert_eq!(pick("/service-integrations/1"), Some("service_integration"));
        assert_eq!(pick("/unknown"), None);
    }
}
