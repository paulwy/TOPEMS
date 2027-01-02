//! IM 房间频道订阅鉴权（D3/W4-IM 路径 A）。
//!
//! 订阅 `im:room:{uuid}` 前，网关回调 communication 内部端点校验当前用户是否为房间成员；
//! 校验结果按短 TTL 缓存。非成员 / 回调故障 / 未配置一律保守拒订（不放行）。
//!
//! 校验来源抽象为 [`ImAccessChecker`]，生产用 [`HttpImAccessChecker`]（HTTP 回调），
//! 单测可注入脚本化 stub；[`CachedImAccessChecker`] 负责短 TTL 缓存与过期收敛。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use tokio::sync::RwLock;
use uuid::Uuid;

/// 鉴权结果短缓存 TTL（成员关系短周期内不变；过期后回源校验）。
pub const IM_ACCESS_CACHE_TTL: Duration = Duration::from_secs(60);

/// 房间成员身份校验抽象。
#[async_trait]
pub trait ImAccessChecker: Send + Sync {
    /// 返回 `true` 表示该用户是房间成员、允许订阅；`false` 拒订（含故障保守拒绝）。
    async fn check(&self, tenant: Uuid, room_id: Uuid, user_id: &str) -> bool;
}

/// 内部端点响应体（只取成员标识，不透传成员名单 / 角色以外字段）。
///
/// 兼容两种返回：内部端点直出裸体 `{ "member": bool }`，或走统一 REST 信封
/// `{ "data": { "member": bool } }`；成员标识优先取顶层，回落 `data.member`。
#[derive(Debug, Deserialize)]
struct AccessResponse {
    member: Option<bool>,
    data: Option<AccessData>,
}

#[derive(Debug, Deserialize)]
struct AccessData {
    member: Option<bool>,
}

/// 生产实现：HTTP 回调 communication 内部访问校验端点。
///
/// 寻址与密钥均来自环境变量（对齐 integration 内部回调样板）：
/// - `COMMUNICATION_SERVICE_URL`：communication 基址，回落 `http://localhost:8084`；
/// - `INTERNAL_API_TOKEN`：内部共享密钥（fail-closed，缺失即拒）。
pub struct HttpImAccessChecker {
    http: Client,
    base_url: String,
    token: Option<String>,
}

impl HttpImAccessChecker {
    pub fn from_env() -> Self {
        let base_url = std::env::var("COMMUNICATION_SERVICE_URL")
            .unwrap_or_else(|_| "http://localhost:8084".to_string());
        let token = std::env::var("INTERNAL_API_TOKEN")
            .ok()
            .filter(|s| !s.is_empty());
        Self {
            http: topems_shared_core::shared_http_client(),
            base_url,
            token,
        }
    }
}

#[async_trait]
impl ImAccessChecker for HttpImAccessChecker {
    async fn check(&self, tenant: Uuid, room_id: Uuid, user_id: &str) -> bool {
        let Some(token) = self.token.as_ref() else {
            return false;
        };
        let url = format!(
            "{}/api/internal/im/rooms/{}/access",
            self.base_url.trim_end_matches('/'),
            room_id
        );

        let resp = match self
            .http
            .get(&url)
            .query(&[("user_id", user_id)])
            .header("X-Internal-Token", token)
            .header("X-Tenant-ID", tenant.to_string())
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(e) => {
                tracing::warn!("IM 房间成员校验请求失败: {}", e);
                return false;
            }
        };

        if !resp.status().is_success() {
            tracing::warn!(
                room_id = %room_id,
                status = resp.status().as_u16(),
                "IM 房间成员校验端点返回非成功状态，保守拒订"
            );
            return false;
        }

        match resp.json::<AccessResponse>().await {
            Ok(body) => body
                .member
                .or_else(|| body.data.and_then(|d| d.member))
                .unwrap_or(false),
            Err(e) => {
                tracing::warn!("IM 房间成员校验响应解析失败: {}", e);
                false
            }
        }
    }
}

struct CacheEntry {
    allowed: bool,
    expires_at: Instant,
}

/// 缓存条目上限：每个 (tenant, room, user) 一条，长期运行下不能无界增长。
pub const IM_ACCESS_CACHE_MAX_ENTRIES: usize = 8192;

/// 短 TTL 缓存包装：委托内层 checker 回源，命中未过期直接复用。
///
/// 容量治理：条目数达上限时先清理过期项，仍超则整体清空（全部回源，保守而非放行）。
pub struct CachedImAccessChecker {
    inner: Arc<dyn ImAccessChecker>,
    ttl: Duration,
    max_entries: usize,
    cache: RwLock<HashMap<(Uuid, Uuid, String), CacheEntry>>,
}

