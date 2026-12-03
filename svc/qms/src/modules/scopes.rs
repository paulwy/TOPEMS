//! qms 子域写门映射（B2-1b 资源级精修）。
//!
//! 现状：`require_module_write("qms")` 只要求「模块内任一写码」，因此持
//! `qms:standard:update` 的人也能改 spc 图表、告警规则、质检任务。
//! 本表把 qms 的 159 条业务路由按**路径前缀**归到资源域，写门按域判码：
//! `<module>:<scope>:write|create|update|delete|approve`，`qms:admin` 始终放行。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：
//! - 每条 `.route("...")` 路径必须能被某个前缀匹配（等于前缀或以 `前缀/` 开头），
//!   或者其首段在 [`EXEMPT_PREFIXES`] 内（内部/插件端点走 auth 白名单）；
//! - 匹配按最长前缀，`/quality-tasks/today-pass-rate` 属 dashboard 统计，
//!   不能落到 quality_task 域。

/// 路径前缀 → 资源域（权限码中段）。顺序无关，匹配按前缀长度取最长。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // dashboard 域：总览统计 + 质量看板 + 告警规则/消息（qms:dashboard）
    ("/quality-tasks/today-pass-rate", "dashboard"),
    ("/quality-dashboard", "dashboard"),
    ("/alert-messages", "dashboard"),
    ("/alert-rules", "dashboard"),
    ("/dashboard", "dashboard"),
    // 质量任务（qms:quality_task）
    ("/quality-tasks", "quality_task"),
    // 缺陷/问题（qms:defect）
    ("/defect-records", "defect"),
    ("/issues", "defect"),
    // APQP / 审计 / 纠正措施 / 8D / FMEA / SPC / 标准 / 质量成本
    ("/apqp", "apqp"),
    ("/audit-findings", "audit"),
    ("/audit-plans", "audit"),
    ("/audit-tasks", "audit"),
    ("/actions", "action"),
    ("/eightd", "eightd"),
    ("/fmea-items", "fmea"),
    ("/fmea", "fmea"),
    // 检验（qms:inspection）与质检执行（qms:quality_control）
    ("/inspection-items", "inspection"),
    ("/inspection-plans", "inspection"),
    ("/sampling-plans", "inspection"),
    ("/checks", "quality_control"),
    ("/quality-costs", "quality_cost"),
    ("/spc", "spc"),
    ("/standards", "standard"),
    // 数据同步（qms:sync）
    ("/sync-records", "sync"),
    ("/sync", "sync"),
];

/// 不参与子域写门判定的前缀：插件信息/健康（GET）与 `/api/internal` 接收端点
/// （已在 auth 白名单，按服务身份鉴权）。
pub const EXEMPT_PREFIXES: &[&str] = &["/api"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};

    /// 全部 qms 路由源文件，用于静态提取 `.route("...")` 路径。
    const ROUTE_SOURCES: &[(&str, &str)] = &[
        ("apqp", include_str!("apqp.rs")),
        ("audit", include_str!("audit.rs")),
        ("corrective_action", include_str!("corrective_action.rs")),
        ("dashboard", include_str!("dashboard.rs")),
        ("data_sync", include_str!("data_sync.rs")),
        ("eight_d", include_str!("eight_d.rs")),
        ("fmea", include_str!("fmea.rs")),
        (
            "inspection_standard",
            include_str!("inspection_standard.rs"),
        ),
        ("integration", include_str!("integration.rs")),
        ("quality_cost", include_str!("quality_cost.rs")),
        ("quality_dashboard", include_str!("quality_dashboard.rs")),
        ("quality_inspection", include_str!("quality_inspection.rs")),
        ("quality_issue", include_str!("quality_issue.rs")),
        ("quality_standard", include_str!("quality_standard.rs")),
        ("quality_task", include_str!("quality_task.rs")),
        ("qms_plugin", include_str!("qms_plugin.rs")),
        ("spc", include_str!("spc.rs")),
    ];

    /// 提取 `src` 中所有 `.route("<path>", ...)` 的路径。
    fn route_paths(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(idx) = rest.find(".route(") {
            rest = &rest[idx + ".route(".len()..];
            let Some(q1) = rest.find('"') else { break };
            let after = &rest[q1 + 1..];
            let Some(q2) = after.find('"') else { break };
            out.push(after[..q2].to_string());
        }
        out
    }

    fn matches_prefix(path: &str, prefix: &str) -> bool {
        path == prefix
            || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
    }

    /// 棘轮：任何新增路由都必须归到某个子域，否则会被静默退回模块级写门。
    #[test]
    fn every_route_maps_to_a_scope() {
        let mut unmapped = Vec::new();
        for (file, src) in ROUTE_SOURCES {
            for path in route_paths(src) {
                if EXEMPT_PREFIXES.iter().any(|p| matches_prefix(&path, p)) {
                    continue;
                }
                let ok = WRITE_SCOPES.iter().any(|(p, _)| matches_prefix(&path, p));
                if !ok {
                    unmapped.push(format!("{file}: {path}"));
                }
            }
        }
        assert!(
            unmapped.is_empty(),
            "以下 qms 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    /// 最长前缀优先：今天的通过率统计属 dashboard，不能落进 quality_task 域。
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
        assert_eq!(pick("/quality-tasks/today-pass-rate"), Some("dashboard"));
        assert_eq!(pick("/quality-tasks"), Some("quality_task"));
        assert_eq!(pick("/quality-tasks/abc/status"), Some("quality_task"));
        assert_eq!(pick("/quality-costs/12"), Some("quality_cost"));
        assert_eq!(pick("/unknown/x"), None);
    }
}
