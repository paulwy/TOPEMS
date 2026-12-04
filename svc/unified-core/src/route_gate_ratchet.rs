//! B2-1b 棘轮：unified-core 路由组的权限码门不可回退。
//!
//! 背景：unified-core 的路由门是「每组一个精确码」，不像业务服务那样有模块级
//! `require_module_write` 兜底。一旦某个 `*_routes()` 组漏挂门，它就只剩外层
//! `auth_middleware`——任何登录用户都能读写，不会有任何其它层拦住。
//!
//! 本批为 11 个裸组补门后才固化这几条断言，防止后续新增路由组时静默退化。

#![allow(clippy::indexing_slicing, clippy::expect_used, clippy::unwrap_used)]

const MOD: &str = include_str!("routes/mod.rs");
const AUTOMATION: &str = include_str!("routes/automation.rs");
const RATE_LIMIT: &str = include_str!("routes/rate_limit_config.rs");
const OPENAPI: &str = include_str!("routes/openapi.rs");
const PERMISSION_MW: &str = include_str!("middleware/permission.rs");
const BUSINESS_TOOLS: &str = include_str!("routes/business_tools/mod.rs");
const GATE_GROUPS: &[(&str, &str)] = &[
    ("business_tools/mod.rs", BUSINESS_TOOLS),
    (
        "business_tools/permission_api.rs",
        include_str!("routes/business_tools/permission_api.rs"),
    ),
    (
        "business_tools/permission_batch_api.rs",
        include_str!("routes/business_tools/permission_batch_api.rs"),
    ),
    (
        "business_tools/permission_export_import_api.rs",
        include_str!("routes/business_tools/permission_export_import_api.rs"),
    ),
    (
        "business_tools/audit_api.rs",
        include_str!("routes/business_tools/audit_api.rs"),
    ),
    (
        "business_tools/audit_export_api.rs",
        include_str!("routes/business_tools/audit_export_api.rs"),
    ),
    (
        "business_tools/audit_retention_api.rs",
        include_str!("routes/business_tools/audit_retention_api.rs"),
    ),
    (
        "business_tools/audit_archive_api.rs",
        include_str!("routes/business_tools/audit_archive_api.rs"),
    ),
    (
        "business_tools/audit_restore_api.rs",
        include_str!("routes/business_tools/audit_restore_api.rs"),
    ),
];
const MIGRATION: &str = include_str!(
    "../../../database/migrations/20261204350000_unified_core_business_tools_permissions.sql"
);

/// 唯一被允许不挂权限码的组：公开 OpenAPI 文档端点（并入 public_routes）。
/// 新增豁免必须同时更新本清单与 `docs/audit/2026-12/*unified-core*` 说明。
const NO_GATE_ALLOWED: &[&str] = &["routes/openapi.rs"];
const EXEMPT_MARKERS: &[(&str, &str)] = &[("routes/openapi.rs", OPENAPI)];

#[test]
fn every_gate_group_has_rw_gate_and_state_param() {
    for (name, src) in GATE_GROUPS {
        assert!(
            src.contains("require_permission_rw("),
            "{name} 必须挂 require_permission_rw 门，否则只剩登录态保护"
        );
        assert!(
            src.contains("state: &AppState"),
            "{name} 的门需要 AppState，函数签名必须接收 state"
        );
    }
    assert!(AUTOMATION.contains("require_permission_rw("), "automation");
    assert!(RATE_LIMIT.contains("require_permission_rw("), "rate-limit");
}

