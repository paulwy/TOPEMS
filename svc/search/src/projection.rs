//! B1/F-37：search 实体投影（CQRS 本地读模型）
//!
//! 终态（一步到位、性能最优）：erp 发布 SearchableEntityChanged 事件 → 本服务订阅，
//! 把 customers / sales_orders / purchase_orders 的可搜索快照 UPSERT 到本地投影表
//! `public.search_entity_projections`。聚合检索查询只读本地投影，不再 query-time 跨服务
//! fan-out（erp HTTP），也不直读 erp schema。
//!
//! 幂等键 = (tenant_id, entity_type, entity_id)：UPSERT 天然幂等，重复投递/乱序收敛；
//! op=delete 时删除投影行。handler 返回 Err 直传 Stream 层走重试/DLQ（对齐 R-6/R-7b）。
//!
//! 投影表 DDL 已版本化：`database/migrations/20261015000071_k1_b1_search_projection_table.sql`
//! （建表 + 检索索引 + GRANT topems_app）。运行时不再自举建表/索引——自举曾导致
//! owner 随连接角色漂移：topems_app 非 owner 时订阅写投影 permission denied（事件
//! 重试 3 次进 DLQ）、CREATE INDEX 报 must be owner。现仅探测表存在性：缺失即告警
//! （migration 未应用），不阻塞订阅（待事件追平或 backfill 时由 migration 补齐后恢复）。

use std::collections::{HashMap, HashSet};
use std::time::Duration;
use topems_shared_core::error::TopemsError;
use topems_shared_db::scope::Db;
use topems_shared_event::event::{EventSubscriber, EventType, SearchableEntityChangedPayload};
use uuid::Uuid;

/// 零租户占位 UUID（erp 未设置 app.tenant_id 时投影行归属）
const ZERO_TENANT: &str = "00000000-0000-0000-0000-000000000000";

/// v2 双写最大重试次数（超出后放弃，交由回填/对账脚本补偿）。
const V2_MAX_ATTEMPTS: u32 = 5;
/// v2 重试退避基数：第 n 次重试等待 n * 5s（5/10/15/20s）。
const V2_RETRY_BACKOFF_SECS: u64 = 5;

/// v2 投影写入失败的重试任务（进程内队列；search 无 EventPublisher，不入 ZSET）。
#[derive(Debug, Clone)]
struct V2RetryJob {
    payload: SearchableEntityChangedPayload,
    attempt: u32,
}

/// 进程内 v2 重试队列（进程重启丢失，由回填/对账脚本兜底）。
static V2_RETRY_TX: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<V2RetryJob>> =
    std::sync::OnceLock::new();

/// 启动 v2 重试 worker（幂等：重复调用只生效一次）。
fn init_v2_retry_worker(db: Db) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<V2RetryJob>();
    if V2_RETRY_TX.set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some(job) = rx.recv().await {
            let attempt = job.attempt + 1;
            let db = db.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(
                    V2_RETRY_BACKOFF_SECS * u64::from(attempt),
                ))
                .await;
                match apply_v2(&db, &job.payload).await {
                    Ok(()) => {
                        tracing::info!("[search] v2 投影重试成功 attempt={}", attempt);
                    }
                    Err(e) if attempt >= V2_MAX_ATTEMPTS => {
                        tracing::error!(
                            "[search] v2 投影重试 {} 次仍失败，放弃（待回填/对账补偿）: {}",
                            attempt,
                            e
                        );
                    }
                    Err(e) => {
                        tracing::warn!("[search] v2 投影重试第 {} 次失败: {}", attempt, e);
                        enqueue_v2_retry(job.payload, attempt);
                    }
                }
            });
        }
    });
}

/// 入队 v2 重试；队列未初始化（单测/未启动订阅）时只告警，不阻断主链路。
fn enqueue_v2_retry(payload: SearchableEntityChangedPayload, attempt: u32) {
    match V2_RETRY_TX.get() {
        Some(tx) => {
            if let Err(e) = tx.send(V2RetryJob { payload, attempt }) {
                tracing::warn!("[search] v2 重试入队失败（队列已关闭）: {}", e);
            }
        }
        None => {
            tracing::warn!("[search] v2 投影写失败且重试队列未初始化，跳过重试（由回填/对账补偿）");
        }
    }
}

