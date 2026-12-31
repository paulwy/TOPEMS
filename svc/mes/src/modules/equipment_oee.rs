//! Equipment OEE handlers

use axum::{
    extract::Extension, extract::Path, extract::Query, extract::State, routing::get, Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Decimal;
use sqlx::types::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/equipment-oee",
            get(list_oee_records).post(create_oee_record),
        )
        .route(
            "/equipment-oee/{id}",
            get(get_oee_record)
                .put(update_oee_record)
                .delete(delete_oee_record),
        )
        .route("/equipment-oee/statistics", get(get_oee_statistics))
        .route(
            "/equipment-oee/{equipment_id}/efficiency",
            get(get_equipment_efficiency_analysis),
        )
        // 前端契约兜底：模板带可选路径段 — 待上游支持
        .route(
            "/equipment-oee/statistics/{_id}",
            get(get_oee_statistics_alias),
        )
        // 前端模板 /equipment-oee/{id}/efficiency/{rid} 双段兜底
        .route(
            "/equipment-oee/{equipment_id}/efficiency/{rid}",
            get(stub_efficiency_detail),
        )
}

/// 设备效率详情用的紧凑行：`quality_rate` 列是 `numeric(18,4)`，按 `Decimal` 读；其余三率仍是 `double precision`。
#[derive(sqlx::FromRow)]
struct OeeCompactRow {
    id: Uuid,
    equipment_id: Uuid,
    record_date: DateTime<Utc>,
    availability: Option<f64>,
    performance: Option<f64>,
    quality_rate: Option<Decimal>,
    oee: Option<f64>,
}

