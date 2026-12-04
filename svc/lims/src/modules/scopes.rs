//! lims 子域写门映射（B2-1b 第十一批）。
//!
//! 切门前 `require_module_write("lims")` 只要求「模块内任一写码」，因此持
//! `lims:dashboard:read` 之外任何一个写码（如 `lims:barcode:create`）就能改
//! 检验记录、报告审批、仪器数据解析规则——跨域越权面很大。
//!
//! lims 的路由有两套形态，都在同一个 Router 内：
//! - 模块内路由（`modules::create_api_routes()`）：`/samples`、`/tasks`…
//! - 前端对齐路由（`main.rs` 直接 `.route`）：`/lims/samples`、`/lims/tasks`…
//!
//! 两套指向同一批 handler，必须映射到同一资源域，否则前端路径会退到模块级门。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 分析物主档（原无码）
    ("/analytes", "analyte"),
    // 条码 / RFID / 打印配置
    ("/barcodes", "barcode"),
    ("/rfid-tags", "barcode"),
    ("/print-config", "barcode"),
    // 仪器主档 / 校准 / 维护保养
    ("/instruments", "instrument"),
    ("/maintenance", "instrument"),
    ("/calibration-records", "instrument"),
    ("/calibration-schedules", "instrument"),
    ("/calibrations", "instrument"),
    // 仪器数据采集 / 解析规则（原无码）
    ("/instrument-data", "instrument_data"),
    ("/collection-tasks", "instrument_data"),
    ("/parse-rules", "instrument_data"),
    // 检验记录（原无码）
    ("/records", "record"),
    // 报告生成 / 审批（原无码）
    ("/reports", "report"),
    // 数据同步（原无码）
    ("/sync-records", "data_sync"),
    ("/sync", "data_sync"),
    // 样品
    ("/samples", "sample"),
    ("/lifecycle-stages", "sample"),
    // 检验任务
    ("/tasks", "task"),
    // 试剂
    ("/reagents", "reagent"),
    // 检验方法 / 方法分类 / 方法验证
    ("/test-methods", "test_method"),
    ("/method-categories", "test_method"),
    ("/method-validations", "test_method"),
    // 过程
    ("/processes", "process"),
    // 能力验证
    ("/pt-plans", "proficiency"),
    ("/pt-results", "proficiency"),
    ("/pt-evaluations", "proficiency"),
    ("/pt-corrective-actions", "proficiency"),
    ("/pt-samples", "proficiency"),
    // 不确定度
    ("/uncertainty", "uncertainty"),
    ("/uncertainty-projects", "uncertainty"),
    ("/uncertainty-components", "uncertainty"),
    ("/uncertainty-sources", "uncertainty"),
    // 看板 / 统计
    ("/dashboard", "dashboard"),
    ("/statistics", "dashboard"),
    // 审计
    ("/audit-logs", "audit"),
    // ---- 前端对齐路由（/lims 前缀）----
    ("/lims/samples", "sample"),
    ("/lims/lifecycle-stages", "sample"),
    ("/lims/instruments", "instrument"),
    ("/lims/reagents", "reagent"),
    ("/lims/test-methods", "test_method"),
    ("/lims/method-categories", "test_method"),
    ("/lims/method-validations", "test_method"),
    ("/lims/tasks", "task"),
    ("/lims/sync-records", "data_sync"),
    ("/lims/sync", "data_sync"),
];

/// 不参与子域写门判定的前缀：
/// - `/`、`/health`、`/metrics`、`/api` 走 public 路由；
/// - `/api/internal` 由 auth_middleware 的 `X-Internal-Token` 共享密钥门认证
///   （未配置即 fail-closed），不适用用户态写码。运行时未命中映射会退回
///   `require_module_write("lims")`，与切门前行为完全一致。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/metrics", "/api"];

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

    /// 递归扫 `src/**`——lims 的 `/`、`/health` 写在 main.rs，只扫 modules 会漏。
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
            "以下 lims 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/samples/7"), Some("sample"));
        assert_eq!(pick("/lims/samples/7/stage/testing"), Some("sample"));
        assert_eq!(pick("/lims/test-methods/3"), Some("test_method"));
        assert_eq!(pick("/instrument-data/9/parse"), Some("instrument_data"));
        assert_eq!(pick("/instruments/9"), Some("instrument"));
        assert_eq!(pick("/sync-records/2/retry"), Some("data_sync"));
        assert_eq!(
            pick("/uncertainty-projects/4/combined"),
            Some("uncertainty")
        );
        assert_eq!(pick("/samplesx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
