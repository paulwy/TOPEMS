//! 文档模板治理与工作区：版本链、审批单、分配、依赖、克隆/导出/渲染、工作区与回收站恢复。
//!
//! 设计口径：
//! - 所有方法都以 `tenant_id` 开事务并设置 `app.tenant_id`，RLS 谓词因此对每条语句生效；
//! - 返回 `Option::None` = 目标对象在该租户下不存在（handler 映射 404）；
//! - 版本链只有一条 `active`：激活/回滚都会把同模板其它版本置为 `archived`，
//!   并把该版本内容回写到 `core_doc_templates`，保证「模板当前内容 = 激活版本内容」。

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Result, Transaction};
use uuid::Uuid;

pub struct DocGovernanceService {
    pool: PgPool,
}

#[derive(Debug)]
pub enum DecideOutcome {
    Decided(serde_json::Value),
    NotFound,
    NotPending(String),
    Forbidden,
}

impl DocGovernanceService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn tenant_txn(&self, tenant_id: Uuid) -> Result<Transaction<'static, Postgres>> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'off', true)",
        )
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;
        Ok(tx)
    }

    async fn template_exists(
        tx: &mut Transaction<'static, Postgres>,
        template_id: Uuid,
    ) -> Result<bool> {
        let hit: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_templates WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(&mut **tx)
        .await?;
        Ok(hit.is_some())
    }

    // ---------- 工作区 ----------

    pub async fn list_workspaces(&self, tenant_id: Uuid) -> Result<Vec<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let rows: Vec<(
            Uuid,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            DateTime<Utc>,
            i64,
        )> = sqlx::query_as(
            r#"
                SELECT w.id, w.name, w.description, w.owner, w.color, w.created_at, w.updated_at,
                       (SELECT COUNT(*) FROM public.core_doc_workspace_items i
                         WHERE i.workspace_id = w.id AND i.deleted_at IS NULL) AS item_count
                  FROM public.core_doc_workspaces w
                 WHERE w.deleted_at IS NULL
                 ORDER BY w.created_at DESC
                "#,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, description, owner, color, created_at, updated_at, item_count)| {
                    serde_json::json!({
                        "id": id, "name": name, "description": description, "owner": owner,
                        "color": color, "item_count": item_count,
                        "created_at": created_at, "updated_at": updated_at,
                    })
                },
            )
            .collect())
    }

    pub async fn create_workspace(
        &self,
        tenant_id: Uuid,
        name: &str,
        description: Option<String>,
        color: Option<String>,
        created_by: &str,
    ) -> Result<serde_json::Value> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: (Uuid, String, Option<String>, Option<String>, DateTime<Utc>) = sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_workspaces (id, tenant_id, name, description, color, owner, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $6)
            RETURNING id, name, description, color, created_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(name)
        .bind(description)
        .bind(color)
        .bind(created_by)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(serde_json::json!({
            "id": row.0, "name": row.1, "description": row.2, "color": row.3,
            "owner": created_by, "item_count": 0, "created_at": row.4,
        }))
    }

    pub async fn get_workspace(
        &self,
        tenant_id: Uuid,
        workspace_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            Uuid,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            DateTime<Utc>,
        )> = sqlx::query_as(
            r#"
                SELECT id, name, description, owner, color, created_at, updated_at
                  FROM public.core_doc_workspaces
                 WHERE id = $1 AND deleted_at IS NULL
                "#,
        )
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await?;
        let items: Vec<(String, Uuid, String)> = sqlx::query_as(
            r#"
            SELECT i.item_type, i.item_id, COALESCE(d.title, d.file_name, '') AS title
              FROM public.core_doc_workspace_items i
              LEFT JOIN public.core_doc_documents d ON d.id = i.item_id AND i.item_type = 'document'
             WHERE i.workspace_id = $1 AND i.deleted_at IS NULL
             ORDER BY i.created_at DESC
            "#,
        )
        .bind(workspace_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|(id, name, description, owner, color, created_at, updated_at)| {
            serde_json::json!({
                "id": id, "name": name, "description": description, "owner": owner, "color": color,
                "created_at": created_at, "updated_at": updated_at,
                "items": items.iter().map(|(t, i, title)| serde_json::json!({
                    "item_type": t, "item_id": i, "title": title
                })).collect::<Vec<_>>(),
            })
        }))
    }

    pub async fn update_workspace(
        &self,
        tenant_id: Uuid,
        workspace_id: Uuid,
        name: Option<String>,
        description: Option<String>,
        color: Option<String>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            Uuid,
            String,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            DateTime<Utc>,
        )> = sqlx::query_as(
            r#"
                UPDATE public.core_doc_workspaces
                   SET name = COALESCE($2, name),
                       description = COALESCE($3, description),
                       color = COALESCE($4, color),
                       updated_at = NOW()
                 WHERE id = $1 AND deleted_at IS NULL
                RETURNING id, name, description, color, created_at, updated_at
                "#,
        )
        .bind(workspace_id)
        .bind(name)
        .bind(description)
        .bind(color)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(
            row.map(|(id, name, description, color, created_at, updated_at)| {
                serde_json::json!({
                    "id": id, "name": name, "description": description, "color": color,
                    "created_at": created_at, "updated_at": updated_at,
                })
            }),
        )
    }

    /// 从工作区回收站恢复条目：清掉条目的软删标记，并同步恢复被删除的文档。
    pub async fn restore_workspace_item(
        &self,
        tenant_id: Uuid,
        workspace_id: Uuid,
        item_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(String, Uuid)> = sqlx::query_as(
            r#"
            UPDATE public.core_doc_workspace_items
               SET deleted_at = NULL
             WHERE workspace_id = $1 AND item_id = $2 AND deleted_at IS NOT NULL
            RETURNING item_type, item_id
            "#,
        )
        .bind(workspace_id)
        .bind(item_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((item_type, id)) = &row {
            if item_type == "document" {
                sqlx::query(
                    "UPDATE public.core_doc_documents SET deleted_at = NULL, updated_at = NOW() WHERE id = $1",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(row.map(|(item_type, item_id)| {
            serde_json::json!({
                "workspace_id": workspace_id,
                "item_type": item_type,
                "item_id": item_id,
                "restored": true,
            })
        }))
    }

    // ---------- 模板版本 ----------

    pub async fn list_template_versions(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        if !Self::template_exists(&mut tx, template_id).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let rows: Vec<(
            Uuid,
            i32,
            String,
            Option<String>,
            String,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            r#"
                SELECT id, version, COALESCE(status, 'draft'), changelog, COALESCE(content, ''),
                       created_by, created_at, activated_at
                  FROM public.core_doc_template_versions
                 WHERE template_id = $1 AND deleted_at IS NULL
                 ORDER BY version DESC
                "#,
        )
        .bind(template_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(rows
            .into_iter()
            .map(|(id, version, status, changelog, content, created_by, created_at, activated_at)| {
                serde_json::json!({
                    "id": id, "template_id": template_id, "version": version, "status": status,
                    "changelog": changelog, "content_length": content.chars().count(),
                    "created_by": created_by, "created_at": created_at, "activated_at": activated_at,
                })
            })
            .collect()))
    }

    pub async fn get_template_version(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            Uuid,
            i32,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            r#"
                SELECT id, version, COALESCE(status, 'draft'), changelog, content, content_type,
                       fields, created_by, name, created_at, activated_at
                  FROM public.core_doc_template_versions
                 WHERE template_id = $1 AND version = $2 AND deleted_at IS NULL
                "#,
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|r| {
            serde_json::json!({
                "id": r.0, "template_id": template_id, "version": r.1, "status": r.2,
                "changelog": r.3, "content": r.4, "content_type": r.5, "fields": r.6,
                "created_by": r.7, "name": r.8, "created_at": r.9, "activated_at": r.10,
            })
        }))
    }

    /// 新建版本：版本号 = 该模板当前最大版本 + 1；首个版本自动成为 active。
    pub async fn create_template_version(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        content: Option<String>,
        content_type: Option<String>,
        fields: Option<serde_json::Value>,
        changelog: Option<String>,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let tpl: Option<(
            String,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
        )> = sqlx::query_as(
            "SELECT name, content, content_type, fields FROM public.core_doc_templates \
                 WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((tpl_name, tpl_content, tpl_content_type, tpl_fields)) = tpl else {
            tx.commit().await?;
            return Ok(None);
        };
        let next: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM public.core_doc_template_versions WHERE template_id = $1",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let has_active: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND status = 'active' AND deleted_at IS NULL)",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let status = if has_active { "draft" } else { "active" };
        let row: (Uuid, i32, String, DateTime<Utc>) = sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_template_versions
                (id, tenant_id, template_id, version, name, content, content_type, fields,
                 changelog, status, created_by, activated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::text, $11, CASE WHEN $10::text = 'active' THEN NOW() ELSE NULL END)
            RETURNING id, version, status, created_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(template_id)
        .bind(next)
        .bind(name.unwrap_or(tpl_name))
        .bind(content.or(tpl_content).unwrap_or_default())
        .bind(content_type.or(tpl_content_type))
        .bind(fields.or(tpl_fields))
        .bind(changelog)
        .bind(status)
        .bind(created_by)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "version": row.1,
            "status": row.2, "created_at": row.3,
        })))
    }

    pub async fn update_template_version(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        content: Option<String>,
        fields: Option<serde_json::Value>,
        changelog: Option<String>,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let current: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, COALESCE(status, 'draft') FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND version = $2 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((id, status)) = current else {
            tx.commit().await?;
            return Ok(Ok(None));
        };
        if status == "active" {
            tx.commit().await?;
            return Ok(Err(format!(
                "v{version} 已是生效版本，不能原地修改；请新建版本或先回滚到草稿版本"
            )));
        }
        let row: (i32, String, DateTime<Utc>) = sqlx::query_as(
            r#"
            UPDATE public.core_doc_template_versions
               SET content = COALESCE($2, content),
                   fields = COALESCE($3, fields),
                   changelog = COALESCE($4, changelog)
             WHERE id = $1
            RETURNING version, COALESCE(status, 'draft'), created_at
            "#,
        )
        .bind(id)
        .bind(content)
        .bind(fields)
        .bind(changelog)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(Some(serde_json::json!({
            "id": id, "template_id": template_id, "version": row.0,
            "status": row.1, "created_at": row.2,
        }))))
    }

    /// 激活指定版本（回滚与激活同一实现：都把内容回写模板 + 版本状态切换）。
    pub async fn activate_template_version(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            String,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
        )> = sqlx::query_as(
            "SELECT COALESCE(name, ''), content, content_type, fields \
                   FROM public.core_doc_template_versions \
                  WHERE template_id = $1 AND version = $2 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((name, content, content_type, fields)) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        sqlx::query(
            "UPDATE public.core_doc_template_versions SET status = 'archived' \
             WHERE template_id = $1 AND status = 'active' AND version <> $2",
        )
        .bind(template_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE public.core_doc_template_versions \
                SET status = 'active', activated_at = NOW() WHERE template_id = $1 AND version = $2",
        )
        .bind(template_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            r#"
            UPDATE public.core_doc_templates
               SET name = COALESCE(NULLIF($2, ''), name),
                   content = COALESCE($3, content),
                   content_type = COALESCE($4, content_type),
                   fields = COALESCE($5, fields),
                   updated_at = NOW()
             WHERE id = $1
            "#,
        )
        .bind(template_id)
        .bind(name)
        .bind(content)
        .bind(content_type)
        .bind(fields)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "template_id": template_id, "version": version, "status": "active",
        })))
    }

    /// 从指定版本 fork 出一个新模板（新模板 v1 = 源版本的快照）。
    pub async fn fork_template_version(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let src: Option<(Option<String>, String, Option<String>, Option<String>, Option<String>, Option<serde_json::Value>)> =
            sqlx::query_as(
                r#"
                SELECT v.name, COALESCE(v.content, ''), v.content_type, t.category, t.description, v.fields
                  FROM public.core_doc_template_versions v
                  JOIN public.core_doc_templates t ON t.id = v.template_id AND t.deleted_at IS NULL
                 WHERE v.template_id = $1 AND v.version = $2 AND v.deleted_at IS NULL
                "#,
            )
            .bind(template_id)
            .bind(version)
            .fetch_optional(&mut *tx)
            .await?;
        let Some((src_name, content, content_type, category, description, fields)) = src else {
            tx.commit().await?;
            return Ok(None);
        };
        let new_id = Uuid::new_v4();
        let new_name = name.unwrap_or_else(|| {
            format!(
                "{}（fork v{}）",
                src_name.unwrap_or_else(|| "未命名模板".into()),
                version
            )
        });
        sqlx::query(
            r#"
            INSERT INTO public.core_doc_templates
                (id, tenant_id, name, category, description, content, content_type, fields, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(new_id)
        .bind(tenant_id)
        .bind(&new_name)
        .bind(category)
        .bind(description)
        .bind(&content)
        .bind(content_type.clone().unwrap_or_else(|| "html".to_string()))
        .bind(fields.clone())
        .bind(created_by)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            r#"
            INSERT INTO public.core_doc_template_versions
                (id, tenant_id, template_id, version, name, content, content_type, fields,
                 changelog, status, created_by, activated_at)
            VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, 'active', $9, NOW())
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(new_id)
        .bind(&new_name)
        .bind(&content)
        .bind(content_type)
        .bind(fields)
        .bind(format!("fork 自模板 {template_id} 的 v{version}"))
        .bind(created_by)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "id": new_id, "name": new_name, "source_template_id": template_id,
            "source_version": version, "version": 1, "status": "active",
        })))
    }

    /// 模板版本对比：任一版本与「另一版本」的行级多重集差异。
    pub async fn diff_template_versions(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        against: Option<i32>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let other = match against {
            Some(v) => v,
            None => sqlx::query_scalar(
                "SELECT COALESCE(MAX(version), $2) FROM public.core_doc_template_versions \
                 WHERE template_id = $1 AND deleted_at IS NULL AND version <> $2",
            )
            .bind(template_id)
            .bind(version)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(version),
        };
        let rows: Vec<(i32, String)> = sqlx::query_as(
            "SELECT version, COALESCE(content, '') FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND version = ANY($2) AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(vec![version, other])
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let a = rows
            .iter()
            .find(|(v, _)| *v == version)
            .map(|(_, c)| c.clone());
        let b = rows
            .iter()
            .find(|(v, _)| *v == other)
            .map(|(_, c)| c.clone());
        let (Some(a), Some(b)) = (a, b) else {
            return Ok(None);
        };
        // here `a` 是新版本、`b` 是对比基准版本；line_delta(基准, 目标) 才与响应里的
        // version_a(基准) / version_b(目标) 语义一致。
        let (added, removed) = crate::modules::doc::services::document::line_delta(&b, &a);
        Ok(Some(serde_json::json!({
            "template_id": template_id,
            "version_a": other,
            "version_b": version,
            "added_count": added.len(),
            "removed_count": removed.len(),
            "added": added,
            "removed": removed,
            "diff_type": "line-multiset",
        })))
    }

    // ---------- 审批 ----------

    pub async fn create_approval(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        version: Option<i32>,
        comment: Option<String>,
        submitter: &str,
        submitter_name: &str,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        if !Self::template_exists(&mut tx, template_id).await? {
            tx.commit().await?;
            return Ok(Ok(None));
        }
        let target: Option<i32> = match version {
            Some(v) => {
                let hit: Option<i32> = sqlx::query_scalar(
                    "SELECT version FROM public.core_doc_template_versions \
                     WHERE template_id = $1 AND version = $2 AND deleted_at IS NULL",
                )
                .bind(template_id)
                .bind(v)
                .fetch_optional(&mut *tx)
                .await?;
                hit
            }
            None => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(version), 0) FROM public.core_doc_template_versions \
                 WHERE template_id = $1 AND deleted_at IS NULL",
                )
                .bind(template_id)
                .fetch_optional(&mut *tx)
                .await?
            }
        };
        let Some(version) = target.filter(|v| *v > 0) else {
            tx.commit().await?;
            return Ok(Err("该模板还没有任何版本，无法提交审批".to_string()));
        };
        let pending: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_template_approvals \
             WHERE template_id = $1 AND version = $2 AND status = 'pending' AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        if pending.is_some() {
            tx.commit().await?;
            return Ok(Err(format!("v{version} 已有待审批单，请等待处理")));
        }
        let row: (Uuid, String, DateTime<Utc>) = sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_template_approvals
                (id, tenant_id, template_id, version, status, submitter, submitter_name, comment)
            VALUES ($1, $2, $3, $4, 'pending', $5, $6, $7)
            RETURNING id, status, created_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(template_id)
        .bind(version)
        .bind(submitter)
        .bind(submitter_name)
        .bind(comment)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "version": version,
            "status": row.1, "submitter": submitter, "created_at": row.2,
        }))))
    }

    pub async fn get_approval(
        &self,
        tenant_id: Uuid,
        approval_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            Uuid,
            Uuid,
            i32,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            r#"
                SELECT id, template_id, version, status, submitter, submitter_name, comment,
                       reviewer, review_comment, created_at, decided_at
                  FROM public.core_doc_template_approvals
                 WHERE id = $1 AND deleted_at IS NULL
                "#,
        )
        .bind(approval_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|r| {
            serde_json::json!({
                "id": r.0, "template_id": r.1, "version": r.2, "status": r.3,
                "submitter": r.4, "submitter_name": r.5, "comment": r.6,
                "reviewer": r.7, "review_comment": r.8,
                "created_at": r.9, "decided_at": r.10,
            })
        }))
    }

    /// 审批决策：approve / reject 共用。审批通过会把该版本激活（内容回写模板）。
    pub async fn decide_approval(
        &self,
        tenant_id: Uuid,
        approval_id: Uuid,
        approve: bool,
        comment: Option<String>,
        reviewer: &str,
        reviewer_name: &str,
    ) -> Result<DecideOutcome> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let current: Option<(Uuid, i32, String, Option<String>)> = sqlx::query_as(
            "SELECT template_id, version, status, submitter FROM public.core_doc_template_approvals \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(approval_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((template_id, version, status, submitter)) = current else {
            tx.commit().await?;
            return Ok(DecideOutcome::NotFound);
        };
        if status != "pending" {
            tx.commit().await?;
            return Ok(DecideOutcome::NotPending(status));
        }
        if submitter.as_deref() == Some(reviewer) {
            tx.commit().await?;
            return Ok(DecideOutcome::Forbidden);
        }
        let new_status = if approve { "approved" } else { "rejected" };
        let row: (String, DateTime<Utc>) = sqlx::query_as(
            r#"
            UPDATE public.core_doc_template_approvals
               SET status = $2, reviewer = $3, reviewer_name = $4,
                   review_comment = $5, decided_at = NOW()
             WHERE id = $1
            RETURNING status, decided_at
            "#,
        )
        .bind(approval_id)
        .bind(new_status)
        .bind(reviewer)
        .bind(reviewer_name)
        .bind(comment)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        if approve {
            self.activate_template_version(tenant_id, template_id, version)
                .await
                .ok();
        }
        Ok(DecideOutcome::Decided(serde_json::json!({
            "id": approval_id, "template_id": template_id, "version": version,
            "status": row.0, "decided_at": row.1, "activated": approve,
        })))
    }

    pub async fn cancel_approval(
        &self,
        tenant_id: Uuid,
        approval_id: Uuid,
        operator: &str,
    ) -> Result<DecideOutcome> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let current: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT status, submitter FROM public.core_doc_template_approvals \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(approval_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((status, submitter)) = current else {
            tx.commit().await?;
            return Ok(DecideOutcome::NotFound);
        };
        if status != "pending" {
            tx.commit().await?;
            return Ok(DecideOutcome::NotPending(status));
        }
        if submitter.as_deref() != Some(operator) {
            tx.commit().await?;
            return Ok(DecideOutcome::Forbidden);
        }
        sqlx::query(
            "UPDATE public.core_doc_template_approvals SET status = 'cancelled', decided_at = NOW() WHERE id = $1",
        )
        .bind(approval_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(DecideOutcome::Decided(serde_json::json!({
            "id": approval_id, "status": "cancelled",
        })))
    }

    // ---------- 分配 / 用量 ----------

    pub async fn create_assignment(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        assignee_type: &str,
        assignee_id: Option<String>,
        assignee_name: Option<String>,
        role: &str,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        if !Self::template_exists(&mut tx, template_id).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let row: (Uuid, String, Option<String>, Option<String>, String, DateTime<Utc>) =
            sqlx::query_as(
                r#"
                INSERT INTO public.core_doc_template_assignments
                    (id, tenant_id, template_id, assignee_type, assignee_id, assignee_name, role, created_by)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                RETURNING id, assignee_type, assignee_id, assignee_name, role, created_at
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(tenant_id)
            .bind(template_id)
            .bind(assignee_type)
            .bind(assignee_id)
            .bind(assignee_name)
            .bind(role)
            .bind(created_by)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "assignee_type": row.1,
            "assignee_id": row.2, "assignee_name": row.3, "role": row.4, "created_at": row.5,
        })))
    }

    pub async fn template_usage(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        if !Self::template_exists(&mut tx, template_id).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let documents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_documents \
             WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let versions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_versions WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let assignments: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_assignments WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let approvals: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_approvals WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let dependents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_dependencies WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "template_id": template_id,
            "documents": documents,
            "versions": versions,
            "assignments": assignments,
            "approvals": approvals,
            "dependencies": dependents,
            "last_used_at": serde_json::Value::Null,
        })))
    }

    // ---------- 模板操作 ----------

    pub async fn clone_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let src: Option<(
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
        )> = sqlx::query_as(
            "SELECT name, category, description, content, content_type, fields \
                   FROM public.core_doc_templates WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((src_name, category, description, content, content_type, fields)) = src else {
            tx.commit().await?;
            return Ok(None);
        };
        let new_id = Uuid::new_v4();
        let new_name = name.unwrap_or_else(|| format!("{src_name}（副本）"));
        sqlx::query(
            r#"
            INSERT INTO public.core_doc_templates
                (id, tenant_id, name, category, description, content, content_type, fields, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(new_id)
        .bind(tenant_id)
        .bind(&new_name)
        .bind(category)
        .bind(description)
        .bind(&content)
        .bind(content_type.clone().unwrap_or_else(|| "html".to_string()))
        .bind(fields.clone())
        .bind(created_by)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            r#"
            INSERT INTO public.core_doc_template_versions
                (id, tenant_id, template_id, version, name, content, content_type, fields,
                 changelog, status, created_by, activated_at)
            VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, 'active', $9, NOW())
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(new_id)
        .bind(&new_name)
        .bind(content)
        .bind(content_type)
        .bind(fields)
        .bind(format!("克隆自模板 {template_id}"))
        .bind(created_by)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(serde_json::json!({
            "id": new_id, "name": new_name, "source_template_id": template_id, "version": 1,
        })))
    }

    pub async fn export_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT name, category, description, content, fields, content_type \
                   FROM public.core_doc_templates WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(
            |(name, category, description, content, fields, content_type)| {
                serde_json::json!({
                    "template_id": template_id,
                    "name": name,
                    "category": category,
                    "description": description,
                    "content_type": content_type.clone().unwrap_or_else(|| "html".to_string()),
                    "content": content,
                    "fields": fields,
                    "exported_at": Utc::now(),
                    "format": "topems-template-v1",
                })
            },
        ))
    }

    /// 渲染：把 `{{字段名}}` 按 `data` 替换。缺失字段保留占位符并在 `missing` 里列出。
    pub async fn render_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        data: serde_json::Map<String, serde_json::Value>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT name, content, content_type FROM public.core_doc_templates \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|(name, content, content_type)| {
            let source = content.unwrap_or_default();
            let mut missing: Vec<String> = Vec::new();
            let mut rendered = String::with_capacity(source.len());
            let bytes = source.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if source[i..].starts_with("{{") {
                    if let Some(end) = source[i + 2..].find("}}") {
                        let key = source[i + 2..i + 2 + end].trim().to_string();
                        match data.get(&key) {
                            Some(v) => {
                                let text = match v {
                                    serde_json::Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                };
                                rendered.push_str(&text);
                            }
                            None => {
                                missing.push(key.clone());
                                rendered.push_str(&source[i..i + 4 + end]);
                            }
                        }
                        i += 4 + end;
                        continue;
                    }
                }
                let ch = source[i..].chars().next().unwrap_or_default();
                rendered.push(ch);
                i += ch.len_utf8();
            }
            serde_json::json!({
                "template_id": template_id,
                "name": name,
                "content_type": content_type.unwrap_or_else(|| "html".to_string()),
                "rendered": rendered,
                "missing_fields": missing,
            })
        }))
    }

    /// 登记依赖：拒绝自依赖与二节点环（A→B 已存在时不允许 B→A）。
    pub async fn add_dependency(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        depends_on_template_id: Uuid,
        dependency_type: &str,
        created_by: &str,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        if template_id == depends_on_template_id {
            tx.commit().await?;
            return Ok(Err("模板不能依赖自身".to_string()));
        }
        if !Self::template_exists(&mut tx, template_id).await?
            || !Self::template_exists(&mut tx, depends_on_template_id).await?
        {
            tx.commit().await?;
            return Ok(Ok(None));
        }
        let cycle: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.core_doc_template_dependencies \
             WHERE template_id = $1 AND depends_on_template_id = $2 AND deleted_at IS NULL)",
        )
        .bind(depends_on_template_id)
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        if cycle {
            tx.commit().await?;
            return Ok(Err("检测到循环依赖：对方已依赖本模板".to_string()));
        }
        let row: (Uuid, DateTime<Utc>) = sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_template_dependencies
                (id, tenant_id, template_id, depends_on_template_id, dependency_type, created_by)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (template_id, depends_on_template_id) DO UPDATE
                SET dependency_type = EXCLUDED.dependency_type, deleted_at = NULL
            RETURNING id, created_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(template_id)
        .bind(depends_on_template_id)
        .bind(dependency_type)
        .bind(created_by)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id,
            "depends_on_template_id": depends_on_template_id,
            "dependency_type": dependency_type, "created_at": row.1,
        }))))
    }

    pub async fn toggle_template_status(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
        is_enabled: Option<bool>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(tenant_id).await?;
        let row: Option<(Uuid, String, bool)> = sqlx::query_as(
            r#"
            UPDATE public.core_doc_templates
               SET is_enabled = COALESCE($2, NOT is_enabled), updated_at = NOW()
             WHERE id = $1 AND deleted_at IS NULL
            RETURNING id, name, is_enabled
            "#,
        )
        .bind(template_id)
        .bind(is_enabled)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|(id, name, enabled)| {
            serde_json::json!({ "id": id, "name": name, "is_enabled": enabled })
        }))
    }
}
