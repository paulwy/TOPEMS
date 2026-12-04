//! plugin-registry 读写分组棘轮（B2-1b 第二十五批）。
//!
//! 本服务没有模块级写门，而是把路由按资源域切成若干 `Router`，每组挂
//! `admin:plugin:read` 或 `admin:plugin:write`（外加一个 `plugin-registry:dashboard:read`
//! 的扫描标记组）。分组本身没问题，问题出在**组内混装**：
//!
//!   · `runtime` 整组挂 write，里面却有 `GET /plugin/runtime/list`、
//!     `GET /plugin/runtime/{code}/status`、`GET /plugin/navigation-config`
//!     —— 只读账号看不到运行时清单、插件状态与导航配置；
//!   · `upgrade_routes` / `auto_upgrade_routes` 整组挂 write，里面塞了
//!     `GET /plugin/upgrade/tasks[/{id}]`、`GET /plugin/upgrade/queue`、
//!     `GET .../upgrade-schedule`、`GET .../upgrade-history`；
//!   · 反向的更危险：`versioning_routes` 整组挂 read，却带着
//!     `POST /plugin/plugins/{code}/rollback/{target_version}`——只读账号能把线上插件回滚。
//!
//! 修复方式是按方法拆组（同路径不同方法分属两个 Router，merge 后各自的 layer 仍独立生效），
//! 由本棘轮锁住：任何 Router 组都不得「GET 挂写码」或「写动词挂读码」。

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use std::fs;
    use std::path::Path;

    const VERBS: [&str; 5] = ["get", "post", "put", "delete", "patch"];

    fn routes_source() -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        fs::read_to_string(root.join("src/modules/plugin/mod.rs")).unwrap()
    }

    /// 在一段源码里提取所有 `.route("path", <methods>)`，返回 (path, 方法集合)。
    /// 支持多行写法：路径与方法常常各占一行。
    fn split_routes(seg: &str) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        let mut rest = seg;
        while let Some(i) = rest.find(".route(") {
            let tail = &rest[i + ".route(".len()..];
            let next = tail.find(".route(").unwrap_or(tail.len());
            let piece = &tail[..next];
            if let Some(q) = piece.find('"') {
                if let Some(q2) = piece[q + 1..].find('"') {
                    let path = piece[q + 1..q + 1 + q2].to_string();
                    let methods = VERBS
                        .iter()
                        .filter(|v| piece.contains(&format!("{v}(")))
                        .map(|v| (*v).to_string())
                        .collect::<Vec<_>>();
                    out.push((path, methods));
                }
            }
            rest = &tail[next..];
        }
        out
    }

    /// 按 `let NAME = Router::new()` 切成组，记录组内的权限码与路由。
    fn parse_groups(src: &str) -> Vec<(String, Option<String>, Vec<(String, Vec<String>)>)> {
        let mut groups: Vec<(String, Option<String>, String)> = Vec::new();
        let mut current: Option<(String, Option<String>, String)> = None;
        for line in src.lines() {
            let trimmed = line.trim();
            let is_new_group = trimmed.starts_with("let ") && trimmed.contains("= Router::new()");
            if is_new_group {
                if let Some(g) = current.take() {
                    groups.push(g);
                }
                let name = trimmed
                    .trim_start_matches("let ")
                    .split('=')
                    .next()
                    .unwrap()
                    .trim()
                    .to_string();
                current = Some((name, None, String::new()));
                continue;
            }
            if let Some(g) = current.as_mut() {
                for code in ["admin:plugin:read", "admin:plugin:write"] {
                    if trimmed.contains(&format!("\"{code}\"")) {
                        g.1 = Some(code.to_string());
                    }
                }
                g.2.push_str(line);
                g.2.push('\n');
            }
        }
        if let Some(g) = current {
            groups.push(g);
        }
        groups
            .into_iter()
            .map(|(name, code, body)| {
                let routes = split_routes(&body);
                // 最后一段会吞掉 merge 列表等尾部内容，只保留本组自己的 .route
                (name, code, routes)
            })
            .collect()
    }

    /// 每个挂码的组内，GET 与写动词必须与码的读写属性一致。
    #[test]
    fn read_and_write_verbs_match_their_permission_code() {
        let src = routes_source();
        let groups = parse_groups(&src);
        assert!(
            groups.len() >= 12,
            "分组解析异常，只拿到 {} 组",
            groups.len()
        );

        let mut problems = Vec::new();
        for (name, code, routes) in &groups {
            let Some(code) = code.as_deref() else {
                continue;
            };
            let is_read_code = code.ends_with(":read");
            for (path, methods) in routes {
                let has_write_verb = methods
                    .iter()
                    .any(|m| matches!(m.as_str(), "post" | "put" | "delete" | "patch"));
                let has_get = methods.iter().any(|m| m == "get");
                if is_read_code && has_write_verb {
                    problems.push(format!(
                        "组 {name} 挂 {code} 却含写动词 {methods:?}（{path}）"
                    ));
                }
                if !is_read_code && has_get {
                    problems.push(format!("组 {name} 挂 {code} 却含 GET（{path}）"));
                }
                if methods.is_empty() {
                    problems.push(format!("组 {name} 的路由 {path} 未识别到 HTTP 方法"));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "读写分组不一致：\n{}",
            problems.join("\n")
        );
    }

    /// 每条路由都必须落在某个组里（不存在裸挂在 `all` 上的路由）。
    #[test]
    fn every_route_belongs_to_a_group() {
        let src = routes_source();
        let total = split_routes(&src).len();
        let grouped: usize = parse_groups(&src).iter().map(|g| g.2.len()).sum();
        assert_eq!(total, grouped, "路由归属丢失：总 {total}，已归属 {grouped}");
        assert!(total >= 55, "扫描到的路由数异常：{total}");
    }

    /// 写码组不能为空、读码组也不能为空（防止拆组后漏挂 layer）。
    #[test]
    fn no_empty_permission_groups() {
        let src = routes_source();
        for (name, code, routes) in parse_groups(&src) {
            if code.is_some() {
                assert!(!routes.is_empty(), "组 {name} 挂了码却没有路由");
            }
        }
    }

    /// 同路径不同方法分属两个 Router（各自挂不同码）时，merge 必须安全。
    /// 这是本次拆组的前提假设，单独钉一条，避免将来升级 axum 后静默 panic。
    #[test]
    fn same_path_different_methods_merge_without_conflict() {
        use axum::routing::{get, post};
        use axum::Router;
        let read_group = Router::<()>::new().route("/plugin/x", get(|| async { "read" }));
        let write_group = Router::<()>::new().route("/plugin/x", post(|| async { "write" }));
        let merged = read_group.merge(write_group);
        // 能构造出路由表即说明方法不冲突（axum 只在同路径同方法时 panic）
        let _ = merged;
    }
}
