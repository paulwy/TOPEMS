#![allow(unused_imports)]

use chrono::{DateTime, Utc};
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::FinanceService;
use topems_shared_core::error::TopemsError;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct VoucherTemplate {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub voucher_type: String,
    pub default_debit_account: Option<String>,
    pub default_credit_account: Option<String>,
    pub is_default: bool,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct VoucherTemplateLine {
    pub id: Uuid,
    pub template_id: Uuid,
    pub description: Option<String>,
    pub account_code: String,
    pub direction: String,
    pub amount_formula: Option<String>,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, serde::Deserialize, utoipa::ToSchema)]
pub struct CreateVoucherTemplateRequest {
    pub name: String,
    pub description: Option<String>,
    pub voucher_type: String,
    pub default_debit_account: Option<String>,
    pub default_credit_account: Option<String>,
    pub lines: Vec<CreateVoucherTemplateLineRequest>,
}

#[derive(Debug, Clone, serde::Deserialize, utoipa::ToSchema)]
pub struct CreateVoucherTemplateLineRequest {
    pub description: Option<String>,
    pub account_code: String,
    pub direction: String,
    pub amount_formula: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, serde::Deserialize, utoipa::ToSchema)]
pub struct UpdateVoucherTemplateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub voucher_type: Option<String>,
    pub default_debit_account: Option<String>,
    pub default_credit_account: Option<String>,
    pub is_default: Option<bool>,
    pub status: Option<String>,
    pub lines: Option<Vec<CreateVoucherTemplateLineRequest>>,
}

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct VoucherTemplateResponse {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub voucher_type: String,
    pub default_debit_account: Option<String>,
    pub default_credit_account: Option<String>,
    pub is_default: bool,
    pub status: String,
    pub lines: Vec<VoucherTemplateLine>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, serde::Deserialize, utoipa::ToSchema)]
pub struct ApplyTemplateRequest {
    pub template_id: Uuid,
    pub voucher_date: Option<chrono::NaiveDate>,
    pub description: Option<String>,
    pub custom_amounts: Option<std::collections::HashMap<String, rust_decimal::Decimal>>,
}

impl FinanceService {
    pub async fn list_voucher_templates(
        &self,
        tenant_id: Uuid,
        voucher_type: Option<String>,
        status: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<VoucherTemplateResponse>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let query = "SELECT id, tenant_id, name, description, COALESCE(voucher_type, template_type, '') AS voucher_type, default_debit_account, default_credit_account, COALESCE(is_default, false) AS is_default, COALESCE(status, 'active') AS status, created_at, updated_at, created_by FROM finance.finance_voucher_templates WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND ($2::text IS NULL OR COALESCE(voucher_type, template_type) = $2) AND ($3::text IS NULL OR COALESCE(status, 'active') = $3) ORDER BY created_at DESC";

        let query_builder = sqlx::query_as::<_, VoucherTemplate>(query)
            .bind(tenant_id)
            .bind(voucher_type.as_deref())
            .bind(status.as_deref());

        let templates = query_builder.fetch_all(&mut scope).await?;

        // 释放读作用域：模板行查询复用同一请求事务的读作用域。
        scope.commit().await?;

        let mut result = Vec::new();
        for template in templates {
            let lines = self.get_template_lines(template.id, txn).await?;
            result.push(VoucherTemplateResponse {
                id: template.id,
                name: template.name,
                description: template.description,
                voucher_type: template.voucher_type,
                default_debit_account: template.default_debit_account,
                default_credit_account: template.default_credit_account,
                is_default: template.is_default,
                status: template.status,
                lines,
                created_at: template.created_at,
                updated_at: template.updated_at,
            });
        }

        Ok(result)
    }

    pub async fn get_voucher_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherTemplateResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let template: VoucherTemplate = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, COALESCE(voucher_type, template_type, '') AS voucher_type, default_debit_account, default_credit_account, COALESCE(is_default, false) AS is_default, COALESCE(status, 'active') AS status, created_at, updated_at, created_by FROM finance.finance_voucher_templates WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_one(&mut scope)
        .await?;

        // 释放读作用域：模板行查询复用同一请求事务的读作用域。
        scope.commit().await?;

        let lines = self.get_template_lines(template.id, txn).await?;

