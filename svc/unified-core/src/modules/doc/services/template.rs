use sqlx::{Postgres, Result, Transaction};
use topems_shared_db::scope::ScopedTxn;
use uuid::Uuid;

use super::super::models::{CreateTemplateRequest, Template, UpdateTemplateRequest};

pub struct TemplateService;

impl TemplateService {
    pub fn new() -> Self {
        Self
    }

    /// 服务不持连接池：读写一律用调用方传入的请求事务（`RlsTxnCell` 独占的那条连接，
    /// GUC 由 tenant 中间件在事务内设好），提交/回滚交请求中间件统一收尾。
    pub async fn list_templates(
        &self,
        scope: &mut ScopedTxn<'_>,
        tenant_id: Uuid,
    ) -> Result<Vec<Template>> {
        let rows = sqlx::query_as::<_, Template>(
            r#"SELECT id, tenant_id, name, category, description, content, content_type, fields, is_enabled, is_default, created_by, created_at, updated_at FROM public.core_doc_templates WHERE deleted_at IS NULL AND (COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = $1) ORDER BY name"#,
        )
        .bind(tenant_id)
        .fetch_all(&mut *scope)
        .await?;
        Ok(rows)
    }

    pub async fn get_template(
        &self,
        scope: &mut ScopedTxn<'_>,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Template>> {
        let row = sqlx::query_as::<_, Template>(
            r#"SELECT id, tenant_id, name, category, description, content, content_type, fields, is_enabled, is_default, created_by, created_at, updated_at FROM public.core_doc_templates WHERE deleted_at IS NULL AND (COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = $1) AND id = $2"#,
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_optional(&mut *scope)
        .await?;
        Ok(row)
    }

    pub async fn create_template(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        req: CreateTemplateRequest,
        created_by: &str,
    ) -> Result<Template> {
        let fields = req.fields.unwrap_or(serde_json::json!([]));
        let template = sqlx::query_as::<_, Template>(
            r#"
            INSERT INTO public.core_doc_templates (tenant_id, name, category, description, content, content_type, fields, is_enabled, is_default, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING *
            "#,
        )
        .bind(tenant_id)
        .bind(req.name)
        .bind(req.category)
        .bind(req.description)
        .bind(req.content)
        .bind(req.content_type.unwrap_or_else(|| "html".to_string()))
        .bind(Some(fields))
        .bind(req.is_enabled.unwrap_or(true))
        .bind(req.is_default.unwrap_or(false))
        .bind(Some(created_by.to_string()))
        .fetch_one(txn.as_mut())
        .await?;
        Ok(template)
    }

    pub async fn update_template(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        req: UpdateTemplateRequest,
    ) -> Result<Option<Template>> {
        let template = sqlx::query_as::<_, Template>(
            r#"
            UPDATE public.core_doc_templates
            SET name = COALESCE($2, name),
                category = COALESCE($3, category),
                description = COALESCE($4, description),
                content = COALESCE($5, content),
                content_type = COALESCE($6, content_type),
                fields = COALESCE($7, fields),
                is_enabled = COALESCE($8, is_enabled),
                is_default = COALESCE($9, is_default),
                updated_at = NOW()
            WHERE tenant_id = $10 AND id = $1
            RETURNING *
            "#,
        )
        .bind(template_id)
        .bind(req.name)
        .bind(req.category)
        .bind(req.description)
        .bind(req.content)
        .bind(req.content_type)
        .bind(req.fields)
        .bind(req.is_enabled)
        .bind(req.is_default)
        .bind(tenant_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(template)
    }

    pub async fn delete_template(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<bool> {
        let result = sqlx::query(
            r#"UPDATE public.core_doc_templates SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2"#,
        )
        .bind(tenant_id)
        .bind(template_id)
        .execute(txn.as_mut())
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn list_categories(
        &self,
        scope: &mut ScopedTxn<'_>,
        tenant_id: Uuid,
    ) -> Result<Vec<String>> {
        let rows = sqlx::query_scalar::<_, String>(
            r#"SELECT DISTINCT category FROM public.core_doc_templates WHERE deleted_at IS NULL AND (COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = $1) AND category IS NOT NULL ORDER BY category"#,
        )
        .bind(tenant_id)
        .fetch_all(&mut *scope)
        .await?;
        Ok(rows)
    }
}
