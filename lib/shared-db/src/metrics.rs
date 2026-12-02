//! 指标类查询的降级宏。
//!
//! 仪表盘 / 统计页上的 `COUNT(*)` / `SUM(...)` / `AVG(...)` 读不到时降级为 0，
//! 业务上可以接受；但「降级」本身必须留痕。2026-11 的 `public.alerts` 被删事故里，
//! 监控页静默显示 0、没有任何日志，故障被藏了两周才被发现。
//!
//! 统一用这里的宏，保证：
//! - 失败一定进 `tracing::warn!`（带 metric 名和错误），
//! - 代码形状被 `scripts/ci/check-silent-fallback.mjs` 识别为「已留痕」，
//!   不会再被当成静默归零。
//!
//! 用法：
//! ```ignore
//! let total: i64 = metric_count!(&mut *scope, "supplier_total", "SELECT COUNT(*) FROM srm.suppliers");
//! let amount: f64 = metric_f64!(&mut *scope, "order_amount", "SELECT COALESCE(SUM(total_amount), 0) FROM srm.purchase_orders");
//! let rows: Vec<(String, i64)> = metric_rows!((String, i64); &mut *scope, "supplier_by_status", "SELECT status, COUNT(*) FROM srm.suppliers GROUP BY status");
//! ```

/// COUNT 类指标：失败降级 0。
#[macro_export]
macro_rules! metric_count {
    ($exec:expr, $label:expr, $sql:expr $(,)?) => {{
        match ::sqlx::query_scalar::<_, i64>($sql).fetch_one($exec).await {
            Ok(v) => v,
            Err(e) => {
                ::tracing::warn!(error = %e, metric = $label, "指标查询失败，降级为 0");
                0
            }
        }
    }};
}

/// SUM / AVG 类指标：失败降级 0.0（含 SQL 返回 NULL 的情况）。
#[macro_export]
macro_rules! metric_f64 {
    ($exec:expr, $label:expr, $sql:expr $(,)?) => {{
        match ::sqlx::query_scalar::<_, ::core::option::Option<f64>>($sql)
            .fetch_one($exec)
            .await
        {
            Ok(v) => v.unwrap_or(0.0),
            Err(e) => {
                ::tracing::warn!(error = %e, metric = $label, "指标查询失败，降级为 0");
                0.0
            }
        }
    }};
}

/// 分组统计类指标（`GROUP BY` 明细）：失败降级空集。
#[macro_export]
macro_rules! metric_rows {
    ($ty:ty; $exec:expr, $label:expr, $sql:expr $(,)?) => {{
        match ::sqlx::query_as::<_, $ty>($sql).fetch_all($exec).await {
            Ok(v) => v,
            Err(e) => {
                ::tracing::warn!(error = %e, metric = $label, "指标明细查询失败，降级为空集");
                ::std::vec::Vec::new()
            }
        }
    }};
}
