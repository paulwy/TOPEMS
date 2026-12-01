//! 计数与比率类数值转换的唯一出口。
//!
//! `svc/scm/Cargo.toml` 把 `cast_precision_loss` / `cast_possible_truncation` /
//! `cast_possible_wrap` / `cast_sign_loss` / `as_conversions` 五条设成 `deny`
//! （workspace 级是 `allow`），意图是禁掉随手 `as`。这个约束值得保留——但它让
//! 「列表长度转 i64」「业务计数转 f64」这类确定安全的转换也得逐处写豁免，
//! 噪音反而会盖住真正可疑的转换。
//!
//! 处理方式：把这几类安全转换收敛成有名字的函数，豁免只出现在本文件，
//! 调用点保持 lint 干净；新代码若仍直接写 `as` 会被 `deny` 拦住。

/// 列表长度 → `i64`（写入响应体的计数）。
///
/// 受内存约束，实际长度不可能超过 `i64::MAX`；真溢出则饱和而非回绕。
pub fn count_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// 计数类 `i64` → `usize`（例如拿库里的计数当切片上限）。
///
/// 负数一律按 0 处理：调用方要么已 clamp，要么语义上「没有」。
pub fn count_usize(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// 天数类 `i64` → `i32`（库字段是 `integer`）。超出 `i32` 值域时饱和。
pub fn days_i32(n: i64) -> i32 {
    i32::try_from(n).unwrap_or(if n < 0 { i32::MIN } else { i32::MAX })
}

/// 分页参数 `i64` → `usize`（`truncate` / `take` 的上限）。
///
/// 与 [`count_usize`] 同义但语义更窄，单独命名便于审阅分页路径。
pub fn limit_usize(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// 业务计数 → `f64`，用于比率计算。
///
/// 天数、次数、条数这些值远小于 `2^53`，转 `f64` 精度无损；
/// 这里豁免 `cast_precision_loss` 与 `as_conversions` 两条例外。
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
pub fn ratio_i64(n: i64) -> f64 {
    n as f64
}

/// 列表长度 → `f64`，用于「求和 / 条数」这类平均计算，理由同 [`ratio_i64`]。
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
pub fn ratio_usize(n: usize) -> f64 {
    n as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_saturates_instead_of_wrapping() {
        assert_eq!(count_i64(0), 0);
        assert_eq!(count_i64(42), 42);
        assert_eq!(count_usize(-1), 0);
        assert_eq!(count_usize(7), 7);
    }

    #[test]
    fn limit_treats_negative_as_zero() {
        assert_eq!(limit_usize(-5), 0);
        assert_eq!(limit_usize(100), 100);
    }

    #[test]
    fn ratio_matches_integer_value() {
        assert!((ratio_i64(3) - 3.0).abs() < f64::EPSILON);
        assert!((ratio_usize(4) - 4.0).abs() < f64::EPSILON);
    }
}
