//! crm 子域写门映射（B2-1b 第二批：照 qms 范式复制）。
//!
//! 现状：`require_module_write("crm")` 只要求「模块内任一写码」，因此持
//! `crm:contact:create` 的人也能改商机、退货、开票、预测、RFM。
//! 本表把 crm 的 67 条业务路由按**路径前缀**归到资源域，写门按域判码：
//! `<module>:<scope>:write|create|update|delete|approve`，`crm:admin` 始终放行。
//!
//! 与 pm 的差异（为什么不先铺 pm）：pm 的写端点集中在 `/projects/{id}/...`
//! 资源树内部（35 条里 28 条写在 `/projects` 下），按路径前缀无法把「项目任务」
//! 从「项目主档」切开；crm 是平铺资源域，与 qms 同构，适合先复制范式。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：
//! - 每条 `.route("...")` 路径必须能被某个前缀匹配（等于前缀或以 `前缀/` 开头），
//!   或者其首段在 [`EXEMPT_PREFIXES`] 内（插件/健康端点走 public 路由）；
//! - 匹配按最长前缀且边界为 `/`，`/customers` 不得吃掉 `/customer-profiles`。

/// 路径前缀 → 资源域（权限码中段）。顺序无关，匹配按前缀长度取最长。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 客户主档 + 客户画像 + 客户标签挂在 /customers/{id}/tags 下
    ("/customers", "customer"),
    ("/customer-profiles", "customer"),
    // 联系人 / 合同 / 开票
    ("/contacts", "contact"),
    ("/contracts", "contract"),
    ("/billing", "billing"),
    // 商机 / 退货 / 推荐 / 互动
    ("/opportunities", "opportunity"),
    ("/returns", "return"),
    ("/recommendations", "recommendation"),
    ("/interactions", "interaction"),
    // 评分 / 分群 / 标签
    ("/customer-scoring", "customer_scoring"),
    ("/segments", "customer_segmentation"),
    ("/tags", "tag"),
    // 预测三件套：forecast / sales-forecast / sales-funnel 互不为前缀
    ("/forecast", "forecast"),
    ("/sales-forecast", "sales_forecast"),
    ("/sales-funnel", "sales_funnel"),
    ("/rfm", "rfm"),
    // 分析/看板归 dashboard 域；审计日志单独成域（只读）
    ("/analytics", "dashboard"),
    ("/dashboard", "dashboard"),
    ("/audit-logs", "audit_log"),
];

/// 不参与子域写门判定的前缀：插件信息（`/api/...`）与健康检查挂在 public 路由，
/// 不经过业务层写门。
pub const EXEMPT_PREFIXES: &[&str] = &["/api", "/health"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};

    /// 全部 crm 路由源文件，用于静态提取 `.route("...")` 路径。
    const ROUTE_SOURCES: &[(&str, &str)] = &[
        ("aftersales", include_str!("aftersales.rs")),
        ("analytics", include_str!("analytics.rs")),
        ("audit", include_str!("audit.rs")),
        ("billing", include_str!("billing.rs")),
        ("contact", include_str!("contact.rs")),
        ("contract", include_str!("contract.rs")),
        ("customer", include_str!("customer.rs")),
        ("customer_profile", include_str!("customer_profile.rs")),
        (
            "customer_recommendation",
            include_str!("customer_recommendation.rs"),
        ),
        ("customer_scoring", include_str!("customer_scoring.rs")),
        (
            "customer_segmentation",
            include_str!("customer_segmentation.rs"),
        ),
        ("forecast", include_str!("forecast.rs")),
        ("interaction", include_str!("interaction.rs")),
        ("mod", include_str!("mod.rs")),
        ("opportunity", include_str!("opportunity.rs")),
        ("rfm", include_str!("rfm.rs")),
        ("sales_forecast", include_str!("sales_forecast.rs")),
        ("sales_funnel", include_str!("sales_funnel.rs")),
        ("tag", include_str!("tag.rs")),
    ];

    /// 提取 `src` 中所有 `.route("<path>", ...)` 的路径。
    fn route_paths(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(idx) = rest.find(".route(") {
            rest = &rest[idx + ".route(".len()..];
            let Some(q1) = rest.find('"') else { break };
            let after = &rest[q1 + 1..];
            let Some(q2) = after.find('"') else { break };
            out.push(after[..q2].to_string());
        }
        out
    }

    fn matches_prefix(path: &str, prefix: &str) -> bool {
        path == prefix
            || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
    }

    /// 棘轮：任何新增路由都必须归到某个子域，否则会被静默退回模块级写门。
    #[test]
    fn every_route_maps_to_a_scope() {
        let mut unmapped = Vec::new();
        for (file, src) in ROUTE_SOURCES {
            for path in route_paths(src) {
                if EXEMPT_PREFIXES.iter().any(|p| matches_prefix(&path, p)) {
                    continue;
                }
                let ok = WRITE_SCOPES.iter().any(|(p, _)| matches_prefix(&path, p));
                if !ok {
                    unmapped.push(format!("{file}: {path}"));
                }
            }
        }
        assert!(
            unmapped.is_empty(),
            "以下 crm 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    /// 最长前缀 + 边界：`/customer-profiles` 不能被 `/customers` 吃掉，
    /// `/sales-forecast` 与 `/forecast` 互不干扰。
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
        assert_eq!(pick("/customer-profiles"), Some("customer"));
        assert_eq!(pick("/customers/abc/tags"), Some("customer"));
        assert_eq!(pick("/customer-scoring/rules"), Some("customer_scoring"));
        assert_eq!(pick("/sales-forecast/periods"), Some("sales_forecast"));
        assert_eq!(pick("/forecast"), Some("forecast"));
        assert_eq!(pick("/customersx"), None);
        assert_eq!(pick("/unknown/x"), None);
    }
}