/// 启动时探测投影表（migration 版本化后不再自举建表）。表缺失返回 Err，由
/// 调用方告警（migration 未应用）；投影未就绪时搜索为空结果，待事件/backfill 追平。
pub async fn init_projection_table(db: &Db) -> Result<(), sqlx::Error> {
    // 启动期无请求上下文：必须走系统读作用域，否则 RLS fail-closed 会误报缺表。
    let mut scope = db.scope_read_system().await?;
    let exists: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.search_entity_projections')::text")
            .fetch_optional(&mut scope)
            .await?;
    match exists {
        Some(_) => {}
        None => {
            return Err(sqlx::Error::Protocol(
                "投影表 public.search_entity_projections 缺失：请确认迁移 \
                 database/migrations/20261015000071_k1_b1_search_projection_table.sql 已应用"
                    .to_string(),
            ))
        }
    }

    // v2 双写目标表：缺失不阻塞启动（v1 仍可用），只告警；事件双写会失败并入重试队列。
    let v2_exists: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.search_entity_projections_v2')::text")
            .fetch_optional(&mut scope)
            .await?;
    if v2_exists.is_none() {
        tracing::warn!(
            "[search] 投影表 public.search_entity_projections_v2 缺失：v2 双写将失败并入重试队列；\
             请确认迁移 database/migrations/20261123142000_search_projection_v2_company_scope.sql 已应用"
        );
    }
    Ok(())
}

/// 把事件快照双写：v1 必须成功（失败走事件重试/DLQ）；v2 失败只告警并入
/// 进程内重试队列，绝不影响 v1 结果或主链路（W13 双写，不切查询/不切流）。
pub async fn apply_event(
    db: &Db,
    payload: SearchableEntityChangedPayload,
) -> Result<(), TopemsError> {
    apply_v1(db, &payload).await?;
    if let Err(e) = apply_v2(db, &payload).await {
        tracing::warn!(
            "[search] v2 投影写入失败（v1 已成功，不影响主链路）{} id={}: {}，入重试队列",
            payload.entity_type,
            payload.entity_id,
            e
        );
        enqueue_v2_retry(payload, 0);
    }
    Ok(())
}

