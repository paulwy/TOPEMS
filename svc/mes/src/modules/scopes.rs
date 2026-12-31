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
//!
//! 域名约束（同样由 [`tests`] 锁住）：域名会拼成 `mes:{域}:{写动作}` 去比对 `Claims`
//! 持有的权限串，因此必须是**小写蛇形**的合法权限码段；且除 [`READ_ONLY_SCOPES`]
//! 外，每个域必须在 `core_permissions` 种子里至少有一条写动作码，否则该域所有写端点
//! 对非 `mes:admin` 角色恒 403（`has_scope_write_permission` 只认
//! `write|create|update|delete|approve|disburse|repay`）。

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

/// 只读资源域：`core_permissions` 里只有 `<域>:read`，也没有写端点。
///
/// 写门只拦非 GET/HEAD/OPTIONS，所以这些域当前不会被 403 卡住；一旦给它们
/// 加了写端点，必须先补 `<域>:<写动作>` 权限码，再把域名从这里移除，
/// 否则写端点只能靠 `mes:admin` 或 `is_superuser` 放行。
pub const READ_ONLY_SCOPES: &[&str] = &["analytics", "dashboard", "audit"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, READ_ONLY_SCOPES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;
    use topems_shared_auth::middleware::permission::write_scope_for_path;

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
            // 丢弃整行注释：文档注释里常举例 `.route("/x", ...)`，会被误扫成
            // 未映射路由。行内尾注释保留（`.route("x") // 说明` 仍能取到路径）。
            let mut src = String::new();
            for line in fs::read_to_string(&path).unwrap().lines() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                src.push_str(line);
                src.push('\n');
            }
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
            // 用生产实现判定覆盖，避免测试自带一套匹配逻辑后与
            // `scope_pattern_score` 漂移（测试绿、线上匹配不到）。
            if write_scope_for_path(&path, WRITE_SCOPES).is_none() {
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
        // 直接调生产实现：这里是 `write_scope_for_path` 的端到端断言，
        // 不再用 `prefix.len()` 影子实现（生产评分是「段数优先、再比字面长度」）。
        let pick = |path: &str| write_scope_for_path(path, WRITE_SCOPES);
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

    /// 域名会被拼成 `mes:{域}:{动作}` 去比对权限串。出现大写、连字符或空串时
    /// `has_scope_write_permission` 永远匹配不到，该域写端点对非 `mes:admin`
    /// 角色恒 403，而路由棘轮仍是绿的——只能在这里拦。
    #[test]
    fn scope_names_are_valid_permission_segments() {
        let mut bad = Vec::new();
        for &(prefix, scope) in WRITE_SCOPES {
            let head_ok = scope.chars().next().is_some_and(|c| c.is_ascii_lowercase());
            let body_ok = scope
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !(head_ok && body_ok) {
                bad.push((prefix, scope));
            }
        }
        bad.sort();
        bad.dedup();
        assert!(
            bad.is_empty(),
            "WRITE_SCOPES 域名必须是权限码合法段（小写蛇形），否则写门恒 403：{bad:?}"
        );
    }

    /// 防扫描器退化成空转：路由条数掉到阈值以下，说明 `.route(` 写法变了
    /// （改成 `.nest(` / `.route_service(`）或扫描路径变了，上面的棘轮会静默失效。
    /// 2026-12-30 实测 217 条，阈值留余量。
    #[test]
    fn route_scan_covers_expected_volume() {
        const MIN_ROUTES: usize = 200;
        let paths = all_route_paths();
        assert!(
            paths.len() >= MIN_ROUTES,
            "只扫到 {} 条路由（阈值 {MIN_ROUTES}）：扫描器可能已不适配新的路由注册写法",
            paths.len()
        );
    }

    /// 除只读域外，每个域必须能在 `core_permissions` 种子里找到至少一条写动作码。
    /// 没有写动作码的域，`has_scope_write_permission` 只能靠 `mes:admin` 放行——
    /// 该域写端点对其它角色全部 403（第 63 项 capacity、第 64 项 aps 就是这类隐患）。
    #[test]
    fn writable_scopes_have_write_permission_codes() {
        const WRITE_ACTIONS: &[&str] = &["write", "create", "update", "delete", "approve"];
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../database/migrations");
        if !dir.is_dir() {
            eprintln!("跳过：未找到 {}（疑似稀疏检出）", dir.display());
            return;
        }
        let mut sql = String::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("sql") {
                continue;
            }
            if let Ok(body) = fs::read_to_string(&path) {
                sql.push_str(&body);
            }
        }
        let mut missing = Vec::new();
        for &(_, scope) in WRITE_SCOPES {
            if READ_ONLY_SCOPES.contains(&scope) {
                continue;
            }
            let has_write_code = WRITE_ACTIONS
                .iter()
                .any(|action| sql.contains(&format!("'mes:{scope}:{action}'")));
            if !has_write_code {
                missing.push(scope);
            }
        }
        missing.sort_unstable();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "以下资源域在 core_permissions 种子里没有任何写动作码，写端点对非 mes:admin 恒 403：{missing:?}"
        );
    }
}
