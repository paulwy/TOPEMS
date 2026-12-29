//! 智能补货状态：`wms.replenishment_suggestions.status`、
//! `wms.replenishment_orders.status` 与 `wms.replenishment_order_items.status` 的唯一值源。
//!
//! 建议：系统计算生成 `active`，确认后 `confirmed`；`draft` 仅用于历史草稿清理与统计。
//! 订单：`pending` → `confirmed` → `completed`。
//! 明细：随订单动作推进，`pending` → `confirmed` → `completed`。
//! 注意：B37 之前订单创建写 `active`，但确认谓词只认 `pending`，创建出来的订单永远无法确认。
//!
//! 两套口径必须一起看：
//! - `DB_VALUES` / `from_db_str`：库里**允许写入**的集合（写路径、筛选校验）；
//! - `confirm_from()` / `complete_from()`：SQL 谓词允许的**起始态**集合，比 `DB_VALUES` 宽，
//!   因为要兼容历史行（订单的 `active`、明细漏跑确认步骤留下的 `pending`）。
//! 下面的回归测试把「起始态集合」与「迁移矩阵」钉在一起，避免以后一边改另一边忘。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplenishmentSuggestionStatus {
    /// 历史草稿（补货计算会清理）
    Draft,
    /// 系统生成的待确认建议
    Active,
    /// 已确认
    Confirmed,
}

impl ReplenishmentSuggestionStatus {
    /// `wms.replenishment_suggestions.status` 允许的唯一集合
    pub const DB_VALUES: [&'static str; 3] = ["draft", "active", "confirmed"];

    /// 补货计算生成的初始态
    pub const DEFAULT: Self = Self::Active;

    /// 确认允许的起始状态：系统生成或历史草稿
    pub fn confirm_from() -> &'static [&'static str] {
        &["active", "draft"]
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "active" => Some(Self::Active),
            "confirmed" => Some(Self::Confirmed),
            _ => None,
        }
    }

    /// 该字符串是否属于本列允许的取值集合（用于筛选参数校验）。
    pub fn accepts_db_value(s: &str) -> bool {
        Self::from_db_str(s).is_some()
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Confirmed => "confirmed",
        }
    }

    /// 建议状态迁移矩阵：`draft / active` 可确认，`confirmed` 为终态。
    pub fn can_transition_to(&self, target: Self) -> Result<(), String> {
        if *self == target {
            return Ok(());
        }
        let allowed = match self {
            Self::Draft | Self::Active => target == Self::Confirmed,
            Self::Confirmed => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "补货建议状态不允许从 {} 流转到 {}",
                self.as_db_str(),
                target.as_db_str()
            ))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplenishmentOrderStatus {
    /// 已创建待确认
    Pending,
    /// 已确认
    Confirmed,
    /// 已完成
    Completed,
}

impl ReplenishmentOrderStatus {
    /// `wms.replenishment_orders.status` 允许的唯一集合
    pub const DB_VALUES: [&'static str; 3] = ["pending", "confirmed", "completed"];

    /// 只读兼容的历史值：B37 之前创建订单写 `active`，语义等于 `pending`。
    /// 这些值不允许再写入，但读取/筛选/确认谓词必须认。
    pub const LEGACY_READ_VALUES: [&'static str; 1] = ["active"];

    /// 创建订单的初始态（与确认谓词一致）
    pub const DEFAULT: Self = Self::Pending;

    /// 确认允许的起始状态：`pending`，以及 B117 之前创建时误写的历史 `active`
    pub fn confirm_from() -> &'static [&'static str] {
        &["pending", "active"]
    }

    /// 完成允许的起始状态
    pub fn complete_from() -> &'static [&'static str] {
        &["confirmed"]
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "confirmed" => Some(Self::Confirmed),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }

    /// 只读兼容：B37 之前创建订单写 `active`，语义等于待确认 `pending`。
    pub fn from_read_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Pending),
            other => Self::from_db_str(other),
        }
    }

    /// 该字符串是否可被读路径接受（`DB_VALUES` ∪ `LEGACY_READ_VALUES`）。
    pub fn accepts_read_value(s: &str) -> bool {
        Self::from_read_str(s).is_some()
    }

    /// 该字符串是否属于本列允许**写入**的集合（`active` 不在其中）。
    pub fn accepts_db_value(s: &str) -> bool {
        Self::from_db_str(s).is_some()
    }

    /// 终态判定：`completed` 之后不允许任何外发动作。
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed)
    }

    /// 主状态迁移矩阵；同态回写视为幂等更新，`completed` 为终态。
    pub fn can_transition_to(&self, target: Self) -> Result<(), String> {
        if *self == target {
            return Ok(());
        }
        let allowed = match self {
            Self::Pending => target == Self::Confirmed,
            Self::Confirmed => target == Self::Completed,
            Self::Completed => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "补货订单状态不允许从 {} 流转到 {}",
                self.as_db_str(),
                target.as_db_str()
            ))
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Completed => "completed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplenishmentOrderItemStatus {
    /// 待随订单确认
    Pending,
    /// 订单已确认，明细待执行
    Confirmed,
    /// 订单已完成
    Completed,
}

