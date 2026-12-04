//! pdm 子域写门映射（B2-1b：产品数据管理域）。
//!
//! 切门前写门是 `require_module_write("pdm")`——只认 `pdm:admin`，59 条细码在
//! 运行期从未被调用。71 条路由里 6 个域只有 read 或完全无码：
//! `drawings` 只有 read 却有 POST/PUT/DELETE，`configurations` / `settings` /
//! `workflows` / `workflow-instances` / `/import` 完全没有码。
//!
//! 注意「业务分段」与「码域」不是一一对应：生产批次/配方/工艺/工序分别归
//! batch/formula/process/step 域，`bom-compare`、`bom-items`、`bom-versions`
//! 三个二级段统一归 bom 域。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // BOM 三视图
    ("/bom-compare", "bom"),
    ("/bom-items", "bom"),
    ("/bom-versions", "bom"),
    // 工程变更
    ("/change-notices", "change"),
    // 产品与物料
    ("/products", "product"),
    ("/materials", "material"),
    ("/configurations", "configuration"),
    // 文档 / 图纸
    ("/documents", "document"),
    ("/drawings", "drawing"),
    // 生产准备
    ("/production-batches", "batch"),
    ("/production-formulas", "formula"),
    ("/production-processes", "process"),
    ("/production-steps", "step"),
    ("/production-statistics", "stats"),
    // 版本与项目
    ("/versions", "version"),
    ("/projects", "project"),
    // 流程
    ("/workflow-instances", "workflow_instance"),
    ("/workflows", "workflow"),
    // 导入与配置
    ("/import", "import"),
    ("/settings", "settings"),
    // 统计 / 看板（只读，写门对 GET 放行）
    ("/statistics", "stats"),
    ("/metrics", "stats"),
    ("/dashboard", "dashboard"),
];

/// 首页、插件信息与健康检查走 public 路由。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/api", "/health"];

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
            let hit = if pattern == "/" {
                path == "/"
            } else {
                path == pattern
                    || (path.starts_with(pattern)
                        && path.as_bytes().get(pattern.len()) == Some(&b'/'))
            };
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
                if *p == "/" {
                    path == "/"
                } else {
                    path == *p
                        || (path.starts_with(p) && path.as_bytes().get(p.len()) == Some(&b'/'))
                }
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
            "以下 pdm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins_and_boundary_respected() {
        assert_eq!(pick("/products"), Some("product"));
        assert_eq!(pick("/products/7"), Some("product"));
        assert_eq!(pick("/bom-items/3"), Some("bom"));
        assert_eq!(pick("/bom-compare"), Some("bom"));
        assert_eq!(pick("/production-batches/2"), Some("batch"));
        assert_eq!(pick("/production-formulas"), Some("formula"));
        assert_eq!(pick("/drawings/1"), Some("drawing"));
        assert_eq!(pick("/workflow-instances"), Some("workflow_instance"));
        assert_eq!(pick("/workflows"), Some("workflow"));
        assert_eq!(pick("/metrics"), Some("stats"));
        assert_eq!(pick("/unknown"), None);
    }
}
