//! 方案 B：个人好友关系链（双向申请-接受模型）。
//!
//! 表：`communication.im_friend_requests`（申请）与 `communication.im_friends`
//! （接受后的双向关系，含备注与软删），迁移 `20261208290000_communication_im_friends.sql`。
//!
//! 属主隔离口径：租户 RLS（`app.tenant_id` / `app.rls_system`）做兜底；租户中间件不注入
//! `app.user_id`，因此“仅本人可见/可操作”由本模块在每条 SQL 上强制 `user_id = 当前用户`
//! （或 `to_user_id/from_user_id = 当前用户`），与 `im_rooms` 成员校验同口径。
//!
//! 申请状态机：`pending -> accepted / rejected`；`cancelled` 为预留状态（B1b 不暴露取消
//! 端点，避免越权扩展）。接受时在同一事务内把申请置为 accepted 并写入双向好友行。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::response::Response;
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};
use tokio::task::JoinSet;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::scope::Db;
use topems_shared_event::event::EventPublisher;
use topems_shared_service_client::service_client::api::hrm_api::{HrmApi, HrmDirectoryEntry};
use topems_shared_service_client::service_client::trait_api::TypedServiceClient;

use crate::im::{fail, im_ctx, ok};
use crate::im_directory;
use crate::im_service::parse_uuid;

type ImResult<T> = Result<T, (u16, String)>;

fn db_err(e: sqlx::Error) -> (u16, String) {
    tracing::error!("IM 好友数据库操作失败: {e}");
    (500, "数据库操作失败".to_string())
}

// ============================ 纯函数（可单测） ============================

/// 从请求体解析目标用户 ID：兼容 `friend_user_id` 与 `user_id` 两种字段名。
/// 拒绝缺失、非法 UUID、加自己。
pub fn parse_target_user_id(payload: &Value, me: Uuid) -> ImResult<Uuid> {
    let raw = payload
        .get("friend_user_id")
        .or_else(|| payload.get("user_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (400u16, "缺少好友用户 ID（friend_user_id）".to_string()))?;
    let target =
        Uuid::parse_str(raw).map_err(|_| (400u16, "好友用户 ID 不是合法 UUID".to_string()))?;
    if target == me {
        return Err((400, "不能添加自己为好友".to_string()));
    }
    Ok(target)
}

/// 申请留言：去空白、空串归一为 None、按字符截断 200。
pub fn normalize_message(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(200).collect())
}

/// 好友备注：去空白、空串归一为 None（清除备注）、按字符截断 100。
pub fn normalize_remark(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(100).collect())
}

/// 申请列表方向：仅允许 incoming/outgoing，默认 incoming。
pub fn parse_direction(raw: Option<&str>) -> ImResult<&'static str> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("incoming") => Ok("incoming"),
        Some("outgoing") => Ok("outgoing"),
        Some(other) => Err((
            400,
            format!("direction 仅支持 incoming/outgoing，收到：{other}"),
        )),
    }
}

/// 分页归一化：页码从 1 起，每页 1–100，返回 (page, page_size, offset)。
pub fn normalize_page(page: Option<i64>, page_size: Option<i64>) -> (i64, i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let size = page_size.unwrap_or(20).clamp(1, 100);
    (page, size, (page - 1) * size)
}

/// 仅 pending 申请可被接受/拒绝（状态机守卫，SQL 条件之外的纯逻辑口径）。
pub fn can_respond(status: &str) -> bool {
    status == "pending"
}

// ============================ 查询参数 ============================

