//! V40.0 AC-12: 主数据资产目录
//!
//! 提供数据资产目录列表和详情查询，包括各域主数据的记录数、质量评分、字段定义等。
//! 从 master_data_refs.rs 拆分。
//!
//! 表：`erp.erp_master_data_refs`（20261121100000 canonical）、`erp.erp_master_data_quality_reports`
//! （20260923000003 建表，20261007000004 补 `deleted_at`）。两张表都有软删列。
//!
//! 本轮修复（静态巡检 ERP 域 · 主数据资产目录）：
//! 1. 统计口径漏掉软删行：所有查询只写 `status != 'destroyed'`，没有 `deleted_at IS NULL`，
//!    软删的主数据引用仍被算进记录数、活跃数、最近更新时间和来源服务。
//! 2. `get_data_asset_detail` 对任意 domain 都返回 200 + 0 条：聚合查询恒返回一行，
//!    不存在的域也被当成合法资产（记录数 0、质量分 100）。现按「该域是否有未删除行」判 404。
//! 3. 查询失败被吞成正常结果：列表出错返回 200 + 空数组，详情出错返回 404，
//!    把数据库故障伪装成「没有数据 / 不存在」。现统一 500 并留错误日志。
//! 4. 质量评分查询失败默认 100 分：`result.ok().flatten()` 把故障当成满分；
//!    另外该表后来补了 `deleted_at`，软删的历史报告会盖住新报告。现区分「无报告」与「查询失败」，
//!    并按 `deleted_at IS NULL`、`generated_at DESC, id DESC` 取最新一份。
//! 5. `owner_service` 用 `LIMIT 1` 且无排序，同一域有多个来源服务时每次结果可能不同。现补排序。
//! 6. 每个域单独查一次质量报告（N+1）：改一次 `DISTINCT ON (domain)` 批量取回。
//! 7. 行解码用 `unwrap_or_default()` 静默归零，domain 解码失败改为 500。
//! 8. `domain` 查询参数不 trim，`?domain=%20customer` 会静默空结果。
//!
//! 评审复核后补的三项：
//! 9. `status` 列可空（canonical 建表只给了 `DEFAULT 'active'`、没有 NOT NULL），
//!    `status <> 'destroyed'` 会把 `status IS NULL` 的行排出 `total_count` / `active_count` /
//!    `last_updated`，而详情 `total_rows` 又把这些行算进去，同一域会出现「列表 0 条、详情 200」。
//!    统一改用 `status IS DISTINCT FROM 'destroyed'`。
//! 10. 详情查询是整表聚合（无 `GROUP BY`），其 `owner_service` 子查询原本引用外层列
//!    `r1.domain`，PostgreSQL 直接 42803（ungrouped column）——`Gate · runtime SQL contract`
//!    因此硬失败。改为复用绑定参数 `$1`（与外层 `r1.domain = $1` 等价）。
//! 11. 质量分降级：报告表查询失败时不再整表 500，`quality_score` 返回 `null` 并记 error，
//!    目录列表照常 200（质量分是装饰字段，不宜拖挂主数据视图）。

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use utoipa::IntoParams;

use super::ApiState;

#[derive(Debug, Serialize)]
pub struct DataAssetSummary {
    pub domain: String,
    pub domain_name: String,
    pub record_count: u64,
    pub active_count: u64,
    /// 质量分；`null` 表示质量报告表查询失败（降级，不阻断目录展示）。
    /// 有报告取最新一份按错误/警告加权；无报告沿用满分 100 的既有口径。
    pub quality_score: Option<f64>,
    pub last_updated: Option<chrono::DateTime<chrono::Utc>>,
    pub owner_service: String,
    pub fields: Vec<DataAssetField>,
}

