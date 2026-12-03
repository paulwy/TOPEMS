use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Result, Transaction};
use topems_shared_auth::middleware::tenant_scope::{BindTenantScope, TenantScope};
use topems_shared_db::audit::{AuditLogService, AuditOrigin, CreateAuditLogRequest};
use topems_shared_db::scope::ScopedTxn;
use uuid::Uuid;

use super::super::models::{
    CreateDocumentRequest, Document, DocumentVersion, UpdateDocumentRequest,
};

/// 版本功能上线前已存在、且从未产生版本行的文档，首次保存时先补的基线说明。
const BASELINE_VERSION_SUMMARY: &str = "历史内容基线（版本功能启用前的当前内容）";

/// 文档当前状态的轻量快照，仅用于版本编号与基线补录。
#[derive(Debug, sqlx::FromRow)]
struct DocVersionSnapshot {
    version: Option<i32>,
    content: Option<String>,
    created_by: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

/// 恢复版本的结果：用于区分「文档不存在」「版本不存在」与成功。
#[derive(Debug)]
pub enum RestoreVersionResult {
    Restored(Box<Document>),
    DocumentNotFound,
    VersionNotFound,
}

pub struct DocumentService {
    pool: PgPool,
}

impl DocumentService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// 请求级租户作用域：本事务内 `SET LOCAL app.tenant_id`，事务内所有语句共用同一连接。
    ///
    /// 为什么必须是事务级（`set_config(..., true)`）而不是会话级：
    /// `self.pool` 每次查询会从池里随机借一条连接，会话级 GUC 设在中间件独占的那条连接上，
    /// 业务查询很可能借到另一条干净连接 → `app.tenant_id` 为空 → RLS 三分支全不成立 → 恒 0 行
    /// （fail-closed，superadmin 也查不到）。事务级 GUC 随事务绑定连接，查询语句必然继承。
    ///
    /// 租户取值：普通用户传真实租户（命中 `tenant_id = current_setting('app.tenant_id')` 分支）；
    /// superadmin / 无租户传 nil UUID（命中策略里的 `'00000000-0000-0000-0000-000000000000'` 全零旁路）。
    async fn tenant_txn(&self, tenant_id: Option<Uuid>) -> Result<Transaction<'static, Postgres>> {
        let mut tx = self.pool.begin().await?;
        let rls_tenant = tenant_id
            .map(|t| t.to_string())
            .unwrap_or_else(|| Uuid::nil().to_string());
        sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'off', true)",
        )
        .bind(rls_tenant)
        .execute(&mut *tx)
        .await?;
        Ok(tx)
    }

    /// 按 [`TenantScope`] 开启事务：A/B 类走 `from_claims`（租户 / 超管系统通道 / 服务令牌系统通道），
    /// C 类走 `require_tenant`。
    ///
    /// 系统通道同时置 `app.rls_system='on'`，供 SQL 里的显式系统通道谓词判定；
    /// 租户通道置 `off` 并绑定真实租户，二者互斥，不存在「绑空就全量」的降级。
    async fn scoped_txn(&self, scope: &TenantScope) -> Result<Transaction<'static, Postgres>> {
        let mut tx = self.pool.begin().await?;
        let rls_tenant = scope
            .tenant_id()
            .map(|t| t.to_string())
            .unwrap_or_else(|| Uuid::nil().to_string());
        sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', $2, true)",
        )
        .bind(rls_tenant)
        .bind(if scope.is_system() { "on" } else { "off" })
        .execute(&mut *tx)
        .await?;
        Ok(tx)
    }

    pub async fn list_documents(&self, scope: &mut ScopedTxn<'_>) -> Result<Vec<Document>> {
        // 隔离以显式租户条件为主路径，RLS 只作兜底：
        // 1) 显式条件不依赖 RLS 是否启用，测试库/误配置下仍能拦住跨租户读取；
        // 2) 系统通道（`app.rls_system='on'`）放行全量，与策略里的系统分支语义一致；
        // 3) GUC 缺失时 NULLIF 后为 NULL → 条件不成立（fail-closed，不返回任何行）。
        //
        // 线上策略已与本谓词同构（2026-11-18 只读核对）：public.core_doc_documents
        // 的 relrowsecurity / relforcerowsecurity 均为 true，策略名
        // `tenant_isolation_core_doc_documents`，判定为
        //   COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        //   OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
        // 属于严格 fail-closed。
        // 漂移在仓库迁移侧：20260908000016_rls_enable_all.sql 仍创建基于
        // `app.current_tenant_id` 的旧契约策略（未设置即放行），
        // 20261015000076_rls_tenant_policy_batch_app.sql 又会追加一条
        // 「tenant_id IS NULL / nil 租户也放行」的同名策略，两者都不含系统通道分支，
        // 且 FOR ALL 策略按 OR 合并 → 重建库会回落到宽松版。
        // 待办：补一条收敛迁移，使仓库重建结果与线上一致。
        let rows = sqlx::query_as::<_, Document>(
            r#"SELECT id, tenant_id, title, folder_id, template_id, content, content_type, status, version, tags, description, file_name, file_path, file_size, mime_type, published_at, published_by, archived_at, archived_by, created_by, created_at, updated_at FROM public.core_doc_documents WHERE deleted_at IS NULL AND (COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid) ORDER BY created_at DESC"#,
        )
        .fetch_all(&mut *scope)
        .await?;
        Ok(rows)
    }

    pub async fn get_document(
        &self,
        scope: &mut ScopedTxn<'_>,
        document_id: Uuid,
    ) -> Result<Option<Document>> {
        let row = sqlx::query_as::<_, Document>(
            r#"SELECT id, tenant_id, title, folder_id, template_id, content, content_type, status, version, tags, description, file_name, file_path, file_size, mime_type, published_at, published_by, archived_at, archived_by, created_by, created_at, updated_at FROM public.core_doc_documents WHERE deleted_at IS NULL AND id = $1"#,
        )
        .bind(document_id)
        .fetch_optional(&mut *scope)
        .await?;
        Ok(row)
    }

    /// 版本列表（A/B 类读路径）：按显式租户/系统通道谓词过滤，不依赖版本表自身 RLS。
    ///
    /// `public.core_doc_document_versions` 没有 `tenant_id` 列、也没有 RLS 策略，
    /// 因此必须 JOIN 文档表做归属校验，否则任何一个租户都能凭 document_id 读到别人的版本。
    pub async fn list_versions(
        &self,
        scope: &TenantScope,
        document_id: Uuid,
    ) -> Result<Vec<DocumentVersion>> {
        let predicate = scope.sql_predicate("d.tenant_id", "$2");
        let sql = format!(
            r#"SELECT v.id, v.document_id, v.version, v.content, v.summary, v.created_by, v.created_at
               FROM public.core_doc_document_versions v
               JOIN public.core_doc_documents d ON d.id = v.document_id
               WHERE v.document_id = $1 AND {predicate}
               ORDER BY v.version DESC"#
        );
        let mut tx = self.scoped_txn(scope).await?;
        let mut query =
            sqlx::query_as::<_, DocumentVersion>(sqlx::AssertSqlSafe(sql)).bind(document_id);
        query = query.bind_tenant_scope(scope);
        let rows = query.fetch_all(&mut *tx).await?;
        tx.commit().await?;
        Ok(rows)
    }

    /// 单版本详情（A/B 类读路径），归属校验同版本列表。
    pub async fn get_version(
        &self,
        scope: &TenantScope,
        document_id: Uuid,
        version: i32,
    ) -> Result<Option<DocumentVersion>> {
        let predicate = scope.sql_predicate("d.tenant_id", "$3");
        let sql = format!(
            r#"SELECT v.id, v.document_id, v.version, v.content, v.summary, v.created_by, v.created_at
               FROM public.core_doc_document_versions v
               JOIN public.core_doc_documents d ON d.id = v.document_id
               WHERE v.document_id = $1 AND v.version = $2 AND {predicate}"#
        );
        let mut tx = self.scoped_txn(scope).await?;
        let mut query = sqlx::query_as::<_, DocumentVersion>(sqlx::AssertSqlSafe(sql))
            .bind(document_id)
            .bind(version);
        query = query.bind_tenant_scope(scope);
        let row = query.fetch_optional(&mut *tx).await?;
        tx.commit().await?;
        Ok(row)
    }

    pub async fn create_document(
        &self,
        tenant_id: Uuid,
        req: CreateDocumentRequest,
        created_by: &str,
    ) -> Result<Document> {
        let id = Uuid::new_v4();
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let doc = sqlx::query_as::<_, Document>(
            r#"
            INSERT INTO public.core_doc_documents (id, tenant_id, title, folder_id, template_id, content, content_type, status, tags, description, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(tenant_id)
        .bind(req.title)
        .bind(req.folder_id)
        .bind(req.template_id)
        .bind(req.content)
        .bind(req.content_type.unwrap_or_else(|| "html".to_string()))
        .bind(req.status.unwrap_or_else(|| "draft".to_string()))
        .bind(req.tags)
        .bind(req.description)
        .bind(Some(created_by.to_string()))
        .fetch_one(&mut *tx)
        .await?;

        // 新建即 v1：版本链从文档诞生的那一刻开始，历史解释无缺口。
        let version = doc.version.unwrap_or(1);
        Self::append_version(
            &mut tx,
            doc.id,
            version,
            doc.content.as_deref().unwrap_or_default(),
            Some("创建文档"),
            created_by,
            None,
        )
        .await?;

        tx.commit().await?;
        Ok(doc)
    }

    /// 保存文档：同一事务内先锁文档行，再写文档与版本，版本号取自 `core_doc_documents.version + 1`。
    ///
    /// 历史数据的起点：版本功能上线前创建的文档没有任何版本行。首次保存时先补一条
    /// 「基线版本」（编号 = 文档当时的 version，时间 = 文档最后一次更新时间），
    /// 再追加本次保存版本，从而保证「上线前的内容」也能在历史里被解释，而不是凭空缺失。
    pub async fn update_document(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        req: UpdateDocumentRequest,
        updated_by: &str,
    ) -> Result<Option<Document>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;

        let snapshot = sqlx::query_as::<_, DocVersionSnapshot>(
            r#"SELECT version, content, created_by, created_at, updated_at
               FROM public.core_doc_documents
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE"#,
        )
        .bind(tenant_id)
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(snapshot) = snapshot else {
            tx.rollback().await?;
            return Ok(None);
        };

        let has_history: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM public.core_doc_document_versions WHERE document_id = $1)",
        )
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;

        if !has_history {
            Self::append_version(
                &mut tx,
                document_id,
                snapshot.version.unwrap_or(1),
                snapshot.content.as_deref().unwrap_or_default(),
                Some(BASELINE_VERSION_SUMMARY),
                snapshot.created_by.as_deref().unwrap_or("system"),
                snapshot.updated_at.or(snapshot.created_at),
            )
            .await?;
        }

        let next_version = snapshot.version.unwrap_or(1) + 1;
        let doc = sqlx::query_as::<_, Document>(
            r#"
            UPDATE public.core_doc_documents
            SET title = COALESCE($1, title), folder_id = COALESCE($2, folder_id),
                content = COALESCE($3, content), tags = COALESCE($4, tags),
                description = COALESCE($5, description), version = $6, updated_at = NOW()
            WHERE tenant_id = $7 AND id = $8
            RETURNING *
            "#,
        )
        .bind(req.title)
        .bind(req.folder_id)
        .bind(req.content)
        .bind(req.tags)
        .bind(req.description)
        .bind(next_version)
        .bind(tenant_id)
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;

        Self::append_version(
            &mut tx,
            document_id,
            next_version,
            doc.content.as_deref().unwrap_or_default(),
            Some("更新文档"),
            updated_by,
            None,
        )
        .await?;

        tx.commit().await?;
        Ok(Some(doc))
    }

    pub async fn delete_document(&self, tenant_id: Uuid, document_id: Uuid) -> Result<bool> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        // 文档与协作者在同一事务、同一时间戳软删。
        //
        // 此前只软删文档：协作者行留在表里，列表查询靠 join `d.deleted_at IS NULL`
        // 过滤所以看不见，但行会一直累积；将来做回收站恢复时，也无法区分
        // 「删除时一起失效的协作者」和「删除后又单独加的」。
        // 用文档的 deleted_at 作为协作者的 deleted_at，恢复时按同一时间戳回滚即可。
        let deleted: Option<(DateTime<Utc>,)> = sqlx::query_as(
            r#"UPDATE public.core_doc_documents
                  SET deleted_at = NOW()
                WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
            RETURNING deleted_at"#,
        )
        .bind(tenant_id)
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((deleted_at,)) = deleted else {
            // 不存在或已删除：不再重复打时间戳（旧实现会覆盖已删记录的 deleted_at）
            tx.commit().await?;
            return Ok(false);
        };
        sqlx::query(
            r#"UPDATE public.core_doc_document_collaborators
                  SET deleted_at = $3
                WHERE document_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#,
        )
        .bind(document_id)
        .bind(tenant_id)
        .bind(deleted_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// 恢复指定版本（C 类写路径：只允许租户内用户，缺失租户在 handler 即 400）。
    ///
    /// 同一事务内完成：锁文档 → 取目标版本内容 → 写回文档并递增 version →
    /// 追加一条「恢复」版本记录 → 写审计。恢复动作本身因此也进入版本历史，
    /// 且审计与恢复同事务提交，不会出现「恢复了但没留痕」。
    pub async fn restore_version(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        version: i32,
        operator_id: Option<&str>,
        operator_name: &str,
    ) -> Result<RestoreVersionResult> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;

        let snapshot = sqlx::query_as::<_, DocVersionSnapshot>(
            r#"SELECT version, content, created_by, created_at, updated_at
               FROM public.core_doc_documents
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE"#,
        )
        .bind(tenant_id)
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(snapshot) = snapshot else {
            tx.rollback().await?;
            return Ok(RestoreVersionResult::DocumentNotFound);
        };

        let content = sqlx::query_scalar::<_, String>(
            "SELECT content FROM public.core_doc_document_versions WHERE document_id = $1 AND version = $2",
        )
        .bind(document_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(content) = content else {
            tx.rollback().await?;
            return Ok(RestoreVersionResult::VersionNotFound);
        };

        let next_version = snapshot.version.unwrap_or(1) + 1;
        let doc = sqlx::query_as::<_, Document>(
            r#"
            UPDATE public.core_doc_documents
            SET content = $1, version = $2, updated_at = NOW()
            WHERE tenant_id = $3 AND id = $4
            RETURNING id, tenant_id, title, folder_id, template_id, content, content_type, status,
                      version, tags, description, file_name, file_path, file_size, mime_type,
                      published_at, published_by, archived_at, archived_by, created_by,
                      created_at, updated_at
            "#,
        )
        .bind(&content)
        .bind(next_version)
        .bind(tenant_id)
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;

        // 恢复动作必须自身留痕：新版本 = 被恢复内容，摘要写明来源版本。
        Self::append_version(
            &mut tx,
            document_id,
            next_version,
            &content,
            Some(&format!("恢复自版本 v{version}")),
            operator_name,
            None,
        )
        .await?;

        let audit_request = CreateAuditLogRequest::new(
            "restore_version".to_string(),
            "doc_document".to_string(),
            "success".to_string(),
        )
        .with_origin(AuditOrigin::Request)
        .with_tenant_id(tenant_id)
        .with_entity_id(document_id)
        .with_user(
            operator_id.unwrap_or_default().to_string(),
            operator_name.to_string(),
        )
        .with_request_details(serde_json::json!({
            "restored_version": version,
            "new_version": next_version,
        }));
        AuditLogService::new(self.pool.clone())
            .create_audit_log_with_txn(&mut tx, &audit_request)
            .await?;

        tx.commit().await?;
        Ok(RestoreVersionResult::Restored(Box::new(doc)))
    }

    /// 追加一条版本记录。`content` 列非空约束：文档 content 为 NULL 时存空串，
    /// 语义等价于「该版本没有正文」，避免版本写入被 NOT NULL 拒绝。
    async fn append_version(
        tx: &mut Transaction<'static, Postgres>,
        document_id: Uuid,
        version: i32,
        content: &str,
        summary: Option<&str>,
        created_by: &str,
        created_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        sqlx::query(
            r#"INSERT INTO public.core_doc_document_versions
               (document_id, version, content, summary, created_by, created_at)
               VALUES ($1, $2, $3, $4, $5, COALESCE($6, NOW()))"#,
        )
        .bind(document_id)
        .bind(version)
        .bind(content)
        .bind(summary)
        .bind(created_by)
        .bind(created_at)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }
}

