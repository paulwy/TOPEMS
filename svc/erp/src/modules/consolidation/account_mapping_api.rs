//! 科目映射配置的查询与维护接口。
//!
//! 映射既是资产负债表归类依据，也是现金流量「哪些科目算现金」的唯一来源
//! （`cash_patterns`）。没有查询接口时，前端只能写死 1001/1002/1012 做录入提示，
//! 租户补了 cash 规则也看不见、改不了。

use axum::{
    extract::{Extension, Path, State},
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::account_mapping::{self, BalanceSide, FinField, Rule};
use super::common::{log_audit, require_action_permission};
use super::ApiState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountMappingRuleView {
    pub account_prefix: String,
    pub report_field: String,
    pub balance_side: String,
    /// `config` 表示来自租户配置，`default` 表示配置表为空、回落准则默认表
    pub source: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountMappingView {
    pub source: String,
    pub rules: Vec<AccountMappingRuleView>,
    /// 现金流量取数用的科目前缀（已去掉 `LIKE` 通配符）
    pub cash_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertAccountMappingRequest {
    pub account_prefix: String,
    /// `current_assets` / `cash` / `revenue` 等 `FinField` 取值
    pub report_field: String,
    /// `debit` / `credit` / `contra_debit`
    pub balance_side: String,
    pub note: Option<String>,
}

fn view_of(rule: &Rule, source: &str, note: Option<String>) -> AccountMappingRuleView {
    AccountMappingRuleView {
        account_prefix: rule.prefix.clone(),
        report_field: rule.field.as_str().to_string(),
        balance_side: rule.side.as_str().to_string(),
        source: source.to_string(),
        note,
    }
}

fn strip_pattern(patterns: &[String]) -> Vec<String> {
    patterns
        .iter()
        .map(|p| p.trim_end_matches('%').to_string())
        .collect()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/consolidation/account-mappings",
    tag = "Consolidation",
    responses((status = 200, description = "科目映射（含现金流量科目前缀）", body = ApiResponse<serde_json::Value>))
)]
pub async fn list_account_mappings(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        unreachable!("rls txn missing")
    };

    let configured: Vec<(String, String, String, Option<String>)> = match sqlx::query_as(
        r#"
        SELECT account_prefix, report_field, balance_side, note
        FROM erp.consolidation_account_mapping
        WHERE deleted_at IS NULL
          AND enabled
        ORDER BY account_prefix
        "#,
    )
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, "读取科目映射失败");
            return ApiResponse::from(TopemsError::DatabaseQuery(e.to_string()));
        }
    };

    let (rules, source) = if let Some(rules) = build_from_rows(&configured) {
        (rules, "config")
    } else {
        (account_mapping::default_rules(), "default")
    };

    let notes: std::collections::BTreeMap<&str, &str> = configured
        .iter()
        .filter_map(|(p, _, _, n)| n.as_deref().map(|n| (p.as_str(), n)))
        .collect();
    let views: Vec<AccountMappingRuleView> = rules
        .iter()
        .map(|r| {
            view_of(
                r,
                source,
                notes.get(r.prefix.as_str()).map(|s| (*s).to_string()),
            )
        })
        .collect();
    drop(guard);

    ApiResponse::success(
        serde_json::json!(AccountMappingView {
            source: source.to_string(),
            rules: views,
            cash_prefixes: strip_pattern(&account_mapping::cash_patterns(&rules)),
        }),
        "科目映射",
    )
}

