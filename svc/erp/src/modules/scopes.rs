//! erp 子域写门映射（B2-1b 第十四批）。
//!
//! erp 此前**没有写门**——只挂了 `require_module_access("erp")`，而它的判据是
//! 「持 `erp:` 前缀任一码即放行」，因此只读角色（`erp:read`）可以直接写：
//! 改客户主档、删科目、调库存、跑合并抵销、改数据库列结构。
//! 382 条路由 / 230 个写端点，是全部服务里越权面最大的一个。
//!
//! 域划分口径（跟数据归属，不跟 URL 分段）：
//! - MDM 三代 API（`/master-data`、`/master-data-refs`、`/mdm-v49`，共 188 条路由）
//!   同归 `master_data`：都是同一批主数据实体的不同代际接口，拆三个域会造三套
//!   互相重叠的码，且没人能说清「v49 的归档策略」该属哪个域。
//! - `/fixed-assets` 与 `/assets`、`/asset-categories` 同归 `asset`。
//! - `/procurement-e2e`（采购端到端校验）归 `purchase_order`。
//! - `/system/dict-*` 归 `dictionary`；`/system/*` 其余归 `system_settings`。
//! - `/erp-plugin` 归 `admin`：服务自注册是管理动作。
//! - `/hr/*` 是 hr_proxy 只读代理，`/search/global` 是全局搜索，均无写端点。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // 办公协同
    ("/addressbook", "addressbook"),
    ("/announcements", "announcement"),
    ("/documents", "document"),
    ("/leave-requests", "leave_request"),
    ("/meeting-bookings", "meeting_room"),
    ("/meeting-rooms", "meeting_room"),
    ("/office-supplies", "office_supply"),
    ("/vehicle-requests", "vehicle_request"),
    ("/vehicles", "vehicle"),
    // 主数据（MDM 三代 API）
    ("/master-data-refs", "master_data"),
    ("/master-data", "master_data"),
    ("/mdm-v49", "master_data"),
    ("/materials", "material"),
    ("/customers", "customer"),
    ("/suppliers", "supplier"),
    // 资产 / 资金
    ("/asset-categories", "asset"),
    // 调拨单台账：与资产同域，写门要求 asset 写权（审批/驳回/撤回都是写动作）
    ("/asset-transfers", "asset"),
    ("/assets", "asset"),
    ("/fixed-assets", "asset"),
    ("/bank-accounts", "bank_account"),
    // 合并报表
    ("/consolidation", "consolidation"),
    // 供应链执行
    ("/procurement-e2e", "purchase_order"),
    ("/purchase-orders", "purchase_order"),
    ("/sales-orders", "sales_order"),
    ("/production-orders", "production_order"),
    ("/production-order", "production_order"),
    ("/inventory", "inventory"),
    // 系统
    ("/system/dict-items", "dictionary"),
    ("/system/dict-types", "dictionary"),
    ("/system", "system_settings"),
    ("/db", "database"),
    ("/erp-plugin", "admin"),
    // 只读段
    ("/hr", "hr"),
    ("/search", "search"),
    ("/dashboard", "dashboard"),
    ("/audit-logs", "audit"),
];

/// 不参与子域写门判定的前缀：
/// - `/`、`/health`、`/metrics`、`/api` 走 public 路由；
/// - `/internal` 由 auth_middleware 的 `X-Internal-Token` 共享密钥门认证
///   （未配置即 fail-closed），不适用用户态写码。运行时未命中映射会退回
///   模块写判据，与切门前一致。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/metrics", "/api", "/internal"];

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
            "以下 erp 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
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
        assert_eq!(
            pick("/master-data/knowledge/inference"),
            Some("master_data")
        );
        assert_eq!(pick("/master-data-refs/audit/check"), Some("master_data"));
        assert_eq!(pick("/mdm-v49/archive/run"), Some("master_data"));
        assert_eq!(pick("/system/dict-items"), Some("dictionary"));
        assert_eq!(pick("/system/settings"), Some("system_settings"));
        assert_eq!(pick("/fixed-assets/7/depreciate"), Some("asset"));
        assert_eq!(
            pick("/production-order/list-production-orders"),
            Some("production_order")
        );
        assert_eq!(pick("/sales-orders/batch/ship"), Some("sales_order"));
        assert_eq!(pick("/procurement-e2e/validate"), Some("purchase_order"));
        assert_eq!(
            pick("/consolidation/reports/generate"),
            Some("consolidation")
        );
        assert_eq!(pick("/materialsx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
