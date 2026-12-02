//! 日期入参兼容：前端日期控件只给 `YYYY-MM-DD`，而 DTO 里是 DateTime<Utc>，
//! serde 直接解析会报 `premature end of input`。这里同时接受 RFC3339 和纯日期。
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer};

pub fn deserialize<'de, D>(d: D) -> Result<Option<DateTime<Utc>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(d)?;
    match raw {
        None => Ok(None),
        Some(s) if s.trim().is_empty() => Ok(None),
        Some(s) => {
            if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
                return Ok(Some(dt.with_timezone(&Utc)));
            }
            if let Ok(day) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
                if let Some(naive) = day.and_hms_opt(0, 0, 0) {
                    return Ok(Some(DateTime::from_naive_utc_and_offset(naive, Utc)));
                }
            }
            Err(serde::de::Error::custom(format!("invalid datetime: {s}")))
        }
    }
}

/// 同 `deserialize`，但用于必填字段：缺失/空串直接报错。
pub fn deserialize_required<'de, D>(d: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    match deserialize(d)? {
        Some(dt) => Ok(dt),
        None => Err(serde::de::Error::custom("start_date is required")),
    }
}
