//! MES 模块设置的业务侧读取助手。
//!
//! 设置页（`/mes/setting/*`）写入 `mes.module_settings` 后，业务逻辑在这里按
//! category 读取并生效，保证页面上的控件是“真控件”，而不是只存不用的摆设。
//!
//! 读取失败（表不存在、RLS 未开、记录缺失）一律降级为“未配置”，调用方回落到
//! 代码内默认值，不能让设置表的问题阻断业务主流程。

use std::collections::HashMap;

use sqlx::{Executor, Postgres, Row};
use uuid::Uuid;

/// 读取某租户、某 category 的全部设置项。
///
/// 接受任意 `Executor`（请求级 RLS 事务、裸连接、连接池均可），
/// 调用方无需为读设置单独开事务。
pub async fn load<'e, E>(executor: E, tenant_id: Uuid, category: &str) -> HashMap<String, String>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query(
        "SELECT key, value FROM mes.module_settings WHERE tenant_id = $1 AND category = $2",
    )
    .bind(tenant_id)
    .bind(category)
    .fetch_all(executor)
    .await;

    match rows {
        Ok(rows) => rows
            .into_iter()
            .map(|r| (r.get::<String, _>("key"), r.get::<String, _>("value")))
            .collect(),
        Err(e) => {
            tracing::warn!(category, "读取 mes.module_settings 失败，按未配置处理: {e}");
            HashMap::new()
        }
    }
}

#[must_use]
pub fn get_bool(map: &HashMap<String, String>, key: &str) -> Option<bool> {
    map.get(key)
        .map(|v| matches!(v.trim(), "true" | "1" | "on" | "yes"))
}

#[must_use]
pub fn get_i64(map: &HashMap<String, String>, key: &str) -> Option<i64> {
    map.get(key).and_then(|v| v.trim().parse::<i64>().ok())
}

#[must_use]
pub fn get_f64(map: &HashMap<String, String>, key: &str) -> Option<f64> {
    map.get(key).and_then(|v| v.trim().parse::<f64>().ok())
}

/// 取字符串设置项；空串视为未配置。
#[must_use]
pub fn get_str<'a>(map: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    map.get(key).map(|v| v.trim()).filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scalar_values() {
        let mut m = HashMap::new();
        m.insert("a".to_string(), "true".to_string());
        m.insert("b".to_string(), "12".to_string());
        m.insert("c".to_string(), "1.5".to_string());
        m.insert("d".to_string(), "  ".to_string());
        assert_eq!(get_bool(&m, "a"), Some(true));
        assert_eq!(get_i64(&m, "b"), Some(12));
        assert_eq!(get_f64(&m, "c"), Some(1.5));
        assert_eq!(get_str(&m, "d"), None);
        assert_eq!(get_str(&m, "missing"), None);
    }
}