#[derive(Debug, Serialize)]
pub struct DataAssetField {
    pub field_name: String,
    pub field_label: String,
    pub data_type: String,
    pub is_required: bool,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct DataAssetQuery {
    pub domain: Option<String>,
}

pub fn domain_display_name(domain: &str) -> String {
    match domain {
        "customer" => "客户主数据".to_string(),
        "product" => "产品主数据".to_string(),
        "material" => "物料主数据".to_string(),
        "supplier" => "供应商主数据".to_string(),
        "employee" => "员工主数据".to_string(),
        "department" => "部门主数据".to_string(),
        "warehouse" => "仓库主数据".to_string(),
        "project" => "项目主数据".to_string(),
        "chart_of_accounts" => "会计科目主数据".to_string(),
        "cost_center" => "成本中心主数据".to_string(),
        other => other.to_string(),
    }
}

/// `?domain=` 空白视同未筛选，避免 `%20customer` 静默查空
fn normalize_domain_filter(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// 质量分：错误按 3 倍、警告按 1 倍加权，满分 100，最低 0
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
fn quality_score_from_counts(total_checked: i64, errors: i64, warnings: i64) -> f64 {
    if total_checked <= 0 {
        return 100.0;
    }
    let weighted_issues = (errors.max(0) * 3 + warnings.max(0)) as f64;
    let max_possible = (total_checked * 3) as f64;
    ((1.0 - weighted_issues / max_possible.max(1.0)) * 100.0).clamp(0.0, 100.0)
}

/// 从批量质量分里取该域的分值。
///
/// - `scores = Some(map)`：有报告用报告分，无报告沿用满分 100 的既有契约；
/// - `scores = None`：报告表查询失败，返回 `null`（装饰字段降级，不拖挂整个目录页）。
fn quality_score_for(scores: Option<&HashMap<String, f64>>, domain: &str) -> Option<f64> {
    scores.map(|scores| scores.get(domain).copied().unwrap_or(100.0))
}

/// 批量取各域最新一份质量报告并算分；`domain = None` 表示全部域
async fn load_quality_scores(
    db: &mut sqlx::PgConnection,
    domain: Option<&str>,
) -> Result<HashMap<String, f64>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        r#"SELECT DISTINCT ON (domain) domain, total_checked, errors, warnings
           FROM erp.erp_master_data_quality_reports
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR domain = $1)
           ORDER BY domain, generated_at DESC, id DESC"#
    ))
    .bind(domain)
    .fetch_all(&mut *db)
    .await?;

    let mut scores = HashMap::with_capacity(rows.len());
    for row in rows {
        let domain: String = row.try_get("domain")?;
        let total_checked: i64 = row.try_get("total_checked")?;
        let errors: i64 = row.try_get("errors")?;
        let warnings: i64 = row.try_get("warnings")?;
        scores.insert(
            domain,
            quality_score_from_counts(total_checked, errors, warnings),
        );
    }
    Ok(scores)
}

pub fn get_domain_fields(domain: &str) -> Vec<DataAssetField> {
    let base_fields = vec![
        DataAssetField {
            field_name: "master_data_id".to_string(),
            field_label: "主数据ID".to_string(),
            data_type: "string".to_string(),
            is_required: true,
            description: Some("全局唯一主数据标识符".to_string()),
        },
        DataAssetField {
            field_name: "code".to_string(),
            field_label: "编码".to_string(),
            data_type: "string".to_string(),
            is_required: true,
            description: Some("业务编码".to_string()),
        },
        DataAssetField {
            field_name: "name".to_string(),
            field_label: "名称".to_string(),
            data_type: "string".to_string(),
            is_required: false,
            description: Some("显示名称".to_string()),
        },
        DataAssetField {
            field_name: "status".to_string(),
            field_label: "状态".to_string(),
            data_type: "string".to_string(),
            is_required: true,
            description: Some("生命周期状态".to_string()),
        },
        DataAssetField {
            field_name: "source_service".to_string(),
            field_label: "来源服务".to_string(),
            data_type: "string".to_string(),
            is_required: true,
            description: Some("数据来源服务".to_string()),
        },
    ];

    let extra_fields = match domain {
        "customer" => vec![
            DataAssetField {
                field_name: "customer_type".to_string(),
                field_label: "客户类型".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: Some("客户分类".to_string()),
            },
            DataAssetField {
                field_name: "contact_person".to_string(),
                field_label: "联系人".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: None,
            },
        ],
        "product" | "material" => vec![
            DataAssetField {
                field_name: "category".to_string(),
                field_label: "分类".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: Some("产品/物料分类".to_string()),
            },
            DataAssetField {
                field_name: "unit".to_string(),
                field_label: "单位".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: Some("计量单位".to_string()),
            },
        ],
        "supplier" => vec![
            DataAssetField {
                field_name: "supplier_type".to_string(),
                field_label: "供应商类型".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: None,
            },
            DataAssetField {
                field_name: "credit_level".to_string(),
                field_label: "信用等级".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: None,
            },
        ],
        "employee" => vec![
            DataAssetField {
                field_name: "department".to_string(),
                field_label: "所属部门".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: None,
            },
            DataAssetField {
                field_name: "position".to_string(),
                field_label: "职位".to_string(),
                data_type: "string".to_string(),
                is_required: false,
                description: None,
            },
        ],
        _ => vec![],
    };

    base_fields.into_iter().chain(extra_fields).collect()
}

