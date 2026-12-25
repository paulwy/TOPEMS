use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use bigdecimal::BigDecimal;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::{try_tenant_id_from_claims, RlsTxnCell};
use topems_shared_core::TopemsError;

/// U6-2：hrm 内部 BigDecimal -> 事件 rust_decimal::Decimal，字符串往返精确（不经过 f64，避免尾差）。
fn bd_to_dec(bd: &BigDecimal) -> rust_decimal::Decimal {
    std::str::FromStr::from_str(&bd.to_string()).unwrap_or(rust_decimal::Decimal::ZERO)
}
use chrono::Utc;
use serde::{Deserialize, Serialize};
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::payroll_status::{PayrollItemStatus, PayrollRunStatus};
use super::ApiState;
use crate::modules::audit::log_audit_event;
use crate::modules::payroll_calc::{
    build_payroll_voucher_entries, default_social_security_ratio, format_voucher_period,
    generate_voucher_number, net_salary_from_deductions, payroll_amounts_from_gross,
    split_deductions_into_social_security, validate_pay_period, PayrollVoucherSummary,
};
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollRun {
    pub id: Uuid,
    pub pay_period: String,
    pub status: String,
    pub total_amount: BigDecimal,
    pub employee_count: i32,
    pub paid_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollItem {
    pub id: Uuid,
    pub payroll_run_id: Uuid,
    pub employee_id: Uuid,
    pub gross_amount: BigDecimal,
    pub net_amount: BigDecimal,
    pub deductions: BigDecimal,
    pub taxes: BigDecimal,
    pub status: String,
    pub bank_account: Option<String>,
    pub paid_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollDetail {
    pub id: Uuid,
    pub payroll_item_id: Uuid,
    pub item_type: String,
    pub category: String,
    pub description: String,
    pub amount: BigDecimal,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// 新增工资明细请求
///
/// 之前 `create_payroll_detail` 直接反序列化 `PayrollDetail`：客户端必须伪造 `id` 与 `created_at`
/// 才能过 serde，而服务端又会忽略 id、用 NOW() 覆盖 created_at —— 请求体形状与语义都不对。
/// 这里收成专用请求体，id / created_at 完全由服务端决定。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatePayrollDetailRequest {
    pub payroll_item_id: Uuid,
    pub item_type: String,
    pub category: String,
    pub description: String,
    pub amount: BigDecimal,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatePayrollRunRequest {
    pub pay_period: String,
}

/// 薪资凭证生成请求
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GeneratePayrollVoucherRequest {
    pub department_id: Option<Uuid>,
    pub department_name: Option<String>,
    pub voucher_date: Option<chrono::DateTime<chrono::Utc>>,
    pub period: Option<String>,
    pub maker_id: Option<Uuid>,
    pub maker_name: Option<String>,
}

/// 薪资凭证生成响应
#[derive(Debug, Clone, Serialize)]
pub struct PayrollVoucherResponse {
    pub success: bool,
    pub voucher_id: Option<Uuid>,
    pub voucher_number: Option<String>,
    pub message: String,
    pub total_salary: BigDecimal,
    pub total_social_security: BigDecimal,
    pub total_housing_fund: BigDecimal,
    pub total_tax: BigDecimal,
    pub employee_count: i32,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct QueryParams {
    pub page: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub pay_period: Option<String>,
    pub status: Option<String>,
    pub payroll_run_id: Option<Uuid>,
    pub employee_id: Option<Uuid>,
    pub payroll_item_id: Option<Uuid>,
}

/// 响应兜底：run 状态未知历史值回落 `draft`
fn normalize_run(mut v: PayrollRun) -> PayrollRun {
    v.status = PayrollRunStatus::normalize(&v.status).to_string();
    v
}

/// 响应兜底：item 状态未知历史值回落 `pending`
fn normalize_item(mut v: PayrollItem) -> PayrollItem {
    v.status = PayrollItemStatus::normalize(&v.status).to_string();
    v
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/payroll-runs",
            get(list_payroll_runs).post(create_payroll_run),
        )
        .route("/payroll-runs/summary", get(payroll_run_summary))
        .route(
            "/payroll-runs/{id}",
            get(get_payroll_run).delete(delete_payroll_run),
        )
        .route("/payroll-runs/{id}/calculate", put(calculate_payroll_run))
        .route("/payroll-runs/{id}/pay", put(pay_payroll_run))
        .route(
            "/payroll-runs/{id}/generate-voucher",
            post(generate_payroll_voucher),
        )
        .route("/payroll-items", get(list_payroll_items))
        .route("/payroll-items/{id}", get(get_payroll_item))
        .route(
            "/payroll-details",
            get(list_payroll_details).post(create_payroll_detail),
        )
        .route("/payroll-slips", get(list_payroll_slips))
}

#[utoipa::path(
    get,
    path = "/payroll-runs/summary",
    tag = "payroll",
    responses(
        (status = 200, description = "薪资周期统计成功", body = serde_json::Value),
        (status = 500, description = "服务器错误")
    ),
    security(("BearerAuth" = ["hrm:payroll:read"])),
)]
/// 薪资首页统计卡：租户级聚合，不随列表分页/筛选变化
pub async fn payroll_run_summary(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");

    let rows = sqlx::query_as::<_, (String, i64, Option<BigDecimal>, Option<i64>)>(
        only_own_schema_query!(
            "hrm",
            r#"
            SELECT status,
                   COUNT(*)::bigint AS cnt,
                   COALESCE(SUM(total_amount), 0) AS amount,
                   COALESCE(SUM(employee_count), 0)::bigint AS employees
            FROM hrm.payroll_runs
            WHERE deleted_at IS NULL
            GROUP BY status
            "#
        ),
    )
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(rows) => {
            let mut total_runs = 0i64;
            let mut total_employees = 0i64;
            let mut draft = 0i64;
            let mut calculated = 0i64;
            let mut paid = 0i64;
            let mut total_amount = BigDecimal::from(0);
            for (raw_status, cnt, amount, employees) in rows {
                total_runs += cnt;
                total_employees += employees.unwrap_or(0);
                if let Some(amount) = amount {
                    total_amount += amount;
                }
                // 历史脏值统一按 draft 计，避免统计与明细对不上
                match PayrollRunStatus::normalize(&raw_status) {
                    "calculated" => calculated += cnt,
                    "paid" => paid += cnt,
                    _ => draft += cnt,
                }
            }

            ApiResponse::success(
                serde_json::json!({
                    "total_runs": total_runs,
                    "total_amount": total_amount.to_string(),
                    "total_employees": total_employees,
                    "draft": draft,
                    "calculated": calculated,
                    "paid": paid
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("薪资周期统计失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("薪资周期统计失败")
        }
    }
}

#[utoipa::path(
    get,
    path = "/payroll-runs",
    tag = "payroll",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页大小"),
        ("pay_period" = Option<String>, Query, description = "薪资周期"),
        ("status" = Option<String>, Query, description = "状态"),
        ("payroll_run_id" = Option<Uuid>, Query, description = "薪资发放ID"),
        ("employee_id" = Option<Uuid>, Query, description = "员工ID"),
        ("payroll_item_id" = Option<Uuid>, Query, description = "薪资项ID")
    ),
    responses(
        (status = 200, description = "获取薪资发放列表成功", body = serde_json::Value),
        (status = 500, description = "服务器错误")
    ),
    security(("BearerAuth" = ["hrm:payroll:read"])),
)]
pub async fn list_payroll_runs(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let pay_period = params.pay_period.clone();
    let status_filter = match PayrollRunStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的薪资周期状态筛选值"),
    };

    let result = sqlx::query_as::<_, PayrollRun>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at
        FROM hrm.payroll_runs
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR $1 = '' OR pay_period ILIKE '%' || $1 || '%')
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&pay_period)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                only_own_schema_query!("hrm", r#"
                SELECT COUNT(*) FROM hrm.payroll_runs
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR $1 = '' OR pay_period ILIKE '%' || $1 || '%')
                  AND ($2::text IS NULL OR status = $2)
                "#),
            )
            .bind(&pay_period)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_run).collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询薪资发放列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询薪资发放列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:payroll:write"])),
    path = "/payroll-runs",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn create_payroll_run(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePayrollRunRequest>,
) -> ApiResponse<PayrollRun> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    if !validate_pay_period(&req.pay_period) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "薪资周期为空或格式不正确（应为 YYYY-MM）".to_string(),
        ));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    // 同一薪资周期只允许存在一个未删除的批次：表上没有 (tenant_id, pay_period) 唯一约束，
    // 重复点击会建出两个 draft，两个都能计算并发放 → 一个月发两次工资。
    let duplicate = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "hrm",
        "SELECT COUNT(*) FROM hrm.payroll_runs WHERE deleted_at IS NULL AND pay_period = $1"
    ))
    .bind(&req.pay_period)
    .fetch_one(&mut **txn)
    .await;
    match duplicate {
        Ok(0) => {}
        Ok(_) => {
            return ApiResponse::<PayrollRun>::conflict("该薪资周期已存在薪资批次，请勿重复创建")
        }
        // 失败关闭：查不到既有批次就不允许新建，否则重复发薪的护栏在故障时失效
        Err(e) => {
            tracing::error!("校验薪资周期是否重复失败: {}", e);
            return ApiResponse::<PayrollRun>::server_error("校验薪资周期失败");
        }
    }

    let result = sqlx::query_as::<_, PayrollRun>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.payroll_runs (id, pay_period, status, total_amount, employee_count, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $5, 0, 0, $3, $4,
                NULLIF(current_setting('app.tenant_id', true), '')::UUID)
        RETURNING id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(&req.pay_period)
    .bind(now)
    .bind(now)
    .bind(PayrollRunStatus::DEFAULT.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(run) => (
            ApiResponse::success(normalize_run(run.clone()), "薪资周期创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建薪资周期失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建薪资周期失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(run) = &result {
        serde_json::to_value(normalize_run(run.clone())).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "payroll_run".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:payroll:read"])),
    path = "/payroll-runs/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn get_payroll_run(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PayrollRun>(
        only_own_schema_query!("hrm", "SELECT id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at FROM hrm.payroll_runs WHERE deleted_at IS NULL AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(run)) => {
            let items = match sqlx::query_as::<_, PayrollItem>(
                only_own_schema_query!("hrm", "SELECT id, payroll_run_id, employee_id, gross_amount, net_amount, deductions, taxes, status, bank_account, paid_at, created_at, updated_at FROM hrm.payroll_items WHERE deleted_at IS NULL AND payroll_run_id = $1")
            )
            .bind(id)
            .fetch_all(&mut **txn)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询工资批次明细失败: {}", e);
                return ApiResponse::server_error("查询工资批次明细失败");
            }
        };

            ApiResponse::success(
                serde_json::json!({
                    "run": run,
                    "items": items
                }),
                "查询成功",
            )
        }
        Ok(None) => ApiResponse::<serde_json::Value>::not_found("薪资周期不存在"),
        Err(e) => {
            tracing::error!("查询薪资周期失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询薪资周期失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["hrm:payroll:write"])),
    path = "/payroll-runs/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn delete_payroll_run(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query(only_own_schema_query!(
        "hrm",
        "UPDATE hrm.payroll_runs SET deleted_at = NOW() WHERE id = $1 AND status = $2"
    ))
    .bind(id)
    .bind(PayrollRunStatus::Draft.as_db_str())
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success(id.to_string(), "薪资周期已删除"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "薪资周期不存在或状态不正确".to_string(),
            )),
            "error".to_string(),
            Some("薪资周期不存在或状态不正确".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除薪资周期失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除薪资周期失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "delete".to_string(),
        "payroll_run".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str,
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

/// 真实薪资聚合源：在职员工 + 其最新 active 合同薪资（不再编造 employee_id / 金额）。
#[derive(Debug, Clone, sqlx::FromRow)]
struct PayrollSourceEmployee {
    employee_id: Uuid,
    tenant_id: Uuid,
    bank_account: Option<String>,
    gross_salary: BigDecimal,
}

/// 发薪基数口径：取「最新一份生效合同的薪资」；没有生效合同则回退员工档案月薪
/// （`hrm.employees.monthly_salary`，与 `/employees/stats` 的月度薪资合计同源）；
/// 两者都为空或 `<= 0` 的员工不参与发薪，不做任何估算。
///
/// 注意 `LEFT JOIN LATERAL` 内层已带 `c.salary > 0`：合同薪资为 0 时 lateral 不出行，
/// `c.salary` 为 NULL，`COALESCE` 直接落到档案月薪——即「合同薪资 0」等同「没有生效合同」，
/// 不要在外层再叠 `NULLIF(c.salary, 0)`。
///
/// 抽成独立函数是为了让 `payroll_source_db_tests` 能在真库上直接验证这套回退口径
/// （原先是内联在 handler 里的运行时 SQL，`sqlx` 无编译期校验，写错只会在线上 500 才暴露）。
async fn load_payroll_sources(
    conn: &mut sqlx::PgConnection,
) -> Result<Vec<PayrollSourceEmployee>, sqlx::Error> {
    sqlx::query_as::<_, PayrollSourceEmployee>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT e.id AS employee_id,
               e.tenant_id AS tenant_id,
               e.bank_account AS bank_account,
               COALESCE(c.salary, e.monthly_salary) AS gross_salary
        FROM hrm.employees e
        LEFT JOIN LATERAL (
            SELECT c.salary
            FROM hrm.contracts c
            WHERE c.employee_id = e.id
              AND c.status = 'active'
              AND c.deleted_at IS NULL
              AND c.salary IS NOT NULL
              AND c.salary > 0
            -- 按合同起始日取最新一份：只按 created_at 排序时，补录一份更早的历史合同
            -- 会把正在执行的合同挤掉，发薪基数变成历史薪资
            ORDER BY c.start_date DESC, c.created_at DESC
            LIMIT 1
        ) c ON TRUE
        WHERE e.status = 'active'
          AND e.deleted_at IS NULL
          AND COALESCE(c.salary, e.monthly_salary) IS NOT NULL
          AND COALESCE(c.salary, e.monthly_salary) > 0
        "#
    ))
    .fetch_all(conn)
    .await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:payroll:update"])),
    path = "/payroll-runs/{id}/calculate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn calculate_payroll_run(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PayrollRun> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    // 1) 校验 run 存在、处于 draft 且属于当前租户
    let existing = sqlx::query_as::<_, PayrollRun>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at
        FROM hrm.payroll_runs
        WHERE id = $1 AND status = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(PayrollRunStatus::Draft.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    let existing: Option<PayrollRun> = match existing {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("查询薪资周期失败: {}", e);
            return ApiResponse::<PayrollRun>::server_error("查询薪资周期失败");
        }
    };

    if existing.is_none() {
        return ApiResponse::<PayrollRun>::not_found("薪资周期不存在或状态不正确");
    }

    // 2) 真实聚合：发薪基数取「最新生效合同薪资」，没有生效合同则回退员工档案月薪
    //    （`hrm.employees.monthly_salary`，与 /employees/stats 的月度薪资合计同源），
    //    两者都为空/为 0 的员工不参与发薪——不做任何估算。
    let employees = load_payroll_sources(&mut **txn).await;

    let employees = match employees {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("聚合在职员工薪资失败: {}", e);
            return ApiResponse::<PayrollRun>::server_error("聚合在职员工薪资失败");
        }
    };

    // 2.1) 空集合是业务可解释的状态，必须明确告知，而不是静默生成 0 元 0 人的薪资周期
    if employees.is_empty() {
        return ApiResponse::<PayrollRun>::error(
            400,
            "没有可参与发薪的员工：需要员工在职，且存在生效合同薪资或员工档案月薪（>0）",
        );
    }

    // 3) 逐条用真实法定计算引擎生成明细并落库（错误向上返回，不再 let _ = 吞错）
    let mut total_gross = BigDecimal::from(0);
    let mut item_count: i64 = 0;
    for emp in &employees {
        let amounts = payroll_amounts_from_gross(&emp.gross_salary);
        let item_id = Uuid::new_v4();
        let res = sqlx::query(only_own_schema_query!(
            "hrm",
            r#"
            INSERT INTO hrm.payroll_items (
                id, payroll_run_id, employee_id, gross_amount, net_amount,
                deductions, taxes, status, bank_account, created_at, updated_at, tenant_id
            )
            -- 占位符按「列顺序 = 绑定顺序」对齐：$8 status(varchar) / $9 bank_account / $10 tenant_id(uuid)。
            -- 历史上这里写成 $10/$8/$9 错位，导致 status 收到 uuid、tenant_id 收到 text，
            -- 任何真正有可发薪员工的请求都会在「写入薪资明细」处 500。
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), NOW(), $10)
            "#
        ))
        .bind(item_id)
        .bind(id)
        .bind(emp.employee_id)
        .bind(&amounts.gross)
        .bind(&amounts.net)
        .bind(&amounts.deductions)
        .bind(&amounts.taxes)
        .bind(PayrollItemStatus::Pending.as_db_str())
        .bind(&emp.bank_account)
        .bind(emp.tenant_id)
        .execute(&mut **txn)
        .await;

        if let Err(e) = res {
            tracing::error!("写入薪资明细失败 employee_id={}: {}", emp.employee_id, e);
            return ApiResponse::<PayrollRun>::server_error("写入薪资明细失败");
        }
        total_gross += &amounts.gross;
        item_count += 1;
    }

    // 4) 汇总回写 run（total/employee_count 来自真实聚合，而非 count×5000 估算）
    let result = sqlx::query_as::<_, PayrollRun>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.payroll_runs
        SET status = $5, total_amount = $2, employee_count = $3, updated_at = $4
        WHERE id = $1 AND status = $6
        RETURNING id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(&total_gross)
    .bind(item_count as i32)
    .bind(now)
    .bind(PayrollRunStatus::Calculated.as_db_str())
    .bind(PayrollRunStatus::Draft.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(run)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_run(run), "薪资计算完成")
        }
        Ok(None) => ApiResponse::<PayrollRun>::not_found("薪资周期不存在或状态不正确"),
        Err(e) => {
            tracing::error!("计算薪资失败: {}", e);
            ApiResponse::<PayrollRun>::server_error("计算薪资失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:payroll:update"])),
    path = "/payroll-runs/{id}/pay",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn pay_payroll_run(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PayrollRun> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    // 前置校验：仅当该 run 存在真实待发（pending）明细时才允许发放，
    // 避免把无明细/未计算的 run 直接置为 paid。
    // 失败关闭：统计失败按 0 会误报「无可发放明细」，把计算故障挡成业务拒绝。
    let pending_count: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT COUNT(*) FROM hrm.payroll_items
        WHERE payroll_run_id = $1 AND status = $2
        "#
    ))
    .bind(id)
    .bind(PayrollItemStatus::Pending.as_db_str())
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计待发薪资明细失败");
            return ApiResponse::<PayrollRun>::server_error("发放薪资失败");
        }
    };

    if pending_count == 0 {
        return ApiResponse::<PayrollRun>::bad_request("无可发放的薪资明细，请先执行薪资计算");
    }

    let items_res = sqlx::query(only_own_schema_query!(
        "hrm",
        r#"
        UPDATE hrm.payroll_items
        SET status = $3, paid_at = $2
        WHERE payroll_run_id = $1 AND status = $4
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(PayrollItemStatus::Paid.as_db_str())
    .bind(PayrollItemStatus::Pending.as_db_str())
    .execute(&mut **txn)
    .await;

    if let Err(e) = items_res {
        tracing::error!("更新薪资明细发放状态失败: {}", e);
        return ApiResponse::<PayrollRun>::server_error("发放薪资失败");
    }

    let result = sqlx::query_as::<_, PayrollRun>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.payroll_runs
        SET status = $3, paid_at = $2, updated_at = $2
        WHERE id = $1 AND status = $4
        RETURNING id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(now)
    .bind(PayrollRunStatus::Paid.as_db_str())
    .bind(PayrollRunStatus::Calculated.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(run)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_run(run), "薪资发放完成")
        }
        Ok(None) => ApiResponse::<PayrollRun>::not_found("薪资周期不存在或状态不正确"),
        Err(e) => {
            tracing::error!("发放薪资失败: {}", e);
            ApiResponse::<PayrollRun>::server_error("发放薪资失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:payroll:read"])),
    path = "/payroll-items",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn list_payroll_items(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let payroll_run_id = params.payroll_run_id;
    let emp_id = params.employee_id;
    let status_filter = match PayrollItemStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的薪资明细状态筛选值"),
    };

    let result = sqlx::query_as::<_, PayrollItem>(
        only_own_schema_query!("hrm", r#"
        SELECT id, payroll_run_id, employee_id, gross_amount, net_amount, deductions, taxes, status, bank_account, paid_at, created_at, updated_at
        FROM hrm.payroll_items
        WHERE deleted_at IS NULL
          AND ($1::uuid IS NULL OR payroll_run_id = $1)
          AND ($2::uuid IS NULL OR employee_id = $2)
          AND ($3::text IS NULL OR status = $3)
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#),
    )
    .bind(payroll_run_id)
    .bind(emp_id)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*) FROM hrm.payroll_items
                WHERE deleted_at IS NULL
                  AND ($1::uuid IS NULL OR payroll_run_id = $1)
                  AND ($2::uuid IS NULL OR employee_id = $2)
                  AND ($3::text IS NULL OR status = $3)
                "#
            ))
            .bind(payroll_run_id)
            .bind(emp_id)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_item).collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询薪资明细列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询薪资明细列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:payroll:read"])),
    path = "/payroll-items/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn get_payroll_item(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PayrollItem>(
        only_own_schema_query!("hrm", "SELECT id, payroll_run_id, employee_id, gross_amount, net_amount, deductions, taxes, status, bank_account, paid_at, created_at, updated_at FROM hrm.payroll_items WHERE deleted_at IS NULL AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(item)) => {
            let details = match sqlx::query_as::<_, PayrollDetail>(
                only_own_schema_query!("hrm", "SELECT id, payroll_item_id, item_type, category, description, amount, created_at FROM hrm.payroll_details WHERE deleted_at IS NULL AND payroll_item_id = $1")
            )
            .bind(id)
            .fetch_all(&mut **txn)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询工资明细失败: {}", e);
                return ApiResponse::server_error("查询工资明细失败");
            }
        };

            ApiResponse::success(
                serde_json::json!({
                    "item": normalize_item(item),
                    "details": details
                }),
                "查询成功",
            )
        }
        Ok(None) => ApiResponse::<serde_json::Value>::not_found("薪资明细不存在"),
        Err(e) => {
            tracing::error!("查询薪资明细失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询薪资明细失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:payroll:read"])),
    path = "/payroll-details",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn list_payroll_details(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let payroll_item_id = params.payroll_item_id;

    let result = sqlx::query_as::<_, PayrollDetail>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT id, payroll_item_id, item_type, category, description, amount, created_at
        FROM hrm.payroll_details
        WHERE deleted_at IS NULL
          AND ($1::uuid IS NULL OR payroll_item_id = $1)
        ORDER BY created_at DESC
        LIMIT $2 OFFSET $3
        "#
    ))
    .bind(payroll_item_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                only_own_schema_query!("hrm", "SELECT COUNT(*) FROM hrm.payroll_details WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR payroll_item_id = $1)"),
            )
            .bind(payroll_item_id)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询薪资详情列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询薪资详情列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/payroll-details",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn create_payroll_detail(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreatePayrollDetailRequest>,
) -> ApiResponse<PayrollDetail> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let id = Uuid::new_v4();

    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };

    let result = sqlx::query_as::<_, PayrollDetail>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.payroll_details (id, payroll_item_id, item_type, category, description, amount, created_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, NOW(), $7::uuid)
        RETURNING id, payroll_item_id, item_type, category, description, amount, created_at
        "#)
    )
    .bind(id)
    .bind(req.payroll_item_id)
    .bind(&req.item_type)
    .bind(&req.category)
    .bind(&req.description)
    .bind(&req.amount)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(detail) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(detail, "薪资详情添加成功")
        }
        Err(e) => {
            tracing::error!("添加薪资详情失败: {}", e);
            ApiResponse::<PayrollDetail>::server_error("添加薪资详情失败")
        }
    }
}

