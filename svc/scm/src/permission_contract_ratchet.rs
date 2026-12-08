//! B392 SCM 权限契约棘轮（防回退）
//!
//! 本批修复的核心问题是「OpenAPI 声明 / 运行时校验 / 权限字典」三张皮：
//! - utoipa 宣告 `scm:sync:write`、`scm:purchase-item:write` 等细码，字典里没有；
//! - 运行时只校验模块级 `scm:read` / `scm:write`；
//! - data_sync / sync_records / analytics / audit 等写端点连 `check_permission` 都没有。
//!
//! 这里把修复后的三条硬约束钉死，任何人再往 scm 里加端点都必须满足：
//! 1. 每个端点 utoipa 声明的码，必须与同一函数体内 `check_scm_code` 传入的字面量完全一致
//!    （声明即执行；避免再次出现"声明写着 write、运行时只查模块门"）；
//! 2. 声明的码必须能在 `database/migrations/*.sql` 中找到 seed（可授予）；
//! 3. 不允许 `security(("BearerAuth" = []))` 空声明，也不允许 utoipa path 再带
//!    `/api/scm` 前缀（服务内 spec 路径是挂载点相对路径）。

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn scm_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
    }

    fn module_files() -> Vec<PathBuf> {
        let mut out = Vec::new();
        let dir = scm_root().join("src/modules");
        for entry in fs::read_dir(&dir).expect("读取 svc/scm/src/modules 失败") {
            let entry = entry.expect("目录项读取失败");
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
        out.sort();
        assert!(out.len() > 20, "scm 模块文件数异常：{}", out.len());
        out
    }

    /// 仓库内所有迁移 SQL 的拼接连文本，用于判断某个码是否已入字典。
    fn migration_seed_text() -> String {
        let dir = scm_root().join("../../database/migrations");
        let mut text = String::new();
        for entry in fs::read_dir(&dir).expect("读取 database/migrations 失败") {
            let path = entry.expect("目录项读取失败").path();
            if path.extension().and_then(|e| e.to_str()) == Some("sql") {
                if let Ok(s) = fs::read_to_string(&path) {
                    text.push_str(&s);
                    text.push('\n');
                }
            }
        }
        text
    }

    /// 抽出 utoipa 块声明的 scm 细码（每个端点一个）。
    fn declared_codes(src: &str) -> Vec<String> {
        let mut codes = Vec::new();
        let bytes = src.as_bytes();
        // 用拼接构造属性名，避免被 perm-matrix 之类按字面量扫描的钩子误认成 handler 声明。
        let open = ["#[utoipa::path", "("].concat();
        let mut idx = 0;
        while let Some(pos) = src[idx..].find(&open) {
            let start = idx + pos;
            let rest = &src[start..];
            let Some(fn_rel) = rest.find("pub async fn ") else {
                break;
            };
            let fn_name: String = rest[fn_rel + "pub async fn ".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let fn_at = start + fn_rel;
            let body_start = src[fn_at..].find('{').map(|o| fn_at + o).unwrap_or(fn_at);
            // brace matching
            let mut depth = 0i32;
            let mut i = body_start;
            let mut body_end = src.len();
            while i < bytes.len() {
                match bytes[i] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            body_end = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let ann = &src[start..body_start];
            if let Some(rel) = ann.find("security((\"BearerAuth\" = [") {
                let tail = &ann[rel + "security((\"BearerAuth\" = [".len()..];
                let end = tail.find(']').unwrap_or(tail.len());
                let inner = tail[..end].trim();
                let code = inner.trim_matches('"').to_string();
                codes.push(format!("{fn_name}::{code}"));
            } else {
                codes.push(format!("{fn_name}::<none>"));
            }
            idx = body_end;
        }
        codes
    }

    /// 抽取同一函数体内 `check_scm_code(&claims, "code", ...)` 的字面量。
    fn enforced_code(src: &str, fn_name: &str) -> Option<String> {
        let needle = format!("pub async fn {fn_name}(");
        let at = src.find(&needle)?;
        let body_start = src[at..].find('{').map(|o| at + o)?;
        let bytes = src.as_bytes();
        let mut depth = 0i32;
        let mut i = body_start;
        let mut end = src.len();
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        let body = &src[body_start..end];
        let marker = "check_scm_code(";
        let rel = body.find(marker)?;
        let tail = &body[rel + marker.len()..];
        // cargo fmt 会把长调用折行，这里按"第一个字符串字面量"取码，忽略空白。
        let quote = tail.find('"')?;
        let after = &tail[quote + 1..];
        let close = after.find('"')?;
        Some(after[..close].to_string())
    }

    fn split_pair(entry: &str) -> (String, String) {
        let mut it = entry.splitn(2, "::");
        (
            it.next().unwrap_or("").to_string(),
            it.next().unwrap_or("").to_string(),
        )
    }

    #[test]
    fn every_scm_endpoint_declares_the_code_it_enforces() {
        let mut violations = Vec::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            // scm_plugin 挂载在 public_routes（/api/plugins/*），不经鉴权中间件，
            // 其 utoipa 保留 scm:read 仅作历史兼容，不参与"声明=执行"约束。
            // T215 影子收口登记：以下端点运行时由路由级中间件门覆盖（main.rs
            // `require_module_access("scm")` + `require_scope_write(WRITE_SCOPES)`），
            // handler 体内没有 check_scm_code，故不在「声明=执行」约束范围内：
            // - price_anomaly 5 个端点：读写门分别由中间件 scm:read / scm:price_comparison:write 覆盖
            //   （注意 scm:price_comparison:write 尚未入字典，属既有缺陷，另行处理；此处声明暂按 scm:read 保持 spec 不变）
            // - supplier_delivery::delivery_performance：只读，中间件 scm:read 覆盖
            // - mrp 别名包装（list_suggestions_alias / get_suggestion_alias）：直接委托原 handler，校验在被委托方
            const MIDDLEWARE_ONLY: &[&str] = &[
                "price_anomalies",
                "list_tasks",
                "create_tasks",
                "resolve_task",
                "waive_task",
                "delivery_performance",
                "list_suggestions_alias",
                "get_suggestion_alias",
            ];
            let is_public_plugin = name == "scm_plugin.rs";
            for entry in declared_codes(&src) {
                let (fn_name, declared) = split_pair(&entry);
                if is_public_plugin {
                    continue;
                }
                if declared == "<none>" {
                    violations.push(format!("{name}::{fn_name} 没有 security 声明"));
                    continue;
                }
                if MIDDLEWARE_ONLY.contains(&fn_name.as_str()) {
                    continue;
                }
                match enforced_code(&src, &fn_name) {
                    Some(enforced) if enforced == declared => {}
                    Some(enforced) => violations.push(format!(
                        "{name}::{fn_name} 声明 {declared} 但运行时校验 {enforced}"
                    )),
                    None => violations.push(format!(
                        "{name}::{fn_name} 声明 {declared} 但函数体内没有 check_scm_code"
                    )),
                }
            }
        }
        assert!(
            violations.is_empty(),
            "SCM 契约与运行时不一致（{} 处）：\n{}",
            violations.len(),
            violations.join("\n")
        );
    }

    #[test]
    fn every_declared_scm_code_is_grantable() {
        let seeds = migration_seed_text();
        let mut missing = BTreeSet::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            for entry in declared_codes(&src) {
                let (_, declared) = split_pair(&entry);
                if declared == "<none>" {
                    continue;
                }
                let needle = format!("'{declared}'");
                if !seeds.contains(&needle) {
                    missing.insert(declared);
                }
            }
        }
        assert!(
            missing.is_empty(),
            "以下 SCM 权限码在 OpenAPI 中宣告、但数据库迁移里没有 seed（不可授予）：{missing:?}"
        );
    }

    #[test]
    fn no_empty_bearer_auth_array_in_scm() {
        let mut bad = Vec::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            if src.contains("security((\"BearerAuth\" = []))") {
                bad.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
        assert!(
            bad.is_empty(),
            "存在空 BearerAuth 声明（等于宣告无需权限）：{bad:?}"
        );
    }

    #[test]
    fn spec_paths_are_relative_to_api_scm_server() {
        // spec 统一用相对于 servers.url（/api/scm）的路径：既不再出现 /api/scm 前缀，
        // servers 也必须指向 /api/scm，否则生成的客户端会打到错误地址。
        let openapi = fs::read_to_string(scm_root().join("src/modules/openapi.rs"))
            .expect("读取 openapi.rs 失败");
        assert!(
            openapi.contains("http://localhost:8063/api/scm"),
            "servers.url 必须包含 /api/scm 前缀"
        );
    }

    #[test]
    fn no_api_scm_prefix_in_spec_paths() {
        let mut bad = Vec::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            if src.contains("path = \"/api/scm/") {
                bad.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
        assert!(
            bad.is_empty(),
            "utoipa path 又出现 /api/scm 前缀（服务内 spec 应为挂载点相对路径）：{bad:?}"
        );
    }

    /// B393：模块级入口彻底下线——任何模块文件都不得再出现 `check_permission`，
    /// 也不得再传 `ModulePermission::*` 作为兼容参数。
    ///
    /// 旧守卫只匹配单行 `check_permission(&state.db, &claims,`，对 cargo fmt 折行后的
    /// 多行调用完全失明；B393 改造时正是靠这条盲区发现了 7 处残留。这里先去掉空白再判定。
    #[test]
    fn no_module_level_permission_entry_left() {
        let mut bad = Vec::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            let flat: String = src.chars().filter(|c| !c.is_whitespace()).collect();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            for needle in [
                "check_permission(",
                "ModulePermission::",
                "check_scm_code(&claims,\"scm:read\"",
                "check_scm_code(&claims,\"scm:write\"",
                "check_scm_code(&claims,\"scm:approve\"",
            ] {
                if flat.contains(needle) {
                    bad.push(format!("{name} 仍含 {needle}"));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "B393：检出模块级权限入口残留（声明/执行会再次分叉）：{bad:?}"
        );
    }

    #[test]
    fn destructive_deletes_require_admin() {
        for (file, declared) in [
            ("supplier.rs", "scm:supplier:admin"),
            ("purchase_order.rs", "scm:purchase-order:admin"),
        ] {
            let src = fs::read_to_string(scm_root().join("src/modules").join(file))
                .expect("读取模块文件失败");
            let fn_name = if file == "supplier.rs" {
                "delete_supplier"
            } else {
                "delete_order"
            };
            assert_eq!(
                enforced_code(&src, fn_name).as_deref(),
                Some(declared),
                "{file}::{fn_name} 必须是细码 {declared}"
            );
            let flat: String = src.chars().filter(|c| !c.is_whitespace()).collect();
            let needle = format!("check_scm_code(&claims,\"{declared}\")");
            assert!(
                flat.contains(&needle),
                "{file}::{fn_name} 必须是 {declared}（删除类操作不得被 write 码放行）"
            );
        }
    }

    #[test]
    fn check_scm_code_has_no_module_fallback() {
        let src = fs::read_to_string(scm_root().join("src/shared/permission.rs"))
            .expect("读取 shared/permission.rs 失败");
        for needle in [
            "pub fn check_scm_code",
            "claims.is_superuser",
            "claims.has_permission(\"scm:admin\")",
            "claims.has_permission(code)",
        ] {
            assert!(
                src.contains(needle),
                "check_scm_code 缺少关键分支：{needle}"
            );
        }
        for forbidden in ["ScmPermission", "ModulePermission", "to_shared", "legacy"] {
            assert!(
                !src.contains(forbidden),
                "B393：check_scm_code 不得再保留模块级兜底（出现 {forbidden}）"
            );
        }
    }
}
