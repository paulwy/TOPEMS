//! 文档模板治理与工作区：版本链、审批单、分配、依赖、克隆/导出/渲染、工作区与回收站恢复。
//!
//! 设计口径：
//! - 所有方法都复用调用方传入的请求事务（`RlsTxnCell` 里那条连接，`app.tenant_id` 已由 tenant 中间件设好），RLS 谓词因此对每条语句生效；
//! - 返回 `Option::None` = 目标对象在该租户下不存在（handler 映射 404）；
//! - 版本链只有一条 `active`：激活/回滚都会把同模板其它版本置为 `archived`，
//!   并把该版本内容回写到 `core_doc_templates`，保证「模板当前内容 = 激活版本内容」。

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Result, Transaction};
use uuid::Uuid;

pub struct DocGovernanceService;

/// 回收站保留期：`GET .../trash` 用它推导 `expires_at`。到期清理由巡检脚本负责，
/// 不做「读时顺手删」——读接口不写库。
const TRASH_RETENTION_DAYS: i64 = 30;

#[derive(Debug)]
pub enum MoveOutcome {
    Moved(i64),
    WorkspaceNotFound,
    TargetNotFound,
    Cycle,
}

#[derive(Debug)]
pub enum CopyOutcome {
    Copied(i64),
    WorkspaceNotFound,
    TargetNotFound,
}

#[derive(Debug)]
pub enum SortOutcome {
    Sorted(u64),
    InvalidParam(&'static str),
    WorkspaceNotFound,
}

#[derive(Debug)]
pub enum PurgeOutcome {
    Purged,
    NotFound,
    FolderNotEmpty,
}

#[derive(Debug)]
pub enum WriteOutcome {
    Done(serde_json::Value),
    NotFound,
    BadRequest(String),
    Conflict(String),
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ApprovalFilter<'a> {
    pub template_id: Option<Uuid>,
    pub status: Option<&'a str>,
    /// 提交人精确匹配
    pub submitter: Option<&'a str>,
    /// 排除某个提交人（「待我审批」用：不是我提的单）
    pub exclude_submitter: Option<&'a str>,
    /// 参与方（提交人或审批人）
    pub participant: Option<&'a str>,
}

#[derive(Debug)]
pub enum DecideOutcome {
    Decided(serde_json::Value),
    NotFound,
    NotPending(String),
    Forbidden,
}

impl DocGovernanceService {
    /// 服务不持连接池：所有方法用调用方传入的请求事务，GUC 由 tenant 中间件在事务内设好。
    pub fn new() -> Self {
        Self
    }

    async fn template_exists(
        txn: &mut Transaction<'static, Postgres>,
        template_id: Uuid,
    ) -> Result<bool> {
        let hit: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_templates WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(hit.is_some())
    }

    // ---------- 工作区 ----------

