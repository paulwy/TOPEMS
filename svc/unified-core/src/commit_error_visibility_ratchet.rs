//! 棘轮：unified-core 的 `scope.commit().await.ok()` 假成功不得复活。
//!
//! 背景（B385）：`settings/api_keys.rs`（5 处）、`settings/smtp.rs`（3 处）、
//! `menu/handlers.rs`（11 处）共 19 处写成了 `scope.commit().await.ok();`。
//! 事务提交失败时数据实际被回滚，但 handler 继续往下走、照样回 `200 成功`：
//! - 创建/更新/删除 API Key、保存 SMTP 配置、增删改菜单分组与菜单都会「操作成功」；
//! - 列表/详情读取路径也会把「事务已经崩了」的画面当成正常结果返回。
//! 这是最典型的假成功：调用方以为写入生效，实际一行都没落库。
//!
//! 现在 19 处统一改为
//! `if let Err(e) = scope.commit().await { tracing::error!(...); return ...（提交事务失败） }`，
//! 读路径同样上抛——提交失败说明当前 RLS 事务上下文已不可信，
//! 宁可 500 也不能把不可信的数据当成功返回。
//!
//! 本棘轮盯住：`.ok()` 吞 commit 错误一旦被加回来就红；同时确认 19 个失败上下文都在。

const API_KEYS: &str = include_str!("modules/settings/api_keys.rs");
const SMTP: &str = include_str!("modules/settings/smtp.rs");
const MENU: &str = include_str!("modules/menu/handlers.rs");

fn all() -> [(&'static str, &'static str); 3] {
    [
        ("settings/api_keys.rs", API_KEYS),
        ("settings/smtp.rs", SMTP),
        ("menu/handlers.rs", MENU),
    ]
}

#[test]
fn no_commit_error_is_swallowed_with_ok() {
    for (name, src) in all() {
        assert!(
            !src.contains("commit().await.ok()"),
            "{name} 不得用 `.ok()` 吞掉 commit 错误：必须 tracing::error! + 返回（提交事务失败）"
        );
    }
}

#[test]
fn every_commit_failure_has_context_and_error_log() {
    // 19 处提交失败点，每处：上下文文案 + tracing::error! + 返回错误
    for (name, src) in all() {
        let commits = src
            .matches("if let Err(e) = scope.commit().await {")
            .count();
        // 每个失败分支都必须先 tracing::error! 记一条带「（提交事务失败）」的日志
        let logged = src
            .lines()
            .filter(|l| l.contains("tracing::error!") && l.contains("（提交事务失败）"))
            .count();
        assert_eq!(
            commits, logged,
            "{name}: 每个 commit 失败分支都必须带「（提交事务失败）」上下文（commit={commits}, 命中={logged}）"
        );
        assert!(commits > 0, "{name}: 预期至少 1 处显式 commit 失败处理");
    }

    let total_commits: usize = all()
        .iter()
        .map(|(_, s)| s.matches("if let Err(e) = scope.commit().await {").count())
        .sum();
    assert_eq!(total_commits, 19, "三文件合计应有 19 处 commit 失败处理");
}

#[test]
fn all_nineteen_failure_contexts_are_named() {
    let cases: [(&str, &str); 19] = [
        (
            "settings/api_keys.rs",
            "获取 API Key 列表失败（提交事务失败）",
        ),
        ("settings/api_keys.rs", "创建 API Key 失败（提交事务失败）"),
        ("settings/api_keys.rs", "删除 API Key 失败（提交事务失败）"),
        ("settings/api_keys.rs", "获取 API Key 失败（提交事务失败）"),
        ("settings/api_keys.rs", "更新 API Key 失败（提交事务失败）"),
        ("settings/smtp.rs", "获取 SMTP 配置失败（提交事务失败）"),
        ("settings/smtp.rs", "保存 SMTP 配置失败（提交事务失败）"),
        ("settings/smtp.rs", "测试 SMTP 配置失败（提交事务失败）"),
        ("menu/handlers.rs", "查询菜单分组列表失败（提交事务失败）"),
        ("menu/handlers.rs", "查询菜单分组失败（提交事务失败）"),
        ("menu/handlers.rs", "创建菜单分组失败（提交事务失败）"),
        ("menu/handlers.rs", "更新菜单分组失败（提交事务失败）"),
        ("menu/handlers.rs", "删除菜单分组失败（提交事务失败）"),
        ("menu/handlers.rs", "查询菜单列表失败（提交事务失败）"),
        ("menu/handlers.rs", "查询菜单失败（提交事务失败）"),
        ("menu/handlers.rs", "创建菜单失败（提交事务失败）"),
        ("menu/handlers.rs", "更新菜单失败（提交事务失败）"),
        ("menu/handlers.rs", "删除菜单失败（提交事务失败）"),
        ("menu/handlers.rs", "查询我的菜单失败（提交事务失败）"),
    ];

    for (name, ctx) in cases {
        let src = match name {
            "settings/api_keys.rs" => API_KEYS,
            "settings/smtp.rs" => SMTP,
            _ => MENU,
        };
        assert!(
            src.contains(ctx),
            "{name}: 缺少带上下文的提交失败文案「{ctx}」"
        );
    }
}

#[test]
fn no_bare_commit_without_result_handling() {
    // 防止把判空改回 `let _ = scope.commit().await;` 之类的静默写法
    for (name, src) in all() {
        for forbidden in ["let _ = scope.commit().await", ".commit().await;"] {
            assert!(
                !src.contains(forbidden),
                "{name}: 不得静默丢弃 commit 结果（{forbidden}）"
            );
        }
    }
}
