//! 检验结论（`public.qa_lab_records.conclusion` / `public.qa_lab_tasks.conclusion`）的唯一集合。
//!
//! 三态：qualified（合格） / unqualified（不合格） / pending（待定）。
//! 允许为空（未出结论），但不允许任意文本；写入口必须走 `from_db_str` 校验。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabConclusion {
    Qualified,
    Unqualified,
    Pending,
}

impl LabConclusion {
    pub const DB_VALUES: [&'static str; 3] = ["qualified", "unqualified", "pending"];

    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Qualified => "qualified",
            Self::Unqualified => "unqualified",
            Self::Pending => "pending",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "qualified" => Some(Self::Qualified),
            "unqualified" => Some(Self::Unqualified),
            "pending" => Some(Self::Pending),
            _ => None,
        }
    }

    /// 空值视为「未出结论」，合法；非空必须是三态之一。
    /// 错误值直接作为对外文案，避免每个调用点重复同一句话。
    pub fn validate_optional(raw: &str) -> Result<Option<Self>, &'static str> {
        if raw.trim().is_empty() {
            return Ok(None);
        }
        Self::from_db_str(raw)
            .map(Some)
            .ok_or("无效的检验结论（应为 qualified/unqualified/pending）")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_values() {
        for raw in LabConclusion::DB_VALUES {
            let parsed = LabConclusion::from_db_str(raw).expect("db value must parse");
            assert_eq!(parsed.as_db_str(), raw);
        }
        assert_eq!(LabConclusion::from_db_str("bogus"), None);
        assert_eq!(LabConclusion::from_db_str("合格"), None);
    }

    #[test]
    fn empty_is_allowed_but_junk_is_not() {
        assert!(LabConclusion::validate_optional("").is_ok());
        assert!(LabConclusion::validate_optional("  ").is_ok());
        assert!(LabConclusion::validate_optional("qualified").is_ok());
        assert!(LabConclusion::validate_optional("合格").is_err());
    }
}
