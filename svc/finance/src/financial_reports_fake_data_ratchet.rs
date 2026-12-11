//! 棘轮：finance 报表订阅不得再凭空造数据，导出不得再回不存在的下载地址。
//!
//! 背景（B387）：`modules/financial_reports.rs` 的报表订阅 6 个 handler 曾是纯内存桩：
//! - `GET /reports/subscriptions` 用三条写死的中文订阅 + 伪造 UUID
//!   `00000000-0000-0000-0000-00000000000X` + 固定 recipients + 「last_run_at = 现在」，
//!   total 取伪造条数（分页只是切片幻觉）；
//! - `POST/PUT` 生成随机 UUID 回显「创建/更新成功」，一行都没落库；
//! - `DELETE` 未删任何数据却回 `deleted: true`；
//! - `POST .../send-now` 回 `status: "sent"`，但系统没有任何投递通道；
//! - `GET .../history` 每次伪造两条 `status: "success"` 的发送记录。
//!
//! 另有 `POST /reports/export/batch` 与 `GET /reports/export` 拼出 `/exports/...`
//! 地址并宣称「导出成功 / completed」，该路径无文件、无存储。
//!
//! 现全部改为：订阅真落 `finance.finance_report_subscriptions`（tenant_id + 软删 + FORCE RLS），
//! 投递/历史/批量导出按 `.not_implemented(..)` 诚实下线；单报表导出（`GET /reports/export`）
//! 改走真实 CSV 生成器 `build_statutory_report_csv`（真实账务查询，不再拼 `/exports/...` 假地址）。
//! 本棘轮把这些口径钉死。

const FINANCIAL_REPORTS: &str = include_str!("modules/financial_reports.rs");

/// 订阅配置必须来自真实表，不允许再出现内存里编的订阅清单。
#[test]
fn report_subscriptions_come_from_the_real_table() {
    for required in [
        "finance.finance_report_subscriptions",
        "INSERT INTO finance.finance_report_subscriptions",
        "UPDATE finance.finance_report_subscriptions",
        "deleted_at = now(), updated_at = now()",
    ] {
        assert!(
            FINANCIAL_REPORTS.contains(required),
            "报表订阅必须读写 finance.finance_report_subscriptions（缺少 `{required}`）"
        );
    }
    for forbidden in [
        // 伪造的订单式 UUID 段
        "00000000-0000-0000-0000-000000000001",
        // 曾经写死的中文订阅名
        "月度资产负债表订阅",
        "季度利润表订阅",
        "年度现金流量表订阅",
        // 「last_run_at = 现在」这种从未执行却声称刚跑过的字段
        "\"last_run_at\": now",
    ] {
        assert!(
            !FINANCIAL_REPORTS.contains(forbidden),
            "报表订阅不得再伪造数据（发现 `{forbidden}`）"
        );
    }
}

/// 订阅执行历史不得再伪造成功记录；执行记录表没打通就诚实说明。
#[test]
fn subscription_history_never_fabricates_success_rows() {
    assert!(
        !FINANCIAL_REPORTS.contains("\"status\": \"success\""),
        "订阅历史不得伪造 status=success 的发送记录"
    );
    assert!(
        FINANCIAL_REPORTS.contains("analytics.report_execution_records")
            && FINANCIAL_REPORTS.contains("订阅执行历史尚未接入"),
        "订阅历史必须显式说明执行记录表未接通（analytics.report_execution_records）"
    );
}

/// 立即发送不得在没有投递通道时回「已发送」。
#[test]
fn send_now_never_claims_sent_without_a_channel() {
    assert!(
        !FINANCIAL_REPORTS.contains("\"status\": \"sent\""),
        "send-now 不得在无投递通道时回 status=sent"
    );
    assert!(
        FINANCIAL_REPORTS.contains("报表订阅投递通道尚未接入"),
        "send-now 必须以 not_implemented 说明投递通道未接入"
    );
}

/// 导出不得再返回不存在的下载地址或 completed 任务。
#[test]
fn exports_never_return_fabricated_urls() {
    for forbidden in [
        "format!(\"/exports/{}_{}_{}.{}\"",
        "\"/exports/",
        "\"status\": \"completed\"",
        "批量导出成功",
    ] {
        assert!(
            !FINANCIAL_REPORTS.contains(forbidden),
            "导出不得伪造文件地址/任务状态（发现 `{forbidden}`）"
        );
    }
    // 单报表导出（GET /reports/export）已接入真实 CSV 生成器 build_statutory_report_csv，
    // 数据来自身份表/利润表的真实账务查询，不再要求“尚未实现”声明；
    // 因此改为正向断言：必须引用真实生成器，不得退回伪造下载地址。
    // 批量导出（POST /reports/export/batch）仍未实现真实文件生成与存储，必须保留显式声明。
    assert!(
        FINANCIAL_REPORTS.contains("批量导出尚未实现真实文件生成与存储"),
        "批量导出仍未实现真实文件生成与存储时，必须显式声明（不得伪造 200）"
    );
    assert!(
        FINANCIAL_REPORTS.contains("build_statutory_report_csv"),
        "单报表导出必须走真实 CSV 生成器 build_statutory_report_csv，不得退回伪造下载地址"
    );
    assert!(
        FINANCIAL_REPORTS.contains("ApiResponse::not_implemented"),
        "未实现的导出必须返回 not_implemented（501），不得用 200 掩盖"
    );
}

/// 订阅写路径必须显式处理提交失败，不能 `let _ = scope.commit().await;`。
#[test]
fn subscription_scope_commits_report_failure() {
    let section_start = FINANCIAL_REPORTS
        .find("// ========== Phase 4: 报表订阅 ==========")
        .expect("报表订阅小节缺失");
    let section_end = FINANCIAL_REPORTS
        .find("// ========== Phase 1: 报表生成 + 历史查询 ==========")
        .expect("报表订阅小节结束标记缺失");
    let section = &FINANCIAL_REPORTS[section_start..section_end];

    assert!(
        !section.contains("let _ = scope.commit().await;"),
        "订阅读写路径不得静默吞掉 commit 失败"
    );
    let reported = section.matches("提交失败: {e}").count();
    assert!(
        reported >= 6,
        "订阅 6 个 handler 的 commit 失败都要显式回错，当前只有 {reported} 处"
    );
}

/// 订阅入参必须白名单校验，不能任意字符串直落库。
#[test]
fn subscription_fields_are_validated_against_whitelists() {
    for required in [
        "SUBSCRIPTION_REPORT_TYPES",
        "SUBSCRIPTION_FREQUENCIES",
        "SUBSCRIPTION_FORMATS",
        "不支持的 report_type",
        "不支持的 frequency",
        "不支持的 format",
    ] {
        assert!(
            FINANCIAL_REPORTS.contains(required),
            "订阅入参白名单校验缺失（`{required}`）"
        );
    }
}
