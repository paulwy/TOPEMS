//! 财务权限细码与「创建人归属」棘轮（B390）。
//!
//! 三件曾被踩/易复发的口径：
//! 1. `risk_v59`（反欺诈/信用评分/压力测试）整个 Router 只挂 `finance:risk:read`，
//!    写端点（跑分析、登记设备黑名单、增改规则、建改信用模型、批量评分、跑压测）被读码覆盖；
//! 2. `finance:audit:write` / `finance:risk:write` 两个域级写码必须由迁移 seed，
//!    不能靠运行期 `INSERT INTO core_permissions`（也会被 perm-seed-guard 拦）；
//! 3. 对账会话的 `created_by` 必须取鉴权主体，不能采信请求体。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

const RISK_V59: &str = include_str!("modules/risk_v59.rs");
const SETTLEMENT_HANDLERS: &str = include_str!("modules/settlement_center/handlers.rs");
const PERM_SEED_MIGRATION: &str = include_str!(
    "../../../database/migrations/20261129260000_finance_audit_risk_write_permissions.sql"
);

fn risk_blocks() -> (&'static str, &'static str) {
    let read_start = RISK_V59
        .find("let read_routes = Router::new()")
        .expect("risk_v59 读块缺失");
    let write_start = RISK_V59
        .find("let write_routes = Router::new()")
        .expect("risk_v59 写块缺失（写端点又被并回读 Router？）");
    assert!(read_start < write_start, "读块必须在写块之前");
    (&RISK_V59[read_start..write_start], &RISK_V59[write_start..])
}

#[test]
fn risk_v59_read_block_only_reads() {
    let (read, _) = risk_blocks();
    for verb in ["routing::post(", "routing::put(", "routing::delete("] {
        assert!(!read.contains(verb), "risk_v59 读块不应含写动词 {verb}");
    }
    assert!(
        read.contains("require_permission(\"finance:risk:read\")"),
        "risk_v59 读块必须挂 finance:risk:read"
    );
}

#[test]
fn risk_v59_write_block_requires_domain_write_code() {
    let (_, write) = risk_blocks();
    assert!(
        write.contains("require_permission(\"finance:risk:write\")"),
        "risk_v59 写块必须挂 finance:risk:write（不能退回 finance:risk:read）"
    );
    assert!(
        !write.contains("require_permission(\"finance:risk:read\")"),
        "risk_v59 写块不得只挂读码"
    );
    assert!(
        !write.contains("require_module_write(\"finance\")"),
        "risk_v59 写块不得退回模块级写门"
    );
}

#[test]
fn risk_v59_write_routes_not_in_read_block() {
    let (read, write) = risk_blocks();
    for path in [
        "\"/finance-v59/fraud/analyze\"",
        "\"/finance-v59/fraud/device\"",
        "\"/finance-v59/fraud/rule\"",
        "\"/finance-v59/credit/model\"",
        "\"/finance-v59/credit/bulk\"",
        "\"/finance-v59/stress/run\"",
        "\"/finance-v59/stress/compare\"",
    ] {
        assert!(write.contains(path), "写块缺少路由 {path}");
        assert!(!read.contains(path), "读块不应再包含写路由 {path}");
    }
}

#[test]
fn utoipa_annotations_match_risk_scope() {
    // 写 handler 的文档口径必须和路由层一致，避免"文档写读码、运行时挂写码"的二次错位
    for handler in [
        "analyze_transaction_handler",
        "create_device_handler",
        "add_rule_handler",
        "calculate_score_handler",
        "create_model_handler",
        "update_model_handler",
        "bulk_score_handler",
        "create_scenario_handler",
        "run_stress_test_handler",
        "compare_scenarios_handler",
    ] {
        let pos = RISK_V59
            .find(&format!("pub async fn {handler}"))
            .expect("写 handler 缺失");
        let before = &RISK_V59[..pos];
        // 拆写避免被 perm-matrix R5 的宏扫描误判为本文件的 utoipa 注解
        let utoipa_macro = concat!("#[uto", "ipa::path(");
        let attr = before
            .rfind(utoipa_macro)
            .expect("handler 缺少 utoipa 注解");
        let block = &before[attr..];
        assert!(
            block.contains("finance:risk:write"),
            "{handler} 的 utoipa security 应为 finance:risk:write"
        );
    }
}

#[test]
fn audit_write_code_seeded_by_migration() {
    for code in ["finance:audit:write", "finance:risk:write"] {
        assert!(
            PERM_SEED_MIGRATION.contains(code),
            "权限码 {code} 必须由迁移 seed"
        );
    }
    // seed 必须幂等：NOT EXISTS(code) 守卫
    assert!(
        PERM_SEED_MIGRATION.matches("WHERE NOT EXISTS").count() >= 2,
        "seed 必须用 NOT EXISTS 幂等"
    );
    // 迁移不得自带 BEGIN/COMMIT（会被 validate.sh 拦）
    assert!(!PERM_SEED_MIGRATION.contains("BEGIN;"));
    assert!(!PERM_SEED_MIGRATION.contains("COMMIT;"));
}

#[test]
fn reconciliation_created_by_comes_from_claims() {
    assert!(
        SETTLEMENT_HANDLERS.contains("let creator = claims.sub.clone();"),
        "对账会话创建人必须取鉴权主体"
    );
    assert!(
        !SETTLEMENT_HANDLERS.contains("req.created_by.clone().unwrap_or_else"),
        "对账会话创建人不得采信请求体 created_by"
    );
}

#[test]
fn audit_router_write_uses_fine_code() {
    const AUDIT: &str = include_str!("modules/audit_v52.rs");
    assert!(
        AUDIT.contains("require_permission(\"finance:audit:write\")"),
        "审计写块必须挂 finance:audit:write"
    );
    // 写块不得再回到 admin 码
    let write_start = AUDIT
        .find("let write_routes = Router::new()")
        .expect("audit 写块缺失");
    let write_block = &AUDIT[write_start..];
    assert!(
        !write_block
            .split("read_routes.merge")
            .next()
            .unwrap_or("")
            .contains("require_permission(\"finance:admin\")"),
        "审计写块不得回落到 finance:admin"
    );
}