impl CachedImAccessChecker {
    pub fn new(inner: Arc<dyn ImAccessChecker>, ttl: Duration) -> Arc<Self> {
        Self::with_capacity(inner, ttl, IM_ACCESS_CACHE_MAX_ENTRIES)
    }

    /// 带容量上限构造（上限至少为 1）。
    pub fn with_capacity(
        inner: Arc<dyn ImAccessChecker>,
        ttl: Duration,
        max_entries: usize,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner,
            ttl,
            max_entries: max_entries.max(1),
            cache: RwLock::new(HashMap::new()),
        })
    }

    /// 默认 TTL 构造（生产装配用）。
    pub fn default_cached(inner: Arc<dyn ImAccessChecker>) -> Arc<Self> {
        Self::new(inner, IM_ACCESS_CACHE_TTL)
    }
}

#[async_trait]
impl ImAccessChecker for CachedImAccessChecker {
    async fn check(&self, tenant: Uuid, room_id: Uuid, user_id: &str) -> bool {
        let key = (tenant, room_id, user_id.to_string());

        if let Some(entry) = self.cache.read().await.get(&key) {
            if entry.expires_at > Instant::now() {
                return entry.allowed;
            }
        }

        let allowed = self.inner.check(tenant, room_id, user_id).await;
        let now = Instant::now();
        let mut cache = self.cache.write().await;
        if cache.len() >= self.max_entries {
            cache.retain(|_, entry| entry.expires_at > now);
            if cache.len() >= self.max_entries {
                tracing::debug!(
                    entries = cache.len(),
                    "IM 房间成员缓存触顶且无可清理项，整体清空后回源"
                );
                cache.clear();
            }
        }
        cache.insert(
            key,
            CacheEntry {
                allowed,
                expires_at: now + self.ttl,
            },
        );
        drop(cache);
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// 脚本化 stub：按预置结果返回，记录回源次数用于校验缓存命中。
    struct StubChecker {
        allowed: bool,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ImAccessChecker for StubChecker {
        async fn check(&self, _tenant: Uuid, _room_id: Uuid, _user_id: &str) -> bool {
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.allowed
        }
    }

    const TENANT: Uuid = Uuid::nil();
    const ROOM: Uuid = Uuid::nil();

    #[tokio::test]
    async fn cache_hit_does_not_requery_within_ttl() {
        let calls = Arc::new(AtomicUsize::new(0));
        let stub = Arc::new(StubChecker {
            allowed: true,
            calls: calls.clone(),
        });
        let cached = CachedImAccessChecker::new(stub, Duration::from_secs(60));

        assert!(cached.check(TENANT, ROOM, "u1").await);
        assert!(cached.check(TENANT, ROOM, "u1").await);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn cache_expires_and_requeries() {
        let calls = Arc::new(AtomicUsize::new(0));
        let stub = Arc::new(StubChecker {
            allowed: false,
            calls: calls.clone(),
        });
        // TTL 极短，首次写入后立即过期。
        let cached = CachedImAccessChecker::new(stub, Duration::from_millis(1));
        let _ = cached.check(TENANT, ROOM, "u1").await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        let _ = cached.check(TENANT, ROOM, "u1").await;
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn different_user_is_not_shared_cache_key() {
        let calls = Arc::new(AtomicUsize::new(0));
        let stub = Arc::new(StubChecker {
            allowed: true,
            calls: calls.clone(),
        });
        let cached = CachedImAccessChecker::new(stub, Duration::from_secs(60));
        let _ = cached.check(TENANT, ROOM, "u1").await;
        let _ = cached.check(TENANT, ROOM, "u2").await;
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn cache_is_bounded_when_full() {
        let calls = Arc::new(AtomicUsize::new(0));
        let stub = Arc::new(StubChecker {
            allowed: true,
            calls: calls.clone(),
        });
        let cached = CachedImAccessChecker::with_capacity(stub, Duration::from_secs(60), 2);
        let _ = cached.check(TENANT, ROOM, "u1").await;
        let _ = cached.check(TENANT, ROOM, "u2").await;
        // 触顶且无过期项 → 清空后写入，条数不超过上限
        let _ = cached.check(TENANT, ROOM, "u3").await;
        assert!(cached.cache.read().await.len() <= 2);
        // 清空后 u1 需重新回源
        let before = calls.load(Ordering::Relaxed);
        let _ = cached.check(TENANT, ROOM, "u1").await;
        assert!(calls.load(Ordering::Relaxed) > before);
    }
}