        Ok(VoucherTemplateResponse {
            id: template.id,
            name: template.name,
            description: template.description,
            voucher_type: template.voucher_type,
            default_debit_account: template.default_debit_account,
            default_credit_account: template.default_credit_account,
            is_default: template.is_default,
            status: template.status,
            lines,
            created_at: template.created_at,
            updated_at: template.updated_at,
        })
    }

    async fn get_template_lines(
        &self,
        template_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<VoucherTemplateLine>, TopemsError> {
        let mut scope = self.read_scope(txn).await?;

        let lines: Vec<VoucherTemplateLine> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, template_id, account_id, account_code, account_name, description, debit_amount, credit_amount, sort_order, created_at FROM finance.finance_voucher_template_lines WHERE template_id = $1 ORDER BY sort_order, created_at"),
        )
        .bind(template_id)
        .fetch_all(&mut scope)
        .await?;

        Ok(lines)
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub async fn create_voucher_template(
        &self,
        tenant_id: Uuid,
        req: CreateVoucherTemplateRequest,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherTemplateResponse, TopemsError> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        // created_by 列是 uuid，而调用方一直传的是 username（claims.username）：
        // 能解析成 uuid 就记真值，否则记 NULL——比把 username 硬塞进 uuid 列、整个创建 500 要好。
        let created_by_uuid: Option<Uuid> = Uuid::parse_str(created_by.trim()).ok();
        let mut scope = self.write_scope(txn).await?;

        let template: VoucherTemplate = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"
            INSERT INTO finance.finance_voucher_templates 
                (id, tenant_id, name, description, voucher_type, 
                 default_debit_account, default_credit_account, is_default, 
                 status, created_at, updated_at, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, false, 'active', $8, $8, $9::uuid)
            RETURNING *
            "#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.description)
        .bind(&req.voucher_type)
        .bind(&req.default_debit_account)
        .bind(&req.default_credit_account)
        .bind(now)
        .bind(created_by_uuid)
        .fetch_one(&mut scope)
        .await?;

        let mut lines = Vec::new();
        for (i, line_req) in req.lines.iter().enumerate() {
            let line_id = Uuid::new_v4();
            let sort_order = line_req.sort_order.unwrap_or(i as i32 + 1);

            let line: VoucherTemplateLine = sqlx::query_as(
                only_own_schema_query!("finance", r#"
                INSERT INTO finance.finance_voucher_template_lines
                    (id, template_id, description, account_code, direction, amount_formula, sort_order, created_at, tenant_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                RETURNING *
                "#),
            )
            .bind(line_id)
            .bind(template.id)
            .bind(&line_req.description)
            .bind(&line_req.account_code)
            .bind(&line_req.direction)
            .bind(&line_req.amount_formula)
            .bind(sort_order)
            .bind(now)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await?;

            lines.push(line);
        }

        scope.commit().await?;
        Ok(VoucherTemplateResponse {
            id: template.id,
            name: template.name,
            description: template.description,
            voucher_type: template.voucher_type,
            default_debit_account: template.default_debit_account,
            default_credit_account: template.default_credit_account,
            is_default: template.is_default,
            status: template.status,
            lines,
            created_at: template.created_at,
            updated_at: template.updated_at,
        })
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub async fn update_voucher_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        req: UpdateVoucherTemplateRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherTemplateResponse, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing: VoucherTemplate = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, COALESCE(voucher_type, template_type, '') AS voucher_type, default_debit_account, default_credit_account, COALESCE(is_default, false) AS is_default, COALESCE(status, 'active') AS status, created_at, updated_at, created_by FROM finance.finance_voucher_templates WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_one(&mut scope)
        .await?;

        let name = req.name.unwrap_or(existing.name);
        let description = req.description.or(existing.description);
        let voucher_type = req.voucher_type.unwrap_or(existing.voucher_type);
        let default_debit_account = req.default_debit_account.or(existing.default_debit_account);
        let default_credit_account = req
            .default_credit_account
            .or(existing.default_credit_account);
        let is_default = req.is_default.unwrap_or(existing.is_default);
        let status = req.status.unwrap_or(existing.status);
        let now = Utc::now();

        let template: VoucherTemplate = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"
            UPDATE finance.finance_voucher_templates SET
                name = $2, description = $3, voucher_type = $4,
                default_debit_account = $5, default_credit_account = $6,
                is_default = $7, status = $8, updated_at = $9
            WHERE tenant_id = $1 AND id = $10
            RETURNING *
            "#
        ))
        .bind(tenant_id)
        .bind(&name)
        .bind(&description)
        .bind(&voucher_type)
        .bind(&default_debit_account)
        .bind(&default_credit_account)
        .bind(is_default)
        .bind(&status)
        .bind(now)
        .bind(template_id)
        .fetch_one(&mut scope)
        .await?;

        if let Some(lines_req) = req.lines {
            sqlx::query(only_own_schema_query!(
                "finance",
                "DELETE FROM finance.finance_voucher_template_lines WHERE template_id = $1"
            ))
            .bind(template_id)
            .execute(&mut scope)
            .await?;

            for (i, line_req) in lines_req.iter().enumerate() {
                let line_id = Uuid::new_v4();
                let sort_order = line_req.sort_order.unwrap_or(i as i32 + 1);

                sqlx::query(
                    only_own_schema_query!("finance", r#"
                    INSERT INTO finance.finance_voucher_template_lines
                        (id, template_id, description, account_code, direction, amount_formula, sort_order, created_at, tenant_id)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                    "#),
                )
                .bind(line_id)
                .bind(template_id)
                .bind(&line_req.description)
                .bind(&line_req.account_code)
                .bind(&line_req.direction)
                .bind(&line_req.amount_formula)
                .bind(sort_order)
                .bind(now)
                .bind(tenant_id)
                .execute(&mut scope)
                .await?;
            }
        }

        // 先提交写入：后续 get_template_lines 走独立的只读作用域（另一条连接），
        // 不提交则读不到本事务内新插入的模板行。
        scope.commit().await?;
        let lines = self.get_template_lines(template_id, txn).await?;

        Ok(VoucherTemplateResponse {
            id: template.id,
            name: template.name,
            description: template.description,
            voucher_type: template.voucher_type,
            default_debit_account: template.default_debit_account,
            default_credit_account: template.default_credit_account,
            is_default: template.is_default,
            status: template.status,
            lines,
            created_at: template.created_at,
            updated_at: template.updated_at,
        })
    }

    pub async fn delete_voucher_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing = sqlx::query_as::<_, VoucherTemplate>(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, COALESCE(voucher_type, template_type, '') AS voucher_type, default_debit_account, default_credit_account, COALESCE(is_default, false) AS is_default, COALESCE(status, 'active') AS status, created_at, updated_at, created_by FROM finance.finance_voucher_templates WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_optional(&mut scope)
        .await?;

        if existing.is_none() {
            return Err(TopemsError::NotFound("凭证模板不存在".to_string()));
        }

        sqlx::query(only_own_schema_query!(
            "finance",
            "DELETE FROM finance.finance_voucher_template_lines WHERE template_id = $1"
        ))
        .bind(template_id)
        .execute(&mut scope)
        .await?;

        sqlx::query(only_own_schema_query!("finance", "UPDATE finance.finance_voucher_templates SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2"))
            .bind(tenant_id)
            .bind(template_id)
            .execute(&mut scope)
            .await?;

        scope.commit().await?;
        Ok(())
    }

    pub async fn set_default_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherTemplateResponse, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let template: VoucherTemplate = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, COALESCE(voucher_type, template_type, '') AS voucher_type, default_debit_account, default_credit_account, COALESCE(is_default, false) AS is_default, COALESCE(status, 'active') AS status, created_at, updated_at, created_by FROM finance.finance_voucher_templates WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_one(&mut scope)
        .await?;

        sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.finance_voucher_templates SET is_default = false WHERE tenant_id = $1 AND voucher_type = $2"),
        )
        .bind(tenant_id)
        .bind(&template.voucher_type)
        .execute(&mut scope)
        .await?;

        sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.finance_voucher_templates SET is_default = true, updated_at = NOW() WHERE tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(template_id)
        .execute(&mut scope)
        .await?;

        // 先提交写入：get_voucher_template 走独立的只读作用域（另一条连接）。
        scope.commit().await?;
        self.get_voucher_template(tenant_id, template_id, txn).await
    }

    pub async fn apply_template(
        &self,
        tenant_id: Uuid,
        req: ApplyTemplateRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<serde_json::Value, TopemsError> {
        let template = self
            .get_voucher_template(tenant_id, req.template_id, txn)
            .await?;

        let voucher_date = req
            .voucher_date
            .unwrap_or_else(|| chrono::Utc::now().date_naive());

        let mut lines = Vec::new();
        let mut total_debit = rust_decimal::Decimal::ZERO;
        let mut total_credit = rust_decimal::Decimal::ZERO;

        for line in &template.lines {
            let amount = if let Some(ref custom_amounts) = req.custom_amounts {
                custom_amounts
                    .get(&line.id.to_string())
                    .copied()
                    .unwrap_or(rust_decimal::Decimal::ZERO)
            } else {
                rust_decimal::Decimal::ZERO
            };

            let (debit, credit) = if line.direction == "debit" {
                (amount, rust_decimal::Decimal::ZERO)
            } else {
                (rust_decimal::Decimal::ZERO, amount)
            };

            total_debit += debit;
            total_credit += credit;

            lines.push(serde_json::json!({
                "account_code": line.account_code,
                "description": line.description,
                "direction": line.direction,
                "debit": debit,
                "credit": credit,
                "sort_order": line.sort_order,
            }));
        }

        Ok(serde_json::json!({
            "template_id": template.id,
            "template_name": template.name,
            "voucher_type": template.voucher_type,
            "voucher_date": voucher_date,
            "description": req.description,
            "total_debit": total_debit,
            "total_credit": total_credit,
            "lines": lines,
        }))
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
    fn voucher_template_roundtrip() {
        let full = VoucherTemplate {
            id: uid(),
            tenant_id: uid(),
            name: "sales-tpl".into(),
            description: Some("desc".into()),
            voucher_type: "sales".into(),
            default_debit_account: Some("1001".into()),
            default_credit_account: Some("6001".into()),
            is_default: true,
            status: "active".into(),
            created_at: now(),
            updated_at: now(),
            created_by: Some(uid()),
        };
        roundtrip(&full);

        let minimal = VoucherTemplate {
            id: uid(),
            tenant_id: uid(),
            name: "x".into(),
            description: None,
            voucher_type: "x".into(),
            default_debit_account: None,
            default_credit_account: None,
            is_default: false,
            status: "inactive".into(),
            created_at: now(),
            updated_at: now(),
            created_by: None,
        };
        roundtrip(&minimal);
    }

    #[test]
    fn voucher_template_line_roundtrip() {
        let full = VoucherTemplateLine {
            id: uid(),
            template_id: uid(),
            description: Some("line desc".into()),
            account_code: "1001".into(),
            direction: "debit".into(),
            amount_formula: Some("total".into()),
            sort_order: 1,
            created_at: now(),
        };
        roundtrip(&full);

        let minimal = VoucherTemplateLine {
            id: uid(),
            template_id: uid(),
            description: None,
            account_code: "6001".into(),
            direction: "credit".into(),
            amount_formula: None,
            sort_order: 0,
            created_at: now(),
        };
        roundtrip(&minimal);
    }
}

#[cfg(test)]
mod b3_voucher_template_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn cleanup_templates(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.finance_voucher_template_lines WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理模板分录");
        sqlx::query("DELETE FROM finance.finance_voucher_templates WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理模板");
        sys.commit().await.expect("清理提交");
    }

    fn line_req(code: &str, direction: &str, sort: i32) -> CreateVoucherTemplateLineRequest {
        CreateVoucherTemplateLineRequest {
            description: Some(format!("分录 {}", code)),
            account_code: code.to_string(),
            direction: direction.to_string(),
            amount_formula: None,
            sort_order: Some(sort),
        }
    }

    /// 新建模板连同两行分录落库，response 回带分录与类型/状态。
    #[tokio::test]
    async fn create_template_with_lines_persists() {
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
        let actor = Uuid::new_v4().to_string();

        let req = CreateVoucherTemplateRequest {
            name: "收款模板".to_string(),
            description: Some("通用收款".to_string()),
            voucher_type: "receipt".to_string(),
            default_debit_account: Some("1002".to_string()),
            default_credit_account: Some("6001".to_string()),
            lines: vec![line_req("1002", "debit", 1), line_req("6001", "credit", 2)],
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_voucher_template(tenant, req, &actor, &mut txn)
                .await
                .expect("建模板应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out.name, "收款模板");
        assert_eq!(out.voucher_type, "receipt");
        assert_eq!(out.status, "active");
        assert_eq!(out.default_debit_account.as_deref(), Some("1002"));
        assert_eq!(out.lines.len(), 2);
        let codes: Vec<&str> = out.lines.iter().map(|l| l.account_code.as_str()).collect();
        assert_eq!(codes, vec!["1002", "6001"]);
        cleanup_templates(&db, tenant).await;
    }

    /// 删除不存在模板返回 NotFound（fetch_optional 空结果不触发行解码）。
    #[tokio::test]
    async fn delete_nonexistent_template_rejected_not_found() {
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
                .delete_voucher_template(tenant, Uuid::new_v4(), &mut txn)
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "不存在模板应返回 NotFound");
        cleanup_templates(&db, tenant).await;
    }
}
