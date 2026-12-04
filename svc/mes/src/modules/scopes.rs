//! mes 子域写门映射（B2-1b 第十三批）。
//!
//! 切门前 `require_module_write("mes")` 只认「模块内任一写码」：持
//! `mes:team:create` 的人可以改生产订单、下发工单、审批质检、调 APS 排程。
//! mes 是最大的服务（208 条路由 / 122 个写端点），越权面也最大。
//!
//! 域划分口径（跟数据归属，不跟 URL 分段）：
//! - `/boms` 归 `material`：BOM 是物料清单，`mes:material:*` 已齐备，不另造 bom 域。
//! - `/inspections`、`/maintenances` 归 `equipment`：点检与保养属设备管理。
//! - `/forecasts` 与 `/demand-forecasts` 同归 `demand_forecast`（前者是 APS 兼容层读路径）。
//! - `/production/orders` 归 `production_order`；`/production-plans` 归 `production_schedule`。
//! - `/settings/{category}` 归 `module`：前端设置页用的就是 `mes:module:read`，只补 update。
//! - `/aps/*` 归新建 `aps`：排程执行（试算/校验/模拟）与 `aps_config`（配置）不同事。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 生产执行
    ("/orders", "production_order"),
    ("/production-lines", "production_line"),
    ("/production-plans", "production_schedule"),
    ("/production", "production_order"),
    ("/schedules", "production_schedule"),
    ("/records", "production_record"),
    ("/work-orders", "work_order"),
    ("/work-reports", "work_report"),
    ("/wips", "wip"),
    ("/teams", "team"),
    ("/workstations", "work_station"),
    // 基础主数据
    ("/workshops", "workshop"),
    ("/shifts", "shift"),
    ("/work-calendars", "work_calendar"),
    ("/settings", "module"),
    // 设备
    ("/equipment-oee", "oee"),
    ("/equipment", "equipment"),
    ("/inspections", "equipment"),
    ("/maintenances", "equipment"),
    // 物料
    ("/boms", "material"),
    ("/material-issues", "material_issue"),
    ("/material-plans", "material_plan"),
    ("/material-requirements", "material_requirement"),
    ("/material-returns", "material_return"),
    // 工艺
    ("/process-flows", "process_flow"),
    ("/process-routes", "process_route"),
    ("/processes", "production_process"),
    // 质量
    ("/quality", "quality"),
    ("/traceability", "traceability"),
    // 计划 / 预测 / 能力
    ("/demand-forecasts", "demand_forecast"),
    ("/forecasts", "demand_forecast"),
    ("/aps", "aps"),
    ("/capacities", "capacity"),
    // 异常 / 成本 / 能耗
    ("/anomaly", "anomaly"),
    ("/cost", "production_cost"),
    ("/energy", "energy"),
    // 看板 / 分析 / 审计
    ("/kanban", "kanban"),
    ("/analytics", "analytics"),
    ("/dashboard", "dashboard"),
    ("/audit-logs", "audit"),
];

/// 不参与子域写门判定的前缀：
/// - `/`、`/health`、`/metrics`、`/api` 走 public 路由；
/// - `/ws` 是 WebSocket 看板通道（`/ws/mes/dashboard`）；
/// - `/{*path}` 是 aps_compat 的 catch-all 兜底路由，不是真实资源路径。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/metrics", "/api", "/ws", "/{*path}"];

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
            "以下 mes 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/orders/7/start"), Some("production_order"));
        assert_eq!(pick("/production/orders"), Some("production_order"));
        assert_eq!(pick("/production-lines/3"), Some("production_line"));
        assert_eq!(
            pick("/production-plans/3/submit"),
            Some("production_schedule")
        );
        assert_eq!(pick("/work-orders/3/pause"), Some("work_order"));
        assert_eq!(
            pick("/work-reports/3/approval/approve"),
            Some("work_report")
        );
        assert_eq!(pick("/equipment-oee/3"), Some("oee"));
        assert_eq!(pick("/equipment/3/maintenance"), Some("equipment"));
        assert_eq!(pick("/boms/3"), Some("material"));
        assert_eq!(pick("/material-plans/3/cancel"), Some("material_plan"));
        assert_eq!(pick("/process-flows/3/steps/reorder"), Some("process_flow"));
        assert_eq!(pick("/forecasts/3/adopt"), Some("demand_forecast"));
        assert_eq!(
            pick("/demand-forecasts/3/calculate"),
            Some("demand_forecast")
        );
        assert_eq!(pick("/settings/quality"), Some("module"));
        assert_eq!(pick("/ordersx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
