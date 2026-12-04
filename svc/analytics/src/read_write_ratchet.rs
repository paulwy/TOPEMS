//! analytics（BI）读写分组棘轮（B2-1b 第二十批）。
//!
//! ## 为什么这个服务不切 `require_scope_write`
//!
//! BI 的查询接口是 **POST**（`/multidim/cube`、`/visualization/bar`、
//! `/prediction/trend`、`/report/{id}/query`、`/permission/validate`……）——纯计算、
//! 无副作用。`require_scope_write` 按「GET 放行、其余视为写」判定，套上去会把
//! 「查一个透视表」变成需要写权限，属于实质性功能削减。
//!
//! analytics 已经在做更准确的划分：每个业务子域拆成 `*_read` / `*_write` 两个
//! Router，各自叠 `bi:<sub>:read` / `bi:<sub>:write`（`routes.rs` 的 `guarded`）。
//! 本棘轮锁住这套结构。
//!
//! ## 表的用途
//!
//! `READ_ONLY_POST_PATHS` 是「POST 但只读」的显式白名单。新增的写端点若图省事挂进
//! `*_read` 组，会因不在白名单而失败；把 `DELETE /dashboard/{id}` 挪进 `dashboard_read`
//! 同理。这样「POST 只读」这个例外必须每次显式声明理由。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

/// `*_read` 组里允许出现的写动词路径（全部是纯计算/查询，无持久化副作用）。
const READ_ONLY_POST_PATHS: &[&str] = &[
    // 图表 spec 生成（返回 ECharts option，不落库）
    "/visualization/line",
    "/visualization/bar",
    "/visualization/pie",
    "/visualization/gauge",
    // 下钻执行（查询）
    "/widgets/{widget_id}/drilldown/execute",
    "/drilldown/drill-down",
    "/drilldown/roll-up",
    // 多维计算
    "/multidim/cube",
    "/multidim/slice",
    "/multidim/dice",
    "/multidim/pivot",
    // 预测计算
    "/prediction/moving-average",
    "/prediction/exponential-smoothing",
    "/prediction/trend",
    // 报表执行（只读查询）
    "/report/{id}/query",
    // 报表导出（生成下载内容，不写库）
    "/reports-center/export/{report_type}",
    // 下钻历史（查已发生记录）
    "/drilldown/history",
    // 多维排名计算
    "/multidim/rank",
    // 预测结果对比（纯计算）
    "/prediction/compare",
    // 行级权限试算
    "/permission/validate",
    "/permission/filter",
    "/permissions/row-level/{id}/test",
];

fn routes_src() -> &'static str {
    include_str!("routes.rs")
}

fn match_paren(src: &str, open: usize) -> usize {
    let mut depth = 0usize;
    for (offset, ch) in src[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return open + offset;
                }
            }
            _ => {}
        }
    }
    src.len() - 1
}

struct Group {
    name: String,
    code: String,
    /// (path, 是否含写动词)
    routes: Vec<(String, bool)>,
    /// 组体是外部 Router 构造器（`xxx_routes()`），路由不在本文件内
    external_builder: bool,
}

fn groups() -> Vec<Group> {
    let src = routes_src();
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(pos) = src[idx..].find("let ") {
        let start = idx + pos;
        let Some(eq_rel) = src[start..].find('=') else {
            break;
        };
        let eq = start + eq_rel;
        let name_part = src[start + 4..eq].trim();
        let Some(rest) = src[eq + 1..].trim_start().strip_prefix("guarded(") else {
            idx = eq + 1;
            continue;
        };
        // guarded( 之后的第一个字符串是权限码
        let Some(q1) = rest.find('"') else {
            idx = eq + 1;
            continue;
        };
        let Some(q2) = rest[q1 + 1..].find('"') else {
            idx = eq + 1;
            continue;
        };
        let code = rest[q1 + 1..q1 + 1 + q2].to_string();
        // 整个 guarded(...) 到配对右括号
        let open = eq + 1 + src[eq + 1..].find("guarded(").unwrap() + "guarded".len();
        let close = match_paren(src, open);
        let body = &src[open..=close];

        let mut routes = Vec::new();
        let mut ridx = 0usize;
        while let Some(rpos) = body[ridx..].find(".route(") {
            let ropen = ridx + rpos + ".route".len();
            let rclose = match_paren(body, ropen);
            let call = &body[ropen..=rclose];
            if let Some(p1) = call.find('"') {
                if let Some(p2) = call[p1 + 1..].find('"') {
                    let path = call[p1 + 1..p1 + 1 + p2].to_string();
                    let has_write = ["post(", "put(", "patch(", "delete("]
                        .iter()
                        .any(|v| call.contains(v));
                    routes.push((path, has_write));
                }
            }
            ridx = rclose + 1;
        }
        let external_builder = routes.is_empty() && body.contains("_routes()");
        out.push(Group {
            name: name_part.to_string(),
            code,
            routes,
            external_builder,
        });
        idx = close + 1;
    }
    out
}

#[test]
fn read_and_write_groups_use_matching_codes() {
    let all = groups();
    assert!(all.len() >= 20, "guarded 组数异常：{}", all.len());
    let mut bad = Vec::new();
    for g in &all {
        let is_write = g.name.ends_with("_write");
        let is_read = g.name.ends_with("_read");
        if !is_write && !is_read {
            continue;
        }
        let want = if is_write { "write" } else { "read" };
        if !g.code.ends_with(&format!(":{want}")) {
            bad.push(format!("{} 挂了 {}（应为 :{want}）", g.name, g.code));
        }
        // 组体可以是外部 Router 构造器（如 dataset::create_write_routes()），
        // 那种情况本文件里看不到 .route()，不算空组。
        if is_write && g.routes.is_empty() && !g.external_builder {
            bad.push(format!("{} 是空组", g.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "读写分组与权限码不匹配：{bad:?}");
}

#[test]
fn read_groups_only_contain_declared_read_only_posts() {
    let all = groups();
    let mut bad = Vec::new();
    for g in all.iter().filter(|g| g.name.ends_with("_read")) {
        for (path, has_write) in &g.routes {
            if !has_write {
                continue;
            }
            if !READ_ONLY_POST_PATHS.contains(&path.as_str()) {
                bad.push(format!("{} / {}", g.name, path));
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "以下写动词路由挂在 *读* 权限组下，且不在只读 POST 白名单：{bad:?}"
    );
}
