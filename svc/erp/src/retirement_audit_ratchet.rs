//! 退役/回滚审计棘轮。
//!
//! 背景：`mdm_v49_retirement` 的 execute / rollback 处理器曾经把
//! `RetirementExecuteRequest.executed_by`、`RetirementRollbackRequest.rollback_by|reason`
//! 用 `let _ = req;` 直接丢掉，接口照样回 200「退役已执行 / 已回滚」，但审计轨迹里
//! 查不到「谁执行的、谁回滚的、为什么回滚」。后续修复把这些字段写进了内存计划记录，
//! 但整个模块仍是进程内 `LazyLock<LifecycleStore>`，库里没有退役计划表。
//!
//! 现在整模块已诚实化为 501（见 docs/design/fe-api-unused-methods-triage.md 「第二十五批」）。
//! 审计落库的前提是先有表；没有表时，棘轮的守护目标从「内存里有没有记操作人」变成
//! 「模块不许再假装成功」。因此本棘轮改为锁三件事：
//! 1. 退役模块每条 handler 必须返回 `not_implemented`，不得再出现 `ApiResponse::success`；
//! 2. 不得再用 `let _ = req;` 丢弃请求体；
//! 3. verb 别名不得在缺少 plan_id 时对「第一条计划」动手。
//!
//! 等退役计划表落地后，这层棘轮应重新收紧为「executed_by / rolled_back_by /
//! rollback_reason / rolled_back_at 必须落到 SQL」。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

const SOURCE: &str = include_str!("modules/mdm_v49_retirement.rs");

fn require(needle: &str) {
    assert!(
        SOURCE.contains(needle),
        "mdm_v49_retirement.rs 缺少片段：{needle}"
    );
}

fn forbid(needle: &str) {
    assert!(
        !SOURCE.contains(needle),
        "mdm_v49_retirement.rs 不应再出现：{needle}"
    );
}

#[test]
fn every_handler_is_honest_501() {
    let honest = SOURCE
        .matches("not_implemented(RETIREMENT_NOT_IMPLEMENTED)")
        .count();
    assert!(
        honest >= 11,
        "mdm_v49_retirement.rs 诚实 501 的 handler 少于 11 条，实际 {honest}"
    );
    // 模块里只要还有 success，就意味着又有端点在假装成功
    forbid("ApiResponse::success");
}

#[test]
fn request_payload_is_never_silently_dropped() {
    forbid("let _ = req;");
    forbid("let _ = payload;");
}

#[test]
fn verb_aliases_never_default_to_first_plan() {
    forbid("plans.first_mut()");
}
