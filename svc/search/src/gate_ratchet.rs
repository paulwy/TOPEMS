//! search 门模型棘轮（B2-1b 第二十一批）。
//!
//! ## 本批修掉的缺陷
//!
//! search 只有一条码 `search:admin`，而 `DELETE /recent`（清空我的搜索历史）此前
//! 挂在整个 `protected_routes` 的 `require_module_write("search")` 下——普通用户
//! 因为拿不到 admin，无法清空**自己的**搜索历史。而 `clear_recent` 本身已经用
//! `claims.sub` 过滤 `user_id`，属于个人数据操作，不需要管理码。
//!
//! 处理：摘掉 `protected_routes` 与根检索路由上的模块写门，只留模块读门。
//! `/mcp` 走 `MCP_SERVER_TOKEN`（server-token 面），不套业务 JWT，无需权限码。
//!
//! ## 本棘轮守什么
//!
//! 1. 个人数据写（`DELETE /recent`）不得重新套上模块写门；
//! 2. `clear_recent` 必须继续按 `claims.sub` 过滤（否则「个人数据」这个前提不成立）。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

fn main_rs() -> &'static str {
    include_str!("main.rs")
}

fn handlers_rs() -> &'static str {
    include_str!("handlers.rs")
}

#[test]
fn recent_delete_is_not_gated_by_module_write() {
    let src = main_rs();
    // 只允许出现在注释里（说明历史决策），不允许出现在 from_fn 调用里
    let live = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter(|l| l.contains("require_module_write"))
        .count();
    assert_eq!(
        live, 0,
        "search 的 protected_routes 不应再挂 require_module_write：\
         search 只有 search:admin 一条码，挂上去等于禁止普通用户清空自己的搜索历史"
    );
}

#[test]
fn clear_recent_is_scoped_to_the_caller() {
    let src = handlers_rs();
    let start = src
        .find("pub async fn clear_recent")
        .expect("clear_recent 不存在");
    let body = &src[start..start + 1200.min(src.len() - start)];
    assert!(
        body.contains("claims.sub"),
        "clear_recent 必须从 claims.sub 取 user_id"
    );
    assert!(
        body.contains("WHERE user_id = $1"),
        "clear_recent 必须按 user_id 过滤；否则删除范围跨用户，就不能只靠认证"
    );
}

#[test]
fn root_search_is_read_only() {
    let src = main_rs();
    let start = src
        .find("let root_search_routes")
        .expect("root_search_routes 不存在");
    let body = &src[start..];
    let end = body.find("let mut app").unwrap_or(body.len());
    let block = &body[..end];
    assert!(
        block.contains(r#".route("/api/search", get(handlers::search_handler))"#),
        "根检索端点必须是 GET"
    );
    assert!(
        !block.contains("post(") && !block.contains("delete("),
        "根检索路由组不应出现写动词"
    );
}