#[derive(Debug, Default, Deserialize)]
pub struct FriendListQuery {
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl FriendListQuery {
    fn normalized(&self) -> (Option<String>, i64, i64, i64) {
        let keyword = self
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(100).collect::<String>());
        let (page, size, offset) = normalize_page(self.page, self.page_size);
        (keyword, page, size, offset)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct RequestListQuery {
    pub direction: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ============================ 行映射 ============================

fn friend_row(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("friend_user_id").ok(),
        "user_id": r.try_get::<Uuid, _>("friend_user_id").ok(),
        "friend_user_id": r.try_get::<Uuid, _>("friend_user_id").ok(),
        "remark": r.try_get::<Option<String>, _>("remark").ok().flatten(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

fn request_row(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("id").ok(),
        "from_user_id": r.try_get::<Uuid, _>("from_user_id").ok(),
        "to_user_id": r.try_get::<Uuid, _>("to_user_id").ok(),
        "message": r.try_get::<Option<String>, _>("message").ok().flatten(),
        "status": r.try_get::<String, _>("status").ok(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "responded_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("responded_at").ok().flatten(),
    })
}

#[derive(Debug)]
struct RequestRecord {
    id: Uuid,
    from_user_id: Uuid,
    to_user_id: Uuid,
    status: String,
}

async fn fetch_request(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    request_id: Uuid,
) -> ImResult<Option<RequestRecord>> {
    let row = sqlx::query(
        "SELECT id, from_user_id, to_user_id, status
         FROM communication.im_friend_requests
         WHERE id = $1 AND tenant_id = $2",
    )
    .bind(request_id)
    .bind(tenant_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;

    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(RequestRecord {
        id: row.try_get("id").map_err(db_err)?,
        from_user_id: row.try_get("from_user_id").map_err(db_err)?,
        to_user_id: row.try_get("to_user_id").map_err(db_err)?,
        status: row.try_get("status").map_err(db_err)?,
    }))
}

/// 两用户之间是否存在活跃好友关系（任一方向的“我→对方”行）。
async fn active_friend(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    friend_user_id: Uuid,
) -> ImResult<bool> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT 1::int8 FROM communication.im_friends
         WHERE tenant_id = $1 AND user_id = $2 AND friend_user_id = $3 AND deleted_at IS NULL
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(friend_user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?
    .unwrap_or(0);
    Ok(exists == 1)
}

/// 查 from→to 方向最新一条 pending 申请（用于幂等与反向申请自动接受）。
async fn find_pending(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    from_user_id: Uuid,
    to_user_id: Uuid,
) -> ImResult<Option<(Uuid, Option<String>, chrono::DateTime<chrono::Utc>)>> {
    let row = sqlx::query(
        "SELECT id, message, created_at
         FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND from_user_id = $2 AND to_user_id = $3 AND status = 'pending'
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(from_user_id)
    .bind(to_user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;

    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some((
        row.try_get("id").map_err(db_err)?,
        row.try_get("message").map_err(db_err)?,
        row.try_get("created_at").map_err(db_err)?,
    )))
}

/// 接受申请后写入双向好友行；活跃行已存在则跳过（部分唯一索引兜底）。
async fn insert_bidirectional_friends(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_a: Uuid,
    user_b: Uuid,
) -> ImResult<()> {
    sqlx::query(
        "INSERT INTO communication.im_friends (tenant_id, user_id, friend_user_id)
         VALUES ($1, $2, $3), ($1, $4, $5)
         ON CONFLICT (tenant_id, user_id, friend_user_id) WHERE deleted_at IS NULL
         DO NOTHING",
    )
    .bind(tenant_id)
    .bind(user_a)
    .bind(user_b)
    .bind(user_b)
    .bind(user_a)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?;
    Ok(())
}

// ============================ 业务操作 ============================

/// 发起好友申请（幂等）：
/// 1. 已是好友 → `already_friends`；
/// 2. 对方已向我发起 pending → 直接接受（双向好友），返回 `accepted`；
/// 3. 我已向对方发起 pending → 原样返回，`duplicated=true`；
/// 4. 否则新建 pending。
pub async fn send_request(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    target: Uuid,
    message: Option<String>,
) -> ImResult<Value> {
    if active_friend(conn, tenant_id, me, target).await? {
        return Ok(json!({
            "status": "already_friends",
            "friend_user_id": target,
        }));
    }

    // 反向 pending：对方申请我，我再发起等同于接受。
    if let Some((request_id, _, _)) = find_pending(conn, tenant_id, target, me).await? {
        let accepted = accept_request(conn, tenant_id, me, request_id).await?;
        return Ok(json!({
            "status": "accepted",
            "request_id": request_id,
            "friend_user_id": target,
            "accept": accepted,
        }));
    }

    // 同向 pending：不重复插入。
    if let Some((request_id, existing_message, created_at)) =
        find_pending(conn, tenant_id, me, target).await?
    {
        return Ok(json!({
            "status": "pending",
            "request_id": request_id,
            "message": existing_message,
            "created_at": created_at,
            "duplicated": true,
        }));
    }

    let row = sqlx::query(
        "INSERT INTO communication.im_friend_requests
            (tenant_id, from_user_id, to_user_id, message, status)
         VALUES ($1, $2, $3, $4, 'pending')
         RETURNING id, message, created_at",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(target)
    .bind(message)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;

    let request_id = row.try_get::<Uuid, _>("id").ok();
    let message = row.try_get::<Option<String>, _>("message").ok().flatten();
    let created_at = row
        .try_get::<chrono::DateTime<chrono::Utc>, _>("created_at")
        .ok();

    // 通知被申请人：best-effort，通知失败不阻断申请主流程。
    if let Some(rid) = request_id {
        let (title, content, data) = friend_request_notification(rid, me, message.as_deref());
        insert_im_notification(conn, tenant_id, target, &title, &content, data).await;
    }

    Ok(json!({
        "status": "pending",
        "request_id": request_id,
        "message": message,
        "created_at": created_at,
        "duplicated": false,
    }))
}

/// 接受好友申请：仅 `to_user_id` 可操作；pending 条件更新 + 双向好友写入。
/// 已 accepted 幂等返回；rejected/cancelled 返回 409；不存在/跨租户 404；越权 403。
pub async fn accept_request(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    request_id: Uuid,
) -> ImResult<Value> {
    let Some(req) = fetch_request(conn, tenant_id, request_id).await? else {
        return Err((404, "好友申请不存在".to_string()));
    };
    if req.to_user_id != me {
        return Err((403, "只能处理发给自己的好友申请".to_string()));
    }

    match req.status.as_str() {
        "accepted" => {
            return Ok(json!({
                "status": "accepted",
                "request_id": request_id,
                "friend_user_id": req.from_user_id,
                "idempotent": true,
            }));
        }
        "rejected" | "cancelled" => {
            return Err((409, "该好友申请已处理，无法接受".to_string()));
        }
        _ => {}
    }

    let affected = sqlx::query(
        "UPDATE communication.im_friend_requests
         SET status = 'accepted', responded_at = now(), updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND to_user_id = $3 AND status = 'pending'",
    )
    .bind(request_id)
    .bind(tenant_id)
    .bind(me)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();

    if affected == 0 {
        // 并发下被其他事务抢先处理：重读状态给出明确冲突。
        return Err((409, "好友申请状态已变更，请刷新后重试".to_string()));
    }

    insert_bidirectional_friends(conn, tenant_id, req.from_user_id, me).await?;

    // 通知申请人：申请已被接受（best-effort，失败不影响好友关系）。
    let (title, content, data) = friend_accepted_notification(request_id, me);
    insert_im_notification(conn, tenant_id, req.from_user_id, &title, &content, data).await;

    Ok(json!({
        "status": "accepted",
        "request_id": request_id,
        "friend_user_id": req.from_user_id,
    }))
}

/// 拒绝好友申请：仅 `to_user_id` 可操作；已 rejected 幂等；accepted/cancelled 返回 409。
pub async fn reject_request(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    request_id: Uuid,
) -> ImResult<Value> {
    let Some(req) = fetch_request(conn, tenant_id, request_id).await? else {
        return Err((404, "好友申请不存在".to_string()));
    };
    if req.to_user_id != me {
        return Err((403, "只能处理发给自己的好友申请".to_string()));
    }

    match req.status.as_str() {
        "rejected" => {
            return Ok(json!({
                "status": "rejected",
                "request_id": request_id,
                "from_user_id": req.from_user_id,
                "idempotent": true,
            }));
        }
        "accepted" => return Err((409, "申请已接受，不能拒绝".to_string())),
        "cancelled" => return Err((409, "申请已取消，不能拒绝".to_string())),
        _ => {}
    }

    let affected = sqlx::query(
        "UPDATE communication.im_friend_requests
         SET status = 'rejected', responded_at = now(), updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND to_user_id = $3 AND status = 'pending'",
    )
    .bind(request_id)
    .bind(tenant_id)
    .bind(me)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();

    if affected == 0 {
        return Err((409, "好友申请状态已变更，请刷新后重试".to_string()));
    }

    // 通知申请人：申请已被拒绝（best-effort，失败不影响拒绝主流程）。
    let (title, content, data) = friend_rejected_notification(request_id, me);
    insert_im_notification(conn, tenant_id, req.from_user_id, &title, &content, data).await;

    Ok(json!({
        "status": "rejected",
        "request_id": request_id,
        "from_user_id": req.from_user_id,
    }))
}

/// 我的好友列表（DB 分页；keyword 仅匹配备注，姓名资料由 handler 经 HRM 补全）。
pub async fn list_friends_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    keyword: Option<&str>,
    page: i64,
    page_size: i64,
    offset: i64,
) -> ImResult<Value> {
    let like = keyword.map(|k| format!("%{k}%"));

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM communication.im_friends
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL
           AND ($3::text IS NULL OR remark ILIKE $3)",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(like.as_deref())
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;

    let rows = sqlx::query(
        "SELECT id, friend_user_id, remark, created_at, updated_at
         FROM communication.im_friends
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL
           AND ($3::text IS NULL OR remark ILIKE $3)
         ORDER BY created_at DESC
         LIMIT $4 OFFSET $5",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(like.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    let items: Vec<Value> = rows.iter().map(friend_row).collect();
    Ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))
}

/// 好友申请列表（incoming=发给我，outgoing=我发出），DB 分页。
pub async fn list_requests_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    direction: &str,
    page: i64,
    page_size: i64,
    offset: i64,
) -> ImResult<Value> {
    let incoming = direction == "incoming";
    // 列名来自白名单常量（incoming/outgoing），用静态 SQL 分支避免动态拼接与 String 绑定问题。
    let count_sql: &'static str = if incoming {
        "SELECT COUNT(*) FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND to_user_id = $2"
    } else {
        "SELECT COUNT(*) FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND from_user_id = $2"
    };
    let total: i64 = sqlx::query_scalar(count_sql)
        .bind(tenant_id)
        .bind(me)
        .fetch_one(&mut *conn)
        .await
        .map_err(db_err)?;

    let list_sql: &'static str = if incoming {
        "SELECT id, from_user_id, to_user_id, message, status, created_at, responded_at
         FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND to_user_id = $2
         ORDER BY created_at DESC
         LIMIT $3 OFFSET $4"
    } else {
        "SELECT id, from_user_id, to_user_id, message, status, created_at, responded_at
         FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND from_user_id = $2
         ORDER BY created_at DESC
         LIMIT $3 OFFSET $4"
    };
    let rows = sqlx::query(list_sql)
        .bind(tenant_id)
        .bind(me)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut *conn)
        .await
        .map_err(db_err)?;