/// v1 投影（`public.search_entity_projections`）UPSERT / DELETE（幂等）。
async fn apply_v1(db: &Db, payload: &SearchableEntityChangedPayload) -> Result<(), TopemsError> {
    let tenant = payload
        .tenant_id
        .unwrap_or_else(|| Uuid::parse_str(ZERO_TENANT).unwrap_or_default());

    // 事件/backfill 没有请求租户上下文；payload 缺 tenant_id 时落到零租户行。
    // scope_for_tenant 会拒绝 nil（fail-closed），这里与 v2 一致走系统写通道：
    // 系统通道写入仍按 SQL 里的 tenant_id 谓词落行，不会跨租户读取。
    let mut scope = db
        .scope_system()
        .await
        .map_err(|e| TopemsError::Internal(format!("search 投影 scope begin 失败: {}", e)))?;

    if payload.op == "delete" {
        // 先落墓碑：同一条实体的事件可能被多个消费者并发处理（生产多副本、开发多实例），
        // 删除与新建之间没有投递顺序保证；墓碑让「先删后到」的新建事件不会把行复活。
        sqlx::query(
            "INSERT INTO public.search_entity_tombstones (tenant_id, entity_type, entity_id, deleted_at)
             VALUES ($1, $2, $3, COALESCE($4::timestamptz, NOW()))
             ON CONFLICT (tenant_id, entity_type, entity_id) DO UPDATE
               SET deleted_at = GREATEST(public.search_entity_tombstones.deleted_at, EXCLUDED.deleted_at)",
        )
        .bind(tenant)
        .bind(&payload.entity_type)
        .bind(payload.entity_id)
        .bind(payload.source_updated_at)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Internal(format!("search 投影 delete 墓碑写入失败: {}", e)))?;

        // 删除事件取自「记录已消失」快照，租户可能已不可知而落到零租户；
        // 此时按 entity_type+entity_id 兜底清理全部租户行，避免脏数据残留可搜。
        // 只删不比删除时间更新的行：迟到的旧删除事件不能抹掉之后的新数据。
        sqlx::query(
            "DELETE FROM public.search_entity_projections
             WHERE entity_type = $2 AND entity_id = $3
               AND (tenant_id = $1 OR $4::boolean)
               AND ($5::timestamptz IS NULL OR source_updated_at IS NULL
                    OR source_updated_at <= $5::timestamptz)",
        )
        .bind(tenant)
        .bind(&payload.entity_type)
        .bind(payload.entity_id)
        .bind(tenant == Uuid::parse_str(ZERO_TENANT).unwrap_or_default())
        .bind(payload.source_updated_at)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Internal(format!("search 投影 delete 失败: {}", e)))?;
        scope
            .commit()
            .await
            .map_err(|e| TopemsError::Internal(format!("search 投影 commit 失败: {}", e)))?;
        return Ok(());
    }

    // upsert（op != delete 一律按 upsert 处理，容忍未知 op）
    // 墓碑更近的删除先到过：这条更旧的事件不能再把实体写回可搜集合。
    // 先用「更新的写入」清墓碑（入参时间缺失时按保守处理，不动墓碑），再判是否仍被墓碑挡住。
    sqlx::query(
        "DELETE FROM public.search_entity_tombstones
         WHERE tenant_id = $1 AND entity_type = $2 AND entity_id = $3
           AND $4::timestamptz IS NOT NULL AND deleted_at < $4::timestamptz",
    )
    .bind(tenant)
    .bind(&payload.entity_type)
    .bind(payload.entity_id)
    .bind(payload.source_updated_at)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::Internal(format!("search 投影墓碑清理失败: {}", e)))?;

    let blocked_by_tombstone = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM public.search_entity_tombstones
         WHERE tenant_id = $1 AND entity_type = $2 AND entity_id = $3)",
    )
    .bind(tenant)
    .bind(&payload.entity_type)
    .bind(payload.entity_id)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::Internal(format!("search 投影墓碑查询失败: {}", e)))?;

    if blocked_by_tombstone {
        scope
            .commit()
            .await
            .map_err(|e| TopemsError::Internal(format!("search 投影 commit 失败: {}", e)))?;
        return Ok(());
    }

    sqlx::query(
        r#"
        INSERT INTO public.search_entity_projections
            (tenant_id, entity_type, entity_id, name, contact_person, contact_phone,
             email, address, status, remark, category, credit_rating,
             source_updated_at, projected_at)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,NOW())
        ON CONFLICT (tenant_id, entity_type, entity_id) DO UPDATE SET
            name = EXCLUDED.name,
            contact_person = EXCLUDED.contact_person,
            contact_phone = EXCLUDED.contact_phone,
            email = EXCLUDED.email,
            address = EXCLUDED.address,
            status = EXCLUDED.status,
            remark = EXCLUDED.remark,
            category = EXCLUDED.category,
            credit_rating = EXCLUDED.credit_rating,
            source_updated_at = EXCLUDED.source_updated_at,
            projected_at = NOW()
        WHERE public.search_entity_projections.source_updated_at IS NULL
           OR EXCLUDED.source_updated_at IS NULL
           OR EXCLUDED.source_updated_at >= public.search_entity_projections.source_updated_at
        "#,
    )
    .bind(tenant)
    .bind(&payload.entity_type)
    .bind(payload.entity_id)
    .bind(&payload.name)
    .bind(&payload.contact_person)
    .bind(&payload.contact_phone)
    .bind(&payload.email)
    .bind(&payload.address)
    .bind(&payload.status)
    .bind(&payload.remark)
    .bind(&payload.category)
    .bind(&payload.credit_rating)
    .bind(payload.source_updated_at)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::Internal(format!("search 投影 upsert 失败: {}", e)))?;

    scope
        .commit()
        .await
        .map_err(|e| TopemsError::Internal(format!("search 投影 commit 失败: {}", e)))?;
    Ok(())
}