/// 前端模板 `/equipment-oee/{equipment_id}/efficiency/{rid}` 的兼容实现：
/// `rid` 只占位不参与查询，返回该设备最近 10 条 OEE 记录。
#[utoipa::path(
    security(("BearerAuth" = ["mes:read"])),
    get,
    path = "/api/mes/equipment-oee/{equipment_id}/efficiency/{rid}",
    tag = "mes",
    params(
        ("equipment_id" = String, Path, description = "设备ID"),
        ("rid" = String, Path, description = "兼容占位段，不参与查询"),
    ),
    responses(
        (status = 200, description = "OK"),
        (status = 500, description = "Internal server error")
    )
)]
async fn stub_efficiency_detail(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((equipment_id, _rid)): Path<(String, String)>,
) -> ApiResponse<Vec<serde_json::Value>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeRead).await {
        return e;
    }

    let equipment_uuid = match Uuid::parse_str(&equipment_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的设备ID"),
    };

    let tenant_id = get_tenant_id(&claims);

    // 租户作用域读：equipment_oee 受 RLS 保护，裸 pool 无 app.tenant_id GUC 会返回 0 行。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("设备效率详情查询失败");
        }
    };

    // quality_rate 在 20261221205000_data_layer_hardening_tx.sql 里被改成 numeric(18,4)，
    // 原实现用 Row::get::<Option<f64>> 解码，类型不匹配时直接 panic；这里按列类型读 Decimal。
    let rows = sqlx::query_as::<_, OeeCompactRow>(
        r#"SELECT id, equipment_id, record_date,
                  availability::double precision AS availability,
                  performance::double precision AS performance,
                  quality_rate,
                  oee::double precision AS oee
           FROM mes.equipment_oee
           WHERE equipment_id = $1
             AND tenant_id = $2::uuid
             AND deleted_at IS NULL
           ORDER BY record_date DESC
           LIMIT 10"#,
    )
    .bind(equipment_uuid)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let records: Vec<serde_json::Value> = rows
                .into_iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.id,
                        "equipment_id": r.equipment_id,
                        "record_date": r.record_date,
                        "availability_rate": r.availability.unwrap_or(0.0) * 100.0,
                        "performance_rate": r.performance.unwrap_or(0.0) * 100.0,
                        "quality_rate": ratio_pct(r.quality_rate.unwrap_or_default()),
                        "oee_value": r.oee.unwrap_or(0.0) * 100.0,
                    })
                })
                .collect();
            ApiResponse::success(records, "设备效率详情查询成功")
        }
        Err(e) => {
            tracing::error!("Failed to query equipment oee detail: {}", e);
            ApiResponse::server_error("设备效率详情查询失败")
        }
    }
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListOeeRecordsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    shift: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OeeRecordResponse {
    pub id: Uuid,
    pub equipment_id: Uuid,
    pub equipment_name: Option<String>,
    pub equipment_code: Option<String>,
    pub record_date: DateTime<Utc>,
    pub planned_production_time: f64,
    pub run_time: f64,
    pub downtime: f64,
    pub ideal_cycle_time: f64,
    pub total_count: f64,
    pub good_count: f64,
    pub reject_count: f64,
    pub availability: f64,
    pub performance: f64,
    pub quality: f64,
    pub oee: f64,
    pub shift: Option<String>,
    pub operator: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OeeEquipmentStat {
    pub equipment_id: Uuid,
    pub equipment_name: String,
    pub equipment_code: String,
    pub availability: f64,
    pub performance: f64,
    pub quality: f64,
    pub oee: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OeeTrendItem {
    pub date: String,
    pub availability: f64,
    pub performance: f64,
    pub quality: f64,
    pub oee: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OeeStatisticsResponse {
    pub total_records: i64,
    pub avg_availability: f64,
    pub avg_performance: f64,
    pub avg_quality: f64,
    pub avg_oee: f64,
    pub trend: Vec<OeeTrendItem>,
    pub by_equipment: Vec<OeeEquipmentStat>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EquipmentEfficiencyAnalysis {
    pub equipment_id: Uuid,
    pub equipment_name: String,
    pub equipment_no: String,
    pub oee: f64,
    pub availability: f64,
    pub performance: f64,
    pub quality_rate: f64,
    pub rank: i32,
    pub trend: f64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListOeeRecordsResponse {
    pub records: Vec<OeeRecordResponse>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateOeeRecordRequest {
    pub equipment_id: Uuid,
    pub record_date: DateTime<Utc>,
    pub planned_production_time: f64,
    pub actual_run_time: f64,
    pub downtime: f64,
    pub ideal_cycle_time: f64,
    pub actual_output: f64,
    pub good_output: f64,
    pub defective_output: f64,
    pub shift: Option<String>,
    pub operator: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateOeeRecordRequest {
    pub planned_production_time: Option<f64>,
    pub actual_run_time: Option<f64>,
    pub downtime: Option<f64>,
    pub ideal_cycle_time: Option<f64>,
    pub actual_output: Option<f64>,
    pub good_output: Option<f64>,
    pub defective_output: Option<f64>,
    pub shift: Option<String>,
    pub operator: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct OeeStatisticsQuery {
    pub equipment_id: Option<Uuid>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

/// 非负有限数值校验：NaN、无穷、负数一律拒绝，`Ok` 返回原值。
fn ensure_non_negative(field: &str, value: f64) -> Result<f64, String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{field}必须是非负有限数值"));
    }
    Ok(value)
}

/// 库内比率（0–1）转对外百分比（0–100）。
///
/// `quality_rate` 列自 `20261221205000_data_layer_hardening_tx.sql` 起是 `numeric(18,4)`，
/// 因此按 `Decimal` 读（不再 `::double precision` / f64 解码，符合
/// `docs/developer/standards/money-type-convention.md` §2「列类型优先」）；换算也留在
/// Decimal 域，最后一步才转 f64 交给 DTO。
fn ratio_pct(value: Decimal) -> f64 {
    f64::try_from(value * Decimal::from(100)).unwrap_or(0.0)
}

/// 计算可用率 / 性能 / 质量 / OEE。
///
/// **三率一律以 0–1 比率返回并落库**：`availability`、`performance`、`oee` 列在
/// `20260921000106_mes_schema_align.sql` 里是 DOUBLE PRECISION，`availability`/`oee`
/// 在 `20260926120000_app_schema_tables.sql` 里是 `numeric(5,4)`，两套定义都只容得下 0–1；
/// 对外响应统一乘 100 转百分比。原实现返回百分比（0–100）再落库，读路径又乘 100，
/// 同一字段在列表里会放大 100 倍，效率分析的分级阈值（0.85 / 0.75 / 0.60）则永远判为 excellent。
///
/// **存量数据必须回填，本 PR 不负责**：现网列类型并不统一——`availability`、`performance`、
/// `oee` 至今仍是 `double precision`（初始化脚本是 `CREATE TABLE IF NOT EXISTS`，对已存在
/// 的表不生效，不会把列改成 `numeric(5,4)`），而 `quality_rate` 自
/// `20261221205000_data_layer_hardening_tx.sql` 起已被改成 `numeric(18,4)`；
/// `fixtures/full_schema_contract.sql` 是迁移前快照，不能当现网依据。旧实现按百分比写入并
/// 原样落库，因此历史行仍是 0–100。回填单独走迁移
/// `20261231020000_mes_oee_ratio_backfill.sql`（判据：只换算 > 1 的行，(0,1] 歧义区只报不改；
/// `quality_rate` 按 `numeric(18,4)` 的 4 位小数舍入），本 PR 只统一代码口径。
fn calculate_oee(
    planned_time: f64,
    run_time: f64,
    ideal_cycle_time: f64,
    actual_output: f64,
    good_output: f64,
) -> (f64, f64, f64, f64) {
    let availability = if planned_time > 0.0 {
        (run_time / planned_time).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let performance = if run_time > 0.0 && ideal_cycle_time > 0.0 {
        ((actual_output * ideal_cycle_time) / run_time).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let quality = if actual_output > 0.0 {
        (good_output / actual_output).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let oee = availability * performance * quality;

    (availability, performance, quality, oee)
}

// ==================== Equipment OEE Handlers ====================

/// OEE 记录行（`quality_rate` 在 SQL 里已转 double precision）。
#[derive(sqlx::FromRow)]
struct OeeRecordRow {
    id: Uuid,
    equipment_id: Uuid,
    record_date: DateTime<Utc>,
    planned_production_time: f64,
    actual_run_time: f64,
    downtime: Option<f64>,
    ideal_cycle_time: f64,
    actual_output: f64,
    good_output: f64,
    defective_output: Option<f64>,
    availability: Option<f64>,
    performance: Option<f64>,
    quality_rate: Option<Decimal>,
    oee: Option<f64>,
    shift: Option<String>,
    operator: Option<String>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    equipment_name: Option<String>,
    equipment_code: Option<String>,
}

impl OeeRecordRow {
    /// 库内存 0–1 比率，对外统一乘 100 输出百分比。
    fn into_response(self) -> OeeRecordResponse {
        OeeRecordResponse {
            id: self.id,
            equipment_id: self.equipment_id,
            equipment_name: self.equipment_name,
            equipment_code: self.equipment_code,
            record_date: self.record_date,
            planned_production_time: self.planned_production_time,
            run_time: self.actual_run_time,
            downtime: self.downtime.unwrap_or(0.0),
            ideal_cycle_time: self.ideal_cycle_time,
            total_count: self.actual_output,
            good_count: self.good_output,
            reject_count: self.defective_output.unwrap_or(0.0),
            availability: self.availability.unwrap_or(0.0) * 100.0,
            performance: self.performance.unwrap_or(0.0) * 100.0,
            quality: ratio_pct(self.quality_rate.unwrap_or_default()),
            oee: self.oee.unwrap_or(0.0) * 100.0,
            shift: self.shift,
            operator: self.operator,
            notes: self.notes,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// OEE 记录的统一 SELECT 列：`oee` 是表别名，`e` 为设备表别名。
const OEE_SELECT_COLUMNS: &str = r#"
    oee.id, oee.equipment_id, oee.record_date,
    oee.planned_production_time, oee.actual_run_time, oee.downtime,
    oee.ideal_cycle_time, oee.actual_output, oee.good_output, oee.defective_output,
    oee.availability, oee.performance,
    oee.quality_rate,
    oee.oee::double precision AS oee,
    oee.shift, oee.operator, oee.notes, oee.created_at, oee.updated_at,
    e.equipment_name AS equipment_name, e.equipment_code AS equipment_code
"#;

/// 设备表关联条件：必须带租户与软删过滤，否则会读到其他租户/已删设备的名称，
/// 搜索也会命中不属于当前租户的设备名。
const OEE_EQUIPMENT_JOIN: &str =
    " LEFT JOIN mes.equipment e ON oee.equipment_id = e.id AND e.tenant_id = $1::uuid AND e.deleted_at IS NULL";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment-oee",
    tag = "mes",
    params(
        ("page" = Option<i32>, Query, description = "页码"),
        ("page_size" = Option<i32>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("shift" = Option<String>, Query, description = "班次过滤"),
    ),
    responses(
        (status = 200, description = "OEE记录列表", body = ApiResponse<ListOeeRecordsResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_oee_records(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListOeeRecordsQuery>,
) -> ApiResponse<ListOeeRecordsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeRead).await {
        return e;
    }

    // 分页收缩到 [1, 200]：page=0 会让 OFFSET 变负（PG 报错 500），page_size 无上限等于拉全表。
    let page = i64::from(query.page.unwrap_or(1).clamp(1, i32::MAX));
    let page_size = i64::from(query.page_size.unwrap_or(10).clamp(1, 200));
    let offset = (page - 1) * page_size;

    // 固定占位符：$1 tenant、$2 shift、$3 search（三列共用）、$4/$5 LIMIT/OFFSET。
    let tenant_uuid = get_tenant_id(&claims);
    let shift = query
        .shift
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let search = query
        .search
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s));

    macro_rules! oee_where {
        () => {
            " WHERE oee.deleted_at IS NULL \
             AND oee.tenant_id = $1::uuid \
             AND ($2::text IS NULL OR oee.shift = $2::text) \
             AND ($3::text IS NULL OR e.equipment_name ILIKE $3::text \
                             OR e.equipment_code ILIKE $3::text \
                             OR oee.operator ILIKE $3::text)"
        };
    }

    // 租户作用域读：equipment_oee 受 RLS 保护，裸 pool 无 app.tenant_id GUC 会返回 0 行。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取OEE记录列表失败");
        }
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM mes.equipment_oee oee{}{}",
        OEE_EQUIPMENT_JOIN,
        oee_where!()
    );

    let count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql.as_str()))
        .bind(tenant_uuid)
        .bind(shift.as_deref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count OEE records: {}", e);
            return ApiResponse::server_error("获取OEE记录列表失败");
        }
    };

    let fetch_sql = format!(
        "SELECT {}{}{} ORDER BY oee.record_date DESC LIMIT $4 OFFSET $5",
        OEE_SELECT_COLUMNS,
        OEE_EQUIPMENT_JOIN,
        oee_where!()
    );

    let fetch_query = sqlx::query_as::<_, OeeRecordRow>(sqlx::AssertSqlSafe(fetch_sql.as_str()))
        .bind(tenant_uuid)
        .bind(shift.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let records = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch OEE records: {}", e);
            return ApiResponse::server_error("获取OEE记录列表失败");
        }
    };

    let records_list: Vec<OeeRecordResponse> = records
        .into_iter()
        .map(OeeRecordRow::into_response)
        .collect();

    ApiResponse::success(
        ListOeeRecordsResponse {
            records: records_list,
            total,
            page,
            page_size,
        },
        "获取OEE记录列表成功",
    )
}

/// INSERT / UPDATE 的 RETURNING 行（不含设备名，需另行回查）。
/// `quality_rate` 是 `numeric(18,4)`，按 `Decimal` 读；其余三率仍是 `double precision`。
#[derive(sqlx::FromRow)]
struct OeeWriteRow {
    id: Uuid,
    equipment_id: Uuid,
    record_date: DateTime<Utc>,
    planned_production_time: f64,
    actual_run_time: f64,
    downtime: Option<f64>,
    ideal_cycle_time: f64,
    actual_output: f64,
    good_output: f64,
    defective_output: Option<f64>,
    availability: Option<f64>,
    performance: Option<f64>,
    quality_rate: Option<Decimal>,
    oee: Option<f64>,
    shift: Option<String>,
    operator: Option<String>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const OEE_WRITE_RETURNING: &str = r#"
    id, equipment_id, record_date,
    planned_production_time, actual_run_time, downtime,
    ideal_cycle_time, actual_output, good_output, defective_output,
    availability, performance,
    quality_rate,
    oee::double precision AS oee,
    shift, operator, notes, created_at, updated_at
"#;

impl OeeWriteRow {
    fn into_response(
        self,
        equipment_name: Option<String>,
        equipment_code: Option<String>,
    ) -> OeeRecordResponse {
        OeeRecordResponse {
            id: self.id,
            equipment_id: self.equipment_id,
            equipment_name,
            equipment_code,
            record_date: self.record_date,
            planned_production_time: self.planned_production_time,
            run_time: self.actual_run_time,
            downtime: self.downtime.unwrap_or(0.0),
            ideal_cycle_time: self.ideal_cycle_time,
            total_count: self.actual_output,
            good_count: self.good_output,
            reject_count: self.defective_output.unwrap_or(0.0),
            availability: self.availability.unwrap_or(0.0) * 100.0,
            performance: self.performance.unwrap_or(0.0) * 100.0,
            quality: ratio_pct(self.quality_rate.unwrap_or_default()),
            oee: self.oee.unwrap_or(0.0) * 100.0,
            shift: self.shift,
            operator: self.operator,
            notes: self.notes,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct EquipmentLookupRow {
    equipment_name: String,
    equipment_code: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/equipment-oee",
    tag = "mes",
    request_body = CreateOeeRecordRequest,
    responses(
        (status = 200, description = "OEE记录创建成功", body = ApiResponse<OeeRecordResponse>),
        (status = 400, description = "参数不合法"),
        (status = 409, description = "同一设备同日期同班次已存在记录"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_oee_record(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateOeeRecordRequest>,
) -> ApiResponse<OeeRecordResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeWrite).await {
        return e;
    }

    // 写操作必须携带有效租户：缺失/零租户返回 400。
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    // 入参校验：任一非法直接 400，不做静默截断。
    let planned = match ensure_non_negative("计划生产时间", req.planned_production_time) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if planned <= 0.0 {
        return ApiResponse::bad_request("计划生产时间必须大于 0");
    }
    let run_time = match ensure_non_negative("实际运行时间", req.actual_run_time) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let downtime = match ensure_non_negative("停机时间", req.downtime) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let cycle_time = match ensure_non_negative("理想节拍时间", req.ideal_cycle_time) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let actual_output = match ensure_non_negative("实际产量", req.actual_output) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let good_output = match ensure_non_negative("合格品数量", req.good_output) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let defective_output = match ensure_non_negative("不良品数量", req.defective_output) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if run_time > planned {
        return ApiResponse::bad_request("实际运行时间不能大于计划生产时间");
    }
    if downtime > planned {
        return ApiResponse::bad_request("停机时间不能大于计划生产时间");
    }
    if good_output > actual_output {
        return ApiResponse::bad_request("合格品数量不能大于实际产量");
    }

    let now = Utc::now();

    let (availability, performance, quality_rate, oee) =
        calculate_oee(planned, run_time, cycle_time, actual_output, good_output);

    // 写作用域：INSERT 与随后回查设备名同属一个租户事务。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("创建OEE记录失败");
        }
    };

    let equipment = sqlx::query_as::<_, EquipmentLookupRow>(
        "SELECT equipment_name, equipment_code FROM mes.equipment \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(req.equipment_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let equipment = match equipment {
        Ok(Some(e)) => e,
        Ok(None) => return ApiResponse::bad_request("设备不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("Failed to load equipment: {}", e);
            return ApiResponse::server_error("创建OEE记录失败");
        }
    };

    // 表上有 UNIQUE (equipment_id, record_date, shift)（20261007000005）。
    // shift 可空，PG 对 NULL 不做去重，这里用 IS NOT DISTINCT FROM 显式判重，避免撞 23505 变 500。
    let duplicated = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM mes.equipment_oee \
         WHERE equipment_id = $1 AND tenant_id = $2::uuid \
           AND shift IS NOT DISTINCT FROM $3::varchar \
           AND DATE(record_date) = ($4::timestamptz)::date \
           AND deleted_at IS NULL)",
    )
    .bind(req.equipment_id)
    .bind(tenant_id)
    .bind(req.shift.as_deref())
    .bind(req.record_date)
    .fetch_one(&mut scope)
    .await;

    match duplicated {
        Ok(false) => {}
        Ok(true) => return ApiResponse::conflict("该设备同一日期与班次已存在 OEE 记录"),
        Err(e) => {
            tracing::error!("Failed to check duplicated OEE record: {}", e);
            return ApiResponse::server_error("创建OEE记录失败");
        }
    }

    let sql = format!(
        r#"INSERT INTO mes.equipment_oee (
            equipment_id, record_date,
            planned_production_time, actual_run_time, downtime,
            ideal_cycle_time, actual_output, good_output, defective_output,
            availability, performance, quality_rate, oee,
            shift, operator, notes, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $17, $18)
        RETURNING {}"#,
        OEE_WRITE_RETURNING
    );

    let result = sqlx::query_as::<_, OeeWriteRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(req.equipment_id)
        .bind(req.record_date)
        .bind(planned)
        .bind(run_time)
        .bind(downtime)
        .bind(cycle_time)
        .bind(actual_output)
        .bind(good_output)
        .bind(defective_output)
        .bind(availability)
        .bind(performance)
        .bind(quality_rate)
        .bind(oee)
        .bind(req.shift.as_deref())
        .bind(req.operator.as_deref())
        .bind(req.notes.as_deref())
        .bind(now)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create OEE record: {}", e);
            return ApiResponse::server_error("创建OEE记录失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交OEE记录事务失败: {}", e);
        return ApiResponse::server_error("创建OEE记录失败");
    }

    let record = result.into_response(
        Some(equipment.equipment_name),
        Some(equipment.equipment_code),
    );

    ApiResponse::success(record, "OEE记录创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment-oee/{id}",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "OEE记录ID"),
    ),
    responses(
        (status = 200, description = "OEE记录详情", body = ApiResponse<OeeRecordResponse>),
        (status = 404, description = "OEE记录不存在"),
    ),
)]
pub async fn get_oee_record(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OeeRecordResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeRead).await {
        return e;
    }

    let tenant_uuid = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取OEE记录失败");
        }
    };

    // 占位符顺序：$1 tenant（JOIN 与 WHERE 共用）、$2 记录 ID。
    let sql = format!(
        "SELECT {} FROM mes.equipment_oee oee{} \
         WHERE oee.id = $2 AND oee.tenant_id = $1::uuid AND oee.deleted_at IS NULL",
        OEE_SELECT_COLUMNS, OEE_EQUIPMENT_JOIN
    );

    let result = sqlx::query_as::<_, OeeRecordRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_uuid)
        .bind(id)
        .fetch_optional(&mut scope)
        .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row.into_response(), "获取OEE记录成功"),
        Ok(None) => ApiResponse::not_found("OEE记录不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch OEE record: {}", e);
            ApiResponse::server_error("获取OEE记录失败")
        }
    }
}

