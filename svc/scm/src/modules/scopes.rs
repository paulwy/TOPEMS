//! scm 子域写门映射（B2-1b 第三批：scm / srm / wms 之首）。
//!
//! **本服务的特殊性**：切门前 scm 只有 `require_module_access("scm")`，
//! **完全没有写门**（handler 内亦无 `has_permission` 校验）。也就是说任何持
//! `scm:read` 的身份都能调写端点——本次铺门是**纯收紧**，属于修安全缺口，
//! 不是「缩小既有写权限」。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：
//! - 每条 `.route("...")` 路径必须能被某个前缀匹配（等于前缀或以 `前缀/` 开头），
//!   或首段在 [`EXEMPT_PREFIXES`] 内；
//! - 匹配按最长前缀，边界必须是 `/`；
//! - 棘轮直接扫 `src/modules/*.rs`（128 个文件，`include_str!` 手写不现实），
//!   新增文件里的路由自动纳入检查。

/// 路径前缀 → 资源域（权限码中段，取值必须与 `core_permissions` 里真实存在或本次补建的域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 采购主链
    ("/purchase-orders", "purchase_order"),
    ("/purchase-requisitions", "purchase_requisition"),
    ("/purchase-contracts", "purchase-contract"),
    ("/purchase-items", "purchase_item"),
    ("/purchase-anomalies", "purchase"),
    // 供应商域
    ("/suppliers", "supplier"),
    ("/supplier-admissions", "supplier_admission"),
    ("/supplier-eval", "supplier_evaluation"),
    ("/supplier-materials", "supplier-product"),
    ("/supplier-onboarding", "supplier-onboarding"),
    ("/supplier-quality-alerts", "supplier_quality_alert"),
    ("/supplier-quota", "supplier-quota"),
    ("/supplier-contracts", "purchase-contract"),
    // 寻源 / 报价 / 配额
    ("/sourcing", "sourcing_strategy"),
    ("/quotes", "quote"),
    ("/quota-allocation", "quota_template"),
    ("/allocation-batches", "quota_template"),
    // 比价 / 询价
    ("/comparisons", "comparison"),
    ("/price-anomalies", "price_comparison"),
    ("/inquiries", "inquiry"),
    // 来料与检验
    ("/incoming-inspections", "incoming_inspection"),
    ("/incoming-notices", "incoming_notice"),
    ("/incoming-returns", "incoming_return"),
    ("/inspection-records", "incoming_inspection"),
    ("/inbound-orders", "inbound-receipt"),
    // 库存 / 退换跟进 / 冻结处置
    ("/inventory-turnover", "inventory-turnover"),
    ("/inventory-alerts", "inventory-ledger"),
    ("/inventory", "inventory-ledger"),
    ("/return-followups", "return_followup"),
    ("/freeze-dispositions", "inventory-ledger"),
    // MRP
    ("/mrp-plans", "mrp_plan"),
    ("/mrp-suggestions", "mrp_suggestion"),
    ("/mrp", "mrp"),
    // 交付 / 评价 / 质量损失
    ("/delivery-appointments", "delivery_appointment"),
    ("/delivery", "delivery_appointment"),
    ("/evaluations", "evaluation"),
    ("/quality-loss", "evaluation"),
    // 同步 / 设置 / 看板 / 审计
    ("/sync-records", "sync"),
    ("/sync", "sync"),
    ("/settings", "settings"),
    ("/dashboard", "dashboard"),
    ("/analytics", "analytics"),
    ("/audit-logs", "audit"),
];

/// 插件信息与健康检查走 public 路由，不经过业务层写门。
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

    /// 扫描 `src/modules/*.rs`，提取所有 `.route("<path>", ...)` 的路径。
    fn all_route_paths() -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/modules");
        let mut out = Vec::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            // 本文件自身的测试代码里含 `.route("` 字面量，扫描时排除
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

    /// 棘轮：任何新增路由都必须归到某个子域，否则会被静默退回模块级写门。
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
            "以下 scm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    /// 最长前缀与边界：`/purchase-orders` 不能被 `/purchase` 类药物前缀吃掉，
    /// `/sync-records` 必须归 sync 而不是未匹配。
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
        assert_eq!(pick("/purchase-orders/12"), Some("purchase_order"));
        assert_eq!(pick("/purchase-items/3"), Some("purchase_item"));
        assert_eq!(pick("/sync-records"), Some("sync"));
        assert_eq!(pick("/suppliers/9"), Some("supplier"));
        assert_eq!(pick("/purchase-ordersx"), None);
        assert_eq!(pick("/unknown/x"), None);
    }
}
