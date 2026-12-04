//! 路由 ↔ OpenAPI 差集棘轮（scm）
//!
//! 背景：scm 的 `.route(...)` 与 `modules/openapi.rs::paths()` 是两处独立维护的清单，
//! 新端点反复漏注册 —— 2026-11 至 2026-12 累计 7 次（health-check/export、
//! health-actions、health-actions/reminders、price-trend、risk-profile…），每次都要
//! 等 push 时 `check-openapi-coverage` 报「live 有 / openapi 无」才被发现。
//!
//! 本测试把两者的差集变成编译期之后的硬断言：扫 `src/modules/*.rs` 里所有
//! `.route("<path>", ...)`，拼上服务对外前缀 `/api/scm`，要求每条都能在
//! `ScmApiDoc::openapi().paths` 中找到；漏注册直接红，不必等门禁。
//!
//! 豁免：`EXEMPT_PREFIXES`（插件信息 `/api`、健康检查 `/health`）走 public 路由，
//! 不属业务契约，与 scopes.rs 的写门豁免同源。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use topems_scm::modules::openapi::ScmApiDoc;
use utoipa::OpenApi;

const API_PREFIX: &str = "/api/scm";
/// 与服务 public 路由一致：插件信息 / 健康检查不进契约。
const EXEMPT_PREFIXES: &[&str] = &["/api", "/health"];

fn matches_prefix(path: &str, prefix: &str) -> bool {
    path == prefix || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
}

/// 扫描 `src/modules/*.rs`，提取所有 `.route("<path>", ...)` 的路径（同 scopes.rs 手法）。
fn all_route_paths() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/modules");
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir).expect("读取 scm modules 目录") {
        let path = entry.expect("目录项").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let src = fs::read_to_string(&path).expect("读取模块源码");
        let mut rest = src.as_str();
        while let Some(idx) = rest.find(".route(") {
            rest = &rest[idx + ".route(".len()..];
            let Some(q1) = rest.find('"') else { break };
            let after = &rest[q1 + 1..];
            let Some(q2) = after.find('"') else { break };
            out.push(after[..q2].to_string());
        }
    }
    out
}

#[test]
fn every_route_is_registered_in_openapi() {
    let spec = ScmApiDoc::openapi();
    let documented: BTreeSet<&str> = spec.paths.paths.keys().map(|k| k.as_str()).collect();
    assert!(
        !documented.is_empty(),
        "ScmApiDoc 未产出任何 path，检查 openapi.rs 的 paths(...) 注册"
    );

    let mut missing = Vec::new();
    for route in all_route_paths() {
        if EXEMPT_PREFIXES.iter().any(|p| {
            matches_prefix(&route, p) || matches_prefix(&format!("{API_PREFIX}{route}"), p)
        }) {
            continue;
        }
        let external = format!("{API_PREFIX}{route}");
        if !documented.contains(external.as_str()) {
            missing.push(external);
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "以下 scm 路由未注册到 OpenAPI（在 modules/openapi.rs::paths() 补注册，\
         或确认属 public 路由后加 EXEMPT_PREFIXES）：{missing:#?}"
    );
}