/// UPDATE 前的原值快照，用于与请求里的可选字段合并后再校验。
#[derive(sqlx::FromRow)]
struct OeeExistingRow {
    planned_production_time: f64,
    actual_run_time: f64,
    downtime: Option<f64>,
    ideal_cycle_time: f64,
    actual_output: f64,
    good_output: f64,
    defective_output: Option<f64>,
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/equipment-oee/{id}",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "OEE记录ID"),
    ),
    request_body = UpdateOeeRecordRequest,
    responses(
        (status = 200, description = "OEE记录更新成功", body = ApiResponse<OeeRecordResponse>),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "OEE记录不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_oee_record(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOeeRecordRequest>,
) -> ApiResponse<OeeRecordResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeWrite).await {
        return e;
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新OEE记录失败");
        }
    };

    // deleted_at IS NULL：已软删的记录不允许再被改写。
    let existing = sqlx::query_as::<_, OeeExistingRow>(
        r#"
        SELECT planned_production_time, actual_run_time, downtime,
               ideal_cycle_time, actual_output, good_output, defective_output
        FROM mes.equipment_oee
        WHERE id = $1
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(e)) => e,
        Ok(None) => return ApiResponse::not_found("OEE记录不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch OEE record: {}", e);
            return ApiResponse::server_error("更新OEE记录失败");
        }
    };

    // 请求字段全部可选，先与原值合并再统一校验，避免部分更新绕过校验。
    let planned_time = req
        .planned_production_time
        .unwrap_or(existing.planned_production_time);
    let run_time = req.actual_run_time.unwrap_or(existing.actual_run_time);
    let downtime = req.downtime.or(existing.downtime).unwrap_or(0.0);
    let cycle_time = req.ideal_cycle_time.unwrap_or(existing.ideal_cycle_time);
    let output = req.actual_output.unwrap_or(existing.actual_output);
    let good = req.good_output.unwrap_or(existing.good_output);
    let defective = req
        .defective_output
        .or(existing.defective_output)
        .unwrap_or(0.0);

    for (field, value) in [
        ("计划生产时间", planned_time),
        ("实际运行时间", run_time),
        ("停机时间", downtime),
        ("理想节拍时间", cycle_time),
        ("实际产量", output),
        ("合格品数量", good),
        ("不良品数量", defective),
    ] {
        if let Err(msg) = ensure_non_negative(field, value) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if planned_time <= 0.0 {
        return ApiResponse::bad_request("计划生产时间必须大于 0");
    }
    if run_time > planned_time {
        return ApiResponse::bad_request("实际运行时间不能大于计划生产时间");
    }
    if downtime > planned_time {
        return ApiResponse::bad_request("停机时间不能大于计划生产时间");
    }
    if good > output {
        return ApiResponse::bad_request("合格品数量不能大于实际产量");
    }

    let (availability, performance, quality_rate, oee) =
        calculate_oee(planned_time, run_time, cycle_time, output, good);

    // 可选字段用 COALESCE 保留原值（传 null 表示不修改，无法清空）。
    let sql = format!(
        r#"
        UPDATE mes.equipment_oee SET
            planned_production_time = COALESCE($2, planned_production_time),
            actual_run_time = COALESCE($3, actual_run_time),
            downtime = COALESCE($4, downtime),
            ideal_cycle_time = COALESCE($5, ideal_cycle_time),
            actual_output = COALESCE($6, actual_output),
            good_output = COALESCE($7, good_output),
            defective_output = COALESCE($8, defective_output),
            availability = $9,
            performance = $10,
            quality_rate = $11,
            oee = $12,
            shift = COALESCE($13, shift),
            operator = COALESCE($14, operator),
            notes = COALESCE($15, notes),
            updated_at = $16
        WHERE id = $1 AND tenant_id = $17::uuid AND deleted_at IS NULL
        RETURNING {}"#,
        OEE_WRITE_RETURNING
    );

    let result = sqlx::query_as::<_, OeeWriteRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(id)
        .bind(req.planned_production_time)
        .bind(req.actual_run_time)
        .bind(req.downtime)
        .bind(req.ideal_cycle_time)
        .bind(req.actual_output)
        .bind(req.good_output)
        .bind(req.defective_output)
        .bind(availability)
        .bind(performance)
        .bind(quality_rate)
        .bind(oee)
        .bind(req.shift.as_deref())
        .bind(req.operator.as_deref())
        .bind(req.notes.as_deref())
        .bind(Utc::now())
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to update OEE record: {}", e);
            return ApiResponse::server_error("更新OEE记录失败");
        }
    };

    // 设备名回查必须在提交前完成，提交后事务不可再用于查询。
    let equipment = match result.as_ref() {
        Some(r) => {
            sqlx::query_as::<_, EquipmentLookupRow>(
                "SELECT equipment_name, equipment_code FROM mes.equipment \
                 WHERE id = $1 AND tenant_id = $2::uuid",
            )
            .bind(r.equipment_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await
        }
        None => Ok(None),
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交OEE记录事务失败: {}", e);
        return ApiResponse::server_error("更新OEE记录失败");
    }

    match result {
        Some(r) => {
            // 响应里补回设备名/编号，与 create / get / list 保持同一形状。
            let (name, code) = match equipment {
                Ok(Some(e)) => (Some(e.equipment_name), Some(e.equipment_code)),
                Ok(None) => (None, None),
                Err(e) => {
                    tracing::error!("Failed to load equipment for OEE response: {}", e);
                    (None, None)
                }
            };

            ApiResponse::success(r.into_response(name, code), "OEE记录更新成功")
        }
        None => ApiResponse::not_found("OEE记录不存在"),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/equipment-oee/{id}",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "OEE记录ID"),
    ),
    responses(
        (status = 200, description = "OEE记录删除成功"),
        (status = 404, description = "OEE记录不存在"),
    ),
)]
pub async fn delete_oee_record(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeWrite).await {
        return e;
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除OEE记录失败");
        }
    };

    let result = sqlx::query(
        r#"UPDATE mes.equipment_oee SET deleted_at = NOW()
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#,
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete OEE record: {}", e);
            return ApiResponse::server_error("删除OEE记录失败");
        }
    };

    if result.rows_affected() > 0 {
        if let Err(e) = scope.commit().await {
            tracing::error!("提交OEE记录事务失败: {}", e);
            return ApiResponse::server_error("删除OEE记录失败");
        }
        ApiResponse::success("".to_string(), "OEE记录删除成功")
    } else {
        ApiResponse::not_found("OEE记录不存在")
    }
}

