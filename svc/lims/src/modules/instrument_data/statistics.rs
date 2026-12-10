use axum::extract::State;
use axum::Extension;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

use super::models::{InstrumentDataStatistics, ProtocolStat};

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:instrument_data/statistics:read"])),
    path = "/instrument-data/statistics",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "instrument_data/statistics"
)]
pub async fn get_instrument_data_statistics(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<InstrumentDataStatistics> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 仪器数据统计读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取统计数据失败");
        }
    };

    let total_data_row =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM lims.qa_lims_instrument_data")
            .fetch_one(&mut scope)
            .await;
    let total_data: i64 = match total_data_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let today_count_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM lims.qa_lims_instrument_data WHERE created_at >= CURRENT_DATE",
    )
    .fetch_one(&mut scope)
    .await;
    let today_count: i64 = match today_count_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let success_count_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM lims.qa_lims_instrument_data WHERE status = 'parsed'",
    )
    .fetch_one(&mut scope)
    .await;
    let success_count: i64 = match success_count_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let failed_count_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM lims.qa_lims_instrument_data WHERE status = 'parse_failed'",
    )
    .fetch_one(&mut scope)
    .await;
    let failed_count: i64 = match failed_count_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let pending_count_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM lims.qa_lims_instrument_data WHERE status = 'pending' OR status = 'collected'",
    )
    .fetch_one(&mut scope)
    .await;
    let pending_count: i64 = match pending_count_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let total_tasks_row =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM lims.qa_lims_collection_tasks")
            .fetch_one(&mut scope)
            .await;
    let total_tasks: i64 = match total_tasks_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let running_tasks_row = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM lims.qa_lims_collection_tasks WHERE status = 'active'",
    )
    .fetch_one(&mut scope)
    .await;
    let running_tasks: i64 = match running_tasks_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let total_rules_row =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM lims.qa_lims_parse_rules")
            .fetch_one(&mut scope)
            .await;
    let total_rules: i64 = match total_rules_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "仪器数据统计计数查询失败");
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let protocol_rows = match sqlx::query(
        r#"
        SELECT protocol, COUNT(*) as count 
        FROM lims.qa_lims_instrument_data 
        GROUP BY protocol 
        ORDER BY count DESC
        "#,
    )
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询仪器数据协议分布失败: {}", e);
            return ApiResponse::server_error("获取统计数据失败，请重试");
        }
    };

    let protocol_distribution: Vec<ProtocolStat> = protocol_rows
        .into_iter()
        .map(|row| ProtocolStat {
            protocol: row.get("protocol"),
            count: row.get("count"),
        })
        .collect();

    let stats = InstrumentDataStatistics {
        total_data_count: total_data,
        today_count,
        success_count,
        failed_count,
        pending_count,
        total_tasks,
        running_tasks,
        total_rules,
        protocol_distribution: Some(protocol_distribution),
        instrument_distribution: None,
    };

    let _ = scope.commit().await;

    ApiResponse::success(stats, "获取统计数据成功")
}