    let items: Vec<Value> = rows.iter().map(request_row).collect();
    Ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "direction": direction,
    }))
}

/// 待处理（pending）的收到申请数，用于通讯录 Tab / 全局申请角标。
pub async fn count_pending_incoming(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
) -> ImResult<i64> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM communication.im_friend_requests
         WHERE tenant_id = $1 AND to_user_id = $2 AND status = 'pending'",
    )
    .bind(tenant_id)
    .bind(me)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;
    Ok(count)
}

/// 构造“收到新的好友申请”通知的标题/正文/跳转数据（纯函数，便于单测）。
pub(crate) fn friend_request_notification(
    request_id: Uuid,
    from_user_id: Uuid,
    message: Option<&str>,
) -> (String, String, Value) {
    let title = "新的好友申请".to_string();
    let trimmed = message.map(str::trim).filter(|m| !m.is_empty());
    let content = match trimmed {
        Some(m) => m.chars().take(200).collect::<String>(),
        None => "有人请求添加你为好友".to_string(),
    };
    let data = json!({
        "source": "im_friend_request",
        "request_id": request_id,
        "from_user_id": from_user_id,
        "link": "/im/contacts?tab=requests",
    });
    (title, content, data)
}

/// 构造“好友申请已通过”通知的标题/正文/跳转数据（纯函数，便于单测）。
pub(crate) fn friend_accepted_notification(
    request_id: Uuid,
    friend_user_id: Uuid,
) -> (String, String, Value) {
    let title = "好友申请已通过".to_string();
    let content = "对方已接受你的好友申请".to_string();
    let data = json!({
        "source": "im_friend_accepted",
        "request_id": request_id,
        "friend_user_id": friend_user_id,
        "link": "/im/contacts?tab=friends",
    });
    (title, content, data)
}

