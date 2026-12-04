//! B391 棘轮：移动端写门细分权限码不可回退。
//!
//! 背景：写门曾经是「非只读即 `mobile:admin`」，审批员/设备管理员/业务执行人
//! 三者被绑成一个权限面。本批拆成按路径的细码，映射只在
//! `topems_shared_auth::permission` 里维护一份，`:8070` 与 BFF 两侧共用。
//! 任何一处回退都会让某类角色重新要么全权、要么完全不能写，因此这里做静态锁。

/// `mobile` crate 根目录相对本文件的上级。
const MOBILE_MAIN: &str = include_str!("main.rs");
const BFF_MOBILE_MODULE: &str = include_str!("../../server/src/modules/mobile_real_module.rs");
const MOBILE_PERMISSION: &str = include_str!("shared/permission.rs");
const MIGRATION: &str =
    include_str!("../../../database/migrations/20261201010000_mobile_write_permission_split.sql");
const MODULE_SOURCES: &[(&str, &str)] = &[
    ("shared/mod.rs", include_str!("shared/mod.rs")),
    (
        "modules/attendance.rs",
        include_str!("modules/attendance.rs"),
    ),
    ("modules/customer.rs", include_str!("modules/customer.rs")),
    ("modules/document.rs", include_str!("modules/document.rs")),
    ("modules/oa.rs", include_str!("modules/oa.rs")),
    ("modules/task.rs", include_str!("modules/task.rs")),
    (
        "modules/production.rs",
        include_str!("modules/production.rs"),
    ),
    ("modules/quality.rs", include_str!("modules/quality.rs")),
    (
        "modules/photo_upload.rs",
        include_str!("modules/photo_upload.rs"),
    ),
    (
        "modules/offline_sync.rs",
        include_str!("modules/offline_sync.rs"),
    ),
    (
        "modules/push_notification.rs",
        include_str!("modules/push_notification.rs"),
    ),
    ("modules/shortcut.rs", include_str!("modules/shortcut.rs")),
    ("modules/user.rs", include_str!("modules/user.rs")),
];

// ---- 1. 映射口径（唯一信源）----
#[test]
fn approval_paths_require_approval_write() {
    use topems_shared_auth::permission::{required_mobile_write_code, MOBILE_WRITE_APPROVAL};
    for p in [
        "/api/mobile/approvals/123/approve",
        "/api/mobile/approvals/123/reject",
        "/api/mobile/approvals/123/delegate",
        "/api/mobile/approvals/templates",
        "/api/mobile/approvals/delegations/7",
        "/api/core/mobile/v1/approvals/1/approve",
        "/api/mobile/approval/tasks/9/approve",
    ] {
        assert_eq!(required_mobile_write_code(p), MOBILE_WRITE_APPROVAL, "{p}");
    }
}

#[test]
fn device_and_push_paths_require_device_manage() {
    use topems_shared_auth::permission::{required_mobile_write_code, MOBILE_WRITE_DEVICE};
    for p in [
        "/api/mobile/devices/register",
        "/api/mobile/device/12/disable",
        "/api/mobile/device/12/test-push",
        "/api/mobile/push/notifications/broadcast",
        "/api/mobile/push/config",
        "/api/mobile/push/templates/3",
    ] {
        assert_eq!(required_mobile_write_code(p), MOBILE_WRITE_DEVICE, "{p}");
    }
}

#[test]
fn personal_settings_paths_require_settings_write() {
    use topems_shared_auth::permission::{required_mobile_write_code, MOBILE_WRITE_SETTINGS};
    for p in [
        "/api/mobile/user/settings",
        "/api/mobile/app-settings",
        "/api/mobile/user/profile",
        "/api/mobile/user/avatar",
        "/api/mobile/shortcuts",
        "/api/mobile/offline/sync-policy",
    ] {
        assert_eq!(required_mobile_write_code(p), MOBILE_WRITE_SETTINGS, "{p}");
    }
}

#[test]
fn business_writes_fall_back_to_mobile_write() {
    use topems_shared_auth::permission::{required_mobile_write_code, MOBILE_WRITE_BUSINESS};
    for p in [
        "/api/mobile/patrol-records",
        "/api/mobile/mobile-tasks/5/status",
        "/api/mobile/attendance/check-in",
        "/api/mobile/scan/barcode",
        "/api/mobile/quality/defects",
        "/api/mobile/production/work-reports",
        "/api/mobile/inventory/stocktake",
        "/api/mobile/offline/sync-data",
        "/api/mobile/meetings",
        "/api/mobile/media/upload/photo",
    ] {
        assert_eq!(required_mobile_write_code(p), MOBILE_WRITE_BUSINESS, "{p}");
    }
}

