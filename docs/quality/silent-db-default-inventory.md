# DB 静默归默认值存量清单

由 `python3 scripts/ci/report-silent-db-default.py --write` 生成，勿手改。

## 口径

- 命中：同一语句内是 DB 查询（`fetch_one` / `fetch_all` / `fetch_optional` / `query_scalar` / `query_as` / `fetch(`），`.await` 后直接 `.unwrap_or(...)` / `.unwrap_or_default(...)`；
- 排除：unwrap 表达式内带 `tracing::` 的（属有意降级，至少留下日志）；
- 未区分主数据与附属指标，逐条处置时按 handler 语义判断。

## 现状：53 处 / 47 个文件

处置口径：主数据（列表、详情、统计主值）失败必须返回真实 5xx，不允许按默认值假装成功；附属指标（趋势、排行、次要计数）若保留降级，必须留下 `tracing::warn` 并按「指标不可用」呈现，不能与真实的 0 混同。

## 按文件分布（Top 40）

| 处数 | 文件 |
|---:|---|
| 2 | `svc/mes/src/modules/quality_management/patrol.rs` |
| 2 | `svc/scm/src/modules/draft_line_fill.rs` |
| 2 | `svc/scm/src/modules/purchase_order_integrity.rs` |
| 2 | `svc/unified-core/src/modules/iam/user/models.rs` |
| 2 | `svc/unified-core/src/modules/system_audit/mod.rs` |
| 2 | `svc/wms/src/modules/sync_records.rs` |
| 1 | `svc/ehs/src/modules/occupational_disease.rs` |
| 1 | `svc/hrm/src/modules/contract.rs` |
| 1 | `svc/hrm/src/modules/training.rs` |
| 1 | `svc/integration/src/external_erp.rs` |
| 1 | `svc/lims/src/modules/instrument_data/statistics.rs` |
| 1 | `svc/lims/src/modules/integration.rs` |
| 1 | `svc/lims/src/modules/sample_barcode.rs` |
| 1 | `svc/master-data/src/modules/disaster_v56.rs` |
| 1 | `svc/master-data/src/modules/lineage_v52.rs` |
| 1 | `svc/master-data/src/modules/metadata_v60.rs` |
| 1 | `svc/master-data/src/modules/supplier_sync.rs` |
| 1 | `svc/mes/src/modules/aps_scheduling.rs` |
| 1 | `svc/mes/src/modules/material_plan.rs` |
| 1 | `svc/mes/src/modules/quality_management/inspection.rs` |
| 1 | `svc/mes/src/modules/wip.rs` |
| 1 | `svc/pdm/src/modules/dashboard.rs` |
| 1 | `svc/pdm/src/modules/document.rs` |
| 1 | `svc/plugin-registry/src/modules/plugin/handlers/marketplace.rs` |
| 1 | `svc/pm/src/modules/analytics.rs` |
| 1 | `svc/qms/src/modules/inspection_standard.rs` |
| 1 | `svc/rd/src/modules/rd_ci_cd.rs` |
| 1 | `svc/scm/src/modules/contract_coverage.rs` |
| 1 | `svc/scm/src/modules/po_price_board.rs` |
| 1 | `svc/scm/src/modules/price_comparison.rs` |
| 1 | `svc/scm/src/modules/purchase_order.rs` |
| 1 | `svc/scm/src/modules/purchase_order_change.rs` |
| 1 | `svc/scm/src/modules/purchase_requisition.rs` |
| 1 | `svc/scm/src/modules/quote_revision.rs` |
| 1 | `svc/scm/src/modules/supplier_material_seed.rs` |
| 1 | `svc/scm/src/modules/sync_records.rs` |
| 1 | `svc/srm/src/modules/data_sync.rs` |
| 1 | `svc/unified-core/src/middleware/versioning.rs` |
| 1 | `svc/unified-core/src/modules/flow/form.rs` |
| 1 | `svc/unified-core/src/modules/flow/form_instance.rs` |

## 分批建议

1. 统计/看板类接口（`*/analytics.rs`、`*stats.rs`、`dashboard_*`）：失败即 5xx，避免「没数据」误判；
2. 列表接口的分页 `total`：失败即 5xx，避免页数与条目自相矛盾；
3. 附属指标：保留降级但补 `tracing::warn` + 显式标记，逐步收敛。