/// 生成薪资凭证
/// 根据薪资发放记录生成财务凭证
#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:payroll:create"])),
    path = "/payroll-runs/{id}/generate-voucher",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn generate_payroll_voucher(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<GeneratePayrollVoucherRequest>,
) -> ApiResponse<PayrollVoucherResponse> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    // 获取薪资发放记录
    // 失败关闭：查询失败不等于「薪资记录不存在」。
    let payroll_run_row = sqlx::query_as::<_, PayrollRun>(
        only_own_schema_query!("hrm", "SELECT id, pay_period, status, total_amount, employee_count, paid_at, created_at, updated_at FROM hrm.payroll_runs WHERE deleted_at IS NULL AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let payroll_run: Option<PayrollRun> = match payroll_run_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "查询薪资记录失败");
            return ApiResponse::<PayrollVoucherResponse>::server_error("查询薪资记录失败");
        }
    };

    let payroll_run = match payroll_run {
        Some(r) => r,
        None => return ApiResponse::<PayrollVoucherResponse>::not_found("薪资记录不存在"),
    };

    // 检查薪资是否已发放
    if PayrollRunStatus::from_db_str(&payroll_run.status) != Some(PayrollRunStatus::Paid) {
        return ApiResponse::<PayrollVoucherResponse>::bad_request("薪资未发放，无法生成凭证");
    }

    // 获取薪资明细汇总
    #[derive(sqlx::FromRow)]
    struct PayrollSummary {
        total_gross: BigDecimal,
        total_tax: BigDecimal,
        total_deductions: BigDecimal,
    }

    let payroll_summary: Option<PayrollSummary> = match sqlx::query_as(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            COALESCE(SUM(gross_amount), 0) as total_gross,
            COALESCE(SUM(taxes), 0) as total_tax,
            COALESCE(SUM(deductions), 0) as total_deductions
        FROM hrm.payroll_items
        WHERE payroll_run_id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => Some(v),
        Err(e) => {
            // 失败关闭：汇总查询失败按 0 处理会推出一张借贷全 0 的工资凭证
            tracing::error!(error = %e, "汇总薪资明细失败");
            return ApiResponse::<PayrollVoucherResponse>::server_error("汇总薪资明细失败");
        }
    };

    let (total_gross, total_tax, total_deductions) = match payroll_summary {
        Some(ref s) => (
            s.total_gross.clone(),
            s.total_tax.clone(),
            s.total_deductions.clone(),
        ),
        None => (
            BigDecimal::from(0),
            BigDecimal::from(0),
            BigDecimal::from(0),
        ),
    };

    // 扣款拆分社保/公积金：比例取计算引擎同一套默认个人比例（社保 10.5% / 合计 22.5%），
    // 不再硬编码 80/20，否则公积金被并进社保科目、银行付款金额虚高 0.2×扣款。
    let social_security_ratio = default_social_security_ratio();
    let split = split_deductions_into_social_security(&total_deductions, &social_security_ratio);
    let total_social_security = split.social_security;
    let total_housing_fund = split.housing_fund;
    // 实发 = 应发 - 社保公积金 - 个税，与 payroll_items.net_amount 同口径
    let net_salary = net_salary_from_deductions(&(&total_gross - &total_tax), &total_deductions);

    let voucher_date = req.voucher_date.unwrap_or_else(Utc::now);
    let period = req
        .period
        .unwrap_or_else(|| format_voucher_period(voucher_date));

    // 生成凭证号（由 rand 注入 sequence）
    let voucher_number = generate_voucher_number(voucher_date, rand::random::<u16>() % 10000);

    // 通过 erp 服务 API 创建凭证（避免跨服务直写 erp 表，schema 边界门禁）
    let summary = PayrollVoucherSummary {
        total_gross: &total_gross,
        total_tax: &total_tax,
        total_social_security: &total_social_security,
        total_housing_fund: &total_housing_fund,
        net_salary: &net_salary,
    };
    let entries = build_payroll_voucher_entries(&summary);

    // D2 U2 环1（决策 C）：hrm→erp 工资凭证由同步 HTTP（POST /api/erp/vouchers）改为发布
    // `HrmPayrollPosted` 领域事件，erp 订阅生成总账凭证。幂等键 = payroll_run_id；
    // 凭证是"工资发放的副作用"，异步生成天然可接受；失败由 erp 侧 DLQ 兜底，不再阻塞本接口。
    let event_entries: Vec<topems_shared_event::event::HrmPayrollVoucherEntryPayload> = entries
        .iter()
        .map(
            |e| topems_shared_event::event::HrmPayrollVoucherEntryPayload {
                line_number: i32::try_from(e.line).unwrap_or(0),
                subject_code: e.subject_code.to_string(),
                subject_name: e.subject_name.to_string(),
                debit_amount: bd_to_dec(&e.debit),
                credit_amount: bd_to_dec(&e.credit),
            },
        )
        .collect();

    let event_payload = topems_shared_event::event::HrmPayrollPostedPayload {
        payroll_run_id: id,
        pay_period: payroll_run.pay_period.clone(),
        voucher_date,
        period: period.clone(),
        voucher_number: voucher_number.clone(),
        summary: format!("发放{}月工资", payroll_run.pay_period),
        maker_id: req.maker_id,
        maker_name: req.maker_name.clone().unwrap_or_else(|| "系统".to_string()),
        department_id: req.department_id.unwrap_or_else(Uuid::nil),
        total_gross: bd_to_dec(&total_gross),
        total_tax: bd_to_dec(&total_tax),
        total_social_security: bd_to_dec(&total_social_security),
        total_housing_fund: bd_to_dec(&total_housing_fund),
        net_salary: bd_to_dec(&net_salary),
        employee_count: payroll_run.employee_count,
        entries: event_entries,
        tenant_id: None,
    };

    if let Some(publisher) = &state.event_publisher {
        let publisher = publisher.clone();
        let vn = voucher_number.clone();
        tokio::spawn(async move {
            // D6：工资发放数据已落库（pay_payroll_run 此前提交），此处仅发布；失败入 ZSET 重试队列。
            if let Err(e) = publisher
                .publish_event(
                    topems_shared_event::event::EventType::HrmPayrollPosted,
                    event_payload.clone(),
                )
                .await
            {
                tracing::error!("[hrm] HrmPayrollPosted 事件发布失败: {}，入重试队列", e);
                topems_shared_event::event::commit_retry::push_retry_typed(
                    "hrm",
                    topems_shared_event::event::EventType::HrmPayrollPosted,
                    &event_payload,
                )
                .await;
            } else {
                tracing::info!(
                    "[hrm] HrmPayrollPosted 事件发布成功 - payroll_run_id={}, voucher_number={}",
                    id,
                    vn
                );
            }
        });
    } else {
        tracing::warn!(
            "[hrm] event_publisher 未配置，HrmPayrollPosted 未发布 - payroll_run_id={}",
            id
        );
    }

    // 凭证由 erp 订阅器异步生成（不再同步等待 erp 回执）；本接口立即受理成功。
    ApiResponse::success(
        PayrollVoucherResponse {
            success: true,
            voucher_id: None,
            voucher_number: Some(voucher_number),
            message: "薪资凭证生成请求已提交（事件异步生成）".to_string(),
            total_salary: total_gross,
            total_social_security,
            total_housing_fund,
            total_tax,
            employee_count: payroll_run.employee_count,
        },
        "薪资凭证生成请求已提交",
    )
}

