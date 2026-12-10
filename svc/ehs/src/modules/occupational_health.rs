//! Occupational health records - Physical exams, health plans, contraindications, and follow-up

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::*,
    Extension, Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgRow;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use uuid::Uuid;

use crate::shared::permission::{dual_scope, open_read_scope, open_write_scope};
use crate::shared::AppState;

/// 统计查询：租户通道显式绑定 tenant_id，系统通道显式不带 tenant_id 谓词。
async fn oh_count(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    sql: String,
    tenant: Option<Uuid>,
) -> i64 {
    let mut q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql));
    if let Some(t) = tenant {
        q = q.bind(t);
    }
    match q.fetch_one(&mut *scope).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "职业健康统计计数查询失败，按 0 计");
            0
        }
    }
}

// ── 写接口共用：编号生成与行映射 ──

/// 业务日期按 UTC+8 计，避免容器时区把单号打到前一天。
fn ehs_today() -> String {
    (Utc::now() + chrono::Duration::hours(8))
        .format("%Y%m%d")
        .to_string()
}

/// 生成 `<前缀>-<日期>-<当天序号>`，序号取当天最大已有号 +1，避免与历史数据撞号。
async fn next_serial(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    table: &str,
    column: &str,
    prefix: &str,
    tenant: Uuid,
) -> Option<String> {
    let like = format!("{}-{}-%", prefix, ehs_today());
    let sql = format!(
        "SELECT COALESCE(MAX(NULLIF(regexp_replace({column}, '^.*-', ''), '')::int), 0) \
         FROM {table} WHERE tenant_id = $1 AND {column} LIKE $2"
    );
    match sqlx::query_scalar::<_, i32>(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .bind(&like)
        .fetch_one(&mut *scope)
        .await
    {
        Ok(max) => Some(format!("{}-{}-{:03}", prefix, ehs_today(), max + 1)),
        Err(e) => {
            tracing::error!(error = %e, table = %table, column = %column, "职业健康流水号查询失败，拒绝生成单号");
            None
        }
    }
}

fn exam_plan_from_row(row: &PgRow) -> HealthExamPlan {
    HealthExamPlan {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        plan_no: row
            .try_get::<Option<String>, _>("plan_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        title: row
            .try_get::<Option<String>, _>("title")
            .ok()
            .flatten()
            .unwrap_or_default(),
        description: row.try_get("description").ok().flatten(),
        exam_type: row
            .try_get::<Option<String>, _>("exam_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        plan_date: row.try_get("plan_date").ok().flatten(),
        end_date: row.try_get("end_date").ok().flatten(),
        location: row.try_get("location").ok().flatten(),
        hospital: row.try_get("hospital").ok().flatten(),
        participants_count: row.try_get("participants_count").ok().flatten(),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "planned".to_string()),
        organizer: row.try_get("organizer").ok().flatten(),
        created_at: row.try_get("created_at").ok(),
        updated_at: row.try_get("updated_at").ok(),
        tenant_id: Uuid::parse_str(
            &row.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    }
}

fn exam_record_from_row(row: &PgRow) -> HealthExamRecord {
    let abnormal_items: Option<Vec<String>> = row
        .try_get::<Option<serde_json::Value>, _>("abnormal_items")
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok());
    HealthExamRecord {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_no: row
            .try_get::<Option<String>, _>("record_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        plan_id: row.try_get("plan_id").ok().flatten(),
        employee_id: row
            .try_get::<Option<String>, _>("employee_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_name: row
            .try_get::<Option<String>, _>("employee_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        department: row.try_get("department").ok().flatten(),
        position: row.try_get("position").ok().flatten(),
        exam_type: row
            .try_get::<Option<String>, _>("exam_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        exam_date: row.try_get("exam_date").ok().flatten(),
        hospital: row.try_get("hospital").ok().flatten(),
        overall_result: row
            .try_get::<Option<String>, _>("overall_result")
            .ok()
            .flatten()
            .unwrap_or_default(),
        blood_pressure: row.try_get("blood_pressure").ok().flatten(),
        heart_rate: row.try_get("heart_rate").ok().flatten(),
        vision: row.try_get("vision").ok().flatten(),
        hearing: row.try_get("hearing").ok().flatten(),
        lung_function: row.try_get("lung_function").ok().flatten(),
        liver_function: row.try_get("liver_function").ok().flatten(),
        kidney_function: row.try_get("kidney_function").ok().flatten(),
        blood_routine: row.try_get("blood_routine").ok().flatten(),
        urine_routine: row.try_get("urine_routine").ok().flatten(),
        chest_xray: row.try_get("chest_xray").ok().flatten(),
        ecg: row.try_get("ecg").ok().flatten(),
        abnormal_items,
        diagnosis: row.try_get("diagnosis").ok().flatten(),
        doctor_advice: row.try_get("doctor_advice").ok().flatten(),
        doctor: row.try_get("doctor").ok().flatten(),
        attachments: row
            .try_get::<Option<serde_json::Value>, _>("attachments")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok()),
        created_at: row.try_get("created_at").ok(),
        updated_at: row.try_get("updated_at").ok(),
        tenant_id: Uuid::parse_str(
            &row.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    }
}

fn contraindication_from_row(row: &PgRow) -> Contraindication {
    Contraindication {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_id: row
            .try_get::<Option<String>, _>("employee_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_name: row
            .try_get::<Option<String>, _>("employee_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        department: row.try_get("department").ok().flatten(),
        position: row.try_get("position").ok().flatten(),
        contraindication_type: row
            .try_get::<Option<String>, _>("contraindication_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        description: row.try_get("description").ok().flatten(),
        diagnosed_at: row.try_get("diagnosed_at").ok().flatten(),
        hospital: row.try_get("hospital").ok().flatten(),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "active".to_string()),
        work_restriction: row.try_get("work_restriction").ok().flatten(),
        advised_position: row.try_get("advised_position").ok().flatten(),
        follow_up_date: row.try_get("follow_up_date").ok().flatten(),
        remarks: row.try_get("remarks").ok().flatten(),
        created_at: row.try_get("created_at").ok(),
        updated_at: row.try_get("updated_at").ok(),
        tenant_id: Uuid::parse_str(
            &row.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    }
}

const EXAM_PLAN_COLUMNS: &str = "id::text AS id, plan_no, title, description, exam_type, \
     plan_date::text AS plan_date, end_date::text AS end_date, location, hospital, \
     participants_count, status, organizer, created_at, updated_at, tenant_id::text AS tenant_id";

const EXAM_RECORD_COLUMNS: &str =
    "id::text AS id, record_no, plan_id::text AS plan_id, employee_id, \
     employee_name, department, position, exam_type, exam_date::text AS exam_date, hospital, \
     overall_result, blood_pressure, heart_rate, vision, hearing, lung_function, liver_function, \
     kidney_function, blood_routine, urine_routine, chest_xray, ecg, abnormal_items, diagnosis, \
     doctor_advice, doctor, attachments, created_at, updated_at, tenant_id::text AS tenant_id";

const CONTRAINDICATION_COLUMNS: &str =
    "id::text AS id, employee_id, employee_name, department, position, \
     contraindication_type, description, diagnosed_at::text AS diagnosed_at, hospital, status, \
     work_restriction, advised_position, follow_up_date::text AS follow_up_date, remarks, \
     created_at, updated_at, tenant_id::text AS tenant_id";

/// 表单清空数字字段时会提交 `""`，serde 对 `Option<i32>` 直接报类型错误。
/// 这里同时接受数字、数字字符串和空值，避免用户清空后无法保存。
fn de_opt_i32<'de, D>(deserializer: D) -> Result<Option<i32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match raw {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Number(n)) => {
            n.as_i64().map(|v| i32::try_from(v).unwrap_or(i32::MAX))
        }
        Some(serde_json::Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                t.parse::<i32>().ok()
            }
        }
        _ => None,
    })
}

#[derive(Debug, Deserialize, Default)]
pub struct ExamPlanQuery {
    pub status: Option<String>,
    pub exam_type: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ExamRecordQuery {
    pub status: Option<String>,
    pub exam_type: Option<String>,
    pub employee_id: Option<String>,
    pub plan_id: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ContraindicationQuery {
    pub status: Option<String>,
    pub employee_id: Option<String>,
    pub keyword: Option<String>,
}

/// 拼 ` AND col = 'value'` 片段；关键字过滤走 ILIKE，单引号转义防注入。
fn eq_filter(col: &str, value: Option<&str>) -> String {
    match value
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "all")
    {
        Some(v) => format!(" AND {col} = '{}'", v.replace('\'', "''")),
        None => String::new(),
    }
}

fn like_filter(columns: &[&str], value: Option<&str>) -> String {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => {
            let needle = format!("%{}%", v.replace('\'', "''"));
            let clauses: Vec<String> = columns
                .iter()
                .map(|c| format!("{c} ILIKE '{needle}'"))
                .collect();
            format!(" AND ({})", clauses.join(" OR "))
        }
        None => String::new(),
    }
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/occupational-health/contraindications",
            get(list_contraindications).post(create_contraindication),
        )
        .route(
            "/occupational-health/contraindications/{id}",
            get(get_contraindication)
                .put(update_contraindication)
                .delete(delete_contraindication),
        )
        .route(
            "/occupational-health/statistics",
            get(get_health_statistics),
        )
        .route(
            "/occupational-health/check-plans",
            get(list_exam_plans).post(create_exam_plan),
        )
        .route(
            "/occupational-health/check-plans/{id}",
            get(get_exam_plan)
                .put(update_exam_plan)
                .delete(delete_exam_plan),
        )
        .route(
            "/occupational-health/check-records",
            get(list_exam_records).post(create_exam_record),
        )
        .route(
            "/occupational-health/check-records/{id}",
            get(get_exam_record)
                .put(update_exam_record)
                .delete(delete_exam_record),
        )
        // 契约与前端（apps/web api/ehs/occupationalHealth.ts）用 exam-plans / exam-records，
        // 历史路由是 check-plans / check-records。此处保留两套别名，避免前端 404。
        .route(
            "/occupational-health/exam-plans",
            get(list_exam_plans_alias).post(create_exam_plan_alias),
        )
        .route(
            "/occupational-health/exam-plans/{id}",
            get(get_exam_plan_alias)
                .put(update_exam_plan_alias)
                .delete(delete_exam_plan_alias),
        )
        .route(
            "/occupational-health/exam-records",
            get(list_exam_records_alias).post(create_exam_record_alias),
        )
        .route(
            "/occupational-health/exam-records/{id}",
            get(get_exam_record_alias)
                .put(update_exam_record_alias)
                .delete(delete_exam_record_alias),
        )
        .route(
            "/occupational-health/records",
            get(list_health_records).post(create_health_record),
        )
        .route(
            "/occupational-health/records/{id}",
            get(get_health_record)
                .put(update_health_record)
                .delete(delete_health_record),
        )
}

#[derive(Debug, Deserialize)]
pub struct HealthQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub status: Option<String>,
    pub employee_id: Option<String>,
    pub exam_type: Option<String>,
    pub year: Option<i32>,
}

/// 健康档案（对齐前端 apps/web/src/api/ehs/types/health.ts HealthRecord）
#[derive(Debug, Serialize)]
pub struct HealthRecord {
    pub id: String,
    pub record_no: String,
    pub employee_id: String,
    pub employee_name: String,
    pub gender: Option<String>,
    pub birthday: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub workplace: Option<String>,
    pub hazard_factors: Option<Vec<String>>,
    pub blood_type: Option<String>,
    pub allergy_history: Option<String>,
    pub medical_history: Option<String>,
    pub contact_info: Option<String>,
    pub status: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateHealthRecordRequest {
    pub employee_id: String,
    pub employee_name: String,
    pub gender: Option<String>,
    pub birthday: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub workplace: Option<String>,
    pub hazard_factors: Option<Vec<String>>,
    pub blood_type: Option<String>,
    pub allergy_history: Option<String>,
    pub medical_history: Option<String>,
    pub contact_info: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateHealthRecordRequest {
    pub employee_name: Option<String>,
    pub gender: Option<String>,
    pub birthday: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub workplace: Option<String>,
    pub hazard_factors: Option<Vec<String>>,
    pub blood_type: Option<String>,
    pub allergy_history: Option<String>,
    pub medical_history: Option<String>,
    pub contact_info: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HealthExamPlan {
    pub id: String,
    pub plan_no: String,
    pub title: String,
    pub description: Option<String>,
    pub exam_type: String,
    pub plan_date: Option<String>,
    pub end_date: Option<String>,
    pub location: Option<String>,
    pub hospital: Option<String>,
    pub participants_count: Option<i32>,
    pub status: String,
    pub organizer: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct HealthExamRecord {
    pub id: String,
    pub record_no: String,
    pub plan_id: Option<String>,
    pub employee_id: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub exam_type: String,
    pub exam_date: Option<String>,
    pub hospital: Option<String>,
    pub overall_result: String,
    pub blood_pressure: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i32")]
    pub heart_rate: Option<i32>,
    pub vision: Option<String>,
    pub hearing: Option<String>,
    pub lung_function: Option<String>,
    pub liver_function: Option<String>,
    pub kidney_function: Option<String>,
    pub blood_routine: Option<String>,
    pub urine_routine: Option<String>,
    pub chest_xray: Option<String>,
    pub ecg: Option<String>,
    pub abnormal_items: Option<Vec<String>>,
    pub diagnosis: Option<String>,
    pub doctor_advice: Option<String>,
    pub doctor: Option<String>,
    pub attachments: Option<Vec<String>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct Contraindication {
    pub id: String,
    pub employee_id: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub contraindication_type: String,
    pub description: Option<String>,
    pub diagnosed_at: Option<String>,
    pub hospital: Option<String>,
    pub status: String,
    pub work_restriction: Option<String>,
    pub advised_position: Option<String>,
    pub follow_up_date: Option<String>,
    pub remarks: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct HealthAbnormality {
    pub id: String,
    pub record_id: String,
    pub employee_id: String,
    pub employee_name: String,
    pub item_name: String,
    pub item_result: Option<String>,
    pub reference_range: Option<String>,
    pub severity: Option<String>,
    pub status: String,
    pub follow_up_advice: Option<String>,
    pub follow_up_date: Option<String>,
    pub follow_up_result: Option<String>,
    pub responsible_person: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct HealthArchive {
    pub employee_id: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub total_exams: i32,
    pub last_exam_date: Option<String>,
    pub last_exam_result: Option<String>,
    pub exam_records: Vec<HealthExamRecord>,
    pub contraindications: Vec<Contraindication>,
    pub abnormalities: Vec<HealthAbnormality>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct HealthStatistics {
    pub total_employees: i32,
    pub exam_planned: i32,
    pub exam_completed: i32,
    pub normal_count: i32,
    pub abnormal_count: i32,
    pub contraindication_count: i32,
    pub by_department: Vec<serde_json::Value>,
    pub by_abnormality_type: Vec<serde_json::Value>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateExamPlanRequest {
    pub title: String,
    pub description: Option<String>,
    pub exam_type: String,
    pub plan_date: Option<String>,
    pub end_date: Option<String>,
    pub location: Option<String>,
    pub hospital: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i32")]
    pub participants_count: Option<i32>,
    pub organizer: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateExamPlanRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub exam_type: Option<String>,
    pub plan_date: Option<String>,
    pub end_date: Option<String>,
    pub location: Option<String>,
    pub hospital: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i32")]
    pub participants_count: Option<i32>,
    pub status: Option<String>,
    pub organizer: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateExamRecordRequest {
    pub plan_id: Option<String>,
    pub employee_id: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub exam_type: String,
    pub exam_date: Option<String>,
    pub hospital: Option<String>,
    pub overall_result: String,
    pub blood_pressure: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i32")]
    pub heart_rate: Option<i32>,
    pub vision: Option<String>,
    pub hearing: Option<String>,
    pub lung_function: Option<String>,
    pub liver_function: Option<String>,
    pub kidney_function: Option<String>,
    pub blood_routine: Option<String>,
    pub urine_routine: Option<String>,
    pub chest_xray: Option<String>,
    pub ecg: Option<String>,
    pub abnormal_items: Option<Vec<String>>,
    pub diagnosis: Option<String>,
    pub doctor_advice: Option<String>,
    pub doctor: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateExamRecordRequest {
    pub plan_id: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub exam_date: Option<String>,
    pub hospital: Option<String>,
    pub overall_result: Option<String>,
    pub blood_pressure: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i32")]
    pub heart_rate: Option<i32>,
    pub vision: Option<String>,
    pub hearing: Option<String>,
    pub lung_function: Option<String>,
    pub liver_function: Option<String>,
    pub kidney_function: Option<String>,
    pub blood_routine: Option<String>,
    pub urine_routine: Option<String>,
    pub chest_xray: Option<String>,
    pub ecg: Option<String>,
    pub abnormal_items: Option<Vec<String>>,
    pub diagnosis: Option<String>,
    pub doctor_advice: Option<String>,
    pub doctor: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateContraindicationRequest {
    pub employee_id: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub contraindication_type: String,
    pub description: Option<String>,
    pub diagnosed_at: Option<String>,
    pub hospital: Option<String>,
    pub work_restriction: Option<String>,
    pub advised_position: Option<String>,
    pub follow_up_date: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateContraindicationRequest {
    pub contraindication_type: Option<String>,
    pub description: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub diagnosed_at: Option<String>,
    pub hospital: Option<String>,
    pub status: Option<String>,
    pub work_restriction: Option<String>,
    pub advised_position: Option<String>,
    pub follow_up_date: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAbnormalityRequest {
    pub severity: Option<String>,
    pub status: Option<String>,
    pub follow_up_advice: Option<String>,
    pub follow_up_date: Option<String>,
    pub follow_up_result: Option<String>,
    pub responsible_person: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    path = "/api/ehs/occupational-health/check-plans",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_exam_plans(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ExamPlanQuery>,
) -> ApiResponse<Vec<HealthExamPlan>> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let extra = format!(
        "{}{}{}",
        eq_filter("status", q.status.as_deref()),
        eq_filter("exam_type", q.exam_type.as_deref()),
        like_filter(&["title", "plan_no", "organizer"], q.keyword.as_deref()),
    );
    let sql = format!(
        r#"SELECT id::text AS id, plan_no, title, description, exam_type,
                  plan_date::text AS plan_date, end_date::text AS end_date,
                  location, hospital, participants_count, status, organizer,
                  created_at, updated_at, tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_health_exam_plans WHERE {} {} ORDER BY plan_date DESC NULLS LAST"#,
        tenant_filter, extra
    );
    let rows = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list exam plans: {}", e);
            return ApiResponse::server_error("体检计划列表获取失败");
        }
    };
    let list: Vec<HealthExamPlan> = rows
        .iter()
        .map(|r| HealthExamPlan {
            id: r
                .try_get::<Option<String>, _>("id")
                .ok()
                .flatten()
                .unwrap_or_default(),
            plan_no: r
                .try_get::<Option<String>, _>("plan_no")
                .ok()
                .flatten()
                .unwrap_or_default(),
            title: r
                .try_get::<Option<String>, _>("title")
                .ok()
                .flatten()
                .unwrap_or_default(),
            description: r.try_get("description").ok().flatten(),
            exam_type: r
                .try_get::<Option<String>, _>("exam_type")
                .ok()
                .flatten()
                .unwrap_or_default(),
            plan_date: r.try_get("plan_date").ok().flatten(),
            end_date: r.try_get("end_date").ok().flatten(),
            location: r.try_get("location").ok().flatten(),
            hospital: r.try_get("hospital").ok().flatten(),
            participants_count: r.try_get("participants_count").ok().flatten(),
            status: r
                .try_get("status")
                .unwrap_or_else(|_| "planned".to_string()),
            organizer: r.try_get("organizer").ok().flatten(),
            created_at: None,
            updated_at: None,
            tenant_id: Uuid::parse_str(
                &r.try_get::<Option<String>, _>("tenant_id")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        })
        .collect();
    tracing::debug!("Listed {} exam plans (real DB)", list.len());
    ApiResponse::success(list, "获取体检计划列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:plan:write"])),
    path = "/api/ehs/occupational-health/check-plans",
    request_body = CreateExamPlanRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_exam_plan(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateExamPlanRequest>,
) -> ApiResponse<HealthExamPlan> {
    if req.title.trim().is_empty() {
        return ApiResponse::bad_request("体检计划名称不能为空");
    }
    if req.exam_type.trim().is_empty() {
        return ApiResponse::bad_request("体检类型不能为空");
    }
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let plan_no = match next_serial(
        &mut scope,
        "ehs.qa_ehs_health_exam_plans",
        "plan_no",
        "HEP",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("体检计划编号生成失败，请重试"),
    };
    let sql = format!(
        "INSERT INTO ehs.qa_ehs_health_exam_plans
            (plan_no, title, description, exam_type, plan_date, end_date, location, hospital,
             participants_count, status, organizer, tenant_id)
         VALUES ($1, $2, $3, $4, NULLIF($5::text, '')::date, NULLIF($6::text, '')::date,
                 $7, $8, $9::int, 'planned', $10, $11)
         RETURNING {EXAM_PLAN_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&plan_no)
        .bind(&req.title)
        .bind(&req.description)
        .bind(&req.exam_type)
        .bind(&req.plan_date)
        .bind(&req.end_date)
        .bind(&req.location)
        .bind(&req.hospital)
        .bind(req.participants_count)
        .bind(&req.organizer)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create exam plan: {}", e);
            return ApiResponse::server_error("体检计划创建失败");
        }
    };
    let plan = exam_plan_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit exam plan create: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(plan, "体检计划创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    path = "/api/ehs/occupational-health/check-plans/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_exam_plan(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HealthExamPlan> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_clause = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let sql = format!(
        r#"SELECT id::text AS id, plan_no, title, description, exam_type,
                  plan_date::text AS plan_date, end_date::text AS end_date,
                  location, hospital, participants_count, status, organizer,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_health_exam_plans WHERE id = $1::uuid AND {}"#,
        tenant_clause
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("体检计划不存在"),
        Err(e) => {
            tracing::error!("Failed to get exam plan {}: {}", id, e);
            return ApiResponse::server_error("体检计划获取失败");
        }
    };
    let plan = HealthExamPlan {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        plan_no: row
            .try_get::<Option<String>, _>("plan_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        title: row
            .try_get::<Option<String>, _>("title")
            .ok()
            .flatten()
            .unwrap_or_default(),
        description: row.try_get("description").ok().flatten(),
        exam_type: row
            .try_get::<Option<String>, _>("exam_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        plan_date: row.try_get("plan_date").ok().flatten(),
        end_date: row.try_get("end_date").ok().flatten(),
        location: row.try_get("location").ok().flatten(),
        hospital: row.try_get("hospital").ok().flatten(),
        participants_count: row.try_get("participants_count").ok().flatten(),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "planned".to_string()),
        organizer: row.try_get("organizer").ok().flatten(),
        created_at: None,
        updated_at: None,
        tenant_id: Uuid::parse_str(
            &row.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    };
    tracing::debug!("Got exam plan from real DB: {}", id);
    ApiResponse::success(plan, "获取体检计划详情成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:plan:write"])),
    path = "/api/ehs/occupational-health/check-plans/{id}",
    request_body = UpdateExamPlanRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_exam_plan(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateExamPlanRequest>,
) -> ApiResponse<HealthExamPlan> {
    if let Some(t) = req.title.as_deref() {
        if t.trim().is_empty() {
            return ApiResponse::bad_request("体检计划名称不能为空");
        }
    }
    if let Some(s) = req.status.as_deref() {
        if !matches!(s, "planned" | "ongoing" | "completed" | "cancelled") {
            return ApiResponse::bad_request("体检计划状态不合法");
        }
    }
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "UPDATE ehs.qa_ehs_health_exam_plans SET
            title = COALESCE($1::text, title),
            description = COALESCE($2::text, description),
            exam_type = COALESCE($3::text, exam_type),
            plan_date = COALESCE(NULLIF($4::text, '')::date, plan_date),
            end_date = COALESCE(NULLIF($5::text, '')::date, end_date),
            location = COALESCE($6::text, location),
            hospital = COALESCE($7::text, hospital),
            participants_count = COALESCE($8::int, participants_count),
            status = COALESCE($9::text, status),
            organizer = COALESCE($10::text, organizer),
            updated_at = now()
         WHERE id = $11::uuid AND deleted_at IS NULL AND tenant_id = $12
         RETURNING {EXAM_PLAN_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&req.title)
        .bind(&req.description)
        .bind(&req.exam_type)
        .bind(&req.plan_date)
        .bind(&req.end_date)
        .bind(&req.location)
        .bind(&req.hospital)
        .bind(req.participants_count)
        .bind(&req.status)
        .bind(&req.organizer)
        .bind(&id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("体检计划不存在"),
        Err(e) => {
            tracing::error!("Failed to update exam plan {}: {}", id, e);
            return ApiResponse::server_error("体检计划更新失败");
        }
    };
    let plan = exam_plan_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit exam plan update: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(plan, "体检计划更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:plan:write"])),
    path = "/api/ehs/occupational-health/check-plans/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_exam_plan(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let plan_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("计划 ID 不合法"),
    };
    let record_count: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_records \
         WHERE plan_id = $1 AND deleted_at IS NULL",
    )
    .bind(plan_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "体检计划关联记录数查询失败");
            return ApiResponse::server_error("体检计划记录校验失败，请重试");
        }
    };
    if record_count > 0 {
        return ApiResponse::bad_request("该计划下已有体检记录，请先删除记录后再删除计划");
    }
    let deleted = sqlx::query(
        "UPDATE ehs.qa_ehs_health_exam_plans SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2 RETURNING id::text AS id",
    )
    .bind(plan_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    match deleted {
        Ok(Some(_)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("Failed to commit exam plan delete: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
            ApiResponse::success((), "体检计划删除成功")
        }
        Ok(None) => ApiResponse::not_found("体检计划不存在"),
        Err(e) => {
            tracing::error!("Failed to delete exam plan {}: {}", id, e);
            ApiResponse::server_error("体检计划删除失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/check-records",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_exam_records(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ExamRecordQuery>,
) -> ApiResponse<Vec<HealthExamRecord>> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let extra = format!(
        "{}{}{}{}{}",
        eq_filter("exam_type", q.exam_type.as_deref()),
        eq_filter("employee_id", q.employee_id.as_deref()),
        eq_filter("overall_result", q.status.as_deref()),
        match q
            .plan_id
            .as_deref()
            .map(str::trim)
            .and_then(|v| Uuid::parse_str(v).ok())
        {
            Some(v) => format!(" AND plan_id = '{v}'::uuid"),
            None => String::new(),
        },
        like_filter(
            &["employee_name", "employee_id", "record_no", "department"],
            q.keyword.as_deref()
        ),
    );
    let sql = format!(
        r#"SELECT id::text AS id, record_no, plan_id::text AS plan_id, employee_id, employee_name,
                  department, position, exam_type, exam_date::text AS exam_date,
                  hospital, overall_result, blood_pressure, heart_rate, vision, hearing,
                  lung_function, liver_function, kidney_function, blood_routine, urine_routine,
                  chest_xray, ecg, abnormal_items, attachments, diagnosis, doctor_advice, doctor,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_health_exam_records WHERE {} {} ORDER BY exam_date DESC NULLS LAST"#,
        tenant_filter, extra
    );
    let rows = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list exam records: {}", e);
            return ApiResponse::server_error("体检记录列表获取失败");
        }
    };
    let list: Vec<HealthExamRecord> = rows.iter().map(exam_record_from_row).collect();
    tracing::debug!("Listed {} exam records (real DB)", list.len());
    ApiResponse::success(list, "获取体检记录列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-health/check-records",
    request_body = CreateExamRecordRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_exam_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateExamRecordRequest>,
) -> ApiResponse<HealthExamRecord> {
    if req.employee_id.trim().is_empty() {
        return ApiResponse::bad_request("员工工号不能为空");
    }
    if req.employee_name.trim().is_empty() {
        return ApiResponse::bad_request("员工姓名不能为空");
    }
    if req.exam_type.trim().is_empty() {
        return ApiResponse::bad_request("体检类型不能为空");
    }
    if req.overall_result.trim().is_empty() {
        return ApiResponse::bad_request("总体结论不能为空");
    }
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let plan_uuid = match req.plan_id.as_deref() {
        Some(p) if !p.trim().is_empty() => match Uuid::parse_str(p) {
            Ok(v) => Some(v),
            Err(_) => return ApiResponse::bad_request("所属体检计划 ID 不合法"),
        },
        _ => None,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    if let Some(pid) = plan_uuid {
        let exists: i64 = match sqlx::query_scalar(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_plans \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(pid)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("体检计划存在性检查失败: {}", e);
                return ApiResponse::server_error("查询体检计划失败");
            }
        };
        if exists == 0 {
            return ApiResponse::bad_request("所属体检计划不存在");
        }
    }
    let record_no = match next_serial(
        &mut scope,
        "ehs.qa_ehs_health_exam_records",
        "record_no",
        "HER",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("体检记录编号生成失败，请重试"),
    };
    let abnormal_items = req
        .abnormal_items
        .as_ref()
        .map(|v| serde_json::json!(v))
        .unwrap_or_else(|| serde_json::json!([]));
    let sql = format!(
        "INSERT INTO ehs.qa_ehs_health_exam_records
            (record_no, plan_id, employee_id, employee_name, department, position, exam_type,
             exam_date, hospital, overall_result, blood_pressure, heart_rate, vision, hearing,
             lung_function, liver_function, kidney_function, blood_routine, urine_routine,
             chest_xray, ecg, abnormal_items, diagnosis, doctor_advice, doctor, tenant_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULLIF($8::text, '')::date, $9, $10, $11,
                 $12::int, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22::jsonb, $23, $24,
                 $25, $26)
         RETURNING {EXAM_RECORD_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&record_no)
        .bind(plan_uuid)
        .bind(&req.employee_id)
        .bind(&req.employee_name)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.exam_type)
        .bind(&req.exam_date)
        .bind(&req.hospital)
        .bind(&req.overall_result)
        .bind(&req.blood_pressure)
        .bind(req.heart_rate)
        .bind(&req.vision)
        .bind(&req.hearing)
        .bind(&req.lung_function)
        .bind(&req.liver_function)
        .bind(&req.kidney_function)
        .bind(&req.blood_routine)
        .bind(&req.urine_routine)
        .bind(&req.chest_xray)
        .bind(&req.ecg)
        .bind(abnormal_items)
        .bind(&req.diagnosis)
        .bind(&req.doctor_advice)
        .bind(&req.doctor)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create exam record: {}", e);
            return ApiResponse::server_error("体检记录创建失败");
        }
    };
    let record = exam_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit exam record create: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "体检记录创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/check-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_exam_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HealthExamRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_clause = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let sql = format!(
        r#"SELECT id::text AS id, record_no, plan_id::text AS plan_id, employee_id, employee_name,
                  department, position, exam_type, exam_date::text AS exam_date,
                  hospital, overall_result, blood_pressure, heart_rate, vision, hearing,
                  lung_function, liver_function, kidney_function, blood_routine, urine_routine,
                  chest_xray, ecg, abnormal_items, attachments, diagnosis, doctor_advice, doctor,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_health_exam_records WHERE id = $1::uuid AND {}"#,
        tenant_clause
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("体检记录不存在"),
        Err(e) => {
            tracing::error!("Failed to get exam record {}: {}", id, e);
            return ApiResponse::server_error("体检记录获取失败");
        }
    };
    let rec = exam_record_from_row(&row);
    tracing::debug!("Got exam record from real DB: {}", id);
    ApiResponse::success(rec, "获取体检记录详情成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:update"])),
    path = "/api/ehs/occupational-health/check-records/{id}",
    request_body = UpdateExamRecordRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_exam_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateExamRecordRequest>,
) -> ApiResponse<HealthExamRecord> {
    let record_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("记录 ID 不合法"),
    };
    let plan_uuid = match req.plan_id.as_deref() {
        Some(p) if !p.trim().is_empty() => match Uuid::parse_str(p) {
            Ok(v) => Some(v),
            Err(_) => return ApiResponse::bad_request("所属体检计划 ID 不合法"),
        },
        _ => None,
    };
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    if let Some(pid) = plan_uuid {
        let exists: i64 = match sqlx::query_scalar(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_plans \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(pid)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("体检计划存在性检查失败: {}", e);
                return ApiResponse::server_error("查询体检计划失败");
            }
        };
        if exists == 0 {
            return ApiResponse::bad_request("所属体检计划不存在");
        }
    }
    let abnormal_items = req.abnormal_items.as_ref().map(|v| serde_json::json!(v));
    let sql = format!(
        "UPDATE ehs.qa_ehs_health_exam_records SET
            plan_id = COALESCE($1::uuid, plan_id),
            department = COALESCE($2::text, department),
            position = COALESCE($3::text, position),
            exam_date = COALESCE(NULLIF($4::text, '')::date, exam_date),
            hospital = COALESCE($5::text, hospital),
            overall_result = COALESCE($6::text, overall_result),
            blood_pressure = COALESCE($7::text, blood_pressure),
            heart_rate = COALESCE($8::int, heart_rate),
            vision = COALESCE($9::text, vision),
            hearing = COALESCE($10::text, hearing),
            lung_function = COALESCE($11::text, lung_function),
            liver_function = COALESCE($12::text, liver_function),
            kidney_function = COALESCE($13::text, kidney_function),
            blood_routine = COALESCE($14::text, blood_routine),
            urine_routine = COALESCE($15::text, urine_routine),
            chest_xray = COALESCE($16::text, chest_xray),
            ecg = COALESCE($17::text, ecg),
            abnormal_items = COALESCE($18::jsonb, abnormal_items),
            diagnosis = COALESCE($19::text, diagnosis),
            doctor_advice = COALESCE($20::text, doctor_advice),
            doctor = COALESCE($21::text, doctor),
            updated_at = now()
         WHERE id = $22::uuid AND deleted_at IS NULL AND tenant_id = $23
         RETURNING {EXAM_RECORD_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(plan_uuid)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.exam_date)
        .bind(&req.hospital)
        .bind(&req.overall_result)
        .bind(&req.blood_pressure)
        .bind(req.heart_rate)
        .bind(&req.vision)
        .bind(&req.hearing)
        .bind(&req.lung_function)
        .bind(&req.liver_function)
        .bind(&req.kidney_function)
        .bind(&req.blood_routine)
        .bind(&req.urine_routine)
        .bind(&req.chest_xray)
        .bind(&req.ecg)
        .bind(abnormal_items)
        .bind(&req.diagnosis)
        .bind(&req.doctor_advice)
        .bind(&req.doctor)
        .bind(record_id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("体检记录不存在"),
        Err(e) => {
            tracing::error!("Failed to update exam record {}: {}", id, e);
            return ApiResponse::server_error("体检记录更新失败");
        }
    };
    let record = exam_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit exam record update: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "体检记录更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/occupational-health/check-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_exam_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let record_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("记录 ID 不合法"),
    };
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let deleted = sqlx::query(
        "UPDATE ehs.qa_ehs_health_exam_records SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2 RETURNING id::text AS id",
    )
    .bind(record_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    match deleted {
        Ok(Some(_)) => {
            // 记录下的异常项一并软删，避免残留孤儿数据继续出现在跟进列表里。
            if let Err(e) = sqlx::query(
                "UPDATE ehs.qa_ehs_health_abnormalities \
                 SET deleted_at = now(), updated_at = now() \
                 WHERE record_id = $1 AND deleted_at IS NULL",
            )
            .bind(record_id)
            .execute(&mut scope)
            .await
            {
                tracing::warn!("Failed to cascade soft-delete abnormalities: {}", e);
            }
            if let Err(e) = scope.commit().await {
                tracing::error!("Failed to commit exam record delete: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
            ApiResponse::success((), "体检记录删除成功")
        }
        Ok(None) => ApiResponse::not_found("体检记录不存在"),
        Err(e) => {
            tracing::error!("Failed to delete exam record {}: {}", id, e);
            ApiResponse::server_error("体检记录删除失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/contraindications",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_contraindications(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ContraindicationQuery>,
) -> ApiResponse<Vec<Contraindication>> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let contra_extra = format!(
        "{}{}{}",
        eq_filter("status", q.status.as_deref()),
        eq_filter("employee_id", q.employee_id.as_deref()),
        like_filter(
            &["employee_name", "employee_id", "contraindication_type"],
            q.keyword.as_deref()
        ),
    );
    let sql = format!(
        r#"SELECT id::text AS id, employee_id, employee_name, department, position,
                  contraindication_type, description, diagnosed_at::text AS diagnosed_at,
                  hospital, status, work_restriction, advised_position,
                  follow_up_date::text AS follow_up_date, remarks,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_contraindications WHERE {} {} ORDER BY diagnosed_at DESC NULLS LAST"#,
        tenant_filter, contra_extra
    );
    let rows = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list contraindications: {}", e);
            return ApiResponse::server_error("职业禁忌症列表获取失败");
        }
    };
    let list: Vec<Contraindication> = rows
        .iter()
        .map(|r| Contraindication {
            id: r
                .try_get::<Option<String>, _>("id")
                .ok()
                .flatten()
                .unwrap_or_default(),
            employee_id: r
                .try_get::<Option<String>, _>("employee_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
            employee_name: r
                .try_get::<Option<String>, _>("employee_name")
                .ok()
                .flatten()
                .unwrap_or_default(),
            department: r.try_get("department").ok().flatten(),
            position: r.try_get("position").ok().flatten(),
            contraindication_type: r
                .try_get::<Option<String>, _>("contraindication_type")
                .ok()
                .flatten()
                .unwrap_or_default(),
            description: r.try_get("description").ok().flatten(),
            diagnosed_at: r.try_get("diagnosed_at").ok().flatten(),
            hospital: r.try_get("hospital").ok().flatten(),
            status: r.try_get("status").unwrap_or_else(|_| "active".to_string()),
            work_restriction: r.try_get("work_restriction").ok().flatten(),
            advised_position: r.try_get("advised_position").ok().flatten(),
            follow_up_date: r.try_get("follow_up_date").ok().flatten(),
            remarks: r.try_get("remarks").ok().flatten(),
            created_at: None,
            updated_at: None,
            tenant_id: Uuid::parse_str(
                &r.try_get::<Option<String>, _>("tenant_id")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        })
        .collect();
    tracing::debug!("Listed {} contraindications (real DB)", list.len());
    ApiResponse::success(list, "获取职业禁忌症列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-health/contraindications",
    request_body = CreateContraindicationRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_contraindication(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateContraindicationRequest>,
) -> ApiResponse<Contraindication> {
    if req.employee_id.trim().is_empty() {
        return ApiResponse::bad_request("员工工号不能为空");
    }
    if req.employee_name.trim().is_empty() {
        return ApiResponse::bad_request("员工姓名不能为空");
    }
    if req.contraindication_type.trim().is_empty() {
        return ApiResponse::bad_request("禁忌症类型不能为空");
    }
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "INSERT INTO ehs.qa_ehs_contraindications
            (employee_id, employee_name, department, position, contraindication_type, description,
             diagnosed_at, hospital, work_restriction, advised_position, follow_up_date, remarks,
             tenant_id)
         VALUES ($1, $2, $3, $4, $5, $6, NULLIF($7::text, '')::date, $8, $9, $10,
                 NULLIF($11::text, '')::date, $12, $13)
         RETURNING {CONTRAINDICATION_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&req.employee_id)
        .bind(&req.employee_name)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.contraindication_type)
        .bind(&req.description)
        .bind(&req.diagnosed_at)
        .bind(&req.hospital)
        .bind(&req.work_restriction)
        .bind(&req.advised_position)
        .bind(&req.follow_up_date)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create contraindication: {}", e);
            return ApiResponse::server_error("职业禁忌症创建失败");
        }
    };
    let item = contraindication_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit contraindication create: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(item, "职业禁忌症创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/contraindications/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "禁忌症记录 ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn get_contraindication(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<Contraindication> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_clause = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let sql = format!(
        r#"SELECT id::text AS id, employee_id, employee_name, department, position,
                  contraindication_type, description, diagnosed_at::text AS diagnosed_at,
                  hospital, status, work_restriction, advised_position,
                  follow_up_date::text AS follow_up_date, remarks,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_contraindications WHERE id = $1::uuid AND {}"#,
        tenant_clause
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("职业禁忌症不存在"),
        Err(e) => {
            tracing::error!("Failed to get contraindication {}: {}", id, e);
            return ApiResponse::server_error("职业禁忌症获取失败");
        }
    };
    let contra = Contraindication {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_id: row
            .try_get::<Option<String>, _>("employee_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_name: row
            .try_get::<Option<String>, _>("employee_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        department: row.try_get("department").ok().flatten(),
        position: row.try_get("position").ok().flatten(),
        contraindication_type: row
            .try_get::<Option<String>, _>("contraindication_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        description: row.try_get("description").ok().flatten(),
        diagnosed_at: row.try_get("diagnosed_at").ok().flatten(),
        hospital: row.try_get("hospital").ok().flatten(),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "active".to_string()),
        work_restriction: row.try_get("work_restriction").ok().flatten(),
        advised_position: row.try_get("advised_position").ok().flatten(),
        follow_up_date: row.try_get("follow_up_date").ok().flatten(),
        remarks: row.try_get("remarks").ok().flatten(),
        created_at: None,
        updated_at: None,
        tenant_id: Uuid::parse_str(
            &row.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    };
    tracing::debug!("Got contraindication from real DB: {}", id);
    ApiResponse::success(contra, "获取职业禁忌症成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-health/contraindications/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "禁忌症记录 ID")),
    request_body = CreateContraindicationRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_contraindication(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateContraindicationRequest>,
) -> ApiResponse<Contraindication> {
    if let Some(s) = req.status.as_deref() {
        if !matches!(s, "active" | "inactive" | "archived") {
            return ApiResponse::bad_request("职业禁忌症状态不合法");
        }
    }
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "UPDATE ehs.qa_ehs_contraindications SET
            contraindication_type = COALESCE($1::text, contraindication_type),
            description = COALESCE($2::text, description),
            department = COALESCE($3::text, department),
            position = COALESCE($4::text, position),
            diagnosed_at = COALESCE(NULLIF($5::text, '')::date, diagnosed_at),
            hospital = COALESCE($6::text, hospital),
            status = COALESCE($7::text, status),
            work_restriction = COALESCE($8::text, work_restriction),
            advised_position = COALESCE($9::text, advised_position),
            follow_up_date = COALESCE(NULLIF($10::text, '')::date, follow_up_date),
            remarks = COALESCE($11::text, remarks),
            updated_at = now()
         WHERE id = $12::uuid AND deleted_at IS NULL AND tenant_id = $13
         RETURNING {CONTRAINDICATION_COLUMNS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&req.contraindication_type)
        .bind(&req.description)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.diagnosed_at)
        .bind(&req.hospital)
        .bind(&req.status)
        .bind(&req.work_restriction)
        .bind(&req.advised_position)
        .bind(&req.follow_up_date)
        .bind(&req.remarks)
        .bind(&id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("职业禁忌症记录不存在"),
        Err(e) => {
            tracing::error!("Failed to update contraindication {}: {}", id, e);
            return ApiResponse::server_error("职业禁忌症更新失败");
        }
    };
    let item = contraindication_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit contraindication update: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(item, "职业禁忌症更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-health/contraindications/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "禁忌症记录 ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn delete_contraindication(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let contra_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("记录 ID 不合法"),
    };
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let deleted = sqlx::query(
        "UPDATE ehs.qa_ehs_contraindications SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2 RETURNING id::text AS id",
    )
    .bind(contra_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    match deleted {
        Ok(Some(_)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("Failed to commit contraindication delete: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
            ApiResponse::success((), "职业禁忌症删除成功")
        }
        Ok(None) => ApiResponse::not_found("职业禁忌症记录不存在"),
        Err(e) => {
            tracing::error!("Failed to delete contraindication {}: {}", id, e);
            ApiResponse::server_error("职业禁忌症删除失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/statistics",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn get_health_statistics(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<HealthStatistics> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational_health.get_health_statistics",
        "ehs.qa_ehs_health_exam_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational health scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant = tenant_scope.tenant_id();
    // 租户通道显式绑定 tenant_id；系统通道显式不带租户谓词。
    let tc = if tenant.is_some() {
        "tenant_id = $1::uuid AND deleted_at IS NULL"
    } else {
        "deleted_at IS NULL"
    };

    let total_employees = oh_count(
        &mut scope,
        format!("SELECT COUNT(*) FROM ehs.qa_ehs_employees WHERE {}", tc),
        tenant,
    )
    .await;
    let exam_planned = oh_count(
        &mut scope,
        format!(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_plans WHERE {}",
            tc
        ),
        tenant,
    )
    .await;
    let exam_completed = oh_count(
        &mut scope,
        format!(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_records WHERE {}",
            tc
        ),
        tenant,
    )
    .await;
    let normal_count = oh_count(
        &mut scope,
        format!(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_records WHERE {} AND overall_result = 'normal'",
            tc
        ),
        tenant,
    )
    .await;
    let abnormal_count = oh_count(
        &mut scope,
        format!(
            "SELECT COUNT(*) FROM ehs.qa_ehs_health_exam_records WHERE {} AND overall_result != 'normal'",
            tc
        ),
        tenant,
    )
    .await;
    let contraindication_count = oh_count(
        &mut scope,
        format!(
            "SELECT COUNT(*) FROM ehs.qa_ehs_contraindications WHERE {}",
            tc
        ),
        tenant,
    )
    .await;

    tracing::debug!(
        "Health stats (real DB): employees={}, planned={}, completed={}, normal={}, abnormal={}, contra={}",
        total_employees, exam_planned, exam_completed, normal_count, abnormal_count, contraindication_count
    );

    ApiResponse::success(
        HealthStatistics {
            total_employees: total_employees as i32,
            exam_planned: exam_planned as i32,
            exam_completed: exam_completed as i32,
            normal_count: normal_count as i32,
            abnormal_count: abnormal_count as i32,
            contraindication_count: contraindication_count as i32,
            by_department: Vec::new(),
            by_abnormality_type: Vec::new(),

            tenant_id: tenant.unwrap_or_default(),
        },
        "获取健康统计成功",
    )
}

// ---- health records（/occupational-health/records，接 ehs.health_records）----

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/records",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_health_records(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<HealthQuery>,
) -> ApiResponse<Vec<HealthRecord>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational_health.list_health_records",
        "ehs.health_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational health scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // 租户通道显式绑定 tenant_id；系统通道（超管跨租户）SQL 里显式不含任何 tenant_id 谓词。
    let mut params: Vec<String> = Vec::new();
    let (mut where_clause, filter_base) = match tenant_scope.tenant_id() {
        Some(_) => (
            String::from(" WHERE tenant_id = $1::uuid AND deleted_at IS NULL"),
            2,
        ),
        None => (String::from(" WHERE deleted_at IS NULL"), 1),
    };
    if let Some(s) = &q.status {
        where_clause.push_str(&format!(" AND status = ${}", params.len() + filter_base));
        params.push(s.clone());
    }
    if let Some(d) = &q.department {
        where_clause.push_str(&format!(
            " AND department = ${}",
            params.len() + filter_base
        ));
        params.push(d.clone());
    }
    if let Some(p) = &q.position {
        where_clause.push_str(&format!(" AND position = ${}", params.len() + filter_base));
        params.push(p.clone());
    }
    if let Some(search) = &q.search {
        where_clause.push_str(&format!(
            " AND (employee_name ILIKE ${} OR employee_id ILIKE ${} OR record_no ILIKE ${})",
            params.len() + filter_base,
            params.len() + filter_base + 1,
            params.len() + filter_base + 2
        ));
        let like = format!("%{search}%");
        params.push(like.clone());
        params.push(like.clone());
        params.push(like);
    }

    let sql = format!(
        r#"
        SELECT id::text AS id, record_no, employee_id, employee_name, gender,
               birth_date::text AS birthday, department, position, workplace,
               hazard_factors, blood_type,
               allergy_history AS allergy_history,
               medical_history, contact_info, status,
               created_at AS created_at, updated_at AS updated_at,
               tenant_id::text AS tenant_id
        FROM ehs.health_records
        {where_clause}
        ORDER BY created_at DESC
        LIMIT {page_size} OFFSET {offset}
        "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    for p in &params {
        query = query.bind(p);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list health records: {}", e);
            return ApiResponse::server_error("获取健康档案列表失败");
        }
    };
    let list: Vec<HealthRecord> = rows.iter().map(health_record_from_row).collect();
    ApiResponse::success(list, "获取健康档案列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-health/records",
    request_body = CreateHealthRecordRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_health_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateHealthRecordRequest>,
) -> ApiResponse<HealthRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_id = tenant;
    let record_no = format!("HR-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
    let hazard_factors: serde_json::Value = req
        .hazard_factors
        .map(|v| serde_json::to_value(v).unwrap_or_else(|_| serde_json::json!([])))
        .unwrap_or_else(|| serde_json::json!([]));
    let status = req.status.clone().unwrap_or_else(|| "active".to_string());

    let sql = r#"
        INSERT INTO ehs.health_records
            (record_no, employee_id, employee_name, gender, birth_date, department,
             position, workplace, hazard_factors, blood_type, allergy_history,
             medical_history, contact_info, status, tenant_id)
        VALUES ($1, $2, $3, $4, $5::timestamptz, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
        RETURNING id::text AS id, record_no, employee_id, employee_name, gender,
                  birth_date::text AS birthday, department, position, workplace,
                  hazard_factors, blood_type, allergy_history, medical_history,
                  contact_info, status, created_at AS created_at,
                  updated_at AS updated_at, tenant_id::text AS tenant_id
    "#;
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&record_no)
        .bind(&req.employee_id)
        .bind(&req.employee_name)
        .bind(&req.gender)
        .bind(&req.birthday)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.workplace)
        .bind(hazard_factors)
        .bind(&req.blood_type)
        .bind(&req.allergy_history)
        .bind(&req.medical_history)
        .bind(&req.contact_info)
        .bind(&status)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create health record: {}", e);
            return ApiResponse::server_error("健康档案创建失败");
        }
    };
    let record = health_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "健康档案创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-health/records/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "id")),
    responses((status = 200, description = "OK")),
)]
pub async fn get_health_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HealthRecord> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational_health.get_health_record",
        "ehs.health_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational health scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"
        SELECT id::text AS id, record_no, employee_id, employee_name, gender,
               birth_date::text AS birthday, department, position, workplace,
               hazard_factors, blood_type, allergy_history, medical_history,
               contact_info, status, created_at AS created_at,
               updated_at AS updated_at, tenant_id::text AS tenant_id
        FROM ehs.health_records
        WHERE id::text = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    } else {
        r#"
        SELECT id::text AS id, record_no, employee_id, employee_name, gender,
               birth_date::text AS birthday, department, position, workplace,
               hazard_factors, blood_type, allergy_history, medical_history,
               contact_info, status, created_at AS created_at,
               updated_at AS updated_at, tenant_id::text AS tenant_id
        FROM ehs.health_records
        WHERE id::text = $1 AND deleted_at IS NULL
        "#
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("健康档案不存在"),
        Err(e) => {
            tracing::error!("Failed to get health record: {}", e);
            return ApiResponse::server_error("获取健康档案失败");
        }
    };
    let record = health_record_from_row(&row);
    ApiResponse::success(record, "获取健康档案成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:update"])),
    path = "/api/ehs/occupational-health/records/{id}",
    request_body = UpdateHealthRecordRequest,
    tag = "ehs",
    params(("id" = String, Path, description = "id")),
    responses((status = 200, description = "OK")),
)]
pub async fn update_health_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateHealthRecordRequest>,
) -> ApiResponse<HealthRecord> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational_health.update_health_record",
        "ehs.health_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational health scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = req.employee_name {
        sets.push(format!("employee_name = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.gender {
        sets.push(format!("gender = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.birthday {
        sets.push(format!("birth_date = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.department {
        sets.push(format!("department = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.position {
        sets.push(format!("position = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.workplace {
        sets.push(format!("workplace = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.hazard_factors {
        sets.push(format!("hazard_factors = ${}", params.len() + 1));
        params.push(serde_json::to_string(&v).unwrap_or_else(|_| "[]".to_string()));
    }
    if let Some(v) = req.blood_type {
        sets.push(format!("blood_type = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.allergy_history {
        sets.push(format!("allergy_history = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.medical_history {
        sets.push(format!("medical_history = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.contact_info {
        sets.push(format!("contact_info = ${}", params.len() + 1));
        params.push(v);
    }
    if let Some(v) = req.status {
        sets.push(format!("status = ${}", params.len() + 1));
        params.push(v);
    }
    sets.push("updated_at = now()".to_string());
    let set_clause = sets.join(", ");
    let id_idx = params.len() + 1;
    let tenant_filter = if tenant_scope.tenant_id().is_some() {
        format!(" AND tenant_id = ${}::uuid", id_idx + 1)
    } else {
        String::new()
    };
    let sql = format!(
        r#"
        UPDATE ehs.health_records
        SET {set_clause}
        WHERE id::text = ${id_idx}{tenant_filter}
          AND deleted_at IS NULL
        RETURNING id::text AS id, record_no, employee_id, employee_name, gender,
                  birth_date::text AS birthday, department, position, workplace,
                  hazard_factors, blood_type, allergy_history, medical_history,
                  contact_info, status, created_at AS created_at,
                  updated_at AS updated_at, tenant_id::text AS tenant_id
        "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for p in &params {
        query = query.bind(p);
    }
    query = query.bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("健康档案不存在"),
        Err(e) => {
            tracing::error!("Failed to update health record: {}", e);
            return ApiResponse::server_error("健康档案更新失败");
        }
    };
    let record = health_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "健康档案更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/occupational-health/records/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "id")),
    responses((status = 200, description = "OK")),
)]
pub async fn delete_health_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational_health.delete_health_record",
        "ehs.health_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational health scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"
        UPDATE ehs.health_records
        SET deleted_at = now()
        WHERE id::text = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    } else {
        r#"
        UPDATE ehs.health_records
        SET deleted_at = now()
        WHERE id::text = $1 AND deleted_at IS NULL
        "#
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let result = match query.execute(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete health record: {}", e);
            return ApiResponse::server_error("健康档案删除失败");
        }
    };
    if result.rows_affected() == 0 {
        return ApiResponse::not_found("健康档案不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "健康档案删除成功")
}

/// ehs.health_records 行 → HealthRecord
fn health_record_from_row(r: &sqlx::postgres::PgRow) -> HealthRecord {
    let tenant_id: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    let hazard_factors: Option<serde_json::Value> = r.try_get("hazard_factors").ok().flatten();
    let hazard_factors = hazard_factors.and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|e| e.as_str().map(|s| s.to_string()))
                .collect::<Vec<String>>()
        })
    });
    HealthRecord {
        id: r
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_no: r
            .try_get::<Option<String>, _>("record_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_id: r
            .try_get::<Option<String>, _>("employee_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        employee_name: r
            .try_get::<Option<String>, _>("employee_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        gender: r.try_get("gender").ok().flatten(),
        birthday: r.try_get("birthday").ok().flatten(),
        department: r.try_get("department").ok().flatten(),
        position: r.try_get("position").ok().flatten(),
        workplace: r.try_get("workplace").ok().flatten(),
        hazard_factors,
        blood_type: r.try_get("blood_type").ok().flatten(),
        allergy_history: r.try_get("allergy_history").ok().flatten(),
        medical_history: r.try_get("medical_history").ok().flatten(),
        contact_info: r.try_get("contact_info").ok().flatten(),
        status: r.try_get("status").unwrap_or_else(|_| "active".to_string()),
        created_at: r
            .try_get::<Option<DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten(),
        updated_at: r
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
        tenant_id: Uuid::parse_str(&tenant_id).unwrap_or_default(),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn delete_exam_plan_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    delete_exam_plan(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn delete_exam_record_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    delete_exam_record(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn list_exam_plans_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ExamPlanQuery>,
) -> ApiResponse<Vec<HealthExamPlan>> {
    list_exam_plans(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Query(q),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn get_exam_plan_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HealthExamPlan> {
    get_exam_plan(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn list_exam_records_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ExamRecordQuery>,
) -> ApiResponse<Vec<HealthExamRecord>> {
    list_exam_records(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Query(q),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn get_exam_record_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HealthExamRecord> {
    get_exam_record(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn create_exam_plan_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateExamPlanRequest>,
) -> ApiResponse<HealthExamPlan> {
    create_exam_plan(State(state), Extension(claims), _headers, Json(req)).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn create_exam_record_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateExamRecordRequest>,
) -> ApiResponse<HealthExamRecord> {
    create_exam_record(State(state), Extension(claims), _headers, Json(req)).await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn update_exam_plan_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateExamPlanRequest>,
) -> ApiResponse<HealthExamPlan> {
    update_exam_plan(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
        Json(req),
    )
    .await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn update_exam_record_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateExamRecordRequest>,
) -> ApiResponse<HealthExamRecord> {
    update_exam_record(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
        Json(req),
    )
    .await
}
