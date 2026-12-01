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

    /// B415 债务登记：这些 main 侧并行批次新增的模块仍在走模块级 check_permission，
    /// 尚未映射到细码（细分域码未入典，硬改会造出不可授予的码）。棘轮要求：
    /// ①不得出现名单外的新文件名；②名单里的文件一旦改造完必须从名单删除（否则测试报陈旧项）。
    const LEGACY_MODULE_CHECK_DEBT: &[&str] = &[
    // 2026-12-01 合并并行 main 时清零：B415 名单内 12 个模块已全部改成细码
    // check_scm_code（allocation_batch/quota_allocation → scm:supplier-quota，
    // incoming_return_followup → scm:incoming-notice，mrp_suggestion_coverage →
    // scm:mrp，order_fulfillment/return_followup_closure/purchase_order_integrity →
    // scm:purchase-order，requisition_integrity → scm:purchase-requisition，
    // supplier_quality_alert → scm:supplier，inspection_* → scm:purchase-order）。
    // 再出现模块级 check_permission 即视为回退，棘轮直接红。
];

    #[test]
    fn all_scm_handlers_use_code_level_check() {
        let mut leftovers = Vec::new();
        for path in module_files() {
            let src = fs::read_to_string(&path).expect("读取模块文件失败");
            if src.contains("check_permission(&state.db, &claims,") {
                leftovers.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
        let unexpected: Vec<&String> = leftovers
            .iter()
            .filter(|f| !LEGACY_MODULE_CHECK_DEBT.contains(&f.as_str()))
            .collect();
        assert!(
            unexpected.is_empty(),
            "出现未登记的模块级 check_permission（声明与执行会再次分叉）：{unexpected:?}；如确属存量债务请登记到 LEGACY_MODULE_CHECK_DEBT 并挂 B415"
        );
        let mut stale: Vec<&str> = LEGACY_MODULE_CHECK_DEBT
            .iter()
            .copied()
            .filter(|f| !leftovers.iter().any(|l| l == f))
            .collect();
        stale.sort_unstable();
        assert!(
            stale.is_empty(),
            "B415 债务名单存在已改造完/已删除的陈旧项，请删除：{stale:?}"
        );
    }

    #[test]
    fn destructive_deletes_require_admin() {
        for (file, declared, legacy) in [
            ("supplier.rs", "scm:supplier:admin", "ModulePermission::All"),
            (
                "purchase_order.rs",
                "scm:purchase-order:admin",
                "ModulePermission::All",
            ),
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
            let needle = format!("check_scm_code(&claims,\"{declared}\",&{legacy})");
            assert!(
                flat.contains(&needle),
                "{file}::{fn_name} 的兼容码必须是 {legacy}（删除类操作不得被 write 码放行）"
            );
        }
    }

    #[test]
    fn check_scm_code_helper_keeps_legacy_compat_order() {
        let src = fs::read_to_string(scm_root().join("src/shared/permission.rs"))
            .expect("读取 shared/permission.rs 失败");
        for needle in [
            "pub fn check_scm_code",
            "claims.is_superuser",
            "claims.has_permission(\"scm:admin\")",
            "claims.has_permission(code)",
            "claims.has_permission(&legacy.to_shared().to_string())",
            "权限不足：需要 {} 权限",
        ] {
            assert!(
                src.contains(needle),
                "check_scm_code 缺少关键分支：{needle}"
            );
        }
    }
}