/// 构造“好友申请已被拒绝”通知的标题/正文/跳转数据（纯函数，便于单测）。
///
/// 接收方（拒绝者）操作后通知申请人；跳转回好友申请 Tab（申请人视角的
/// “我发出的”列表）。WS 帧经事件桥白名单仅透传 `link_url`，前端按
/// `?tab=requests` 失效整个通讯录查询域（含 outgoing），故复用 requests Tab。
pub(crate) fn friend_rejected_notification(
    request_id: Uuid,
    rejecter_user_id: Uuid,
) -> (String, String, Value) {
    let title = "好友申请已被拒绝".to_string();
    let content = "对方拒绝了你的好友申请".to_string();
    let data = json!({
        "source": "im_friend_rejected",
        "request_id": request_id,
        "rejecter_user_id": rejecter_user_id,
        "link": "/im/contacts?tab=requests",
    });
    (title, content, data)
}

/// 构造 `PortalNotificationPublished` 事件 payload（纯函数，便于单测）。
///
/// unified-core WS 事件桥读取顶层 `tenant_id` + `target_users` 做租户内定向推送，
/// 并仅把 `notification_id` / `link_url` 透传到 WS 帧 `data`。`notification_id`
/// 复用好友申请 ID：它只作为实时帧的临时标识，权威通知仍以 `core_notifications`
/// 主键为准（前端打开通知面板时会用 REST 全量覆盖本地乐观条目）。
pub(crate) fn friend_notification_event(
    tenant_id: Uuid,
    target_user_id: Uuid,
    request_id: Uuid,
    title: &str,
    message: &str,
    link_url: &str,
) -> Value {
    json!({
        "tenant_id": tenant_id,
        "notification_id": request_id,
        "title": title,
        "message": message,
        "target_users": [target_user_id],
        "link_url": link_url,
    })
}

