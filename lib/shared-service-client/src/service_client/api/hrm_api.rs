//! HRM（人力资源）服务 API trait 定义

use super::super::error::ServiceClientResult;
use super::super::trait_api::TypedServiceClient;
use crate::define_service_api;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

define_service_api!(
    HrmApi,
    "topems-hrm",
    8020,
    Some("HRM_SERVICE_URL"),
    "/api/hrm"
);

// ============ 业务数据类型 ============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmEmployee {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub department_id: Option<Uuid>,
    pub company_id: Option<Uuid>,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmDepartment {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub company_id: Option<Uuid>,
    pub parent_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmCompany {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub code: String,
    pub description: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// 企业只读通讯录目录查询参数（与 HRM `GET /directory` 对齐）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct HrmDirectoryQuery {
    pub keyword: Option<String>,
    pub department_id: Option<Uuid>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub include_inactive: Option<bool>,
    pub user_id: Option<Uuid>,
}

/// 企业通讯录条目（字段白名单：不含手机/邮箱/证件/薪资/地址等敏感 PII）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HrmDirectoryEntry {
    /// IAM 用户 ID；仅返回已绑定系统账号的员工。
    ///
    /// HRM 服务端 `DirectoryEntry` 未做 camelCase 重命名，线上报文为 snake_case；
    /// 这里保留 camelCase 主名并额外接受 snake_case 别名，兼容两种线格式。
    #[serde(alias = "user_id")]
    pub user_id: Uuid,
    #[serde(alias = "employee_id")]
    pub employee_id: Uuid,
    pub name: String,
    #[serde(alias = "department_id")]
    pub department_id: Option<Uuid>,
    #[serde(alias = "department_name")]
    pub department_name: Option<String>,
    pub position: Option<String>,
    #[serde(alias = "avatar_url")]
    pub avatar_url: Option<String>,
}

