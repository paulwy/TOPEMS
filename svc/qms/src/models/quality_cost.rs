//! Quality Cost DTOs

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;

/// 批 14：前端日期控件留空时会发空字符串，`Option<NaiveDate>` 裸反序列化会 422。
/// 空串/纯空白一律按 None 处理，只接受 `YYYY-MM-DD`。
pub mod option_naive_date {
    use chrono::NaiveDate;
    use serde::{Deserialize, Deserializer};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<NaiveDate>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<String>::deserialize(deserializer)?;
        let Some(raw) = raw else { return Ok(None) };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
            .map(Some)
            .map_err(|e| serde::de::Error::custom(format!("无法解析日期 {trimmed}: {e}")))
    }

    #[allow(dead_code)]
    pub fn serialize<S>(value: &Option<NaiveDate>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match value {
            Some(d) => serializer.serialize_str(&d.format("%Y-%m-%d").to_string()),
            None => serializer.serialize_none(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QualityCostQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub cost_category: Option<String>,
    pub department: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct QualityCost {
    pub id: String,
    pub tenant_id: String,
    pub cost_no: String,
    pub cost_category: String,
    pub cost_type: Option<String>,
    pub amount: BigDecimal,
    pub department: Option<String>,
    pub description: Option<String>,
    pub related_issue_id: Option<String>,
    pub incurred_date: Option<DateTime<Utc>>,
    pub created_by: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ListQualityCostsResponse {
    pub costs: Vec<QualityCost>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateQualityCostRequest {
    pub cost_category: String,
    pub cost_type: Option<String>,
    pub amount: BigDecimal,
    pub department: Option<String>,
    pub description: Option<String>,
    pub related_issue_id: Option<String>,
    #[serde(default, with = "option_naive_date")]
    pub incurred_date: Option<NaiveDate>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateQualityCostRequest {
    pub cost_category: Option<String>,
    pub cost_type: Option<String>,
    pub amount: Option<BigDecimal>,
    pub department: Option<String>,
    pub description: Option<String>,
    pub related_issue_id: Option<String>,
    #[serde(default, with = "option_naive_date")]
    pub incurred_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CostCategorySummary {
    pub category: String,
    pub total_amount: BigDecimal,
    pub count: i64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CostTrendItem {
    pub period: String,
    pub prevention: BigDecimal,
    pub appraisal: BigDecimal,
    pub internal_failure: BigDecimal,
    pub external_failure: BigDecimal,
    pub total: BigDecimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CostDepartmentSummary {
    pub department: String,
    pub total_amount: BigDecimal,
    pub count: i64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QualityCostStatistics {
    pub total_cost: BigDecimal,
    pub category_summary: Vec<CostCategorySummary>,
    pub department_summary: Vec<CostDepartmentSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use std::str::FromStr;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn test_quality_cost_query() {
        roundtrip(&QualityCostQuery {
            page: Some(1),
            page_size: Some(10),
            cost_category: None,
            department: None,
            start_date: None,
            end_date: None,
        });
    }

    #[test]
    fn test_quality_cost() {
        roundtrip(&QualityCost {
            id: "id".to_string(),
            tenant_id: "t".to_string(),
            cost_no: "QC001".to_string(),
            cost_category: "prevention".to_string(),
            cost_type: None,
            amount: BigDecimal::from(0),
            department: None,
            description: None,
            related_issue_id: None,
            incurred_date: None,
            created_by: None,
            created_at: None,
            updated_at: None,
        });
    }

    #[test]
    fn test_list_quality_costs_response() {
        roundtrip(&ListQualityCostsResponse {
            costs: vec![],
            total: 0,
            page: 1,
            page_size: 10,
        });
    }

    #[test]
    fn test_create_quality_cost_request() {
        roundtrip(&CreateQualityCostRequest {
            cost_category: "prevention".to_string(),
            cost_type: None,
            amount: BigDecimal::from(0),
            department: None,
            description: None,
            related_issue_id: None,
            incurred_date: NaiveDate::from_ymd_opt(2025, 1, 1),
            created_by: None,
        });
    }

    #[test]
    fn test_update_quality_cost_request() {
        roundtrip(&UpdateQualityCostRequest {
            cost_category: None,
            cost_type: None,
            amount: None,
            department: None,
            description: None,
            related_issue_id: None,
            incurred_date: None,
        });
    }

    #[test]
    fn test_cost_category_summary() {
        roundtrip(&CostCategorySummary {
            category: "prevention".to_string(),
            total_amount: BigDecimal::from_str("0.0").unwrap(),
            count: 0,
            percentage: 0.0,
        });
    }

    #[test]
    fn test_cost_trend_item() {
        roundtrip(&CostTrendItem {
            period: "2025-Q1".to_string(),
            prevention: BigDecimal::from_str("0.0").unwrap(),
            appraisal: BigDecimal::from_str("0.0").unwrap(),
            internal_failure: BigDecimal::from_str("0.0").unwrap(),
            external_failure: BigDecimal::from_str("0.0").unwrap(),
            total: BigDecimal::from_str("0.0").unwrap(),
        });
    }

    #[test]
    fn test_cost_department_summary() {
        roundtrip(&CostDepartmentSummary {
            department: "d".to_string(),
            total_amount: BigDecimal::from_str("0.0").unwrap(),
            count: 0,
            percentage: 0.0,
        });
    }

    #[test]
    fn test_quality_cost_statistics() {
        roundtrip(&QualityCostStatistics {
            total_cost: BigDecimal::from_str("0.0").unwrap(),
            category_summary: vec![CostCategorySummary {
                category: "c".to_string(),
                total_amount: BigDecimal::from_str("0.0").unwrap(),
                count: 0,
                percentage: 0.0,
            }],
            department_summary: vec![],
        });
    }

    #[test]
    fn test_quality_cost_clone_and_debug() {
        let c = QualityCost {
            id: "c1".to_string(),
            tenant_id: "t1".to_string(),
            cost_no: "QC-2025-001".to_string(),
            cost_category: "prevention".to_string(),
            cost_type: Some("training".to_string()),
            amount: BigDecimal::from(15000),
            department: Some("QA".to_string()),
            description: Some("training cost".to_string()),
            related_issue_id: Some("i1".to_string()),
            incurred_date: DateTime::from_timestamp(1704067200, 0),
            created_by: Some("admin".to_string()),
            created_at: DateTime::from_timestamp(1704067200, 0),
            updated_at: DateTime::from_timestamp(1704067200, 0),
        };
        let c2 = c.clone();
        assert_eq!(c.id, c2.id);
        assert_eq!(c.cost_no, c2.cost_no);
        assert_eq!(c.cost_category, c2.cost_category);
        assert_eq!(c.amount, c2.amount);
        assert!(!format!("{:?}", c).is_empty());
    }

    #[test]
    fn test_quality_cost_query_all_some() {
        roundtrip(&QualityCostQuery {
            page: Some(1),
            page_size: Some(30),
            cost_category: Some("external_failure".to_string()),
            department: Some("Production".to_string()),
            start_date: Some("2025-01-01".to_string()),
            end_date: Some("2025-01-01".to_string()),
        });
    }

    #[test]
    fn test_cost_trend_item_nonzero() {
        roundtrip(&CostTrendItem {
            period: "2025-Q1".to_string(),
            prevention: BigDecimal::from_str("1000.0").unwrap(),
            appraisal: BigDecimal::from_str("2000.0").unwrap(),
            internal_failure: BigDecimal::from_str("500.0").unwrap(),
            external_failure: BigDecimal::from_str("2500.0").unwrap(),
            total: BigDecimal::from_str("6000.0").unwrap(),
        });
    }

    #[test]
    fn test_quality_cost_statistics_nonzero() {
        roundtrip(&QualityCostStatistics {
            total_cost: BigDecimal::from_str("1000000.0").unwrap(),
            category_summary: vec![
                CostCategorySummary {
                    category: "prevention".to_string(),
                    total_amount: BigDecimal::from_str("100000.0").unwrap(),
                    count: 10,
                    percentage: 10.0,
                },
                CostCategorySummary {
                    category: "appraisal".to_string(),
                    total_amount: BigDecimal::from_str("200000.0").unwrap(),
                    count: 20,
                    percentage: 20.0,
                },
            ],
            department_summary: vec![CostDepartmentSummary {
                department: "QA".to_string(),
                total_amount: BigDecimal::from_str("300000.0").unwrap(),
                count: 15,
                percentage: 30.0,
            }],
        });
    }
}