/// 从通知 `data` 中取跳转链接（B4a 写入的是 `link`），缺失或为空白时回退默认页。
pub(crate) fn notification_link(data: &Value, default_link: &str) -> String {
    data.get("link")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_link.to_string())
}

/// 发送好友申请成功后，按返回状态在事务提交后发布实时通知事件。
///
/// - 新建 pending（`duplicated=false`）：通知被申请人；
/// - 反向 pending 自动接受（`status=accepted`）：通知原申请人；
/// - 已是好友 / 同向重复 pending / 其它状态：不发实时事件。
pub(crate) fn publish_send_request_event(
    publisher: &Option<Arc<EventPublisher>>,
    tenant_id: Uuid,
    me: Uuid,
    target: Uuid,
    result: &Value,
    message: Option<&str>,
) {
    let status = result.get("status").and_then(Value::as_str).unwrap_or("");
    let Some(rid) = result
        .get("request_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return;
    };

    match status {
        "pending" => {
            // 同向已有 pending（幂等重复提交）不重复推送。
            if result
                .get("duplicated")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return;
            }
            let (title, content, data) = friend_request_notification(rid, me, message);
            let link = notification_link(&data, "/im/contacts?tab=requests");
            let event = friend_notification_event(tenant_id, target, rid, &title, &content, &link);
            crate::im_event::publish_notification_published(publisher, event);
        }
        "accepted" => {
            // 反向 pending 自动接受：target 是原申请人，通知其申请已通过。
            let (title, content, data) = friend_accepted_notification(rid, me);
            let link = notification_link(&data, "/im/contacts?tab=friends");
            let event = friend_notification_event(tenant_id, target, rid, &title, &content, &link);
            crate::im_event::publish_notification_published(publisher, event);
        }
        _ => {}
    }
}

/// 写入一条 IM 好友相关站内通知（`public.core_notifications`）。
///
/// 通知是附属能力：写入失败仅记录告警，不阻断好友申请/接受的主事务结果。
async fn insert_im_notification(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    title: &str,
    content: &str,
    data: Value,
) {
    let id = Uuid::new_v4();
    let result = sqlx::query(
        "INSERT INTO public.core_notifications
            (id, user_id, title, content, notification_type, priority, data, tenant_id, created_at)
         VALUES ($1, $2, $3, $4, 'system', 2, $5, $6, NOW())",
    )
    .bind(id)
    .bind(user_id)
    .bind(title)
    .bind(content)
    .bind(data)
    .bind(tenant_id)
    .execute(&mut *conn)
    .await;
    if let Err(e) = result {
        tracing::warn!("IM 好友站内通知写入失败（不影响好友关系）: {e}");
    }
}

/// 解除好友：软删双向两行，并清理双方好友分组里的该成员关联；幂等（原本不存在也返回 removed=false）。
///
/// 分组关联不随好友关系软删：不清理会让 `im_contact_group_members` 残留已非好友的人，
/// `GET /im/contact-groups` 的 member_ids/member_count 与实际好友集合不一致。
pub async fn remove_friend(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    friend_user_id: Uuid,
) -> ImResult<Value> {
    let removed_a = soft_delete_one(conn, tenant_id, me, friend_user_id).await?;
    let removed_b = soft_delete_one(conn, tenant_id, friend_user_id, me).await?;
    // 双向清理：我的分组移除对方，对方的分组移除我。
    let removed_group_members = sqlx::query(
        "DELETE FROM communication.im_contact_group_members
         WHERE tenant_id = $1
           AND ((user_id = $2 AND friend_user_id = $3)
                OR (user_id = $3 AND friend_user_id = $2))",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(friend_user_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(json!({
        "removed": removed_a || removed_b,
        "friend_user_id": friend_user_id,
        "removed_group_members": removed_group_members,
    }))
}

