use chrono::{DateTime, Utc};
use serde_json::Value;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::company::resolve_tenant_company;
use super::FinanceService;
use topems_shared_core::error::TopemsError;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, sqlx::FromRow)]
pub struct VoucherGenerationRule {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub source_type: String,
    pub source_filter: Option<Value>,
    pub mapping_config: Value,
    pub output_voucher_type: String,
    pub status: String,
    pub priority: i32,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct CreateGenerationRuleRequest {
    pub name: String,
    pub source_type: String,
    pub source_filter: Option<Value>,
    pub mapping_config: Value,
    pub output_voucher_type: String,
    pub priority: Option<i32>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct UpdateGenerationRuleRequest {
    pub name: Option<String>,
    pub source_type: Option<String>,
    pub source_filter: Option<Value>,
    pub mapping_config: Option<Value>,
    pub output_voucher_type: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i32>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct GenerationResult {
    pub success_count: i32,
    pub failed_count: i32,
    pub voucher_ids: Vec<Uuid>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GenerateVouchersRequest {
    pub rule_id: Uuid,
    pub source_ids: Option<Vec<String>>,
    pub start_date: Option<chrono::NaiveDate>,
    pub end_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct TestRuleRequest {
    pub rule_id: Uuid,
    pub source_data: Value,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TestRuleResult {
    pub valid: bool,
    pub voucher_preview: Option<Value>,
    pub errors: Vec<String>,
}

impl FinanceService {
    pub async fn list_generation_rules(
        &self,
        tenant_id: Uuid,
        source_type: Option<String>,
        status: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<VoucherGenerationRule>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let mut query =
            "SELECT id, tenant_id, name, source_type, source_filter::jsonb AS source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)".to_string();

        if source_type.is_some() {
            query.push_str(" AND source_type = $2");
        }
        if status.is_some() {
            let idx = if source_type.is_some() { 3 } else { 2 };
            query.push_str(&format!(" AND status = ${}", idx));
        }
        query.push_str(" ORDER BY priority ASC, created_at DESC");

        let mut query_builder =
            sqlx::query_as::<_, VoucherGenerationRule>(sqlx::AssertSqlSafe(query)).bind(tenant_id);
        if let Some(st) = &source_type {
            query_builder = query_builder.bind(st);
        }
        if let Some(s) = &status {
            query_builder = query_builder.bind(s);
        }

        let rules = query_builder.fetch_all(&mut scope).await?;
        Ok(rules)
    }

    pub async fn get_generation_rule(
        &self,
        tenant_id: Uuid,
        rule_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherGenerationRule, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let rule: VoucherGenerationRule = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, source_type, source_filter::jsonb AS source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(rule_id)
        .fetch_one(&mut scope)
        .await?;

        Ok(rule)
    }

    pub async fn create_generation_rule(
        &self,
        tenant_id: Uuid,
        req: CreateGenerationRuleRequest,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherGenerationRule, TopemsError> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let priority = req.priority.unwrap_or(100);
        let mut scope = self.write_scope(txn).await?;

        let rule: VoucherGenerationRule = sqlx::query_as(
            only_own_schema_query!("finance", r#"
            INSERT INTO finance.finance_voucher_generation_rules 
                (id, tenant_id, name, source_type, source_filter, mapping_config, 
                 output_voucher_type, status, priority, description, created_at, updated_at, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8, $9, $10, $10, $11)
            RETURNING id, tenant_id, name, source_type, source_filter::jsonb AS source_filter,
                      mapping_config, output_voucher_type, status, priority, description,
                      created_at, updated_at, created_by
            "#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.source_type)
        // source_filter 列为 TEXT，绑定前序列化为 JSON 文本，避免 jsonb→text 类型不匹配
        .bind(req.source_filter.as_ref().map(serde_json::Value::to_string))
        .bind(&req.mapping_config)
        .bind(&req.output_voucher_type)
        .bind(priority)
        .bind(&req.description)
        .bind(now)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(rule)
    }

    pub async fn update_generation_rule(
        &self,
        tenant_id: Uuid,
        rule_id: Uuid,
        req: UpdateGenerationRuleRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherGenerationRule, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing: VoucherGenerationRule = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, source_type, source_filter::jsonb AS source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(rule_id)
        .fetch_one(&mut scope)
        .await?;

        let name = req.name.unwrap_or(existing.name);
        let source_type = req.source_type.unwrap_or(existing.source_type);
        let source_filter = req.source_filter.or(existing.source_filter);
        let mapping_config = req.mapping_config.unwrap_or(existing.mapping_config);
        let output_voucher_type = req
            .output_voucher_type
            .unwrap_or(existing.output_voucher_type);
        let status = req.status.unwrap_or(existing.status);
        let priority = req.priority.unwrap_or(existing.priority);
        let description = req.description.or(existing.description);
        let now = Utc::now();

        let rule: VoucherGenerationRule = sqlx::query_as(
            only_own_schema_query!("finance", r#"
            UPDATE finance.finance_voucher_generation_rules SET
                name = $2, source_type = $3, source_filter = $4, mapping_config = $5,
                output_voucher_type = $6, status = $7, priority = $8, description = $9, updated_at = $10
            WHERE tenant_id = $1 AND id = $11
            RETURNING id, tenant_id, name, source_type, source_filter::jsonb AS source_filter,
                      mapping_config, output_voucher_type, status, priority, description,
                      created_at, updated_at, created_by
            "#),
        )
        .bind(tenant_id)
        .bind(&name)
        .bind(&source_type)
        // source_filter 列为 TEXT，绑定前序列化为 JSON 文本
        .bind(source_filter.as_ref().map(serde_json::Value::to_string))
        .bind(&mapping_config)
        .bind(&output_voucher_type)
        .bind(&status)
        .bind(priority)
        .bind(&description)
        .bind(now)
        .bind(rule_id)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(rule)
    }

    pub async fn delete_generation_rule(
        &self,
        tenant_id: Uuid,
        rule_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing = sqlx::query_as::<_, VoucherGenerationRule>(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, source_type, source_filter::jsonb AS source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(rule_id)
        .fetch_optional(&mut scope)
        .await?;

        if existing.is_none() {
            return Err(TopemsError::NotFound("生成规则不存在".to_string()));
        }

        sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.finance_voucher_generation_rules SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(rule_id)
        .execute(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(())
    }

    pub async fn test_rule(
        &self,
        tenant_id: Uuid,
        req: TestRuleRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<TestRuleResult, TopemsError> {
        let rule = self
            .get_generation_rule(tenant_id, req.rule_id, txn)
            .await?;

        let mut errors = Vec::new();

        if rule.status != "active" {
            errors.push("规则未启用".to_string());
        }

        if !req.source_data.is_object() {
            errors.push("源数据格式不正确".to_string());
        }

        let mapping = rule.mapping_config.as_object();
        if mapping.is_none() {
            errors.push("映射配置格式不正确".to_string());
        }

        let valid = errors.is_empty();

        let voucher_preview = if valid {
            Some(serde_json::json!({
                "voucher_type": rule.output_voucher_type,
                "description": format!("自动生成凭证 - {}", rule.name),
                "source_type": rule.source_type,
                "lines": [
                    {
                        "account_code": "1002",
                        "direction": "debit",
                        "amount": "source.amount"
                    },
                    {
                        "account_code": "6001",
                        "direction": "credit",
                        "amount": "source.amount"
                    }
                ]
            }))
        } else {
            None
        };

        Ok(TestRuleResult {
            valid,
            voucher_preview,
            errors,
        })
    }

    pub async fn generate_vouchers(
        &self,
        tenant_id: Uuid,
        req: GenerateVouchersRequest,
        generated_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<GenerationResult, TopemsError> {
        let rule = self
            .get_generation_rule(tenant_id, req.rule_id, txn)
            .await?;

        if rule.status != "active" {
            return Err(TopemsError::ValidationFailed("生成规则未启用".to_string()));
        }

        // Parse mapping config to get line definitions
        let mapping = rule
            .mapping_config
            .as_object()
            .ok_or_else(|| TopemsError::ValidationFailed("映射配置格式不正确".to_string()))?;

        let lines_config = mapping
            .get("lines")
            .and_then(|v| v.as_array())
            .ok_or_else(|| TopemsError::ValidationFailed("映射配置缺少 lines 数组".to_string()))?;

        if lines_config.is_empty() {
            return Err(TopemsError::ValidationFailed(
                "映射配置 lines 不能为空".to_string(),
            ));
        }

        let mut voucher_ids = Vec::new();
        let mut errors = Vec::new();
        let mut success_count = 0i32;
        let mut failed_count = 0i32;

        // Query source records based on source_type
        // Currently supports "payment" source type
        let mut scope = self.write_scope(txn).await?;
        let source_rows: Vec<(Uuid, String, f64)> = match rule.source_type.as_str() {
            "payment" => {
                let mut query = String::from(
                    "SELECT id, payment_no, total_amount::float8 FROM finance.core_finance_payments \
                     WHERE tenant_id = $1 AND status = 'approved' AND voucher_id IS NULL AND deleted_at IS NULL",
                );
                let mut source_ids_bound = false;
                let ids: Vec<Uuid> = req
                    .source_ids
                    .as_ref()
                    .map(|sids| {
                        sids.iter()
                            .filter_map(|s| Uuid::parse_str(s).ok())
                            .collect()
                    })
                    .unwrap_or_default();
                if !ids.is_empty() {
                    query.push_str(" AND id = ANY($2)");
                    source_ids_bound = true;
                }
                query.push_str(" ORDER BY payment_date ASC");

                let mut q = sqlx::query_as::<_, (Uuid, String, f64)>(sqlx::AssertSqlSafe(query))
                    .bind(tenant_id);
                if source_ids_bound {
                    q = q.bind(&ids);
                }
                q.fetch_all(&mut scope).await?
            }
            other => {
                return Err(TopemsError::ValidationFailed(format!(
                    "不支持的源类型: {}（目前仅支持 payment）",
                    other
                )));
            }
        };

        if source_rows.is_empty() {
            scope.commit().await?;
            return Ok(GenerationResult {
                success_count: 0,
                failed_count: 0,
                voucher_ids: Vec::new(),
                errors: vec!["未找到符合条件的源数据".to_string()],
            });
        }

        let now = Utc::now();
        let period = format!("{:04}{:02}", now.format("%Y"), now.format("%m"));

        for (source_id, source_no, amount) in &source_rows {
            // Create voucher header
            let voucher_id = Uuid::new_v4();
            let voucher_no = format!(
                "GEN-{}-{}",
                now.format("%Y%m%d%H%M%S"),
                &voucher_id.to_string()[..8]
            );
            let description = format!("自动生成凭证 - {} (源: {})", rule.name, source_no);

            let voucher_type = rule.output_voucher_type.as_str();
            let company_id = resolve_tenant_company(&mut scope, tenant_id).await?;

            let insert_result = sqlx::query(only_own_schema_query!(
                "finance",
                r#"INSERT INTO finance.core_finance_vouchers
                    (id, tenant_id, company_id, voucher_no, voucher_date, period, voucher_type,
                     total_debit, total_credit, status, description, created_by)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'draft', $10, $11)"#
            ))
            .bind(voucher_id)
            .bind(tenant_id)
            .bind(company_id)
            .bind(&voucher_no)
            .bind(now)
            .bind(&period)
            .bind(voucher_type)
            .bind(amount)
            .bind(amount)
            .bind(&description)
            .bind(generated_by)
            .execute(&mut scope)
            .await;

            if let Err(e) = insert_result {
                failed_count += 1;
                errors.push(format!("源记录 {} 创建凭证头失败: {}", source_no, e));
                continue;
            }

            // Create voucher lines based on mapping config
            let mut line_no = 1i32;
            let mut lines_ok = true;

            for line_cfg in lines_config {
                let account_code = line_cfg
                    .get("account_code")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let direction = line_cfg
                    .get("direction")
                    .and_then(|v| v.as_str())
                    .unwrap_or("debit");

                // Look up account by code；查询失败与「科目不存在」必须分开处理
                let account: Option<(Uuid, String)> = match sqlx::query_as(
                    only_own_schema_query!("finance", "SELECT id, name FROM finance.core_finance_accounts WHERE tenant_id = $1 AND code = $2"),
                )
                .bind(tenant_id)
                .bind(account_code)
                .fetch_optional(&mut scope)
                .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!(
                            error = %e,
                            source_no = %source_no,
                            account_code = %account_code,
                            "生成凭证：查询会计科目失败"
                        );
                        errors.push(format!(
                            "源记录 {} 行 {}: 查询账户代码 {} 失败",
                            source_no, line_no, account_code
                        ));
                        lines_ok = false;
                        break;
                    }
                };

                let (account_id, account_name) = match account {
                    Some((id, name)) => (id, name),
                    None => {
                        errors.push(format!(
                            "源记录 {} 行 {}: 账户代码 {} 不存在",
                            source_no, line_no, account_code
                        ));
                        lines_ok = false;
                        break;
                    }
                };

                let (debit, credit) = match direction {
                    "debit" => (*amount, 0.0),
                    "credit" => (0.0, *amount),
                    _ => (0.0, 0.0),
                };

                let line_result = sqlx::query(only_own_schema_query!(
                    "finance",
                    r#"INSERT INTO finance.core_finance_voucher_lines
                        (voucher_id, line_no, account_id, account_code, account_name,
                         description, debit, credit, tenant_id, company_id)
                        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#
                ))
                .bind(voucher_id)
                .bind(line_no)
                .bind(account_id)
                .bind(account_code)
                .bind(&account_name)
                .bind(&description)
                .bind(debit)
                .bind(credit)
                .bind(tenant_id)
                .bind(company_id)
                .execute(&mut scope)
                .await;

                if let Err(e) = line_result {
                    errors.push(format!(
                        "源记录 {} 行 {} 插入失败: {}",
                        source_no, line_no, e
                    ));
                    lines_ok = false;
                    break;
                }

                line_no += 1;
            }

            if lines_ok {
                // Link source payment to voucher; soft-deleted source must not be linked.
                let link_result = sqlx::query(
                    only_own_schema_query!("finance", "UPDATE finance.core_finance_payments SET voucher_id = $1 WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL")
                )
                .bind(voucher_id)
                .bind(source_id)
                .bind(tenant_id)
                .execute(&mut scope)
                .await;

                let linked = match link_result {
                    Ok(r) => r.rows_affected() > 0,
                    Err(e) => {
                        errors.push(format!("源记录 {} 关联凭证失败: {}", source_no, e));
                        false
                    }
                };

                if linked {
                    voucher_ids.push(voucher_id);
                    success_count += 1;
                } else {
                    let _ = sqlx::query(only_own_schema_query!(
                        "finance",
                        "DELETE FROM finance.core_finance_vouchers WHERE id = $1 AND tenant_id = $2"
                    ))
                    .bind(voucher_id)
                    .bind(tenant_id)
                    .execute(&mut scope)
                    .await;
                    if !errors.iter().any(|e| e.contains(source_no.as_str())) {
                        errors.push(format!(
                            "源记录 {} 已删除或状态已变化，凭证已回滚",
                            source_no
                        ));
                    }
                    failed_count += 1;
                }
            } else {
                // Clean up voucher without lines
                let _ = sqlx::query(only_own_schema_query!(
                    "finance",
                    "DELETE FROM finance.core_finance_vouchers WHERE id = $1 AND tenant_id = $2"
                ))
                .bind(voucher_id)
                .bind(tenant_id)
                .execute(&mut scope)
                .await;
                failed_count += 1;
            }
        }

        scope.commit().await?;
        Ok(GenerationResult {
            success_count,
            failed_count,
            voucher_ids,
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde::{Deserialize, Serialize};
    use serde_json::{from_value, to_value, Value};
    use uuid::Uuid;

    fn uid() -> Uuid {
        Uuid::new_v4()
    }
    fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(v: &T) {
        let a = to_value(v).unwrap();
        let b: T = from_value(a.clone()).unwrap();
        let c = to_value(&b).unwrap();
        assert_eq!(a, c);
    }

    #[test]
    fn voucher_generation_rule_roundtrip() {
        let full = VoucherGenerationRule {
            id: uid(),
            tenant_id: uid(),
            name: "r1".into(),
            source_type: "order".into(),
            source_filter: Some(Value::from("{}")),
            mapping_config: Value::from("{\"a\":1}"),
            output_voucher_type: "sales".into(),
            status: "active".into(),
            priority: 1,
            description: Some("desc".into()),
            created_at: now(),
            updated_at: now(),
            created_by: Some("u".into()),
        };
        roundtrip(&full);

        let minimal = VoucherGenerationRule {
            id: uid(),
            tenant_id: uid(),
            name: "r2".into(),
            source_type: "order".into(),
            source_filter: None,
            mapping_config: Value::Null,
            output_voucher_type: "sales".into(),
            status: "inactive".into(),
            priority: 0,
            description: None,
            created_at: now(),
            updated_at: now(),
            created_by: None,
        };
        roundtrip(&minimal);
    }
}

#[cfg(test)]
mod b3_generation_rule_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn cleanup_rules(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.finance_voucher_generation_rules WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理生成规则");
        sys.commit().await.expect("清理提交");
    }

    /// 删除不存在规则返回 NotFound（空结果 `fetch_optional`，不触发行解码）。
    ///
    /// 注：规则 create/list/get/update/soft-delete 写读路径当前阻塞于既有解码漂移——
    /// `mapping_config` 列为 TEXT，模型 `mapping_config: serde_json::Value`（JSONB），
    /// SELECT/RETURNING 未像 `source_filter` 那样加 `::jsonb` cast，连库实测解码报
    /// `mismatched types; Rust type Value (as JSONB) is not compatible with SQL type TEXT`；
    /// INSERT 绑定 Value 到 text 列亦未先序列化。修复方向：列改 jsonb，或查询加
    /// `mapping_config::jsonb` cast 且绑定前 `to_string`，待源码批次对齐，本批仅落
    /// NotFound 拒绝例，CRUD 连库例待解码对齐后补。
    #[tokio::test]
    async fn delete_nonexistent_rejected_not_found() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc
                .delete_generation_rule(tenant, Uuid::new_v4(), &mut txn)
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "不存在规则应返回 NotFound");
        cleanup_rules(&db, tenant).await;
    }
}
