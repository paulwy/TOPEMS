use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

/// 项目资源行（DB row / 响应体）。
/// 列对齐 pm.project_resources 真库：resource_type/resource_name/quantity/cost/status
/// + 补列(resource_service/start_date/end_date/allocation_percent/created_by)。
/// 代码改名：actual_cost->cost, actual_hours->quantity, role->resource_type, resource_id->resource_name。
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProjectResource {
    pub id: Uuid,
    pub project_id: Uuid,
    pub resource_type: String,
    pub resource_name: String,
    pub resource_id: Option<String>,
    pub role: Option<String>,
    pub actual_hours: Option<Decimal>,
    pub actual_cost: Option<Decimal>,
    pub resource_service: Option<String>,
    /// 资源单位（台/人/套）。真库该列存在，早先响应体没有它 —— 写进去也读不出来。
    pub unit: Option<String>,
    pub quantity: Option<Decimal>,
    pub cost: Option<Decimal>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub allocation_percent: Option<i32>,
    pub status: Option<String>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateResourceRequest {
    pub resource_type: String,
    /// 资源显示名。前端 `PmResourcePage` 的表单里只有 `resource_id`（资产编号/人员 ID），
    /// 没有 `resource_name`；本字段此前是必填 `String`，导致前端新建资源在 JSON
    /// 反序列化阶段就报 422，一条也建不出来。改为可选，缺省由 handler 兜底。
    #[serde(default)]
    pub resource_name: Option<String>,
    #[serde(default)]
    pub resource_id: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub actual_hours: Option<Decimal>,
    #[serde(default)]
    pub actual_cost: Option<Decimal>,
    /// 数量/金额两列与 actual_hours/actual_cost 并存（真库两套列都在），
    /// 早先 INSERT 把 quantity/cost 写死 0，前端即便传了值也丢。
    #[serde(default)]
    pub quantity: Option<Decimal>,
    #[serde(default)]
    pub cost: Option<Decimal>,
    #[serde(default)]
    pub resource_service: Option<String>,
    #[serde(default)]
    pub start_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub end_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub allocation_percent: Option<i32>,
    #[serde(default)]
    pub created_by: Option<String>,
    /// 初始状态。前端表单有 `status` 选择（默认 available），早先请求体没有该字段，
    /// 选了 in_use/maintenance 会被 serde 静默丢弃，创建后一律 available。
    #[serde(default)]
    pub status: Option<String>,
    /// 资源单位（台/人/套），真库 `pm.project_resources.unit` 存在但请求体没有对应字段。
    #[serde(default)]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateResourceRequest {
    /// 资源显示名（可改）。早先更新接口没有该字段，改名请求被 serde 静默丢弃。
    #[serde(default)]
    pub resource_name: Option<String>,
    #[serde(default)]
    pub resource_type: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub start_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub end_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub allocation_percent: Option<i32>,
    #[serde(default)]
    pub quantity: Option<Decimal>,
    #[serde(default)]
    pub cost: Option<Decimal>,
    #[serde(default)]
    pub resource_id: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub actual_hours: Option<Decimal>,
    #[serde(default)]
    pub actual_cost: Option<Decimal>,
    #[serde(default)]
    pub status: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    fn uid() -> Uuid {
        Uuid::parse_str("123e4567-e89b-12d3-a456-426614174000").unwrap()
    }

    // ---- ProjectResource ----

    fn sample_resource() -> ProjectResource {
        ProjectResource {
            id: uid(),
            project_id: uid(),
            resource_type: "human".to_string(),
            resource_name: "张三".to_string(),
            resource_service: Some("iam".to_string()),
            unit: Some("人".to_string()),
            quantity: Some(Decimal::new(12_000, 2)),
            cost: Some(Decimal::new(1_500_000, 2)),
            start_date: Some(now()),
            end_date: Some(now()),
            allocation_percent: Some(80),
            status: Some("active".to_string()),
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            created_by: Some("admin".to_string()),
            created_at: now(),
            updated_at: now(),
        }
    }

    #[test]
    fn test_project_resource_serde_roundtrip() {
        let r = sample_resource();
        let s = serde_json::to_string(&r).unwrap();
        let back: ProjectResource = serde_json::from_str(&s).unwrap();
        assert_eq!(back.id, r.id);
        assert_eq!(back.resource_type, r.resource_type);
        assert_eq!(back.allocation_percent, r.allocation_percent);
        assert_eq!(back.cost, r.cost);
    }

    #[test]
    fn test_project_resource_clone_preserves_fields() {
        let r = sample_resource();
        let c = r.clone();
        assert_eq!(c.id, r.id);
        assert_eq!(c.resource_type, r.resource_type);
    }

    #[test]
    fn test_project_resource_with_none_optional() {
        let r = ProjectResource {
            id: uid(),
            project_id: uid(),
            resource_type: "equipment".to_string(),
            resource_name: "塔吊".to_string(),
            resource_service: None,
            unit: None,
            quantity: None,
            cost: None,
            start_date: None,
            end_date: None,
            allocation_percent: None,
            status: None,
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            created_by: None,
            created_at: now(),
            updated_at: now(),
        };
        let s = serde_json::to_string(&r).unwrap();
        let back: ProjectResource = serde_json::from_str(&s).unwrap();
        assert!(back.quantity.is_none());
        assert!(back.allocation_percent.is_none());
    }

    #[test]
    fn test_project_resource_zero_allocation_roundtrip() {
        let mut r = sample_resource();
        r.allocation_percent = Some(0);
        let s = serde_json::to_string(&r).unwrap();
        let back: ProjectResource = serde_json::from_str(&s).unwrap();
        assert_eq!(back.allocation_percent, Some(0));
    }

    #[test]
    fn test_project_resource_full_allocation_roundtrip() {
        let mut r = sample_resource();
        r.allocation_percent = Some(100);
        let s = serde_json::to_string(&r).unwrap();
        let back: ProjectResource = serde_json::from_str(&s).unwrap();
        assert_eq!(back.allocation_percent, Some(100));
    }

    // ---- CreateResourceRequest ----

    #[test]
    fn test_create_resource_request_roundtrip() {
        let r = CreateResourceRequest {
            resource_type: "human".to_string(),
            resource_name: Some("李四".to_string()),
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            quantity: None,
            cost: None,
            resource_service: Some("iam".to_string()),
            start_date: Some(now()),
            end_date: Some(now()),
            allocation_percent: Some(50),
            created_by: Some("u".to_string()),
            status: None,
            unit: None,
        };
        let s = serde_json::to_string(&r).unwrap();
        let back: CreateResourceRequest = serde_json::from_str(&s).unwrap();
        assert_eq!(back.resource_type, r.resource_type);
        assert_eq!(back.allocation_percent, r.allocation_percent);
    }

    #[test]
    fn test_create_resource_request_minimal() {
        let r = CreateResourceRequest {
            resource_type: "tool".to_string(),
            resource_name: None,
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            quantity: None,
            cost: None,
            resource_service: None,
            start_date: None,
            end_date: None,
            allocation_percent: None,
            created_by: None,
            status: None,
            unit: None,
        };
        let s = serde_json::to_string(&r).unwrap();
        let back: CreateResourceRequest = serde_json::from_str(&s).unwrap();
        assert!(back.resource_service.is_none());
    }

    // ---- UpdateResourceRequest ----

    #[test]
    fn test_update_resource_request_all_none() {
        let r = UpdateResourceRequest {
            resource_name: None,
            resource_type: None,
            unit: None,
            start_date: None,
            end_date: None,
            allocation_percent: None,
            quantity: None,
            cost: None,
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            status: None,
        };
        let s = serde_json::to_string(&r).unwrap();
        let back: UpdateResourceRequest = serde_json::from_str(&s).unwrap();
        assert!(back.resource_type.is_none());
        assert!(back.cost.is_none());
    }

    #[test]
    fn test_update_resource_request_with_values() {
        let r = UpdateResourceRequest {
            resource_name: Some("张三".to_string()),
            resource_type: Some("human".to_string()),
            unit: Some("人".to_string()),
            start_date: Some(now()),
            end_date: Some(now()),
            allocation_percent: Some(100),
            quantity: Some(Decimal::new(20_000, 2)),
            cost: Some(Decimal::new(2_500_000, 2)),
            resource_id: None,
            role: None,
            actual_hours: None,
            actual_cost: None,
            status: Some("completed".to_string()),
        };
        let s = serde_json::to_string(&r).unwrap();
        let back: UpdateResourceRequest = serde_json::from_str(&s).unwrap();
        assert_eq!(back.resource_type, r.resource_type);
        assert_eq!(back.allocation_percent, r.allocation_percent);
    }
}
