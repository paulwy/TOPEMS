//! 金额字段的入参反序列化助手。
//!
//! 契约依据 `docs/developer/standards/money-type-convention.md` §3.3：金额入参
//! **number / 字符串双收**，出参统一序列化为字符串。老客户端发 `1200`、新客户端发
//! `"1200.00"` 都必须解成同一个 `Decimal`，否则改造金额类型会等于给客户端发破坏性变更。
//!
//! 字符串走 `Decimal::from_str`（必要时再试科学计数法）；number 先取其十进制字面
//! （`serde_json::Number::to_string`），再按字符串解析 —— 全程不经过 `f64`，避免
//! 二进制浮点把 `0.1` 变成 `0.1000000000000000055511151231257827`。

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use std::str::FromStr;

pub(crate) fn parse_decimal(raw: &str) -> Result<Decimal, String> {
    let s = raw.trim();
    Decimal::from_str(s)
        .or_else(|_| Decimal::from_scientific(s))
        .map_err(|e| format!("金额字段不是合法数字「{raw}」：{e}"))
}

/// `Option<Decimal>` 字段用：`null` / 缺省 / 空串 → `None`，number 与字符串都收。
pub fn deserialize_option<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    match raw {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => {
            if s.trim().is_empty() {
                return Ok(None);
            }
            parse_decimal(&s).map(Some).map_err(D::Error::custom)
        }
        Some(serde_json::Value::Number(n)) => parse_decimal(&n.to_string())
            .map(Some)
            .map_err(D::Error::custom),
        Some(other) => Err(D::Error::custom(format!(
            "金额字段必须是数字或数字字符串，收到 {other}"
        ))),
    }
}

/// `Decimal` 必填字段用：number 与字符串都收，`null` / 缺省 → 报错（不是可空字段）。
pub fn deserialize_required<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;
    let raw = serde_json::Value::deserialize(deserializer)?;
    match raw {
        serde_json::Value::String(s) => parse_decimal(&s).map_err(D::Error::custom),
        serde_json::Value::Number(n) => parse_decimal(&n.to_string()).map_err(D::Error::custom),
        serde_json::Value::Null => Err(D::Error::custom("金额字段不能为 null")),
        other => Err(D::Error::custom(format!(
            "金额字段必须是数字或数字字符串，收到 {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Holder {
        #[serde(default, deserialize_with = "deserialize_option")]
        amount: Option<Decimal>,
    }

    #[test]
    fn accepts_number_and_string_and_null() {
        let a: Holder = serde_json::from_str(r#"{"amount": 1200}"#).unwrap();
        assert_eq!(a.amount, Some(Decimal::from(1200)));
        let b: Holder = serde_json::from_str(r#"{"amount": "1200.50"}"#).unwrap();
        assert_eq!(b.amount, Some(Decimal::from_str("1200.50").unwrap()));
        let c: Holder = serde_json::from_str(r#"{"amount": null}"#).unwrap();
        assert_eq!(c.amount, None);
        let d: Holder = serde_json::from_str("{}").unwrap();
        assert_eq!(d.amount, None);
        let e: Holder = serde_json::from_str(r#"{"amount": "  "}"#).unwrap();
        assert_eq!(e.amount, None);
    }

    #[test]
    fn number_keeps_decimal_literal_not_binary_float() {
        // 0.1 若过一遍 f64 会变成 0.1000000000000000055511151231257827
        let h: Holder = serde_json::from_str(r#"{"amount": 0.1}"#).unwrap();
        assert_eq!(h.amount, Some(Decimal::from_str("0.1").unwrap()));
    }

    #[test]
    fn rejects_non_numeric() {
        assert!(serde_json::from_str::<Holder>(r#"{"amount": "abc"}"#).is_err());
        assert!(serde_json::from_str::<Holder>(r#"{"amount": true}"#).is_err());
    }
}