async fn soft_delete_one(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    friend_user_id: Uuid,
) -> ImResult<bool> {
    let affected = sqlx::query(
        "UPDATE communication.im_friends
         SET deleted_at = now(), updated_at = now()
         WHERE tenant_id = $1 AND user_id = $2 AND friend_user_id = $3 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(friend_user_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(affected > 0)
}

/// 更新我的好友备注；remark=None 表示清除。非好友关系返回 404。
pub async fn update_remark(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    friend_user_id: Uuid,
    remark: Option<String>,
) -> ImResult<Value> {
    let row = sqlx::query(
        "UPDATE communication.im_friends
         SET remark = $4, updated_at = now()
         WHERE tenant_id = $1 AND user_id = $2 AND friend_user_id = $3 AND deleted_at IS NULL
         RETURNING id, friend_user_id, remark, updated_at",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(friend_user_id)
    .bind(remark)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;

    let Some(row) = row else {
        return Err((404, "好友关系不存在，无法设置备注".to_string()));
    };

    Ok(json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "friend_user_id": row.try_get::<Uuid, _>("friend_user_id").ok(),
        "remark": row.try_get::<Option<String>, _>("remark").ok().flatten(),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    }))
}

// ============================ HRM 资料补全 ============================

/// 并发（带单请求超时）按用户 ID 批量补全 HRM 目录资料；任一失败仅缺失该条，不阻断列表。
async fn fetch_profiles(
    hrm: &Option<TypedServiceClient<HrmApi>>,
    headers: &HeaderMap,
    ids: Vec<Uuid>,
) -> HashMap<Uuid, HrmDirectoryEntry> {
    let Some(client) = hrm else {
        return HashMap::new();
    };
    if ids.is_empty() {
        return HashMap::new();
    }
    let scoped = im_directory::user_scoped_hrm(client, headers);
    let mut set = JoinSet::new();
    for id in ids {
        let client = scoped.clone();
        set.spawn(async move {
            let outcome =
                tokio::time::timeout(Duration::from_secs(2), client.get_directory_by_user(id))
                    .await;
            let entry = match outcome {
                Ok(Ok(Some(entry))) => Some(entry),
                _ => None,
            };
            (id, entry)
        });
    }

    let mut map = HashMap::new();
    while let Some(joined) = set.join_next().await {
        if let Ok((id, Some(entry))) = joined {
            map.insert(id, entry);
        }
    }
    map
}

/// 把 HRM 资料字段合并进目标对象（缺失时显式置 null，前端可降级展示 ID/备注）。
fn apply_profile(target: &mut Value, entry: Option<&HrmDirectoryEntry>) {
    let Some(entry) = entry else {
        for key in ["name", "department", "position", "avatar_url"] {
            target[key] = Value::Null;
        }
        return;
    };
    if let Some(obj) = target.as_object_mut() {
        if let Some(contact) = im_directory::to_im_contact(entry.clone()).as_object() {
            for (k, v) in contact {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
}

fn extract_ids(items: &[Value], key: &str) -> Vec<Uuid> {
    items
        .iter()
        .filter_map(|it| {
            it.get(key)
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())
        })
        .collect()
}

// ============================ Handlers ============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/friends",
    tag = "im",
    params(
        ("keyword" = Option<String>, Query, description = "按备注模糊搜索"),
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "我的好友列表", body = serde_json::Value),
        (status = 401, description = "未认证"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_friends(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(hrm): Extension<Option<TypedServiceClient<HrmApi>>>,
    headers: HeaderMap,
    Query(query): Query<FriendListQuery>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let (keyword, page, page_size, offset) = query.normalized();

    let data = {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail((500, "数据库事务上下文缺失".to_string()));
        };
        let conn: &mut PgConnection = &mut **txn;
        match list_friends_db(
            conn,
            ctx.tenant_id,
            ctx.user_id,
            keyword.as_deref(),
            page,
            page_size,
            offset,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => return fail(e),
        }
    };

    let mut data = data;
    let ids = data
        .get("items")
        .and_then(Value::as_array)
        .map(|items| extract_ids(items, "friend_user_id"))
        .unwrap_or_default();
    let profiles = fetch_profiles(&hrm, &headers, ids).await;

    if let Some(items) = data.get_mut("items").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let id = item
                .get("friend_user_id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            let entry = id.and_then(|id| profiles.get(&id));
            apply_profile(item, entry);
        }
    }

    ok(data, "获取好友列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/friend-requests",
    tag = "im",
    params(
        ("direction" = Option<String>, Query, description = "incoming=收到的申请（默认），outgoing=我发出的申请"),
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "好友申请列表", body = serde_json::Value),
        (status = 400, description = "direction 非法"),
        (status = 401, description = "未认证"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_friend_requests(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(hrm): Extension<Option<TypedServiceClient<HrmApi>>>,
    headers: HeaderMap,
    Query(query): Query<RequestListQuery>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let direction = match parse_direction(query.direction.as_deref()) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let (page, page_size, offset) = normalize_page(query.page, query.page_size);

    let data = {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail((500, "数据库事务上下文缺失".to_string()));
        };
        let conn: &mut PgConnection = &mut **txn;
        match list_requests_db(
            conn,
            ctx.tenant_id,
            ctx.user_id,
            direction,
            page,
            page_size,
            offset,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => return fail(e),
        }
    };

    let mut data = data;
    let counterpart_key = if direction == "incoming" {
        "from_user_id"
    } else {
        "to_user_id"
    };
    let ids = data
        .get("items")
        .and_then(Value::as_array)
        .map(|items| extract_ids(items, counterpart_key))
        .unwrap_or_default();
    let profiles = fetch_profiles(&hrm, &headers, ids).await;

    if let Some(items) = data.get_mut("items").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let id = item
                .get(counterpart_key)
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            let entry = id.and_then(|id| profiles.get(&id));
            let mut counterpart = json!({
                "id": id.map(|u| json!(u)),
                "name": Value::Null,
                "department": Value::Null,
                "position": Value::Null,
                "avatar_url": Value::Null,
            });
            apply_profile(&mut counterpart, entry);
            item["counterpart"] = counterpart;
        }
    }

    ok(data, "获取好友申请列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/friend-requests/pending-count",
    tag = "im",
    responses(
        (status = 200, description = "待处理（pending）收到的好友申请数", body = serde_json::Value),
        (status = 401, description = "未认证"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn pending_request_count(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match count_pending_incoming(conn, ctx.tenant_id, ctx.user_id).await {
        Ok(count) => ok(json!({"count": count}), "获取待处理申请数成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/friend-requests/{id}/accept",
    tag = "im",
    params(("id" = Uuid, Path, description = "好友申请 ID")),
    responses(
        (status = 200, description = "已接受（或幂等重复接受）", body = serde_json::Value),
        (status = 403, description = "只能处理发给自己的申请"),
        (status = 404, description = "申请不存在"),
        (status = 409, description = "申请已处理或状态冲突"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn accept_friend_request(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(publisher): Extension<Option<Arc<EventPublisher>>>,
    Path(id): Path<String>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let request_id = match parse_uuid("好友申请 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match accept_request(conn, ctx.tenant_id, ctx.user_id, request_id).await {
        Ok(v) => {
            // 仅本次真正接受（非幂等重复）时实时通知申请人；幂等重放不重复推送。
            let idempotent = v
                .get("idempotent")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !idempotent {
                if let (Some(rid), Some(from_user_id)) = (
                    v.get("request_id")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    v.get("friend_user_id")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok()),
                ) {
                    let (title, content, data) = friend_accepted_notification(rid, ctx.user_id);
                    let link = notification_link(&data, "/im/contacts?tab=friends");
                    let event = friend_notification_event(
                        ctx.tenant_id,
                        from_user_id,
                        rid,
                        &title,
                        &content,
                        &link,
                    );
                    crate::im_event::publish_notification_published(&publisher, event);
                }
            }
            ok(v, "已接受好友申请")
        }
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/friend-requests/{id}/reject",
    tag = "im",
    params(("id" = Uuid, Path, description = "好友申请 ID")),
    responses(
        (status = 200, description = "已拒绝（或幂等重复拒绝）", body = serde_json::Value),
        (status = 403, description = "只能处理发给自己的申请"),
        (status = 404, description = "申请不存在"),
        (status = 409, description = "申请已处理或状态冲突"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn reject_friend_request(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(publisher): Extension<Option<Arc<EventPublisher>>>,
    Path(id): Path<String>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let request_id = match parse_uuid("好友申请 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match reject_request(conn, ctx.tenant_id, ctx.user_id, request_id).await {
        Ok(v) => {
            // 仅本次真正拒绝（非幂等重复）时实时通知申请人；幂等重放不重复推送。
            let idempotent = v
                .get("idempotent")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !idempotent {
                if let (Some(rid), Some(from_user_id)) = (
                    v.get("request_id")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    v.get("from_user_id")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok()),
                ) {
                    let (title, content, data) = friend_rejected_notification(rid, ctx.user_id);
                    let link = notification_link(&data, "/im/contacts?tab=requests");
                    let event = friend_notification_event(
                        ctx.tenant_id,
                        from_user_id,
                        rid,
                        &title,
                        &content,
                        &link,
                    );
                    crate::im_event::publish_notification_published(&publisher, event);
                }
            }
            ok(v, "已拒绝好友申请")
        }
        Err(e) => fail(e),
    }
}

// ============================ 单元测试 ============================

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Uuid {
        Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap()
    }

    #[test]
    fn target_prefers_friend_user_id_and_rejects_self() {
        let payload = json!({"friend_user_id": "22222222-2222-4222-8222-222222222222"});
        assert_eq!(
            parse_target_user_id(&payload, me()).unwrap(),
            Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap()
        );

        let self_payload = json!({"user_id": me().to_string()});
        assert_eq!(
            parse_target_user_id(&self_payload, me()).unwrap_err().0,
            400
        );

        let missing = json!({"name": "x"});
        assert_eq!(parse_target_user_id(&missing, me()).unwrap_err().0, 400);

        let bad = json!({"friend_user_id": "not-a-uuid"});
        assert_eq!(parse_target_user_id(&bad, me()).unwrap_err().0, 400);
    }

    #[test]
    fn message_and_remark_normalize() {
        assert_eq!(
            normalize_message(Some("  你好  ")),
            Some("你好".to_string())
        );
        assert_eq!(normalize_message(Some("   ")), None);
        assert_eq!(normalize_message(None), None);

        let long = "字".repeat(250);
        assert_eq!(normalize_message(Some(&long)).unwrap().chars().count(), 200);

        assert_eq!(normalize_remark(Some("  同事  ")), Some("同事".to_string()));
        assert_eq!(normalize_remark(Some("")), None);
        let long_remark = "备".repeat(150);
        assert_eq!(
            normalize_remark(Some(&long_remark))
                .unwrap()
                .chars()
                .count(),
            100
        );
    }

    #[test]
    fn direction_defaults_and_validates() {
        assert_eq!(parse_direction(None).unwrap(), "incoming");
        assert_eq!(parse_direction(Some("  ")).unwrap(), "incoming");
        assert_eq!(parse_direction(Some("outgoing")).unwrap(), "outgoing");
        assert!(parse_direction(Some("inbox")).is_err());
    }

    #[test]
    fn paging_clamps() {
        assert_eq!(normalize_page(None, None), (1, 20, 0));
        assert_eq!(normalize_page(Some(0), Some(999)), (1, 100, 0));
        assert_eq!(normalize_page(Some(3), Some(10)), (3, 10, 20));
        assert_eq!(normalize_page(Some(-1), Some(0)), (1, 1, 0));
    }

    #[test]
    fn only_pending_can_respond() {
        assert!(can_respond("pending"));
        assert!(!can_respond("accepted"));
        assert!(!can_respond("rejected"));
        assert!(!can_respond("cancelled"));
    }

    #[test]
    fn friend_request_notification_payload() {
        let rid = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();
        let from = me();
        let (title, content, data) = friend_request_notification(rid, from, Some("  你好  "));
        assert_eq!(title, "新的好友申请");
        assert_eq!(content, "你好");
        assert_eq!(data["source"], "im_friend_request");
        assert_eq!(data["request_id"], rid.to_string());
        assert_eq!(data["from_user_id"], from.to_string());
        assert_eq!(data["link"], "/im/contacts?tab=requests");

        let (_, empty_content, _) = friend_request_notification(rid, from, Some("   "));
        assert_eq!(empty_content, "有人请求添加你为好友");
    }

    #[test]
    fn friend_accepted_notification_payload() {
        let rid = Uuid::parse_str("44444444-4444-4444-8444-444444444444").unwrap();
        let friend = me();
        let (title, content, data) = friend_accepted_notification(rid, friend);
        assert_eq!(title, "好友申请已通过");
        assert_eq!(content, "对方已接受你的好友申请");
        assert_eq!(data["source"], "im_friend_accepted");
        assert_eq!(data["request_id"], rid.to_string());
        assert_eq!(data["friend_user_id"], friend.to_string());
        assert_eq!(data["link"], "/im/contacts?tab=friends");
    }

    #[test]
    fn friend_notification_event_payload() {
        let tenant = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
        let target = Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap();
        let rid = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();

        let event = friend_notification_event(
            tenant,
            target,
            rid,
            "新的好友申请",
            "你好",
            "/im/contacts?tab=requests",
        );
        assert_eq!(event["tenant_id"], tenant.to_string());
        assert_eq!(event["notification_id"], rid.to_string());
        assert_eq!(event["title"], "新的好友申请");
        assert_eq!(event["message"], "你好");
        assert_eq!(event["target_users"][0], target.to_string());
        assert_eq!(event["link_url"], "/im/contacts?tab=requests");
    }

    #[test]
    fn notification_link_prefers_data_link_and_falls_back() {
        let with_link = json!({ "link": "/im/contacts?tab=friends" });
        assert_eq!(
            notification_link(&with_link, "/im/contacts?tab=requests"),
            "/im/contacts?tab=friends"
        );

        let without_link = json!({ "source": "im_friend_request" });
        assert_eq!(
            notification_link(&without_link, "/im/contacts?tab=requests"),
            "/im/contacts?tab=requests"
        );

        let empty_link = json!({ "link": "" });
        assert_eq!(
            notification_link(&empty_link, "/im/contacts?tab=requests"),
            "/im/contacts?tab=requests"
        );
    }

    #[test]
    fn friend_rejected_notification_payload() {
        let rid = Uuid::parse_str("55555555-5555-4555-8555-555555555555").unwrap();
        let rejecter = me();
        let (title, content, data) = friend_rejected_notification(rid, rejecter);
        assert_eq!(title, "好友申请已被拒绝");
        assert_eq!(content, "对方拒绝了你的好友申请");
        assert_eq!(data["source"], "im_friend_rejected");
        assert_eq!(data["request_id"], rid.to_string());
        assert_eq!(data["rejecter_user_id"], rejecter.to_string());
        assert_eq!(data["link"], "/im/contacts?tab=requests");
    }
}