/// v2 投影（`public.search_entity_projections_v2`，含 company_id）。
///
/// 事件消费无请求公司上下文，且 company_read 策略对公司行 fail-closed，
/// 因此走系统写通道（`app.rls_system='on'`）写入任意公司行。
async fn apply_v2(db: &Db, payload: &SearchableEntityChangedPayload) -> Result<(), TopemsError> {
    let tenant = payload
        .tenant_id
        .unwrap_or_else(|| Uuid::parse_str(ZERO_TENANT).unwrap_or_default());

    let mut scope = db
        .scope_system()
        .await
        .map_err(|e| TopemsError::Internal(format!("search v2 投影 scope begin 失败: {}", e)))?;

    if payload.op == "delete" {
        // 同 v1：租户不可知（零租户占位）时按 entity id 兜底清理，避免删除后仍可搜到。
        sqlx::query(
            "DELETE FROM public.search_entity_projections_v2
             WHERE entity_type = $2 AND entity_id = $3
               AND (tenant_id = $1 OR $4::boolean)",
        )
        .bind(tenant)
        .bind(&payload.entity_type)
        .bind(payload.entity_id)
        .bind(tenant == Uuid::parse_str(ZERO_TENANT).unwrap_or_default())
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Internal(format!("search v2 投影 delete 失败: {}", e)))?;
        scope
            .commit()
            .await
            .map_err(|e| TopemsError::Internal(format!("search v2 投影 commit 失败: {}", e)))?;
        return Ok(());
    }

    sqlx::query(
        r#"
        INSERT INTO public.search_entity_projections_v2
            (tenant_id, company_id, entity_type, entity_id, name, contact_person, contact_phone,
             email, address, status, remark, source_updated_at, projected_at)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,NOW())
        ON CONFLICT (tenant_id, entity_type, entity_id) DO UPDATE SET
            company_id = EXCLUDED.company_id,
            name = EXCLUDED.name,
            contact_person = EXCLUDED.contact_person,
            contact_phone = EXCLUDED.contact_phone,
            email = EXCLUDED.email,
            address = EXCLUDED.address,
            status = EXCLUDED.status,
            remark = EXCLUDED.remark,
            source_updated_at = EXCLUDED.source_updated_at,
            projected_at = NOW()
        "#,
    )
    .bind(tenant)
    .bind(payload.company_id)
    .bind(&payload.entity_type)
    .bind(payload.entity_id)
    .bind(&payload.name)
    .bind(&payload.contact_person)
    .bind(&payload.contact_phone)
    .bind(&payload.email)
    .bind(&payload.address)
    .bind(&payload.status)
    .bind(&payload.remark)
    .bind(payload.source_updated_at)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::Internal(format!("search v2 投影 upsert 失败: {}", e)))?;

    scope
        .commit()
        .await
        .map_err(|e| TopemsError::Internal(format!("search v2 投影 commit 失败: {}", e)))?;
    Ok(())
}

/// 启动实体事件订阅者（失败不阻塞 search 启动；对齐 erp start_event_subscribers）。
pub async fn start_projection_subscriber(db: Db) -> Result<(), TopemsError> {
    // v2 双写失败重试 worker（幂等；未初始化时 apply_event 仅告警跳过）。
    init_v2_retry_worker(db.clone());

    // 订阅者按需在重建循环内创建（见下方 spawn），此处仅做一次环境自检。
    EventSubscriber::new("search").map_err(|e| TopemsError::internal("构建事件订阅者失败", e))?;

    tokio::spawn(async move {
        // 订阅者长驻：`start_listening` 在首连失败时直接返回错误（本地实测启动瞬间
        // Redis 连接 "timed out" 后订阅者永久退出，投影从此只能靠 backfill 追平）。
        // 这里做带指数退避的重建循环，保证事件增量最终仍能进入投影。
        let mut backoff_secs: u64 = 5;
        loop {
            let handler_db = db.clone();
            let subscriber = match EventSubscriber::new("search") {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(
                        "[search] 重建事件订阅者失败: {}，{}s 后重试",
                        e,
                        backoff_secs
                    );
                    tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                    backoff_secs = (backoff_secs * 2).min(60);
                    continue;
                }
            };

            let sub = subscriber.subscribe_handler(
                vec![EventType::SearchableEntityChanged],
                move |event| {
                    let db = handler_db.clone();
                    Box::pin(async move {
                        match event.parse_payload::<SearchableEntityChangedPayload>() {
                            Ok(payload) => apply_event(&db, payload).await,
                            Err(e) => {
                                tracing::error!(
                                    "[search] 解析 SearchableEntityChanged 失败: {}",
                                    e
                                );
                                // 载荷不可恢复错误不应无限重试进 DLQ 风暴；返回 Ok 让其 ACK。
                                Ok(())
                            }
                        }
                    })
                },
            );

            tracing::info!("[search] 投影事件订阅者（重）start_listening ...");
            if let Err(e) = sub.start_listening().await {
                tracing::error!(
                    "[search] 投影事件订阅者异常退出: {}，{}s 后重建",
                    e,
                    backoff_secs
                );
            } else {
                tracing::warn!(
                    "[search] 投影事件订阅者正常返回（不应发生），{}s 后重建",
                    backoff_secs
                );
            }
            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(60);
        }
    });

    // 给 Redis/Stream 一点就绪时间（非严格要求，仅避免启动日志噪音）
    tokio::time::sleep(Duration::from_millis(50)).await;
    tracing::info!("[search] 实体投影订阅者已启动（SearchableEntityChanged）");
    Ok(())
}

