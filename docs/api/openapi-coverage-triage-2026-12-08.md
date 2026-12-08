# OpenAPI 覆盖 32 条新漂移定性（2026-12-08，结论修正版）

初版判断为「32 条缺少 utoipa 注解，需逐条补注」。复核后**推翻**：这 32 条全部是**同一 handler 的兼容别名挂载**，canonical 路径早已带注解。已按 `legacy-alias` 归入设计豁免，门禁回绿（`missing 199 = 豁免 199 + 待办 0`）。

## 判定依据

1. **生产实测**：生产 BFF（`daa4c0d66`）上 32 条全部 401；同机对照 `/api/zzz-not-exist` 返回 404，说明鉴权层在路由匹配之后执行，401 即路径真实存在（此前的「401 无法证明存在」担忧已排除）。
2. **注解复核**：32 条对应 handler 在 canonical 路径均已声明 `#[utoipa::path]`；utoipa 单 handler 只能声明一个 path，别名无法重复登记。
3. **双前缀共存**：生产实测 `/api/master-data/uoms` 与 `/api/master-data/master-data/uoms` **同为 401**（此前记录「单前缀 404」有误），两侧都在挂载，属 `modules/mod.rs` 里 `nest("/master-data")` 与 v74 扁平路由并存的既定形态。

## 32 条 → canonical 对照

| 别名（live，missing） | canonical（已注解） |
| --- | --- |
| `GET/POST/PUT/DELETE /api/master-data/master-data/uoms[/{p}]` | `/api/master-data/uoms[/{id}]` |
| `GET /api/master-data/samples/{p}` | `/api/master-data/master-data/samples/{id}` |
| `GET /api/master-data/dict/dict-types` | `/api/master-data/dict-types` |
| `GET /api/master-data/dict/dict-types/{p}/items` | `/api/master-data/dict-types/{dict_type_id}/items` |
| `GET /api/master-data/kg-v53/trending` | `/api/master-data/trending` |
| `GET /api/master-data/quality-v51/score` | `/api/master-data/score` |
| `POST /api/master-data/quality-v51/ai/predict` | `/api/master-data/ai/predict` |
| `GET /api/master-data/mdm-v54/permissions/resource` | `/api/master-data/permissions/resource` |
| `GET /api/master-data/mdm-v54/version/diff` | `/api/master-data/version/diff` |
| `GET /api/master-data/mdm-v56/continuity/plans` | `/api/master-data/continuity/plans` |
| `GET /api/master-data/mdm-v56/recovery/points` | `/api/master-data/recovery/points` |
| `GET /api/master-data/mdm-v58/data-products` | `/api/master-data/data-products` |
| `POST /api/master-data/mdm-v58/data-product` | `/api/master-data/data-product` |
| `GET /api/master-data/mdm-v60/lifecycle/policies` | `/api/master-data/lifecycle/policies` |
| `GET /api/master-data/mdm-v60/metadata/search` | `/api/master-data/metadata/search` |
| `GET /api/master-data/mdm-v60/metadata/{p}` | `/api/master-data/metadata/search/{id}` |
| `POST /api/master-data/mdm-v60/metadata` | `/api/master-data/metadata/search` |
| `POST /api/master-data/mdm-v57/search/reindex` | `/api/master-data/search/reindex` |
| `GET/POST /api/core/mf/registry`、`GET/POST /api/mf/registry` | 同名（core 与无前缀宿主别名互为别名） |
| `GET /api/core/reports`、`GET /api/core/reports/{p}`、`POST /api/core/reports/{p}/refresh` | 同名 |
| `GET /api/reports`、`GET /api/reports/{p}`、`POST /api/reports/{p}/refresh` | 同名 |

共 24 条 master-data（版本化 nest / 双前缀）＋ 8 条 unified-core（`/api/core` 与无前缀宿主别名）。

## 处置

- `docs/api/openapi-baseline-gaps.json`：追加 32 条 `class: legacy-alias` 豁免，`reason` 写明 canonical 注解路径；
- 不补注解（单 handler 无法声明两个 path），不塞 `route-graph-known-gaps.json`（不是 AST 假阳性）；
- 门禁现状：`live 5969 / openapi 5770`，missing 199 全为设计豁免，extra 0，**PASS**。

## 遗留（已复核，结论修正）

初版怀疑「`docs/api/openapi.json` 是 2026-09 冻结快照，门禁测的是相对旧快照的漂移」。用 `openapi-gen --out` 现编一份对比后否掉：

- 现编 spec 与入库 spec 完全等价：两者都是 `4248 paths / 5773 operations`，生成器报告「相对 base 新增 0 条」——说明入库 spec 就是当前注解集的产物，没有滞后；
- 也就是说这 199 条缺口与快照新旧无关，纯粹是「同一 handler 的别名挂载无法在 utoipa 里重复声明」；
- 因此不需要把 CI 改成对比现编 spec（`--openapi-path` 指向现编产物跑出来仍是 199 条），`legacy-alias` 豁免就是长期正解。若将来要消灭这些豁免，只能收敛挂载结构（去掉版本化 nest / 双前缀 / 无前缀别名），那是契约层决策，不属文档修补。
