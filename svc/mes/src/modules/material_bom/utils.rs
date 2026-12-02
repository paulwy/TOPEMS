use chrono::{DateTime, Utc};

pub(crate) fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    dt.unwrap_or_else(Utc::now)
}

pub(crate) fn opt_naive_to_utc(dt: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
    dt
}

pub(crate) fn datetime_to_string(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.to_rfc3339()).unwrap_or_default()
}

pub(crate) fn opt_datetime_to_string(dt: Option<DateTime<Utc>>) -> Option<String> {
    dt.map(|d| d.to_rfc3339())
}

/// 按 BOM 版本策略推导下一个版本号。
///
/// - `sequential`：取现有版本整数部分最大值 +1，输出 `"{n}.0"`；
/// - `major_minor`：取现有 (主,次) 最大值，次版本 +1；
/// - 没有任何可解析版本时从 `1.0` 起。
pub(crate) fn next_bom_version(existing: &[String], scheme: &str) -> String {
    let mut max_major: u32 = 0;
    let mut max_pair: (u32, u32) = (0, 0);
    for raw in existing {
        let (major, minor) = parse_version(raw);
        max_major = max_major.max(major);
        max_pair = max_pair.max((major, minor));
    }
    match scheme {
        "major_minor" => {
            if max_pair == (0, 0) {
                "1.0".to_string()
            } else {
                format!("{}.{}", max_pair.0, max_pair.1 + 1)
            }
        }
        _ => {
            if max_major == 0 {
                "1.0".to_string()
            } else {
                format!("{}.0", max_major + 1)
            }
        }
    }
}

fn parse_version(raw: &str) -> (u32, u32) {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('.');
    let major = parts
        .next()
        .and_then(|p| p.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|p| p.trim().parse::<u32>().ok())
        .unwrap_or(0);
    (major, minor)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone, Timelike};
    use sqlx::types::BigDecimal;
    use topems_shared_db::decimal::big_decimal_to_f64;

    #[test]
    fn next_version_sequential() {
        assert_eq!(next_bom_version(&[], "sequential"), "1.0");
        assert_eq!(
            next_bom_version(&["1.0".into(), "3.0".into()], "sequential"),
            "4.0"
        );
    }

    #[test]
    fn next_version_major_minor() {
        assert_eq!(next_bom_version(&[], "major_minor"), "1.0");
        assert_eq!(
            next_bom_version(&["1.0".into(), "1.2".into()], "major_minor"),
            "1.3"
        );
    }

    #[test]
    fn naive_to_utc_some_keeps_value() {
        let dt = Utc.with_ymd_and_hms(2024, 7, 1, 9, 45, 0).unwrap();
        let utc = naive_to_utc(Some(dt));
        assert_eq!(utc.date_naive(), dt.date_naive());
        assert_eq!(utc.time(), dt.time());
    }

    #[test]
    fn naive_to_utc_none_uses_now() {
        let before = Utc::now();
        let out = naive_to_utc(None);
        let after = Utc::now();
        assert!(out >= before && out <= after);
    }

    #[test]
    fn opt_naive_to_utc_some() {
        let dt = Utc.with_ymd_and_hms(2024, 2, 28, 23, 59, 59).unwrap();
        let r = opt_naive_to_utc(Some(dt)).unwrap();
        assert_eq!(r.year(), 2024);
        assert_eq!(r.month(), 2);
        assert_eq!(r.day(), 28);
        assert_eq!(r.hour(), 23);
        assert_eq!(r.second(), 59);
    }

    #[test]
    fn opt_naive_to_utc_none() {
        assert!(opt_naive_to_utc(None).is_none());
    }

    #[test]
    fn datetime_to_string_some_rfc3339() {
        let dt = Utc.with_ymd_and_hms(2024, 3, 1, 0, 0, 0).unwrap();
        let s = datetime_to_string(Some(dt));
        assert!(s.starts_with("2024-03-01T00:00:00"), "got {}", s);
    }

    #[test]
    fn datetime_to_string_none_valid() {
        let s = datetime_to_string(None);
        assert!(s.is_empty());
    }

    #[test]
    fn opt_datetime_to_string_some() {
        let dt = Utc.with_ymd_and_hms(2024, 6, 15, 12, 0, 0).unwrap();
        let r = opt_datetime_to_string(Some(dt));
        assert!(r.is_some());
        assert!(r.unwrap().starts_with("2024-06-15T12:00:00"));
    }

    #[test]
    fn opt_datetime_to_string_none() {
        assert!(opt_datetime_to_string(None).is_none());
    }

    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "1.25".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), 1.25);
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64(None), 0.0);
    }

    #[test]
    fn big_decimal_to_f64_negative() {
        let bd: BigDecimal = "-7.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), -7.5);
    }

    // ---- 边界补充 ----
    #[test]
    fn bom_big_decimal_large_value() {
        let bd: BigDecimal = "1234567.89".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), 1234567.89);
    }

    #[test]
    fn bom_naive_to_utc_year_boundary() {
        let dt = Utc.with_ymd_and_hms(2023, 12, 31, 23, 59, 59).unwrap();
        let utc = naive_to_utc(Some(dt));
        assert_eq!(utc.date_naive(), dt.date_naive());
    }

    #[test]
    fn bom_opt_naive_to_utc_midnight() {
        let dt = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();
        let r = opt_naive_to_utc(Some(dt)).unwrap();
        assert_eq!(r.year(), 2024);
        assert_eq!(r.hour(), 0);
    }
}
