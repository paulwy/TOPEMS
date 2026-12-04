//! wms 子域写门映射（B2-1b 第三批之三）。
//!
//! **本服务与 scm 同病**：切门前只有 `require_module_access("wms")`，没有写门，
//! handler 内也无 `has_permission` 校验——任何持 `wms:read` 的身份都能建单、
//! 过账、盘点、发运。本次铺门是**纯收紧**（修提权缺口）。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`；
//! `/inventory-alerts` 与 `/inventory`、`/inventory-movements` 按最长前缀区分。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 入库 / 出库 / 移库 / 调拨
    ("/inbound-orders", "inbound"),
    ("/outbound-orders", "outbound"),
    ("/transfers", "transfer"),
    // 库位 / 批次 / 序列号 / 仓库
    ("/locations", "location"),
    ("/batches", "batch"),
    ("/serial-numbers", "serial_number"),
    ("/warehouses", "warehouse"),
    // 盘点 / 循环盘点 / 差异
    ("/stock-takes", "stocktake"),
    ("/cycle-counts", "inventory_cycle"),
    ("/discrepancies", "discrepancy"),
    // 拣选 / 波次 / 上架策略
    ("/picking", "picking"),
    ("/wave-picks", "wavepick"),
    ("/slotting", "slotting"),
    // 库存与告警（最长前缀）
    ("/inventory-alerts", "inventory_threshold"),
    ("/inventory-movements", "movement"),
    ("/inventory", "inventory"),
    ("/alerts", "alert"),
    // 人力 / 报表 / 审计 / 设置
    ("/labor", "labor"),
    ("/analytics", "dashboard"),
    ("/dashboard", "dashboard"),
    ("/audit-logs", "audit"),
    ("/settings", "settings"),
    // 数据同步
    ("/sync-records", "sync"),
    ("/sync", "sync"),
];

/// 插件信息与健康检查走 public 路由。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health"];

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
            "以下 wms 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/inventory-alerts/3"), Some("inventory_threshold"));
        assert_eq!(pick("/inventory-movements"), Some("movement"));
        assert_eq!(pick("/inventory"), Some("inventory"));
        assert_eq!(pick("/inbound-orders/9"), Some("inbound"));
        assert_eq!(pick("/wave-picks"), Some("wavepick"));
        assert_eq!(pick("/inventoryx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