/// V40.0 AC-12: 列出数据资产目录
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/governance/assets",
    tag = "Master Data",
    operation_id = "list_data_assets",
    params(DataAssetQuery),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
pub async fn list_data_assets(
    State(_state): State<ApiState>,
    Query(params): Query<DataAssetQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<DataAssetSummary>> {
    let domain_filter = normalize_domain_filter(params.domain.as_deref());

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let db = &mut **txn;

    // 软删行不参与任何统计；owner_service 取最近更新的一条，避免同一域多来源服务时结果漂移
    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        r#"SELECT r1.domain AS domain,
                  COUNT(*) FILTER (WHERE r1.status IS DISTINCT FROM 'destroyed') AS total_count,
                  COUNT(*) FILTER (WHERE r1.status = 'active') AS active_count,
                  MAX(r1.updated_at) FILTER (WHERE r1.status IS DISTINCT FROM 'destroyed') AS last_updated,
                  (SELECT r2.source_service FROM erp.erp_master_data_refs r2
                   WHERE r2.domain = r1.domain
                     AND r2.deleted_at IS NULL
                     AND r2.status IS DISTINCT FROM 'destroyed'
                   ORDER BY r2.updated_at DESC, r2.id
                   LIMIT 1) AS owner_service
           FROM erp.erp_master_data_refs r1
           WHERE r1.deleted_at IS NULL
             AND ($1::text IS NULL OR r1.domain = $1)
           GROUP BY r1.domain
           ORDER BY r1.domain"#
    ))
    .bind(domain_filter.as_deref())
    .fetch_all(&mut *db)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("[erp-mdm] 查询数据资产目录失败: {}", e);
            return ApiResponse::server_error("查询数据资产目录失败");
        }
    };

    let scores = match load_quality_scores(&mut *db, domain_filter.as_deref()).await {
        Ok(scores) => Some(scores),
        Err(e) => {
            tracing::error!("[erp-mdm] 查询主数据质量报告失败，质量分降级为 null: {}", e);
            None
        }
    };

    let mut assets = Vec::with_capacity(rows.len());
    for row in rows {
        let domain: String = match row.try_get("domain") {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("[erp-mdm] 解码主数据域失败: {}", e);
                return ApiResponse::server_error("数据资产目录解码失败");
            }
        };
        let total_count: i64 = row.try_get("total_count").unwrap_or(0);
        let active_count: i64 = row.try_get("active_count").unwrap_or(0);
        let last_updated: Option<chrono::DateTime<chrono::Utc>> =
            row.try_get("last_updated").ok().flatten();
        let owner_service: Option<String> = row.try_get("owner_service").ok().flatten();

        assets.push(DataAssetSummary {
            domain_name: domain_display_name(&domain),
            quality_score: quality_score_for(scores.as_ref(), &domain),
            record_count: total_count as u64,
            active_count: active_count as u64,
            last_updated,
            owner_service: owner_service.unwrap_or_else(|| "erp".to_string()),
            fields: get_domain_fields(&domain),
            domain,
        });
    }

    ApiResponse::success(assets, "数据资产目录列表")
}