/// 工资单（员工视角的薪资明细，JOIN payroll_items + payroll_runs + employees）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollSlip {
    pub id: Uuid,
    pub payroll_run_id: Uuid,
    pub pay_period: String,
    pub run_status: String,
    pub employee_id: Uuid,
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
    pub department_name: Option<String>,
    pub gross_amount: BigDecimal,
    pub net_amount: BigDecimal,
    pub deductions: BigDecimal,
    pub taxes: BigDecimal,
    pub slip_status: String,
    pub bank_account: Option<String>,
    pub paid_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:payroll:read"])),
    path = "/payroll-slips",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "payroll"
)]
pub async fn list_payroll_slips(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let payroll_run_id = params.payroll_run_id;
    let emp_id = params.employee_id;
    let status_filter = match PayrollItemStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的工资单状态筛选值"),
    };

    let result = sqlx::query_as::<_, PayrollSlip>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            pi.id,
            pi.payroll_run_id,
            pr.pay_period,
            pr.status AS run_status,
            pi.employee_id,
            e.name AS employee_name,
            e.employee_number,
            d.name AS department_name,
            pi.gross_amount,
            pi.net_amount,
            pi.deductions,
            pi.taxes,
            pi.status AS slip_status,
            pi.bank_account,
            pi.paid_at,
            pi.created_at
        FROM hrm.payroll_items pi
        INNER JOIN hrm.payroll_runs pr ON pi.payroll_run_id = pr.id
        LEFT JOIN hrm.employees e ON pi.employee_id = e.id
        LEFT JOIN hrm.departments d ON e.department_id = d.id
        WHERE pi.deleted_at IS NULL
          AND pr.deleted_at IS NULL
          AND ($1::uuid IS NULL OR pi.payroll_run_id = $1)
          AND ($2::uuid IS NULL OR pi.employee_id = $2)
          AND ($3::text IS NULL OR pi.status = $3)
        ORDER BY pi.created_at DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(payroll_run_id)
    .bind(emp_id)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*)
                FROM hrm.payroll_items pi
                INNER JOIN hrm.payroll_runs pr ON pi.payroll_run_id = pr.id
                WHERE pi.deleted_at IS NULL
                  AND pr.deleted_at IS NULL
                  AND ($1::uuid IS NULL OR pi.payroll_run_id = $1)
                  AND ($2::uuid IS NULL OR pi.employee_id = $2)
                  AND ($3::text IS NULL OR pi.status = $3)
                "#
            ))
            .bind(payroll_run_id)
            .bind(emp_id)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items
                        .into_iter()
                        .map(|mut sl| {
                            sl.run_status = PayrollRunStatus::normalize(&sl.run_status).to_string();
                            sl.slip_status = PayrollItemStatus::normalize(&sl.slip_status).to_string();
                            sl
                        })
                        .collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询工资单成功",
            )
        }
        Err(e) => {
            tracing::error!("查询工资单失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询工资单失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bigdecimal::BigDecimal;
    use std::str::FromStr;

    fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }

    fn dec(n: i64) -> BigDecimal {
        BigDecimal::from(n)
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn test_create_routes() {
        let _router = create_routes();
    }

    #[test]
    fn test_payroll_run_roundtrip() {
        roundtrip(&PayrollRun {
            id: Uuid::new_v4(),
            pay_period: "2024-01".to_string(),
            status: "draft".to_string(),
            total_amount: dec(100000),
            employee_count: 10,
            paid_at: None,
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_payroll_run_with_paid_at() {
        roundtrip(&PayrollRun {
            id: Uuid::new_v4(),
            pay_period: "2024-06".to_string(),
            status: "paid".to_string(),
            total_amount: dec(50000),
            employee_count: 5,
            paid_at: Some(now()),
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_payroll_item_roundtrip() {
        roundtrip(&PayrollItem {
            id: Uuid::new_v4(),
            payroll_run_id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            gross_amount: dec(10000),
            net_amount: dec(8000),
            deductions: dec(1000),
            taxes: dec(1000),
            status: "pending".to_string(),
            bank_account: Some("6222000011112222333".to_string()),
            paid_at: None,
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_payroll_item_paid() {
        roundtrip(&PayrollItem {
            id: Uuid::new_v4(),
            payroll_run_id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            gross_amount: dec(12000),
            net_amount: dec(9500),
            deductions: dec(1500),
            taxes: dec(1000),
            status: "paid".to_string(),
            bank_account: None,
            paid_at: Some(now()),
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_payroll_detail_roundtrip() {
        roundtrip(&PayrollDetail {
            id: Uuid::new_v4(),
            payroll_item_id: Uuid::new_v4(),
            item_type: "bonus".to_string(),
            category: "performance".to_string(),
            description: "季度绩效奖金".to_string(),
            amount: dec(2000),
            created_at: now(),
        });
    }

    #[test]
    fn test_create_payroll_run_request() {
        roundtrip(&CreatePayrollRunRequest {
            pay_period: "2024-03".to_string(),
        });
    }

    #[test]
    fn test_create_payroll_run_request_empty() {
        roundtrip(&CreatePayrollRunRequest {
            pay_period: String::new(),
        });
    }

    #[test]
    fn test_generate_payroll_voucher_request_full() {
        roundtrip(&GeneratePayrollVoucherRequest {
            department_id: Some(Uuid::new_v4()),
            department_name: Some("Engineering".to_string()),
            voucher_date: Some(now()),
            period: Some("2024-03".to_string()),
            maker_id: Some(Uuid::new_v4()),
            maker_name: Some("admin".to_string()),
        });
    }

    #[test]
    fn test_generate_payroll_voucher_request_empty() {
        roundtrip(&GeneratePayrollVoucherRequest {
            department_id: None,
            department_name: None,
            voucher_date: None,
            period: None,
            maker_id: None,
            maker_name: None,
        });
    }

    #[test]
    fn test_payroll_voucher_response_success() {
        let resp = PayrollVoucherResponse {
            success: true,
            voucher_id: Some(Uuid::new_v4()),
            voucher_number: Some("PV20240301001".to_string()),
            message: "薪资凭证生成成功".to_string(),
            total_salary: dec(100000),
            total_social_security: dec(8000),
            total_housing_fund: dec(2000),
            total_tax: dec(10000),
            employee_count: 10,
        };
        assert!(resp.success);
        assert_eq!(resp.employee_count, 10);
        assert!(resp.voucher_number.is_some());
    }

    #[test]
    fn test_payroll_voucher_response_failure() {
        let resp = PayrollVoucherResponse {
            success: false,
            voucher_id: None,
            voucher_number: None,
            message: "薪资未发放".to_string(),
            total_salary: dec(0),
            total_social_security: dec(0),
            total_housing_fund: dec(0),
            total_tax: dec(0),
            employee_count: 0,
        };
        assert!(!resp.success);
        assert!(resp.voucher_id.is_none());
    }

    #[test]
    fn test_query_params_all_none() {
        let params = QueryParams {
            page: None,
            page_size: None,
            pay_period: None,
            status: None,
            payroll_run_id: None,
            employee_id: None,
            payroll_item_id: None,
        };
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_query_params_with_values() {
        let run_id = Uuid::new_v4();
        let emp_id = Uuid::new_v4();
        let params = QueryParams {
            page: Some(1),
            page_size: Some(20),
            pay_period: Some("2024-01".to_string()),
            status: Some("paid".to_string()),
            payroll_run_id: Some(run_id),
            employee_id: Some(emp_id),
            payroll_item_id: None,
        };
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.payroll_run_id, Some(run_id));
        assert_eq!(params.employee_id, Some(emp_id));
    }

    #[test]
    fn test_payroll_run_debug() {
        let run = PayrollRun {
            id: Uuid::new_v4(),
            pay_period: "2024-01".to_string(),
            status: "draft".to_string(),
            total_amount: dec(0),
            employee_count: 0,
            paid_at: None,
            created_at: now(),
            updated_at: now(),
        };
        let debug = format!("{:?}", run);
        assert!(debug.contains("PayrollRun"));
        assert!(debug.contains("draft"));
    }

    #[test]
    fn test_payroll_run_clone() {
        let run = PayrollRun {
            id: Uuid::new_v4(),
            pay_period: "2024-02".to_string(),
            status: "calculated".to_string(),
            total_amount: dec(5000),
            employee_count: 1,
            paid_at: None,
            created_at: now(),
            updated_at: now(),
        };
        let cloned = run.clone();
        assert_eq!(run.id, cloned.id);
        assert_eq!(run.pay_period, cloned.pay_period);
        assert_eq!(run.status, cloned.status);
    }
}

/// 发薪基数口径的真库用例：`load_payroll_sources` 里是运行时 SQL（`sqlx` 无编译期校验），
/// 列名 / 类型 / `LATERAL` 回退写错只会在线上 500 才暴露，因此在这里对真库跑一遍语义。
///
/// 只认 `TEST_DATABASE_URL`，未设置时整组跳过；所有写入都落在同一事务里，结束回滚，不留数据。
///
/// **覆盖边界**：本用例只验「基数口径」（合同优先 / 回退 / 排除），**不验租户隔离**；
/// 隔离由 `rls-coverage` / `check-tenant-context` 覆盖，两处用例共用这一句声明（本条是唯一出处）。
/// `set_config('app.tenant_id', ...)` 只为与运行时上下文一致；测试角色若是超管或表属主，RLS 会被
/// 绕过，结果集里可能含其他租户的在职员工，因此断言一律按「本次种子的 employee_id 在不在、等于多少」做，
/// 不做任何全集合断言（如 `values().all(...)`）。
///
/// 跑法：`TEST_DATABASE_URL=... cargo test -p topems-hrm --features db-tests --lib`（CI 的 db-tests job 会跑）。
#[cfg(all(test, feature = "db-tests"))]
mod payroll_source_db_tests {
    use super::*;
    use sqlx::PgPool;

    /// DSN 走 `topems-test-support`：未设置返回 None（整组跳过），并带生产库特征拦截。
    async fn test_pool() -> Option<PgPool> {
        let Some(dsn) = topems_test_support::try_test_database_url() else {
            eprintln!("[SKIP] TEST_DATABASE_URL 未设置，payroll 发薪基数口径 DB 用例跳过");
            return None;
        };
        Some(
            PgPool::connect(&dsn)
                .await
                .expect("[db-tests] 测试库连接失败"),
        )
    }

    fn bd(s: &str) -> BigDecimal {
        BigDecimal::from_str(s).expect("金额字面量")
    }

    #[allow(clippy::too_many_arguments)]
    async fn seed_employee(
        conn: &mut sqlx::PgConnection,
        tenant: Uuid,
        employee_number: &str,
        status: &str,
        monthly_salary: Option<BigDecimal>,
        deleted: bool,
    ) -> Uuid {
        sqlx::query_scalar(
            r#"
            INSERT INTO hrm.employees (
                id, tenant_id, employee_number, name, status, hire_date,
                monthly_salary, bank_account, deleted_at, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, DATE '2026-01-05', $6, $7,
                    CASE WHEN $8 THEN NOW() ELSE NULL END, NOW(), NOW())
            RETURNING id
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(tenant)
        .bind(employee_number)
        .bind(format!("DB 用例 {employee_number}"))
        .bind(status)
        .bind(monthly_salary)
        .bind(Option::<String>::None)
        .bind(deleted)
        .fetch_one(&mut *conn)
        .await
        .expect("种子员工")
    }

    async fn seed_contract(
        conn: &mut sqlx::PgConnection,
        tenant: Uuid,
        employee_id: Uuid,
        salary: Option<BigDecimal>,
        status: &str,
        created_offset_days: i32,
        deleted: bool,
    ) -> Uuid {
        sqlx::query_scalar(
            r#"
            INSERT INTO hrm.contracts (
                id, employee_id, tenant_id, organization_id, contract_type,
                start_date, salary, status, deleted_at, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, 'labor', DATE '2026-01-05', $5, $6,
                    CASE WHEN $8 THEN NOW() ELSE NULL END,
                    NOW() + make_interval(days => $7), NOW())
            RETURNING id
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(employee_id)
        .bind(tenant)
        .bind(Uuid::new_v4())
        .bind(salary)
        .bind(status)
        .bind(created_offset_days)
        .bind(deleted)
        .fetch_one(&mut *conn)
        .await
        .expect("种子合同")
    }

    /// 一条用例覆盖回退/优先级/排除三类口径：
    /// - 有生效合同 → 取合同薪资（多份生效取 `created_at` 最新）
    /// - 无生效合同 / 合同薪资为 0 / 合同薪资为空 / 合同已软删 → 回退档案月薪
    /// - 非在职 / 员工已软删 / 两类薪资都缺或 `<= 0` → 不参与发薪
    #[tokio::test]
    async fn payroll_source_fallback_caliber() {
        let Some(pool) = test_pool().await else {
            return;
        };
        let tenant = Uuid::new_v4();
        let mut txn = pool.begin().await.expect("开启事务");
        // `set_config(..., is_local=true)` 等价于 `SET LOCAL`，但能走绑定参数，避免拼串。
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *txn)
            .await
            .expect("设置租户上下文");

        let conn: &mut sqlx::PgConnection = &mut txn;

        // 1) 有生效合同：取合同薪资
        let contract_only =
            seed_employee(conn, tenant, "T-01", "active", Some(bd("3000")), false).await;
        seed_contract(
            conn,
            tenant,
            contract_only,
            Some(bd("8000")),
            "active",
            0,
            false,
        )
        .await;

        // 2) 两份生效合同：取 created_at 最新的一份
        let two_contracts =
            seed_employee(conn, tenant, "T-02", "active", Some(bd("3000")), false).await;
        seed_contract(
            conn,
            tenant,
            two_contracts,
            Some(bd("7000")),
            "active",
            -30,
            false,
        )
        .await;
        seed_contract(
            conn,
            tenant,
            two_contracts,
            Some(bd("9000")),
            "active",
            0,
            false,
        )
        .await;

        // 3) 没有生效合同：回退档案月薪
        let no_contract =
            seed_employee(conn, tenant, "T-03", "active", Some(bd("5000")), false).await;

        // 4) 合同薪资为 0：等同没有生效合同，回退档案月薪（lateral 内层 salary > 0 挡住）
        let zero_contract =
            seed_employee(conn, tenant, "T-04", "active", Some(bd("5100")), false).await;
        seed_contract(
            conn,
            tenant,
            zero_contract,
            Some(bd("0")),
            "active",
            0,
            false,
        )
        .await;

        // 5) 合同薪资为空：回退档案月薪
        let null_contract =
            seed_employee(conn, tenant, "T-05", "active", Some(bd("5200")), false).await;
        seed_contract(conn, tenant, null_contract, None, "active", 0, false).await;

        // 6) 合同已软删 / 已终止：回退档案月薪
        let soft_deleted_contract =
            seed_employee(conn, tenant, "T-06", "active", Some(bd("5300")), false).await;
        seed_contract(
            conn,
            tenant,
            soft_deleted_contract,
            Some(bd("8800")),
            "active",
            0,
            true,
        )
        .await;
        let terminated_contract =
            seed_employee(conn, tenant, "T-07", "active", Some(bd("5400")), false).await;
        seed_contract(
            conn,
            tenant,
            terminated_contract,
            Some(bd("8900")),
            "terminated",
            0,
            false,
        )
        .await;

        // 7) 非在职 / 员工已软删：不参与发薪
        let not_active =
            seed_employee(conn, tenant, "T-08", "terminated", Some(bd("6000")), false).await;
        let soft_deleted_employee =
            seed_employee(conn, tenant, "T-09", "active", Some(bd("6100")), true).await;

        // 8) 两类薪资都缺 / 都 <= 0：不参与发薪
        let no_salary = seed_employee(conn, tenant, "T-10", "active", None, false).await;
        let zero_salary = seed_employee(conn, tenant, "T-11", "active", Some(bd("0")), false).await;

        let rows = load_payroll_sources(conn).await.expect("聚合发薪基数");
        let got: std::collections::HashMap<Uuid, BigDecimal> = rows
            .into_iter()
            .map(|r| (r.employee_id, r.gross_salary))
            .collect();

        assert_eq!(got.get(&contract_only), Some(&bd("8000")), "生效合同优先");
        assert_eq!(
            got.get(&two_contracts),
            Some(&bd("9000")),
            "多份生效合同取最新"
        );
        assert_eq!(
            got.get(&no_contract),
            Some(&bd("5000")),
            "无生效合同回退档案月薪"
        );
        assert_eq!(
            got.get(&zero_contract),
            Some(&bd("5100")),
            "合同薪资 0 视为无生效合同"
        );
        assert_eq!(
            got.get(&null_contract),
            Some(&bd("5200")),
            "合同薪资为空回退档案月薪"
        );
        assert_eq!(
            got.get(&soft_deleted_contract),
            Some(&bd("5300")),
            "软删合同不参与"
        );
        assert_eq!(
            got.get(&terminated_contract),
            Some(&bd("5400")),
            "非 active 合同不参与"
        );
        for excluded in [not_active, soft_deleted_employee, no_salary, zero_salary] {
            assert!(
                !got.contains_key(&excluded),
                "不该参与发薪的员工被纳入：{excluded}"
            );
        }

        // 只断言本次种子的员工：测试角色可能绕过 RLS，结果集里还有库里其他员工。
        for included in [
            contract_only,
            two_contracts,
            no_contract,
            zero_contract,
            null_contract,
            soft_deleted_contract,
            terminated_contract,
        ] {
            assert!(
                got.get(&included).is_some_and(|v| *v > bd("0")),
                "种子员工基数必须为正且在场：{included}"
            );
        }

        txn.rollback().await.expect("回滚测试数据");
    }
}