#[derive(sqlx::FromRow)]
struct OeeOverallRow {
    total_records: i64,
    avg_availability: f64,
    avg_performance: f64,
    avg_quality_rate: Decimal,
    avg_oee: f64,
}

#[derive(sqlx::FromRow)]
struct OeeTrendRow {
    date: NaiveDate,
    availability: f64,
    performance: f64,
    quality: Decimal,
    oee: f64,
}

#[derive(sqlx::FromRow)]
struct OeeByEquipmentRow {
    equipment_id: Uuid,
    equipment_name: String,
    equipment_code: String,
    availability: f64,
    performance: f64,
    quality_rate: Decimal,
    oee: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment-oee/statistics",
    tag = "mes",
    params(
        ("equipment_id" = Option<Uuid>, Query, description = "设备ID"),
        ("start_date" = Option<String>, Query, description = "开始日期（YYYY-MM-DD）"),
        ("end_date" = Option<String>, Query, description = "结束日期（YYYY-MM-DD）"),
    ),
    responses(
        (status = 200, description = "OEE统计数据", body = ApiResponse<OeeStatisticsResponse>),
        (status = 400, description = "日期参数不合法"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_oee_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(req): Query<OeeStatisticsQuery>,
) -> ApiResponse<OeeStatisticsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeRead).await {
        return e;
    }