/// 每个读写门的两条码必须同域：`system:<域>:read` + `system:<域>:write`。
#[test]
fn rw_gate_codes_share_domain() {
    for (name, src) in GATE_GROUPS.iter().chain(
        [
            ("routes/automation.rs", AUTOMATION),
            ("routes/rate_limit_config.rs", RATE_LIMIT),
        ]
        .iter(),
    ) {
        let mut rest = *src;
        let mut pairs = 0usize;
        // 每组只挂一层门；命中即校验这一处的两条码。
        while pairs == 0 {
            let i = match rest.find("require_permission_rw(") {
                Some(i) => i,
                None => break,
            };
            rest = &rest[i..];
            let close = match rest.find(')') {
                Some(c) => c,
                None => break,
            };
            let block = &rest[..close];
            let codes: Vec<&str> = block
                .split('"')
                .skip(1)
                .step_by(2)
                .collect();
            assert!(
                codes.len() >= 2,
                "{name}: require_permission_rw 必须显式传 read/write 两条码"
            );
            let read = codes[0];
            let write = codes[1];
            let (rdom, ract) = read.rsplit_once(':').unwrap_or(("", ""));
            let (wdom, wact) = write.rsplit_once(':').unwrap_or(("", ""));
            assert_eq!(rdom, wdom, "{name}: read/write 码必须同域（{read} vs {write}）");
            assert_eq!(ract, "read", "{name}: 第一条必须是 read 码，实际 {read}");
            assert_eq!(wact, "write", "{name}: 第二条必须是 write 码，实际 {write}");
            pairs += 1;
        }
        if *name == "business_tools/mod.rs" || !name.contains("audit_") {
            assert!(pairs > 0, "{name} 未找到读写门");
        }
    }
}

/// 读写分流必须把 GET/HEAD/OPTIONS 判给 read 码（不能整体当写）。
#[test]
fn rw_gate_short_circuits_read_methods() {
    for m in ["Method::GET", "Method::HEAD", "Method::OPTIONS"] {
        assert!(
            PERMISSION_MW.contains(m),
            "require_permission_rw 必须短路 {m}，否则读请求会被判成写"
        );
    }
    assert!(
        PERMISSION_MW.contains("read_code") && PERMISSION_MW.contains("write_code"),
        "读写分流必须使用两个码参数"
    );
}

/// business-tools 主路由的门必须挂在自己的 5 条 route 上，且出现在子组 merge 之前；
/// 否则会连带把 permissions/audit 子组再收一层 business-tool 码，造成过度削减。
#[test]
fn business_tools_layer_precedes_subgroup_merge() {
    let gate = BUSINESS_TOOLS
        .find("require_permission_rw(")
        .expect("business-tools 主组必须有门");
    let first_merge = BUSINESS_TOOLS
        .find("permission_api::permission_routes(")
        .expect("business-tools 必须 merge permissions 子组");
    assert!(
        gate < first_merge,
        "business-tools 的 layer 必须在子组 merge 之前，否则子组被重复收紧"
    );
}

/// 迁移必须落齐 10 条码，且不改动既有 system 码（纯新增）。
#[test]
fn migration_declares_all_new_codes() {
    for code in [
        "system:automation:read",
        "system:automation:write",
        "system:rate-limit:read",
        "system:rate-limit:write",
        "system:permission:read",
        "system:permission:write",
        "system:audit-log:read",
        "system:audit-log:write",
        "system:business-tool:read",
        "system:business-tool:write",
    ] {
        assert!(
            MIGRATION.contains(code),
            "迁移缺少权限码 {code}；新增码必须随批落库"
        );
    }
    assert!(
        MIGRATION.contains("NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code)"),
        "建码必须幂等"
    );
}

/// 豁免清单必须只含公开文档端点，且该组确实没有挂权限码门。
#[test]
fn only_openapi_group_is_exempt() {
    for name in NO_GATE_ALLOWED.iter().copied() {
        let (_, src) = EXEMPT_MARKERS
            .iter()
            .find(|(k, _)| *k == name)
            .expect("豁免项必须登记源码");
        assert!(
            !src.contains("require_permission_rw(") && !src.contains("require_permission(\""),
            "{name} 被列为豁免，就不应挂权限码门（若已补门请从豁免清单移除）"
        );
    }
    // mod.rs 里 openapi 仍需挂载（公开文档端点）
    assert!(MOD.contains("public_routes"), "public_routes 段应存在");
    assert!(
        MOD.matches("openapi::openapi_routes()").count() >= 1,
        "openapi 路由应仍挂载"
    );
}
