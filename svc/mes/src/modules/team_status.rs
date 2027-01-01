//! 班组状态唯一集合。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamStatus {
    Active,
    Inactive,
}

impl TeamStatus {
    pub const DEFAULT: Self = Self::Active;

    pub const DB_VALUES: [&'static str; 2] = ["active", "inactive"];

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "inactive" => Some(Self::Inactive),
            _ => None,
        }
    }
}

/// 班组成员的在册状态。与 [`TeamStatus`] 同词不同义：
/// 原实现用班组状态枚举给成员状态兜底，成员被移除后语义会被误读成「班组停用」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamMemberStatus {
    Active,
    Inactive,
}

impl TeamMemberStatus {
    pub const DEFAULT: Self = Self::Active;

    pub const DB_VALUES: [&'static str; 2] = ["active", "inactive"];

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "inactive" => Some(Self::Inactive),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_values_are_stable() {
        assert_eq!(TeamStatus::DEFAULT.as_db_str(), "active");
        assert_eq!(TeamStatus::DB_VALUES, ["active", "inactive"]);
    }
    #[test]
    fn every_value_roundtrips() {
        for value in TeamStatus::DB_VALUES {
            assert_eq!(
                TeamStatus::from_db_str(value).map(|v| v.as_db_str()),
                Some(value)
            );
        }
        assert_eq!(TeamStatus::from_db_str("bogus"), None);
    }

    #[test]
    fn member_status_is_a_separate_vocabulary() {
        // 成员在册状态与班组启停状态同词不同义，分开定义避免互相兜底。
        assert_eq!(TeamMemberStatus::DEFAULT.as_db_str(), "active");
        assert_eq!(TeamMemberStatus::DB_VALUES, ["active", "inactive"]);
        assert_eq!(
            TeamMemberStatus::from_db_str(" Inactive ").map(|v| v.as_db_str()),
            Some("inactive")
        );
        assert_eq!(TeamMemberStatus::from_db_str("released"), None);
    }
}
