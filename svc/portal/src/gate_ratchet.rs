//! B2-1b（第二十六批）portal 写门棘轮。
//!
//! portal 的写面有三条入口，各自的口径不同，靠三条棘轮钉住：
//!
//! 1. **REST 写动词归属**：`embedded.rs` 里每个 `post/put/patch/delete` 必须落在
//!    admin 组（`portal:admin` 门后），或落在 personal 组的个人自助路径白名单里。
//!    历史上就出过「运维端点整组挂在主链、只靠最外层 auth 兜底」和
//!    「个人组里的监控端点其实要 admin」两类错配。
//! 2. **GraphQL 管理面授权**：`MutationRoot` 上除个人待办三条外一律要 `portal:admin`，
//!    且授权扩展必须真的注册进 schema、调用者身份必须真的注入。少任何一环，
//!    `createEntity` 就能借 `portal-service` 身份带下游 `:admin` 写出去。
//! 3. **个人面不留扩展口**：除白名单三条外，Mutation 上不得再出现 `*Todo` 这类个人字段
//!    （新增了却没进白名单，普通用户会静默 403）。

const EMBEDDED: &str = include_str!("embedded.rs");
const SCHEMA_BUILDER: &str = include_str!("modules/graphql_schema_builder.rs");
const SCHEMA_RS: &str = include_str!("modules/graphql_schema.rs");

/// personal 组里允许出现写方法的路径（自己的数据）。
const PERSONAL_WRITE_PATHS: &[&str] = &[
    "/todos",
    "/todos/{id}",
    "/notifications/{id}",
    "/notifications/mark-all-read",
    "/dashboard/quick-access",
    "/dashboard/quick-access/{id}",
    "/settings",
    "/settings/reset",
    "/navigation/pinned",
    "/navigation/pinned/{id}",
    "/navigation/pinned/reorder",
    "/quick-actions/{id}/favorite",
    "/quick-actions/{id}/execute",
];

/// 主链（非分组 Router）上允许的写方法路径。
///
/// 只有 GraphQL 聚合入口：它是单一 POST，授权在 schema 层（见 `graphql_authz`）。
const MAIN_WRITE_PATHS: &[&str] = &["/api/portal/graphql"];

/// personal 组不得出现的运维前缀（这些都是管理面，必须留在 admin 组）。
const OPS_PREFIXES: &[&str] = &[
    "/monitoring",
    "/deploy",
    "/gateway",
    "/audit",
    "/governance",
    "/federation",
    "/cdn",
    "/schema-version",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Admin,
    Personal,
    Main,
}

fn group_of(var: &str) -> Group {
    // `admin_ops_routes` / `graphql_ops_routes` 都并入 portal:admin 栈（见 embedded 的 merge）
    if var.contains("admin") || var.contains("_ops") {
        Group::Admin
    } else if var.contains("personal") {
        Group::Personal
    } else {
        Group::Main
    }
}

fn is_write_verb(word: &str) -> bool {
    matches!(word, "post" | "put" | "patch" | "delete")
}

/// 抽出 `let <var> = ...` 的变量名（只认行首缩进后的 `let `）。
fn let_binding(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let rest = t.strip_prefix("let ")?;
    let rest = rest.strip_prefix("mut ").unwrap_or(rest);
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(&rest[..end])
    }
}

/// 一个 `.route("path", get(..).post(..))` 块。
struct RouteBlock {
    /// 所属 Router 变量名（`personal_routes` / `admin_routes` / `admin_ops_routes` / ...）
    var: String,
    group: Group,
    path: String,
    verbs: Vec<String>,
}

fn collect_routes(source: &str) -> Vec<RouteBlock> {
    let lines: Vec<&str> = source.lines().collect();
    let mut current_var = String::from("<main>");
    let mut current = Group::Main;
    let mut out = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let Some(line) = lines.get(i) else { break };

        if let Some(var) = let_binding(line) {
            current_var = var.to_string();
            current = group_of(var);
        }

        let t = line.trim_start();
        if t.starts_with(".route(") {
            // 收集到括号配平为止
            let mut block = String::new();
            let mut depth: i32 = 0;
            let mut started = false;
            let mut j = i;
            while j < lines.len() {
                let Some(l) = lines.get(j) else { break };
                block.push_str(l);
                block.push('\n');
                for ch in l.chars() {
                    match ch {
                        '(' => {
                            depth += 1;
                            started = true;
                        }
                        ')' => depth -= 1,
                        _ => {}
                    }
                }
                if started && depth <= 0 {
                    break;
                }
                j += 1;
            }
            i = j;

            if let Some(path) = first_string_literal(&block) {
                let mut verbs = Vec::new();
                for word in ["get", "post", "put", "patch", "delete"] {
                    if block.contains(&format!("{word}(")) {
                        verbs.push(word.to_string());
                    }
                }
                out.push(RouteBlock {
                    var: current_var.clone(),
                    group: current,
                    path,
                    verbs,
                });
            }
        }
        i += 1;
    }

    out
}

