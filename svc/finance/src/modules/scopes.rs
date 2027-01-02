//! finance 子域写门映射（B2-1b 第十六批）。
//!
//! 切门前 finance 的 `protected_routes` **没有任何模块级写门**——只挂
//! `tenant_middleware`。写保护分散在两类地方：
//!   1. 网关 `svc/server/src/modules/finance_real_module.rs` 的 `require_finance_write`；
//!   2. 少数模块自己拆 `read_routes` / `write_routes` 并挂 `require_permission`。
//! 独立部署或直连服务端口时，第 1 类失效；`reports_v57` / `settlement_v55` /
//! `tax_v56` / `decision_v60` / `treasury_v58` / `compliance_v51` 等模块连
//! handler 级写码都没有，写端点对只读角色敞开。
//!
//! 本映射把写门下沉到服务内：`require_scope_write("finance", WRITE_SCOPES)`
//! 按最长前缀取资源域，未命中映射时退回模块级门（`has_module_write_permission`，
//! 即持任一 `finance:` 写码），因此是纯收紧、不削减。
//!
//! 域命名沿用 `core_permissions` 里已有的 29 个 finance 域，只有确实无码可用的
//! 四个域新建：counterparty（往来单位）、approval（通用审批流）、
//! decision（v60 决策/预警/调度）。
//!
//! 匹配约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。
//!
//! ## `.nest()` 挂载的前缀也必须登记
//!
//! 棘轮只扫源码里的 `.route("...")` 字面量，**看不到 `.nest()` 前缀**。当前
//! finance 有一处 nest：`mod.rs` 的 `.nest("/cqrs", cqrs_routes::cqrs_routes())`。
//! 于是 `cqrs_routes.rs` 里的 `.route("/views/rebuild")` 运行时是
//! `/cqrs/views/rebuild`，`/views` 这类裸前缀**永远不命中**——只有 `/cqrs`
//! 能兜住。漏登记 `/cqrs` 的后果不是放开，而是**退回模块级门**：持
//! `finance:budget:update` 的人也能重建/回放 CQRS 视图。故 `/cqrs` 必须与
//! 内部相对前缀并存，见 [`tests::nest_prefixed_routes_map_to_scope`]。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ── 总账 / 凭证 ─────────────────────────────────────────────
    ("/accounting-subjects", "accounting_subject"),
    ("/accounts/opening-balances", "opening_balance"),
    ("/accounts", "account"),
    ("/aux-accounts", "account"),
    ("/counterparty", "counterparty"),
    ("/vouchers", "voucher"),
    ("/voucher-generation-rules", "voucher"),
    ("/voucher-templates", "voucher"),
    ("/voucher", "voucher"),
    ("/u8-import", "voucher"),
    ("/periods", "period"),
    ("/period", "period"),
    ("/year-end-close", "period"),
    ("/aux-balance", "ledger"),
    ("/aux-ledger", "ledger"),
    ("/ledger", "ledger"),
    // ── 资金 / 收付 ─────────────────────────────────────────────
    // `/ap` 是应付账龄（`/ap/aging`），域与 `/payables` 一致；
    // 早期误映射到 payment（收付款执行）会在 `/ap` 下新增写端点时要求错码。
    ("/ap", "receivable_payable"),
    ("/payments", "payment"),
    ("/payment-records", "payment"),
    ("/collections", "receipt"),
    ("/sales-collections", "receipt"),
    ("/refunds", "refund"),
    ("/receivables", "receivable"),
    ("/ar", "receivable"),
    ("/aging", "receivable"),
    ("/payables", "receivable_payable"),
    ("/prepayments", "receivable_payable"),
    ("/loans", "loan"),
    ("/currencies", "currency"),
    // ── 费用 / 预算 / 审批 ──────────────────────────────────────
    ("/approvals", "approval"),
    ("/approval-configs", "approval_config"),
    ("/expense-approvals", "expense_approval"),
    ("/expense-limits", "expense_approval"),
    ("/expenses", "expense"),
    ("/budgets", "budget"),
    ("/forecast-v53", "budget"),
    ("/forecasting", "budget"),
    // ── 对账 / 结算 ─────────────────────────────────────────────
    ("/reconcile", "reconcile_orders"),
    ("/reconciliation", "reconciliation"),
    ("/finance-v55", "settlement"),
    ("/api/core/settlement-center", "settlement"),
    // ── 报表 ───────────────────────────────────────────────────
    ("/reports", "report"),
    ("/balance-sheet", "report"),
    ("/income-statement", "report"),
    ("/cash-flow", "report"),
    ("/trial-balance", "report"),
    ("/finance-v57", "report"),
    ("/dashboard", "dashboard"),
    ("/stats", "dashboard"),
    // ── 风控 / 合规 / 税务 / 资金池 / 决策 ───────────────────────
    ("/finance-v54", "risk"),
    ("/finance-v59", "risk"),
    ("/audit-v52", "audit"),
    ("/compliance-v51", "compliance"),
    ("/finance-v56", "tax"),
    ("/finance-v58", "treasury"),
    ("/finance-v60", "decision"),
    // ── 事件 / CQRS ─────────────────────────────────────────────
    // `/cqrs` 是 nest 前缀（mod.rs `.nest("/cqrs", cqrs_routes())`），运行时
    // 所有 CQRS 路径都以它开头；下面几条是 nest 内部相对路径，只服务棘轮扫描。
    ("/cqrs", "event"),
    ("/events", "event"),
    ("/sagas", "event"),
    ("/commands", "event"),
    ("/views", "event"),
    ("/pipeline", "event"),
    ("/projection-progress", "event"),
    // ── 销售发票 ────────────────────────────────────────────────
    ("/sales-invoices", "sales_invoice"),
];

