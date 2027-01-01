//! MES 基础资料状态：`mes.workshops.status` / `mes.production_lines.status` /
//! `mes.shifts.status` 的唯一值源。
//!
//! 背景：这三列是 `varchar(32) DEFAULT 'active'`，而且**没有任何 CHECK 约束**——
//! `20261202000007_status_check_batch1.sql` 曾给它们套上「借用」的 9 值检查，
//! 随后 `20261202000009_revert_borrowed_status_checks.sql` 又全部 DROP 掉，
//! 也不存在 basics 专属的 status standard 迁移。结果是任意字符串都能写进去：
//! 写完列表按 `status = 'active'` 过滤就再也查不到，等于把行「写进黑洞」。
//!
//! 这里只在**写入**路径做严格校验；读取路径原样透传，历史脏值仍可正常展示、
//! 也仍可编辑其他字段（不带 `status` 就不会被拒）。
//!
//! `available` 不在集合内：那是 `mes.work_stations` 的历史种子态，
//! 工位专属（见 `work_station_status.rs`），基础资料四表没有这个取值。
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasicsStatus {
    /// 启用中（DB 默认值、创建态）
    Active,
    /// 已停用
    Inactive,
}

impl BasicsStatus {
    /// 基础资料 `status` 列允许的唯一集合
    pub const DB_VALUES: [&'static str; 2] = ["active", "inactive"];

    /// 创建时的初始态（与 DB 默认值一致）
    pub const DEFAULT: Self = Self::Active;

    /// 严格解析请求字符串；未知值返回 `None`（调用方据此返回 400）
    pub fn from_str_strict(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "inactive" => Some(Self::Inactive),
            _ => None,
        }
    }

    /// 写入列的唯一字符串形式
    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn db_values_round_trip() {
        for v in BasicsStatus::DB_VALUES {
            let parsed = BasicsStatus::from_str_strict(v).expect("DB_VALUES 必须可解析");
            assert_eq!(parsed.as_db_str(), v);
        }
    }

    #[test]
    fn unknown_values_are_rejected() {
        for bad in ["", " ", "enabled", "ACTIVE ", "available", "deleted", "1"] {
            if bad.trim().eq_ignore_ascii_case("active") {
                assert!(BasicsStatus::from_str_strict(bad).is_some());
                continue;
            }
            assert!(
                BasicsStatus::from_str_strict(bad).is_none(),
                "{bad:?} 不应被接受"
            );
        }
    }

    #[test]
    fn case_and_whitespace_normalized() {
        assert_eq!(
            BasicsStatus::from_str_strict("  ACTIVE "),
            Some(BasicsStatus::Active)
        );
        assert_eq!(
            BasicsStatus::from_str_strict("Inactive"),
            Some(BasicsStatus::Inactive)
        );
    }
}