/// 回填配置：erp 快照端点地址 + 访问令牌。
///
/// 显式传入而不在库内部读取环境变量/写死端口，方便独立进程（读 env）与
/// 模块化单体（同进程回环 + 自签令牌）复用同一实现。
#[derive(Debug, Clone)]
pub struct BackfillEndpoint {
    /// erp 服务基础地址，如 `http://erp:8010` 或单体回环 `http://127.0.0.1:8099`
    pub erp_base: String,
    /// MDM（master-data）基础地址，如 `http://master-data:8090`；空串表示跳过供应商对账
    pub mdm_base: String,
    /// 访问 `/api/erp/internal/searchable-snapshot` 的 JWT（必须含 exp）
    pub token: String,
}

impl BackfillEndpoint {
    /// 独立部署形态：从环境变量读取。缺任一配置时明确报错并返回 None（跳过回填），
    /// 不再回退 `localhost:8010` 造成"请求打到不存在端口、只打 warn"的静默失败。
    pub fn from_env() -> Option<Self> {
        let erp_base = match std::env::var("ERP_URL") {
            Ok(v) if !v.trim().is_empty() => v,
            _ => {
                tracing::error!(
                    "[search] 未配置 ERP_URL：跳过投影回填。历史数据不会被补全，\
                     搜索投影只能依赖后续事件增量。请显式设置 ERP_URL（如 http://erp:8010）"
                );
                return None;
            }
        };
        let token = match std::env::var("BACKFILL_TOKEN") {
            Ok(v) if !v.trim().is_empty() => v,
            _ => {
                tracing::error!(
                    "[search] 未配置 BACKFILL_TOKEN：erp 快照端点受全局认证保护，\
                     跳过投影回填（历史数据不会被补全）。请用与 JWT_SECRET 同签发的远期服务令牌填充"
                );
                return None;
            }
        };
        let mdm_base = std::env::var("MDM_URL").unwrap_or_default();
        if mdm_base.trim().is_empty() {
            tracing::warn!(
                "[search] 未配置 MDM_URL：供应商投影只依赖事件增量，启动对账不会补历史供应商"
            );
        }
        Some(Self {
            erp_base,
            mdm_base,
            token,
        })
    }
}

/// 启动时差距对账（独立部署形态）：从环境读取 `ERP_URL`/`BACKFILL_TOKEN` 后回填。
pub async fn backfill_projections(db: &Db) -> bool {
    match BackfillEndpoint::from_env() {
        Some(ep) => backfill_projections_with(db, &ep.erp_base, &ep.mdm_base, &ep.token).await,
        None => false,
    }
}

/// 投影侧现有供应商行的版本索引：entity_id → 源端 source_updated_at。
///
/// 差异重发的判据就靠它：快照里的 `source_updated_at` 不比库里新，就说明这条源端没动过，
/// 不必重写（省掉每次启动把 N 行全部 UPDATE 一遍，也让日志能说清到底变了几条）。
async fn load_supplier_index(
    db: &Db,
) -> HashMap<Uuid, Option<sqlx::types::chrono::DateTime<sqlx::types::chrono::Utc>>> {
    let mut index = HashMap::new();
    let Ok(mut scope) = db.scope_read_system().await else {
        return index;
    };
    let rows: Vec<(
        Uuid,
        Option<sqlx::types::chrono::DateTime<sqlx::types::chrono::Utc>>,
    )> = sqlx::query_as(
        "SELECT entity_id, source_updated_at FROM public.search_entity_projections
             WHERE entity_type = 'supplier'",
    )
    .fetch_all(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取供应商投影索引失败，按空索引处理（会触发全量重写）");
        Vec::new()
    });
    for (id, ts) in rows {
        index.insert(id, ts);
    }
    index
}

