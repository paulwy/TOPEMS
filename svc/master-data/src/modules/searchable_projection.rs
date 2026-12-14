//! MDM → search 供应商实体投影事件发布辅助
//!
//! 背景：供应商权威源已切到 `master_data.mdm_suppliers`（供应商管理页读 `/api/master-data/suppliers`）。
//! 全局搜索的供应商结果必须来自同一权威源，否则会出现「页面上 292 家供应商、搜索里搜不到」。
//!
//! 与 erp 侧 `searchable_projection` 同构：写路径 commit 后读已提交快照 → 发布
//! `SearchableEntityChanged`（entity_type = `supplier`）→ search 订阅维护投影。
//! 幂等键 = (tenant_id, entity_type, entity_id)，重复/乱序收敛由投影 UPSERT 处理。
//!
//! 供应商专属字段映射（投影列是通用列，按需复用，口径写在这里避免后来人猜）：
//! - `remark`        ← supplier_no（编码，与 erp 供应商一致）
//! - `contact_phone` ← phone
//! - `category`      ← category（分类名称，缺省回落 category_code）
//! - `credit_rating` ← credit_rating（AAA/AA/A/BBB/BB）
//!
//! 另提供 `GET /api/master-data/internal/searchable-snapshot`：把 MDM 全量供应商
//! 以 upsert 快照返回，供 search 启动时回填（停消费/历史未发事件补齐）。

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use std::sync::Arc;
use topems_shared_event::event::commit_retry;
use topems_shared_event::event::{EventPublisher, EventType, SearchableEntityChangedPayload};
use uuid::Uuid;

const SERVICE_NAME: &str = "master-data";
const ENTITY_TYPE: &str = "supplier";

/// 供应商可搜索快照（只保留投影所需列）
struct SupplierSnapshot {
    tenant_id: Option<Uuid>,
    name: Option<String>,
    supplier_no: Option<String>,
    category: Option<String>,
    credit_rating: Option<String>,
    contact_person: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    status: Option<String>,
    updated_at: Option<DateTime<Utc>>,
}

impl SupplierSnapshot {
    fn into_payload(self, entity_id: Uuid) -> SearchableEntityChangedPayload {
        SearchableEntityChangedPayload {
            entity_type: ENTITY_TYPE.to_string(),
            entity_id,
            tenant_id: self.tenant_id,
            company_id: None,
            op: "upsert".to_string(),
            name: self.name,
            contact_person: self.contact_person,
            contact_phone: self.phone,
            email: self.email,
            address: self.address,
            status: self.status,
            remark: self.supplier_no,
            category: self.category,
            credit_rating: self.credit_rating,
            source_updated_at: self.updated_at,
        }
    }
}

/// 单条供应商快照（软删/不存在 → None）。走显式系统只读通道，不裸借连接。
async fn fetch_supplier(db: &PgPool, entity_id: Uuid) -> Option<SupplierSnapshot> {
    // scope-exempt: no-request-txn
    let scoped_db = topems_shared_db::scope::Db::new(db.clone(), "master_data, public, shared");
    let mut scope = scoped_db.scope_read_system().await.ok()?;
    let row = match sqlx::query(
        r#"SELECT s.id, s.tenant_id, s.supplier_no, s.name,
                  COALESCE(d.name_zh, s.category, s.category_code, '未分类') AS category,
                  s.category_code, s.credit_rating,
                  s.contact_person, s.phone, s.email, s.address, s.status, s.updated_at
           FROM master_data.mdm_suppliers s
           LEFT JOIN master_data.mdm_supplier_categories d
                  ON d.code = COALESCE(s.category_code, s.category)
                 AND d.tenant_id = s.tenant_id
                 AND d.deleted_at IS NULL
           WHERE s.id = $1 AND s.deleted_at IS NULL"#,
    )
    .bind(entity_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v?,
        Err(e) => {
            tracing::warn!(error = %e, %entity_id, "读取供应商快照失败，跳过本次投影");
            return None;
        }
    };

    Some(SupplierSnapshot {
        tenant_id: row.try_get::<Option<Uuid>, _>("tenant_id").ok().flatten(),
        name: row.try_get::<Option<String>, _>("name").ok().flatten(),
        supplier_no: row
            .try_get::<Option<String>, _>("supplier_no")
            .ok()
            .flatten(),
        category: row.try_get::<Option<String>, _>("category").ok().flatten(),
        credit_rating: row
            .try_get::<Option<String>, _>("credit_rating")
            .ok()
            .flatten(),
        contact_person: row
            .try_get::<Option<String>, _>("contact_person")
            .ok()
            .flatten(),
        phone: row.try_get::<Option<String>, _>("phone").ok().flatten(),
        email: row.try_get::<Option<String>, _>("email").ok().flatten(),
        address: row.try_get::<Option<String>, _>("address").ok().flatten(),
        status: row.try_get::<Option<String>, _>("status").ok().flatten(),
        updated_at: row
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
    })
}

