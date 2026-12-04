//! ehs 子域写门映射（B2-1b 第十二批）。
//!
//! 切门前 `require_module_write("ehs")` 只认「模块内任一写码」。ehs 的细码
//! （55 条）此前只在 utoipa 注解里出现，handler 内没有任何 `check_permission`
//! 调用，因此持 `ehs:training:create` 的人可以改事故调查、危化品台账、环境许可。
//!
//! 域划分口径（跟数据归属，不跟 URL 分段）：
//! - `/issues`（隐患整改单）与 `/hazards`（风险源）都归 `hazard`——同属隐患治理。
//! - `/occupational-health/*` 归 `health`：与 `/health-monitor` 同属职业健康，
//!   `ehs:health:*` 已存在，不再造 `occupational_health` 碎片域。
//! - `/emergency-plans` 与 `/plans` 归 `plan`：同一套应急预案（`emergency_plan.rs`）。
//! - `/dicts` 归 `admin`：字典中心是基础数据维护，属管理操作，用 `ehs:admin` 门禁。
//! - `/sync-records`、`/sync` 归新建的 `data_sync`（EHS 与 QMS/LIMS 的对账同步）。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    ("/checks", "check"),
    ("/dicts", "admin"),
    ("/drills", "drill"),
    ("/emergency-plans", "plan"),
    ("/plans", "plan"),
    ("/environment", "environment"),
    ("/environmental-compliance", "compliance"),
    ("/hazardous-materials", "hazardous_material"),
    ("/hazards", "hazard"),
    ("/issues", "hazard"),
    ("/health-monitor", "health"),
    ("/incidents", "accident"),
    ("/accidents", "accident"),
    ("/occupational-disease", "occupational_disease"),
    ("/occupational-diseases", "occupational_disease"),
    ("/occupational-health", "health"),
    ("/sync-records", "data_sync"),
    ("/sync", "data_sync"),
    ("/training", "training"),
    ("/dashboard", "dashboard"),
];

/// 不参与子域写门判定的前缀：
/// - `/`、`/health`、`/metrics` 走 public 路由；
/// - `/api/internal` 由 auth_middleware 的 `X-Internal-Token` 共享密钥门认证
///   （未配置即 fail-closed），不适用用户态写码。运行时未命中映射会退回
///   `require_module_write("ehs")`，与切门前行为一致。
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
            "以下 ehs 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/incidents/7/close"), Some("accident"));
        assert_eq!(pick("/hazards/7/controls"), Some("hazard"));
        assert_eq!(pick("/issues/7/rectification/submit"), Some("hazard"));
        assert_eq!(
            pick("/environmental-compliance/permits/3"),
            Some("compliance")
        );
        assert_eq!(pick("/environment/monitors/3"), Some("environment"));
        assert_eq!(pick("/occupational-health/exam-plans/3"), Some("health"));
        assert_eq!(pick("/emergency-plans/3/versions"), Some("plan"));
        assert_eq!(pick("/sync-records/2/retry"), Some("data_sync"));
        assert_eq!(pick("/dicts/incident_type"), Some("admin"));
        assert_eq!(pick("/hazardsx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