/// 不参与**棘轮**判定的前缀：public 路由、OpenAPI 文档、启动引导。
///
/// 注意这只是测试口径，**不是运行时豁免**。运行时的放行名单是
/// `topems_shared_auth::auth::is_public_path`（`/`、`/health`、`/api/info`、
/// IAM 登录系列、webhook、marketplace，以及 `*/health`），本表不参与。
///
/// 因此：本表里的 `/bootstrap` 棘轮跳过、运行时仍走写门。`POST /bootstrap`
/// 在 `WRITE_SCOPES` 里无映射 → 退回模块级门（任一 `finance:` 写码）。
/// 它对任意 `tenant_id` 幂等补播默认科目/期间，属跨租户写入，门槛收到
/// `finance:admin` 需要 handler 级判定（`require_scope_write` 表达不了
/// 「必须是 admin」），见 `bootstrap.rs` 的遗留项。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/api-docs", "/bootstrap"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;
    // 与运行时同一个函数：`require_scope_write` 内部就是调它（permission.rs:289）。
    // 早前测试自己写了一份 `pick` 闭包，只实现「普通前缀 + 边界 `/`」，既看不到
    // 通配模式（`/projects/*/tasks`）也看不到评分规则，运行时改了测试不会红。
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
            let src = fs::read_to_string(&path).unwrap();
            let mut rest = src.as_str();
            while let Some(idx) = rest.find(".route(") {
                rest = &rest[idx + ".route(".len()..];
                let Some(q1) = rest.find('"') else { break };
                let after = &rest[q1 + 1..];
                let Some(q2) = after.find('"') else { break };
                let candidate = &after[..q2];
                // finance 里有多个自研棘轮在源码字符串中出现 `.route("`，
                // 只接受形如路由的候选（以 / 开头、无空白）。
                let looks_like_route = candidate.starts_with('/')
                    && !candidate.contains(' ')
                    && !candidate.contains('\n')
                    && !candidate.contains('\t');
                if looks_like_route {
                    out.push(candidate.to_string());
                }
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
            if write_scope_for_path(&path, WRITE_SCOPES).is_none() {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 finance 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins() {
        let pick =
            |path: &str| -> Option<&'static str> { write_scope_for_path(path, WRITE_SCOPES) };
        assert_eq!(pick("/accounts/opening-balances"), Some("opening_balance"));
        assert_eq!(pick("/accounts/3"), Some("account"));
        assert_eq!(pick("/vouchers/9/post"), Some("voucher"));
        assert_eq!(pick("/vouchers"), Some("voucher"));
        assert_eq!(pick("/voucher-templates/2"), Some("voucher"));
        assert_eq!(
            pick("/api/core/settlement-center/settlements"),
            Some("settlement")
        );
        assert_eq!(pick("/reports/consolidated/entities/4"), Some("report"));
        assert_eq!(pick("/sales-invoices/1/issue"), Some("sales_invoice"));
        assert_eq!(pick("/payments"), Some("payment"));
        assert_eq!(pick("/payment-records/1"), Some("payment"));
        assert_eq!(pick("/refunds"), Some("refund"));
        assert_eq!(pick("/refunds/{refund_id}/approve"), Some("refund"));
        assert_eq!(pick("/loans"), Some("loan"));
        assert_eq!(pick("/loans/{loan_id}/repay"), Some("loan"));
        // 应付账龄归 receivable_payable，不是 payment（收付款执行）
        assert_eq!(pick("/ap/aging"), Some("receivable_payable"));
        assert_eq!(pick("/payables"), Some("receivable_payable"));
        assert_eq!(pick("/accountsx"), None);
        assert_eq!(pick("/unknown"), None);
    }

    /// `.nest()` 前缀不在棘轮扫描范围内，必须单独锁住：漏了 `/cqrs`，
    /// `/cqrs/views/rebuild`、`/cqrs/views/replay/{view}`、
    /// `/cqrs/commands/*` 这些写端点会退回模块级门（任一 finance 写码即可），
    /// 等于把「事件域写」降级成「任意财务写」。
    #[test]
    fn nest_prefixed_routes_map_to_scope() {
        let pick =
            |path: &str| -> Option<&'static str> { write_scope_for_path(path, WRITE_SCOPES) };
        assert_eq!(pick("/cqrs"), Some("event"));
        assert_eq!(pick("/cqrs/stats"), Some("event"));
        assert_eq!(pick("/cqrs/events"), Some("event"));
        assert_eq!(pick("/cqrs/views/rebuild"), Some("event"));
        assert_eq!(pick("/cqrs/views/replay/voucher_summary"), Some("event"));
        assert_eq!(pick("/cqrs/commands/create-voucher"), Some("event"));
        assert_eq!(pick("/cqrs/commands/post-voucher/1"), Some("event"));
        assert_eq!(pick("/cqrsx"), None);
    }
}
