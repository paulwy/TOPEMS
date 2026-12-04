use axum::{
    extract::{Extension, Json, Multipart, Path, Query, State},
    http::HeaderMap,
    response::IntoResponse,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::models::{CreateVoucherRequest, VoucherLineRequest, VoucherType};
use crate::services::finance::voucher_generation::{
    GenerateVouchersRequest, VoucherGenerationRule,
};
use crate::services::finance::voucher_template::CreateVoucherTemplateRequest;
use crate::services::FinanceService;
use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_core::locale::Locale;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Deserialize, IntoParams)]
pub struct TemplatePathParams {
    pub template_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CopyTemplateRequest {
    pub new_code: Option<String>,
    pub new_name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ToggleTemplateRequest {
    pub isactive: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MatchTemplateRequest {
    pub source_module: Option<String>,
    pub source_type: Option<String>,
    pub company_id: Option<String>,
    pub amount: Option<f64>,
    pub extra_data: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct UsageStatsQueryParams {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ExportQueryParams {
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ToggleRuleRequest {
    pub isactive: bool,
}

pub async fn copy_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(template_id): Path<Uuid>,
    Json(req): Json<CopyTemplateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();
    let source = match service
        .get_voucher_template(tenant_id, template_id, txn)
        .await
    {
        Ok(t) => t,
        Err(e) => return crate::shared::err_resp(e),
    };
    let lines: Vec<crate::services::finance::voucher_template::CreateVoucherTemplateLineRequest> =
        source
            .lines
            .iter()
            .map(
                |l| crate::services::finance::voucher_template::CreateVoucherTemplateLineRequest {
                    description: l.description.clone(),
                    account_code: l.account_code.clone(),
                    direction: l.direction.clone(),
                    amount_formula: l.amount_formula.clone(),
                    sort_order: Some(l.sort_order),
                },
            )
            .collect();
    let create_req = CreateVoucherTemplateRequest {
        name: req.new_name,
        description: source.description.clone(),
        voucher_type: source.voucher_type.clone(),
        default_debit_account: source.default_debit_account.clone(),
        default_credit_account: source.default_credit_account.clone(),
        lines,
    };
    match service
        .create_voucher_template(tenant_id, create_req, &created_by, txn)
        .await
    {
        Ok(template) => ApiResponse::success(
            serde_json::to_value(template).unwrap_or(serde_json::json!({})),
            "复制成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/voucher-templates/match",
    tag = "Voucher Template",
    request_body = MatchTemplateRequest,
    responses(
        (status = 200, description = "匹配凭证模板成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn match_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<MatchTemplateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let source_type = match req.source_type {
        Some(s) => s,
        None => return ApiResponse::bad_request("source_type 为必填"),
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let rule: Option<VoucherGenerationRule> = match sqlx::query_as(
        only_own_schema_query!("finance", "SELECT id, tenant_id, name, source_type, source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE tenant_id = $1 AND source_type = $2 AND status = 'active' ORDER BY priority ASC LIMIT 1"),
    )
    .bind(tenant_id)
    .bind(&source_type)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(r) => r,
        Err(e) => return crate::shared::err_resp(e),
    };
    if let Err(e) = scope.commit().await {
        return crate::shared::err_resp(e);
    }
    match rule {
        Some(r) => {
            let template_id_opt = r
                .mapping_config
                .get("template_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok());
            let template_val = if let Some(tid) = template_id_opt {
                let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
                match service.get_voucher_template(tenant_id, tid, txn).await {
                    Ok(t) => serde_json::to_value(t).unwrap_or(serde_json::json!(null)),
                    Err(_) => serde_json::json!(null),
                }
            } else {
                serde_json::json!(null)
            };
            ApiResponse::success(
                serde_json::json!({
                    "matched": true,
                    "rule": serde_json::to_value(&r).unwrap_or(serde_json::json!({})),
                    "template": template_val,
                }),
                "匹配成功",
            )
        }
        None => ApiResponse::success(
            serde_json::json!({
                "matched": false,
                "rule": null,
                "template": null,
            }),
            "未找到匹配的规则",
        ),
    }
}

pub async fn get_usage_stats(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(template_id): Path<Uuid>,
    Query(_params): Query<UsageStatsQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let rule_count: i64 = sqlx::query_scalar(
        only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.finance_voucher_generation_rules WHERE mapping_config::jsonb->>'template_id' = $1"),
    )
    .bind(template_id.to_string())
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);
    if let Err(e) = scope.commit().await {
        tracing::error!("get_usage_stats 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(
        serde_json::json!({
            "template_id": template_id,
            "usage_count": rule_count,
            "generated_voucher_count": 0,
            "last_used_at": null,
        }),
        "查询成功",
    )
}

pub async fn export_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Path(template_id): Path<Uuid>,
    Query(_params): Query<ExportQueryParams>,
) -> axum::response::Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp::<serde_json::Value, _>(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ))
        .into_response();
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let template = match service
        .get_voucher_template(tenant_id, template_id, txn)
        .await
    {
        Ok(t) => t,
        Err(e) => return crate::shared::err_resp::<serde_json::Value, _>(e).into_response(),
    };
    let json = serde_json::to_value(template).unwrap_or(serde_json::json!({}));
    let filename = format!("template-{}.json", template_id);
    (
        [(
            axum::http::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )],
        Json(json),
    )
        .into_response()
}

pub async fn import_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    mut multipart: Multipart,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();

    let mut file_content: Option<Vec<u8>> = None;
    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            let data = field.bytes().await.unwrap_or_default();
            file_content = Some(data.to_vec());
        }
    }

    let file_data = match file_content {
        Some(data) => data,
        None => return ApiResponse::bad_request("缺少 file 字段"),
    };

    let json_str = match String::from_utf8(file_data) {
        Ok(s) => s,
        Err(e) => {
            return ApiResponse::from(TopemsError::FileFormatError(format!("文件编码错误: {}", e)))
        }
    };

    let template_data: serde_json::Value = match serde_json::from_str(&json_str) {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(TopemsError::FileFormatError(format!(
                "JSON 解析失败: {}",
                e
            )))
        }
    };

    let create_req: CreateVoucherTemplateRequest = match serde_json::from_value(template_data) {
        Ok(r) => r,
        Err(e) => {
            return ApiResponse::from(TopemsError::ValidationFailed(format!("参数错误: {}", e)))
        }
    };
    match service
        .create_voucher_template(tenant_id, create_req, &created_by, txn)
        .await
    {
        Ok(template) => ApiResponse::success(
            serde_json::to_value(template).unwrap_or(serde_json::json!({})),
            "导入成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ========== 从源单据查询金额：sale/purchase/payment 三类型 + 兜底默认 ==========

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
/// 查询源单据金额，返回 `{ source_id: Option<amount> }` 映射。
///
/// 语义收紧（B389）：
/// - 查询 / 作用域 / 提交失败 → `Err(String)`，由调用方按场景显形（预览回 400、真实生成逐单拒绝）；
/// - 未知 `source_type` → `Err`，不再静默套 1000.00 继续生成；
/// - 查到但金额缺失或为负 → 该 ID 映射为 `None`，**不在 helper 内伪造金额**；
/// - ID 非法 / 查不到行 → `None`，是否兜底由调用方决定（预览允许并标注，真实生成拒绝）。
async fn resolve_source_amounts(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    tenant_id: Uuid,
    source_type: &str,
    source_ids: &[String],
) -> Result<std::collections::HashMap<String, Option<Decimal>>, String> {
    let mut out = std::collections::HashMap::new();
    if source_ids.is_empty() {
        return Ok(out);
    }

    let stype = source_type.to_ascii_lowercase();
    let snapshot_type: &str = match stype.as_str() {
        "sale" | "sales" | "sales_order" | "salesorder" => "sales_order",
        "purchase" | "purchase_order" | "purchaseorder" => "purchase_order",
        "payment" | "pay" => "payment",
        other => {
            return Err(format!(
                "未知的 source_type：{other}；支持值：sale / purchase / payment"
            ))
        }
    };

    let mut valid_uuids = Vec::with_capacity(source_ids.len());
    let mut uuid_to_id = std::collections::HashMap::new();
    for id in source_ids {
        match Uuid::parse_str(id) {
            Ok(u) => {
                valid_uuids.push(u);
                uuid_to_id.insert(u, id.clone());
            }
            Err(_) => {
                out.insert(id.clone(), None);
            }
        }
    }

    let rows: Vec<(Uuid, Option<Decimal>)> = if valid_uuids.is_empty() {
        Vec::new()
    } else if snapshot_type == "payment" {
        let mut scope = db
            .scope_with(&mut *txn)
            .await
            .map_err(|e| format!("创建支付记录查询作用域失败：{e}"))?;
        let rows = sqlx::query_as::<_, (Uuid, Option<Decimal>)>(only_own_schema_query!(
            "finance",
            r#"SELECT id, total_amount FROM finance.core_finance_payments
               WHERE tenant_id = $1 AND id = ANY($2)"#
        ))
        .bind(tenant_id)
        .bind(&valid_uuids)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| format!("查询 finance.core_finance_payments 失败：{e}"))?;
        scope
            .commit()
            .await
            .map_err(|e| format!("提交支付记录查询作用域失败：{e}"))?;
        rows
    } else {
        let mut scope = db
            .scope_with(&mut *txn)
            .await
            .map_err(|e| format!("创建源单金额快照查询作用域失败：{e}"))?;
        let rows = sqlx::query_as::<_, (Uuid, Option<Decimal>)>(only_own_schema_query!(
            "finance",
            r#"SELECT source_id, payable_amount FROM finance.source_amount_snapshots
               WHERE source_type = $1 AND source_id = ANY($2)"#
        ))
        .bind(snapshot_type)
        .bind(&valid_uuids)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| {
            format!("查询 finance.source_amount_snapshots 失败（source_type={snapshot_type}）：{e}")
        })?;
        scope
            .commit()
            .await
            .map_err(|e| format!("提交源单金额快照查询作用域失败：{e}"))?;
        rows
    };

    for (uuid, amount_opt) in rows {
        if let Some(sid) = uuid_to_id.get(&uuid).cloned() {
            out.insert(sid, amount_opt.filter(|v| !v.is_sign_negative()));
        }
    }
    for id in source_ids {
        out.entry(id.clone()).or_insert(None);
    }

    Ok(out)
}

// ========== 凭证自动生成 ==========

#[derive(Debug, Deserialize, ToSchema)]
pub struct PreviewGenerationRequest {
    pub source_type: String,
    pub source_ids: Vec<String>,
    pub template_id: Uuid,
    pub date: Option<chrono::NaiveDate>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/voucher/generate/preview",
    tag = "Voucher Generation",
    request_body = PreviewGenerationRequest,
    responses(
        (status = 200, description = "预览凭证生成结果成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn preview_generation(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<PreviewGenerationRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);

    let template = match service
        .get_voucher_template(tenant_id, req.template_id, txn)
        .await
    {
        Ok(t) => t,
        Err(e) => return crate::shared::err_resp(e),
    };

    let voucher_date = req.date.unwrap_or_else(|| chrono::Utc::now().date_naive());
    // 从源单据查询金额：sale/purchase/payment → 本地快照/支付表；查询失败或未知类型一律显形（不再静默兜底）
    let amounts = match resolve_source_amounts(
        &state.db,
        &mut *txn,
        tenant_id,
        &req.source_type,
        &req.source_ids,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    // 预览允许 1000.00 兜底，但必须把这些源单列进 fallback_amount_ids，避免看起来像真实金额
    let preview_default = Decimal::from_i128_with_scale(1000_00, 2);
    let mut fallback_amount_ids: Vec<String> = Vec::new();

    let mut previews = Vec::new();
    for source_id in &req.source_ids {
        let amount = match amounts.get(source_id).copied().flatten() {
            Some(v) => v,
            None => {
                fallback_amount_ids.push(source_id.clone());
                preview_default
            }
        };
        let mut entries = Vec::new();
        let mut total_debit = rust_decimal::Decimal::ZERO;
        let mut total_credit = rust_decimal::Decimal::ZERO;

        for line in &template.lines {
            let (debit, credit) = if line.direction == "debit" {
                (amount, rust_decimal::Decimal::ZERO)
            } else {
                (rust_decimal::Decimal::ZERO, amount)
            };
            total_debit += debit;
            total_credit += credit;
            entries.push(serde_json::json!({
                "account_code": line.account_code,
                "description": line.description,
                "direction": line.direction,
                "debit": debit,
                "credit": credit,
                "sort_order": line.sort_order,
            }));
        }

        previews.push(serde_json::json!({
            "source_id": source_id,
            "voucher_no": format!("PREVIEW-{}-{}", template.voucher_type, source_id),
            "voucher_date": voucher_date,
            "voucher_type": template.voucher_type,
            "entries": entries,
            "total_amount": total_debit,
            "total_debit": total_debit,
            "total_credit": total_credit,
        }));
    }

    ApiResponse::success(
        serde_json::json!({
            "previews": previews,
            "total_count": previews.len(),
            "template_id": req.template_id,
            "fallback_amount_ids": fallback_amount_ids,
            "fallback_amount": "1000.00",
            "notice": if fallback_amount_ids.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::json!("以下源单未查到金额，预览按 1000.00 兜底展示；真实生成会被拒绝")
            },
        }),
        "预览成功",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateFromSourceRequest {
    pub source_type: String, // sale/purchase/payment
    pub source_ids: Vec<String>,
    pub template_id: Uuid,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/voucher/generate/from-source",
    tag = "Voucher Generation",
    request_body = GenerateFromSourceRequest,
    responses(
        (status = 200, description = "从源单据生成凭证成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn generate_from_source(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    headers: HeaderMap,
    Json(req): Json<GenerateFromSourceRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();
    let locale = Locale::from_headers(&headers).as_sql();

    let template = match service
        .get_voucher_template(tenant_id, req.template_id, txn)
        .await
    {
        Ok(t) => t,
        Err(e) => return crate::shared::err_resp(e),
    };

    let voucher_type = match template.voucher_type.as_str() {
        "payment" => VoucherType::Payment,
        "receipt" => VoucherType::Receipt,
        "transfer" => VoucherType::Transfer,
        _ => VoucherType::General,
    };

    let voucher_date = chrono::Utc::now();
    // 从源单据查询金额：查询失败/未知类型直接失败；缺金额的源单逐条拒绝，不用 1000.00 伪造金额生成凭证
    let amounts = match resolve_source_amounts(
        &state.db,
        &mut *txn,
        tenant_id,
        &req.source_type,
        &req.source_ids,
    )
    .await
    {
        Ok(a) => a,
        Err(e) => return ApiResponse::server_error(&e),
    };

    let mut voucher_ids = Vec::new();
    let mut errors = Vec::new();

    for source_id in &req.source_ids {
        let Some(amount) = amounts.get(source_id).copied().flatten() else {
            errors.push(format!(
                "源单据 {source_id}: 未查到源单金额（source_type={}），拒绝按默认金额生成凭证",
                req.source_type
            ));
            continue;
        };
        let lines: Vec<VoucherLineRequest> = template
            .lines
            .iter()
            .map(|line| {
                let (debit, credit) = if line.direction == "debit" {
                    (amount, rust_decimal::Decimal::ZERO)
                } else {
                    (rust_decimal::Decimal::ZERO, amount)
                };
                VoucherLineRequest {
                    account_code: line.account_code.clone(),
                    description: line.description.clone(),
                    debit,
                    credit,
                    project_id: None,
                    department_id: None,
                    aux_type: None,
                    aux_id: None,
                }
            })
            .collect();

        let create_req = CreateVoucherRequest {
            voucher_date,
            voucher_type: voucher_type.clone(),
            lines,
            description: Some(format!(
                "从 {} 单据 {} 自动生成",
                req.source_type, source_id
            )),
            template_id: Some(req.template_id),
            company_id: None,
        };

        match service
            .create_voucher(tenant_id, create_req, &created_by, locale, txn)
            .await
        {
            Ok(voucher) => voucher_ids.push(voucher.id),
            Err(e) => errors.push(format!("源单据 {}: {}", source_id, e)),
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "voucher_ids": voucher_ids,
            "generated_count": voucher_ids.len(),
            "errors": errors,
        }),
        &format!("生成完成，成功 {} 张", voucher_ids.len()),
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchGenerateRequest {
    pub rule_ids: Vec<Uuid>,
    pub start_date: Option<chrono::NaiveDate>,
    pub end_date: Option<chrono::NaiveDate>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/voucher/generate/batch",
    tag = "Voucher Generation",
    request_body = BatchGenerateRequest,
    responses(
        (status = 200, description = "批量生成凭证成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn batch_generate(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<BatchGenerateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let generated_by = claims.username.clone();

    let mut all_voucher_ids = Vec::new();
    let mut errors = Vec::new();

    for rule_id in &req.rule_ids {
        let gen_req = GenerateVouchersRequest {
            rule_id: *rule_id,
            source_ids: None,
            start_date: req.start_date,
            end_date: req.end_date,
        };

        match service
            .generate_vouchers(tenant_id, gen_req, &generated_by, txn)
            .await
        {
            Ok(result) => all_voucher_ids.extend(result.voucher_ids),
            Err(e) => errors.push(format!("规则 {}: {}", rule_id, e)),
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "voucher_ids": all_voucher_ids,
            "generated_count": all_voucher_ids.len(),
            "errors": errors,
        }),
        &format!("批量生成完成，成功 {} 张", all_voucher_ids.len()),
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AutoGenerateRequest {
    pub date: chrono::NaiveDate,
    pub rule_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/finance/voucher/generate/auto",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/voucher/generate/auto"), (status = 500, description = "服务内部错误")),
)]
pub async fn auto_generate(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<AutoGenerateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let generated_by = claims.username.clone();

    let rule_ids: Vec<Uuid> = if let Some(rule_id) = req.rule_id {
        vec![rule_id]
    } else {
        // 查询所有活跃规则
        let mut scope = match state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(e) => return crate::shared::err_resp(e),
        };
        let rules: Vec<VoucherGenerationRule> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, source_type, source_filter, mapping_config, output_voucher_type, status, priority, description, created_at, updated_at, created_by FROM finance.finance_voucher_generation_rules WHERE tenant_id = $1 AND status = 'active' ORDER BY priority ASC"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_default();
        if let Err(e) = scope.commit().await {
            tracing::error!("auto_generate 提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
        rules.iter().map(|r| r.id).collect()
    };

    if rule_ids.is_empty() {
        return ApiResponse::success(
            serde_json::json!({
                "voucher_ids": [],
                "generated_count": 0,
                "matched_rules": 0,
            }),
            "未找到匹配的生成规则",
        );
    }

    let matched_count = rule_ids.len();
    let mut all_voucher_ids = Vec::new();
    let mut errors = Vec::new();

    for rule_id in &rule_ids {
        let gen_req = GenerateVouchersRequest {
            rule_id: *rule_id,
            source_ids: None,
            start_date: Some(req.date),
            end_date: Some(req.date),
        };

        match service
            .generate_vouchers(tenant_id, gen_req, &generated_by, txn)
            .await
        {
            Ok(result) => all_voucher_ids.extend(result.voucher_ids),
            Err(e) => errors.push(format!("规则 {}: {}", rule_id, e)),
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "voucher_ids": all_voucher_ids,
            "generated_count": all_voucher_ids.len(),
            "matched_rules": matched_count,
            "errors": errors,
        }),
        &format!("自动生成完成，成功 {} 张", all_voucher_ids.len()),
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/finance/voucher/generate/regenerate/{original_voucher_id}",
    tag = "Auto-Backfill",
    params(
        ("original_voucher_id" = String, Path, description = "original_voucher_id"),
    ),
    responses((status = 200, description = "post /api/finance/voucher/generate/regenerate/{original_voucher_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn regenerate(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    headers: HeaderMap,
    Path(original_voucher_id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();
    let locale = Locale::from_headers(&headers).as_sql();

    // 获取原始凭证
    let original = match service
        .get_voucher(tenant_id, original_voucher_id, txn)
        .await
    {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(e),
    };

    // 创建冲销凭证（借贷互换）
    let reversal_lines: Vec<VoucherLineRequest> = original
        .lines
        .iter()
        .map(|line| VoucherLineRequest {
            account_code: line.account_code.clone(),
            description: Some(format!("冲销原凭证 {}", original.voucher_no)),
            debit: line.credit, // 借贷互换
            credit: line.debit,
            project_id: line.project_id,
            department_id: line.department_id,
            aux_type: line.aux_type.clone(),
            aux_id: line.aux_id,
        })
        .collect();

    // 冲销凭证必须继承原凭证的记账主体（VoucherResponse 不暴露 company_id，直接读表）
    let mut read_scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let original_company_id: Uuid = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT company_id FROM finance.core_finance_vouchers WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(original_voucher_id)
    .bind(tenant_id)
    .fetch_one(&mut read_scope)
    .await
    {
        Ok(id) => id,
        Err(e) => {
            return crate::shared::err_resp(TopemsError::DatabaseQuery(format!(
                "读取原凭证记账主体失败: {e}"
            )))
        }
    };
    if let Err(e) = read_scope.commit().await {
        tracing::error!(error = %e, "读取原凭证记账主体后提交只读作用域失败");
    }

    let reversal_req = CreateVoucherRequest {
        voucher_date: chrono::Utc::now(),
        voucher_type: original.voucher_type.clone(),
        lines: reversal_lines,
        description: Some(format!("冲销凭证 {}", original.voucher_no)),
        template_id: None,
        company_id: Some(original_company_id),
    };

    let reversal_voucher = match service
        .create_voucher(tenant_id, reversal_req, &created_by, locale, txn)
        .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("冲销凭证创建失败", e)),
    };

    // 重新生成新凭证（复制原始凭证分录）
    let new_lines: Vec<VoucherLineRequest> = original
        .lines
        .iter()
        .map(|line| VoucherLineRequest {
            account_code: line.account_code.clone(),
            description: line.description.clone(),
            debit: line.debit,
            credit: line.credit,
            project_id: line.project_id,
            department_id: line.department_id,
            aux_type: line.aux_type.clone(),
            aux_id: line.aux_id,
        })
        .collect();

    let new_req = CreateVoucherRequest {
        voucher_date: chrono::Utc::now(),
        voucher_type: original.voucher_type.clone(),
        lines: new_lines,
        description: Some(format!("重新生成自凭证 {}", original.voucher_no)),
        template_id: None,
        company_id: Some(original_company_id),
    };

    match service
        .create_voucher(tenant_id, new_req, &created_by, locale, txn)
        .await
    {
        Ok(new_voucher) => ApiResponse::success(
            serde_json::json!({
                "original_voucher_id": original_voucher_id,
                "reversal_voucher_id": reversal_voucher.id,
                "new_voucher_id": new_voucher.id,
            }),
            "重新生成成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("新凭证创建失败", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_copy_template_request_deserialize() {
        let json = r#"{"new_code": "TPL002", "new_name": "复制模板"}"#;
        let request: CopyTemplateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.new_code.as_deref(), Some("TPL002"));
        assert_eq!(request.new_name, "复制模板");
    }

    #[test]
    fn test_copy_template_request_minimal() {
        let json = r#"{"new_name": "新模板"}"#;
        let request: CopyTemplateRequest = serde_json::from_str(json).unwrap();
        assert!(request.new_code.is_none());
        assert_eq!(request.new_name, "新模板");
    }

    #[test]
    fn test_toggle_template_request_deserialize() {
        let json = r#"{"isactive": true}"#;
        let request: ToggleTemplateRequest = serde_json::from_str(json).unwrap();
        assert!(request.isactive);
    }

    #[test]
    fn test_toggle_template_request_false() {
        let json = r#"{"isactive": false}"#;
        let request: ToggleTemplateRequest = serde_json::from_str(json).unwrap();
        assert!(!request.isactive);
    }

    #[test]
    fn test_match_template_request_deserialize() {
        let json = r#"{
            "source_module": "purchase",
            "source_type": "invoice",
            "company_id": "comp1",
            "amount": 1000.0,
            "extra_data": {"key": "value"}
        }"#;
        let request: MatchTemplateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.source_module.as_deref(), Some("purchase"));
        assert_eq!(request.source_type.as_deref(), Some("invoice"));
        assert_eq!(request.company_id.as_deref(), Some("comp1"));
        assert_eq!(request.amount, Some(1000.0));
        assert!(request.extra_data.is_some());
    }

    #[test]
    fn test_match_template_request_minimal() {
        let json = r#"{}"#;
        let request: MatchTemplateRequest = serde_json::from_str(json).unwrap();
        assert!(request.source_module.is_none());
        assert!(request.source_type.is_none());
        assert!(request.company_id.is_none());
        assert!(request.amount.is_none());
        assert!(request.extra_data.is_none());
    }

    #[test]
    fn test_usage_stats_query_params_deserialize() {
        let json = r#"{"start_date": "2024-01-01", "end_date": "2024-01-31"}"#;
        let params: UsageStatsQueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.start_date.as_deref(), Some("2024-01-01"));
        assert_eq!(params.end_date.as_deref(), Some("2024-01-31"));
    }

    #[test]
    fn test_export_query_params_deserialize() {
        let json = r#"{"format": "excel"}"#;
        let params: ExportQueryParams = serde_json::from_str(json).unwrap();
        assert_eq!(params.format.as_deref(), Some("excel"));
    }

    #[test]
    fn test_toggle_rule_request_deserialize() {
        let json = r#"{"isactive": true}"#;
        let request: ToggleRuleRequest = serde_json::from_str(json).unwrap();
        assert!(request.isactive);
    }
}