/// HRM 分页目录（HRM 统一响应序列化为 camelCase）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HrmDirectoryPage {
    pub items: Vec<HrmDirectoryEntry>,
    pub total: i64,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub total_pages: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmAttendanceStats {
    pub total_days: i64,
    pub present_days: i64,
    pub absent_days: i64,
    pub late_days: i64,
    pub overtime_hours: f64,
    pub total_work_hours: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HrmCheckInRequest {
    pub user_id: String,
    pub lat: f64,
    pub lng: f64,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HrmCheckOutRequest {
    pub user_id: String,
    pub lat: f64,
    pub lng: f64,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HrmCreateLeaveRequest {
    pub employee_id: Option<String>,
    pub user_id: Option<String>,
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub days: f64,
    pub reason: Option<String>,
}

// ============ TypedServiceClient<HrmApi> 业务方法 ============

impl TypedServiceClient<HrmApi> {
    /// 获取员工
    pub async fn get_employee(&self, id: Uuid) -> ServiceClientResult<HrmEmployee> {
        let path = format!("/employees/{}", id);
        self.get(&self.build_path(&path)).await
    }

    /// 列出员工
    pub async fn list_employees(&self) -> ServiceClientResult<Vec<HrmEmployee>> {
        self.get_items(&self.build_path("/employees")).await
    }

    /// 获取部门
    pub async fn get_department(&self, id: Uuid) -> ServiceClientResult<HrmDepartment> {
        let path = format!("/departments/{}", id);
        self.get(&self.build_path(&path)).await
    }

    /// 列出部门
    pub async fn list_departments(&self) -> ServiceClientResult<Vec<HrmDepartment>> {
        self.get_items(&self.build_path("/departments")).await
    }

    /// 获取公司
    pub async fn get_company(&self, id: Uuid) -> ServiceClientResult<HrmCompany> {
        let path = format!("/companies/{}", id);
        self.get(&self.build_path(&path)).await
    }

    /// 列出公司
    pub async fn list_companies(&self) -> ServiceClientResult<Vec<HrmCompany>> {
        self.get_items(&self.build_path("/companies")).await
    }

    /// 获取考勤汇总
    pub async fn get_attendance_summary(
        &self,
        employee_id: Uuid,
        month: &str,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!(
            "/attendance/summary?employee_id={}&month={}",
            employee_id, month
        );
        self.get(&self.build_path(&path)).await
    }

    /// 获取指定用户今日的打卡状态，返回 "checked_out" / "checked_in" / "not_checked_in"。
    pub async fn get_today_attendance_status(&self, user_id: &str) -> ServiceClientResult<String> {
        let path = format!("/attendance/today-status?user_id={}", user_id);
        let resp: serde_json::Value = self.get(&self.build_path(&path)).await?;
        let status = resp
            .get("status")
            .and_then(|s| s.as_str())
            .unwrap_or("not_checked_in")
            .to_string();
        Ok(status)
    }

    /// 获取考勤概览
    pub async fn get_attendance_overview(
        &self,
        user_id: &str,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/attendance/today-status?user_id={}", user_id);
        self.get(&self.build_path(&path)).await
    }

    /// 获取考勤统计
    pub async fn get_attendance_stats(
        &self,
        user_id: &str,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = format!("/attendance/stats?user_id={}", user_id);
        self.get(&self.build_path(&path)).await
    }

    /// 获取考勤记录列表
    pub async fn list_attendance_records(
        &self,
        user_id: &str,
        month: Option<&str>,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<serde_json::Value> {
        let mut path = format!(
            "/attendance/records?user_id={}&page={}&pagesize={}",
            user_id, page, page_size
        );
        if let Some(m) = month {
            path.push_str(&format!("&month={}", m));
        }
        self.get(&self.build_path(&path)).await
    }

    /// 打卡签到
    pub async fn check_in(
        &self,
        data: &HrmCheckInRequest,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path("/attendance/check-in");
        self.post(&path, data).await
    }

    /// 考勤单条查询（HRM `GET /attendance/{id}`）。
    pub async fn get_attendance_record(&self, id: Uuid) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path(&format!("/attendance/{id}"));
        self.get_raw(&path).await
    }

    /// 新建考勤记录（HRM `POST /attendance`）。body 按 HRM `CreateAttendanceRequest` 组装。
    pub async fn create_attendance_record(
        &self,
        payload: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path("/attendance");
        self.post(&path, payload).await
    }

    /// 更新考勤记录（HRM `PUT /attendance/{id}`）。
    pub async fn update_attendance_record(
        &self,
        id: Uuid,
        payload: &serde_json::Value,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path(&format!("/attendance/{id}"));
        self.put(&path, payload).await
    }

    /// 删除考勤记录（HRM `DELETE /attendance/{id}`，软删）。
    pub async fn delete_attendance_record(
        &self,
        id: Uuid,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path(&format!("/attendance/{id}"));
        self.delete(&path).await
    }

    /// 打卡签退
    pub async fn check_out(
        &self,
        data: &HrmCheckOutRequest,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path("/attendance/check-out");
        self.post(&path, data).await
    }

    /// 获取请假申请列表
    pub async fn list_leave_applications(
        &self,
        user_id: &str,
        status: Option<&str>,
        page: i32,
        page_size: i32,
    ) -> ServiceClientResult<serde_json::Value> {
        let mut path = format!(
            "/leaves?user_id={}&page={}&page_size={}",
            user_id, page, page_size
        );
        if let Some(s) = status {
            path.push_str(&format!("&status={}", s));
        }
        self.get(&self.build_path(&path)).await
    }

    /// 申请请假
    pub async fn apply_leave(
        &self,
        data: &HrmCreateLeaveRequest,
    ) -> ServiceClientResult<serde_json::Value> {
        let path = self.build_path("/leaves");
        self.post(&path, data).await
    }

    /// 查询企业只读通讯录目录（调用方需以用户身份透传 token/租户头，不使用服务令牌）。
    ///
    /// HRM 端返回 `ApiResponse<ListResponse<DirectoryEntry>>`，`get` 会自动拆信封。
    pub async fn list_directory(
        &self,
        query: &HrmDirectoryQuery,
    ) -> ServiceClientResult<HrmDirectoryPage> {
        let qs = serde_urlencoded::to_string(query).unwrap_or_default();
        let path = if qs.is_empty() {
            "/directory".to_string()
        } else {
            format!("/directory?{qs}")
        };
        self.get(&self.build_path(&path)).await
    }

    /// 按 IAM user_id 精确取单个目录条目。
    ///
    /// 单人查询放开在职过滤（`include_inactive=true`），使历史会话中的离职员工仍可展示；
    /// 不存在（未绑定账号 / 跨租户 / 已删除）返回 `Ok(None)`。
    pub async fn get_directory_by_user(
        &self,
        user_id: Uuid,
    ) -> ServiceClientResult<Option<HrmDirectoryEntry>> {
        let page = self
            .list_directory(&HrmDirectoryQuery {
                user_id: Some(user_id),
                include_inactive: Some(true),
                page: Some(1),
                page_size: Some(1),
                ..HrmDirectoryQuery::default()
            })
            .await?;
        Ok(page.items.into_iter().next())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn rt<T: Serialize + serde::de::DeserializeOwned>(val: &T) -> T {
        let s = serde_json::to_string(val).unwrap();
        serde_json::from_str(&s).unwrap()
    }

    fn ts() -> chrono::DateTime<chrono::Utc> {
        Utc.with_ymd_and_hms(2026, 8, 15, 10, 30, 0).unwrap()
    }

    #[test]
    fn hrm_employee_roundtrip() {
        let e = HrmEmployee {
            id: Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap(),
            name: "Alice Smith".into(),
            email: Some("alice@company.com".into()),
            phone: Some("+86-138-0000-1111".into()),
            department_id: Some(Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap()),
            company_id: Some(Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap()),
            status: "active".into(),
            created_at: ts(),
            updated_at: ts(),
        };
        let back = rt(&e);
        assert_eq!(back.name, "Alice Smith");
        assert_eq!(back.email.as_deref(), Some("alice@company.com"));
        assert_eq!(back.phone.as_deref(), Some("+86-138-0000-1111"));
        assert_eq!(back.status, "active");
    }

    #[test]
    fn hrm_employee_minimal_optionals_none() {
        let e = HrmEmployee {
            id: Uuid::new_v4(),
            name: "Bob".into(),
            email: Some("bob@c.com".into()),
            phone: None,
            department_id: None,
            company_id: Some(Uuid::new_v4()),
            status: "active".into(),
            created_at: ts(),
            updated_at: ts(),
        };
        let back = rt(&e);
        assert!(back.phone.is_none());
        assert!(back.department_id.is_none());
    }

    #[test]
    fn hrm_department_roundtrip() {
        let d = HrmDepartment {
            id: Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap(),
            name: "Engineering".into(),
            description: Some("Dev team".into()),
            company_id: Some(Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap()),
            parent_id: None,
            created_at: ts(),
            updated_at: ts(),
        };
        let back = rt(&d);
        assert_eq!(back.name, "Engineering");
        assert_eq!(back.description.as_deref(), Some("Dev team"));
        assert!(back.parent_id.is_none());
    }

    #[test]
    fn hrm_company_roundtrip() {
        let c = HrmCompany {
            id: Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap(),
            name: "TOPEMS Inc.".into(),
            code: "TOPEMS".into(),
            description: None,
            created_at: ts(),
            updated_at: ts(),
        };
        let back = rt(&c);
        assert_eq!(back.name, "TOPEMS Inc.");
        assert_eq!(back.code, "TOPEMS");
        assert!(back.description.is_none());
    }

    #[test]
    fn hrm_attendance_stats_roundtrip() {
        let s = HrmAttendanceStats {
            total_days: 22,
            present_days: 20,
            absent_days: 1,
            late_days: 1,
            overtime_hours: 8.5,
            total_work_hours: 176.0,
        };
        let back = rt(&s);
        assert_eq!(back.total_days, 22);
        assert_eq!(back.present_days, 20);
        assert_eq!(back.absent_days, 1);
        assert_eq!(back.late_days, 1);
        assert!((back.overtime_hours - 8.5).abs() < 0.001);
        assert!((back.total_work_hours - 176.0).abs() < 0.001);
    }

    #[test]
    fn hrm_directory_entry_accepts_snake_and_camel_wire() {
        // HRM 服务端 DirectoryEntry 未做 camelCase 重命名，线上报文为 snake_case；
        // 客户端 DTO 历史上按 camelCase 声明，需同时兼容两种线格式。
        let snake = r#"{
            "items": [{
                "user_id": "56f4256f-369a-427b-9094-bff0c2a684f9",
                "employee_id": "1dd40c21-0d97-4d74-a1f0-bbba719ebc08",
                "name": "Administrator",
                "department_id": null,
                "department_name": null,
                "position": null,
                "avatar_url": null
            }],
            "total": 1,
            "page": 1,
            "pageSize": 20,
            "totalPages": 1
        }"#;
        let page: HrmDirectoryPage = serde_json::from_str(snake).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items.len(), 1);
        assert_eq!(
            page.items[0].user_id,
            Uuid::parse_str("56f4256f-369a-427b-9094-bff0c2a684f9").unwrap()
        );
        assert_eq!(page.items[0].name, "Administrator");
        assert!(page.items[0].department_name.is_none());

        let camel = r#"{
            "items": [{
                "userId": "56f4256f-369a-427b-9094-bff0c2a684f9",
                "employeeId": "1dd40c21-0d97-4d74-a1f0-bbba719ebc08",
                "name": "X",
                "departmentName": "研发部"
            }],
            "total": 1
        }"#;
        let page2: HrmDirectoryPage = serde_json::from_str(camel).unwrap();
        assert_eq!(page2.items[0].name, "X");
        assert_eq!(page2.items[0].department_name.as_deref(), Some("研发部"));
    }
}
