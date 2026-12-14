use axum::routing::{get, post};
use axum::{extract::State, Extension, Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::{types::Uuid, Row};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::tenant::TenantContext;
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_core::{response::ApiResponse, TopemsError};

pub fn create_routes() -> Router<crate::shared::AppState> {
    Router::new()
        .route("/reports", get(list_reports))
        .route("/reports/{id}", get(get_report))
        .route("/reports/generate", post(generate_report))
        .route("/reports/{id}/approve", post(approve_report))
        .route("/reports/{id}/export-pdf", get(export_report_pdf))
}

#[derive(Debug, Serialize)]
pub struct InspectionReport {
    pub id: String,
    pub tenant_id: String,
    pub report_no: String,
    pub sample_id: String,
    pub sample_no: String,
    pub sample_name: String,
    pub inspection_date: chrono::DateTime<chrono::Utc>,
    pub inspector: String,
    pub inspection_items: Vec<InspectionItem>,
    pub conclusion: String,
    pub remark: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct InspectionItem {
    pub item_name: String,
    pub method: String,
    pub unit: Option<String>,
    pub standard: String,
    pub result: String,
    pub is_conforming: bool,
}

#[derive(Debug, Deserialize)]
pub struct GenerateReportRequest {
    pub sample_id: String,
    pub inspector: String,
    pub inspection_results: Vec<InspectionResultItem>,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct InspectionResultItem {
    pub item_name: String,
    pub method: String,
    pub unit: Option<String>,
    pub standard: String,
    pub result: String,
}

#[derive(Debug, Deserialize)]
pub struct ReportQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub sample_name: Option<String>,
    pub status: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports",
    tag = "report",
    responses((status = 200, description = "get /api/lims/reports"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_reports(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Query(query): axum::extract::Query<ReportQuery>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    let base_sql = r#"
        SELECT id::text, report_no, sample_id::text, sample_no, sample_name, inspection_date,
               inspector, inspection_items, conclusion, remark, status, created_at
        FROM public.qa_lab_inspection_reports
        WHERE ($1::text IS NULL OR sample_name LIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
    "#;

    let search_pattern = query.sample_name.as_ref().map(|n| format!("%{}%", n));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 获取检测报告列表读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取检测报告列表失败");
        }
    };

    let rows = sqlx::query(sqlx::AssertSqlSafe(base_sql))
        .bind(&search_pattern)
        .bind(&query.status)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;

    let _ = scope.commit().await;

    match rows {
        Ok(rows) => {
            let reports: Vec<serde_json::Value> = rows
                .into_iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.get::<String, _>("id"),
                        "report_no": row.get::<String, _>("report_no"),
                        "sample_id": row.get::<String, _>("sample_id"),
                        "sample_no": row.get::<String, _>("sample_no"),
                        "sample_name": row.get::<String, _>("sample_name"),
                        "inspection_date": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("inspection_date"),
                        "inspector": row.get::<Option<String>, _>("inspector"),
                        "inspection_items": row.get::<Option<serde_json::Value>, _>("inspection_items"),
                        "conclusion": row.get::<Option<String>, _>("conclusion"),
                        "remark": row.get::<Option<String>, _>("remark"),
                        "status": row.get::<Option<String>, _>("status"),
                        "created_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
                    })
                })
                .collect();
            ApiResponse::success(reports, "获取检测报告列表成功")
        }
        Err(e) => {
            tracing::error!("Failed to fetch reports: {}", e);
            ApiResponse::server_error("获取检测报告列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/lims/reports/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_report(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的报告ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 获取检测报告读作用域创建失败: {}", e);
            return ApiResponse::server_error("获取检测报告失败");
        }
    };

    let row = sqlx::query(
        r#"
        SELECT id::text, report_no, sample_id::text, sample_no, sample_name, inspection_date,
               inspector, inspection_items, conclusion, remark, status, created_at
        FROM public.qa_lab_inspection_reports
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await;

    let _ = scope.commit().await;

    match row {
        Ok(Some(r)) => {
            let report = serde_json::json!({
                "id": r.get::<String, _>("id"),
                "report_no": r.get::<String, _>("report_no"),
                "sample_id": r.get::<String, _>("sample_id"),
                "sample_no": r.get::<String, _>("sample_no"),
                "sample_name": r.get::<String, _>("sample_name"),
                "inspection_date": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("inspection_date"),
                "inspector": r.get::<Option<String>, _>("inspector"),
                "inspection_items": r.get::<Option<serde_json::Value>, _>("inspection_items"),
                "conclusion": r.get::<Option<String>, _>("conclusion"),
                "remark": r.get::<Option<String>, _>("remark"),
                "status": r.get::<Option<String>, _>("status"),
                "created_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            });
            ApiResponse::success(report, "获取检测报告成功")
        }
        Ok(None) => ApiResponse::not_found("报告不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch report: {}", e);
            ApiResponse::server_error("获取检测报告失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/generate",
    tag = "report",
    responses((status = 200, description = "post /api/lims/reports/generate"), (status = 500, description = "服务内部错误")),
)]
pub async fn generate_report(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<GenerateReportRequest>,
) -> ApiResponse<serde_json::Value> {
    let sample_id = match Uuid::parse_str(&req.sample_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的样品ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 生成检测报告写作用域创建失败: {}", e);
            return ApiResponse::server_error("生成检测报告失败");
        }
    };

    // Get sample info
    let sample_row = sqlx::query(
        r#"
        SELECT sample_no, sample_name, sample_type, source, quantity, unit
        FROM public.qa_lab_samples WHERE id = $1
        "#,
    )
    .bind(sample_id)
    .fetch_optional(&mut scope)
    .await;

    let (sample_no, sample_name, _sample_type, _source) = match sample_row {
        Ok(Some(row)) => (
            row.get::<String, _>("sample_no"),
            row.get::<String, _>("sample_name"),
            row.get::<Option<String>, _>("sample_type"),
            row.get::<Option<String>, _>("source"),
        ),
        Ok(None) => return ApiResponse::not_found("样品不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询样品失败", e)),
    };

    // Determine conclusion based on inspection results
    let all_conforming = req
        .inspection_results
        .iter()
        .all(|item| is_result_conforming(&item.result, &item.standard));

    let conclusion = if all_conforming {
        "合格".to_string()
    } else {
        "不合格".to_string()
    };

    // Convert inspection items to JSON
    let inspection_items: Vec<serde_json::Value> = req
        .inspection_results
        .iter()
        .map(|item| {
            serde_json::json!({
                "item_name": item.item_name,
                "method": item.method,
                "unit": item.unit,
                "standard": item.standard,
                "result": item.result,
                "is_conforming": is_result_conforming(&item.result, &item.standard),
            })
        })
        .collect();

    let report_no = format!("RPT-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
    let report_id = Uuid::new_v4();
    let inspection_date = chrono::Utc::now();

    let row = sqlx::query(
        r#"
        INSERT INTO public.qa_lab_inspection_reports (
            id, report_no, sample_id, sample_no, sample_name, inspection_date,
            inspector, inspection_items, conclusion, remark, status, created_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'draft', NOW(), $11)
        RETURNING id::text, report_no, sample_id::text, sample_no, sample_name, inspection_date,
                  inspector, inspection_items, conclusion, remark, status, created_at
        "#,
    )
    .bind(report_id)
    .bind(&report_no)
    .bind(sample_id)
    .bind(&sample_no)
    .bind(&sample_name)
    .bind(inspection_date)
    .bind(&req.inspector)
    .bind(&inspection_items)
    .bind(&conclusion)
    .bind(&req.remark)
    .bind(ctx.tenant_id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => {
            // Update sample status
            if let Err(e) = sqlx::query(
                "UPDATE public.qa_lab_samples SET status = 'completed', updated_at = NOW() WHERE id = $1",
            )
            .bind(sample_id)
            .execute(&mut scope)
            .await
            {
                tracing::error!("[lims] 回写样品状态失败: {}", e);
                return ApiResponse::from(TopemsError::internal("回写样品状态失败", e));
            }

            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 生成检测报告事务提交失败: {}", e);
                return ApiResponse::server_error("生成检测报告失败");
            }

            let report = serde_json::json!({
                "id": r.get::<String, _>("id"),
                "report_no": r.get::<String, _>("report_no"),
                "sample_id": r.get::<String, _>("sample_id"),
                "sample_no": r.get::<String, _>("sample_no"),
                "sample_name": r.get::<String, _>("sample_name"),
                "inspection_date": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("inspection_date"),
                "inspector": r.get::<Option<String>, _>("inspector"),
                "inspection_items": r.get::<Option<serde_json::Value>, _>("inspection_items"),
                "conclusion": r.get::<Option<String>, _>("conclusion"),
                "remark": r.get::<Option<String>, _>("remark"),
                "status": r.get::<Option<String>, _>("status"),
                "created_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            });
            ApiResponse::success(report, "检测报告生成成功")
        }
        Err(e) => {
            tracing::error!("Failed to generate report: {}", e);
            ApiResponse::server_error("生成检测报告失败")
        }
    }
}

fn is_result_conforming(result: &str, standard: &str) -> bool {
    // Parse standard format like ">10" "<100" "5-10" "pass" etc.
    let result_val: f64 = result.trim().parse().unwrap_or(0.0);

    let standard = standard.trim();

    if standard.eq_ignore_ascii_case("pass") || standard.eq_ignore_ascii_case("合格") {
        return result.eq_ignore_ascii_case("pass") || result.eq_ignore_ascii_case("合格");
    }

    if standard.contains('-') {
        // 用最后一个 '-' 分隔，兼容负数区间如 "-5-5"（min=-5, max=5）
        if let Some(dash) = standard.rfind('-') {
            let min = &standard[..dash];
            let max = &standard[dash + 1..];
            if let (Ok(min_v), Ok(max_v)) = (min.trim().parse::<f64>(), max.trim().parse::<f64>()) {
                return result_val >= min_v && result_val <= max_v;
            }
        }
    }

    if standard.starts_with('>') {
        if let Ok(threshold) = standard[1..].trim().parse::<f64>() {
            return result_val > threshold;
        }
    }

    if standard.starts_with(">=") {
        if let Ok(threshold) = standard[2..].trim().parse::<f64>() {
            return result_val >= threshold;
        }
    }

    if standard.starts_with('<') {
        if let Ok(threshold) = standard[1..].trim().parse::<f64>() {
            return result_val < threshold;
        }
    }

    if standard.starts_with("<=") {
        if let Ok(threshold) = standard[2..].trim().parse::<f64>() {
            return result_val <= threshold;
        }
    }

    // Default: compare as string
    result.eq_ignore_ascii_case(standard)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}/approve",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/lims/reports/{id}/approve"), (status = 500, description = "服务内部错误")),
)]
pub async fn approve_report(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<topems_shared_auth::auth::Claims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的报告ID"),
    };
    // C 类写路径：审核报告只允许本租户用户，缺租户即 400（不存在跨租户写的理由）。
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 报告审核写作用域创建失败: {}", e);
            return ApiResponse::server_error("审核报告失败");
        }
    };

    let row = sqlx::query(
        r#"
        UPDATE public.qa_lab_inspection_reports
        SET status = 'approved', updated_at = NOW()
        WHERE id = $1 AND status = 'draft'
          AND tenant_id = $2::uuid
        RETURNING id::text, report_no, sample_id::text, sample_no, sample_name, inspection_date,
                  inspector, inspection_items, conclusion, remark, status, created_at
        "#,
    )
    .bind(id)
    .bind_tenant_scope(&tenant_scope)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[lims] 报告审核事务提交失败: {}", e);
                return ApiResponse::server_error("审核报告失败");
            }
            let report = serde_json::json!({
                "id": r.get::<String, _>("id"),
                "report_no": r.get::<String, _>("report_no"),
                "sample_id": r.get::<String, _>("sample_id"),
                "sample_no": r.get::<String, _>("sample_no"),
                "sample_name": r.get::<String, _>("sample_name"),
                "inspection_date": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("inspection_date"),
                "inspector": r.get::<Option<String>, _>("inspector"),
                "inspection_items": r.get::<Option<serde_json::Value>, _>("inspection_items"),
                "conclusion": r.get::<Option<String>, _>("conclusion"),
                "remark": r.get::<Option<String>, _>("remark"),
                "status": r.get::<Option<String>, _>("status"),
                "created_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at"),
            });
            ApiResponse::success(report, "报告审核通过")
        }
        Ok(None) => ApiResponse::not_found("报告不存在或状态不允许审核"),
        Err(e) => {
            tracing::error!("Failed to approve report: {}", e);
            ApiResponse::server_error("审核报告失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}/export-pdf",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/lims/reports/{id}/export-pdf"), (status = 500, description = "服务内部错误")),
)]
pub async fn export_report_pdf(
    State(state): State<crate::shared::AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的报告ID"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[lims] 导出报告读作用域创建失败: {}", e);
            return ApiResponse::server_error("导出报告失败");
        }
    };

    let row = sqlx::query(
        r#"
        SELECT id, report_no, sample_id, sample_no, sample_name, inspection_date,
               inspector, inspection_items, conclusion, remark, status
        FROM public.qa_lab_inspection_reports
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await;

    let _ = scope.commit().await;

    match row {
        Ok(Some(r)) => {
            // P2-10 degraded：尚未接入 PDF 渲染库。
            // 诚实降级——返回报告 JSON 数据作为「PDF 预览占位」，并显式标注
            // degraded:true / format:"json_placeholder"，前端可据此展示
            // 「PDF 预览（JSON 占位）」提示；不谎称已生成真实 PDF 文件。
            let report_data = serde_json::json!({
                "report_no": r.get::<String, _>("report_no"),
                "sample_no": r.get::<String, _>("sample_no"),
                "sample_name": r.get::<String, _>("sample_name"),
                "inspection_date": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("inspection_date"),
                "inspector": r.get::<Option<String>, _>("inspector"),
                "inspection_items": r.get::<Option<serde_json::Value>, _>("inspection_items"),
                "conclusion": r.get::<Option<String>, _>("conclusion"),
            });

            ApiResponse::success(
                serde_json::json!({
                    "format": "json_placeholder",
                    "pdf_url": serde_json::Value::Null,
                    "pdf_available": false,
                    "degraded": true,
                    "degraded_reason": "PDF 预览（JSON 占位）：尚未接入 PDF 渲染库，当前返回报告 JSON 数据，非真实 PDF 文件",
                    "report_data": report_data,
                }),
                "PDF 预览（JSON 占位，degraded）",
            )
        }
        Ok(None) => ApiResponse::not_found("报告不存在"),
        Err(e) => {
            tracing::error!("Failed to export report: {}", e);
            ApiResponse::server_error("导出报告失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- is_result_conforming 全分支 ----
    #[test]
    fn conform_pass_standard() {
        assert!(is_result_conforming("pass", "pass"));
        assert!(is_result_conforming("PASS", "pass"));
        assert!(!is_result_conforming("fail", "pass"));
    }

    #[test]
    fn conform_chinese_pass() {
        assert!(is_result_conforming("合格", "合格"));
        assert!(!is_result_conforming("不合格", "合格"));
    }

    #[test]
    fn conform_range_within() {
        assert!(is_result_conforming("7", "5-10"));
        assert!(is_result_conforming("5", "5-10"));
        assert!(is_result_conforming("10", "5-10"));
    }

    #[test]
    fn conform_range_outside() {
        assert!(!is_result_conforming("3", "5-10"));
        assert!(!is_result_conforming("11", "5-10"));
    }

    #[test]
    fn conform_range_with_negative() {
        // -5-5 区间，负号解析需 trim 后 parse
        assert!(is_result_conforming("-3", "-5-5"));
        assert!(is_result_conforming("5", "-5-5"));
        assert!(!is_result_conforming("6", "-5-5"));
    }

    #[test]
    fn conform_greater_than() {
        assert!(is_result_conforming("11", ">10"));
        assert!(!is_result_conforming("10", ">10"));
    }

    #[test]
    fn conform_greater_or_equal() {
        assert!(is_result_conforming("10", ">=10"));
        assert!(is_result_conforming("11", ">=10"));
        assert!(!is_result_conforming("9", ">=10"));
    }

    #[test]
    fn conform_less_than() {
        assert!(is_result_conforming("99", "<100"));
        assert!(!is_result_conforming("100", "<100"));
    }

    #[test]
    fn conform_less_or_equal() {
        assert!(is_result_conforming("100", "<=100"));
        assert!(!is_result_conforming("101", "<=100"));
    }

    #[test]
    fn conform_string_fallback_case_insensitive() {
        assert!(is_result_conforming("abc", "abc"));
        assert!(is_result_conforming("ABC", "abc"));
        assert!(!is_result_conforming("abd", "abc"));
    }

    #[test]
    fn conform_non_numeric_result_with_numeric_standard() {
        // result 无法解析为数字 → 0.0 参与比较
        assert!(is_result_conforming("abc", "> -1"));
        assert!(!is_result_conforming("abc", "> 1"));
    }

    #[test]
    fn conform_invalid_standard_falls_back_to_string() {
        assert!(is_result_conforming("x-y", "x-y"));
    }
}