/// V40.0 AC-12: 获取数据资产详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/governance/assets/{domain}",
    tag = "Master Data",
    operation_id = "get_data_asset_detail",
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "该主数据域不存在"),
        (status = 500, description = "服务内部错误")
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
pub async fn get_data_asset_detail(
    State(_state): State<ApiState>,
    Path(domain): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DataAssetSummary> {
    let domain = domain.trim().to_string();
    if domain.is_empty() {
        return ApiResponse::bad_request("主数据域名不能为空");
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let db = &mut **txn;

    // total_rows 用来区分「域不存在」和「域内记录全部处于 destroyed」
    let row = sqlx::query(only_own_schema_query!(
        "erp",
        // 注意：本查询是整表聚合（无 GROUP BY），子查询不能引用外层列 r1.domain，
        // 否则 PostgreSQL 报 42803（ungrouped column）。这里复用绑定参数 $1，
        // 与外层 `r1.domain = $1` 等价。
        r#"SELECT COUNT(*) AS total_rows,
                  COUNT(*) FILTER (WHERE r1.status IS DISTINCT FROM 'destroyed') AS total_count,
                  COUNT(*) FILTER (WHERE r1.status = 'active') AS active_count,
                  MAX(r1.updated_at) FILTER (WHERE r1.status IS DISTINCT FROM 'destroyed') AS last_updated,
                  (SELECT r2.source_service FROM erp.erp_master_data_refs r2
                   WHERE r2.domain = $1
                     AND r2.deleted_at IS NULL
                     AND r2.status IS DISTINCT FROM 'destroyed'
                   ORDER BY r2.updated_at DESC, r2.id
                   LIMIT 1) AS owner_service
           FROM erp.erp_master_data_refs r1
           WHERE r1.domain = $1
             AND r1.deleted_at IS NULL"#
    ))
    .bind(&domain)
    .fetch_one(&mut *db)
    .await;

    let row = match row {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("[erp-mdm] 查询数据资产详情失败: {}", e);
            return ApiResponse::server_error("查询数据资产详情失败");
        }
    };

    let total_rows: i64 = row.try_get("total_rows").unwrap_or(0);
    if total_rows == 0 {
        return ApiResponse::not_found("未找到数据资产");
    }

    let total_count: i64 = row.try_get("total_count").unwrap_or(0);
    let active_count: i64 = row.try_get("active_count").unwrap_or(0);
    let last_updated: Option<chrono::DateTime<chrono::Utc>> =
        row.try_get("last_updated").ok().flatten();
    let owner_service: Option<String> = row.try_get("owner_service").ok().flatten();

    let scores = match load_quality_scores(&mut *db, Some(domain.as_str())).await {
        Ok(scores) => Some(scores),
        Err(e) => {
            tracing::error!("[erp-mdm] 查询主数据质量报告失败，质量分降级为 null: {}", e);
            None
        }
    };

    ApiResponse::success(
        DataAssetSummary {
            domain_name: domain_display_name(&domain),
            quality_score: quality_score_for(scores.as_ref(), &domain),
            record_count: total_count as u64,
            active_count: active_count as u64,
            last_updated,
            owner_service: owner_service.unwrap_or_else(|| "erp".to_string()),
            fields: get_domain_fields(&domain),
            domain,
        },
        "数据资产详情",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_data_asset_summary_serialization() {
        let summary = DataAssetSummary {
            domain: "customer".to_string(),
            domain_name: "客户主数据".to_string(),
            record_count: 1000,
            active_count: 950,
            quality_score: Some(95.5),
            last_updated: None,
            owner_service: "crm".to_string(),
            fields: vec![],
        };
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["domain"], "customer");
        assert_eq!(json["domain_name"], "客户主数据");
        assert_eq!(json["record_count"], 1000);
        assert_eq!(json["active_count"], 950);
        assert_eq!(json["quality_score"], 95.5);
        assert_eq!(json["owner_service"], "crm");
    }

    #[test]
    fn test_data_asset_field_serialization() {
        let field = DataAssetField {
            field_name: "name".to_string(),
            field_label: "名称".to_string(),
            data_type: "string".to_string(),
            is_required: true,
            description: Some("客户名称".to_string()),
        };
        let json = serde_json::to_value(&field).unwrap();
        assert_eq!(json["field_name"], "name");
        assert_eq!(json["field_label"], "名称");
        assert_eq!(json["data_type"], "string");
        assert_eq!(json["is_required"], true);
        assert_eq!(json["description"], "客户名称");
    }

    #[test]
    fn test_data_asset_field_optional() {
        let field = DataAssetField {
            field_name: "email".to_string(),
            field_label: "邮箱".to_string(),
            data_type: "string".to_string(),
            is_required: false,
            description: None,
        };
        let json = serde_json::to_value(&field).unwrap();
        assert_eq!(json["field_name"], "email");
        assert_eq!(json["is_required"], false);
        assert!(json["description"].is_null());
    }

    #[test]
    fn test_data_asset_query_deserialize() {
        let query = "domain=customer";
        let params: DataAssetQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
    }

    #[test]
    fn test_data_asset_query_default() {
        let query = "";
        let params: DataAssetQuery = serde_urlencoded::from_str(query).unwrap();
        assert!(params.domain.is_none());
    }

    #[test]
    fn test_domain_display_name_customer() {
        assert_eq!(domain_display_name("customer"), "客户主数据");
    }

    #[test]
    fn test_domain_display_name_product() {
        assert_eq!(domain_display_name("product"), "产品主数据");
    }

    #[test]
    fn test_domain_display_name_material() {
        assert_eq!(domain_display_name("material"), "物料主数据");
    }

    #[test]
    fn test_domain_display_name_unknown() {
        assert_eq!(domain_display_name("unknown"), "unknown");
    }

    #[test]
    fn test_normalize_domain_filter() {
        assert_eq!(normalize_domain_filter(None), None);
        assert_eq!(normalize_domain_filter(Some("")), None);
        assert_eq!(normalize_domain_filter(Some("   ")), None);
        assert_eq!(
            normalize_domain_filter(Some(" customer ")),
            Some("customer".to_string())
        );
    }

    #[test]
    fn test_quality_score_no_report_is_full_mark() {
        // 没有检查记录（total_checked = 0）沿用满分口径
        assert_eq!(quality_score_from_counts(0, 0, 0), 100.0);
        assert_eq!(quality_score_from_counts(-5, 1, 1), 100.0);
    }

    #[test]
    fn test_quality_score_perfect() {
        assert_eq!(quality_score_from_counts(100, 0, 0), 100.0);
    }

    #[test]
    fn test_quality_score_weighted_errors() {
        // 10 条检查、1 个错误：3 / 30 = 10% 扣分
        assert!((quality_score_from_counts(10, 1, 0) - 90.0).abs() < 1e-9);
        // 10 条检查、5 个警告：5 / 30 ≈ 16.67% 扣分
        let score = quality_score_from_counts(10, 0, 5);
        assert!((score - (100.0 - 500.0 / 30.0)).abs() < 1e-9);
    }

    #[test]
    fn test_quality_score_clamps_to_zero() {
        // 问题数远超检查条数时不出现负数分值
        assert_eq!(quality_score_from_counts(1, 100, 100), 0.0);
    }

    #[test]
    fn test_quality_score_for_three_states() {
        // 有报告：用报告分
        let mut map = HashMap::new();
        map.insert("customer".to_string(), 87.5_f64);
        assert_eq!(quality_score_for(Some(&map), "customer"), Some(87.5));
        // 查询成功但该域没有报告：沿用满分口径
        assert_eq!(quality_score_for(Some(&map), "supplier"), Some(100.0));
        // 报告表查询失败：降级为 null，不冒充满分
        assert_eq!(quality_score_for(None, "customer"), None);
    }

    #[test]
    fn test_data_asset_summary_null_quality_score_serializes_as_null() {
        let summary = DataAssetSummary {
            domain: "customer".to_string(),
            domain_name: "客户主数据".to_string(),
            record_count: 0,
            active_count: 0,
            quality_score: None,
            last_updated: None,
            owner_service: "erp".to_string(),
            fields: vec![],
        };
        let json = serde_json::to_value(&summary).unwrap();
        assert!(json["quality_score"].is_null());
    }
}
