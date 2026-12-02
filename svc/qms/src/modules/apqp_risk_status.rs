//! APQP 风险状态：`qms.qa_apqp_risks.status` 的唯一值源。
//!
//! open → mitigated/closed；mitigated → closed；closed 为终态，同态幂等。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ApqpRiskStatus {
    #[default]
    Open,
    Mitigated,
    Closed,
}

impl ApqpRiskStatus {
    pub const DEFAULT: Self = Self::Open;
    pub const DB_VALUES: [&'static str; 3] = ["open", "mitigated", "closed"];

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Mitigated => "mitigated",
            Self::Closed => "closed",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "mitigated" => Some(Self::Mitigated),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }

    /// 风险处置矩阵：关闭为终态，同态幂等。
    pub fn can_transition_to(self, target: Self) -> Result<(), String> {
        if self == target {
            return Ok(());
        }
        let allowed = match self {
            Self::Open => matches!(target, Self::Mitigated | Self::Closed),
            Self::Mitigated => target == Self::Closed,
            Self::Closed => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "APQP 风险状态不允许从 {} 流转到 {}",
                self.as_db_str(),
                target.as_db_str()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ApqpRiskStatus;

    #[test]
    fn db_values_round_trip() {
        for value in ApqpRiskStatus::DB_VALUES {
            assert_eq!(
                ApqpRiskStatus::from_db_str(value).map(ApqpRiskStatus::as_db_str),
                Some(value)
            );
        }
        assert_eq!(ApqpRiskStatus::from_db_str("bogus"), None);
    }

    #[test]
    fn transition_matrix() {
        assert!(ApqpRiskStatus::Open
            .can_transition_to(ApqpRiskStatus::Mitigated)
            .is_ok());
        assert!(ApqpRiskStatus::Open
            .can_transition_to(ApqpRiskStatus::Closed)
            .is_ok());
        assert!(ApqpRiskStatus::Mitigated
            .can_transition_to(ApqpRiskStatus::Closed)
            .is_ok());
        assert!(ApqpRiskStatus::Open
            .can_transition_to(ApqpRiskStatus::Open)
            .is_ok());
        assert!(ApqpRiskStatus::Mitigated
            .can_transition_to(ApqpRiskStatus::Open)
            .is_err());
        assert!(ApqpRiskStatus::Closed
            .can_transition_to(ApqpRiskStatus::Mitigated)
            .is_err());
    }
}
