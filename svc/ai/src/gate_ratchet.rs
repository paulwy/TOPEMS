//! ai 写门模型棘轮（B2-1b 第二十四批）。
//!
//! ai 不套 `require_scope_write`：它绝大多数 POST 是「AI 能力调用」（chat、search、
//! summarize、documents/*/extract、code/*、qa/ask*、vectors/search），纯计算、
//! 不落业务实体；按「非 GET 即写」切会把发文变成写操作，把普通用户挡在门外。
//!
//! ai 已按能力分组挂码（与 analytics 的读写分组同源）：
//!   · 管理组      → `ai:admin`（ai_admin_routes / dsh_agent_admin / dsh_performance /
//!                   dsh_enhanced / copilot_admin / governance_dashboard / workflow）
//!   · 能力调用组  → `ai:read`（protected_routes / analysis / business_copilot /
//!                   smart_forms / recommendation / multimodal / dify）
//!   · 本人数据组  → 无权限码（ai_personal_routes：自己的问答历史、反馈、模板收藏）
//!
//! 本批实质修复的是「本人数据组」的数据隔离：`ai.qa_history` 原先只有 tenant_id，
//! 组内 SQL 只按租户过滤，导致同租户任意成员可读/删他人的问答历史。现在加
//! `user_id` 列、写入落 `claims.sub`、读取/删除/反馈一律 `AND user_id = $N`。
//!
//! 棘轮断言（防止回退）：
//! 1. 本人数据组的 handler 必须取真实身份（`actor_id_of`）；
//! 2. `services/qa.rs` 中对 `ai.qa_history` 的 SELECT/UPDATE 必须同时带 tenant_id 与
//!    user_id，INSERT 必须写 user_id 列（管理端统计在 handlers 层，不在此文件）；
//! 3. 本人数据组的注解不得声明 `ai:read` / `ai:write`——运行时不校验该码，声明了就是
//!    文档骗人。

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use std::fs;
    use std::path::Path;

    fn read(rel: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        fs::read_to_string(root.join(rel)).unwrap()
    }

    /// 断言 1：本人数据组的 handler 必须绑定真实身份。
    #[test]
    fn personal_routes_bind_actor_identity() {
        let modules = read("src/modules/qa.rs");
        for handler in [
            "history",
            "delete_history",
            "batch_delete_history",
            "feedback",
        ] {
            let start = modules
                .find(&format!("pub async fn {handler}("))
                .unwrap_or_else(|| panic!("找不到 handler {handler}"));
            let body: String = modules[start..].chars().take(4_000).collect();
            assert!(
                body.contains("actor_id_of(&claims)"),
                "handler {handler} 未取 claims.sub 作为个人数据归属（必须调用 actor_id_of）"
            );
        }
    }

    /// 断言 2：qa_history 的读写 SQL 必须按用户过滤。
    #[test]
    fn qa_history_queries_are_user_scoped() {
        let src = read("src/services/qa.rs");
        let mut checked = 0usize;
        // 每个 SQL 都写在 r#"..."# 里，按结束标记切块，逐块判定
        for block in src.split("\"#") {
            if !block.contains("ai.qa_history") {
                continue;
            }
            checked += 1;
            let is_insert = block.contains("INSERT INTO ai.qa_history");
            if is_insert {
                assert!(
                    block.contains("user_id"),
                    "INSERT 未写 user_id 列:\n{block}"
                );
                continue;
            }
            assert!(
                block.contains("user_id = $"),
                "qa_history 查询未按 user_id 过滤:\n{block}"
            );
            assert!(
                block.contains("tenant_id = $"),
                "qa_history 查询未按 tenant_id 过滤:\n{block}"
            );
        }
        assert!(
            checked >= 5,
            "未扫到足够的 qa_history 语句（实际 {checked}）"
        );
    }

    /// 断言 3：本人数据组不得声明需要权限码（运行时并不校验）。
    #[test]
    fn personal_handlers_do_not_declare_permission_codes() {
        let modules = read("src/modules/qa.rs");
        let prompts = read("src/handlers/prompt_handlers.rs");
        for (file, paths) in [
            (
                &modules,
                vec![
                    "path = \"/api/ai/qa/history\",",
                    "path = \"/qa/history/{id}\",",
                    "path = \"/qa/history/batch-delete\",",
                    "path = \"/api/ai/qa/feedback\",",
                ],
            ),
            (
                &prompts,
                vec![
                    "path = \"/prompts/templates/{id}/favorite\",",
                    "path = \"/prompts/templates/{id}/use\",",
                ],
            ),
        ] {
            for path in paths {
                let idx = file
                    .find(path)
                    .unwrap_or_else(|| panic!("找不到注解路径 {path}"));
                let line_start = file[..idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
                // 向上找本条注解的起点 #[utoipa::path(
                let block_start = file[..line_start]
                    .rfind("#[utoipa::path(")
                    .unwrap_or_else(|| panic!("{path} 不在 utoipa::path 注解内"));
                let block = &file[block_start..idx];
                assert!(
                    block.contains("security((\"BearerAuth\" = []))"),
                    "{path} 必须声明 security((\"BearerAuth\" = []))：需要登录、不要权限码"
                );
                assert!(
                    !block.contains("security((\"BearerAuth\" = [\""),
                    "{path} 声明了权限码，但运行时（本人数据组）并不校验，属文档漂移"
                );
            }
        }
    }
}
