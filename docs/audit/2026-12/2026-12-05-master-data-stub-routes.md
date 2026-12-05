# master-data 契约兜底桩清单（2026-12-05）

## 背景

`svc/master-data/src/modules/contract_fallbacks.rs` 提供三个兜底 handler：`ok`（`{success:true}`）、`list`（`{items:[],total:0}`）、`array`（`[]`）。`modules/mod.rs` 用 `.route("/x", get(contract_fallbacks::ok))` 把一批「契约已定、实现未做」的路径先挂起来——线上 200，但返回空数据。

这批端点有两个误判风险：在 to_bind 池里前端零调用，会被读成「没人用可以删」；对前端而言则是「接口通了但页面永远空白」。两者都不是真相——真相是实现没写。

## 清单（33 条，按路径）

| method | path | 桩类型 |
|---|---|---|
| GET | `/ai/suggestions` | `get_suggestions` |
| GET | `/api/master-data/kg-v53/export/{id}` | `_doc_bf_api_master_data_kg_v53_export_id_get` |
| GET | `/api/master-data/mdm-v54/audit/log/{id}` | `_doc_bf_api_master_data_mdm_v54_audit_log_id_get` |
| GET | `/api/master-data/mdm-v56/recovery/points/{id}` | `_doc_bf_api_master_data_mdm_v56_recovery_points_id_get` |
| GET | `/api/master-data/mdm-v57/graph/subgraph/{id}` | `_doc_bf_api_master_data_mdm_v57_graph_subgraph_id_get` |
| GET | `/api/master-data/mdm-v60/lifecycle/policies/{id}` | `_doc_bf_api_master_data_mdm_v60_lifecycle_policies_id_get` |
| GET | `/api/master-data/mdm-v60/lineage/export/{id}` | `_doc_bf_api_master_data_mdm_v60_lineage_export_id_get` |
| GET | `/api/master-data/mdm-v60/lineage/{id}/upstream/{id2}` | `_doc_bf_api_master_data_mdm_v60_lineage_id_upstream_id2_get` |
| GET | `/api/master-data/mdm-v60/metadata/search/{id}` | `_doc_bf_api_master_data_mdm_v60_metadata_search_id_get` |
| GET | `/api/master-data/mdm-v66/assets/export` | `_doc_api_master_data_mdm_v66_assets_export_get` |
| GET | `/api/master-data/mdm-v66/dashboard/recent` | `_doc_api_master_data_mdm_v66_dashboard_recent_get` |
| GET | `/api/master-data/mdm-v66/dashboard/recent/{id}` | `_doc_api_master_data_mdm_v66_dashboard_recent_id_get` |
| GET | `/api/master-data/mdm-v66/lineage` | `_doc_api_master_data_mdm_v66_lineage_get` |
| GET | `/api/master-data/mdm-v66/lineage/column` | `_doc_api_master_data_mdm_v66_lineage_column_get` |
| POST | `/api/master-data/mdm-v66/lineage/refresh` | `_doc_api_master_data_mdm_v66_lineage_refresh_post` |
| POST | `/api/master-data/mdm-v66/lineage/refresh/{id}` | `_doc_api_master_data_mdm_v66_lineage_refresh_id_post` |
| GET | `/api/master-data/mdm-v66/maps/{id}/export` | `_doc_api_master_data_mdm_v66_maps_id_export_get` |
| GET | `/api/master-data/mdm-v66/search/suggestions` | `_doc_api_master_data_mdm_v66_search_suggestions_get` |
| GET | `/assets/export` | `ok` |
| GET | `/audit/log/{tail}` | `list` |
| GET | `/dashboard/recent` | `array` |
| GET | `/dashboard/recent/{id}` | `array` |
| GET | `/graph/subgraph/{tail}` | `ok` |
| GET | `/lifecycle/policies/{id}` | `list` |
| GET | `/lineage` | `ok` |
| GET | `/lineage/column` | `ok` |
| GET | `/lineage/export/{tail}` | `ok` |
| POST | `/lineage/refresh` | `ok` |
| POST | `/lineage/refresh/{id}` | `ok` |
| GET | `/lineage/{id}/upstream/{tail}` | `ok` |
| GET | `/maps/{id}/export` | `ok` |
| GET | `/metadata/search/{tail}` | `list` |
| GET | `/recovery/points/{id}` | `list` |

## 处置口径

- **不删**：删了前端直接 404，比空数据更糟；
- 也不该留在「下线候选」里计数——池已单列 `契约兜底桩` 类别（`tend=待实现`）；
- 按模块分批补实现：每批一个 domain（lineage / graph / continuity / audit / recovery / tags…），补完把该路径的 `.route(...)` 从 `contract_fallbacks::` 换成真实 handler，池里自然流转。

复现：`awk -F, '$2=="契约兜底桩"' artifacts/audit/orphan-review/v75-rebuild-master.csv`。