async fn build_payload(db: &PgPool, entity_id: Uuid) -> Option<SearchableEntityChangedPayload> {
    match fetch_supplier(db, entity_id).await {
        Some(s) => Some(s.into_payload(entity_id)),
        // 软删/物理删：发 delete，让投影行随之消失（否则「删了还能搜到」）。
        None => Some(SearchableEntityChangedPayload {
            entity_type: ENTITY_TYPE.to_string(),
            entity_id,
            tenant_id: None,
            company_id: None,
            op: "delete".to_string(),
            name: None,
            contact_person: None,
            contact_phone: None,
            email: None,
            address: None,
            status: None,
            remark: None,
            category: None,
            credit_rating: None,
            source_updated_at: None,
        }),
    }
}

/// 写事务成功之后调用：读已提交快照 → 发布；失败入 ZSET 重试。永不 panic、不阻断业务写。
pub async fn emit_after_commit(
    db: &PgPool,
    publisher: &Option<Arc<EventPublisher>>,
    entity_id: Uuid,
) {
    let Some(publisher) = publisher else { return };
    let Some(payload) = build_payload(db, entity_id).await else {
        tracing::warn!(
            "[master-data] emit 跳过：快照通道不可用 supplier id={}",
            entity_id
        );
        return;
    };
    if let Err(e) = publisher
        .publish_event(EventType::SearchableEntityChanged, &payload)
        .await
    {
        tracing::warn!(
            "[master-data] commit 后发布 SearchableEntityChanged 失败 supplier id={}: {}，入重试队列",
            entity_id,
            e
        );
        commit_retry::push_retry_searchable(SERVICE_NAME, ENTITY_TYPE, entity_id, 0).await;
    }
}

/// 后台重试中继：周期扫描 ZSET 到期项重发（rebuild 回调为 MDM 供应商快照重建）。
pub async fn retry_due_events(db: &PgPool, publisher: &Option<Arc<EventPublisher>>) {
    let Some(publisher) = publisher else { return };
    let db = db.clone();
    commit_retry::run_relay(SERVICE_NAME, publisher, move |et: &str, eid| {
        let db = db.clone();
        let et = et.to_string();
        async move {
            if et != ENTITY_TYPE {
                return None;
            }
            build_payload(&db, eid)
                .await
                .and_then(|p| serde_json::to_value(p).ok())
        }
    })
    .await;
}

/// GET /api/master-data/internal/searchable-snapshot —— 全量供应商快照（upsert）。
/// 搜索快照读取的 schema 搜索路径（与 Db::new 的 schema 列表口径一致）
const SNAPSHOT_SCHEMAS: &str = "master_data, public, shared";

/// 供 search 启动回填；返回扁平列表，每项即一条 `SearchableEntityChangedPayload`。
pub async fn searchable_snapshot(
    state: axum::extract::State<crate::shared::AppState>,
) -> topems_shared_core::response::ApiResponse<Vec<SearchableEntityChangedPayload>> {
    use topems_shared_core::response::ApiResponse;
    use topems_shared_db::scope::Db;

    // scope-exempt: no-request-txn
    let scoped_db = Db::new(state.system_pool.clone(), SNAPSHOT_SCHEMAS);
    let mut scope = match scoped_db.scope_read_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[master-data] 打开搜索快照只读作用域失败: {}", e);
            return ApiResponse::server_error("搜索快照读取失败");
        }
    };

    let rows = match sqlx::query(
        r#"SELECT s.id, s.tenant_id, s.supplier_no, s.name,
                  COALESCE(d.name_zh, s.category, s.category_code, '未分类') AS category,
                  s.category_code, s.credit_rating,
                  s.contact_person, s.phone, s.email, s.address, s.status, s.updated_at
           FROM master_data.mdm_suppliers s
           LEFT JOIN master_data.mdm_supplier_categories d
                  ON d.code = COALESCE(s.category_code, s.category)
                 AND d.tenant_id = s.tenant_id
                 AND d.deleted_at IS NULL
           WHERE s.deleted_at IS NULL"#,
    )
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[master-data] 搜索快照读取供应商失败: {}", e);
            return ApiResponse::server_error("搜索快照读取失败");
        }
    };

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let entity_id = row.try_get::<Uuid, _>("id").unwrap_or_default();
        let snap = SupplierSnapshot {
            tenant_id: row.try_get::<Option<Uuid>, _>("tenant_id").ok().flatten(),
            name: row.try_get::<Option<String>, _>("name").ok().flatten(),
            supplier_no: row
                .try_get::<Option<String>, _>("supplier_no")
                .ok()
                .flatten(),
            category: row.try_get::<Option<String>, _>("category").ok().flatten(),
            credit_rating: row
                .try_get::<Option<String>, _>("credit_rating")
                .ok()
                .flatten(),
            contact_person: row
                .try_get::<Option<String>, _>("contact_person")
                .ok()
                .flatten(),
            phone: row.try_get::<Option<String>, _>("phone").ok().flatten(),
            email: row.try_get::<Option<String>, _>("email").ok().flatten(),
            address: row.try_get::<Option<String>, _>("address").ok().flatten(),
            status: row.try_get::<Option<String>, _>("status").ok().flatten(),
            updated_at: row
                .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                .ok()
                .flatten(),
        };
        out.push(snap.into_payload(entity_id));
    }
    ApiResponse::success(out, "快照")
}
