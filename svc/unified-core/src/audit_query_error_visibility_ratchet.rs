//! 棘轮：审计日志查询/统计/导出不得把「取数失败」洗成 0 条 / 空列表 / 假时间。
//!
//! 背景（B386）：`audit_query.rs` 是审计台的数据源，此前有一整套静默降级：
//! - 21 处 `sp_begin(...).await.ok()`：子查询 savepoint 建不起来（事务已 aborted）时照样往下跑；
//! - `let total = total.unwrap_or(0)`：计数失败 → 「总计 0 条 + 200」；
//! - `items.unwrap_or_else(|e| { error!; Vec::new() })`：列表查询解码失败 → 「没有审计日志」；
//! - 六个 rollup（by_action / by_user ×3 / by_source / trend）失败时返回 `Vec::new()`，
//!   统计页图表全空但页面正常；
//! - 导出里 `unwrap_or(None)`（14 处）吞掉列解码失败，`unwrap_or_else(|_| Utc::now())`
//!   把解不出的时间伪造成「现在」，`serde_json::to_string_pretty(...).unwrap_or_else(|_| "[]")`
//!   把序列化失败变成「空导出」。
//!
//! 对审计系统最糟：出错时页面显示「这期间没有任何操作」，等于用「安静」冒充「干净」。
//! 现在全部改为显式错误（带 `audit.logs.*` / `audit.stats.*` / `audit.export.*` 上下文），
//! 结果集仍可为空（确实没数据）但失败必须 5xx。
//!
//! 本棘轮盯住：这些降级写法一旦被加回来就红。

const AUDIT_QUERY: &str = include_str!("modules/audit/audit_query.rs");

fn assert_absent(needle: &str, why: &str) {
    assert!(
        !AUDIT_QUERY.contains(needle),
        "审计查询不得出现 `{needle}`（{why}）：取数失败必须 return 错误，不能降级成 0/空/假值"
    );
}

#[test]
fn savepoints_must_report_creation_failure() {
    assert_absent("await.ok()", "savepoint / 子步骤失败被丢弃");
    let sites = AUDIT_QUERY.matches("sp_begin(&mut scope").count();
    assert_eq!(sites, 20, "预期 20 处 sp_begin 调用点");
    let handled = AUDIT_QUERY.matches("savepoint").count();
    assert!(
        handled >= sites * 2,
        "每个 sp_begin 都要有 tracing 日志 + 带 .savepoint 上下文的错误（sites={sites}, 命中={handled}）"
    );
}

#[test]
fn counts_and_lists_never_degrade_to_zero_or_empty() {
    for (needle, why) in [
        ("unwrap_or(0)", "计数失败被洗成 0"),
        ("unwrap_or_else(|e|", "查询失败降级成空集合"),
        ("unwrap_or_default()", "解码失败被洗成默认值"),
        ("unwrap_or(None)", "可选列解码失败被静默丢弃"),
    ] {
        assert_absent(needle, why);
    }
    // 统计结构体的空集合初始化是合法的「初值」，但不能出现在失败分支里：
    assert_eq!(
        AUDIT_QUERY.matches("Vec::new()").count(),
        4,
        "Vec::new() 只允许出现在 AuditLogStats 的初值（by_action/by_source/by_user/trend）"
    );
}

#[test]
fn commit_failures_are_not_swallowed() {
    assert_absent("let _ = scope.commit().await", "作用域提交失败被丢弃");
    let commits = AUDIT_QUERY.matches("scope.commit().await").count();
    let guarded = AUDIT_QUERY
        .matches("if let Err(e) = scope.commit().await")
        .count();
    assert_eq!(
        commits, guarded,
        "每处 commit 都必须 if let Err(e)（commits={commits}, guarded={guarded}）"
    );
    assert!(guarded >= 5, "预期至少 5 处提交点（查询/统计×3/导出）");
}

#[test]
fn rollups_return_results_with_context() {
    assert_eq!(
        AUDIT_QUERY
            .matches("-> Result<Vec<AuditLogCount>, TopemsError>")
            .count(),
        5,
        "by_action / by_user ×3 / by_source 五个 rollup 必须返回 Result"
    );
    assert_eq!(
        AUDIT_QUERY
            .matches("-> Result<Vec<AuditLogTrend>, TopemsError>")
            .count(),
        1,
        "trend rollup 必须返回 Result"
    );
    for ctx in [
        "audit.logs.permission.total",
        "audit.logs.permission.items",
        "audit.logs.login.total",
        "audit.logs.login.items",
        "audit.logs.audit.total",
        "audit.logs.audit.items",
        "audit.logs.audit.commit",
        "audit.stats.permission.total",
        "audit.stats.permission.today",
        "audit.stats.login.total",
        "audit.stats.login.today",
        "audit.stats.login.success",
        "audit.stats.audit.total",
        "audit.stats.audit.today",
        "audit.stats.audit.success",
        "audit.stats.top_action",
        "audit.stats.audit_by_user",
        "audit.stats.login_by_user",
        "audit.stats.permission_by_user",
        "audit.stats.by_source",
        "audit.stats.trend",
        "audit.export.commit",
        "audit.export.decode",
        "audit.export.created_at",
        "audit.export.json",
    ] {
        assert!(
            AUDIT_QUERY.contains(&format!("\"{ctx}\"")),
            "缺少取数失败的带上下文包装：{ctx}"
        );
    }
}

#[test]
fn export_never_fabricates_rows() {
    assert_absent("Utc::now()", "导出时间解码失败被伪造成「现在」");
    assert_absent(
        "serde_json::to_string_pretty(&items).unwrap_or_else",
        "导出序列化失败被洗成空数组",
    );
    assert!(
        AUDIT_QUERY.contains("审计导出序列化失败"),
        "导出 JSON 序列化失败必须回 5xx 并带明确文案"
    );
}

/// B390：未知 `source` 不得回落成 `audit_logs`。
///
/// 此前 `resolve_source` 用 `_ => "audit_logs"`，前端传 `finance_vouchers`、拼错
/// `permission_audit_log` 等都会安静地拿到审计主表结果——页面像成功，数据来自另一张表。
/// 现在未知来源必须 400，并且检查不能退回"默认值兜底"的写法。
#[test]
fn unknown_source_must_not_fall_back_to_audit_logs() {
    assert_absent(
        "_ => \"audit_logs\"",
        "未知 source 被静默回落成审计主表（假成功）",
    );
    assert_absent(
        "source.unwrap_or(\"audit_logs\")",
        "缺失 source 之外的输入不再允许默认成审计主表",
    );
    assert!(
        AUDIT_QUERY
            .contains("fn resolve_source(source: Option<&str>) -> Result<&'static str, String>"),
        "resolve_source 必须返回 Result，未知来源由 handler 转 400"
    );
    assert!(
        AUDIT_QUERY.contains("ApiResponse::bad_request(&msg)")
            || AUDIT_QUERY.contains("StatusCode::BAD_REQUEST"),
        "未知来源必须映射成 400（列表/统计/导出三处）"
    );
}