/// 拉取 MDM 供应商快照（权威源）。失败返回 None 且不改动投影——宁可留旧行也不误删。
async fn fetch_mdm_suppliers(
    client: &reqwest::Client,
    mdm_base: &str,
    token: &str,
) -> Option<Vec<SearchableEntityChangedPayload>> {
    let url = format!(
        "{}/api/master-data/internal/searchable-snapshot",
        mdm_base.trim_end_matches('/')
    );
    match client
        .get(&url)
        .bearer_auth(token)
        .header("x-tenant-id", ZERO_TENANT)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<serde_json::Value>().await {
            Ok(b) => {
                let items = b
                    .get("data")
                    .and_then(|d| d.as_array())
                    .cloned()
                    .unwrap_or_default();
                let mut out = Vec::with_capacity(items.len());
                let mut bad = 0usize;
                for item in items {
                    match serde_json::from_value::<SearchableEntityChangedPayload>(item) {
                        Ok(p) => out.push(p),
                        Err(_) => bad += 1,
                    }
                }
                if bad > 0 {
                    tracing::warn!("[search] 供应商快照 {} 条反序列化失败，已跳过", bad);
                }
                Some(out)
            }
            Err(e) => {
                tracing::error!("[search] backfill 解析 MDM 快照响应失败: {}", e);
                None
            }
        },
        Ok(r) => {
            tracing::error!("[search] backfill MDM 快照端点返回 {}", r.status());
            None
        }
        Err(e) => {
            tracing::error!(
                "[search] backfill 拉取 MDM 快照失败（endpoint={}）: {}",
                url,
                e
            );
            None
        }
    }
}

/// 按 `source_updated_at` 做差异重发：只写「投影里没有」和「源端比投影新」的行。
///
/// 返回 (快照条数, 新增, 更新, 未变, 失败)。快照里每条都会记进 `keep`，供后续清理
/// 判断哪些投影行在源端已消失。
async fn apply_supplier_diff(
    db: &Db,
    items: Vec<SearchableEntityChangedPayload>,
    keep: &mut HashSet<(String, Uuid)>,
) -> (usize, usize, usize, usize, usize) {
    let index = load_supplier_index(db).await;
    let total = items.len();
    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;

    for payload in items {
        keep.insert((payload.entity_type.clone(), payload.entity_id));
        let existing = index.get(&payload.entity_id);
        // 源端没比投影新 → 跳过（NULL 一律视为需要重发，宁可多写一次）
        if let Some(Some(prev)) = existing {
            if payload.source_updated_at.is_some_and(|new| new <= *prev) {
                skipped += 1;
                continue;
            }
        }
        let existed = existing.is_some();
        match apply_event(db, payload).await {
            Ok(()) if existed => updated += 1,
            Ok(()) => inserted += 1,
            Err(e) => {
                failed += 1;
                tracing::error!("[search] 供应商投影差异重发失败: {}", e);
            }
        }
    }
    (total, inserted, updated, skipped, failed)
}

