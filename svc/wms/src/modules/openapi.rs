// WMS 服务 OpenAPI 文档
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Warehouse {
    pub id: Uuid,
    pub name: String,
    pub code: String,
    pub address: Option<String>,
    pub area: Option<f64>,
    pub manager: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Inventory {
    pub id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub product_code: Option<String>,
    pub quantity: f64,
    pub unit: Option<String>,
    pub location: Option<String>,
    pub batch_no: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InboundOrder {
    pub id: Uuid,
    pub order_no: String,
    pub warehouse_id: Uuid,
    pub supplier_id: Option<Uuid>,
    pub order_type: String,
    pub status: String,
    pub total_quantity: Option<f64>,
    pub total_amount: Option<f64>,
    pub expected_date: Option<DateTime<Utc>>,
    pub actual_date: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OutboundOrder {
    pub id: Uuid,
    pub order_no: String,
    pub warehouse_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub order_type: String,
    pub status: String,
    pub total_quantity: Option<f64>,
    pub total_amount: Option<f64>,
    pub expected_date: Option<DateTime<Utc>>,
    pub actual_date: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::warehouse::list_warehouses,
        crate::modules::warehouse::create_warehouse,
        crate::modules::warehouse::get_warehouse,
        crate::modules::warehouse::update_warehouse,
        crate::modules::warehouse::delete_warehouse,
        crate::modules::inventory::list_inventory,
        crate::modules::inventory::create_inventory,
        crate::modules::inventory::get_inventory,
        crate::modules::inventory::update_inventory,
        crate::modules::inventory::delete_inventory,
        crate::modules::inventory::list_low_stock_inventory,
        crate::modules::inventory::list_inventory_by_warehouse,
        crate::modules::inventory::get_inventory_statistics,
        crate::modules::inventory::get_abc_analysis,
        crate::modules::inventory::get_turnover,
        crate::modules::inventory::get_value_by_warehouse,
        crate::modules::inventory_alert::list_alerts,
        crate::modules::inventory_alert::list_alerts_short_alias,
        crate::modules::inventory_alert::alert_statistics_short_alias,
        crate::modules::inventory_alert::get_alert_short_alias,
        crate::modules::inventory_alert::acknowledge_alert_short_alias,
        crate::modules::inventory_alert::get_alert,
        crate::modules::inventory_alert::acknowledge_alert,
        crate::modules::inventory_alert::get_alert_statistics,
        crate::modules::inventory_alert::list_alert_rules,
        crate::modules::inventory_alert::create_alert_rule,
        crate::modules::inventory_alert::get_alert_rule,
        crate::modules::inventory_alert::update_alert_rule,
        crate::modules::inventory_alert::delete_alert_rule,
        crate::modules::inventory_alert::list_alert_records,
        crate::modules::inventory_alert::get_alert_record,
        crate::modules::inventory_alert::confirm_alert_record,
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::batch::list_batches,
        crate::modules::batch::create_batch,
        crate::modules::batch::get_batch,
        crate::modules::batch::update_batch,
        crate::modules::batch::delete_batch,
        crate::modules::batch::get_batch_statistics,
        crate::modules::inbound_order::list_inbound_orders,
        crate::modules::inbound_order::create_inbound_order,
        crate::modules::inbound_order::get_inbound_order,
        crate::modules::inbound_order::update_inbound_order,
        crate::modules::inbound_order::delete_inbound_order,
        crate::modules::inbound_order::list_inbound_order_items,
        crate::modules::inbound_order::create_inbound_order_item,
        crate::modules::inbound_order::update_inbound_order_item,
        crate::modules::inbound_order::delete_inbound_order_item,
        crate::modules::inbound_order::confirm_inbound_order,
        crate::modules::inbound_order::receive_inbound_order,
        crate::modules::inbound_order::complete_inbound_order,
        crate::modules::location::list_locations,
        crate::modules::location::create_location,
        crate::modules::location::get_location,
        crate::modules::location::update_location,
        crate::modules::location::delete_location,
        crate::modules::location::get_location_status,
        crate::modules::location::batch_create_locations,
        crate::modules::location::batch_update_locations,
        crate::modules::location::batch_delete_locations,
        crate::modules::outbound_order::list_outbound_orders,
        crate::modules::outbound_order::create_outbound_order,
        crate::modules::outbound_order::get_outbound_order,
        crate::modules::outbound_order::update_outbound_order,
        crate::modules::outbound_order::delete_outbound_order,
        crate::modules::outbound_order::list_outbound_order_items,
        crate::modules::outbound_order::create_outbound_order_item,
        crate::modules::outbound_order::update_outbound_order_item,
        crate::modules::outbound_order::delete_outbound_order_item,
        crate::modules::outbound_order::confirm_outbound_order,
        crate::modules::outbound_order::pick_outbound_order,
        crate::modules::outbound_order::pack_outbound_order,
        crate::modules::outbound_order::ship_outbound_order,
        crate::modules::outbound_order::complete_outbound_order,
        crate::modules::outbound_order::cancel_outbound_order,
        crate::modules::outbound_order::get_outbound_approval,
        crate::modules::serial_number::list_serial_numbers,
        crate::modules::serial_number::create_serial_number,
        crate::modules::serial_number::bulk_create_serial_numbers,
        crate::modules::serial_number::get_serial_number,
        crate::modules::serial_number::update_serial_number,
        crate::modules::serial_number::delete_serial_number,
        crate::modules::serial_number::get_serial_number_statistics,
        crate::modules::stock_take::list_stock_takes,
        crate::modules::stock_take::create_stock_take,
        crate::modules::stock_take::get_stock_take,
        crate::modules::stock_take::update_stock_take,
        crate::modules::stock_take::delete_stock_take,
        crate::modules::stock_take::list_stock_take_items,
        crate::modules::stock_take::create_stock_take_item,
        crate::modules::stock_take::get_stock_take_item,
        crate::modules::stock_take::update_stock_take_item,
        crate::modules::stock_take::delete_stock_take_item,
        crate::modules::stock_take::start_stock_take,
        crate::modules::stock_take::cancel_stock_take,
        crate::modules::stock_take::count_stock_take,
        crate::modules::stock_take::complete_stock_take,
        crate::modules::stock_take::adjust_stock_take,
        crate::modules::transfer_order::list_transfers,
        crate::modules::transfer_order::create_transfer,
        crate::modules::transfer_order::get_transfer,
        crate::modules::transfer_order::update_transfer,
        crate::modules::transfer_order::delete_transfer,
        crate::modules::transfer_order::list_transfer_items,
        crate::modules::transfer_order::confirm_transfer,
        crate::modules::transfer_order::ship_transfer,
        crate::modules::transfer_order::receive_transfer,
        crate::modules::transfer_order::complete_transfer,
        crate::modules::wave_pick::list_wave_picks,
        crate::modules::wave_pick::create_wave_pick,
        crate::modules::wave_pick::get_wave_pick,
        crate::modules::wave_pick::update_wave_pick,
        crate::modules::wave_pick::delete_wave_pick,
        crate::modules::wave_pick::list_wave_pick_items,
        crate::modules::wave_pick::assign_wave_pick,
        crate::modules::wave_pick::start_wave_pick,
        crate::modules::wave_pick::complete_wave_pick,
        crate::modules::wave_pick::cancel_wave_pick,

        crate::modules::labor::list_labor_efficiency,
        crate::modules::labor::labor_productivity,
        crate::modules::discrepancy::get_discrepancy,
        crate::modules::picking::list_picking_lists,
        crate::modules::policy_settings::get_inventory_threshold,
        crate::modules::policy_settings::put_inventory_threshold,
        crate::modules::policy_settings::get_cycle_count_policy,
        crate::modules::policy_settings::put_cycle_count_policy,
        crate::modules::policy_settings::get_slotting_policy,
        crate::modules::policy_settings::put_slotting_policy,
        crate::modules::policy_settings::get_picking_sequence,
        crate::modules::policy_settings::put_picking_sequence,
        crate::modules::cycle_count::list_cycle_count_configs,
        crate::modules::cycle_count::create_cycle_count_config,
        crate::modules::cycle_count::update_cycle_count_config,
        crate::modules::cycle_count::delete_cycle_count_config,
        crate::modules::analytics::get_inventory_turnover,
        crate::modules::analytics::get_order_fulfillment,
        crate::modules::analytics::get_abc_analysis,
        crate::modules::analytics::get_age_pareto,
        crate::modules::analytics::get_location_utilization,
        crate::modules::cycle_count::get_cycle_count_config,
        crate::modules::cycle_count::generate_cycle_count,
        crate::modules::cycle_count::generate_all_cycle_counts,
        crate::modules::discrepancy::list_discrepancies,
        crate::modules::discrepancy::create_discrepancy,
        crate::modules::discrepancy::approve_discrepancy,
        crate::modules::discrepancy::adjust_inventory,
        crate::modules::discrepancy::process_stock_take_discrepancies,
        crate::modules::labor::labor_workload,
        crate::modules::labor::labor_performance_dashboard,
        crate::modules::labor::list_labor_shifts,
        crate::modules::labor::create_labor_shift,
        crate::modules::picking::get_picking_list,
        crate::modules::picking::picking_statistics,
        crate::modules::picking::picking_strategies,
        crate::modules::wms_plugin::get_plugin_info,
        crate::modules::wms_plugin::plugin_health_check,
        crate::modules::analytics::get_flow_trend,
        crate::modules::analytics::get_dashboard_summary,
        crate::modules::analytics::get_inventory_distribution,
        crate::modules::analytics::get_inventory_types,
        crate::modules::analytics::get_daily_trend,
        crate::modules::audit::list_audit_modules,
        crate::modules::batch::get_expiring_soon,
        crate::modules::batch::get_expired,
        crate::modules::batch::adjust_quantity,
        crate::modules::batch::transfer_location,
        crate::modules::data_sync::outbound_to_shipping,
        crate::modules::data_sync::create_shipping_from_outbound,
        crate::modules::data_sync::create_inbound_from_scm,
        crate::modules::data_sync::get_sync_logs,
        crate::modules::inbound_order::start_inbound_approval,
        crate::modules::inbound_order::approve_inbound,
        crate::modules::inbound_order::reject_inbound,
        crate::modules::inventory::get_wms_dashboard,
        crate::modules::inventory_alert::get_alert_summary,
        crate::modules::inventory_alert::get_alerts_by_warehouse,
        crate::modules::inventory_movement::list_inventory_movements,
        crate::modules::inventory_movement::create_inventory_movement,
        crate::modules::inventory_movement::get_inventory_movement,
        crate::modules::labor::user_labor_efficiency,
        crate::modules::outbound_order::start_outbound_approval,
        crate::modules::outbound_order::approve_outbound,
        crate::modules::outbound_order::reject_outbound,
        crate::modules::serial_number::get_by_serial_no,
        crate::modules::serial_number::get_by_batch,
        crate::modules::serial_number::transfer_location,
        crate::modules::serial_number::get_trace,
        crate::modules::slotting::run_optimization,
        crate::modules::slotting::list_suggestions,
        crate::modules::slotting::get_suggestion,
        crate::modules::slotting::apply_suggestion,
        crate::modules::slotting::reject_suggestion,
        crate::modules::slotting::list_zones,
        crate::modules::slotting::create_zone,
        crate::modules::slotting::list_rules,
        crate::modules::slotting::create_rule,
        crate::modules::slotting::get_impact_analysis,
        crate::modules::stock_take::start_stock_take_approval,
        crate::modules::stock_take::approve_stock_take,
        crate::modules::stock_take::reject_stock_take,
        crate::modules::sync_records::list_sync_records,
        crate::modules::sync_records::create_sync_record,
        crate::modules::sync_records::get_sync_record,
        crate::modules::sync_records::list_sync_items,
        crate::modules::sync_records::retry_sync_record,
        crate::modules::sync_records::retry_failed_items,
        crate::modules::sync_records::get_sync_statistics,
        crate::modules::sync_records::trigger_scm_sync,
        crate::modules::sync_records::trigger_scm_inventory,
        crate::modules::sync_records::trigger_scm_orders,
        crate::modules::transfer_order::start_transfer_approval,
        crate::modules::transfer_order::approve_transfer,
        crate::modules::transfer_order::reject_transfer,
        crate::modules::wave_pick::pick_line,
        crate::modules::wave_pick::short_pick_line,
        crate::modules::smart_replenishment::orders::list_orders,
        crate::modules::smart_replenishment::orders::create_order,
        crate::modules::smart_replenishment::orders::get_order,
        crate::modules::smart_replenishment::orders::update_order,
        crate::modules::smart_replenishment::orders::delete_order,
        crate::modules::smart_replenishment::orders::list_order_items,
        crate::modules::smart_replenishment::orders::confirm_order,
        crate::modules::smart_replenishment::orders::complete_order,
        crate::modules::smart_replenishment::rules::list_rules,
        crate::modules::smart_replenishment::rules::create_rule,
        crate::modules::smart_replenishment::rules::get_rule,
        crate::modules::smart_replenishment::rules::update_rule,
        crate::modules::smart_replenishment::rules::delete_rule,
        crate::modules::smart_replenishment::safety_stock::list_safety_stock,
        crate::modules::smart_replenishment::safety_stock::get_safety_stock,
        crate::modules::smart_replenishment::safety_stock::update_safety_stock,
        crate::modules::smart_replenishment::safety_stock::batch_update_safety_stock,
        crate::modules::smart_replenishment::safety_stock::calculate_safety_stock,
        crate::modules::smart_replenishment::suggestions::list_suggestions,
        crate::modules::smart_replenishment::suggestions::get_suggestion,
        crate::modules::smart_replenishment::suggestions::compute_replenishment,
        crate::modules::smart_replenishment::suggestions::confirm_suggestion,
        crate::modules::smart_replenishment::suggestions::get_statistics,
),
    components(
        schemas(
            Warehouse,
            Inventory,
            InboundOrder,
            OutboundOrder,
            crate::models::TransferLocationRequest,
            crate::modules::sync_records::CreateSyncRequest,
        ),
    ),
    tags(
        (name = "wms", description = "WMS 通用接口（历史标注，覆盖仓库/库存/入库/出库等多个子域）"),
        (name = "WMS/warehouse", description = "仓库 API"),
        (name = "WMS/inventory", description = "库存 API"),
        (name = "WMS/inventory-alerts", description = "库存预警 API"),
        (name = "WMS/slotting", description = "货位优化 API"),
        (name = "WMS/analytics", description = "分析 API"),
        (name = "WMS - Inbound", description = "入库单 API"),
        (name = "WMS - Outbound", description = "出库单 API"),
        (name = "WMS - StockTake", description = "盘点 API"),
        (name = "WMS - Transfer", description = "调拨 API"),
        (name = "WMS Analytics", description = "分析看板 API"),
        (name = "analytics", description = "分析 API（简版路由）"),
        (name = "inventory_alert", description = "库存预警规则 API"),
        (name = "inventory_movement", description = "库存流水 API"),
        (name = "batch", description = "批次 API"),
        (name = "serial_number", description = "序列号 API"),
        (name = "discrepancy", description = "差异处理 API"),
        (name = "labor", description = "人力效率 API"),
        (name = "picking", description = "拣货 API"),
        (name = "data_sync", description = "数据同步 API"),
        (name = "smart_replenishment", description = "智能补货 API"),
        (name = "wms_plugin", description = "插件信息与健康检查 API"),
    ),
    info(
        title = "TOPEMS WMS API",
        version = "1.0.0",
        description = "仓库管理系统 API - 包含仓库管理、库存管理、入库出库等功能"
    )
)]
pub struct WmsApiDoc;

/// 补上 `security(("BearerAuth" = [...]))` 引用的安全方案。
///
/// WMS 的 232 条 operation 全部声明了 `BearerAuth`，但 `components(schemas(...))`
/// 里从来没有定义过这个方案 —— 生成的 spec 里 232 处 security 引用全部悬空，
/// Swagger UI / Redoc / Stoplight 打开即报 `security scheme 'BearerAuth' not found`，
/// 按 spec 生成的前端客户端也拿不到鉴权配置。参照 `svc/gis` 的 `impl utoipa::Modify` 写法补。
impl utoipa::Modify for WmsApiDoc {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};

        let components = openapi.components.get_or_insert_with(Default::default);
        components.security_schemes.insert(
            "BearerAuth".to_string(),
            SecurityScheme::Http(
                Http::builder()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .description(Some(
                        "统一入口签发的 Bearer JWT；WMS 侧由 require_module_access(\"wms\") \
                         + require_scope_write 校验 wms:<资源>:<动作> 权限",
                    ))
                    .build(),
            )
            .into(),
        );
    }
}

