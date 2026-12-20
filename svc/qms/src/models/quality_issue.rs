//! Quality Issue DTOs

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::FromRow;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IssueQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub severity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct QualityIssue {
    pub id: String,
    pub tenant_id: String,
    pub issue_no: String,
    pub title: String,
    pub description: Option<String>,
    pub severity: Option<String>,
    pub status: Option<String>,
    pub source: Option<String>,
    pub related_inspection_id: Option<String>,
    pub created_by: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QualityIssueWithWorkflow {
    #[serde(flatten)]
    pub issue: QualityIssue,
    pub approval_workflow_id: Option<String>,
    /// 关联的 Flow 审批实例 id（qms.qa_quality_issues.approval_instance_id 的对外投影）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_instance_id: Option<String>,
    pub approval_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateIssueRequest {
    pub title: String,
    pub title_en: Option<String>,
    pub description: Option<String>,
    pub severity: Option<String>,
    pub source: Option<String>,
    pub related_inspection_id: Option<String>,
    pub created_by: Option<String>,
    pub workflow_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateIssueRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub severity: Option<String>,
    pub status: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn test_issue_query() {
        roundtrip(&IssueQuery {
            page: Some(1),
            page_size: Some(10),
            status: None,
            severity: None,
        });
    }

    #[test]
    fn test_quality_issue() {
        roundtrip(&QualityIssue {
            id: "id".to_string(),
            tenant_id: "t".to_string(),
            issue_no: "QI001".to_string(),
            title: "x".to_string(),
            description: None,
            severity: None,
            status: None,
            source: None,
            related_inspection_id: None,
            created_by: None,
            created_at: None,
            resolved_at: None,
            updated_at: None,
        });
    }

    #[test]
    fn test_quality_issue_with_workflow() {
        roundtrip(&QualityIssueWithWorkflow {
            issue: QualityIssue {
                id: "id".to_string(),
                tenant_id: "t".to_string(),
                issue_no: "QI001".to_string(),
                title: "x".to_string(),
                description: None,
                severity: None,
                status: None,
                source: None,
                related_inspection_id: None,
                created_by: None,
                created_at: None,
                resolved_at: None,
                updated_at: None,
            },
            approval_workflow_id: None,
            approval_instance_id: None,
            approval_status: None,
        });
    }

    #[test]
    fn test_create_issue_request() {
        roundtrip(&CreateIssueRequest {
            title: "x".to_string(),
            title_en: None,
            description: None,
            severity: None,
            source: None,
            related_inspection_id: None,
            created_by: None,
            workflow_id: Some(Uuid::new_v4()),
        });
    }

    #[test]
    fn test_update_issue_request() {
        roundtrip(&UpdateIssueRequest {
            title: None,
            description: None,
            severity: None,
            status: None,
        });
    }

    #[test]
    fn test_quality_issue_clone_and_debug() {
        let issue = QualityIssue {
            id: "id1".to_string(),
            tenant_id: "t1".to_string(),
            issue_no: "QI-0001".to_string(),
            title: "Surface defect".to_string(),
            description: Some("scratch found".to_string()),
            severity: Some("major".to_string()),
            status: Some("open".to_string()),
            source: Some("line1".to_string()),
            related_inspection_id: Some("insp-1".to_string()),
            created_by: Some("user1".to_string()),
            created_at: DateTime::from_timestamp(1704067200, 0),
            resolved_at: None,
            updated_at: DateTime::from_timestamp(1704067200, 0),
        };
        let issue2 = issue.clone();
        assert_eq!(issue.id, issue2.id);
        assert_eq!(issue.issue_no, issue2.issue_no);
        assert_eq!(issue.title, issue2.title);
        assert_eq!(issue.severity, issue2.severity);
        assert!(!format!("{:?}", issue).is_empty());
    }

    #[test]
    fn test_issue_query_all_fields_some() {
        roundtrip(&IssueQuery {
            page: Some(2),
            page_size: Some(50),
            status: Some("open".to_string()),
            severity: Some("critical".to_string()),
        });
    }

    #[test]
    fn test_quality_issue_with_workflow_all_some() {
        roundtrip(&QualityIssueWithWorkflow {
            issue: QualityIssue {
                id: "id".to_string(),
                tenant_id: "t".to_string(),
                issue_no: "QI001".to_string(),
                title: "x".to_string(),
                description: Some("d".to_string()),
                severity: Some("major".to_string()),
                status: Some("open".to_string()),
                source: Some("inspection".to_string()),
                related_inspection_id: Some("i1".to_string()),
                created_by: Some("u1".to_string()),
                created_at: DateTime::from_timestamp(1704067200, 0),
                resolved_at: DateTime::from_timestamp(1704067200, 0),
                updated_at: DateTime::from_timestamp(1704067200, 0),
            },
            approval_workflow_id: Some("wf1".to_string()),
            approval_instance_id: Some("inst1".to_string()),
            approval_status: Some("pending".to_string()),
        });
    }

    #[test]
    fn test_create_issue_request_all_some() {
        roundtrip(&CreateIssueRequest {
            title: "Defect A".to_string(),
            title_en: Some("Defect A EN".to_string()),
            description: Some("d".to_string()),
            severity: Some("minor".to_string()),
            source: Some("customer".to_string()),
            related_inspection_id: Some("insp-1".to_string()),
            created_by: Some("u1".to_string()),
            workflow_id: Some(Uuid::new_v4()),
        });
    }
}