/// block 里第一个 `"..."` 的内容。
fn first_string_literal(block: &str) -> Option<String> {
    let start = block.find('"')? + 1;
    let rest = &block[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// 把 `create_todo` 转成 GraphQL 字段名 `createTodo`。
fn camel_case(snake: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// `impl MutationRoot { ... }` 里的字段名（snake_case）。
fn mutation_fields() -> Vec<String> {
    let Some(idx) = SCHEMA_RS.find("impl MutationRoot") else {
        return Vec::new();
    };
    let seg = &SCHEMA_RS[idx..];
    let mut out = Vec::new();
    for line in seg.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("async fn ") {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            if end > 0 {
                out.push(rest[..end].to_string());
            }
        }
        // MutationRoot 的 impl 块结束：后续出现新的顶层 item
        if t.starts_with("#[Object]") || t.starts_with("pub struct ") {
            if !out.is_empty() {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rest_write_belongs_to_a_gated_group() {
        let routes = collect_routes(EMBEDDED);
        assert!(
            routes.len() >= 85,
            "解析出的路由数偏少（{}），解析逻辑可能失效",
            routes.len()
        );

        let mut problems = Vec::new();
        for r in &routes {
            if !r.verbs.iter().any(|v| is_write_verb(v)) {
                continue;
            }
            let ok = match r.group {
                Group::Admin => true,
                Group::Personal => PERSONAL_WRITE_PATHS.contains(&r.path.as_str()),
                Group::Main => MAIN_WRITE_PATHS.contains(&r.path.as_str()),
            };
            if !ok {
                problems.push(format!(
                    "{:?} 组 {} 带写方法但不在白名单：{:?}",
                    r.group, r.path, r.verbs
                ));
            }
        }
        assert!(
            problems.is_empty(),
            "portal 写门错配：\n{}",
            problems.join("\n")
        );
    }

    #[test]
    fn personal_group_holds_no_ops_path() {
        let mut problems = Vec::new();
        for r in collect_routes(EMBEDDED) {
            if r.group != Group::Personal {
                continue;
            }
            if let Some(p) = OPS_PREFIXES.iter().find(|p| r.path.starts_with(*p)) {
                problems.push(format!("personal 组含运维路径 {p}：{}", r.path));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn graphql_admin_guard_is_registered_and_fed() {
        assert!(
            SCHEMA_BUILDER.contains("MutationAdminGuard::new()"),
            "build_schema 未注册 MutationAdminGuard：GraphQL 管理面会重新裸奔"
        );
        assert!(
            EMBEDDED.contains("caller_claims"),
            "graphql handler 未取调用者身份，guard 将一律拒绝所有 mutation"
        );
        assert!(
            EMBEDDED.contains("inner.data(claims)"),
            "graphql handler 未把 claims 注入 GraphQL 上下文"
        );
        assert!(
            EMBEDDED.contains("admin_ops_routes.merge(graphql_ops_routes)"),
            "GraphQL 安全/运维面没有并回 portal:admin 栈，会退回主链裸奔"
        );
    }

    #[test]
    fn personal_mutations_exist_and_are_the_only_personal_ones() {
        let fields: Vec<String> = mutation_fields().iter().map(|f| camel_case(f)).collect();
        assert!(
            fields.len() >= 100,
            "MutationRoot 字段数异常（{}），解析逻辑可能失效",
            fields.len()
        );

        for name in crate::graphql_authz::PERSONAL_MUTATIONS {
            assert!(
                fields.contains(&name.to_string()),
                "白名单里的 {name} 在 MutationRoot 上不存在（改名后残留的死条目）"
            );
        }

        // 除白名单外不得再有 `*Todo` 字段：新增个人 mutation 必须显式进白名单，
        // 否则普通用户会静默 403。
        let extra: Vec<&String> = fields
            .iter()
            .filter(|f| {
                f.ends_with("Todo")
                    && !crate::graphql_authz::PERSONAL_MUTATIONS.contains(&f.as_str())
            })
            .collect();
        assert!(
            extra.is_empty(),
            "发现未登记的个人 mutation：{extra:?}；要放行就加进 PERSONAL_MUTATIONS，否则改成管理面命名"
        );
    }

    /// 两个 Router 在 app 上 merge 时，同 path 同 method 会让 axum 直接 panic。
    #[test]
    fn ops_groups_do_not_collide_on_path_and_method() {
        let routes = collect_routes(EMBEDDED);
        let pick = |var: &str| -> Vec<(String, String)> {
            routes
                .iter()
                .filter(|r| r.var == var)
                .flat_map(|r| r.verbs.iter().map(move |v| (r.path.clone(), v.clone())))
                .filter(|(_, v)| is_write_verb(v) || v == "get")
                .collect()
        };
        let a = pick("admin_ops_routes");
        let b = pick("graphql_ops_routes");
        assert!(!a.is_empty() && !b.is_empty(), "两个运维组至少要解析出路由");
        let mut dup = Vec::new();
        for x in &b {
            if a.contains(x) {
                dup.push(format!("{} {}", x.1, x.0));
            }
        }
        assert!(dup.is_empty(), "merge 会冲突的同路径同方法：{dup:?}");
    }

    #[test]
    fn embedded_source_is_readable() {
        assert!(!EMBEDDED.is_empty() && EMBEDDED.contains("async fn build_router"));
    }
}
