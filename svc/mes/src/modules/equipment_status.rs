//! Equipment status vocabulary (W5-B / B189)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EquipmentStatus {
    #[default]
    Idle,
    Running,
    Maintenance,
    Fault,
    Scrapped,
}

impl EquipmentStatus {
    pub const DB_VALUES: &'static [&'static str] =
        &["idle", "running", "maintenance", "fault", "scrapped"];

    /// 历史遗留取值：`mes.equipment.status` 的建表默认是 `'available'`，
    /// 早于本枚举落地的行与外部写入（种子/脚本）都可能是这个值。
    /// 读路径统一归一为 [`Self::Idle`]，写入一律输出 `idle`。
    pub const LEGACY_DB_VALUES: &'static [&'static str] = &["available"];

    pub const DEFAULT: Self = Self::Idle;

    /// 按状态过滤时要匹配的库内取值集合。
    /// `Idle` 需同时命中规范值 `idle` 与遗留值 `available`，否则历史行在列表/统计里凭空消失。
    pub const fn db_filter_values(self) -> &'static [&'static str] {
        match self {
            Self::Idle => &["idle", "available"],
            Self::Running => &["running"],
            Self::Maintenance => &["maintenance"],
            Self::Fault => &["fault"],
            Self::Scrapped => &["scrapped"],
        }
    }

    /// 库内取值归一：合法值映射到枚举，`available` 视为 `Idle` 别名。
    pub fn normalize_db_str(value: &str) -> Option<Self> {
        Self::from_db_str(value).or_else(|| {
            Self::LEGACY_DB_VALUES
                .contains(&value)
                .then_some(Self::Idle)
        })
    }

    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Maintenance => "maintenance",
            Self::Fault => "fault",
            Self::Scrapped => "scrapped",
        }
    }

    pub fn from_db_str(value: &str) -> Option<Self> {
        match value {
            "idle" => Some(Self::Idle),
            "running" => Some(Self::Running),
            "maintenance" => Some(Self::Maintenance),
            "fault" => Some(Self::Fault),
            "scrapped" => Some(Self::Scrapped),
            _ => None,
        }
    }

    /// 仅空闲设备可直接删除；运行/保养/故障需先回到空闲，报废设备保留台账。
    /// 含遗留值 `available`，否则历史空闲设备永远删不掉。
    pub const DELETABLE: &'static [&'static str] = &["idle", "available"];

    /// 报废为终态，其余四态之间允许运维调整；同态幂等。
    pub fn can_transition_to(self, target: Self) -> bool {
        if self == target {
            return true;
        }
        self != Self::Scrapped
    }
}

#[cfg(test)]
mod tests {
    use super::EquipmentStatus;

    #[test]
    fn db_values_round_trip() {
        for value in EquipmentStatus::DB_VALUES {
            assert_eq!(
                EquipmentStatus::from_db_str(value).map(EquipmentStatus::as_db_str),
                Some(*value)
            );
        }
    }

    #[test]
    fn unknown_value_is_rejected() {
        assert!(EquipmentStatus::from_db_str("normal").is_none());
        assert!(EquipmentStatus::from_db_str("available").is_none());
        assert!(EquipmentStatus::from_db_str("bogus").is_none());
    }

    #[test]
    fn scrapped_is_terminal() {
        assert!(EquipmentStatus::Idle.can_transition_to(EquipmentStatus::Running));
        assert!(EquipmentStatus::Fault.can_transition_to(EquipmentStatus::Maintenance));
        assert!(!EquipmentStatus::Scrapped.can_transition_to(EquipmentStatus::Idle));
        assert!(EquipmentStatus::Scrapped.can_transition_to(EquipmentStatus::Scrapped));
        assert_eq!(EquipmentStatus::DELETABLE, &["idle", "available"]);
    }

    // ---- 遗留值 available ----

    #[test]
    fn legacy_available_normalizes_to_idle() {
        assert_eq!(
            EquipmentStatus::normalize_db_str("available"),
            Some(EquipmentStatus::Idle)
        );
        // 写路径仍拒绝把 available 当合法输入
        assert!(EquipmentStatus::from_db_str("available").is_none());
    }

    #[test]
    fn normalize_db_str_is_identity_for_canonical_values() {
        for value in EquipmentStatus::DB_VALUES {
            assert_eq!(
                EquipmentStatus::normalize_db_str(value).map(EquipmentStatus::as_db_str),
                Some(*value)
            );
        }
    }

    #[test]
    fn normalize_db_str_rejects_garbage() {
        assert!(EquipmentStatus::normalize_db_str("bogus").is_none());
        assert!(EquipmentStatus::normalize_db_str("").is_none());
    }

    #[test]
    fn idle_filter_covers_legacy_value() {
        // 统计与列表按 idle 过滤时必须同时命中 idle 与 available，
        // 否则历史行计入 total 却不计入任何分项（分项和 ≠ total）。
        assert_eq!(
            EquipmentStatus::Idle.db_filter_values(),
            &["idle", "available"]
        );
        // 其余四态无遗留别名
        for status in [
            EquipmentStatus::Running,
            EquipmentStatus::Maintenance,
            EquipmentStatus::Fault,
            EquipmentStatus::Scrapped,
        ] {
            assert_eq!(status.db_filter_values(), &[status.as_db_str()]);
        }
        // 分项状态集合互不重叠：每个库内取值只能落入一个分项，否则统计会重复计数
        let mut all: Vec<&str> = EquipmentStatus::DB_VALUES
            .iter()
            .flat_map(|v| {
                EquipmentStatus::from_db_str(v)
                    .map(EquipmentStatus::db_filter_values)
                    .unwrap_or_default()
            })
            .copied()
            .collect();
        let before = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(before, all.len(), "分项过滤值集合出现重叠");
        // 且恰好覆盖「规范五值 + 遗留值」这一全集
        let mut expected: Vec<&str> = EquipmentStatus::DB_VALUES.to_vec();
        expected.extend(EquipmentStatus::LEGACY_DB_VALUES.iter().copied());
        expected.sort_unstable();
        assert_eq!(all, expected);
    }
}