/// 加锁结果：三种状态在 handler 侧分别映射 200 / 404 / 409。
#[derive(Debug)]
pub enum LockOutcome {
    Granted(serde_json::Value),
    DocumentNotFound,
    LockedBy(String),
}

/// 签出（持久登记）结果：handler 侧分别映射 200 / 404 / 409。
#[derive(Debug)]
pub enum CheckoutOutcome {
    CheckedOut(serde_json::Value),
    DocumentNotFound,
    AlreadyCheckedOut(Option<Uuid>),
    NotCheckedOut,
}

impl DocumentService {
    // ---------------- 协作面（协作者 / 评论 / 分享 / 发布 / 锁 / 对比） ----------------
    //
    // 这一组方法都要求调用方已通过 Claims 拿到租户，内部统一走 `tenant_txn`，
    // 因此 RLS 谓词（app.tenant_id）在每条语句里都生效，跨租户的 document_id 会自然查不到。
    // 返回 `Option` 的设计含义：`None` = 文档（或评论/版本）在该租户下不存在。

    /// 更新（或首次授予）协作者权限。语义上是 upsert：前端 PUT 既可改权限也可直接拉人。
    /// `created_by` 为授权人 username（对齐 shares 家族口径）；仅首次写入落库，
    /// 冲突（重复添加 / 改权限）不覆盖首次授权人。
    pub async fn upsert_collaborator(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        user_id: Uuid,
        user_name: Option<String>,
        role: &str,
        created_by: Option<&str>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let row: Option<(Uuid, Uuid, Uuid, Option<String>, String, Option<String>, DateTime<Utc>, DateTime<Utc>)> =
        sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_document_collaborators
                (id, tenant_id, document_id, user_id, user_name, role, created_by)
            SELECT $1, $2, d.id, $4, $5, $6, $7
              FROM public.core_doc_documents d
             WHERE d.id = $3 AND d.deleted_at IS NULL
            ON CONFLICT (document_id, user_id) DO UPDATE
                SET role = EXCLUDED.role,
                    user_name = COALESCE(EXCLUDED.user_name, public.core_doc_document_collaborators.user_name),
                    updated_at = NOW(),
                    deleted_at = NULL
            RETURNING id, document_id, user_id, user_name, role, created_by, created_at, updated_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(document_id)
        .bind(user_id)
        .bind(user_name)
        .bind(role)
        .bind(created_by)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(
            |(id, doc, uid, name, role, created_by, created_at, updated_at)| {
                serde_json::json!({
                    "id": id,
                    "document_id": doc,
                    "user_id": uid,
                    "user_name": name,
                    "role": role,
                    "permission": role,
                    // 前端 Collaborator 契约用 permission（view/comment/edit），
                    // 表列叫 role。同一值双写，避免前端读 undefined。
                    "created_by": created_by,
                    "created_at": created_at,
                    "updated_at": updated_at,
                })
            },
        ))
    }

    /// 协作者列表。
    ///
    /// 此前这个位置是 stub，永远返回空数组 —— 而同一张表的
    /// `upsert_collaborator`（PUT）是真写。于是「加进去的协作者读不出来」，
    /// 写和读对不上，前端只能看到空列表。
    pub async fn list_collaborators(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let rows: Vec<(
            Uuid,
            Uuid,
            Uuid,
            Option<String>,
            String,
            Option<String>,
            DateTime<Utc>,
            DateTime<Utc>,
        )> = sqlx::query_as(
            r#"
                SELECT c.id, c.document_id, c.user_id, c.user_name, c.role,
                       c.created_by, c.created_at, c.updated_at
                  FROM public.core_doc_document_collaborators c
                  JOIN public.core_doc_documents d
                    ON d.id = c.document_id AND d.deleted_at IS NULL
                 WHERE c.document_id = $1
                   AND c.deleted_at IS NULL
                 ORDER BY c.created_at ASC
                "#,
        )
        .bind(document_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, doc, uid, name, role, created_by, created_at, updated_at)| {
                    serde_json::json!({
                        "id": id,
                        "document_id": doc,
                        "user_id": uid,
                        "user_name": name,
                        "role": role,
                        "permission": role,
                        "created_by": created_by,
                        "created_at": created_at,
                        "updated_at": updated_at,
                    })
                },
            )
            .collect())
    }

    /// 新增评论（支持一层回复：parent_id 指向同文档的另一条评论）。
    pub async fn create_comment(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        author_id: Option<Uuid>,
        author_name: &str,
        parent_id: Option<Uuid>,
        content: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        if let Some(parent) = parent_id {
            let exists: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM public.core_doc_document_comments \
             WHERE id = $1 AND document_id = $2 AND deleted_at IS NULL",
            )
            .bind(parent)
            .bind(document_id)
            .fetch_optional(&mut *tx)
            .await?;
            if exists.is_none() {
                tx.commit().await?;
                return Ok(None);
            }
        }
        let row: Option<(
            Uuid,
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
            Option<String>,
            String,
            bool,
            DateTime<Utc>,
        )> = sqlx::query_as(
            r#"
        INSERT INTO public.core_doc_document_comments
            (id, tenant_id, document_id, parent_id, author_id, author_name, content)
        SELECT $1, $2, d.id, $4, $5, $6, $7
          FROM public.core_doc_documents d
         WHERE d.id = $3 AND d.deleted_at IS NULL
        RETURNING id, document_id, parent_id, author_id, author_name, content, resolved, created_at
        "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(document_id)
        .bind(parent_id)
        .bind(author_id)
        .bind(author_name)
        .bind(content)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(
            |(id, doc, parent, author, name, content, resolved, created_at)| {
                serde_json::json!({
                    "id": id,
                    "document_id": doc,
                    "parent_id": parent,
                    "author_id": author,
                    "author_name": name,
                    "content": content,
                    "resolved": resolved,
                    "created_at": created_at,
                })
            },
        ))
    }

    /// 更新评论：只允许改正文与已解决标记，两者都可缺省。
    pub async fn update_comment(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        comment_id: Uuid,
        content: Option<String>,
        resolved: Option<bool>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let row: Option<(Uuid, String, bool, DateTime<Utc>)> = sqlx::query_as(
            r#"
        UPDATE public.core_doc_document_comments
           SET content = COALESCE($3, content),
               resolved = COALESCE($4, resolved),
               updated_at = NOW()
         WHERE id = $1 AND document_id = $2 AND deleted_at IS NULL
        RETURNING id, content, resolved, updated_at
        "#,
        )
        .bind(comment_id)
        .bind(document_id)
        .bind(content)
        .bind(resolved)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(|(id, content, resolved, updated_at)| {
            serde_json::json!({
                "id": id,
                "document_id": document_id,
                "content": content,
                "resolved": resolved,
                "updated_at": updated_at,
            })
        }))
    }

    /// 创建分享链接：token 由调用方传入（UUID 去横线），落库唯一。
    pub async fn create_share(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        created_by: &str,
        share_type: &str,
        permission: &str,
        target_id: Option<String>,
        token: &str,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let row: Option<(Uuid, Uuid, String, Option<String>, String, String, Option<DateTime<Utc>>, Option<String>, DateTime<Utc>)> =
        sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_document_shares
                (id, tenant_id, document_id, share_type, target_id, permission, token, expires_at, created_by)
            SELECT $1, $2, d.id, $4, $5, $6, $7, $8, $9
              FROM public.core_doc_documents d
             WHERE d.id = $3 AND d.deleted_at IS NULL
            RETURNING id, document_id, share_type, target_id, permission, token, expires_at, created_by, created_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(document_id)
        .bind(share_type)
        .bind(target_id)
        .bind(permission)
        .bind(token)
        .bind(expires_at)
        .bind(created_by)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(
            |(
                id,
                doc,
                share_type,
                target_id,
                permission,
                token,
                expires_at,
                created_by,
                created_at,
            )| {
                serde_json::json!({
                    "id": id,
                    "document_id": doc,
                    "share_type": share_type,
                    "target_id": target_id,
                    "permission": permission,
                    "token": token,
                    "url": format!("/share/doc/{token}"),
                    "expires_at": expires_at,
                    "created_by": created_by,
                    "created_at": created_at,
                })
            },
        ))
    }

    /// 发布指定版本：同时把文档的 published_at/published_by 指向这次发布。
    pub async fn publish_version(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        version: i32,
        username: &str,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let owned: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_documents WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned.is_none() {
            tx.commit().await?;
            return Ok(None);
        }
        let row: Option<(i32, DateTime<Utc>, Option<String>)> = sqlx::query_as(
            r#"
        UPDATE public.core_doc_document_versions
           SET published_at = NOW(), published_by = $3
         WHERE document_id = $1 AND version = $2 AND deleted_at IS NULL
        RETURNING version, published_at, published_by
        "#,
        )
        .bind(document_id)
        .bind(version)
        .bind(username)
        .fetch_optional(&mut *tx)
        .await?;
        if row.is_some() {
            sqlx::query(
            "UPDATE public.core_doc_documents SET published_at = NOW(), published_by = $2, updated_at = NOW() WHERE id = $1",
        )
        .bind(document_id)
        .bind(username)
        .execute(&mut *tx)
        .await?;
        }
        tx.commit().await?;
        Ok(row.map(|(version, published_at, published_by)| {
            serde_json::json!({
                "document_id": document_id,
                "version": version,
                "published": true,
                "published_at": published_at,
                "published_by": published_by,
            })
        }))
    }

    /// 取消发布指定版本。
    pub async fn unpublish_version(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        version: i32,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let row: Option<i32> = sqlx::query_scalar(
            r#"
        UPDATE public.core_doc_document_versions
           SET published_at = NULL, published_by = NULL
         WHERE document_id = $1 AND version = $2 AND deleted_at IS NULL
        RETURNING version
        "#,
        )
        .bind(document_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        if row.is_some() {
            sqlx::query(
            "UPDATE public.core_doc_documents SET published_at = NULL, published_by = NULL, updated_at = NOW() WHERE id = $1",
        )
        .bind(document_id)
        .execute(&mut *tx)
        .await?;
        }
        tx.commit().await?;
        Ok(row.map(|version| {
            serde_json::json!({
                "document_id": document_id,
                "version": version,
                "published": false,
            })
        }))
    }

    /// 两版本正文的行级差异。
    ///
    /// 口径说明：这里给的是「行多重集差异」——按行统计只出现在 A 侧 / B 侧的行及行号，
    /// 不做最小编辑脚本（LCS）。对合同、制度类文档的审阅需求足够，且不会因大文档爆内存。
    pub async fn diff_versions(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        version_a: i32,
        version_b: i32,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let owned: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_doc_documents WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned.is_none() {
            tx.commit().await?;
            return Ok(None);
        }
        let rows: Vec<(i32, String)> = sqlx::query_as(
            "SELECT version, COALESCE(content, '') FROM public.core_doc_document_versions \
         WHERE document_id = $1 AND version = ANY($2) AND deleted_at IS NULL",
        )
        .bind(document_id)
        .bind(vec![version_a, version_b])
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let content_a = rows
            .iter()
            .find(|(v, _)| *v == version_a)
            .map(|(_, c)| c.clone());
        let content_b = rows
            .iter()
            .find(|(v, _)| *v == version_b)
            .map(|(_, c)| c.clone());
        let (Some(a), Some(b)) = (content_a, content_b) else {
            return Ok(None);
        };

        let (added, removed) = line_delta(&a, &b);
        let a_line_count = a.lines().count();

        Ok(Some(serde_json::json!({
            "document_id": document_id,
            "version_a": version_a,
            "version_b": version_b,
            "added_count": added.len(),
            "removed_count": removed.len(),
            "unchanged_count": a_line_count.saturating_sub(removed.len()),
            "added": added,
            "removed": removed,
            "diff_type": "line-multiset",
        })))
    }

    /// 获取（或抢占）文档编辑锁。
    ///
    /// - 无人持锁 / 锁已过期 / 持锁人是自己 → 授予，有效期 `ttl_minutes`；
    /// - 他人持锁且未过期 → 返回 `Err` 的 `AlreadyLocked`，由 handler 映射成 409 文案。
    pub async fn acquire_lock(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        username: &str,
        ttl_minutes: i64,
    ) -> Result<LockOutcome> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let ttl = ttl_minutes.clamp(1, 24 * 60);
        let row: Option<(Option<String>, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> =
            sqlx::query_as(
                r#"
        UPDATE public.core_doc_documents
           SET locked_by = $2,
               locked_at = NOW(),
               lock_expires_at = NOW() + ($3 * INTERVAL '1 minute'),
               updated_at = NOW()
         WHERE id = $1
           AND deleted_at IS NULL
           AND (lock_expires_at IS NULL OR lock_expires_at < NOW() OR locked_by = $2)
        RETURNING locked_by, locked_at, lock_expires_at
        "#,
            )
            .bind(document_id)
            .bind(username)
            .bind(ttl)
            .fetch_optional(&mut *tx)
            .await?;

        if row.is_none() {
            let holder: Option<Option<String>> = sqlx::query_scalar(
            "SELECT locked_by FROM public.core_doc_documents WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
            tx.commit().await?;
            return Ok(match holder {
                None => LockOutcome::DocumentNotFound,
                Some(current) => {
                    LockOutcome::LockedBy(current.unwrap_or_else(|| "其他用户".to_string()))
                }
            });
        }

        tx.commit().await?;
        let Some((locked_by, locked_at, lock_expires_at)) = row else {
            return Ok(LockOutcome::DocumentNotFound);
        };
        Ok(LockOutcome::Granted(serde_json::json!({
            "document_id": document_id,
            "locked": true,
            "locked_by": locked_by,
            "locked_at": locked_at,
            "lock_expires_at": lock_expires_at,
        })))
    }

    /// 登记文档签出（持久登记表，区别于主表短时编辑锁）。
    ///
    /// - 文档不存在 → `DocumentNotFound`；
    /// - 已有未释放签出 → `AlreadyCheckedOut`（部分唯一索引兜底，应用层先查给出可读 409）；
    /// - 成功 → `CheckedOut`。
    pub async fn checkout_document(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
        checked_out_by: Uuid,
        note: Option<String>,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<CheckoutOutcome> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;

        let doc_exists: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM public.core_doc_documents WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        if doc_exists.is_none() {
            tx.commit().await?;
            return Ok(CheckoutOutcome::DocumentNotFound);
        }

        let active: Option<Uuid> = sqlx::query_scalar(
            r#"SELECT checked_out_by
                 FROM public.core_doc_document_checkouts
                WHERE document_id = $1
                  AND released_at IS NULL AND deleted_at IS NULL"#,
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(holder) = active {
            tx.commit().await?;
            return Ok(CheckoutOutcome::AlreadyCheckedOut(Some(holder)));
        }

        let row: Option<(
            Uuid,
            Uuid,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            INSERT INTO public.core_doc_document_checkouts
                (id, tenant_id, document_id, checked_out_by, expires_at, note)
            SELECT $1, $2, d.id, $4, $5, $6
              FROM public.core_doc_documents d
             WHERE d.id = $3 AND d.deleted_at IS NULL
            RETURNING id, document_id, checked_out_at, expires_at, note
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(document_id)
        .bind(checked_out_by)
        .bind(expires_at)
        .bind(note)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(match row {
            Some((id, doc, at, exp, note)) => CheckoutOutcome::CheckedOut(serde_json::json!({
                "checkout_id": id,
                "document_id": doc,
                "checked_out_by": checked_out_by,
                "checked_out_at": at,
                "expires_at": exp,
                "note": note,
                "released_at": serde_json::Value::Null,
            })),
            None => CheckoutOutcome::DocumentNotFound,
        })
    }

    /// 释放（归还）文档签出。无有效签出 → `NotCheckedOut`。
    pub async fn release_checkout(
        &self,
        tenant_id: Uuid,
        document_id: Uuid,
    ) -> Result<CheckoutOutcome> {
        let mut tx = self.tenant_txn(Some(tenant_id)).await?;
        let row: Option<(Uuid, Uuid)> = sqlx::query_as(
            r#"
            UPDATE public.core_doc_document_checkouts
               SET released_at = NOW(), updated_at = NOW()
             WHERE document_id = $1
               AND released_at IS NULL AND deleted_at IS NULL
            RETURNING id, document_id
            "#,
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(match row {
            Some((id, doc)) => CheckoutOutcome::CheckedOut(serde_json::json!({
                "checkout_id": id,
                "document_id": doc,
                "released_at": serde_json::json!(chrono::Utc::now()),
            })),
            None => CheckoutOutcome::NotCheckedOut,
        })
    }
}

/// 行级多重集差异：逐行配对，返回 (added, removed) 两个明细数组。
///
/// 只做「同文行一一抵消」，不做最小编辑脚本；行号分别对应 B 侧与 A 侧。
pub fn line_delta(a: &str, b: &str) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let a_lines: Vec<&str> = a.lines().collect();
    let b_lines: Vec<&str> = b.lines().collect();
    let mut removed: Vec<serde_json::Value> = Vec::new();
    let mut added: Vec<serde_json::Value> = Vec::new();
    let mut used = vec![false; b_lines.len()];
    for (i, line) in a_lines.iter().enumerate() {
        let hit = b_lines
            .iter()
            .enumerate()
            .find(|(j, cand)| !used.get(*j).copied().unwrap_or(false) && *cand == line)
            .map(|(j, _)| j);
        match hit {
            Some(j) => {
                if let Some(flag) = used.get_mut(j) {
                    *flag = true;
                }
            }
            None => removed.push(serde_json::json!({ "line": i + 1, "content": line })),
        }
    }
    for (j, line) in b_lines.iter().enumerate() {
        if !used.get(j).copied().unwrap_or(true) {
            added.push(serde_json::json!({ "line": j + 1, "content": line }));
        }
    }
    (added, removed)
}