    pub async fn list_workspaces(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
    ) -> Result<Vec<serde_json::Value>> {
        let rows: Vec<(
            Uuid,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            DateTime<Utc>,
            i64,
            i64,
            i64,
        )> = sqlx::query_as(
            r#"
                SELECT w.id, w.name, w.description, w.owner, w.color, w.created_at, w.updated_at,
                       (SELECT COUNT(*) FROM public.core_doc_workspace_items i
                         WHERE i.workspace_id = w.id AND i.deleted_at IS NULL) AS item_count,
                       (SELECT COUNT(*) FROM public.core_doc_workspace_items i
                          JOIN public.core_doc_documents d
                            ON i.item_type = 'document' AND d.id = i.item_id AND d.deleted_at IS NULL
                         WHERE i.workspace_id = w.id AND i.deleted_at IS NULL) AS document_count,
                       (SELECT COALESCE(SUM(d.file_size), 0)::bigint
                          FROM public.core_doc_workspace_items i
                          JOIN public.core_doc_documents d
                            ON i.item_type = 'document' AND d.id = i.item_id AND d.deleted_at IS NULL
                         WHERE i.workspace_id = w.id AND i.deleted_at IS NULL) AS storage_used
                  FROM public.core_doc_workspaces w
                 WHERE w.deleted_at IS NULL
                 ORDER BY w.created_at DESC
                "#,
        )
        .fetch_all(txn.as_mut())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    name,
                    description,
                    owner,
                    color,
                    created_at,
                    updated_at,
                    item_count,
                    document_count,
                    storage_used,
                )| {
                    serde_json::json!({
                        "id": id, "name": name, "description": description, "owner": owner,
                        "color": color, "item_count": item_count, "document_count": document_count,
                        "storage_used": storage_used,
                        "created_at": created_at, "updated_at": updated_at,
                    })
                },
            )
            .collect())
    }

    pub async fn create_workspace(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        name: &str,
        description: Option<String>,
        color: Option<String>,
        created_by: &str,
    ) -> Result<serde_json::Value> {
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
        .fetch_one(txn.as_mut())
        .await?;
        Ok(serde_json::json!({
            "id": row.0, "name": row.1, "description": row.2, "color": row.3,
            "owner": created_by, "item_count": 0, "created_at": row.4,
        }))
    }

    pub async fn get_workspace(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        workspace_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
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
        .fetch_all(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        workspace_id: Uuid,
        name: Option<String>,
        description: Option<String>,
        color: Option<String>,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        workspace_id: Uuid,
        item_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        // 回收站真源是 documents/folders 的 deleted_at；items 行只表示归属。
        // 三种情形都要能恢复：①只是移出了工作区；②只是进了回收站；③两者都发生。
        let doc: Option<Uuid> = sqlx::query_scalar(
            "UPDATE public.core_doc_documents SET deleted_at = NULL, updated_at = NOW() \
             WHERE id = $1 AND deleted_at IS NOT NULL RETURNING id",
        )
        .bind(item_id)
        .fetch_optional(txn.as_mut())
        .await?;
        let folder: Option<Uuid> = if doc.is_some() {
            None
        } else {
            sqlx::query_scalar(
                "UPDATE public.core_doc_folders SET deleted_at = NULL, updated_at = NOW() \
                 WHERE id = $1 AND deleted_at IS NOT NULL RETURNING id",
            )
            .bind(item_id)
            .fetch_optional(txn.as_mut())
            .await?
        };
        let item: Option<(String, Uuid)> = sqlx::query_as(
            "UPDATE public.core_doc_workspace_items SET deleted_at = NULL \
             WHERE workspace_id = $1 AND item_id = $2 RETURNING item_type, item_id",
        )
        .bind(workspace_id)
        .bind(item_id)
        .fetch_optional(txn.as_mut())
        .await?;

        let item_type = match (&doc, &folder, &item) {
            (Some(_), _, _) => "document",
            (_, Some(_), _) => "folder",
            (_, _, Some((kind, _))) => kind.as_str(),
            _ => return Ok(None),
        };
        if item.is_none() {
            sqlx::query(
                "INSERT INTO public.core_doc_workspace_items (tenant_id, workspace_id, item_type, item_id) \
                 VALUES ($1, $2, $3, $4) ON CONFLICT (workspace_id, item_type, item_id) DO NOTHING",
            )
            .bind(tenant_id)
            .bind(workspace_id)
            .bind(item_type)
            .bind(item_id)
            .execute(txn.as_mut())
            .await?;
        }
        Ok(Some(serde_json::json!({
            "workspace_id": workspace_id,
            "item_type": item_type,
            "item_id": item_id,
            "restored": true,
        })))
    }

    // ---------- 模板版本 ----------

    pub async fn list_template_versions(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        if !Self::template_exists(txn, template_id).await? {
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
        .fetch_all(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        content: Option<String>,
        content_type: Option<String>,
        fields: Option<serde_json::Value>,
        changelog: Option<String>,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((tpl_name, tpl_content, tpl_content_type, tpl_fields)) = tpl else {
            return Ok(None);
        };
        let next: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM public.core_doc_template_versions WHERE template_id = $1",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        let has_active: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND status = 'active' AND deleted_at IS NULL)",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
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
        .fetch_one(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "version": row.1,
            "status": row.2, "created_at": row.3,
        })))
    }

    pub async fn update_template_version(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        content: Option<String>,
        fields: Option<serde_json::Value>,
        changelog: Option<String>,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        let current: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, COALESCE(status, 'draft') FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND version = $2 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((id, status)) = current else {
            return Ok(Ok(None));
        };
        if status == "active" {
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
        .fetch_one(txn.as_mut())
        .await?;
        Ok(Ok(Some(serde_json::json!({
            "id": id, "template_id": template_id, "version": row.0,
            "status": row.1, "created_at": row.2,
        }))))
    }

    /// 激活指定版本（回滚与激活同一实现：都把内容回写模板 + 版本状态切换）。
    pub async fn activate_template_version(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((name, content, content_type, fields)) = row else {
            return Ok(None);
        };
        sqlx::query(
            "UPDATE public.core_doc_template_versions SET status = 'archived' \
             WHERE template_id = $1 AND status = 'active' AND version <> $2",
        )
        .bind(template_id)
        .bind(version)
        .execute(txn.as_mut())
        .await?;
        sqlx::query(
            "UPDATE public.core_doc_template_versions \
                SET status = 'active', activated_at = NOW() WHERE template_id = $1 AND version = $2",
        )
        .bind(template_id)
        .bind(version)
        .execute(txn.as_mut())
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
        .execute(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "template_id": template_id, "version": version, "status": "active",
        })))
    }

    /// 从指定版本 fork 出一个新模板（新模板 v1 = 源版本的快照）。
    pub async fn fork_template_version(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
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
            .fetch_optional(txn.as_mut())
            .await?;
        let Some((src_name, content, content_type, category, description, fields)) = src else {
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
        .execute(txn.as_mut())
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
        .execute(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "id": new_id, "name": new_name, "source_template_id": template_id,
            "source_version": version, "version": 1, "status": "active",
        })))
    }

    /// 模板版本对比：任一版本与「另一版本」的行级多重集差异。
    pub async fn diff_template_versions(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
        against: Option<i32>,
    ) -> Result<Option<serde_json::Value>> {
        let other = match against {
            Some(v) => v,
            None => sqlx::query_scalar(
                "SELECT COALESCE(MAX(version), $2) FROM public.core_doc_template_versions \
                 WHERE template_id = $1 AND deleted_at IS NULL AND version <> $2",
            )
            .bind(template_id)
            .bind(version)
            .fetch_optional(txn.as_mut())
            .await?
            .unwrap_or(version),
        };
        let rows: Vec<(i32, String)> = sqlx::query_as(
            "SELECT version, COALESCE(content, '') FROM public.core_doc_template_versions \
             WHERE template_id = $1 AND version = ANY($2) AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(vec![version, other])
        .fetch_all(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        version: Option<i32>,
        comment: Option<String>,
        submitter: &str,
        submitter_name: &str,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        if !Self::template_exists(txn, template_id).await? {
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
                .fetch_optional(txn.as_mut())
                .await?;
                hit
            }
            None => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(version), 0) FROM public.core_doc_template_versions \
                 WHERE template_id = $1 AND deleted_at IS NULL",
                )
                .bind(template_id)
                .fetch_optional(txn.as_mut())
                .await?
            }
        };
        let Some(version) = target.filter(|v| *v > 0) else {
            return Ok(Err("该模板还没有任何版本，无法提交审批".to_string()));
        };
        let pending: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_template_approvals \
             WHERE template_id = $1 AND version = $2 AND status = 'pending' AND deleted_at IS NULL",
        )
        .bind(template_id)
        .bind(version)
        .fetch_optional(txn.as_mut())
        .await?;
        if pending.is_some() {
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
        .fetch_one(txn.as_mut())
        .await?;
        Ok(Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "version": version,
            "status": row.1, "submitter": submitter, "created_at": row.2,
        }))))
    }

    pub async fn get_approval(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        approval_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        approval_id: Uuid,
        approve: bool,
        comment: Option<String>,
        reviewer: &str,
        reviewer_name: &str,
    ) -> Result<DecideOutcome> {
        let current: Option<(Uuid, i32, String, Option<String>)> = sqlx::query_as(
            "SELECT template_id, version, status, submitter FROM public.core_doc_template_approvals \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(approval_id)
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((template_id, version, status, submitter)) = current else {
            return Ok(DecideOutcome::NotFound);
        };
        if status != "pending" {
            return Ok(DecideOutcome::NotPending(status));
        }
        if submitter.as_deref() == Some(reviewer) {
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
        .fetch_one(txn.as_mut())
        .await?;
        if approve {
            self.activate_template_version(txn, tenant_id, template_id, version)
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
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        approval_id: Uuid,
        operator: &str,
    ) -> Result<DecideOutcome> {
        let current: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT status, submitter FROM public.core_doc_template_approvals \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(approval_id)
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((status, submitter)) = current else {
            return Ok(DecideOutcome::NotFound);
        };
        if status != "pending" {
            return Ok(DecideOutcome::NotPending(status));
        }
        if submitter.as_deref() != Some(operator) {
            return Ok(DecideOutcome::Forbidden);
        }
        sqlx::query(
            "UPDATE public.core_doc_template_approvals SET status = 'cancelled', decided_at = NOW() WHERE id = $1",
        )
        .bind(approval_id)
        .execute(txn.as_mut())
        .await?;
        Ok(DecideOutcome::Decided(serde_json::json!({
            "id": approval_id, "status": "cancelled",
        })))
    }

    // ---------- 分配 / 用量 ----------

    pub async fn create_assignment(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        assignee_type: &str,
        assignee_id: Option<String>,
        assignee_name: Option<String>,
        role: &str,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
        if !Self::template_exists(txn, template_id).await? {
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
            .fetch_one(txn.as_mut())
            .await?;
        Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id, "assignee_type": row.1,
            "assignee_id": row.2, "assignee_name": row.3, "role": row.4, "created_at": row.5,
        })))
    }

    pub async fn template_usage(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        if !Self::template_exists(txn, template_id).await? {
            return Ok(None);
        }
        let template_name: Option<String> = sqlx::query_scalar(
            "SELECT name FROM public.core_doc_templates WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(txn.as_mut())
        .await?;
        let (documents, uses_month, uses_week, uses_today, last_used_at): (
            i64,
            i64,
            i64,
            i64,
            Option<DateTime<Utc>>,
        ) = sqlx::query_as(
            r#"
            SELECT COUNT(*),
                   COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '30 days'),
                   COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '7 days'),
                   COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '1 day'),
                   MAX(created_at)
              FROM public.core_doc_documents
             WHERE template_id = $1 AND deleted_at IS NULL
            "#,
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        let versions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_versions WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        let assignments: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_assignments WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        let approvals: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_approvals WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        let dependents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_template_dependencies WHERE template_id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "template_id": template_id,
            "documents": documents,
            "versions": versions,
            "assignments": assignments,
            "approvals": approvals,
            "dependencies": dependents,
            "template_name": template_name,
            "total_uses": documents,
            "uses_this_month": uses_month,
            "uses_this_week": uses_week,
            "uses_today": uses_today,
            "last_used_at": last_used_at,
        })))
    }

    // ---------- 模板操作 ----------

    pub async fn clone_template(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        name: Option<String>,
        created_by: &str,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((src_name, category, description, content, content_type, fields)) = src else {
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
        .execute(txn.as_mut())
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
        .execute(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "id": new_id, "name": new_name, "source_template_id": template_id, "version": 1,
        })))
    }

    pub async fn export_template(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        data: serde_json::Map<String, serde_json::Value>,
    ) -> Result<Option<serde_json::Value>> {
        let row: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT name, content, content_type FROM public.core_doc_templates \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(template_id)
        .fetch_optional(txn.as_mut())
        .await?;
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
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        depends_on_template_id: Uuid,
        dependency_type: &str,
        created_by: &str,
    ) -> Result<std::result::Result<Option<serde_json::Value>, String>> {
        if template_id == depends_on_template_id {
            return Ok(Err("模板不能依赖自身".to_string()));
        }
        if !Self::template_exists(txn, template_id).await?
            || !Self::template_exists(txn, depends_on_template_id).await?
        {
            return Ok(Ok(None));
        }
        let cycle: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.core_doc_template_dependencies \
             WHERE template_id = $1 AND depends_on_template_id = $2 AND deleted_at IS NULL)",
        )
        .bind(depends_on_template_id)
        .bind(template_id)
        .fetch_one(txn.as_mut())
        .await?;
        if cycle {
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
        .fetch_one(txn.as_mut())
        .await?;
        Ok(Ok(Some(serde_json::json!({
            "id": row.0, "template_id": template_id,
            "depends_on_template_id": depends_on_template_id,
            "dependency_type": dependency_type, "created_at": row.1,
        }))))
    }

    pub async fn toggle_template_status(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        template_id: Uuid,
        is_enabled: Option<bool>,
    ) -> Result<Option<serde_json::Value>> {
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
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(row.map(|(id, name, enabled)| {
            serde_json::json!({ "id": id, "name": name, "is_enabled": enabled })
        }))
    }

    // ---------- 模板治理：列表 / 删除 / 统计（只读派生，不建统计表） ----------

    /// 审批单列表。`ApprovalFilter` 里每个条件都是可选的，四个列表端点（模板内 / 全部待审 /
    /// 待我审批 / 我提交的 / 我的历史）共用这一条 SQL，避免五份分页逻辑各自漂移。
    pub async fn list_approvals(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        filter: ApprovalFilter<'_>,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<serde_json::Value>, i64)> {
        type Row = (
            Uuid,
            Uuid,
            Option<String>,
            i32,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            i64,
        );
        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT a.id, a.template_id, t.name AS template_name, a.version, a.status,
                   a.submitter, a.submitter_name, a.comment,
                   a.reviewer, a.reviewer_name, a.review_comment,
                   a.created_at, a.decided_at,
                   COUNT(*) OVER () AS total
              FROM public.core_doc_template_approvals a
              LEFT JOIN public.core_doc_templates t ON t.id = a.template_id
             WHERE a.tenant_id = $1 AND a.deleted_at IS NULL
               AND ($2::uuid IS NULL OR a.template_id = $2)
               AND ($3::text IS NULL OR a.status = $3)
               AND ($4::text IS NULL OR a.submitter = $4)
               AND ($5::text IS NULL OR a.submitter IS DISTINCT FROM $5)
               AND ($6::text IS NULL OR a.submitter = $6 OR a.reviewer = $6)
             ORDER BY a.created_at DESC
             LIMIT $7 OFFSET $8
            "#,
        )
        .bind(tenant_id)
        .bind(filter.template_id)
        .bind(filter.status)
        .bind(filter.submitter)
        .bind(filter.exclude_submitter)
        .bind(filter.participant)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(txn.as_mut())
        .await?;
        let total = rows.first().map(|r| r.13).unwrap_or(0);
        let items = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.0, "template_id": r.1, "template_name": r.2,
                    "version": r.3, "status": r.4,
                    "submitter": r.5, "submitter_name": r.6, "comment": r.7,
                    "reviewer": r.8, "reviewer_name": r.9, "review_comment": r.10,
                    "created_at": r.11, "decided_at": r.12,
                })
            })
            .collect();
        Ok((items, total))
    }

    pub async fn list_assignments(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        assignee_type: Option<&str>,
        role: Option<&str>,
        page: i64,
        page_size: i64,
    ) -> Result<Option<(Vec<serde_json::Value>, i64)>> {
        if !Self::template_exists(txn, template_id).await? {
            return Ok(None);
        }
        type Row = (
            Uuid,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            DateTime<Utc>,
            i64,
        );
        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT id, assignee_type, assignee_id, assignee_name, role, created_by,
                   created_at, COUNT(*) OVER () AS total
              FROM public.core_doc_template_assignments
             WHERE tenant_id = $1 AND template_id = $2 AND deleted_at IS NULL
               AND ($3::text IS NULL OR assignee_type = $3)
               AND ($4::text IS NULL OR role = $4)
             ORDER BY created_at DESC
             LIMIT $5 OFFSET $6
            "#,
        )
        .bind(tenant_id)
        .bind(template_id)
        .bind(assignee_type)
        .bind(role)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(txn.as_mut())
        .await?;
        let total = rows.first().map(|r| r.7).unwrap_or(0);
        let items = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.0, "template_id": template_id, "assignee_type": r.1,
                    "assignee_id": r.2, "assignee_name": r.3, "role": r.4,
                    "created_by": r.5, "created_at": r.6,
                })
            })
            .collect();
        Ok(Some((items, total)))
    }

    /// 撤销分配：软删。带 `template_id` 条件，避免拿别的模板的 id 越权删。
    pub async fn delete_assignment(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        assignment_id: Uuid,
    ) -> Result<WriteOutcome> {
        let hit: Option<Uuid> = sqlx::query_scalar(
            "UPDATE public.core_doc_template_assignments SET deleted_at = NOW() \
             WHERE id = $1 AND tenant_id = $2 AND template_id = $3 AND deleted_at IS NULL \
             RETURNING id",
        )
        .bind(assignment_id)
        .bind(tenant_id)
        .bind(template_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(match hit {
            Some(id) => WriteOutcome::Done(serde_json::json!({ "id": id })),
            None => WriteOutcome::NotFound,
        })
    }

    /// 租户级用量概览。全部是聚合，没有统计表。
    pub async fn usage_stats(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        days: Option<i32>,
        template_type: Option<&str>,
    ) -> Result<serde_json::Value> {
        let total_templates: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_templates \
              WHERE tenant_id = $1 AND deleted_at IS NULL \
                AND ($2::text IS NULL OR category = $2)",
        )
        .bind(tenant_id)
        .bind(template_type)
        .fetch_one(txn.as_mut())
        .await?;
        let total_uses: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_doc_documents d \
               JOIN public.core_doc_templates t ON t.id = d.template_id \
              WHERE d.tenant_id = $1 AND d.deleted_at IS NULL \
                AND ($2::text IS NULL OR t.category = $2)",
        )
        .bind(tenant_id)
        .bind(template_type)
        .fetch_one(txn.as_mut())
        .await?;
        let active_users: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT d.created_by) FROM public.core_doc_documents d \
               JOIN public.core_doc_templates t ON t.id = d.template_id \
              WHERE d.tenant_id = $1 AND d.deleted_at IS NULL \
                AND ($2::text IS NULL OR t.category = $2)",
        )
        .bind(tenant_id)
        .bind(template_type)
        .fetch_one(txn.as_mut())
        .await?;
        // 用整数算出「百分比 ×100」，再换成 u32 走 `f64::from`（无精度损失，也不需要 clippy 豁免）。
        let avg = if total_templates > 0 {
            let hundredths = total_uses.saturating_mul(100) / total_templates;
            let hundredths = u32::try_from(hundredths).unwrap_or(u32::MAX);
            f64::from(hundredths) / 100.0
        } else {
            0.0
        };
        // `period` 不是装饰参数：给了就按窗口再算一次用量，没给就只回全量。
        let uses_in_period = match days {
            Some(days) => Some(
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM public.core_doc_documents d \
                       JOIN public.core_doc_templates t ON t.id = d.template_id \
                      WHERE d.tenant_id = $1 AND d.deleted_at IS NULL \
                        AND d.created_at >= NOW() - make_interval(days => $2) \
                        AND ($3::text IS NULL OR t.category = $3)",
                )
                .bind(tenant_id)
                .bind(days)
                .bind(template_type)
                .fetch_one(txn.as_mut())
                .await?,
            ),
            None => None,
        };
        Ok(serde_json::json!({
            "total_templates": total_templates,
            "total_uses": total_uses,
            "avg_uses_per_template": avg,
            "active_users": active_users,
            "uses_in_period": uses_in_period,
        }))
    }

    /// 模板使用排行。`days` 决定 `uses_in_period` 的窗口（周/月/季/年由 handler 换算成天数）。
    /// 没有埋点表，`view_count` / `conversion_rate` 不提供——契约跟着数据走。
    pub async fn top_templates(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        limit: i64,
        days: i32,
        template_type: Option<&str>,
    ) -> Result<Vec<serde_json::Value>> {
        type Row = (
            Uuid,
            String,
            Option<String>,
            i64,
            i64,
            Option<DateTime<Utc>>,
        );
        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT t.id, t.name, t.category,
                   COUNT(d.id) AS total_uses,
                   COUNT(d.id) FILTER (WHERE d.created_at >= NOW() - make_interval(days => $4))
                       AS uses_in_period,
                   MAX(d.created_at) AS last_used_at
              FROM public.core_doc_templates t
              LEFT JOIN public.core_doc_documents d
                     ON d.template_id = t.id AND d.deleted_at IS NULL
             WHERE t.tenant_id = $1 AND t.deleted_at IS NULL
               AND ($3::text IS NULL OR t.category = $3)
             GROUP BY t.id, t.name, t.category
             ORDER BY total_uses DESC, t.name
             LIMIT $2
            "#,
        )
        .bind(tenant_id)
        .bind(limit.clamp(1, 100))
        .bind(template_type)
        .bind(days)
        .fetch_all(txn.as_mut())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "template_id": r.0, "template_name": r.1, "template_type": r.2,
                    "total_uses": r.3, "uses_in_period": r.4, "last_used_at": r.5,
                })
            })
            .collect())
    }

    /// 依赖列表：把被依赖模板的名字一起带出来，前端不用再拉一遍模板表。
    pub async fn list_dependencies(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        if !Self::template_exists(txn, template_id).await? {
            return Ok(None);
        }
        type Row = (
            Uuid,
            Uuid,
            Option<String>,
            String,
            Option<String>,
            DateTime<Utc>,
        );
        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT dep.id, dep.depends_on_template_id, t.name, dep.dependency_type,
                   dep.created_by, dep.created_at
              FROM public.core_doc_template_dependencies dep
              LEFT JOIN public.core_doc_templates t ON t.id = dep.depends_on_template_id
             WHERE dep.tenant_id = $1 AND dep.template_id = $2 AND dep.deleted_at IS NULL
             ORDER BY dep.created_at
            "#,
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_all(txn.as_mut())
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.0, "template_id": template_id,
                        "depends_on_template_id": r.1, "depends_on_template_name": r.2,
                        "dependency_type": r.3, "created_by": r.4, "created_at": r.5,
                    })
                })
                .collect(),
        ))
    }

    pub async fn remove_dependency(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        dependency_id: Uuid,
    ) -> Result<WriteOutcome> {
        let hit: Option<Uuid> = sqlx::query_scalar(
            "UPDATE public.core_doc_template_dependencies SET deleted_at = NOW() \
             WHERE id = $1 AND tenant_id = $2 AND template_id = $3 AND deleted_at IS NULL \
             RETURNING id",
        )
        .bind(dependency_id)
        .bind(tenant_id)
        .bind(template_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(match hit {
            Some(id) => WriteOutcome::Done(serde_json::json!({ "id": id })),
            None => WriteOutcome::NotFound,
        })
    }

    /// 版本时间线：状态流转与激活时间都在这张表上，不再单独建 history 表。
    pub async fn version_history(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        if !Self::template_exists(txn, template_id).await? {
            return Ok(None);
        }
        type Row = (
            i32,
            String,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        );
        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT version, status, changelog, created_by, created_at, activated_at
              FROM public.core_doc_template_versions
             WHERE tenant_id = $1 AND template_id = $2 AND deleted_at IS NULL
             ORDER BY version DESC
            "#,
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_all(txn.as_mut())
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|r| {
                    serde_json::json!({
                        "version": r.0, "status": r.1, "changelog": r.2,
                        "created_by": r.3, "created_at": r.4, "activated_at": r.5,
                    })
                })
                .collect(),
        ))
    }

    pub async fn template_changelog(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        if !Self::template_exists(txn, template_id).await? {
            return Ok(None);
        }
        let rows: Vec<(i32, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT version, changelog, created_by, created_at \
               FROM public.core_doc_template_versions \
              WHERE tenant_id = $1 AND template_id = $2 AND deleted_at IS NULL \
                AND changelog IS NOT NULL AND btrim(changelog) <> '' \
              ORDER BY version DESC",
        )
        .bind(tenant_id)
        .bind(template_id)
        .fetch_all(txn.as_mut())
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|r| {
                    serde_json::json!({
                        "version": r.0, "changelog": r.1, "created_by": r.2, "created_at": r.3,
                    })
                })
                .collect(),
        ))
    }

    /// 删除某个版本：`active` 版本不允许删（删了模板当前内容就没有出处），返回 409。
    pub async fn delete_template_version(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        template_id: Uuid,
        version: i32,
    ) -> Result<WriteOutcome> {
        let current: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, status FROM public.core_doc_template_versions \
             WHERE tenant_id = $1 AND template_id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(tenant_id)
        .bind(template_id)
        .bind(version)
        .fetch_optional(txn.as_mut())
        .await?;
        let Some((id, status)) = current else {
            return Ok(WriteOutcome::NotFound);
        };
        if status == "active" {
            return Ok(WriteOutcome::Conflict(
                "当前激活版本不能删除，请先激活其它版本".to_string(),
            ));
        }
        sqlx::query(
            "UPDATE public.core_doc_template_versions SET deleted_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .execute(txn.as_mut())
        .await?;
        Ok(WriteOutcome::Done(serde_json::json!({
            "template_id": template_id, "version": version, "deleted": true,
        })))
    }

    // ---------- 工作区：删除 / 目录树 / 移动 / 复制 / 排序 / 回收站 / 搜索 / 统计 ----------
    //
    // 口径（与 migration 20261213152141 一致）：
    // - 文档/文件夹的 `deleted_at` 是「进回收站」的唯一真源；
    //   `workspace_items.deleted_at` 只表示「移出工作区」，两者不混用。
    // - 工作区只决定「哪些条目被这个视图引用」，不复制文档所有权。

    async fn workspace_visible(
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
    ) -> Result<bool> {
        let hit: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_workspaces WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(hit.is_some())
    }

    /// 工作区软删 + 级联软删条目归属行（文档本身不动，属主仍是原文档）。
    pub async fn delete_workspace(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        _tenant_id: Uuid,
        workspace_id: Uuid,
    ) -> Result<bool> {
        let row: Option<Uuid> = sqlx::query_scalar(
            "UPDATE public.core_doc_workspaces SET deleted_at = NOW(), updated_at = NOW() \
             WHERE id = $1 AND deleted_at IS NULL RETURNING id",
        )
        .bind(workspace_id)
        .fetch_optional(txn.as_mut())
        .await?;
        if row.is_none() {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE public.core_doc_workspace_items SET deleted_at = NOW() \
             WHERE workspace_id = $1 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .execute(txn.as_mut())
        .await?;
        Ok(true)
    }

    /// 目录树：根由「parent 不在本工作区条目集合内」决定，层级来自 documents.folder_id / folders.parent_id。
    pub async fn workspace_tree(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
        depth: i32,
        include_trashed: bool,
    ) -> Result<Option<Vec<serde_json::Value>>> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(None);
        }
        let rows: Vec<(
            String,
            Uuid,
            Option<String>,
            Option<Uuid>,
            Option<DateTime<Utc>>,
            Option<i64>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT i.item_type,
                   i.item_id,
                   COALESCE(d.title, f.name),
                   COALESCE(d.folder_id, f.parent_id),
                   COALESCE(d.updated_at, f.updated_at),
                   d.file_size,
                   d.mime_type
              FROM public.core_doc_workspace_items i
              LEFT JOIN public.core_doc_documents d
                     ON i.item_type = 'document' AND d.id = i.item_id
                    AND ($2 OR d.deleted_at IS NULL)
              LEFT JOIN public.core_doc_folders f
                     ON i.item_type = 'folder' AND f.id = i.item_id
                    AND ($2 OR f.deleted_at IS NULL)
             WHERE i.workspace_id = $1 AND i.deleted_at IS NULL
               AND (d.id IS NOT NULL OR f.id IS NOT NULL)
             ORDER BY i.sort_order, i.created_at
            "#,
        )
        .bind(workspace_id)
        .bind(include_trashed)
        .fetch_all(txn.as_mut())
        .await?;

        // 先建 node 表，再按 parent_id 挂子节点；parent 不在集合内的视为根。
        use std::collections::HashMap;
        let mut nodes: HashMap<Uuid, serde_json::Value> = HashMap::new();
        let mut parents: HashMap<Uuid, Option<Uuid>> = HashMap::new();
        for (item_type, id, name, parent_id, updated_at, file_size, mime_type) in rows {
            nodes.insert(
                id,
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "type": if item_type == "folder" { "folder" } else { "document" },
                    "parent_id": parent_id,
                    "children": [],
                    "metadata": {
                        "size": file_size,
                        "mime_type": mime_type,
                        "updated_at": updated_at,
                    },
                }),
            );
            parents.insert(id, parent_id);
        }
        let known: Vec<Uuid> = nodes.keys().copied().collect();
        let mut roots: Vec<Uuid> = Vec::new();
        for id in &known {
            match parents.get(id).copied().flatten() {
                Some(parent) if nodes.contains_key(&parent) => {}
                _ => roots.push(*id),
            }
        }
        // 子节点倒序挂载，保证顺序稳定
        let mut ordered: Vec<(Option<Uuid>, Uuid)> = known
            .iter()
            .map(|id| (parents.get(id).copied().flatten(), *id))
            .collect();
        ordered.sort_by_key(|(_, id)| *id);
        let mut children: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (parent, id) in ordered {
            if let Some(parent) = parent {
                if nodes.contains_key(&parent) {
                    children.entry(parent).or_default().push(id);
                }
            }
        }

        fn build(
            id: Uuid,
            nodes: &mut HashMap<Uuid, serde_json::Value>,
            children: &HashMap<Uuid, Vec<Uuid>>,
            level: i32,
            max_depth: i32,
        ) -> serde_json::Value {
            let mut node = nodes.remove(&id).unwrap_or(serde_json::Value::Null);
            if level < max_depth {
                let kids: Vec<serde_json::Value> = children
                    .get(&id)
                    .map(|ids| {
                        ids.iter()
                            .map(|child| build(*child, nodes, children, level + 1, max_depth))
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(obj) = node.as_object_mut() {
                    obj.insert("children".to_string(), serde_json::Value::Array(kids));
                }
            }
            node
        }

        let max_depth = depth.clamp(1, 10);
        roots.sort();
        let tree = roots
            .into_iter()
            .map(|id| build(id, &mut nodes, &children, 1, max_depth))
            .collect();
        Ok(Some(tree))
    }

    /// 移动条目：文档改 `folder_id`，文件夹改 `parent_id`（禁止移入自身子树）。
    pub async fn move_items(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        workspace_id: Uuid,
        item_ids: &[Uuid],
        target_folder_id: Option<Uuid>,
    ) -> Result<MoveOutcome> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(MoveOutcome::WorkspaceNotFound);
        }
        if let Some(folder_id) = target_folder_id {
            let hit: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM public.core_doc_folders WHERE id = $1 AND deleted_at IS NULL",
            )
            .bind(folder_id)
            .fetch_optional(txn.as_mut())
            .await?;
            if hit.is_none() {
                return Ok(MoveOutcome::TargetNotFound);
            }
        }
        let mut moved = 0i64;
        for item_id in item_ids {
            let doc: Option<Uuid> = sqlx::query_scalar(
                "UPDATE public.core_doc_documents SET folder_id = $2, updated_at = NOW() \
                 WHERE id = $1 AND deleted_at IS NULL RETURNING id",
            )
            .bind(item_id)
            .bind(target_folder_id)
            .fetch_optional(txn.as_mut())
            .await?;
            let (item_type, hit) = match doc {
                Some(_) => ("document", true),
                None => {
                    if let Some(target) = target_folder_id {
                        // 目标不能是「被移动文件夹」自己或它的子孙
                        let cycle: Option<i32> = sqlx::query_scalar(
                            r#"
                            WITH RECURSIVE sub AS (
                                SELECT id FROM public.core_doc_folders WHERE id = $1
                                UNION ALL
                                SELECT f.id FROM public.core_doc_folders f
                                  JOIN sub s ON f.parent_id = s.id
                            )
                            SELECT 1 FROM sub WHERE id = $2
                            "#,
                        )
                        .bind(target)
                        .bind(item_id)
                        .fetch_optional(txn.as_mut())
                        .await?;
                        if cycle.is_some() {
                            return Ok(MoveOutcome::Cycle);
                        }
                    }
                    let folder: Option<Uuid> = sqlx::query_scalar(
                        "UPDATE public.core_doc_folders SET parent_id = $2, updated_at = NOW() \
                         WHERE id = $1 AND deleted_at IS NULL RETURNING id",
                    )
                    .bind(item_id)
                    .bind(target_folder_id)
                    .fetch_optional(txn.as_mut())
                    .await?;
                    ("folder", folder.is_some())
                }
            };
            if hit {
                moved += 1;
                sqlx::query(
                    r#"
                    INSERT INTO public.core_doc_workspace_items (tenant_id, workspace_id, item_type, item_id)
                    VALUES ($1, $2, $3, $4)
                    ON CONFLICT (workspace_id, item_type, item_id)
                    DO UPDATE SET deleted_at = NULL
                    "#,
                )
                .bind(tenant_id)
                .bind(workspace_id)
                .bind(item_type)
                .bind(item_id)
                .execute(txn.as_mut())
                .await?;
            }
        }
        Ok(MoveOutcome::Moved(moved))
    }

    /// 复制条目：文档复制一行（内容不动），文件夹按层级重建并连同其下文档一起复制。
    pub async fn copy_items(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        tenant_id: Uuid,
        workspace_id: Uuid,
        item_ids: &[Uuid],
        target_folder_id: Option<Uuid>,
    ) -> Result<CopyOutcome> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(CopyOutcome::WorkspaceNotFound);
        }
        if let Some(folder_id) = target_folder_id {
            let hit: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM public.core_doc_folders WHERE id = $1 AND deleted_at IS NULL",
            )
            .bind(folder_id)
            .fetch_optional(txn.as_mut())
            .await?;
            if hit.is_none() {
                return Ok(CopyOutcome::TargetNotFound);
            }
        }
        let mut copied = 0i64;
        for item_id in item_ids {
            // 文档
            let new_doc: Option<Uuid> = sqlx::query_scalar(
                r#"
                INSERT INTO public.core_doc_documents
                    (tenant_id, title, folder_id, content, content_type, status, version,
                     tags, description, file_name, file_path, file_size, mime_type,
                     created_by, created_at, updated_at)
                SELECT d.tenant_id, d.title || ' (副本)', $2, d.content, d.content_type,
                       COALESCE(d.status, 'draft'), 1, d.tags, d.description,
                       d.file_name, d.file_path, d.file_size, d.mime_type,
                       d.created_by, NOW(), NOW()
                  FROM public.core_doc_documents d
                 WHERE d.id = $1 AND d.deleted_at IS NULL
                RETURNING id
                "#,
            )
            .bind(item_id)
            .bind(target_folder_id)
            .fetch_optional(txn.as_mut())
            .await?;
            if let Some(doc_id) = new_doc {
                copied += 1;
                sqlx::query(
                    "INSERT INTO public.core_doc_workspace_items (tenant_id, workspace_id, item_type, item_id) \
                     VALUES ($1, $2, 'document', $3) ON CONFLICT DO NOTHING",
                )
                .bind(tenant_id)
                .bind(workspace_id)
                .bind(doc_id)
                .execute(txn.as_mut())
                .await?;
                continue;
            }

            // 文件夹：先取子树（含自身），按 depth 升序重建
            let folders: Vec<(Uuid, Option<Uuid>, String, Option<String>, i32)> = sqlx::query_as(
                r#"
                WITH RECURSIVE sub AS (
                    SELECT id, parent_id, name, description, 0 AS depth
                      FROM public.core_doc_folders
                     WHERE id = $1 AND deleted_at IS NULL
                    UNION ALL
                    SELECT f.id, f.parent_id, f.name, f.description, s.depth + 1
                      FROM public.core_doc_folders f
                      JOIN sub s ON f.parent_id = s.id
                     WHERE f.deleted_at IS NULL AND s.depth < 20
                )
                SELECT id, parent_id, name, description, depth FROM sub ORDER BY depth
                "#,
            )
            .bind(item_id)
            .fetch_all(txn.as_mut())
            .await?;
            if folders.is_empty() {
                continue;
            }
            let mut mapping: std::collections::HashMap<Uuid, Uuid> =
                std::collections::HashMap::new();
            for (old_id, _parent, name, description, depth) in &folders {
                let parent = if *depth == 0 {
                    target_folder_id
                } else {
                    mapping.get(&_parent.unwrap_or(*old_id)).copied()
                };
                let new_id: Uuid = sqlx::query_scalar(
                    "INSERT INTO public.core_doc_folders (tenant_id, name, parent_id, description, created_by, created_at, updated_at) \
                     SELECT tenant_id, $2, $3, $4, created_by, NOW(), NOW() FROM public.core_doc_folders WHERE id = $1 \
                     RETURNING id",
                )
                .bind(old_id)
                .bind(format!("{name} (副本)"))
                .bind(parent)
                .bind(description)
                .fetch_one(txn.as_mut())
                .await?;
                mapping.insert(*old_id, new_id);
                copied += 1;
                sqlx::query(
                    "INSERT INTO public.core_doc_workspace_items (tenant_id, workspace_id, item_type, item_id) \
                     VALUES ($1, $2, 'folder', $3) ON CONFLICT DO NOTHING",
                )
                .bind(tenant_id)
                .bind(workspace_id)
                .bind(new_id)
                .execute(txn.as_mut())
                .await?;

                // 该层文件夹下的文档一并复制
                let docs: Vec<Uuid> = sqlx::query_scalar(
                    "INSERT INTO public.core_doc_documents \
                        (tenant_id, title, folder_id, content, content_type, status, version, tags, \
                         description, file_name, file_path, file_size, mime_type, created_by, created_at, updated_at) \
                     SELECT d.tenant_id, d.title, $2, d.content, d.content_type, COALESCE(d.status,'draft'), 1, \
                            d.tags, d.description, d.file_name, d.file_path, d.file_size, d.mime_type, \
                            d.created_by, NOW(), NOW() \
                       FROM public.core_doc_documents d \
                      WHERE d.folder_id = $1 AND d.deleted_at IS NULL \
                     RETURNING id",
                )
                .bind(old_id)
                .bind(new_id)
                .fetch_all(txn.as_mut())
                .await?;
                for doc_id in docs {
                    copied += 1;
                    sqlx::query(
                        "INSERT INTO public.core_doc_workspace_items (tenant_id, workspace_id, item_type, item_id) \
                         VALUES ($1, $2, 'document', $3) ON CONFLICT DO NOTHING",
                    )
                    .bind(tenant_id)
                    .bind(workspace_id)
                    .bind(doc_id)
                    .execute(txn.as_mut())
                    .await?;
                }
            }
        }
        Ok(CopyOutcome::Copied(copied))
    }

    /// 排序：按 sort_by 计算名次并整体写回 `sort_order`，刷新后顺序保持。
    pub async fn sort_items(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
        sort_by: &str,
        order: &str,
    ) -> Result<SortOutcome> {
        let key = match sort_by {
            "name" => "COALESCE(d.title, f.name)",
            "date" => "COALESCE(d.updated_at, f.updated_at)",
            "size" => "d.file_size",
            "type" => "i.item_type",
            _ => return Ok(SortOutcome::InvalidParam("sort_by")),
        };
        let dir = match order {
            "asc" => "ASC",
            "desc" => "DESC",
            _ => return Ok(SortOutcome::InvalidParam("order")),
        };
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(SortOutcome::WorkspaceNotFound);
        }
        let sql = format!(
            r#"
            WITH ranked AS (
                SELECT i.id,
                       ROW_NUMBER() OVER (ORDER BY {key} {dir} NULLS LAST, i.created_at) AS rn
                  FROM public.core_doc_workspace_items i
                  LEFT JOIN public.core_doc_documents d
                         ON i.item_type = 'document' AND d.id = i.item_id
                  LEFT JOIN public.core_doc_folders f
                         ON i.item_type = 'folder' AND f.id = i.item_id
                 WHERE i.workspace_id = $1 AND i.deleted_at IS NULL
            )
            UPDATE public.core_doc_workspace_items w
               SET sort_order = r.rn
              FROM ranked r
             WHERE w.id = r.id
            "#
        );
        let affected = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .execute(txn.as_mut())
            .await?
            .rows_affected();
        Ok(SortOutcome::Sorted(affected))
    }

    /// 回收站列表：工作区引用 + 文档/文件夹已软删；`expires_at` 由保留期常量推导。
    pub async fn list_trash(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
        item_type: Option<&str>,
        page: i64,
        page_size: i64,
    ) -> Result<Option<(Vec<serde_json::Value>, i64)>> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(None);
        }
        let rows: Vec<(
            Uuid,
            String,
            String,
            DateTime<Utc>,
            Option<i64>,
            Option<Uuid>,
            i64,
        )> = sqlx::query_as(
            r#"
            WITH trashed AS (
                SELECT i.item_id AS id, d.title AS name, 'document'::text AS item_type,
                       d.deleted_at, d.file_size AS size, d.folder_id AS parent_id
                  FROM public.core_doc_workspace_items i
                  JOIN public.core_doc_documents d
                    ON i.item_type = 'document' AND d.id = i.item_id
                 WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND d.deleted_at IS NOT NULL
                UNION ALL
                SELECT i.item_id, f.name, 'folder'::text, f.deleted_at, NULL::bigint, f.parent_id
                  FROM public.core_doc_workspace_items i
                  JOIN public.core_doc_folders f
                    ON i.item_type = 'folder' AND f.id = i.item_id
                 WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND f.deleted_at IS NOT NULL
            ), filtered AS (
                SELECT * FROM trashed WHERE ($2::text IS NULL OR item_type = $2)
            )
            SELECT id, name, item_type, deleted_at, size, parent_id, COUNT(*) OVER () AS total
              FROM filtered
             ORDER BY deleted_at DESC
             LIMIT $3 OFFSET $4
            "#,
        )
        .bind(workspace_id)
        .bind(item_type)
        .bind(page_size)
        .bind((page - 1).max(0) * page_size)
        .fetch_all(txn.as_mut())
        .await?;
        let total = rows.first().map(|r| r.6).unwrap_or(0);
        let values = rows
            .into_iter()
            .map(|(id, name, item_type, deleted_at, size, parent_id, _)| {
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "item_type": item_type,
                    "deleted_at": deleted_at,
                    "deleted_by": serde_json::Value::Null,
                    "expires_at": deleted_at + chrono::Duration::days(TRASH_RETENTION_DAYS),
                    "original_path": parent_id,
                    "size": size,
                })
            })
            .collect();
        Ok(Some((values, total)))
    }

    /// 彻底删除一条回收站条目。非空文件夹拒绝（否则其下文档会变成孤儿）。
    pub async fn purge_trash_item(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
        item_id: Uuid,
    ) -> Result<PurgeOutcome> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(PurgeOutcome::NotFound);
        }
        let doc: Option<Uuid> = sqlx::query_scalar(
            r#"
            DELETE FROM public.core_doc_documents d
             USING public.core_doc_workspace_items i
             WHERE i.workspace_id = $1 AND i.item_type = 'document' AND i.item_id = d.id
               AND d.id = $2 AND d.deleted_at IS NOT NULL
            RETURNING d.id
            "#,
        )
        .bind(workspace_id)
        .bind(item_id)
        .fetch_optional(txn.as_mut())
        .await?;
        if doc.is_some() {
            return Ok(PurgeOutcome::Purged);
        }
        let non_empty: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM public.core_doc_documents WHERE folder_id = $1 AND deleted_at IS NULL LIMIT 1",
        )
        .bind(item_id)
        .fetch_optional(txn.as_mut())
        .await?;
        if non_empty.is_some() {
            return Ok(PurgeOutcome::FolderNotEmpty);
        }
        let folder: Option<Uuid> = sqlx::query_scalar(
            r#"
            DELETE FROM public.core_doc_folders f
             USING public.core_doc_workspace_items i
             WHERE i.workspace_id = $1 AND i.item_type = 'folder' AND i.item_id = f.id
               AND f.id = $2 AND f.deleted_at IS NOT NULL
            RETURNING f.id
            "#,
        )
        .bind(workspace_id)
        .bind(item_id)
        .fetch_optional(txn.as_mut())
        .await?;
        Ok(if folder.is_some() {
            PurgeOutcome::Purged
        } else {
            PurgeOutcome::NotFound
        })
    }

    /// 清空回收站：先删文档，再自底向上删文件夹（一次只删「子层已空」的）。
    pub async fn empty_trash(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
    ) -> Result<Option<i64>> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(None);
        }
        let docs = sqlx::query(
            r#"
            DELETE FROM public.core_doc_documents d
             USING public.core_doc_workspace_items i
             WHERE i.workspace_id = $1 AND i.item_type = 'document' AND i.item_id = d.id
               AND d.deleted_at IS NOT NULL
            "#,
        )
        .bind(workspace_id)
        .execute(txn.as_mut())
        .await?
        .rows_affected();
        let mut deleted = docs.cast_signed();
        for _ in 0..10 {
            let folders = sqlx::query(
                r#"
                DELETE FROM public.core_doc_folders f
                 USING public.core_doc_workspace_items i
                 WHERE i.workspace_id = $1 AND i.item_type = 'folder' AND i.item_id = f.id
                   AND f.deleted_at IS NOT NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM public.core_doc_folders c
                        WHERE c.parent_id = f.id AND c.deleted_at IS NULL
                   )
                   AND NOT EXISTS (
                       SELECT 1 FROM public.core_doc_documents c
                        WHERE c.folder_id = f.id AND c.deleted_at IS NULL
                   )
                "#,
            )
            .bind(workspace_id)
            .execute(txn.as_mut())
            .await?
            .rows_affected();
            deleted += folders.cast_signed();
            if folders == 0 {
                break;
            }
        }
        Ok(Some(deleted))
    }

    /// 工作区内搜索：范围由 `workspace_items` 决定，按标题匹配（不扫 content 大字段）。
    pub async fn search_workspace(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
        keyword: Option<&str>,
        item_type: Option<&str>,
        page: i64,
        page_size: i64,
    ) -> Result<Option<(Vec<serde_json::Value>, i64)>> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(None);
        }
        let rows: Vec<(
            Uuid,
            String,
            String,
            Option<Uuid>,
            Option<DateTime<Utc>>,
            Option<i64>,
            i64,
        )> = sqlx::query_as(
            r#"
            WITH scoped AS (
                SELECT d.id, d.title AS name, 'document'::text AS item_type,
                       d.folder_id AS parent_id, d.updated_at, d.file_size
                  FROM public.core_doc_workspace_items i
                  JOIN public.core_doc_documents d
                    ON i.item_type = 'document' AND d.id = i.item_id
                 WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND d.deleted_at IS NULL
                UNION ALL
                SELECT f.id, f.name, 'folder'::text, f.parent_id, f.updated_at, NULL::bigint
                  FROM public.core_doc_workspace_items i
                  JOIN public.core_doc_folders f
                    ON i.item_type = 'folder' AND f.id = i.item_id
                 WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND f.deleted_at IS NULL
            ), filtered AS (
                SELECT * FROM scoped
                 WHERE ($2::text IS NULL OR name ILIKE '%' || $2 || '%')
                   AND ($3::text IS NULL OR item_type = $3)
            )
            SELECT id, name, item_type, parent_id, updated_at, file_size, COUNT(*) OVER () AS total
              FROM filtered
             ORDER BY updated_at DESC
             LIMIT $4 OFFSET $5
            "#,
        )
        .bind(workspace_id)
        .bind(keyword)
        .bind(item_type)
        .bind(page_size)
        .bind((page - 1).max(0) * page_size)
        .fetch_all(txn.as_mut())
        .await?;
        let total = rows.first().map(|r| r.6).unwrap_or(0);
        let values = rows
            .into_iter()
            .map(|(id, name, item_type, parent_id, updated_at, size, _)| {
                serde_json::json!({
                    "id": id, "name": name, "type": item_type, "parent_id": parent_id,
                    "metadata": { "size": size, "updated_at": updated_at },
                })
            })
            .collect();
        Ok(Some((values, total)))
    }

    /// 工作区统计：全部由真实行聚合；没有来源的字段（成员数、存储上限）不再出现在响应里。
    pub async fn workspace_stats(
        &self,
        txn: &mut Transaction<'static, Postgres>,
        workspace_id: Uuid,
    ) -> Result<Option<serde_json::Value>> {
        if !Self::workspace_visible(txn, workspace_id).await? {
            return Ok(None);
        }
        let docs: (i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT COUNT(*),
                   COALESCE(SUM(d.file_size), 0)::bigint,
                   COUNT(*) FILTER (WHERE d.updated_at > NOW() - INTERVAL '7 days')
              FROM public.core_doc_workspace_items i
              JOIN public.core_doc_documents d
                ON i.item_type = 'document' AND d.id = i.item_id
             WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND d.deleted_at IS NULL
            "#,
        )
        .bind(workspace_id)
        .fetch_one(txn.as_mut())
        .await?;
        let folders: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
              FROM public.core_doc_workspace_items i
              JOIN public.core_doc_folders f
                ON i.item_type = 'folder' AND f.id = i.item_id
             WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND f.deleted_at IS NULL
            "#,
        )
        .bind(workspace_id)
        .fetch_one(txn.as_mut())
        .await?;
        let by_type: Vec<(String, i64, i64)> = sqlx::query_as(
            r#"
            SELECT CASE
                     WHEN d.mime_type IS NULL OR d.mime_type = '' THEN 'other'
                     WHEN d.mime_type LIKE 'image/%' THEN 'image'
                     WHEN d.mime_type LIKE 'video/%' THEN 'video'
                     WHEN d.mime_type LIKE 'audio/%' THEN 'audio'
                     WHEN d.mime_type = 'application/pdf' THEN 'pdf'
                     WHEN d.mime_type LIKE '%word%' OR d.mime_type LIKE '%msword%' THEN 'word'
                     WHEN d.mime_type LIKE '%excel%' OR d.mime_type LIKE '%spreadsheet%' THEN 'sheet'
                     WHEN d.mime_type LIKE '%powerpoint%' OR d.mime_type LIKE '%presentation%' THEN 'slide'
                     WHEN d.mime_type LIKE 'text/%' THEN 'text'
                     ELSE 'other'
                   END AS bucket,
                   COUNT(*),
                   COALESCE(SUM(d.file_size), 0)::bigint
              FROM public.core_doc_workspace_items i
              JOIN public.core_doc_documents d
                ON i.item_type = 'document' AND d.id = i.item_id
             WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND d.deleted_at IS NULL
             GROUP BY bucket
             ORDER BY COUNT(*) DESC
            "#,
        )
        .bind(workspace_id)
        .fetch_all(txn.as_mut())
        .await?;
        Ok(Some(serde_json::json!({
            "total_documents": docs.0,
            "total_folders": folders,
            "total_size": docs.1,
            "recently_modified": docs.2,
            "by_type": by_type
                .into_iter()
                .map(|(bucket, count, size)| serde_json::json!({
                    "type": bucket, "count": count, "size": size,
                }))
                .collect::<Vec<_>>(),
        })))
    }
}
