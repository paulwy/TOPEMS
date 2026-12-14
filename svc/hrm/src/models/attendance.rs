use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, ToSchema)]
pub struct AttendanceRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub employee_id: Uuid,
    pub date: DateTime<Utc>,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub status: Option<String>,
    pub work_hours: Option<f64>,
    pub notes: Option<String>,
    /// 员工工号 / 姓名 / 部门：仅列表查询 LEFT JOIN 带出，
    /// 详情、按主键读写的查询不查这几列，故允许缺省。
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub employee_no: Option<String>,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub employee_name: Option<String>,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 考勤统计（租户级）：列表页统计卡使用，避免前端把"当前分页"求和当总数。
///
/// 口径与 `AttendanceStatus` 词表严格对齐（normal/active 合并计为正常出勤），
/// 不存在写入方的 `absent`/`leave`/`overtime` 不设字段，避免出现恒为 0 的假指标。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({
    "total": 320,
    "normal": 303,
    "late": 12,
    "early_leave": 5,
    "total_work_hours": 2592.5
}))]
pub struct AttendanceSummary {
    pub total: i64,
    pub normal: i64,
    pub late: i64,
    pub early_leave: i64,
    pub total_work_hours: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateAttendanceRequest {
    pub employee_id: Uuid,
    pub date: DateTime<Utc>,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub status: Option<String>,
    pub work_hours: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct UpdateAttendanceRequest {
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub status: Option<String>,
    pub work_hours: Option<f64>,
    pub notes: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_attendance_record_creation() {
        let id = Uuid::new_v4();
        let tenant_id = Uuid::new_v4();
        let employee_id = Uuid::new_v4();
        let now = Utc::now();

        let record = AttendanceRecord {
            id,
            tenant_id,
            employee_id,
            date: now,
            check_in: Some("09:00:00".to_string()),
            check_out: None,
            status: Some("present".to_string()),
            work_hours: Some(8.0),
            notes: Some("正常打卡".to_string()),
            employee_no: Some("EMP0001".to_string()),
            employee_name: Some("张三".to_string()),
            department_name: Some("研发部".to_string()),
            created_at: now,
            updated_at: now,
        };

        assert_eq!(record.id, id);
        assert_eq!(record.tenant_id, tenant_id);
        assert_eq!(record.employee_id, employee_id);
        assert_eq!(record.status, Some("present".to_string()));
        assert_eq!(record.work_hours, Some(8.0));

        // 列表带出的员工信息必须随响应输出，否则前端只能靠行号伪造工号。
        let json = serde_json::to_value(&record).unwrap_or_else(|_| serde_json::json!({}));
        assert_eq!(
            json.get("employee_no").and_then(|v| v.as_str()),
            Some("EMP0001")
        );
        assert_eq!(
            json.get("employee_name").and_then(|v| v.as_str()),
            Some("张三")
        );
        assert_eq!(
            json.get("department_name").and_then(|v| v.as_str()),
            Some("研发部")
        );
    }

    #[test]
    fn test_attendance_record_defaults() {
        let id = Uuid::new_v4();
        let tenant_id = Uuid::new_v4();
        let employee_id = Uuid::new_v4();
        let now = Utc::now();

        let record = AttendanceRecord {
            id,
            tenant_id,
            employee_id,
            date: now,
            check_in: None,
            check_out: None,
            status: None,
            work_hours: None,
            notes: None,
            employee_no: None,
            employee_name: None,
            department_name: None,
            created_at: now,
            updated_at: now,
        };

        assert!(record.check_in.is_none());
        assert!(record.check_out.is_none());
        assert!(record.status.is_none());
        assert!(record.work_hours.is_none());

        // 无 join 信息的场景不应输出重复的空键（前端按缺失即占位处理）。
        let json = serde_json::to_value(&record).unwrap_or_else(|_| serde_json::json!({}));
        assert!(json.get("employee_no").is_none());
    }

    #[test]
    fn test_create_attendance_request() {
        let employee_id = Uuid::new_v4();
        let now = Utc::now();

        let req = CreateAttendanceRequest {
            employee_id,
            date: now,
            check_in: Some("09:00:00".to_string()),
            check_out: None,
            status: Some("late".to_string()),
            work_hours: Some(7.5),
            notes: Some("迟到10分钟".to_string()),
        };

        assert_eq!(req.employee_id, employee_id);
        assert_eq!(req.status, Some("late".to_string()));
        assert_eq!(req.work_hours, Some(7.5));
    }

    #[test]
    fn test_update_attendance_request_partial() {
        let req = UpdateAttendanceRequest {
            check_in: None,
            check_out: Some("18:00:00".to_string()),
            status: Some("left_early".to_string()),
            work_hours: None,
            notes: None,
        };

        assert!(req.check_in.is_none());
        assert!(req.check_out.is_some());
        assert_eq!(req.status, Some("left_early".to_string()));
    }

    #[test]
    fn test_attendance_clone_and_debug() {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let record = AttendanceRecord {
            id,
            tenant_id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            date: now,
            check_in: None,
            check_out: None,
            status: Some("absent".to_string()),
            work_hours: None,
            notes: None,
            employee_no: None,
            employee_name: None,
            department_name: None,
            created_at: now,
            updated_at: now,
        };

        let cloned = record.clone();
        assert_eq!(record.id, cloned.id);
        assert_eq!(record.status, cloned.status);

        let debug_str = format!("{:?}", record);
        assert!(!debug_str.is_empty());
    }
}
