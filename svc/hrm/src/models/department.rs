use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, ToSchema)]
pub struct Department {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub org_id: Option<Uuid>,
    pub name: String,
    pub code: Option<String>,
    pub parent_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub description: Option<String>,
    pub status: String,
    /// 所属公司名称：由列表查询 LEFT JOIN hrm.companies 带出，
    /// 其余按主键读写的查询不查这一列，故允许缺省。
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateDepartmentRequest {
    pub tenant_id: Option<Uuid>,
    pub org_id: Option<Uuid>,
    pub name: String,
    pub name_en: Option<String>,
    pub code: Option<String>,
    pub parent_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateDepartmentRequest {
    pub org_id: Option<Uuid>,
    pub name: Option<String>,
    pub name_en: Option<String>,
    pub code: Option<String>,
    pub parent_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub description: Option<String>,
    pub status: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_department_struct() {
        let id = Uuid::new_v4();
        let created_at = Utc::now();
        let updated_at = Utc::now();

        let department = Department {
            id,
            tenant_id: Uuid::new_v4(),
            org_id: None,
            name: "Engineering".to_string(),
            code: Some("ENG".to_string()),
            parent_id: None,
            manager_id: None,
            description: Some("Engineering Department".to_string()),
            status: "active".to_string(),
            company_name: Some("示例公司".to_string()),
            created_at,
            updated_at,
        };

        assert_eq!(department.id, id);
        assert_eq!(department.name, "Engineering");
        assert_eq!(department.code, Some("ENG".to_string()));
        assert_eq!(department.status, "active");
        assert_eq!(department.company_name.as_deref(), Some("示例公司"));
    }

    #[test]
    fn test_create_department_request() {
        let org_id = Uuid::new_v4();
        let request = CreateDepartmentRequest {
            tenant_id: Some(org_id),
            org_id: None,
            name: "HR Department".to_string(),
            name_en: None,
            code: Some("HR".to_string()),
            parent_id: None,
            manager_id: None,
            description: Some("Human Resources".to_string()),
        };

        assert_eq!(request.name, "HR Department");
        assert_eq!(request.code, Some("HR".to_string()));
    }

    #[test]
    fn test_update_department_request() {
        let request = UpdateDepartmentRequest {
            org_id: None,
            name: Some("Updated HR Department".to_string()),
            name_en: None,
            code: None,
            parent_id: None,
            manager_id: None,
            description: Some("Updated description".to_string()),
            status: Some("inactive".to_string()),
        };

        assert_eq!(request.name, Some("Updated HR Department".to_string()));
        assert_eq!(request.status, Some("inactive".to_string()));
    }
}
