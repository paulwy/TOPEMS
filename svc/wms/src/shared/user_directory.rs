//! 用户显示名解析（uuid → 姓名）
//!
//! 背景：`wms.*.approved_by` 在 2026-12-11 统一为 uuid（遗留 12-06-05），前端只拿到
//! 一个裸 uuid，页面上显示为 `33333333-…` 这样的串，无法核对「谁批的」。这里在
//! WMS 侧补一层只读解析：一次批量拉 IAM 用户列表，进程内缓存 60s，接口里回填
//! `approved_by_name`。
//!
//! 约束：
//! - 不直连 `iam.users`（架构边界：wms 只能读自己 schema + public），统一走 IAM 服务接口。
//! - 解析失败**不影响业务接口**：拿不到名字就不返回该字段，前端按 uuid 兜底。
//! - 只读、无写入，不进 RLS 事务；调用前应释放事务锁，避免把外部 HTTP 拖进数据库事务。

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap};
use tokio::sync::RwLock;
use topems_shared_service_client::service_client::api::iam_api::IamApi;
use topems_shared_service_client::service_client::trait_api::ServiceApi;
use topems_shared_service_client::TypedServiceClient;
use uuid::Uuid;

/// 用户列表缓存有效期。姓名变动频率低，60s 足够新鲜，也避免每次列表都打 IAM。
const CACHE_TTL: Duration = Duration::from_secs(60);
/// IAM 用户列表单页上限（服务端 `MAX_PAGE_SIZE`）。
const USERS_PAGE_SIZE: u32 = 200;

#[derive(Default)]
struct DirectorySnapshot {
    loaded_at: Option<Instant>,
    names: HashMap<Uuid, String>,
}

fn cache() -> &'static RwLock<DirectorySnapshot> {
    static CACHE: OnceLock<RwLock<DirectorySnapshot>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(DirectorySnapshot::default()))
}

/// 单体模式指向宿主进程（`topems-server` 启动时写入 `MONOLITH_SERVICE_URL`），
/// 独立部署走 `IAM_SERVICE_URL`，都没有时回落到 IAM 的约定端口。
fn iam_base_url() -> String {
    ["MONOLITH_SERVICE_URL", "IAM_SERVICE_URL"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .find(|value| !value.is_empty())
        .unwrap_or_else(|| format!("http://127.0.0.1:{}", IamApi.default_port()))
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

/// 以调用者身份构造客户端：IAM 的 `/users` 按租户鉴权，必须带上原始 token 与租户头。
fn build_client(headers: &HeaderMap) -> Option<TypedServiceClient<IamApi>> {
    let mut client = TypedServiceClient::new(IamApi, iam_base_url()).ok()?;
    if let Some(token) = bearer_token(headers) {
        client.set_auth_token(token);
    }
    for name in ["x-tenant-id", "x-company-id"] {
        let value = headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(value) = value {
            client.add_header(name, value);
        }
    }
    Some(client)
}

/// `full_name` 优先，退回 `username`；解析不出 id 的条目直接跳过。
fn names_from_users(users: &[serde_json::Value]) -> HashMap<Uuid, String> {
    let mut names = HashMap::with_capacity(users.len());
    for user in users {
        let Some(id) = user
            .get("id")
            .and_then(serde_json::Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok())
        else {
            continue;
        };
        let display = ["full_name", "username"]
            .iter()
            .filter_map(|key| user.get(*key).and_then(serde_json::Value::as_str))
            .map(str::trim)
            .find(|value| !value.is_empty());
        if let Some(display) = display {
            names.insert(id, display.to_string());
        }
    }
    names
}

fn pick(names: &HashMap<Uuid, String>, wanted: &[Uuid]) -> HashMap<Uuid, String> {
    wanted
        .iter()
        .filter_map(|id| names.get(id).map(|name| (*id, name.clone())))
        .collect()
}

/// 批量解析用户显示名。**永不返回错误**：解析不到就是空表，由调用方回退显示 uuid。
pub async fn resolve_names(headers: &HeaderMap, ids: &[Uuid]) -> HashMap<Uuid, String> {
    let mut wanted: Vec<Uuid> = Vec::with_capacity(ids.len());
    for id in ids {
        if !wanted.contains(id) {
            wanted.push(*id);
        }
    }
    if wanted.is_empty() {
        return HashMap::new();
    }

    let cached = {
        let snapshot = cache().read().await;
        let fresh = snapshot
            .loaded_at
            .is_some_and(|loaded_at| loaded_at.elapsed() < CACHE_TTL);
        if fresh {
            let hit = pick(&snapshot.names, &wanted);
            if hit.len() == wanted.len() {
                return hit;
            }
            hit
        } else {
            HashMap::new()
        }
    };

    let Some(client) = build_client(headers) else {
        tracing::warn!("IAM 客户端构造失败，审批人姓名本次不解析");
        return cached;
    };
    let path = client.build_path(&format!("/users?page=1&page_size={USERS_PAGE_SIZE}"));
    match client.get_items::<serde_json::Value>(&path).await {
        Ok(users) => {
            let names = names_from_users(&users);
            let resolved = pick(&names, &wanted);
            {
                let mut snapshot = cache().write().await;
                snapshot.loaded_at = Some(Instant::now());
                snapshot.names = names;
            }
            resolved
        }
        Err(error) => {
            // 解析是展示增强，失败只降级不报错；保留已命中的部分，前端按 uuid 兜底。
            tracing::warn!(error = %error, "拉取 IAM 用户列表失败，审批人姓名本次不解析");
            cached
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn prefers_full_name_then_username() {
        let users = vec![
            serde_json::json!({"id": "11111111-1111-1111-1111-111111111111", "full_name": "张三", "username": "zhangsan"}),
            serde_json::json!({"id": "22222222-2222-2222-2222-222222222222", "full_name": "  ", "username": "lisi"}),
        ];
        let names = names_from_users(&users);
        assert_eq!(
            names.get(&Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap()),
            Some(&"张三".to_string())
        );
        assert_eq!(
            names.get(&Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap()),
            Some(&"lisi".to_string())
        );
    }

    #[test]
    fn skips_rows_without_usable_id_or_name() {
        let users = vec![
            serde_json::json!({"id": "not-a-uuid", "full_name": "张三"}),
            serde_json::json!({"id": "33333333-3333-3333-3333-333333333333"}),
            serde_json::json!({"username": "wangwu"}),
        ];
        assert!(names_from_users(&users).is_empty());
    }

    #[test]
    fn pick_keeps_only_requested_ids() {
        let mut names = HashMap::new();
        names.insert(
            Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap(),
            "张三".to_string(),
        );
        names.insert(
            Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap(),
            "李四".to_string(),
        );
        let wanted = [Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap()];
        let picked = pick(&names, &wanted);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked.values().next(), Some(&"李四".to_string()));
    }
}
