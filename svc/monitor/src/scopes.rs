//! monitor 子域写门映射（B2-1b 第二十二批）。
//!
//! 切门前写门是 `require_module_write("monitor")`——只认「模块内任一写码」。
//! 18 条码里 alert / rule / log 各有 c/u/d，但：
//!   · threshold 只有 read + admin（阈值增删改全部落在 admin 上）
//!   · metric 只有 read（`/performance/export`、`/business-metrics` 的写端点无码）
//!   · `/slos`（SLO 定义与违规处置）与 `/settings`（监控设置）两个域完全没有码
//! 持 `monitor:alert:create` 就能改阈值、改 SLO、改全租户监控设置。
//!
//! 本映射把写门下沉到域。未命中映射时退回模块级门
//! （`has_module_write_permission`，即持任一 `monitor:` 写码），纯收紧。
//!
//! 域归属：`/templates`（告警通知模板）与 `/suppression`（告警抑制窗口）归 alert；
//! `/business-metrics`（KPI 采集与汇总）与 `/reports/performance` 归 metric；
//! `/reports/*` 只有性能报表一种，故直接归 metric 而非新建 report 域。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ── 告警（含通知模板与抑制窗口） ───────────────────────────
    ("/alerts", "alert"),
    ("/templates", "alert"),
    ("/suppression", "alert"),
    // ── 告警规则 ────────────────────────────────────────────────
    ("/rules", "rule"),
    // ── 阈值 ────────────────────────────────────────────────────
    ("/thresholds", "threshold"),
    // ── 指标与性能 ──────────────────────────────────────────────
    ("/metrics", "metric"),
    ("/performance", "metric"),
    ("/business-metrics", "metric"),
    ("/reports", "metric"),
    // ── SLO ─────────────────────────────────────────────────────
    ("/slos", "slo"),
    // ── 监控设置 ────────────────────────────────────────────────
    ("/settings", "settings"),
    // 基础设施健康总览（只读聚合）
    ("/infrastructure", "metric"),
];

/// 不参与子域写门判定的前缀：public 路由、健康检查、插件信息。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/plugins"];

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
                let candidate = &after[..q2];
                let looks_like_route = candidate.starts_with('/')
                    && !candidate.contains(' ')
                    && !candidate.contains('\n')
                    && !candidate.contains('\t');
                if looks_like_route {
                    out.push(candidate.to_string());
                }
            }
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
            "以下 monitor 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/alerts/7/acknowledge"), Some("alert"));
        assert_eq!(pick("/templates/3"), Some("alert"));
        assert_eq!(pick("/suppression"), Some("alert"));
        assert_eq!(pick("/rules/2/enable"), Some("rule"));
        assert_eq!(pick("/thresholds/evaluate"), Some("threshold"));
        assert_eq!(pick("/performance/export"), Some("metric"));
        assert_eq!(pick("/business-metrics/9"), Some("metric"));
        assert_eq!(pick("/slos/violations/1/resolve"), Some("slo"));
        assert_eq!(pick("/settings/alerting"), Some("settings"));
        assert_eq!(pick("/alertsx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