/// 生成实际对外发布的 spec。
///
/// `WmsApiDoc::openapi()` 只展开 `#[derive(OpenApi)]` 里的声明，**不会**自动调用
/// `impl utoipa::Modify`（`svc/gis` 的同名写法也因此在线上从未生效）。
/// 服务端与测试都必须走这个入口，否则 BearerAuth 又会退回「声明了但没定义」。
pub fn wms_openapi() -> utoipa::openapi::OpenApi {
    use utoipa::{Modify, OpenApi};

    let mut doc = WmsApiDoc::openapi();
    WmsApiDoc.modify(&mut doc);
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn spec_json() -> serde_json::Value {
        serde_json::to_value(wms_openapi()).expect("OpenAPI spec 序列化失败")
    }

    /// 递归收集 `src/modules/**` 下所有带 `#[utoipa::path]` 的 handler 名。
    ///
    /// 先剥掉整行注释：`replenishment_logic.rs` 的模块文档里明写「不要给它挂
    /// `#[utoipa::path]`」，不剥会把那句注释当成真实注解。
    fn collect_annotated_handlers(dir: &Path, out: &mut Vec<String>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => panic!("读取目录失败 {}: {e}", dir.display()),
        };
        for entry in entries {
            let path = entry.expect("目录项读取失败").path();
            if path.is_dir() {
                collect_annotated_handlers(&path, out);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("openapi.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", path.display()));
            let stripped: String = src
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            let mut rest = stripped.as_str();
            while let Some(idx) = rest.find("#[utoipa::path") {
                rest = &rest[idx + "#[utoipa::path".len()..];
                let Some(fpos) = rest.find("fn ") else { break };
                let after = &rest[fpos + 3..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    out.push(name);
                }
                rest = after;
            }
        }
    }

    fn operations(json: &serde_json::Value) -> Vec<(&str, &serde_json::Value)> {
        const METHODS: &[&str] = &["get", "post", "put", "patch", "delete"];
        let mut out = Vec::new();
        let paths = json["paths"].as_object().expect("spec 缺少 paths");
        for (path, item) in paths {
            for m in METHODS {
                if let Some(op) = item.get(*m) {
                    out.push((path.as_str(), op));
                }
            }
        }
        out
    }

    /// 安全性：`security(("BearerAuth" = [...]))` 引用的方案必须真实存在于
    /// `components.securitySchemes`，否则 232 条 operation 的 security 全是悬空引用。
    #[test]
    fn bearer_auth_scheme_is_defined_and_referenced_consistently() {
        let json = spec_json();
        let schemes = json["components"]["securitySchemes"]
            .as_object()
            .expect("components.securitySchemes 缺失：BearerAuth 未定义");
        assert!(
            schemes.contains_key("BearerAuth"),
            "components.securitySchemes 里没有 BearerAuth，实际有：{:?}",
            schemes.keys().collect::<Vec<_>>()
        );

        let ops = operations(&json);
        assert!(!ops.is_empty(), "spec 里没有任何 operation");
        let mut dangling = Vec::new();
        for (path, op) in &ops {
            let Some(sec) = op.get("security").and_then(|s| s.as_array()) else {
                continue;
            };
            for req in sec {
                for name in req.as_object().expect("security 项不是对象").keys() {
                    if !schemes.contains_key(name) {
                        dangling.push(format!("{path} 引用了未定义方案 {name}"));
                    }
                }
            }
        }
        assert!(dangling.is_empty(), "security 悬空引用：{dangling:?}");
    }

    /// 覆盖：每个带 `#[utoipa::path]` 的 handler 都必须出现在 spec 里。
    ///
    /// 原来 `cycle_count::{create,update,delete}_cycle_count_config` 与
    /// `discrepancy::create_discrepancy` 四个真实 handler 挂在路由上却没列进
    /// `paths(...)`，前端按 spec 生成客户端时这四条接口直接缺失。
    #[test]
    fn every_annotated_handler_is_published() {
        let mut handlers = Vec::new();
        collect_annotated_handlers(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/modules"),
            &mut handlers,
        );
        assert!(
            handlers.len() > 150,
            "只扫到 {} 个 handler，扫描逻辑可能退化",
            handlers.len()
        );

        let json = spec_json();
        let mut published = BTreeSet::new();
        for (_, op) in operations(&json) {
            if let Some(id) = op.get("operationId").and_then(|v| v.as_str()) {
                published.insert(id.to_string());
            }
        }
        assert!(
            published.len() > 150,
            "spec 只有 {} 条 operation，可能漏列 paths",
            published.len()
        );

        // handler 名与 operationId 的对应：显式写了 `operation_id` 的就是 handler 名本身，
        // 未显式声明的由 utoipa 自动生成 `{fn}__{路径}` 形态（路径里的 `/` 换成 `_`）。
        // 两种都算「已发布」，故按「精确相等 + `{h}__` 前缀」判定。
        let is_published = |h: &str| {
            published.contains(h) || published.iter().any(|id| id.starts_with(&format!("{h}__")))
        };

        // 反证：本项补齐的四条必须在
        for must in [
            "create_cycle_count_config",
            "update_cycle_count_config",
            "delete_cycle_count_config",
            "create_discrepancy",
        ] {
            assert!(is_published(must), "{must} 仍未列入 openapi paths");
        }

        let missing: Vec<&str> = handlers
            .iter()
            .map(String::as_str)
            .filter(|h| !is_published(h))
            .collect();
        assert!(
            missing.is_empty(),
            "以下 handler 有 utoipa::path 注解但未列入 spec：{missing:?}"
        );
    }

    /// 路径口径：对外路径是「网关前缀 `/api/wms` + 服务内裸路由」，
    /// spec 里的 path 必须与真实可调用 URL 一致。
    #[test]
    fn every_operation_path_is_reachable() {
        let json = spec_json();
        let mut bad = Vec::new();
        for (path, _) in operations(&json) {
            if !(path.starts_with("/api/wms/") || path.starts_with("/api/plugins/")) {
                bad.push(path);
            }
        }
        assert!(
            bad.is_empty(),
            "spec 里存在缺 /api/wms 前缀的路径（按此生成客户端会 404）：{bad:?}"
        );
    }

    /// tag 口径：operation 用到的 tag 必须在 `tags(...)` 里声明，
    /// 否则 Swagger UI 会把这些接口归到未分组，前端按 tag 分组也会丢。
    #[test]
    fn every_operation_tag_is_declared() {
        let json = spec_json();
        let declared: BTreeSet<String> = json["tags"]
            .as_array()
            .expect("spec 缺少 tags")
            .iter()
            .filter_map(|t| t["name"].as_str().map(str::to_string))
            .collect();
        assert!(!declared.is_empty(), "tags 声明为空");

        let mut undeclared = BTreeSet::new();
        for (_, op) in operations(&json) {
            if let Some(tags) = op.get("tags").and_then(|t| t.as_array()) {
                for t in tags {
                    let name = t.as_str().unwrap_or_default();
                    if !declared.contains(name) {
                        undeclared.insert(name.to_string());
                    }
                }
            }
        }
        assert!(undeclared.is_empty(), "存在未声明 tag：{undeclared:?}");
    }

    #[test]
    fn test_warehouse_serialization() {
        let warehouse = Warehouse {
            id: Uuid::nil(),
            name: "主仓库".to_string(),
            code: "WH001".to_string(),
            address: Some("北京市朝阳区".to_string()),
            area: Some(1000.5),
            manager: Some("张三".to_string()),
            status: "active".to_string(),
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&warehouse).unwrap();
        assert_eq!(json["name"], "主仓库");
        assert_eq!(json["code"], "WH001");
        assert_eq!(json["address"], "北京市朝阳区");
        assert_eq!(json["area"], 1000.5);
        assert_eq!(json["manager"], "张三");
        assert_eq!(json["status"], "active");
    }

    #[test]
    fn test_warehouse_minimal() {
        let warehouse = Warehouse {
            id: Uuid::nil(),
            name: "简单仓库".to_string(),
            code: "WH002".to_string(),
            address: None,
            area: None,
            manager: None,
            status: "inactive".to_string(),
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&warehouse).unwrap();
        assert_eq!(json["name"], "简单仓库");
        assert_eq!(json["code"], "WH002");
        assert!(json["address"].is_null());
        assert!(json["area"].is_null());
        assert!(json["manager"].is_null());
        assert_eq!(json["status"], "inactive");
    }

    #[test]
    fn test_warehouse_clone() {
        let warehouse = Warehouse {
            id: Uuid::nil(),
            name: "克隆仓库".to_string(),
            code: "WH003".to_string(),
            address: None,
            area: None,
            manager: None,
            status: "active".to_string(),
            created_at: Utc::now(),
        };
        let cloned = warehouse.clone();
        assert_eq!(warehouse.name, cloned.name);
        assert_eq!(warehouse.code, cloned.code);
        assert_eq!(warehouse.status, cloned.status);
    }

    #[test]
    fn test_inventory_serialization() {
        let inventory = Inventory {
            id: Uuid::nil(),
            warehouse_id: Uuid::nil(),
            product_id: Uuid::nil(),
            product_name: "测试产品".to_string(),
            product_code: Some("P001".to_string()),
            quantity: 100.0,
            unit: Some("PCS".to_string()),
            location: Some("A-01-01".to_string()),
            batch_no: Some("BATCH001".to_string()),
            updated_at: Utc::now(),
        };
        let json = serde_json::to_value(&inventory).unwrap();
        assert_eq!(json["product_name"], "测试产品");
        assert_eq!(json["product_code"], "P001");
        assert_eq!(json["quantity"], 100.0);
        assert_eq!(json["unit"], "PCS");
        assert_eq!(json["location"], "A-01-01");
        assert_eq!(json["batch_no"], "BATCH001");
    }

    #[test]
    fn test_inventory_minimal() {
        let inventory = Inventory {
            id: Uuid::nil(),
            warehouse_id: Uuid::nil(),
            product_id: Uuid::nil(),
            product_name: "简单产品".to_string(),
            product_code: None,
            quantity: 50.0,
            unit: None,
            location: None,
            batch_no: None,
            updated_at: Utc::now(),
        };
        let json = serde_json::to_value(&inventory).unwrap();
        assert_eq!(json["product_name"], "简单产品");
        assert_eq!(json["quantity"], 50.0);
        assert!(json["product_code"].is_null());
        assert!(json["unit"].is_null());
    }

    #[test]
    fn test_inbound_order_serialization() {
        let order = InboundOrder {
            id: Uuid::nil(),
            order_no: "IN001".to_string(),
            warehouse_id: Uuid::nil(),
            supplier_id: Some(Uuid::nil()),
            order_type: "purchase".to_string(),
            status: "pending".to_string(),
            total_quantity: Some(100.0),
            total_amount: Some(5000.0),
            expected_date: None,
            actual_date: None,
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&order).unwrap();
        assert_eq!(json["order_no"], "IN001");
        assert_eq!(json["order_type"], "purchase");
        assert_eq!(json["status"], "pending");
        assert_eq!(json["total_quantity"], 100.0);
        assert_eq!(json["total_amount"], 5000.0);
    }

    #[test]
    fn test_inbound_order_minimal() {
        let order = InboundOrder {
            id: Uuid::nil(),
            order_no: "IN002".to_string(),
            warehouse_id: Uuid::nil(),
            supplier_id: None,
            order_type: "return".to_string(),
            status: "completed".to_string(),
            total_quantity: None,
            total_amount: None,
            expected_date: None,
            actual_date: None,
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&order).unwrap();
        assert_eq!(json["order_no"], "IN002");
        assert_eq!(json["order_type"], "return");
        assert_eq!(json["status"], "completed");
        assert!(json["supplier_id"].is_null());
        assert!(json["total_quantity"].is_null());
    }

    #[test]
    fn test_outbound_order_serialization() {
        let order = OutboundOrder {
            id: Uuid::nil(),
            order_no: "OUT001".to_string(),
            warehouse_id: Uuid::nil(),
            customer_id: Some(Uuid::nil()),
            order_type: "sales".to_string(),
            status: "shipped".to_string(),
            total_quantity: Some(50.0),
            total_amount: Some(2500.0),
            expected_date: None,
            actual_date: None,
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&order).unwrap();
        assert_eq!(json["order_no"], "OUT001");
        assert_eq!(json["order_type"], "sales");
        assert_eq!(json["status"], "shipped");
        assert_eq!(json["total_quantity"], 50.0);
        assert_eq!(json["total_amount"], 2500.0);
    }

    #[test]
    fn test_outbound_order_minimal() {
        let order = OutboundOrder {
            id: Uuid::nil(),
            order_no: "OUT002".to_string(),
            warehouse_id: Uuid::nil(),
            customer_id: None,
            order_type: "transfer".to_string(),
            status: "pending".to_string(),
            total_quantity: None,
            total_amount: None,
            expected_date: None,
            actual_date: None,
            created_at: Utc::now(),
        };
        let json = serde_json::to_value(&order).unwrap();
        assert_eq!(json["order_no"], "OUT002");
        assert_eq!(json["order_type"], "transfer");
        assert_eq!(json["status"], "pending");
        assert!(json["customer_id"].is_null());
    }
}