/// 启动时差距对账：从 erp 快照端点拉取全量可搜索实体，逐行 UPSERT 进投影。
///
/// 用途：补齐"停消费期间/历史未发事件"造成的投影缺口。读模型重建走 erp HTTP
/// 快照（不直读 erp schema，守住 schema 边界）；不阻塞 search 启动——失败时
/// 明确 error 并返回 false，由调用方决定是否重试/告警，后续增量仍由事件流收敛。
///
/// 返回 true 表示快照拉取与投影补写成功；false 表示失败（调用方可重试）。
pub async fn backfill_projections_with(
    db: &Db,
    erp_base: &str,
    mdm_base: &str,
    token: &str,
) -> bool {
    let url = format!(
        "{}/api/erp/internal/searchable-snapshot",
        erp_base.trim_end_matches('/')
    );

    // backfill 前差距：投影已有行数（全量计数走系统读作用域）
    let before: i64 = match db.scope_read_system().await {
        Ok(mut scope) => {
            match sqlx::query_scalar("SELECT count(*) FROM public.search_entity_projections")
                .fetch_optional(&mut scope)
                .await
            {
                Ok(v) => v.flatten().unwrap_or(0),
                Err(e) => {
                    tracing::warn!(error = %e, "统计投影条数失败，降级为 0");
                    0
                }
            }
        }
        Err(_) => 0,
    };

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("[search] backfill 构建 HTTP 客户端失败: {}", e);
            return false;
        }
    };

    // 快照端点是全局全量读（无请求租户），但 erp 请求上下文中间件要求显式租户头：
    // 以零租户发起，配合其 RLS 全量可见语义（否则 400「缺少租户上下文」，回填永远失败）。
    let resp = match client
        .get(&url)
        .bearer_auth(token)
        .header("x-tenant-id", ZERO_TENANT)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(
                "[search] backfill 拉取 erp 快照失败（endpoint={}）: {}",
                url,
                e
            );
            return false;
        }
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        tracing::error!(
            "[search] backfill 快照端点返回非 2xx（endpoint={}, status={}）: {}",
            url,
            status,
            body.chars().take(300).collect::<String>()
        );
        return false;
    }

    let body = match resp.json::<serde_json::Value>().await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("[search] backfill 解析快照响应失败: {}", e);
            return false;
        }
    };
    let items = body
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    let mut source_count = items.len();
    let mut upserted = 0;
    let mut failed = 0;
    // 快照 = 当前可搜索全集；记下 (类型, id) 作为「保留集」，供下方对账清理使用。
    let mut keep: HashSet<(String, Uuid)> = HashSet::with_capacity(source_count);
    for item in items {
        let payload = match serde_json::from_value::<SearchableEntityChangedPayload>(item) {
            Ok(p) => p,
            Err(e) => {
                failed += 1;
                tracing::error!("[search] backfill 快照条目反序列化失败: {}", e);
                continue;
            }
        };
        keep.insert((payload.entity_type.clone(), payload.entity_id));
        match apply_event(db, payload).await {
            Ok(()) => upserted += 1,
            Err(e) => {
                failed += 1;
                tracing::error!("[search] backfill 投影写入失败: {}", e);
            }
        }
    }

    // ── 供应商：权威源在 MDM（master_data.mdm_suppliers），单独拉一次快照 ──
    // 供应商不走 erp 快照（erp.suppliers 是历史遗留表，真实数据由 MDM 维护）。MDM 拉取
    // 失败不影响 erp 侧对账，只是本轮不清理 supplier 过期行（宁可留脏行也不误删）。
    let mut mdm_ok = false;
    if !mdm_base.trim().is_empty() {
        if let Some(items) = fetch_mdm_suppliers(&client, mdm_base, token).await {
            let (total, ins, upd, skip, fail) = apply_supplier_diff(db, items, &mut keep).await;
            source_count += total;
            upserted += ins + upd;
            failed += fail;
            mdm_ok = true;
            tracing::info!(
                "[search] 供应商对账：快照 {} 条，新增 {}，更新 {}，未变 {}，失败 {}（按 source_updated_at 差异重发）",
                total, ins, upd, skip, fail
            );
        }
    }

    // 对账清理：快照覆盖的实体类型里，投影有但快照没有的行（软删/物理删/丢事件残留）
    // 必须删掉，否则「删了还能搜到」。只在整轮 upsert 全成功时执行，避免半成功误删。
    // erp 拥有的类型固定列在这里（即使该类型在快照里 0 条也要清理）；document 等
    // 非 erp 类型不在此列，不会被误伤。v2 表当前空置，暂不参与清理。
    let mut cleaned = 0;
    let mut clean_failed = 0;
    if failed == 0 {
        const ERP_OWNED_TYPES: [&str; 4] =
            ["customer", "sales_order", "purchase_order", "material"];
        let mut types: HashSet<String> = ERP_OWNED_TYPES.iter().map(|t| t.to_string()).collect();
        // supplier 由 MDM 快照负责：MDM 拉取成功才纳入清理（失败时保留旧行，避免误删）。
        if mdm_ok {
            types.insert("supplier".to_string());
        }
        for (t, _) in &keep {
            types.insert(t.clone());
        }
        let type_list: Vec<String> = types.into_iter().collect();
        let existing: Vec<(String, Uuid)> = match db.scope_read_system().await {
            Ok(mut scope) => sqlx::query_as(
                "SELECT entity_type, entity_id FROM public.search_entity_projections WHERE entity_type = ANY($1)",
            )
            .bind(&type_list)
            .fetch_all(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "读取现有投影失败，跳过本轮过期投影清理");
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        for (entity_type, entity_id) in existing {
            if keep.contains(&(entity_type.clone(), entity_id)) {
                continue;
            }
            let delete_payload = SearchableEntityChangedPayload {
                entity_type,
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
            };
            match apply_event(db, delete_payload).await {
                Ok(()) => cleaned += 1,
                Err(e) => {
                    clean_failed += 1;
                    tracing::error!("[search] backfill 清理过期投影失败: {}", e);
                }
            }
        }
    }
    let after: i64 = match db.scope_read_system().await {
        Ok(mut scope) => {
            match sqlx::query_scalar("SELECT count(*) FROM public.search_entity_projections")
                .fetch_optional(&mut scope)
                .await
            {
                Ok(v) => v.flatten().unwrap_or(0),
                Err(e) => {
                    tracing::warn!(error = %e, "统计投影条数失败，降级为 0");
                    0
                }
            }
        }
        Err(_) => 0,
    };

    // 墓碑只用于挡住迟到的旧事件，保留 7 天足够；更老的清掉避免无限增长。
    if let Ok(mut scope) = db.scope_system().await {
        if let Err(e) = sqlx::query(
            "DELETE FROM public.search_entity_tombstones
             WHERE deleted_at < NOW() - INTERVAL '7 days'",
        )
        .execute(&mut scope)
        .await
        {
            tracing::warn!(error = %e, "清理过期投影墓碑失败，下一轮对账再试");
        } else if let Err(e) = scope.commit().await {
            tracing::warn!(error = %e, "提交投影墓碑清理失败，下一轮对账再试");
        }
    }
    tracing::info!(
        "[search] backfill 对账完成: 源快照 {} 条, 投影补写 {} 行, 失败 {} 行, 清理过期 {} 行（清理失败 {} 行）, 投影行数 {} -> {}",
        source_count,
        upserted,
        failed,
        cleaned,
        clean_failed,
        before,
        after
    );
    failed == 0 && clean_failed == 0
}

