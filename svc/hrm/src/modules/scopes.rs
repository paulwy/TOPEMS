//! hrm 子域写门映射（B2-1b：人力管理域）。
//!
//! 切门前写门是 `require_module_write("hrm")`——只认 `hrm:admin` / `hrm:write` /
//! `hrm:delete` 三个伞码，61 条细码里 18 个域齐备却全部沉睡。
//! 101 条路由的缺口集中在三类：
//!   ① 只有 read 却有写端点：attendance（POST/PUT/DELETE）、training_plans（POST/PUT/DELETE）
//!   ② 完全无码却有写端点：roles、settings、setup（初始化引导 5 个 POST）
//!   ③ 只有读且无需码：audit-logs
//!
//! 归并口径：招聘链（candidates / job-openings / interviews）统一归 `recruitment`；
//! 合同续签 `contract-renewals` 归 `contract`；薪酬的 details / items / runs / slips
//! 四个视图统一归 `payroll`；绩效 goals / reviews 归 `performance`。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 组织架构
    ("/companies", "company"),
    ("/departments", "department"),
    ("/positions", "position"),
    ("/employees", "employee"),
    ("/roles", "role"),
    // 考勤与假期
    ("/attendance", "attendance"),
    ("/leaves", "leave"),
    // 合同
    ("/contracts", "contract"),
    ("/contract-renewals", "contract"),
    // 薪酬
    ("/payroll-runs", "payroll"),
    ("/payroll-details", "payroll"),
    ("/payroll-items", "payroll"),
    ("/payroll-slips", "payroll"),
    ("/salary-adjustments", "salary_adjustment"),
    // 招聘链
    ("/job-openings", "recruitment"),
    ("/candidates", "recruitment"),
    ("/interviews", "recruitment"),
    // 绩效
    ("/performance-goals", "performance"),
    ("/performance-reviews", "performance"),
    // 培训
    ("/training-courses", "training"),
    ("/training-records", "training"),
    ("/training-plans", "training_plan"),
    // 系统与审计
    ("/setup", "setup"),
    ("/settings", "settings"),
    ("/audit-logs", "audit"),
    // 只读视图（写门对 GET 放行）
    ("/reports", "report"),
    ("/dashboard", "dashboard"),
    // 企业通讯录：员工/部门聚合只读视图（`GET /directory` 是唯一端点，无写侧），
    // 底层数据属 `employee` 域，对外也供 `GET /im/contacts/{user_id}` 复用。
    ("/directory", "employee"),
];

/// 插件信息与健康检查走 public 路由（`GET /plugins/info`、`GET /plugins/health`）。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health", "/plugins"];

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
            "以下 hrm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn merged_domains_split_correctly() {
        assert_eq!(pick("/employees/7"), Some("employee"));
        assert_eq!(pick("/candidates"), Some("recruitment"));
        assert_eq!(pick("/job-openings/2"), Some("recruitment"));
        assert_eq!(pick("/interviews/3"), Some("recruitment"));
        assert_eq!(pick("/contract-renewals/1"), Some("contract"));
        assert_eq!(pick("/payroll-runs/5"), Some("payroll"));
        assert_eq!(pick("/payroll-slips"), Some("payroll"));
        assert_eq!(pick("/salary-adjustments/2"), Some("salary_adjustment"));
        assert_eq!(pick("/training-plans/1"), Some("training_plan"));
        assert_eq!(pick("/training-courses"), Some("training"));
        assert_eq!(pick("/performance-goals"), Some("performance"));
        assert_eq!(pick("/roles/1"), Some("role"));
        assert_eq!(pick("/setup"), Some("setup"));
        assert_eq!(pick("/directory"), Some("employee"));
        assert_eq!(pick("/unknown"), None);
    }
}