    // 日期解析失败必须报错：静默退化成「全量统计」会让使用者拿到范围外的数字。
    let start_date = match req.start_date.as_deref() {
        Some(s) => match s.trim().parse::<NaiveDate>() {
            Ok(d) => Some(d),
            Err(_) => return ApiResponse::bad_request("start_date 格式应为 YYYY-MM-DD"),
        },
        None => None,
    };
    let end_date = match req.end_date.as_deref() {
        Some(s) => match s.trim().parse::<NaiveDate>() {
            Ok(d) => Some(d),
            Err(_) => return ApiResponse::bad_request("end_date 格式应为 YYYY-MM-DD"),
        },
        None => None,
    };
    if let (Some(s), Some(e)) = (start_date, end_date) {
        if s > e {
            return ApiResponse::bad_request("start_date 不能晚于 end_date");
        }
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取OEE统计数据失败");
        }
    };

    // 总体统计：只按 OEE 表自身过滤，设备维度直接命中 equipment_id。
    let overall = sqlx::query_as::<_, OeeOverallRow>(
        r#"
        SELECT
            COUNT(oee.id) AS total_records,
            COALESCE(AVG(oee.availability), 0) AS avg_availability,
            COALESCE(AVG(oee.performance), 0) AS avg_performance,
            COALESCE(AVG(oee.quality_rate), 0) AS avg_quality_rate,
            COALESCE(AVG(oee.oee), 0) AS avg_oee
        FROM mes.equipment_oee oee
        WHERE oee.tenant_id = $1::uuid
          AND oee.deleted_at IS NULL
          AND ($2::uuid IS NULL OR oee.equipment_id = $2)
          AND ($3::date IS NULL OR oee.record_date >= $3)
          AND ($4::date IS NULL OR oee.record_date <= $4)
        "#,
    )
    .bind(tenant_id)
    .bind(req.equipment_id)
    .bind(start_date)
    .bind(end_date)
    .fetch_one(&mut scope)
    .await;

    let overall = match overall {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch overall OEE stats: {}", e);
            return ApiResponse::server_error("获取OEE统计数据失败");
        }
    };

    // 趋势：区间缺省时取最近 14 天，不再忽略调用方传进来的 start/end。
    let trend_result = sqlx::query_as::<_, OeeTrendRow>(
        r#"
        SELECT
            DATE(oee.record_date) AS date,
            COALESCE(AVG(oee.availability), 0) AS availability,
            COALESCE(AVG(oee.performance), 0) AS performance,
            COALESCE(AVG(oee.quality_rate), 0) AS quality,
            COALESCE(AVG(oee.oee), 0) AS oee
        FROM mes.equipment_oee oee
        WHERE oee.tenant_id = $1::uuid
          AND oee.deleted_at IS NULL
          AND oee.record_date >= COALESCE($2::date, (CURRENT_DATE - INTERVAL '14 days')::date)
          AND oee.record_date < (COALESCE($3::date, CURRENT_DATE) + INTERVAL '1 day')
          AND ($4::uuid IS NULL OR oee.equipment_id = $4)
        GROUP BY DATE(oee.record_date)
        ORDER BY date ASC
        LIMIT 366
        "#,
    )
    .bind(tenant_id)
    .bind(start_date)
    .bind(end_date)
    .bind(req.equipment_id)
    .fetch_all(&mut scope)
    .await;

    let trend: Vec<OeeTrendItem> = match trend_result {
        Ok(rows) => rows
            .into_iter()
            .map(|r| OeeTrendItem {
                date: r.date.to_string(),
                availability: r.availability * 100.0,
                performance: r.performance * 100.0,
                quality: ratio_pct(r.quality),
                oee: r.oee * 100.0,
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch OEE trend: {}", e);
            return ApiResponse::server_error("获取OEE统计数据失败");
        }
    };

    // 按设备统计：设备维度排除软删，OEE 侧同样排除软删记录。
    let by_equip_result = sqlx::query_as::<_, OeeByEquipmentRow>(
        r#"
        SELECT
            e.id AS equipment_id,
            e.equipment_name AS equipment_name,
            e.equipment_code AS equipment_code,
            COALESCE(AVG(oee.availability), 0) AS availability,
            COALESCE(AVG(oee.performance), 0) AS performance,
            COALESCE(AVG(oee.quality_rate), 0) AS quality_rate,
            COALESCE(AVG(oee.oee), 0) AS oee
        FROM mes.equipment e
        LEFT JOIN mes.equipment_oee oee ON e.id = oee.equipment_id
          AND oee.deleted_at IS NULL
          AND ($2::date IS NULL OR oee.record_date >= $2)
          AND ($3::date IS NULL OR oee.record_date <= $3)
        WHERE e.tenant_id = $4::uuid
          AND e.deleted_at IS NULL
          AND ($1::uuid IS NULL OR e.id = $1)
        GROUP BY e.id, e.equipment_name, e.equipment_code
        ORDER BY oee DESC
        "#,
    )
    .bind(req.equipment_id)
    .bind(start_date)
    .bind(end_date)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let by_equipment: Vec<OeeEquipmentStat> = match by_equip_result {
        Ok(rows) => rows
            .into_iter()
            .map(|r| OeeEquipmentStat {
                equipment_id: r.equipment_id,
                equipment_name: r.equipment_name,
                equipment_code: r.equipment_code,
                availability: r.availability * 100.0,
                performance: r.performance * 100.0,
                quality: ratio_pct(r.quality_rate),
                oee: r.oee * 100.0,
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch OEE by equipment: {}", e);
            return ApiResponse::server_error("获取OEE统计数据失败");
        }
    };

    ApiResponse::success(
        OeeStatisticsResponse {
            total_records: overall.total_records,
            avg_availability: overall.avg_availability * 100.0,
            avg_performance: overall.avg_performance * 100.0,
            avg_quality: ratio_pct(overall.avg_quality_rate),
            avg_oee: overall.avg_oee * 100.0,
            trend,
            by_equipment,
        },
        "获取OEE统计数据成功",
    )
}

/// 单设备近 30 天指标 + 同租户排名（排名由窗口函数给出，不再是恒为 1 的序号）。
#[derive(sqlx::FromRow)]
struct OeeEfficiencyRow {
    equipment_id: Uuid,
    equipment_name: String,
    equipment_code: String,
    oee: f64,
    availability: f64,
    performance: f64,
    quality_rate: Decimal,
    rank: i32,
}

/// 近 30 天 / 前 30 天的 OEE 均值，用于算环比 trend。
#[derive(sqlx::FromRow)]
struct OeeTrendDelta {
    recent: f64,
    previous: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment-oee/{equipment_id}/efficiency",
    tag = "mes",
    params(
        ("equipment_id" = String, Path, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "设备效率分析", body = ApiResponse<Vec<EquipmentEfficiencyAnalysis>>),
        (status = 400, description = "设备ID不合法"),
        (status = 404, description = "设备不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn get_equipment_efficiency_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(equipment_id): Path<String>,
) -> ApiResponse<Vec<EquipmentEfficiencyAnalysis>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentOeeRead).await {
        return e;
    }

    let equipment_uuid = match Uuid::parse_str(&equipment_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的设备ID");
        }
    };

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取设备效率分析失败");
        }
    };

    // 设备集合限定同租户 + 未删除；OEE 侧同样排除软删记录。
    let result = sqlx::query_as::<_, OeeEfficiencyRow>(
        r#"
        WITH stats AS (
            SELECT
                e.id AS equipment_id,
                e.equipment_name AS equipment_name,
                e.equipment_code AS equipment_code,
                COALESCE(AVG(oee.oee), 0) AS oee,
                COALESCE(AVG(oee.availability), 0) AS availability,
                COALESCE(AVG(oee.performance), 0) AS performance,
                COALESCE(AVG(oee.quality_rate), 0) AS quality_rate
            FROM mes.equipment e
            LEFT JOIN mes.equipment_oee oee ON e.id = oee.equipment_id
              AND oee.deleted_at IS NULL
              AND oee.record_date >= CURRENT_DATE - INTERVAL '30 days'
              AND oee.tenant_id = $1::uuid
            WHERE e.tenant_id = $1::uuid
              AND e.deleted_at IS NULL
            GROUP BY e.id, e.equipment_name, e.equipment_code
        )
        SELECT
            s.equipment_id, s.equipment_name, s.equipment_code,
            s.oee, s.availability, s.performance, s.quality_rate,
            (RANK() OVER (ORDER BY s.oee DESC))::int AS rank
        FROM stats s
        WHERE s.equipment_id = $2
        "#,
    )
    .bind(tenant_id)
    .bind(equipment_uuid)
    .fetch_optional(&mut scope)
    .await;

    let row = match result {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("设备不存在"),
        Err(err) => {
            tracing::error!("Failed to fetch equipment efficiency: {}", err);
            return ApiResponse::server_error("获取设备效率分析失败");
        }
    };

    // 环比：近 30 天均值 - 前 30 天均值（库内是 0–1 比率，输出乘 100 变百分点）。
    let delta = sqlx::query_as::<_, OeeTrendDelta>(
        r#"
        SELECT
            COALESCE(AVG(CASE WHEN record_date >= CURRENT_DATE - INTERVAL '30 days' THEN oee END), 0) AS recent,
            COALESCE(AVG(CASE WHEN record_date < CURRENT_DATE - INTERVAL '30 days'
                              AND record_date >= CURRENT_DATE - INTERVAL '60 days' THEN oee END), 0) AS previous
        FROM mes.equipment_oee
        WHERE equipment_id = $1
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#,
    )
    .bind(equipment_uuid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let trend = match delta {
        Ok(d) => (d.recent - d.previous) * 100.0,
        Err(e) => {
            tracing::error!("Failed to fetch OEE trend delta: {}", e);
            return ApiResponse::server_error("获取设备效率分析失败");
        }
    };

    // OEE 分级阈值取「设备阈值」设置（未配置回落 75% / 60%）
    let thresholds =
        crate::modules::module_settings::load(&mut scope, tenant_id, "equipment_threshold").await;
    let warning = crate::modules::module_settings::get_f64(&thresholds, "oee_warning_threshold")
        .filter(|v| (0.0..=100.0).contains(v))
        .unwrap_or(75.0)
        / 100.0;
    let critical = crate::modules::module_settings::get_f64(&thresholds, "oee_critical_threshold")
        .filter(|v| (0.0..=100.0).contains(v))
        .unwrap_or(60.0)
        / 100.0;

    // 库内 oee 是 0–1 比率，分级比较必须用比率，输出再统一乘 100。
    let oee_ratio = row.oee;
    let status = if oee_ratio >= 0.85 {
        "excellent".to_string()
    } else if oee_ratio >= warning {
        "good".to_string()
    } else if oee_ratio >= critical {
        "fair".to_string()
    } else {
        "poor".to_string()
    };

    let analysis = EquipmentEfficiencyAnalysis {
        equipment_id: row.equipment_id,
        equipment_name: row.equipment_name,
        equipment_no: row.equipment_code,
        oee: oee_ratio * 100.0,
        availability: row.availability * 100.0,
        performance: row.performance * 100.0,
        quality_rate: ratio_pct(row.quality_rate),
        rank: row.rank,
        trend,
        status,
    };

    ApiResponse::success(vec![analysis], "获取设备效率分析成功")
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment-oee/statistics/{_id}",
    tag = "mes",
    params(
        ("_id" = String, Path, description = "兼容占位段，服务端忽略"),
    ),
    responses((status = 200, description = "get /api/mes/equipment-oee/statistics/{_id}", body = ApiResponse<OeeStatisticsResponse>), (status = 500, description = "服务内部错误")),
)]
pub async fn get_oee_statistics_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(req): Query<OeeStatisticsQuery>,
) -> ApiResponse<OeeStatisticsResponse> {
    get_oee_statistics(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(req),
    )
    .await
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    #[test]
    fn calculate_oee_returns_ratios_not_percentages() {
        // 计划 480 分钟、实际运行 420、理想节拍 0.5 分/件、产量 800、良品 780。
        let (availability, performance, quality, oee) =
            calculate_oee(480.0, 420.0, 0.5, 800.0, 780.0);

        assert!((availability - 0.875).abs() < 1e-9);
        assert!((performance - 400.0 / 420.0).abs() < 1e-9);
        assert!((quality - 0.975).abs() < 1e-9);
        assert!((oee - availability * performance * quality).abs() < 1e-9);
        // 回归点：落库口径必须是 0–1，写成 0–100 会让读路径再乘 100 变成 9500%。
        assert!(oee <= 1.0, "oee 必须是比率，实际 {oee}");
    }

    #[test]
    fn calculate_oee_clamps_out_of_range_inputs() {
        // 运行时间超过计划、产量超过节拍上限、良品数超过产量，都要被夹到 1.0 以内。
        let (availability, performance, quality, oee) =
            calculate_oee(100.0, 500.0, 10.0, 500.0, 900.0);

        assert_eq!(availability, 1.0);
        assert_eq!(performance, 1.0);
        assert_eq!(quality, 1.0);
        assert_eq!(oee, 1.0);
    }

    #[test]
    fn calculate_oee_handles_zero_denominators() {
        let (availability, performance, quality, oee) = calculate_oee(0.0, 0.0, 0.0, 0.0, 0.0);

        assert_eq!(availability, 0.0);
        assert_eq!(performance, 0.0);
        assert_eq!(quality, 0.0);
        assert_eq!(oee, 0.0);
    }

    #[test]
    fn ensure_non_negative_rejects_nan_inf_and_negatives() {
        assert!(ensure_non_negative("字段", -0.1).is_err());
        assert!(ensure_non_negative("字段", f64::NAN).is_err());
        assert!(ensure_non_negative("字段", f64::INFINITY).is_err());
        assert!(ensure_non_negative("字段", f64::NEG_INFINITY).is_err());
        assert_eq!(ensure_non_negative("字段", 0.0).ok(), Some(0.0));
        assert_eq!(ensure_non_negative("字段", 12.5).ok(), Some(12.5));
    }
}
