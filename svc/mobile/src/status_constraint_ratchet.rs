//! 棘轮：mobile 状态约束口径不得回退到「旧 dump 的 active/inactive/archived」。
//!
//! 背景：`20261121110000_mobile_schema_canonical.sql` 用 `CREATE TABLE IF NOT EXISTS` 建表，
//! 在「先有旧表、后跑 canonical」的库上不会重建既有约束，于是：
//!   - `mobile.push_notifications` 保留旧约束（active/inactive/archived），而应用写 `sent`/`pending`
//!     → `POST /api/mobile/push/notifications` 稳定 500；
//!   - `mobile.mobile_tasks` 保留旧约束 → `POST /api/mobile/task` 稳定 500。
//! 修复迁移：`database/migrations/20261129120000_mobile_status_constraint_drift.sql`。
//!
//! 本棘轮盯两件事：
//!   1. 修复迁移必须仍在、且仍包含两条约束的「DROP IF EXISTS + 按现行口径重建」，
//!      并保留遗留值归一（active → pending，inactive/archived → cancelled）；
//!   2. 应用侧写入的状态字面量必须落在修复后的允许集合内（防止有人加一个新状态却忘了迁移）。

const DRIFT_MIGRATION: &str =
    include_str!("../../../database/migrations/20261129120000_mobile_status_constraint_drift.sql");
const PUSH_MODULE: &str = include_str!("modules/push_notification.rs");

#[test]
fn drift_migration_drops_and_rebuilds_both_constraints() {
    for constraint in [
        "ck_push_notifications_status_standard",
        "ck_mobile_tasks_status_standard",
    ] {
        let drop_stmt = format!("DROP CONSTRAINT \"{constraint}\"");
        assert!(
            DRIFT_MIGRATION.contains(&drop_stmt),
            "修复迁移必须删除旧约束：{constraint}（否则 canonical 的同名 IF NOT EXISTS 会继续跳过）"
        );
        assert!(
            DRIFT_MIGRATION.contains("WHILE EXISTS"),
            "旧约束在历史库上可能叠了多份，删除必须落在 WHILE EXISTS 循环里删干净"
        );
        let add_stmt = format!("ADD CONSTRAINT \"{constraint}\"");
        assert!(
            DRIFT_MIGRATION.contains(&add_stmt),
            "修复迁移必须按现行口径重建约束：{constraint}"
        );
    }
}

#[test]
fn drift_migration_normalizes_legacy_status_before_rebuild() {
    // 先归一、后加约束：否则旧行（active/inactive/archived）会让 ADD CONSTRAINT 直接失败
    for (legacy, canonical) in [
        ("'active'", "'pending'"),
        ("('inactive', 'archived')", "'cancelled'"),
    ] {
        let pattern = format!("SET status = {canonical}\n         WHERE status");
        assert!(
            DRIFT_MIGRATION.contains(pattern.as_str()),
            "修复迁移必须先把 {legacy} 归一到 {canonical} 再加约束"
        );
    }
    let push_update = DRIFT_MIGRATION
        .find("UPDATE mobile.push_notifications")
        .expect("必须包含 push_notifications 的归一 UPDATE");
    let push_add = DRIFT_MIGRATION
        .find("ADD CONSTRAINT \"ck_push_notifications_status_standard\"")
        .expect("必须包含 push_notifications 的约束重建");
    assert!(
        push_update < push_add,
        "push_notifications 必须先归一旧值再加约束"
    );
}

#[test]
fn drift_migration_uses_canonical_status_sets() {
    // push：pending/sent/failed/cancelled（应用写入 sent、默认 pending）
    for status in ["'pending'", "'sent'", "'failed'", "'cancelled'"] {
        assert!(
            DRIFT_MIGRATION.contains(status),
            "push 约束允许集合缺少 {status}"
        );
    }
    // mobile_tasks：canonical 五态
    for status in [
        "'pending'",
        "'in_progress'",
        "'completed'",
        "'cancelled'",
        "'on_hold'",
    ] {
        assert!(
            DRIFT_MIGRATION.contains(status),
            "mobile_tasks 约束允许集合缺少 {status}"
        );
    }
    // 旧口径不得再出现在约束允许集合里（只看每条 ADD CONSTRAINT 到所在 DO 块结束的片段）
    for add_block in DRIFT_MIGRATION.split("ADD CONSTRAINT").skip(1) {
        let block = add_block.split("END $$").next().unwrap_or_default();
        for legacy in ["'inactive'", "'archived'"] {
            assert!(
                !block.contains(legacy),
                "重建后的约束不得再允许旧状态 {legacy}"
            );
        }
    }
}

#[test]
fn push_module_writes_only_canonical_statuses() {
    let allowed = ["pending", "sent", "failed", "cancelled"];
    let mut checked = 0;
    for line in PUSH_MODULE.lines() {
        let Some(pos) = line.find("status: \"") else {
            continue;
        };
        let rest = &line[pos + "status: \"".len()..];
        let Some(end) = rest.find('"') else { continue };
        let value = &rest[..end];
        checked += 1;
        assert!(
            allowed.contains(&value),
            "push_notification.rs 写入了约束未允许的状态 {value:?}；要么改代码，要么在修复迁移里同步扩集合"
        );
    }
    assert!(
        checked > 0,
        "未在 push_notification.rs 中识别到 status 字面量，棘轮失效（检查代码形态是否变了）"
    );
}