// ============================================================================
// 仪器数据统计纯函数
// ============================================================================

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 计算解析成功率（0.0 ~ 1.0），分母为 0 时返回 0
pub fn compute_parse_success_rate(success_count: i64, total_count: i64) -> f64 {
    if total_count <= 0 {
        return 0.0;
    }
    let sc = success_count.max(0) as f64;
    let tc = total_count as f64;
    (sc / tc * 10000.0).round() / 10000.0
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 给定协议分布，计算占比最高的协议名 + 占比（0.0~1.0）
/// 分布为空时返回 None
pub fn top_protocol(distribution: &[ProtocolStat]) -> Option<(&str, f64)> {
    let total: i64 = distribution.iter().map(|p| p.count).sum();
    if total <= 0 {
        return None;
    }
    let top = distribution.iter().max_by_key(|p| p.count)?;
    let ratio = (top.count as f64 / total as f64 * 10000.0).round() / 10000.0;
    Some((top.protocol.as_str(), ratio))
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 从分布向量计算每个协议的百分比（0~100，保留 2 位小数）
pub fn protocol_percentages(distribution: &[ProtocolStat]) -> Vec<(String, f64)> {
    let total: i64 = distribution.iter().map(|p| p.count).sum();
    if total <= 0 {
        return distribution
            .iter()
            .map(|p| (p.protocol.clone(), 0.0))
            .collect();
    }
    distribution
        .iter()
        .map(|p| {
            let pct = (p.count as f64 / total as f64 * 10000.0).round() / 100.0;
            (p.protocol.clone(), pct)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(protocol: &str, count: i64) -> ProtocolStat {
        ProtocolStat {
            protocol: protocol.to_string(),
            count,
        }
    }

    #[test]
    fn test_parse_success_rate_happy() {
        let r = compute_parse_success_rate(80, 100);
        assert!((r - 0.8).abs() < 1e-9);
    }

    #[test]
    fn test_parse_success_rate_zero_total() {
        assert!((compute_parse_success_rate(0, 0) - 0.0).abs() < 1e-9);
        assert!((compute_parse_success_rate(5, 0) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn test_parse_success_rate_negative_success_capped_zero() {
        assert!((compute_parse_success_rate(-10, 100) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn test_parse_success_rate_perfect() {
        assert!((compute_parse_success_rate(50, 50) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_top_protocol_basic() {
        let dist = vec![mk("JSON", 40), mk("HL7", 35), mk("ASTM", 25)];
        let (proto, ratio) = top_protocol(&dist).unwrap();
        assert_eq!(proto, "JSON");
        assert!((ratio - 0.4).abs() < 1e-9);
    }

    #[test]
    fn test_top_protocol_empty_none() {
        let dist: Vec<ProtocolStat> = vec![];
        assert_eq!(top_protocol(&dist), None);
    }

    #[test]
    fn test_top_protocol_zero_counts_none() {
        let dist = vec![mk("JSON", 0), mk("HL7", 0)];
        assert_eq!(top_protocol(&dist), None);
    }

    #[test]
    fn test_protocol_percentages_normal() {
        let dist = vec![mk("JSON", 25), mk("HL7", 25)];
        let pct = protocol_percentages(&dist);
        assert_eq!(pct.len(), 2);
        for (_, p) in &pct {
            assert!((*p - 50.0).abs() < 1e-2);
        }
    }

    #[test]
    fn test_protocol_percentages_empty_returns_zeros() {
        let dist = vec![mk("JSON", 0), mk("HL7", 0)];
        let pct = protocol_percentages(&dist);
        assert!(pct.iter().all(|(_, p)| *p == 0.0));
    }

    // ---- compute_parse_success_rate 补充 ----
    #[test]
    fn success_rate_zero_total() {
        assert_eq!(compute_parse_success_rate(10, 0), 0.0);
        assert_eq!(compute_parse_success_rate(10, -1), 0.0);
    }

    #[test]
    fn success_rate_negative_success_clamped() {
        assert_eq!(compute_parse_success_rate(-5, 10), 0.0);
    }

    #[test]
    fn success_rate_rounding() {
        // 1/3 ≈ 0.3333（4 位小数）
        assert_eq!(compute_parse_success_rate(1, 3), 0.3333);
    }

    // ---- top_protocol ----
    #[test]
    fn top_protocol_empty_none() {
        assert_eq!(top_protocol(&[]), None);
    }

    #[test]
    fn top_protocol_picks_max() {
        let dist = vec![
            ProtocolStat {
                protocol: "json".to_string(),
                count: 10,
            },
            ProtocolStat {
                protocol: "hl7".to_string(),
                count: 30,
            },
            ProtocolStat {
                protocol: "astm".to_string(),
                count: 20,
            },
        ];
        let (name, ratio) = top_protocol(&dist).unwrap();
        assert_eq!(name, "hl7");
        assert_eq!(ratio, 0.5);
    }

    // ---- protocol_percentages ----
    #[test]
    fn percentages_empty_all_zero() {
        let out = protocol_percentages(&[]);
        assert!(out.is_empty());
    }

    #[test]
    fn percentages_normal() {
        let dist = vec![
            ProtocolStat {
                protocol: "json".to_string(),
                count: 25,
            },
            ProtocolStat {
                protocol: "hl7".to_string(),
                count: 75,
            },
        ];
        let out = protocol_percentages(&dist);
        assert_eq!(out[0].1, 25.0);
        assert_eq!(out[1].1, 75.0);
    }
}
