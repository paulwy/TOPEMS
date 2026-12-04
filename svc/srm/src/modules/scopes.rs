//! srm 子域写门映射（B2-1b 第三批之二）。
//!
//! 切门前 `require_module_write("srm")` 只要求「模块内任一写码」，因此持
//! `srm:inquiry:create` 的人也能改招标、报价、供应商主档、绩效。
//!
//! 本表只作用于 **admin_routes**（管理侧）；供应商自助门户 `portal_routes`
//! 不挂本门——它在 handler 内 `check_permission(SupplierRead)` 按 supplier_id
//! 限定数据范围，见 main.rs 注释，故 `/supplier-portal` 列入豁免。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：每条 `.route("...")` 必须被某前缀覆盖
//! 或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 招投标链（bidding 域覆盖 bid-* / tenders / tender-awards）
    ("/biddings", "bidding"),
    ("/bid-comparisons", "bidding"),
    ("/bid-requests", "bidding"),
    ("/bids", "bidding"),
    ("/tenders", "bidding"),
    ("/tender-awards", "bidding"),
    // 询价 / 报价
    ("/inquiries", "inquiry"),
    ("/quotations", "quotation"),
    // 合同 / 订单
    ("/supplier-contracts", "contract"),
    ("/purchase-orders", "order"),
    // 供应商主档与分类
    ("/suppliers-with-stats", "supplier"),
    ("/suppliers", "supplier"),
    ("/supplier-categories", "category"),
    ("/supplier-products", "supplier_product"),
    // 评价 / 绩效 / 评分维度
    ("/supplier-evaluations", "evaluation"),
    ("/evaluations", "evaluation"),
    ("/performance", "performance"),
    ("/scoring-dimensions", "scoring_dimension"),
    // 统计（dashboard 域）
    ("/statistics", "dashboard"),
    // 数据同步（本次补码）
    ("/sync", "sync"),
];

/// 不参与子域写门判定的前缀：
/// - `/api`、`/health` 走 public 路由；
/// - `/supplier-portal` 属自助门户组，handler 内按 supplier_id 做细粒度校验。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health", "/supplier-portal"];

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
            "以下 srm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(pick("/biddings/12"), Some("bidding"));
        assert_eq!(pick("/bids"), Some("bidding"));
        assert_eq!(pick("/suppliers/7"), Some("supplier"));
        assert_eq!(pick("/suppliers-with-stats"), Some("supplier"));
        assert_eq!(pick("/purchase-orders"), Some("order"));
        assert_eq!(pick("/supplierx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
