use sqlx::{Postgres, Result, Transaction};
use topems_shared_db::scope::ScopedTxn;
use uuid::Uuid;

use super::super::models::{CreateFolderRequest, Folder, UpdateFolderRequest};

pub struct FolderService;

impl FolderService {
    pub fn new() -> Self {
        Self
    }

    /// 服务不持连接池：读写一律用调用方传入的请求事务（`RlsTxnCell` 独占的那条连接，
    /// GUC 由 tenant 中间件在事务内设好），提交/回滚交请求中间件统一收尾。
    pub async fn list_folders(&self, scope: &mut ScopedTxn<'_>) -> Result<Vec<Folder>> {
        let rows = sqlx::query_as::<_, Folder>(
            r#"SELECT id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by, created_at, updated_at FROM public.core_doc_folders WHERE deleted_at IS NULL ORDER BY name"#,
        )
        .fetch_all(&mut *scope)
        .await?;
        Ok(rows)
    }

    pub async fn get_folder(
        &self,
        scope: &mut ScopedTxn<'_>,
        folder_id: Uuid,
    ) -> Result<Option<Folder>> {
        let row = sqlx::query_as::<_, Folder>(
            r#"SELECT id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by, created_at, updated_at FROM public.core_doc_folders WHERE deleted_at IS NULL AND id = $1"#,
        )
        .bind(folder_id)
        .fetch_optional(&mut *scope)
        .await?;
        Ok(row)
    }

    pub async fn create_folder(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        req: CreateFolderRequest,
        created_by: &str,
    ) -> Result<Folder> {
        let folder = sqlx::query_as::<_, Folder>(
            r#"
            INSERT INTO public.core_doc_folders (tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING *
            "#,
        )
        .bind(tenant_id)
        .bind(req.name)
        .bind(req.parent_id)
        .bind(req.description)
        .bind(req.sort_order.unwrap_or(0))
        .bind(req.is_enabled.unwrap_or(true))
        .bind(Some(created_by.to_string()))
        .fetch_one(txn.as_mut())
        .await?;
        Ok(folder)
    }

    pub async fn update_folder(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        folder_id: Uuid,
        req: UpdateFolderRequest,
    ) -> Result<Option<Folder>> {
        let folder = sqlx::query_as::<_, Folder>(
            r#"
            UPDATE public.core_doc_folders
            SET name = COALESCE($2, name),
                parent_id = COALESCE($3, parent_id),
                description = COALESCE($4, description),
                sort_order = COALESCE($5, sort_order),
                is_enabled = COALESCE($6, is_enabled),
                updated_at = NOW()
            WHERE tenant_id = $7 AND id = $1
            RETURNING *
            "#,
        )
        .bind(folder_id)
        .bind(req.name)
        .bind(req.parent_id)
        .bind(req.description)
        .bind(req.sort_order)
        .bind(req.is_enabled)
        .bind(tenant_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(folder)
    }

    pub async fn delete_folder(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        folder_id: Uuid,
    ) -> Result<bool> {
        let result = sqlx::query(
            r#"UPDATE public.core_doc_folders SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2"#,
        )
        .bind(tenant_id)
        .bind(folder_id)
        .execute(txn.as_mut())
        .await?;
        Ok(result.rows_affected() > 0)
    }
}