fn build_from_rows(rows: &[(String, String, String, Option<String>)]) -> Option<Vec<Rule>> {
    if rows.is_empty() {
        return None;
    }
    let trimmed: Vec<(String, String, String)> = rows
        .iter()
        .map(|(p, f, s, _)| (p.clone(), f.clone(), s.clone()))
        .collect();
    let (rules, invalid) = account_mapping::rules_from_rows(&trimmed);
    if !invalid.is_empty() || rules.is_empty() {
        // 配置有非法行时不在读接口里修数据，交给写接口/报表生成显式报错。
        return None;
    }
    Some(rules)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:consolidation-report:write"])),
    path = "/api/erp/consolidation/account-mappings",
    tag = "Consolidation",
    request_body = serde_json::Value,
    responses((status = 200, description = "新增或更新一条科目映射", body = ApiResponse<serde_json::Value>))
)]
pub async fn upsert_account_mapping(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Json(req): Json<UpsertAccountMappingRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) =
        require_action_permission::<serde_json::Value>(&claims, "erp:consolidation-report:write")
    {
        return e.0;
    }

    let prefix = req.account_prefix.trim();
    if prefix.is_empty() || prefix.len() > 8 || !prefix.chars().all(|c| c.is_ascii_digit()) {
        return ApiResponse::bad_request(
            "account_prefix 必须是 1–8 位纯数字科目码前缀（如 1001、1002）",
        );
    }
    let Some(field) = FinField::from_code(&req.report_field) else {
        return ApiResponse::bad_request(
            "report_field 未知；可用取值见合并报表口径文档（如 current_assets / cash / revenue）",
        );
    };
    let Some(side) = BalanceSide::from_code(&req.balance_side) else {
        return ApiResponse::bad_request("balance_side 仅支持 debit / credit / contra_debit");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        unreachable!("rls txn missing")
    };

    let result = sqlx::query_scalar::<_, String>(
        r#"
        INSERT INTO erp.consolidation_account_mapping
        (id, tenant_id, account_prefix, report_field, balance_side, enabled, note, created_at, updated_at)
        VALUES (gen_random_uuid(),
                erp.group_tenant_of(NULLIF(current_setting('app.tenant_id', true), '')::UUID),
                $1, $2, $3, TRUE, $4, NOW(), NOW())
        ON CONFLICT (tenant_id, account_prefix) WHERE deleted_at IS NULL
        DO UPDATE SET report_field = EXCLUDED.report_field,
                      balance_side = EXCLUDED.balance_side,
                      enabled = TRUE,
                      note = EXCLUDED.note,
                      updated_at = NOW()
        RETURNING account_prefix
        "#,
    )
    .bind(prefix)
    .bind(field.as_str())
    .bind(side.as_str())
    .bind(&req.note)
    .fetch_one(&mut **txn)
    .await;

    let prefix_owned = match result {
        Ok(p) => p,
        Err(e) => {
            tracing::error!(error = %e, prefix, "写入科目映射失败");
            return ApiResponse::from(TopemsError::DatabaseQuery(e.to_string()));
        }
    };

    log_audit(
        &state.system_pool,
        "upsert",
        "consolidation_account_mapping",
        None,
        &headers,
    )
    .await;
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "account_prefix": prefix_owned,
            "report_field": field.as_str(),
            "balance_side": side.as_str(),
        }),
        "科目映射已保存",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:consolidation-report:write"])),
    path = "/api/erp/consolidation/account-mappings/{prefix}",
    tag = "Consolidation",
    params(("prefix" = String, Path, description = "科目前缀，如 1002")),
    responses((status = 200, description = "删除一条科目映射（软删除）", body = ApiResponse<serde_json::Value>))
)]
pub async fn delete_account_mapping(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(prefix): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) =
        require_action_permission::<serde_json::Value>(&claims, "erp:consolidation-report:write")
    {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        unreachable!("rls txn missing")
    };

    let affected = sqlx::query(
        r#"
        UPDATE erp.consolidation_account_mapping
        SET deleted_at = NOW(), updated_at = NOW()
        WHERE account_prefix = $1
          AND deleted_at IS NULL
        "#,
    )
    .bind(prefix.trim())
    .execute(&mut **txn)
    .await;

    let affected = match affected {
        Ok(r) => r.rows_affected(),
        Err(e) => {
            tracing::error!(error = %e, "删除科目映射失败");
            return ApiResponse::from(TopemsError::DatabaseQuery(e.to_string()));
        }
    };
    if affected == 0 {
        return ApiResponse::not_found("该科目前缀没有配置映射");
    }

    log_audit(
        &state.system_pool,
        "delete",
        "consolidation_account_mapping",
        None,
        &headers,
    )
    .await;
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({ "account_prefix": prefix }),
        "科目映射已删除",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_pattern_removes_only_trailing_wildcard() {
        let patterns = vec!["1001%".to_string(), "1002%".to_string()];
        assert_eq!(strip_pattern(&patterns), vec!["1001", "1002"]);
    }

    #[test]
    fn build_from_rows_falls_back_when_empty() {
        assert!(build_from_rows(&[]).is_none());
    }

    #[test]
    fn build_from_rows_rejects_unknown_field() {
        let rows = vec![(
            "1002".to_string(),
            "no_such_field".to_string(),
            "debit".to_string(),
            None,
        )];
        assert!(build_from_rows(&rows).is_none());
    }

    #[test]
    fn build_from_rows_keeps_valid_config() {
        let rows = vec![(
            "1002".to_string(),
            "cash".to_string(),
            "debit".to_string(),
            Some("银行存款".to_string()),
        )];
        let rules = build_from_rows(&rows);
        assert_eq!(rules.as_ref().map(|v| v.len()), Some(1));
        let rule = rules.as_deref().and_then(|v| v.first());
        assert_eq!(rule.map(|r| r.field), Some(FinField::Cash));
        assert_eq!(rule.map(|r| r.side), Some(BalanceSide::Debit));
    }
}