// ---- 2. 两侧写门必须共用同一映射，且不再硬编码 mobile:admin ----
#[test]
fn both_gates_share_shared_mapping() {
    for (name, src) in [
        ("svc/mobile/src/main.rs", MOBILE_MAIN),
        (
            "svc/server/src/modules/mobile_real_module.rs",
            BFF_MOBILE_MODULE,
        ),
    ] {
        assert!(
            src.contains("mobile_write_denial"),
            "{name} 写门未使用共享映射 mobile_write_denial（口径会再次漂移）"
        );
        assert!(
            !src.contains(r#"c.has_permission("mobile:admin")"#),
            "{name} 写门又回到硬编码 mobile:admin"
        );
        assert!(
            !src.contains("需要移动端管理员权限（mobile:admin）"),
            "{name} 403 文案又回到只提 mobile:admin"
        );
    }
}

// ---- 3. 写端点 utoipa security 不得再统一写 mobile:admin ----
#[test]
fn write_endpoints_do_not_advertise_admin_only() {
    for (name, src) in MODULE_SOURCES {
        assert!(
            !src.contains(r#"security(("BearerAuth" = ["mobile:admin"]))"#),
            "{name} 仍有写端点宣告 mobile:admin，读端已细分"
        );
    }
}

// ---- 4. MobilePermission 折算必须落在 mobile 模块，而不是 system ----
#[test]
fn mobile_permission_maps_to_mobile_module() {
    assert!(
        !MOBILE_PERMISSION.contains("ModuleCode::System"),
        "MobilePermission 又折算到 system 模块（口径错位会放开/收紧到错误的码）"
    );
    assert!(
        MOBILE_PERMISSION.contains("ModuleCode::Mobile"),
        "MobilePermission 未折算到 ModuleCode::Mobile"
    );
    let read = super::shared::permission::MobilePermission::PatrolRead.to_string();
    assert!(
        read.starts_with("mobile:"),
        "只读权限折算结果应为 mobile:*，实际 {read}"
    );
    let manage = super::shared::permission::MobilePermission::DeviceManage.to_string();
    assert_eq!(manage, "mobile:admin", "设备管理应折算为 mobile:admin");
}

// ---- 5. 迁移必须把细码写进字典并授权管理员 ----
#[test]
fn migration_seeds_split_codes() {
    for code in [
        "mobile:approval:write",
        "mobile:device:manage",
        "mobile:settings:write",
        "mobile:write",
        "mobile:read",
        "mobile:delete",
    ] {
        assert!(MIGRATION.contains(code), "迁移缺少权限码 {code}");
    }
    assert!(
        MIGRATION.contains("WHERE NOT EXISTS"),
        "迁移必须幂等（WHERE NOT EXISTS）"
    );
    assert!(
        MIGRATION.contains("'admin', 'superadmin'"),
        "迁移授权口径应为 admin/superadmin"
    );
    assert!(
        !MIGRATION.contains("BEGIN;") && !MIGRATION.contains("COMMIT;"),
        "迁移不得自带显式事务块"
    );
}

// ---- 7. 读面口径：读域细码是保留位，不是安全边界（B2-1b 第二十七批）----
/// 读面靠模块门（持有任意 `mobile:` 前缀码即可），所以这些读域码目前**零运行时校验**：
/// 配了 `mobile:quality:read` 也能看考勤。收紧会把移动端首屏拆成 N 个 403，
/// 属模型变更而非漏洞修复；这里只钉住「不新增第二套读门」，避免有人以为它们生效。
/// 另：`mobile:delete` / `mobile:notification:*` / `mobile:home:admin` 同样不在写门映射里，
/// 写面统一落 `mobile:write`（B391 口径）。
#[test]
fn read_side_stays_module_level_only() {
    let codes = topems_shared_auth::permission::required_mobile_write_code(
        "/api/mobile/quality/inspections",
    );
    assert_eq!(
        codes,
        topems_shared_auth::permission::MOBILE_WRITE_BUSINESS,
        "质检写入应落 mobile:write"
    );
    // 读域细码不得出现在写门映射里
    for dead in [
        "mobile:quality:read",
        "mobile:attendance:read",
        "mobile:inventory:read",
        "mobile:production:read",
        "mobile:task:read",
        "mobile:scan:read",
        "mobile:home:read",
        "mobile:settings:read",
        "mobile:delete",
        "mobile:notification:create",
    ] {
        assert!(
            !MOBILE_PERMISSION.contains(&format!("return \"{dead}\"")),
            "读域/废弃码 {dead} 不应成为写门映射的返回值"
        );
    }
}

/// GET/HEAD/OPTIONS 在两侧都必须短路：一侧漏了，读接口就会被要求写码。
#[test]
fn both_write_gates_short_circuit_read_methods() {
    for (name, src) in [
        ("svc/mobile/src/main.rs", MOBILE_MAIN),
        (
            "svc/server/src/modules/mobile_real_module.rs",
            BFF_MOBILE_MODULE,
        ),
    ] {
        assert!(
            src.contains("Method::GET | Method::HEAD | Method::OPTIONS"),
            "{name} 的写门没有短路读方法"
        );
        assert!(
            src.contains("mobile_write_denial"),
            "{name} 没有用共享映射 mobile_write_denial"
        );
    }
}

/// 写门只允许产出这四个码（B391 的三档 + 业务兜底）。
#[test]
fn write_gate_only_emits_four_codes() {
    use topems_shared_auth::permission::{
        required_mobile_write_code, MOBILE_WRITE_APPROVAL, MOBILE_WRITE_BUSINESS,
        MOBILE_WRITE_DEVICE, MOBILE_WRITE_SETTINGS,
    };
    let allowed = [
        MOBILE_WRITE_APPROVAL,
        MOBILE_WRITE_DEVICE,
        MOBILE_WRITE_SETTINGS,
        MOBILE_WRITE_BUSINESS,
    ];
    for p in [
        "/api/mobile/approvals/1/approve",
        "/api/mobile/devices/9",
        "/api/mobile/user/settings",
        "/api/mobile/tasks/3",
        "/api/mobile/whatever/new",
    ] {
        assert!(allowed.contains(&required_mobile_write_code(p)), "{p}");
    }
}