/// 供应商周期对账：解决「直改源库 / 事件丢失」导致投影长期滞后的情况。
///
/// 启动对账只在进程起来时跑一次；改了源库（脚本修数、SQL 迁移）又不重启就永远搜不到新值。
/// 这里按 `SEARCH_SUPPLIER_RECONCILE_SECS`（默认 600 秒，0 = 关闭）周期拉一次 MDM 快照，
/// 仍走 source_updated_at 差异重发，没变化时只有一次 HTTP + 一次索引查询的开销。
pub fn spawn_supplier_reconcile(db: Db) {
    let secs: u64 = std::env::var("SEARCH_SUPPLIER_RECONCILE_SECS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(600);
    if secs == 0 {
        tracing::info!("[search] 供应商周期对账已关闭（SEARCH_SUPPLIER_RECONCILE_SECS=0）");
        return;
    }
    tracing::info!(
        "[search] 供应商周期对账已启动：每 {} 秒一次（差异重发）",
        secs
    );
    tokio::spawn(async move {
        // interval 的第一次 tick 立即返回，这里先消耗掉——启动 backfill 已经做过同一件事。
        let mut tick = tokio::time::interval(Duration::from_secs(secs));
        tick.tick().await;
        loop {
            tick.tick().await;
            reconcile_suppliers_once(&db).await;
        }
    });
}

/// 跑一轮供应商对账（供周期任务调用）。返回 false 表示快照没取到或有写入失败。
pub async fn reconcile_suppliers_once(db: &Db) -> bool {
    let mdm_base = std::env::var("MDM_URL").unwrap_or_default();
    let token = std::env::var("BACKFILL_TOKEN").unwrap_or_default();
    if mdm_base.trim().is_empty() || token.trim().is_empty() {
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return false;
    };
    let Some(items) = fetch_mdm_suppliers(&client, &mdm_base, &token).await else {
        return false;
    };
    let mut keep: HashSet<(String, Uuid)> = HashSet::new();
    let (total, ins, upd, skip, fail) = apply_supplier_diff(db, items, &mut keep).await;

    // 源端已删除（软删/物理删）的供应商：投影留着就会「删了还能搜到」。
    // 只在整轮写入全成功时清理，避免半成功误删。
    let mut cleaned = 0usize;
    let mut clean_failed = 0usize;
    if fail == 0 {
        if let Ok(mut scope) = db.scope_read_system().await {
            let existing: Vec<Uuid> = sqlx::query_scalar(
                "SELECT entity_id FROM public.search_entity_projections WHERE entity_type = 'supplier'",
            )
            .fetch_all(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "读取待清理供应商投影失败，跳过本轮清理（可能残留已删条目）");
                Vec::new()
            });
            for entity_id in existing {
                if keep.contains(&("supplier".to_string(), entity_id)) {
                    continue;
                }
                let delete_payload = SearchableEntityChangedPayload {
                    entity_type: "supplier".to_string(),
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
                };
                match apply_event(db, delete_payload).await {
                    Ok(()) => cleaned += 1,
                    Err(e) => {
                        clean_failed += 1;
                        tracing::error!("[search] 供应商周期对账清理失败: {}", e);
                    }
                }
            }
        }
    }

    if ins + upd + cleaned > 0 || fail + clean_failed > 0 {
        tracing::info!(
            "[search] 供应商周期对账：快照 {} 条，新增 {}，更新 {}，未变 {}，清理 {}，失败 {}",
            total,
            ins,
            upd,
            skip,
            cleaned,
            fail + clean_failed
        );
    }
    fail == 0 && clean_failed == 0
}
