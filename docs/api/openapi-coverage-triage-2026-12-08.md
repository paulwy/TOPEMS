# OpenAPI 覆盖门禁新漂移清单（2026-12-08）

`check-openapi-coverage.cjs` 在主干 `c9d1bb571` 报 32 条「新」`missing_in_openapi`。
已逐条在**生产 BFF（127.0.0.1:8099，`daa4c0d66`）**实测：**32 条全部返回 401**，说明路由真实挂载、不是 AST 假阳性，属真文档缺口。

基线现状：live 5969 / openapi（`docs/api/openapi.json`，2026-09 冻结快照）5760，缺失 209 = 设计豁免 177 + 待办 32。

## 32 条按模块归属

### master-data（22 条）

- uoms（4）：`GET/POST /api/master-data/master-data/uoms`、`GET/PUT/DELETE .../uoms/{id}`
- dict（2）：`GET /api/master-data/dict/dict-types`、`GET .../dict-types/{id}/items`
- samples（1）：`GET /api/master-data/samples/{id}`（AST 抽成单前缀，实际双前缀）
- kg-v53（1）：`GET /api/master-data/kg-v53/trending`
- quality-v51（2）：`GET /api/master-data/quality-v51/score`、`POST .../quality-v51/ai/predict`
- mdm-v54（2）：`GET .../mdm-v54/permissions/resource`、`GET .../mdm-v54/version/diff`
- mdm-v56（2）：`GET .../mdm-v56/continuity/plans`、`GET .../mdm-v56/recovery/points`
- mdm-v57（1）：`POST .../mdm-v57/search/reindex`
- mdm-v58（2）：`GET .../mdm-v58/data-products`、`POST .../mdm-v58/data-product`
- mdm-v60（4）：`GET .../mdm-v60/lifecycle/policies`、`GET .../metadata/search`、`GET .../metadata/{id}`、`POST .../metadata`

### mf / reports（10 条）

- `GET|POST /api/mf/registry`、`GET|POST /api/core/mf/registry`
- `GET /api/reports`、`GET /api/reports/{id}`、`POST /api/reports/{id}/refresh`
- `GET /api/core/reports`、`GET /api/core/reports/{id}`、`POST /api/core/reports/{id}/refresh`

## 结论与建议

1. 这 32 条都是**真端点**（401 需鉴权，非 404），不能登记 `route-graph-known-gaps.json`，也不宜塞 `design_exemptions`。
2. 正确修法是逐条补 `#[utoipa::path]`，其中：
   - uoms / dict / mdm-v54~v60 多数模块已有同类 CRUD 的注解范式，可直接参照本文件内邻近 handler；
   - `mf/registry`、`reports` 存在双前缀（`/api/core/...` 与 `/api/...`）两套暴露，补注解前需先确认对外主口径是哪个，避免重复登记。
3. 安全标注需按模块真实权限码填写（`master-data:read/write` 下分域），不要照抄邻域 scopes；这也是建议由各模块 owner 分头处理的理由。
4. `--gen-baseline` 不可用于这批：会把真缺口一次性洗白，且本次实测已被 401 证据否掉「假阳性」假设。

## 附：AST 已知不准点

- `GET /api/master-data/samples/{id}` 被抽成单前缀，而 `materials` 是双前缀，同一 nest 链结论不一致，属 route-graph 对多级 nest 的抽取偏差，补注解时以运行时为准。
