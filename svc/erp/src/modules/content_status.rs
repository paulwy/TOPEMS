//! 公告与资产状态：`erp.announcements.status` / `erp.assets.status` 的唯一值源。
//!
//! 值集与前端 `apps/web/src/api/erp/core/announcement.ts`、`asset.ts` 的联合类型一致；
//! 解析未知值返回 `None`，不静默落默认。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnouncementStatus {
    Draft,
    Published,
    Expired,
    Archived,
}

impl AnnouncementStatus {
    pub const DB_VALUES: [&'static str; 4] = ["draft", "published", "expired", "archived"];

    /// 创建时固定落 draft（`create_announcement` 的 SQL 字面量与之保持一致）
    pub const DEFAULT: Self = Self::Draft;

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "published" => Some(Self::Published),
            "expired" => Some(Self::Expired),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
            Self::Expired => "expired",
            Self::Archived => "archived",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetStatus {
    InStock,
    InUse,
    Maintenance,
    Scrapped,
    Transferred,
}

impl AssetStatus {
    pub const DB_VALUES: [&'static str; 5] = [
        "in_stock",
        "in_use",
        "maintenance",
        "scrapped",
        "transferred",
    ];

    /// 创建时固定落 in_use（`create_asset` 的 SQL 字面量与之保持一致）
    pub const DEFAULT: Self = Self::InUse;

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "in_stock" => Some(Self::InStock),
            // 历史旧默认值，B29 候选要求窗口内归一为 in_use；读取时按 in_use 兼容。
            "in_use" | "active" => Some(Self::InUse),
            "maintenance" => Some(Self::Maintenance),
            "scrapped" => Some(Self::Scrapped),
            "transferred" => Some(Self::Transferred),
            _ => None,
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::InStock => "in_stock",
            Self::InUse => "in_use",
            Self::Maintenance => "maintenance",
            Self::Scrapped => "scrapped",
            Self::Transferred => "transferred",
        }
    }
}

/// `erp.assets.category` 的唯一值源。
///
/// 生产历史值里曾有中文（生产设备/检测设备/物流设备），迁移
/// `20261208470000_asset_codes.sql` 已回填为码值并加 CHECK。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetCategory {
    ProductionEquipment,
    InspectionEquipment,
    LogisticsEquipment,
    ItEquipment,
    OfficeEquipment,
    Furniture,
    Other,
}

impl AssetCategory {
    pub const DB_VALUES: [&'static str; 7] = [
        "production_equipment",
        "inspection_equipment",
        "logistics_equipment",
        "it_equipment",
        "office_equipment",
        "furniture",
        "other",
    ];

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "production_equipment" => Some(Self::ProductionEquipment),
            "inspection_equipment" => Some(Self::InspectionEquipment),
            "logistics_equipment" => Some(Self::LogisticsEquipment),
            "it_equipment" => Some(Self::ItEquipment),
            "office_equipment" => Some(Self::OfficeEquipment),
            "furniture" => Some(Self::Furniture),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::ProductionEquipment => "production_equipment",
            Self::InspectionEquipment => "inspection_equipment",
            Self::LogisticsEquipment => "logistics_equipment",
            Self::ItEquipment => "it_equipment",
            Self::OfficeEquipment => "office_equipment",
            Self::Furniture => "furniture",
            Self::Other => "other",
        }
    }
}

/// 资产调拨单状态（与迁移 20261214215515 的 ck_asset_transfers_status 同源）
///
/// 状态机：Pending → Approved | Rejected；Pending → Cancelled（申请人撤回）。
/// 三个终态不可再变，`asset_transfer` 模块的每个写操作都带 `AND status = 'pending'`
/// 作为并发兜底
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetTransferStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

impl AssetTransferStatus {
    pub const DB_VALUES: [&'static str; 4] = ["pending", "approved", "rejected", "cancelled"];

    pub const DEFAULT: Self = Self::Pending;

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "cancelled" | "canceled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
        }
    }

    /// 是否终态（终态不可回退到 pending）
    pub fn is_terminal(&self) -> bool {
        !matches!(self, Self::Pending)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn announcement_status_roundtrip_and_default() {
        for s in AnnouncementStatus::DB_VALUES {
            assert_eq!(
                AnnouncementStatus::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
        }
        assert_eq!(AnnouncementStatus::DEFAULT.as_db_str(), "draft");
        assert_eq!(
            AnnouncementStatus::from_db_str("draft "),
            Some(AnnouncementStatus::Draft)
        );
        assert_eq!(AnnouncementStatus::from_db_str("publish"), None);
    }

    #[test]
    fn asset_category_roundtrip() {
        for s in AssetCategory::DB_VALUES {
            assert_eq!(
                AssetCategory::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
        }
        assert_eq!(AssetCategory::from_db_str("生产设备"), None);
        assert_eq!(
            AssetCategory::from_db_str("PRODUCTION_EQUIPMENT"),
            Some(AssetCategory::ProductionEquipment)
        );
    }

    #[test]
    fn asset_status_roundtrip_and_default() {
        for s in AssetStatus::DB_VALUES {
            assert_eq!(AssetStatus::from_db_str(s).map(|v| v.as_db_str()), Some(s));
        }
        assert_eq!(AssetStatus::DEFAULT.as_db_str(), "in_use");
        assert_eq!(
            AssetStatus::from_db_str("active"),
            Some(AssetStatus::InUse),
            "历史旧默认值按 in_use 兼容"
        );
        assert_eq!(AssetStatus::from_db_str("bogus"), None);
        assert_eq!(AssetStatus::from_db_str("IN_USE"), Some(AssetStatus::InUse));
    }

    #[test]
    fn asset_transfer_status_roundtrip() {
        for s in AssetTransferStatus::DB_VALUES {
            assert_eq!(
                AssetTransferStatus::from_db_str(s).map(|v| v.as_db_str()),
                Some(s)
            );
        }
        assert_eq!(AssetTransferStatus::DEFAULT.as_db_str(), "pending");
        assert_eq!(
            AssetTransferStatus::from_db_str("canceled"),
            Some(AssetTransferStatus::Cancelled),
            "美式拼写按 cancelled 兼容"
        );
        assert_eq!(AssetTransferStatus::from_db_str("bogus"), None);
        assert!(!AssetTransferStatus::Pending.is_terminal());
        assert!(AssetTransferStatus::Approved.is_terminal());
    }
}
