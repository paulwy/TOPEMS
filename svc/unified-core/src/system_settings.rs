//! 系统默认参数读取（P2 系统参数配置）
//!
//! 权威来源：`public.core_tenant_settings` 中的 `security.*` / `file.*` 键值对，
//! 由 `database/seeds/system_settings.sql` 为默认租户写入。
//!
//! 设计原则：
//! - 读取失败、表内无值、值无法解析，一律回退到本模块的代码默认值，
//!   保证接口与中间件不会因为配置缺失或库不可达而报错；
//! - 代码默认值与 seed 保持一致，二者是「同一定义的两种表述」，不允许分叉；
//! - 走 `scope_read_system()`（系统只读作用域）读取，避免 RLS 因缺少租户上下文而
//!   把默认租户的行挡掉。

use topems_shared_db::scope::Db;

/// 默认租户 ID，与 `database/seeds/system_settings.sql` 中的 tenant_id 一致。
pub const DEFAULT_TENANT_ID: &str = "00000000-0000-0000-0000-000000000001";

/// 密码最小长度（代码默认，与 seed `security.password_min_length` 一致）。
pub const DEFAULT_PASSWORD_MIN_LENGTH: u32 = 8;
/// 密码复杂度开关（代码默认，与 seed `security.password_require_complexity` 一致）。
pub const DEFAULT_PASSWORD_REQUIRE_COMPLEXITY: bool = true;
/// 会话超时分钟数（代码默认，与 seed `security.session_timeout_minutes`
/// 及 `SecuritySettings::default` 一致）。
pub const DEFAULT_SESSION_TIMEOUT_MINUTES: u32 = 60;
/// 上传大小上限 MB（代码默认，与 seed `file.upload_max_size_mb` 一致）。
pub const DEFAULT_UPLOAD_MAX_SIZE_MB: u64 = 50;

// 编译期锁定默认值与 seed 契约一致，防止两处定义分叉。
const _: () = {
    assert!(DEFAULT_PASSWORD_MIN_LENGTH == 8);
    assert!(DEFAULT_PASSWORD_REQUIRE_COMPLEXITY);
    assert!(DEFAULT_SESSION_TIMEOUT_MINUTES == 60);
    assert!(DEFAULT_UPLOAD_MAX_SIZE_MB == 50);
};

/// 读取单个系统参数的原始字符串值。
///
/// 库不可达、行不存在或值为 NULL 时返回 `None`，由调用方决定回退值。
/// 读取失败会打 warn 日志（不静默吞错），再回退——参数缺失不应让接口 500。
pub async fn get_raw(db: &Db, key: &str) -> Option<String> {
    let mut scope = match db.scope_read_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(setting_key = key, error = %e, "[settings] 打开系统只读作用域失败，回退代码默认值");
            return None;
        }
    };
    match sqlx::query_scalar::<_, Option<String>>(
        "SELECT setting_value FROM public.core_tenant_settings \
         WHERE tenant_id = $1::uuid AND setting_key = $2 AND deleted_at IS NULL",
    )
    .bind(DEFAULT_TENANT_ID)
    .bind(key)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row.flatten(),
        Err(e) => {
            tracing::warn!(setting_key = key, error = %e, "[settings] 读取 core_tenant_settings 失败，回退代码默认值");
            None
        }
    }
}

/// 读取 u32 参数，缺失或无法解析时回退 `fallback`。
pub async fn get_u32(db: &Db, key: &str, fallback: u32) -> u32 {
    get_raw(db, key)
        .await
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(fallback)
}

/// 读取 u64 参数，缺失或无法解析时回退 `fallback`。
pub async fn get_u64(db: &Db, key: &str, fallback: u64) -> u64 {
    get_raw(db, key)
        .await
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(fallback)
}

/// 读取布尔参数，接受 `true/false`、`1/0`、`on/off`，缺失时回退 `fallback`。
pub async fn get_bool(db: &Db, key: &str, fallback: bool) -> bool {
    match get_raw(db, key).await.as_deref().map(str::trim) {
        Some("true") | Some("1") | Some("on") => true,
        Some("false") | Some("0") | Some("off") => false,
        _ => fallback,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// 代码默认值必须与 seed 中的取值一致，防止两处定义分叉。
    /// 数值常量由模块顶部的 `const _` 编译期断言校验，这里只锁其余契约。
    #[test]
    fn defaults_match_seed_contract() {
        assert_eq!(DEFAULT_PASSWORD_MIN_LENGTH, 8u32);
        assert_eq!(DEFAULT_SESSION_TIMEOUT_MINUTES, 60u32);
        assert_eq!(DEFAULT_UPLOAD_MAX_SIZE_MB, 50u64);
        assert_eq!(DEFAULT_TENANT_ID, "00000000-0000-0000-0000-000000000001");
    }
}