impl ReplenishmentOrderItemStatus {
    /// `wms.replenishment_order_items.status` 允许的唯一集合
    pub const DB_VALUES: [&'static str; 3] = ["pending", "confirmed", "completed"];

    /// 创建补货明细的初始态
    pub const DEFAULT: Self = Self::Pending;

    /// 订单确认时可推进的明细起始状态
    pub fn confirm_from() -> &'static [&'static str] {
        &["pending"]
    }

    /// 订单完成时可推进的明细起始状态（兼容确认动作缺席的历史行）
    pub fn complete_from() -> &'static [&'static str] {
        &["pending", "confirmed"]
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "confirmed" => Some(Self::Confirmed),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Completed => "completed",
        }
    }

    /// 明细状态迁移矩阵；同态回写视为幂等，`completed` 为终态。
    ///
    /// `pending → completed` 是**允许**的：`complete_from()` 一直把 `pending` 当作合法起始态
    /// （订单确认动作缺席的历史行，例如确认事务里明细 UPDATE 未命中的行），
    /// 原矩阵却把这一步判成非法 —— 两套口径自相矛盾。以 SQL 谓词为准，矩阵对齐。
    pub fn can_transition_to(&self, target: Self) -> Result<(), String> {
        if *self == target {
            return Ok(());
        }
        let allowed = match self {
            Self::Pending => matches!(target, Self::Confirmed | Self::Completed),
            Self::Confirmed => target == Self::Completed,
            Self::Completed => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "补货明细状态不允许从 {} 流转到 {}",
                self.as_db_str(),
                target.as_db_str()
            ))
        }
    }

    /// 该字符串是否属于本列允许的取值集合（用于筛选参数校验）。
    pub fn accepts_db_value(s: &str) -> bool {
        Self::from_db_str(s).is_some()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_status_roundtrip() {
        for s in ReplenishmentSuggestionStatus::DB_VALUES {
            assert_eq!(
                ReplenishmentSuggestionStatus::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
        }
        assert_eq!(ReplenishmentSuggestionStatus::from_db_str("pending"), None);
        assert_eq!(ReplenishmentSuggestionStatus::DEFAULT.as_db_str(), "active");
    }

    #[test]
    fn suggestion_status_transition_matrix() {
        assert!(ReplenishmentSuggestionStatus::Active
            .can_transition_to(ReplenishmentSuggestionStatus::Confirmed)
            .is_ok());
        assert!(ReplenishmentSuggestionStatus::Draft
            .can_transition_to(ReplenishmentSuggestionStatus::Confirmed)
            .is_ok());
        assert!(ReplenishmentSuggestionStatus::Confirmed
            .can_transition_to(ReplenishmentSuggestionStatus::Active)
            .is_err());
        assert!(ReplenishmentSuggestionStatus::Active
            .can_transition_to(ReplenishmentSuggestionStatus::Active)
            .is_ok());
    }

    #[test]
    fn order_status_roundtrip() {
        for s in ReplenishmentOrderStatus::DB_VALUES {
            assert_eq!(
                ReplenishmentOrderStatus::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
        }
        assert_eq!(ReplenishmentOrderStatus::from_db_str("active"), None);
        assert_eq!(
            ReplenishmentOrderStatus::from_read_str("active").map(|v| v.as_db_str()),
            Some("pending")
        );
        assert_eq!(ReplenishmentOrderStatus::DEFAULT.as_db_str(), "pending");
    }

    #[test]
    fn order_status_transition_matrix() {
        assert!(ReplenishmentOrderStatus::Pending
            .can_transition_to(ReplenishmentOrderStatus::Confirmed)
            .is_ok());
        assert!(ReplenishmentOrderStatus::Confirmed
            .can_transition_to(ReplenishmentOrderStatus::Completed)
            .is_ok());
        assert!(ReplenishmentOrderStatus::Pending
            .can_transition_to(ReplenishmentOrderStatus::Completed)
            .is_err());
        assert!(ReplenishmentOrderStatus::Completed
            .can_transition_to(ReplenishmentOrderStatus::Pending)
            .is_err());
        assert!(ReplenishmentOrderStatus::Pending
            .can_transition_to(ReplenishmentOrderStatus::Pending)
            .is_ok());
    }

    #[test]
    fn order_item_status_roundtrip_and_matrix() {
        for s in ReplenishmentOrderItemStatus::DB_VALUES {
            assert_eq!(
                ReplenishmentOrderItemStatus::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
            assert!(ReplenishmentOrderItemStatus::accepts_db_value(s));
        }
        assert!(!ReplenishmentOrderItemStatus::accepts_db_value("bogus"));
        assert_eq!(ReplenishmentOrderItemStatus::DEFAULT.as_db_str(), "pending");
        assert!(ReplenishmentOrderItemStatus::Pending
            .can_transition_to(ReplenishmentOrderItemStatus::Confirmed)
            .is_ok());
        assert!(ReplenishmentOrderItemStatus::Confirmed
            .can_transition_to(ReplenishmentOrderItemStatus::Completed)
            .is_ok());
        // complete_from() 认 pending，矩阵必须同步认（否则两套口径互相打脸）
        assert!(ReplenishmentOrderItemStatus::Pending
            .can_transition_to(ReplenishmentOrderItemStatus::Completed)
            .is_ok());
        assert!(ReplenishmentOrderItemStatus::Completed
            .can_transition_to(ReplenishmentOrderItemStatus::Confirmed)
            .is_err());
        assert!(ReplenishmentOrderItemStatus::Completed
            .can_transition_to(ReplenishmentOrderItemStatus::Pending)
            .is_err());
    }

    /// 起始态集合必须与迁移矩阵一致：`*_from()` 里每个值都能解析成枚举，且该枚举
    /// 到目标态的迁移是 Ok。
    #[test]
    fn start_sets_agree_with_transition_matrix() {
        for raw in ReplenishmentSuggestionStatus::confirm_from() {
            let from = ReplenishmentSuggestionStatus::from_db_str(raw)
                .unwrap_or_else(|| panic!("建议确认起始态 {raw} 不在 DB_VALUES 内"));
            assert!(
                from.can_transition_to(ReplenishmentSuggestionStatus::Confirmed)
                    .is_ok(),
                "建议起始态 {raw} 无法迁移到 confirmed"
            );
        }

        for raw in ReplenishmentOrderStatus::confirm_from() {
            let from = ReplenishmentOrderStatus::from_read_str(raw)
                .unwrap_or_else(|| panic!("订单确认起始态 {raw} 无法解析"));
            assert!(
                from.can_transition_to(ReplenishmentOrderStatus::Confirmed)
                    .is_ok(),
                "订单起始态 {raw} 无法迁移到 confirmed"
            );
        }
        for raw in ReplenishmentOrderStatus::complete_from() {
            let from = ReplenishmentOrderStatus::from_read_str(raw)
                .unwrap_or_else(|| panic!("订单完成起始态 {raw} 无法解析"));
            assert!(
                from.can_transition_to(ReplenishmentOrderStatus::Completed)
                    .is_ok(),
                "订单起始态 {raw} 无法迁移到 completed"
            );
        }
        for raw in ReplenishmentOrderItemStatus::confirm_from() {
            let from = ReplenishmentOrderItemStatus::from_db_str(raw)
                .unwrap_or_else(|| panic!("明细确认起始态 {raw} 不在 DB_VALUES 内"));
            assert!(
                from.can_transition_to(ReplenishmentOrderItemStatus::Confirmed)
                    .is_ok(),
                "明细起始态 {raw} 无法迁移到 confirmed"
            );
        }
        for raw in ReplenishmentOrderItemStatus::complete_from() {
            let from = ReplenishmentOrderItemStatus::from_db_str(raw)
                .unwrap_or_else(|| panic!("明细完成起始态 {raw} 不在 DB_VALUES 内"));
            assert!(
                from.can_transition_to(ReplenishmentOrderItemStatus::Completed)
                    .is_ok(),
                "明细起始态 {raw} 无法迁移到 completed"
            );
        }
    }

    /// 历史 `active` 只能读、不能再写；读路径与写路径的集合不能混用。
    #[test]
    fn legacy_active_is_read_only() {
        assert!(ReplenishmentOrderStatus::accepts_read_value("active"));
        assert!(ReplenishmentOrderStatus::accepts_read_value("ACTIVE"));
        assert!(!ReplenishmentOrderStatus::accepts_db_value("active"));
        assert_ne!(
            ReplenishmentOrderStatus::from_db_str("active").map(|v| v.as_db_str()),
            Some("active")
        );
        for legacy in ReplenishmentOrderStatus::LEGACY_READ_VALUES {
            assert!(!ReplenishmentOrderStatus::DB_VALUES.contains(&legacy));
        }
        assert!(ReplenishmentOrderStatus::Completed.is_terminal());
        assert!(!ReplenishmentOrderStatus::Pending.is_terminal());
    }
}
