//! ticket 子域写门映射（B2-1b 第十五批）。
//!
//! 切门前 `require_module_write("ticket")` 只认「模块内任一写码」：持
//! `ticket:dashboard:read` 之外任一个写码（如 `ticket:ticket:create`）就能
//! 改 SLA 策略、删知识库文章、改自动化规则、删工单附件。
//!
//! 域划分口径（跟数据归属）：
//! - `/tickets/*` 全链（含 comments / activities / tags / attachments / batch-*）
//!   归 `ticket`：附件与标签是工单的从属物，不另造 attachment 域。
//! - `/ticket-tags` 是标签主数据 → 独立 `ticket_tag`。
//! - `/tickets/{id}/sla/*` 归 `ticket`（工单内 SLA 计算），`/sla-policies` 归 `sla`。
//! - `/workflows/automation-rules` 归 `automation`（与 `/automation-rules` 同一批规则）。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    ("/tickets", "ticket"),
    ("/ticket-tags", "ticket_tag"),
    ("/sla-policies", "sla"),
    ("/automation-rules", "automation"),
    ("/workflows/automation-rules", "automation"),
    ("/workflows", "workflow"),
    ("/knowledge-articles", "knowledge"),
    ("/feedbacks", "feedback"),
];

/// 不参与子域写门判定的前缀：public 路由与 OpenAPI 文档。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/api-docs"];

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
            // 排除自身：本文件的测试代码里有 `.route("` 字面量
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

    fn all_route_paths() -> Vec<String> {
        let mut out = Vec::new();
        collect_routes(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut out,
        );
        out
    }

    #[test]
    fn every_route_maps_to_a_scope() {
        let paths = all_route_paths();
        assert!(!paths.is_empty(), "未扫到任何路由，检查扫描路径");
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
            "以下 ticket 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/tickets/7/comments"), Some("ticket"));
        assert_eq!(pick("/tickets/7/attachments/3"), Some("ticket"));
        assert_eq!(pick("/tickets/batch-close"), Some("ticket"));
        assert_eq!(pick("/ticket-tags/priority"), Some("ticket_tag"));
        assert_eq!(pick("/sla-policies/7"), Some("sla"));
        assert_eq!(pick("/workflows/automation-rules"), Some("automation"));
        assert_eq!(pick("/workflows/7/transitions"), Some("workflow"));
        assert_eq!(pick("/ticketsx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
