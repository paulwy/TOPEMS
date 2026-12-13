//! 财务看板统计集成测试
//!
//! 运行命令：
//! ```bash
//! cargo test -p topems-finance --test dashboard_integration -- --ignored
//! ```
//!
//! 仅在本地 finance 服务已启动时执行；服务不可用则自动跳过（与其它 v5x 集成测试同口径）。

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::TestContext;
use serde_json::Value;

/// 看板响应里必须返回数值的统计字段。
const STATS_FIELDS: &[&str] = &[
    "total_vouchers",
    "draft_vouchers",
    "submitted_vouchers",
    "approved_vouchers",
    "posted_vouchers",
    "total_payments",
    "pending_payments",
    "total_receivables",
    "overdue_receivables",
    "total_payables",
    "overdue_payables",
    "pending_approvals",
];

#[tokio::test]
#[ignore = "需要本地 finance 服务运行；服务不可用则 skip"]
async fn test_get_dashboard_stats() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let (status, resp) = ctx.request("GET", "/dashboard", None).await;

    assert_eq!(status, 200, "财务看板应该返回 200");
    assert!(
        resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true，实际: {resp}"
    );

    let data: &Value = resp.get("data").unwrap_or(&Value::Null);
    for field in STATS_FIELDS {
        assert!(data.get(field).is_some(), "看板 data 缺少字段 {field}");
        assert!(
            data[field].is_number(),
            "看板字段 {field} 应为数值，实际: {}",
            data[field]
        );
    }

    // 计数口径一致性：各状态凭证数之和不应超过凭证总数。
    let status_sum = data["draft_vouchers"].as_i64().unwrap_or(0)
        + data["submitted_vouchers"].as_i64().unwrap_or(0)
        + data["approved_vouchers"].as_i64().unwrap_or(0)
        + data["posted_vouchers"].as_i64().unwrap_or(0);
    let total = data["total_vouchers"].as_i64().unwrap_or(0);
    assert!(
        status_sum <= total,
        "各状态凭证数之和 {status_sum} 不应超过凭证总数 {total}"
    );
}
