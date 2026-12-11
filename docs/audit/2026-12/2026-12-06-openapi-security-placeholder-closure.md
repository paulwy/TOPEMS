# OpenAPI 空 security 占位收口清单（2026-12-06）

> ✅ **最终状态（2026-12-08，main `e18b39ca4` / #703）：#62 已全部收口。**
>
> - 棘轮 `check-openapi-security-ratchet.py --check`：空 scope 命中 **71 = 71 jwt_only / 0 blocked**，未登记 0；`--selftest` PASS。
> - 基线 `config/openapi-security-ratchet.json`：`baseline=71`（per_module：unified-core 39 / communication 20 / ai 6 / portal 2 / erp 1 / finance 1 / gis 1 / lims 1）。
> - 台账 `config/openapi-security-exemptions.json`：`jwt_only=71`、`blocked=[]`、`false_positives=1`；classes 含 auth-lifecycle / personal-self / audit-metadata-self / public-health / device-ownership / service-backfill。
> - spec 占位一致性 PASS；coverage 无新增待办、无 extra。
> - 本轮关键合并：#687（crm 匿名 + mobile 写 scope）、#691（GIS device 双通道定性 + erp 前置精确化）、#699（erp searchable-snapshot 补服务身份/超管门，blocked 清零）、#702（GIS `X-Device-Token` 双通道 OR 的 OpenAPI 表达）；更早批次见 git 历史与台账 note。
> - **遗留（非代码缺口）**：① communication 5 条 IM 联系人/分组写桩（501）为 stub-compat，待 HRM 通讯录接通后随真实 handler 注解收口；② erp 内部搜索快照独立部署时 `BACKFILL_TOKEN` 必须是服务令牌（`role=service`、username 以 `-service` 结尾、`permissions` 含 `*`）或超管 JWT，普通用户 JWT 会被 403（单体自动签发不受影响）。
>
> 以下为 2026-12-06 早期「593 占位 / 基线 484」口径的过程明细，**仅作历史留存**；当前权威状态以台账、棘轮基线与 CI 为准。

> 门禁（历史口径，2026-12-06）：`check-openapi-security-ratchet.py`，基线 `config/openapi-security-ratchet.json` = 484，当前源码空占位 **593**（超 109）。
> 口径：统计 `.rs` 中 `security(("BearerAuth" = []))` 出现次数；该占位在 OpenAPI 语义里等同「无需认证」，与运行时权限门相反。

## 1. 总览（按模块 × 类型）

| 模块 | T215 新增占位 | 历史 _doc 占位 | 真实 handler 空 security | 合计 |
|---|---:|---:|---:|---:|
| unified-core | 47 | 1 | 314 | 362 |
| finance | 0 | 15 | 41 | 56 |
| portal | 0 | 35 | 0 | 35 |
| master-data | 33 | 0 | 0 | 33 |
| integration | 19 | 4 | 0 | 23 |
| mes | 0 | 19 | 2 | 21 |
| communication | 0 | 5 | 15 | 20 |
| ehs | 10 | 0 | 0 | 10 |
| erp | 0 | 9 | 0 | 9 |
| ai | 0 | 0 | 6 | 6 |
| hrm | 0 | 5 | 0 | 5 |
| gis | 0 | 5 | 0 | 5 |
| mobile | 0 | 3 | 0 | 3 |
| crm | 0 | 2 | 0 | 2 |
| lims | 0 | 0 | 1 | 1 |
| qms | 0 | 1 | 0 | 1 |
| scm | 0 | 0 | 1 | 1 |
| **合计** | **109** | **104** | **380** | **593** |

## 2. 三类定性与处置

### A. T215 新增占位（109，`_doc_gap_t215_*`）——本轮超基线主因
- 来源：PR #213 补登记的已挂载但缺注解契约；占位函数无真实 handler 注解，description 标注「签名以线上为准」。
- 分布：unified-core 47、master-data 33、integration 19、ehs 10。
- 处置：**先定性再回填**。能从线上路由/handler 反推权限码的补 `BearerAuth` scope；确属临时占位的，经评审登记豁免并在 PR/审计记录写明，再 `--update` 基线；不允许脚本再造码。

### B. 历史 `_doc_` 占位（104，`_doc_*`）

> **2026-12-07 复核订正（main `0e61257aa`）**：用多行 `.route(` 块 + 链式 `get().post().put().delete()` + 括号平衡解析全量比对真实路由，逐条人工抽查（含 nest 前缀 `/external-erp`、`/production/orders` 别名、portal graphql security 组）后确认：**104 条占位对应端点全部存活，0 幻影、0 悬空路由**。早期脚本因未解析多行路由与链式 method，曾误报 11 条 METHOD_MISS、5 条 communication 幻影，已逐条坐实为误报（路由本就挂载）。
>
> 分布：portal 35、mes 19、finance 15、erp 9、communication 5、gis 5、hrm 5、integration 4、mobile 3、crm 2、qms 1、unified-core 1。
>
> **处置**：本批无可删除项；端点存活、仅缺 security 注解，**整体并入 C 类补码批次**，按运行时权限门 + 种子合法码回填，不臆造权限码。

### C. 真实 handler 空 security（380，业务 handler 名）
- 集中在 unified-core 314（tenant/user/permission/audit 等）、finance 41、communication 15、mes 2、ai 6、lims 1、scm 1。
- 特征：handler 在 `handlers.rs` 直接挂 utoipa path + 空 security；运行时走 DB scope 权限门，但 OpenAPI 未声明权限码。
- 处置：**收口主体**。按 handler 运行时权限逻辑（系统级/租户级/模块级/具体资源 scope）回填 `BearerAuth` 权限码；需逐域人工核对，不能机械批量替换。

## 3. 超基线归因

- 基线 484 为 12-06-04 回填后锁定；当前 593，增量 **+109**，与 A 类 T215 新增占位数量吻合。
- 即：门禁 FAIL 主要由 #213 新增占位推高；B/C 类为历史存量，本次未新增。

## 4. 建议收口顺序

1. **A 类（109）优先定性**：核对线上路由 → 能补码则补；临时豁免的评审登记后 `--update` 基线，使门禁回到「只降不升」轨道。
2. **C 类（380）分批回填**：按域从 unified-core tenant/user/permission 起，依运行时权限门回填 scope。
3. **B 类（104）并入 C 类补码**：复核确认全部存活、无下线幻影；补真实注解随 C 类批次一并回填。
4. 每批回填后跑 `check-openapi-security-ratchet.py --check`；下降时可 `--update` 下调基线。

## 5. 明细附录

### A. T215 新增占位（109）

| 模块 | 函数 | 路径 | 文件:行 |
|---|---|---|---|
| ehs | `_doc_gap_t215_456632ceef` | `/api/ehs/occupational-health/exam-plans` | openapi.rs:524 |
| ehs | `_doc_gap_t215_c4c5683d18` | `/api/ehs/occupational-health/exam-plans` | openapi.rs:568 |
| ehs | `_doc_gap_t215_6fa7dfd387` | `/api/ehs/occupational-health/exam-plans/{id}` | openapi.rs:502 |
| ehs | `_doc_gap_t215_f90777da8c` | `/api/ehs/occupational-health/exam-plans/{id}` | openapi.rs:535 |
| ehs | `_doc_gap_t215_67dc424d3f` | `/api/ehs/occupational-health/exam-plans/{id}` | openapi.rs:590 |
| ehs | `_doc_gap_t215_5b37be76d3` | `/api/ehs/occupational-health/exam-records` | openapi.rs:546 |
| ehs | `_doc_gap_t215_15dee0382e` | `/api/ehs/occupational-health/exam-records` | openapi.rs:579 |
| ehs | `_doc_gap_t215_537a5cba31` | `/api/ehs/occupational-health/exam-records/{id}` | openapi.rs:513 |
| ehs | `_doc_gap_t215_6eea294c9d` | `/api/ehs/occupational-health/exam-records/{id}` | openapi.rs:557 |
| ehs | `_doc_gap_t215_6cbb1b2678` | `/api/ehs/occupational-health/exam-records/{id}` | openapi.rs:601 |
| integration | `_doc_gap_t215_3c13dd0193` | `/api/integration/external-erp/connections` | openapi.rs:293 |
| integration | `_doc_gap_t215_9046041457` | `/api/integration/external-erp/connections` | openapi.rs:370 |
| integration | `_doc_gap_t215_38f580a9d6` | `/api/integration/external-erp/connections/{id}/company-mappings` | openapi.rs:304 |
| integration | `_doc_gap_t215_882c6e7ffd` | `/api/integration/external-erp/connections/{id}/company-mappings` | openapi.rs:381 |
| integration | `_doc_gap_t215_4f45f5cf29` | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | openapi.rs:271 |
| integration | `_doc_gap_t215_c62d2ab95a` | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | openapi.rs:447 |
| integration | `_doc_gap_t215_d5e12dba28` | `/api/integration/external-erp/connections/{id}/mappings/{entity}` | openapi.rs:315 |
| integration | `_doc_gap_t215_72d5923290` | `/api/integration/external-erp/connections/{id}/mappings/{entity}` | openapi.rs:392 |
| integration | `_doc_gap_t215_11ef3f3fea` | `/api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match` | openapi.rs:403 |
| integration | `_doc_gap_t215_1370ccf73f` | `/api/integration/external-erp/connections/{id}/mappings/{entity}/batch` | openapi.rs:414 |
| integration | `_doc_gap_t215_07df6b21ac` | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | openapi.rs:282 |
| integration | `_doc_gap_t215_0d3d79366b` | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | openapi.rs:458 |
| integration | `_doc_gap_t215_2eb30afcf8` | `/api/integration/external-erp/connections/{id}/preview/{entity}` | openapi.rs:326 |
| integration | `_doc_gap_t215_1f8bbc2bcb` | `/api/integration/external-erp/connections/{id}/sync-statistics` | openapi.rs:337 |
| integration | `_doc_gap_t215_8773fe6573` | `/api/integration/external-erp/connections/{id}/sync-status` | openapi.rs:425 |
| integration | `_doc_gap_t215_efcca4f1bd` | `/api/integration/external-erp/connections/{id}/toggle` | openapi.rs:469 |
| integration | `_doc_gap_t215_2f87f31389` | `/api/integration/external-erp/sync-logs` | openapi.rs:348 |
| integration | `_doc_gap_t215_45f3cba1d0` | `/api/integration/external-erp/sync-statistics` | openapi.rs:359 |
| integration | `_doc_gap_t215_e3940a66db` | `/api/integration/external-erp/sync/{entity}` | openapi.rs:436 |
| master-data | `_doc_gap_t215_a6eac17922` | `/api/master-data/ai/predict` | openapi.rs:766 |
| master-data | `_doc_gap_t215_bcfbfbd7bc` | `/api/master-data/continuity/plans` | openapi.rs:524 |
| master-data | `_doc_gap_t215_db1f84f77d` | `/api/master-data/continuity/tests` | openapi.rs:535 |
| master-data | `_doc_gap_t215_ec25f7d33f` | `/api/master-data/dashboard/recent` | openapi.rs:546 |
| master-data | `_doc_gap_t215_c76f4e1632` | `/api/master-data/dashboard/recent/{id}` | openapi.rs:557 |
| master-data | `_doc_gap_t215_ffd61f7acb` | `/api/master-data/data-product` | openapi.rs:777 |
| master-data | `_doc_gap_t215_91b271bca7` | `/api/master-data/data-products` | openapi.rs:568 |
| master-data | `_doc_gap_t215_ae8eeb0712` | `/api/master-data/dict-types` | openapi.rs:579 |
| master-data | `_doc_gap_t215_d0b5807577` | `/api/master-data/dict-types/{dict_type_id}/items` | openapi.rs:590 |
| master-data | `_doc_gap_t215_f14efb6fee` | `/api/master-data/export` | openapi.rs:788 |
| master-data | `_doc_gap_t215_30d198370e` | `/api/master-data/lifecycle/policies` | openapi.rs:601 |
| master-data | `_doc_gap_t215_8b76934752` | `/api/master-data/lifecycle/policies/{id}` | openapi.rs:612 |
| master-data | `_doc_gap_t215_9b467b8429` | `/api/master-data/lineage/export` | openapi.rs:799 |
| master-data | `_doc_gap_t215_45d5bb2631` | `/api/master-data/lineage/refresh` | openapi.rs:810 |
| master-data | `_doc_gap_t215_bf779aea27` | `/api/master-data/lineage/refresh/{id}` | openapi.rs:821 |
| master-data | `_doc_gap_t215_ce2ba2440d` | `/api/master-data/mdm-v60/lifecycle/policies/{id}` | openapi.rs:623 |
| master-data | `_doc_gap_t215_aa463c779e` | `/api/master-data/metadata` | openapi.rs:832 |
| master-data | `_doc_gap_t215_fac63d2a0d` | `/api/master-data/metadata/search` | openapi.rs:634 |
| master-data | `_doc_gap_t215_6678679b46` | `/api/master-data/metadata/search/{id}` | openapi.rs:645 |
| master-data | `_doc_gap_t215_61f0439625` | `/api/master-data/permissions/resource` | openapi.rs:656 |
| master-data | `_doc_gap_t215_80d6dd7d4d` | `/api/master-data/permissions/resource/{id}` | openapi.rs:667 |
| master-data | `_doc_gap_t215_31e75a429a` | `/api/master-data/recovery/points` | openapi.rs:678 |
| master-data | `_doc_gap_t215_d79b6b8a3e` | `/api/master-data/recovery/points/{id}` | openapi.rs:689 |
| master-data | `_doc_gap_t215_5cfaf5fc59` | `/api/master-data/samples/{id}` | openapi.rs:700 |
| master-data | `_doc_gap_t215_e55dcc7341` | `/api/master-data/score` | openapi.rs:711 |
| master-data | `_doc_gap_t215_da338cc9e1` | `/api/master-data/search/reindex` | openapi.rs:843 |
| master-data | `_doc_gap_t215_a9c72703e0` | `/api/master-data/trending` | openapi.rs:722 |
| master-data | `_doc_gap_t215_868ff87646` | `/api/master-data/uoms` | openapi.rs:733 |
| master-data | `_doc_gap_t215_18981f9088` | `/api/master-data/uoms` | openapi.rs:854 |
| master-data | `_doc_gap_t215_7a940d5cef` | `/api/master-data/uoms/{id}` | openapi.rs:513 |
| master-data | `_doc_gap_t215_ba1391b8b0` | `/api/master-data/uoms/{id}` | openapi.rs:744 |
| master-data | `_doc_gap_t215_d2e8adb10c` | `/api/master-data/uoms/{id}` | openapi.rs:865 |
| master-data | `_doc_gap_t215_4a7b802442` | `/api/master-data/version/diff` | openapi.rs:755 |
| unified-core | `_doc_gap_t215_be055d24b5` | `/api/core/business-tools` | openapi.rs:1942 |
| unified-core | `_doc_gap_t215_55e5a41ec6` | `/api/core/business-tools/audit-logs/archives` | openapi.rs:1953 |
| unified-core | `_doc_gap_t215_1afda8a14a` | `/api/core/business-tools/audit-logs/archives/cleanup` | openapi.rs:2184 |
| unified-core | `_doc_gap_t215_87a121538c` | `/api/core/business-tools/audit-logs/archives/restorable` | openapi.rs:1964 |
| unified-core | `_doc_gap_t215_369cb55ca8` | `/api/core/business-tools/audit-logs/archives/restore` | openapi.rs:2195 |
| unified-core | `_doc_gap_t215_d16b69b588` | `/api/core/business-tools/audit-logs/archives/stats` | openapi.rs:1975 |
| unified-core | `_doc_gap_t215_826b9ab68e` | `/api/core/business-tools/audit-logs/archives/{filename}` | openapi.rs:1876 |
| unified-core | `_doc_gap_t215_b9bf52c617` | `/api/core/business-tools/audit-logs/archives/{filename}` | openapi.rs:1986 |
| unified-core | `_doc_gap_t215_0c4d9e139f` | `/api/core/business-tools/audit-logs/retention/cleanup` | openapi.rs:2206 |
| unified-core | `_doc_gap_t215_07ef88e99f` | `/api/core/business-tools/audit-logs/retention/policy` | openapi.rs:1997 |
| unified-core | `_doc_gap_t215_b4e28b5a13` | `/api/core/business-tools/audit-logs/retention/policy` | openapi.rs:2316 |
| unified-core | `_doc_gap_t215_9c9405e1d2` | `/api/core/business-tools/audit-logs/retention/stats` | openapi.rs:2008 |
| unified-core | `_doc_gap_t215_b6f98d84cb` | `/api/core/business-tools/health/all` | openapi.rs:2019 |
| unified-core | `_doc_gap_t215_f828943707` | `/api/core/business-tools/permissions` | openapi.rs:2217 |
| unified-core | `_doc_gap_t215_b50fc87b55` | `/api/core/business-tools/permissions/audit-logs` | openapi.rs:2030 |
| unified-core | `_doc_gap_t215_23e1862262` | `/api/core/business-tools/permissions/audit-logs/count` | openapi.rs:2041 |
| unified-core | `_doc_gap_t215_0e62fd42a7` | `/api/core/business-tools/permissions/batch` | openapi.rs:1887 |
| unified-core | `_doc_gap_t215_49a08d7bd5` | `/api/core/business-tools/permissions/batch` | openapi.rs:2228 |
| unified-core | `_doc_gap_t215_4575f0adba` | `/api/core/business-tools/permissions/batch` | openapi.rs:2327 |
| unified-core | `_doc_gap_t215_80281afa7f` | `/api/core/business-tools/permissions/bulk` | openapi.rs:1898 |
| unified-core | `_doc_gap_t215_5069d66fd0` | `/api/core/business-tools/permissions/bulk` | openapi.rs:2239 |
| unified-core | `_doc_gap_t215_915311706a` | `/api/core/business-tools/permissions/bulk` | openapi.rs:2338 |
| unified-core | `_doc_gap_t215_8719bf1cfc` | `/api/core/business-tools/permissions/count` | openapi.rs:2052 |
| unified-core | `_doc_gap_t215_a6545efc90` | `/api/core/business-tools/permissions/export` | openapi.rs:2063 |
| unified-core | `_doc_gap_t215_b465bb7b77` | `/api/core/business-tools/permissions/import` | openapi.rs:2250 |
| unified-core | `_doc_gap_t215_db81012cb5` | `/api/core/business-tools/permissions/tenant/{tenant_id}` | openapi.rs:2074 |
| unified-core | `_doc_gap_t215_4587448697` | `/api/core/business-tools/permissions/{tenant_id}/{user_id}` | openapi.rs:1909 |
| unified-core | `_doc_gap_t215_d8d5e1c6f1` | `/api/core/business-tools/permissions/{tenant_id}/{user_id}` | openapi.rs:2085 |
| unified-core | `_doc_gap_t215_a10c30c85e` | `/api/core/business-tools/permissions/{tenant_id}/{user_id}` | openapi.rs:2349 |
| unified-core | `_doc_gap_t215_7d11cce7cd` | `/api/core/business-tools/{tool}` | openapi.rs:2096 |
| unified-core | `_doc_gap_t215_9a51b952bb` | `/api/core/business-tools/{tool}/execute` | openapi.rs:2261 |
| unified-core | `_doc_gap_t215_da3e6eb4ea` | `/api/core/business-tools/{tool}/health` | openapi.rs:2107 |
| unified-core | `_doc_gap_t215_5b288f4dd0` | `/api/core/iam/auth/verify` | openapi.rs:1865 |
| unified-core | `_doc_gap_t215_e555c368b0` | `/api/core/iam/auth/verify` | openapi.rs:1931 |
| unified-core | `_doc_gap_t215_6dd0adb4f6` | `/api/core/iam/auth/verify` | openapi.rs:2162 |
| unified-core | `_doc_gap_t215_8b4ffe8a1b` | `/api/core/iam/auth/verify` | openapi.rs:2173 |
| unified-core | `_doc_gap_t215_531d20ac57` | `/api/core/iam/auth/verify` | openapi.rs:2305 |
| unified-core | `_doc_gap_t215_2275857c7f` | `/api/core/iam/v1/rate-limit/config` | openapi.rs:2129 |
| unified-core | `_doc_gap_t215_b4862df173` | `/api/core/iam/v1/rate-limit/config` | openapi.rs:2360 |
| unified-core | `_doc_gap_t215_f03ca7678b` | `/api/core/iam/v1/rate-limit/config/anti-replay` | openapi.rs:2140 |
| unified-core | `_doc_gap_t215_39031ecf4f` | `/api/core/iam/v1/rate-limit/config/anti-replay` | openapi.rs:2371 |
| unified-core | `_doc_gap_t215_a4d2251ecf` | `/api/core/login-log/logs` | openapi.rs:2118 |
| unified-core | `_doc_gap_t215_43b58a8d70` | `/api/core/login-log/logs` | openapi.rs:2272 |
| unified-core | `_doc_gap_t215_02ad1815f2` | `/api/core/login-log/logs/batch-delete` | openapi.rs:2283 |
| unified-core | `_doc_gap_t215_c530a58119` | `/api/core/login-log/logs/{id}` | openapi.rs:1920 |
| unified-core | `_doc_gap_t215_2cafb75a06` | `/api/core/versions` | openapi.rs:2151 |
| unified-core | `_doc_gap_t215_765e6dc0bd` | `/api/core/versions` | openapi.rs:2294 |

### B. 历史 _doc 占位（104）

| 模块 | 函数 | 路径 | 文件:行 |
|---|---|---|---|
| communication | `_doc_communication_im_contact_groups_post` | `/api/communication/im/contact-groups` | openapi.rs:194 |
| communication | `_doc_communication_im_contact_groups_id_delete` | `/api/communication/im/contact-groups/{id}` | openapi.rs:174 |
| communication | `_doc_communication_im_contact_groups_id_put` | `/api/communication/im/contact-groups/{id}` | openapi.rs:204 |
| communication | `_doc_communication_im_contacts_id_delete` | `/api/communication/im/contacts/{id}` | openapi.rs:184 |
| communication | `_doc_communication_im_contacts_id_put` | `/api/communication/im/contacts/{id}` | openapi.rs:214 |
| crm | `_doc_crm_plugins_health_get` | `/api/crm/plugins/health` | openapi.rs:158 |
| crm | `_doc_bf_api_crm_plugins_info_get` | `/api/crm/plugins/info` | openapi.rs:148 |
| erp | `_doc_addressbook_batch_update_post` | `/api/erp/addressbook/batch/update` | openapi.rs:877 |
| erp | `_doc_addressbook_contacts_merge_post` | `/api/erp/addressbook/contacts/merge` | openapi.rs:893 |
| erp | `_doc_addressbook_contacts_id_shared_with_get` | `/api/erp/addressbook/contacts/{id}/shared-with` | openapi.rs:909 |
| erp | `_doc_addressbook_groups_id_share_post` | `/api/erp/addressbook/groups/{id}/share` | openapi.rs:925 |
| erp | `_doc_addressbook_groups_id_share_sid_delete` | `/api/erp/addressbook/groups/{id}/share/{sid}` | openapi.rs:941 |
| erp | `_doc_addressbook_groups_id_sharees_get` | `/api/erp/addressbook/groups/{id}/sharees` | openapi.rs:957 |
| erp | `_doc_addressbook_shared_id_get` | `/api/erp/addressbook/shared/{id}` | openapi.rs:973 |
| erp | `_doc_addressbook_shared_id_delete` | `/api/erp/addressbook/shared/{id}` | openapi.rs:989 |
| erp | `_doc_internal_searchable_snapshot_get` | `/api/erp/internal/searchable-snapshot` | openapi.rs:1005 |
| finance | `_doc_audit_v52_alert_acknowledge` | `/api/finance/audit-v52/alerts/{id}/acknowledge` | openapi.rs:731 |
| finance | `_doc_v55_payments` | `/api/finance/finance-v55/payments` | openapi.rs:742 |
| finance | `_doc_v57_anomaly_detect` | `/api/finance/finance-v57/anomaly/detect` | openapi.rs:750 |
| finance | `_doc_v58_forecast_scenario` | `/api/finance/finance-v58/forecast/scenario` | openapi.rs:758 |
| finance | `_doc_v58_forecast_scenarios` | `/api/finance/finance-v58/forecast/scenarios` | openapi.rs:766 |
| finance | `_doc_v59_stress_scenario` | `/api/finance/finance-v59/stress/scenario` | openapi.rs:774 |
| finance | `_doc_v59_stress_scenarios` | `/api/finance/finance-v59/stress/scenarios` | openapi.rs:782 |
| finance | `_doc_v60_alerts_active` | `/api/finance/finance-v60/alerts/active` | openapi.rs:790 |
| finance | `_doc_v60_decision_compare` | `/api/finance/finance-v60/decision/compare` | openapi.rs:798 |
| finance | `_doc_v60_decision_scenario` | `/api/finance/finance-v60/decision/scenario` | openapi.rs:806 |
| finance | `_doc_v60_decision_scenarios` | `/api/finance/finance-v60/decision/scenarios` | openapi.rs:814 |
| finance | `_doc_v53_budget_anomalies` | `/api/finance/forecast-v53/budget/anomalies` | openapi.rs:822 |
| finance | `_doc_forecasting_alerts` | `/api/finance/forecasting/alerts` | openapi.rs:830 |
| finance | `_doc_forecasting_alert_acknowledge` | `/api/finance/forecasting/alerts/{alert_id}/acknowledge` | openapi.rs:838 |
| finance | `_doc_forecasting_alert_resolve` | `/api/finance/forecasting/alerts/{alert_id}/resolve` | openapi.rs:849 |
| gis | `_doc_devices_device_code_report_post` | `/devices/{device_code}/report` | openapi.rs:455 |
| gis | `_doc_geodata_get` | `/geodata` | openapi.rs:487 |
| gis | `_doc_geodata_id_get` | `/geodata/{id}` | openapi.rs:519 |
| gis | `_doc_geodata_id_features_get` | `/geodata/{id}/features` | openapi.rs:583 |
| gis | `_doc_maps_id_layers_get` | `/maps/{id}/layers` | openapi.rs:647 |
| hrm | `_doc_hrm_roles_list` | `/api/hrm/roles` | openapi.rs:258 |
| hrm | `_doc_hrm_roles_create` | `/api/hrm/roles` | openapi.rs:266 |
| hrm | `_doc_hrm_roles_get` | `/api/hrm/roles/{id}` | openapi.rs:274 |
| hrm | `_doc_hrm_roles_update` | `/api/hrm/roles/{id}` | openapi.rs:285 |
| hrm | `_doc_hrm_roles_delete` | `/api/hrm/roles/{id}` | openapi.rs:296 |
| integration | `_doc_integration_external_erp_export_mappings_get` | `/api/integration/external-erp/export/mappings` | openapi.rs:171 |
| integration | `_doc_integration_external_erp_export_sync_logs_get` | `/api/integration/external-erp/export/sync-logs` | openapi.rs:181 |
| integration | `_doc_integration_external_erp_sync_logs_log_id_get` | `/api/integration/external-erp/sync-logs/{log_id}` | openapi.rs:191 |
| integration | `_doc_integration_external_erp_sync_log_id_cancel_post` | `/api/integration/external-erp/sync/{log_id}/cancel` | openapi.rs:211 |
| mes | `_doc_mes_analytics_capacity_utilization_id_get` | `/api/mes/analytics/capacity-utilization/{_id}` | openapi.rs:460 |
| mes | `_doc_mes_analytics_delivery_analytics_id_get` | `/api/mes/analytics/delivery-analytics/{_id}` | openapi.rs:470 |
| mes | `_doc_mes_analytics_energy_cost_id_get` | `/api/mes/analytics/energy-cost/{_id}` | openapi.rs:480 |
| mes | `_doc_mes_analytics_equipment_mtbf_id_get` | `/api/mes/analytics/equipment-mtbf/{_id}` | openapi.rs:490 |
| mes | `_doc_mes_analytics_oee_dashboard_id_get` | `/api/mes/analytics/oee-dashboard/{_id}` | openapi.rs:500 |
| mes | `_doc_mes_analytics_quality_pareto_id_get` | `/api/mes/analytics/quality-pareto/{_id}` | openapi.rs:510 |
| mes | `_doc_mes_aps_schedule_bottleneck_analysis_id_get` | `/api/mes/aps/schedule/bottleneck-analysis/{_id}` | openapi.rs:520 |
| mes | `_doc_mes_equipment_oee_statistics_id_get` | `/api/mes/equipment-oee/statistics/{_id}` | openapi.rs:530 |
| mes | `_doc_mes_inspections_id_get` | `/api/mes/inspections/{_id}` | openapi.rs:540 |
| mes | `_doc_mes_kanban_dashboard_id_get` | `/api/mes/kanban/dashboard/{_id}` | openapi.rs:550 |
| mes | `_doc_mes_kanban_equipment_status_id_get` | `/api/mes/kanban/equipment-status/{_id}` | openapi.rs:560 |
| mes | `_doc_mes_kanban_order_progress_id_get` | `/api/mes/kanban/order-progress/{_id}` | openapi.rs:570 |
| mes | `_doc_mes_kanban_quality_trend_id_get` | `/api/mes/kanban/quality-trend/{_id}` | openapi.rs:580 |
| mes | `_doc_mes_maintenances_id_get` | `/api/mes/maintenances/{_id}` | openapi.rs:590 |
| mes | `_doc_mes_schedules_gantt_id_get` | `/api/mes/schedules/gantt/{_id}` | openapi.rs:600 |
| mes | `_doc_mes_traceability_chain_id_get` | `/api/mes/traceability/chain/{_id}` | openapi.rs:610 |
| mes | `_doc_mes_traceability_quality_records_id_get` | `/api/mes/traceability/quality-records/{_id}` | openapi.rs:620 |
| mes | `_doc_production_orders_get` | `/production/orders` | openapi.rs:437 |
| mes | `_doc_production_orders_post` | `/production/orders` | openapi.rs:452 |
| mobile | `_doc_bf_api_mobile_inventory_id_get` | `/api/mobile/inventory/{id}` | openapi.rs:574 |
| mobile | `_doc_bf_api_mobile_schedule_events_id_delete` | `/api/mobile/schedule/events/{id}` | openapi.rs:584 |
| mobile | `_doc_bf_api_mobile_schedule_events_id_put` | `/api/mobile/schedule/events/{id}` | openapi.rs:594 |
| portal | `_doc_portal_announcements_pinned` | `/api/portal/announcements/pinned` | openapi.rs:122 |
| portal | `_doc_portal_announcements_pin` | `/api/portal/announcements/{id}/pin` | openapi.rs:130 |
| portal | `_doc_portal_graphql_audit_logs_get` | `/api/portal/graphql/audit-logs` | openapi.rs:179 |
| portal | `_doc_portal_graphql_cache_version_get` | `/api/portal/graphql/cache-version` | openapi.rs:189 |
| portal | `_doc_portal_graphql_events_get` | `/api/portal/graphql/events` | openapi.rs:199 |
| portal | `_doc_portal_graphql_ops_auto_approval_policy_get` | `/api/portal/graphql/ops/auto-approval-policy` | openapi.rs:209 |
| portal | `_doc_portal_graphql_ops_auto_approval_policy_put` | `/api/portal/graphql/ops/auto-approval-policy` | openapi.rs:449 |
| portal | `_doc_portal_graphql_ops_auto_approval_scan_post` | `/api/portal/graphql/ops/auto-approval/scan` | openapi.rs:369 |
| portal | `_doc_portal_graphql_ops_discovered_queries_get` | `/api/portal/graphql/ops/discovered-queries` | openapi.rs:219 |
| portal | `_doc_portal_graphql_ops_discovered_queries_hash_approve_post` | `/api/portal/graphql/ops/discovered-queries/{hash}/approve` | openapi.rs:379 |
| portal | `_doc_portal_graphql_ops_discovered_queries_hash_reject_post` | `/api/portal/graphql/ops/discovered-queries/{hash}/reject` | openapi.rs:389 |
| portal | `_doc_portal_graphql_ops_performance_analysis_get` | `/api/portal/graphql/ops/performance-analysis` | openapi.rs:229 |
| portal | `_doc_portal_graphql_ops_performance_tuning_get` | `/api/portal/graphql/ops/performance-tuning` | openapi.rs:239 |
| portal | `_doc_portal_graphql_ops_security_report_get` | `/api/portal/graphql/ops/security-report` | openapi.rs:249 |
| portal | `_doc_portal_graphql_ops_whitelist_health_get` | `/api/portal/graphql/ops/whitelist-health` | openapi.rs:259 |
| portal | `_doc_portal_graphql_security_blacklist_get` | `/api/portal/graphql/security/blacklist` | openapi.rs:269 |
| portal | `_doc_portal_graphql_security_blacklist_add_post` | `/api/portal/graphql/security/blacklist/add` | openapi.rs:399 |
| portal | `_doc_portal_graphql_security_blacklist_remove_post` | `/api/portal/graphql/security/blacklist/remove` | openapi.rs:409 |
| portal | `_doc_portal_graphql_security_config_get` | `/api/portal/graphql/security/config` | openapi.rs:279 |
| portal | `_doc_portal_graphql_security_config_put` | `/api/portal/graphql/security/config` | openapi.rs:459 |
| portal | `_doc_portal_graphql_security_data_change_audits_get` | `/api/portal/graphql/security/data-change-audits` | openapi.rs:289 |
| portal | `_doc_portal_graphql_security_events_get` | `/api/portal/graphql/security/events` | openapi.rs:299 |
| portal | `_doc_portal_graphql_security_field_access_audits_get` | `/api/portal/graphql/security/field-access-audits` | openapi.rs:309 |
| portal | `_doc_portal_graphql_security_field_permissions_delete` | `/api/portal/graphql/security/field-permissions` | openapi.rs:159 |
| portal | `_doc_portal_graphql_security_field_permissions_get` | `/api/portal/graphql/security/field-permissions` | openapi.rs:319 |
| portal | `_doc_portal_graphql_security_field_permissions_post` | `/api/portal/graphql/security/field-permissions` | openapi.rs:419 |
| portal | `_doc_portal_graphql_security_masking_rules_delete` | `/api/portal/graphql/security/masking-rules` | openapi.rs:169 |
| portal | `_doc_portal_graphql_security_masking_rules_get` | `/api/portal/graphql/security/masking-rules` | openapi.rs:329 |
| portal | `_doc_portal_graphql_security_masking_rules_post` | `/api/portal/graphql/security/masking-rules` | openapi.rs:429 |
| portal | `_doc_portal_graphql_security_stats_get` | `/api/portal/graphql/security/stats` | openapi.rs:339 |
| portal | `_doc_portal_graphql_subscription_stats_get` | `/api/portal/graphql/subscription-stats` | openapi.rs:349 |
| portal | `_doc_portal_graphql_whitelist_get` | `/api/portal/graphql/whitelist` | openapi.rs:359 |
| portal | `_doc_portal_graphql_whitelist_add_post` | `/api/portal/graphql/whitelist/add` | openapi.rs:439 |
| portal | `_doc_portal_monitoring_logs` | `/api/portal/monitoring/logs` | openapi.rs:149 |
| portal | `_doc_portal_navigation_pinned_reorder` | `/api/portal/navigation/pinned/reorder` | openapi.rs:141 |
| qms | `_doc_qms_quality_task_status` | `/api/qms/quality-tasks/{id}/status` | openapi.rs:266 |
| unified-core | `_doc_business_tools_permissions_check_post` | `/api/core/business-tools/permissions/check` | openapi.rs:868 |

### C. 真实 handler 空 security（380）

| 模块 | 函数 | 路径 | 文件:行 |
|---|---|---|---|
| ai | `feedback` | `/api/ai/qa/feedback` | qa.rs:854 |
| ai | `history` | `/api/ai/qa/history` | qa.rs:701 |
| ai | `（handler 函数名跨行，见文件）` | `/prompts/templates/{id}/favorite` | prompt_handlers.rs:588 |
| ai | `（handler 函数名跨行，见文件）` | `/prompts/templates/{id}/use` | prompt_handlers.rs:741 |
| ai | `batch_delete_history` | `/qa/history/batch-delete` | qa.rs:815 |
| ai | `（handler 函数名跨行，见文件）` | `/qa/history/{id}` | qa.rs:778 |
| communication | `list_contact_groups` | `/im/contact-groups` | im.rs:981 |
| communication | `get_contact` | `/im/contacts/{id}` | im.rs:1181 |
| communication | `list_geofences` | `/im/locations/geofences` | im_location.rs:502 |
| communication | `send_location_message` | `/im/locations/message` | im_location.rs:199 |
| communication | `update_message` | `/im/messages/{id}` | im.rs:795 |
| communication | `delete_message` | `/im/messages/{id}` | im.rs:839 |
| communication | `list_im_notifications` | `/im/notifications/{id}` | im.rs:930 |
| communication | `get_online_status` | `/im/online-status/{id}` | im.rs:520 |
| communication | `unified_search_pois` | `/im/pois/search` | im_location.rs:714 |
| communication | `list_project_groups` | `/im/project-groups` | im.rs:950 |
| communication | `create_project_group` | `/im/project-groups` | im.rs:964 |
| communication | `search_messages` | `/im/rooms/{id}/messages/search` | im.rs:1141 |
| communication | `mute_room` | `/im/rooms/{id}/mute` | im.rs:1026 |
| communication | `pin_message` | `/im/rooms/{id}/pin` | im.rs:1069 |
| communication | `mark_messages_read` | `/im/rooms/{id}/read` | im.rs:874 |
| finance | `home` | `/api/finance` | main.rs:275 |
| finance | `delete_link` | `/api/finance/api/core/settlement-center/links/{id}` | handlers.rs:556 |
| finance | `reconcile` | `/api/finance/api/core/settlement-center/reconciliations/{id}/reconcile` | handlers.rs:191 |
| finance | `create_budget` | `/api/finance/budgets` | operational.rs:842 |
| finance | `update_budget` | `/api/finance/budgets/{id}` | operational.rs:1010 |
| finance | `process_events` | `/api/finance/events/process` | event_routes.rs:161 |
| finance | `route_event` | `/api/finance/events/route` | event_routes.rs:137 |
| finance | `match_invoice_handler` | `/api/finance/finance-v55/invoice/match` | settlement_v55.rs:2449 |
| finance | `recognize_invoice_handler` | `/api/finance/finance-v55/invoice/recognize` | settlement_v55.rs:2273 |
| finance | `post_invoice_handler` | `/api/finance/finance-v55/invoice/{id}/post` | settlement_v55.rs:2418 |
| finance | `validate_invoice_handler` | `/api/finance/finance-v55/invoice/{id}/validate` | settlement_v55.rs:2384 |
| finance | `initiate_payment_handler` | `/api/finance/finance-v55/payment/initiate` | settlement_v55.rs:2509 |
| finance | `schedule_payment_handler` | `/api/finance/finance-v55/payment/schedule` | settlement_v55.rs:2647 |
| finance | `reverse_payment_handler` | `/api/finance/finance-v55/payment/{id}/reverse` | settlement_v55.rs:2581 |
| finance | `reconcile_batch_handler` | `/api/finance/finance-v55/reconcile/batch` | settlement_v55.rs:2031 |
| finance | `approve_match_handler` | `/api/finance/finance-v55/reconcile/match/{id}/approve` | settlement_v55.rs:2205 |
| finance | `dispute_match_handler` | `/api/finance/finance-v55/reconcile/match/{id}/dispute` | settlement_v55.rs:2233 |
| finance | `create_recon_rule_handler` | `/api/finance/finance-v55/reconcile/rules` | settlement_v55.rs:2152 |
| finance | `reconcile_single_handler` | `/api/finance/finance-v55/reconcile/single` | settlement_v55.rs:2080 |
| finance | `run_forecast_handler` | `/api/finance/finance-v58/forecast/run` | treasury_v58.rs:1487 |
| finance | `update_assumptions_handler` | `/api/finance/finance-v58/forecast/{id}/assumptions` | treasury_v58.rs:1621 |
| finance | `execute_action_handler` | `/api/finance/finance-v58/liquidity/action` | treasury_v58.rs:1729 |
| finance | `optimize_liquidity_handler` | `/api/finance/finance-v58/liquidity/optimize` | treasury_v58.rs:1678 |
| finance | `set_target_handler` | `/api/finance/finance-v58/liquidity/target/{id}` | treasury_v58.rs:1775 |
| finance | `create_pool_handler` | `/api/finance/finance-v58/pool` | treasury_v58.rs:1252 |
| finance | `allocate_funds_handler` | `/api/finance/finance-v58/pool/allocate` | treasury_v58.rs:1334 |
| finance | `consolidate_cash_handler` | `/api/finance/finance-v58/pool/consolidate` | treasury_v58.rs:1444 |
| finance | `transfer_handler` | `/api/finance/finance-v58/pool/transfer` | treasury_v58.rs:1358 |
| finance | `analyze_budget_handler` | `/api/finance/forecast-v53/budget/analyze` | forecast_v53.rs:1528 |
| finance | `retrain_model_handler` | `/api/finance/forecast-v53/cash-flow/retrain` | forecast_v53.rs:1450 |
| finance | `complete_session_handler` | `/api/finance/reconciliation/sessions/{session_id}/complete` | reconciliation.rs:281 |
| finance | `auto_match_handler` | `/api/finance/reconciliation/sessions/{session_id}/match` | reconciliation.rs:248 |
| finance | `start_saga` | `/api/finance/sagas/start` | event_routes.rs:213 |
| finance | `compensate_saga` | `/api/finance/sagas/{saga_id}/compensate` | event_routes.rs:242 |
| finance | `create_sales_invoice` | `/api/finance/sales-invoices` | sales_invoice.rs:516 |
| finance | `update_sales_invoice` | `/api/finance/sales-invoices/{id}` | sales_invoice.rs:597 |
| finance | `delete_sales_invoice` | `/api/finance/sales-invoices/{id}` | sales_invoice.rs:670 |
| finance | `handle_post_voucher` | `/finance/cqrs/commands/post-voucher/{id}` | cqrs_routes.rs:90 |
| finance | `handle_reverse_voucher` | `/finance/cqrs/commands/reverse-voucher/{id}` | cqrs_routes.rs:120 |
| finance | `rebuild_views` | `/finance/cqrs/views/rebuild` | cqrs_routes.rs:263 |
| finance | `replay_view` | `/finance/cqrs/views/replay/{view_name}` | cqrs_routes.rs:382 |
| lims | `（handler 函数名跨行，见文件）` | `/api/lims/health` | health.rs:14 |
| mes | `create_capacity` | `/capacities` | capacity.rs:321 |
| mes | `delete_capacity` | `/capacities/{id}` | capacity.rs:553 |
| scm | `scm_root` | `` | permission_contract_ratchet.rs:12 |
| unified-core | `update_feature_flag` | `` | feature_flag.rs:71 |
| unified-core | `list_categories` | `/api/core/flow/categories` | category.rs:110 |
| unified-core | `create_category` | `/api/core/flow/categories` | category.rs:240 |
| unified-core | `list_active_categories` | `/api/core/flow/categories/active` | category.rs:439 |
| unified-core | `sort_categories` | `/api/core/flow/categories/sort` | category.rs:574 |
| unified-core | `get_category_tree` | `/api/core/flow/categories/tree` | category.rs:512 |
| unified-core | `get_category` | `/api/core/flow/categories/{id}` | category.rs:193 |
| unified-core | `update_category` | `/api/core/flow/categories/{id}` | category.rs:310 |
| unified-core | `delete_category` | `/api/core/flow/categories/{id}` | category.rs:393 |
| unified-core | `get_category_workflows` | `/api/core/flow/categories/{id}/workflows` | category.rs:483 |
| unified-core | `list_delegates` | `/api/core/flow/delegates` | delegate.rs:118 |
| unified-core | `create_delegate` | `/api/core/flow/delegates` | delegate.rs:256 |
| unified-core | `get_active_delegate` | `/api/core/flow/delegates/active` | delegate.rs:591 |
| unified-core | `check_delegation` | `/api/core/flow/delegates/check/{workflowId}` | delegate.rs:727 |
| unified-core | `get_my_delegates` | `/api/core/flow/delegates/my` | delegate.rs:533 |
| unified-core | `get_my_attorneys` | `/api/core/flow/delegates/my/attorneys` | delegate.rs:562 |
| unified-core | `get_delegate` | `/api/core/flow/delegates/{id}` | delegate.rs:208 |
| unified-core | `update_delegate` | `/api/core/flow/delegates/{id}` | delegate.rs:321 |
| unified-core | `delete_delegate` | `/api/core/flow/delegates/{id}` | delegate.rs:387 |
| unified-core | `activate_delegate` | `/api/core/flow/delegates/{id}/activate` | delegate.rs:471 |
| unified-core | `deactivate_delegate` | `/api/core/flow/delegates/{id}/deactivate` | delegate.rs:502 |
| unified-core | `get_delegate_workflows` | `/api/core/flow/delegates/{id}/workflows` | delegate.rs:642 |
| unified-core | `get_efficiency_analysis` | `/api/core/flow/monitor/analysis/efficiency` | monitor.rs:736 |
| unified-core | `get_workflow_analysis` | `/api/core/flow/monitor/analysis/{id}` | monitor.rs:500 |
| unified-core | `get_bottleneck_analysis` | `/api/core/flow/monitor/analysis/{id}/bottlenecks` | monitor.rs:676 |
| unified-core | `get_node_statistics` | `/api/core/flow/monitor/analysis/{id}/nodes` | monitor.rs:633 |
| unified-core | `get_dashboard_data` | `/api/core/flow/monitor/dashboard` | monitor.rs:1604 |
| unified-core | `get_department_stats` | `/api/core/flow/monitor/departments` | monitor.rs:931 |
| unified-core | `list_monitor_instances` | `/api/core/flow/monitor/instances` | monitor.rs:231 |
| unified-core | `completed_instances` | `/api/core/flow/monitor/instances/completed` | monitor.rs:279 |
| unified-core | `rejected_instances` | `/api/core/flow/monitor/instances/rejected` | monitor.rs:304 |
| unified-core | `running_instances` | `/api/core/flow/monitor/instances/running` | monitor.rs:254 |
| unified-core | `suspended_instances` | `/api/core/flow/monitor/instances/suspended` | monitor.rs:329 |
| unified-core | `force_complete` | `/api/core/flow/monitor/instances/{id}/complete` | monitor.rs:2221 |
| unified-core | `skip_node` | `/api/core/flow/monitor/instances/{id}/skip` | monitor.rs:2134 |
| unified-core | `force_terminate` | `/api/core/flow/monitor/instances/{id}/terminate` | monitor.rs:2307 |
| unified-core | `list_logs` | `/api/core/flow/monitor/logs` | monitor.rs:981 |
| unified-core | `get_logs_by_instance` | `/api/core/flow/monitor/logs/instance/{id}` | monitor.rs:1137 |
| unified-core | `get_logs_by_node` | `/api/core/flow/monitor/logs/node/{workflow_id}/{node_id}` | monitor.rs:1319 |
| unified-core | `get_logs_by_user` | `/api/core/flow/monitor/logs/user/{id}` | monitor.rs:1414 |
| unified-core | `get_logs_by_workflow` | `/api/core/flow/monitor/logs/workflow/{id}` | monitor.rs:1227 |
| unified-core | `get_log` | `/api/core/flow/monitor/logs/{id}` | monitor.rs:1065 |
| unified-core | `get_performance_metrics` | `/api/core/flow/monitor/performance` | monitor.rs:1832 |
| unified-core | `get_realtime_stats` | `/api/core/flow/monitor/realtime` | monitor.rs:1506 |
| unified-core | `get_sla_compliance` | `/api/core/flow/monitor/sla` | monitor.rs:1961 |
| unified-core | `get_monitor_statistics` | `/api/core/flow/monitor/statistics` | monitor.rs:357 |
| unified-core | `get_trend_data` | `/api/core/flow/monitor/trends` | monitor.rs:836 |
| unified-core | `get_user_stats` | `/api/core/flow/monitor/users` | monitor.rs:890 |
| unified-core | `get_rules_by_node` | `/api/core/flow/rules/node/{workflowId}/{nodeId}` | rule.rs:515 |
| unified-core | `get_rules_by_type` | `/api/core/flow/rules/type` | rule.rs:566 |
| unified-core | `get_rules_by_workflow` | `/api/core/flow/rules/workflow/{workflowId}` | rule.rs:462 |
| unified-core | `activate_rule` | `/api/core/flow/rules/{id}/activate` | rule.rs:618 |
| unified-core | `deactivate_rule` | `/api/core/flow/rules/{id}/deactivate` | rule.rs:649 |
| unified-core | `set_global_variable` | `/api/core/flow/variables/global/{workflow_id}/{key}` | variable.rs:887 |
| unified-core | `list_instance_variables` | `/api/core/flow/variables/instance/{instance_id}` | variable.rs:316 |
| unified-core | `set_instance_variables_batch` | `/api/core/flow/variables/instance/{instance_id}` | variable.rs:479 |
| unified-core | `get_variables_by_scope` | `/api/core/flow/variables/instance/{instance_id}/scope/{scope}` | variable.rs:589 |
| unified-core | `get_instance_variable` | `/api/core/flow/variables/instance/{instance_id}/{key}` | variable.rs:379 |
| unified-core | `set_instance_variable` | `/api/core/flow/variables/instance/{instance_id}/{key}` | variable.rs:418 |
| unified-core | `delete_instance_variable` | `/api/core/flow/variables/instance/{instance_id}/{key}` | variable.rs:550 |
| unified-core | `get_variable_history` | `/api/core/flow/variables/instance/{instance_id}/{key}/history` | variable.rs:638 |
| unified-core | `list_task_variables` | `/api/core/flow/variables/task/{task_id}` | variable.rs:708 |
| unified-core | `set_task_variable` | `/api/core/flow/variables/task/{task_id}/{key}` | variable.rs:771 |
| unified-core | `（handler 函数名跨行，见文件）` | `/audit/access-logs` | handlers.rs:678 |
| unified-core | `（handler 函数名跨行，见文件）` | `/audit/access-logs/export` | handlers.rs:887 |
| unified-core | `get_access_log_stats` | `/audit/access-logs/stats` | handlers.rs:824 |
| unified-core | `get_access_log` | `/audit/access-logs/{id}` | handlers.rs:745 |
| unified-core | `（handler 函数名跨行，见文件）` | `/audit/operations` | handlers.rs:39 |
| unified-core | `get_operation_log_stats` | `/audit/operations/stats` | handlers.rs:282 |
| unified-core | `get_operation_log` | `/audit/operations/{id}` | handlers.rs:208 |
| unified-core | `（handler 函数名跨行，见文件）` | `/audit/permission-changes` | handlers.rs:386 |
| unified-core | `（handler 函数名跨行，见文件）` | `/audit/permission-changes/export` | handlers.rs:628 |
| unified-core | `get_permission_change_stats` | `/audit/permission-changes/stats` | handlers.rs:552 |
| unified-core | `get_permission_change` | `/audit/permission-changes/{id}` | handlers.rs:453 |
| unified-core | `get_dashboard_stats` | `/automation/dashboard` | mod.rs:1751 |
| unified-core | `get_designer_canvas` | `/automation/designer/canvas/{rule_id}` | mod.rs:1955 |
| unified-core | `save_designer_canvas` | `/automation/designer/canvas/{rule_id}` | mod.rs:2007 |
| unified-core | `sync_from_rule` | `/automation/designer/canvas/{rule_id}/sync-from-rule` | mod.rs:2154 |
| unified-core | `sync_to_rule` | `/automation/designer/canvas/{rule_id}/sync-to-rule` | mod.rs:2089 |
| unified-core | `validate_canvas` | `/automation/designer/canvas/{rule_id}/validate` | mod.rs:2071 |
| unified-core | `get_designer_resources` | `/automation/designer/schema` | mod.rs:1878 |
| unified-core | `health_check` | `/automation/health` | mod.rs:1865 |
| unified-core | `list_rules` | `/automation/rules` | mod.rs:220 |
| unified-core | `create_rule` | `/automation/rules` | mod.rs:391 |
| unified-core | `get_rule_by_code` | `/automation/rules/by-code/{code}` | mod.rs:345 |
| unified-core | `get_rule` | `/automation/rules/{id}` | mod.rs:299 |
| unified-core | `update_rule` | `/automation/rules/{id}` | mod.rs:456 |
| unified-core | `delete_rule` | `/automation/rules/{id}` | mod.rs:536 |
| unified-core | `disable_rule` | `/automation/rules/{id}/disable` | mod.rs:613 |
| unified-core | `duplicate_rule` | `/automation/rules/{id}/duplicate` | mod.rs:686 |
| unified-core | `enable_rule` | `/automation/rules/{id}/enable` | mod.rs:595 |
| unified-core | `trigger_rule` | `/automation/rules/{id}/trigger` | mod.rs:750 |
| unified-core | `list_runs` | `/automation/runs` | mod.rs:833 |
| unified-core | `purge_runs` | `/automation/runs/purge` | mod.rs:1230 |
| unified-core | `get_run` | `/automation/runs/{id}` | mod.rs:915 |
| unified-core | `cancel_run` | `/automation/runs/{id}/cancel` | mod.rs:1033 |
| unified-core | `get_run_logs` | `/automation/runs/{id}/logs` | mod.rs:1144 |
| unified-core | `get_run_log_by_id` | `/automation/runs/{id}/logs/{log_id}` | mod.rs:1204 |
| unified-core | `retry_run` | `/automation/runs/{id}/retry` | mod.rs:963 |
| unified-core | `get_run_steps` | `/automation/runs/{id}/steps` | mod.rs:1097 |
| unified-core | `list_variables` | `/automation/variables` | mod.rs:1279 |
| unified-core | `create_variable` | `/automation/variables` | mod.rs:1421 |
| unified-core | `bulk_import_variables` | `/automation/variables/bulk-import` | mod.rs:1679 |
| unified-core | `get_variable` | `/automation/variables/{key}` | mod.rs:1369 |
| unified-core | `update_variable` | `/automation/variables/{key}` | mod.rs:1490 |
| unified-core | `delete_variable` | `/automation/variables/{key}` | mod.rs:1567 |
| unified-core | `reveal_variable` | `/automation/variables/{key}/reveal` | mod.rs:1630 |
| unified-core | `list_comments` | `/comments` | handlers.rs:36 |
| unified-core | `create_comment` | `/comments` | handlers.rs:107 |
| unified-core | `update_comment` | `/comments/{id}` | handlers.rs:187 |
| unified-core | `delete_comment` | `/comments/{id}` | handlers.rs:274 |
| unified-core | `list_favorites` | `/favorites` | handlers.rs:347 |
| unified-core | `add_favorite` | `/favorites` | handlers.rs:413 |
| unified-core | `check_favorite` | `/favorites/check` | handlers.rs:584 |
| unified-core | `remove_favorite` | `/favorites/{id}` | handlers.rs:516 |
| unified-core | `download_file` | `/file/download/{id}` | download.rs:42 |
| unified-core | `list_files` | `/file/files` | manage.rs:68 |
| unified-core | `export_files` | `/file/files/export` | manage.rs:1326 |
| unified-core | `search_files` | `/file/files/search` | manage.rs:1351 |
| unified-core | `get_shared_files` | `/file/files/shared` | manage.rs:1273 |
| unified-core | `get_file` | `/file/files/{id}` | manage.rs:265 |
| unified-core | `update_file` | `/file/files/{id}` | manage.rs:420 |
| unified-core | `delete_file` | `/file/files/{id}` | manage.rs:623 |
| unified-core | `copy_file` | `/file/files/{id}/copy` | manage.rs:984 |
| unified-core | `move_file` | `/file/files/{id}/move` | manage.rs:801 |
| unified-core | `set_file_permissions` | `/file/files/{id}/permissions` | manage.rs:1214 |
| unified-core | `get_file_permissions` | `/file/files/{id}/permissions` | manage.rs:1244 |
| unified-core | `preview_file` | `/file/preview/{id}` | download.rs:225 |
| unified-core | `get_file_stats` | `/file/stats` | manage.rs:1298 |
| unified-core | `get_thumbnail` | `/file/thumbnail/{id}` | download.rs:408 |
| unified-core | `thumbnail_compat` | `/file/thumbnail/{id}/{size}` | download.rs:615 |
| unified-core | `upload_file` | `/file/upload` | upload.rs:33 |
| unified-core | `upload_multiple` | `/file/upload/multiple` | upload.rs:270 |
| unified-core | `batch_update_rules` | `/flow/rules/batch-update` | rule.rs:680 |
| unified-core | `get_global_variables` | `/flow/variables/global/{workflow_id}` | variable.rs:824 |
| unified-core | `refresh_governance` | `/governance/refresh` | handlers.rs:4806 |
| unified-core | `get_governance_trends` | `/governance/trends` | handlers.rs:4752 |
| unified-core | `list_access_logs` | `/iam/access-logs` | access_log.rs:169 |
| unified-core | `create_access_log` | `/iam/access-logs` | access_log.rs:396 |
| unified-core | `get_user_access_logs` | `/iam/access-logs/user/{user_id}` | access_log.rs:271 |
| unified-core | `get_password_policy` | `/iam/auth/password-policy` | auth.rs:2157 |
| unified-core | `get_security_settings` | `/iam/auth/security-settings` | auth.rs:2182 |
| unified-core | `list_sessions` | `/iam/auth/sessions` | auth.rs:1785 |
| unified-core | `revoke_all_sessions` | `/iam/auth/sessions/revoke-all` | auth.rs:2054 |
| unified-core | `delete_session` | `/iam/auth/sessions/{id}` | auth.rs:1938 |
| unified-core | `health` | `/iam/health` | permission.rs:259 |
| unified-core | `create_permission` | `/iam/permissions` | permission.rs:240 |
| unified-core | `check_resource_permission` | `/iam/permissions/check-resource` | permission_verify.rs:248 |
| unified-core | `get_permission_metadata` | `/iam/permissions/metadata` | permission_metadata.rs:27 |
| unified-core | `update_permission` | `/iam/permissions/{id}` | permission.rs:187 |
| unified-core | `delete_permission` | `/iam/permissions/{id}` | permission.rs:213 |
| unified-core | `create_position` | `/iam/positions` | position.rs:94 |
| unified-core | `get_position` | `/iam/positions/{id}` | position.rs:161 |
| unified-core | `update_position` | `/iam/positions/{id}` | position.rs:229 |
| unified-core | `delete_position` | `/iam/positions/{id}` | position.rs:335 |
| unified-core | `get_position_users` | `/iam/positions/{position_id}/users` | user_position.rs:325 |
| unified-core | `create_role` | `/iam/roles` | role.rs:184 |
| unified-core | `update_role` | `/iam/roles/{id}` | role.rs:469 |
| unified-core | `delete_role` | `/iam/roles/{id}` | role.rs:714 |
| unified-core | `get_role_permissions` | `/iam/roles/{id}/permissions` | role.rs:882 |
| unified-core | `add_role_permission` | `/iam/roles/{id}/permissions` | role.rs:964 |
| unified-core | `remove_role_permission` | `/iam/roles/{id}/permissions/{permission_id}` | role.rs:1106 |
| unified-core | `get_user_permissions` | `/iam/user-permissions/{user_id}` | user_permission.rs:34 |
| unified-core | `update_user_permissions` | `/iam/user-permissions/{user_id}` | user_permission.rs:187 |
| unified-core | `batch_delete_users` | `/iam/users/batch-delete` | batch.rs:185 |
| unified-core | `batch_assign_positions` | `/iam/users/batch-positions` | user_position.rs:189 |
| unified-core | `batch_update_users` | `/iam/users/batch-update` | batch.rs:325 |
| unified-core | `check_email_availability` | `/iam/users/check-email` | validation.rs:29 |
| unified-core | `check_username_availability` | `/iam/users/check-username` | validation.rs:132 |
| unified-core | `get_current_user` | `/iam/users/me` | profile.rs:193 |
| unified-core | `update_current_user` | `/iam/users/me` | profile_ext.rs:207 |
| unified-core | `update_my_avatar` | `/iam/users/me/avatar` | profile_ext.rs:616 |
| unified-core | `change_my_password` | `/iam/users/me/password` | profile_ext.rs:412 |
| unified-core | `get_my_permissions` | `/iam/users/me/permissions` | permission_verify.rs:414 |
| unified-core | `check_my_permission` | `/iam/users/me/permissions/check` | profile_ext.rs:156 |
| unified-core | `get_preferences` | `/iam/users/me/preferences` | profile.rs:20 |
| unified-core | `update_preferences` | `/iam/users/me/preferences` | profile.rs:103 |
| unified-core | `get_user` | `/iam/users/{id}` | crud.rs:587 |
| unified-core | `update_user` | `/iam/users/{id}` | crud.rs:755 |
| unified-core | `delete_user` | `/iam/users/{id}` | crud.rs:963 |
| unified-core | `disable_user` | `/iam/users/{id}/disable` | status.rs:18 |
| unified-core | `enable_user` | `/iam/users/{id}/enable` | status.rs:152 |
| unified-core | `change_password` | `/iam/users/{id}/password` | status.rs:286 |
| unified-core | `get_effective_permissions` | `/iam/users/{user_id}/effective-permissions` | batch.rs:31 |
| unified-core | `get_login_history` | `/iam/users/{user_id}/login-history` | access_log.rs:42 |
| unified-core | `get_user_positions` | `/iam/users/{user_id}/positions` | user_position.rs:43 |
| unified-core | `assign_position` | `/iam/users/{user_id}/positions` | user_position.rs:103 |
| unified-core | `unassign_position` | `/iam/users/{user_id}/positions/{position_id}` | user_position.rs:254 |
| unified-core | `get_user_roles` | `/iam/users/{user_id}/roles` | roles.rs:323 |
| unified-core | `assign_user_role` | `/iam/users/{user_id}/roles/{role_id}` | roles.rs:479 |
| unified-core | `remove_user_role` | `/iam/users/{user_id}/roles/{role_id}` | roles.rs:679 |
| unified-core | `collect_tenant_usage` | `/internal/usage/collect` | handlers.rs:4825 |
| unified-core | `create_approval_handler` | `/mdm/approvals` | handlers.rs:2098 |
| unified-core | `list_approval_history_handler` | `/mdm/approvals/history/{master_data_id}` | handlers.rs:2249 |
| unified-core | `list_pending_approvals_handler` | `/mdm/approvals/pending` | handlers.rs:2211 |
| unified-core | `review_approval_handler` | `/mdm/approvals/{approval_id}/review` | handlers.rs:2148 |
| unified-core | `list_duplicates_handler` | `/mdm/quality/duplicates` | handlers.rs:1874 |
| unified-core | `get_quality_report_handler` | `/mdm/quality/report` | handlers.rs:1834 |
| unified-core | `list_stale_handler` | `/mdm/quality/stale` | handlers.rs:1909 |
| unified-core | `list_reconciliation_logs_handler` | `/mdm/reconciliation/logs` | handlers.rs:1983 |
| unified-core | `resolve_reconciliation_issue_handler` | `/mdm/reconciliation/logs/{issue_id}/resolve` | handlers.rs:2024 |
| unified-core | `run_reconciliation_handler` | `/mdm/reconciliation/run` | handlers.rs:1948 |
| unified-core | `list_refs_handler` | `/mdm/refs` | handlers.rs:1677 |
| unified-core | `get_ref_by_code_handler` | `/mdm/refs/by-code/{domain}/{code}` | handlers.rs:1628 |
| unified-core | `get_overall_stats_handler` | `/mdm/refs/stats` | handlers.rs:1762 |
| unified-core | `get_sync_status_handler` | `/mdm/refs/sync-status` | handlers.rs:1797 |
| unified-core | `get_ref_handler` | `/mdm/refs/{master_data_id}` | handlers.rs:1580 |
| unified-core | `list_changes_handler` | `/mdm/refs/{master_data_id}/changes` | handlers.rs:1725 |
| unified-core | `（handler 函数名跨行，见文件）` | `/menu/groups` | handlers.rs:49 |
| unified-core | `create_group` | `/menu/groups` | handlers.rs:209 |
| unified-core | `get_group` | `/menu/groups/{id}` | handlers.rs:148 |
| unified-core | `update_group` | `/menu/groups/{id}` | handlers.rs:281 |
| unified-core | `delete_group` | `/menu/groups/{id}` | handlers.rs:416 |
| unified-core | `（handler 函数名跨行，见文件）` | `/menu/menus` | handlers.rs:477 |
| unified-core | `create_menu` | `/menu/menus` | handlers.rs:656 |
| unified-core | `get_menu` | `/menu/menus/{id}` | handlers.rs:588 |
| unified-core | `update_menu` | `/menu/menus/{id}` | handlers.rs:740 |
| unified-core | `delete_menu` | `/menu/menus/{id}` | handlers.rs:891 |
| unified-core | `my_menu_tree` | `/menus` | handlers.rs:1087 |
| unified-core | `list_plans` | `/subscriptions/plans` | subscription.rs:27 |
| unified-core | `list_api_keys` | `/system/api-keys` | api_keys.rs:73 |
| unified-core | `create_api_key` | `/system/api-keys` | api_keys.rs:154 |
| unified-core | `delete_api_key` | `/system/api-keys/{id}` | api_keys.rs:256 |
| unified-core | `get_api_key` | `/system/api-keys/{id}` | api_keys.rs:319 |
| unified-core | `update_api_key` | `/system/api-keys/{id}` | api_keys.rs:406 |
| unified-core | `（handler 函数名跨行，见文件）` | `/system/audit-logs` | mod.rs:81 |
| unified-core | `（handler 函数名跨行，见文件）` | `/system/audit-logs/export` | mod.rs:240 |
| unified-core | `get_audit_stats` | `/system/audit-logs/stats` | mod.rs:337 |
| unified-core | `get_audit_log` | `/system/audit-logs/{id}` | mod.rs:191 |
| unified-core | `list_feature_flags` | `/system/feature-flags` | feature_flag.rs:24 |
| unified-core | `get_feature_flag` | `/system/feature-flags/{key}` | feature_flag.rs:44 |
| unified-core | `refresh_feature_flag` | `/system/feature-flags/{key}/refresh` | feature_flag.rs:110 |
| unified-core | `get_smtp_config` | `/system/settings/smtp` | smtp.rs:71 |
| unified-core | `update_smtp_config` | `/system/settings/smtp` | smtp.rs:150 |
| unified-core | `test_smtp_config` | `/system/settings/smtp/test` | smtp.rs:252 |
| unified-core | `get_tenant_by_code` | `/tenant/by-code/{code}` | handlers.rs:235 |
| unified-core | `get_current_tenant_context` | `/tenant/context` | handlers.rs:1951 |
| unified-core | `create_tenant` | `/tenant/create` | handlers.rs:279 |
| unified-core | `list_tenants` | `/tenant/list` | handlers.rs:31 |
| unified-core | `get_my_tenants` | `/tenant/my` | handlers.rs:2029 |
| unified-core | `onboard_tenant` | `/tenant/onboard` | handlers.rs:613 |
| unified-core | `get_tenant_by_slug` | `/tenant/slug/{slug}` | handlers.rs:2219 |
| unified-core | `switch_tenant` | `/tenant/switch` | handlers.rs:2100 |
| unified-core | `list_tenant_modules` | `/tenant/tenants/{id}/modules` | handlers.rs:1046 |
| unified-core | `get_tenant_quota` | `/tenant/tenants/{id}/quota` | handlers.rs:946 |
| unified-core | `activate_module` | `/tenant/tenants/{tenant_id}/modules/{module_code}/activate` | handlers.rs:1092 |
| unified-core | `deactivate_module` | `/tenant/tenants/{tenant_id}/modules/{module_code}/deactivate` | handlers.rs:1167 |
| unified-core | `get_tenant` | `/tenant/{id}` | handlers.rs:191 |
| unified-core | `update_tenant` | `/tenant/{id}` | handlers.rs:741 |
| unified-core | `delete_tenant` | `/tenant/{id}` | handlers.rs:1240 |
| unified-core | `activate_tenant` | `/tenant/{id}/activate` | handlers.rs:843 |
| unified-core | `get_tenant_activity` | `/tenant/{id}/analytics/activity` | handlers.rs:4541 |
| unified-core | `get_tenant_api_usage` | `/tenant/{id}/analytics/api-usage` | handlers.rs:4478 |
| unified-core | `get_tenant_analytics_overview` | `/tenant/{id}/analytics/overview` | handlers.rs:4338 |
| unified-core | `get_tenant_real_time` | `/tenant/{id}/analytics/real-time` | handlers.rs:4693 |
| unified-core | `get_tenant_top_endpoints` | `/tenant/{id}/analytics/top-endpoints` | handlers.rs:4591 |
| unified-core | `get_tenant_usage` | `/tenant/{id}/analytics/usage` | handlers.rs:4419 |
| unified-core | `get_tenant_user_stats` | `/tenant/{id}/analytics/user-stats` | handlers.rs:4641 |
| unified-core | `get_billing_info` | `/tenant/{id}/billing` | handlers.rs:1870 |
| unified-core | `add_tenant_card` | `/tenant/{id}/billing/card` | handlers.rs:4223 |
| unified-core | `remove_tenant_card` | `/tenant/{id}/billing/card` | handlers.rs:4267 |
| unified-core | `get_tenant_invoice` | `/tenant/{id}/billing/invoices/{invoice_id}` | handlers.rs:4296 |
| unified-core | `pay_tenant_invoice` | `/tenant/{id}/billing/invoices/{invoice_id}/pay` | handlers.rs:4316 |
| unified-core | `update_tenant_plan` | `/tenant/{id}/billing/plan` | handlers.rs:4154 |
| unified-core | `get_tenant_subscription` | `/tenant/{id}/billing/subscription` | handlers.rs:4120 |
| unified-core | `cancel_tenant_subscription` | `/tenant/{id}/billing/subscription/cancel` | handlers.rs:4189 |
| unified-core | `get_tenant_branding` | `/tenant/{id}/branding` | handlers.rs:2409 |
| unified-core | `update_tenant_branding` | `/tenant/{id}/branding` | handlers.rs:2435 |
| unified-core | `get_tenant_domains` | `/tenant/{id}/domains` | handlers.rs:2731 |
| unified-core | `add_tenant_domain` | `/tenant/{id}/domains` | handlers.rs:2760 |
| unified-core | `remove_tenant_domain` | `/tenant/{id}/domains/{domain}` | handlers.rs:2811 |
| unified-core | `get_tenant_email_config` | `/tenant/{id}/email-config` | handlers.rs:2847 |
| unified-core | `update_tenant_email_config` | `/tenant/{id}/email-config` | handlers.rs:2873 |
| unified-core | `get_tenant_features` | `/tenant/{id}/features` | handlers.rs:2555 |
| unified-core | `update_tenant_features` | `/tenant/{id}/features` | handlers.rs:2584 |
| unified-core | `disable_tenant_feature` | `/tenant/{id}/features/{feature}/disable` | handlers.rs:2660 |
| unified-core | `enable_tenant_feature` | `/tenant/{id}/features/{feature}/enable` | handlers.rs:2633 |
| unified-core | `list_tenant_integrations` | `/tenant/{id}/integrations` | handlers.rs:2986 |
| unified-core | `create_tenant_integration` | `/tenant/{id}/integrations` | handlers.rs:3015 |
| unified-core | `update_tenant_integration` | `/tenant/{id}/integrations/{integration_id}` | handlers.rs:3077 |
| unified-core | `delete_tenant_integration` | `/tenant/{id}/integrations/{integration_id}` | handlers.rs:3139 |
| unified-core | `get_invoices` | `/tenant/{id}/invoices` | handlers.rs:1930 |
| unified-core | `get_tenant_security` | `/tenant/{id}/security` | handlers.rs:3400 |
| unified-core | `update_tenant_security` | `/tenant/{id}/security` | handlers.rs:3426 |
| unified-core | `list_tenant_api_keys` | `/tenant/{id}/security/api-keys` | handlers.rs:3595 |
| unified-core | `delete_tenant_api_key` | `/tenant/{id}/security/api-keys/{key_id}` | handlers.rs:3723 |
| unified-core | `list_tenant_audit_logs` | `/tenant/{id}/security/audit-logs` | handlers.rs:3763 |
| unified-core | `export_tenant_audit_logs` | `/tenant/{id}/security/audit-logs/export` | handlers.rs:3792 |
| unified-core | `get_tenant_audit_log` | `/tenant/{id}/security/audit-logs/{log_id}` | handlers.rs:3826 |
| unified-core | `disable_tenant_2fa` | `/tenant/{id}/security/disable-2fa` | handlers.rs:3556 |
| unified-core | `enable_tenant_2fa` | `/tenant/{id}/security/enable-2fa` | handlers.rs:3517 |
| unified-core | `generate_tenant_api_key` | `/tenant/{id}/security/generate-api-key` | handlers.rs:3624 |
| unified-core | `add_tenant_ip_whitelist` | `/tenant/{id}/security/ip-whitelist` | handlers.rs:3990 |
| unified-core | `remove_tenant_ip_whitelist` | `/tenant/{id}/security/ip-whitelist/{ip_id}` | handlers.rs:4040 |
| unified-core | `get_tenant_password_policy` | `/tenant/{id}/security/password-policy` | handlers.rs:3453 |
| unified-core | `update_tenant_password_policy` | `/tenant/{id}/security/password-policy` | handlers.rs:3479 |
| unified-core | `rotate_tenant_api_key` | `/tenant/{id}/security/rotate-api-key/{key_id}` | handlers.rs:3673 |
| unified-core | `list_tenant_sessions` | `/tenant/{id}/security/sessions` | handlers.rs:3861 |
| unified-core | `revoke_all_tenant_sessions` | `/tenant/{id}/security/sessions/revoke-all` | handlers.rs:3890 |
| unified-core | `revoke_tenant_session` | `/tenant/{id}/security/sessions/{session_id}/revoke` | handlers.rs:3935 |
| unified-core | `get_tenant_settings` | `/tenant/{id}/settings` | handlers.rs:2348 |
| unified-core | `update_tenant_settings` | `/tenant/{id}/settings` | handlers.rs:2374 |
| unified-core | `get_tenant_stats` | `/tenant/{id}/stats` | handlers.rs:1671 |
| unified-core | `suspend_tenant` | `/tenant/{id}/suspend` | handlers.rs:894 |
| unified-core | `get_usage_metrics` | `/tenant/{id}/usage` | handlers.rs:1777 |
| unified-core | `get_tenant_users` | `/tenant/{id}/users` | handlers.rs:1285 |
| unified-core | `invite_member` | `/tenant/{id}/users/invite` | handlers.rs:1478 |
| unified-core | `remove_member` | `/tenant/{id}/users/{user_id}` | handlers.rs:1558 |
| unified-core | `update_member_role` | `/tenant/{id}/users/{user_id}/role` | handlers.rs:1611 |
| unified-core | `list_tenant_webhooks` | `/tenant/{id}/webhooks` | handlers.rs:3187 |
| unified-core | `create_tenant_webhook` | `/tenant/{id}/webhooks` | handlers.rs:3216 |
| unified-core | `update_tenant_webhook` | `/tenant/{id}/webhooks/{webhook_id}` | handlers.rs:3266 |
| unified-core | `delete_tenant_webhook` | `/tenant/{id}/webhooks/{webhook_id}` | handlers.rs:3316 |
| unified-core | `test_tenant_webhook` | `/tenant/{id}/webhooks/{webhook_id}/test` | handlers.rs:3352 |

## 6. C 类首批收口记录（2026-12-07，main `0e61257aa`）

> 基线口径订正：ratchet 基线 489（旧文 484/593 为过期值）。本批只改 `svc/*/src/**/openapi.rs` 占位声明的 security，不改运行时鉴权；所补权限码均在 `database/migrations` 种子字典内核对在典，漂移码（如 `core:read/write`、两段式 `mobile:write`、`gis:read`）不沿用。
> 结果：空占位 **489 → 474**（补码 15，挂起 5）；四个改动 crate `cargo check` 通过。
> 闭环：分支 `chore/openapi-security-c1-small-modules-20261207`，**PR #261 已 MERGED**（mergeCommit `ead64d18`，并入 main），main ratchet 基线 474 / updated 2026-12-07。
> 环境注记：本机 3 个死 SMB 挂载（ACASIS×2、/Volumes/TC，`filesrv`（文件服务））致 `lsof` 不可中断卡死，`mobile-contract-smoke`（MCS）钩子端口预检无法运行；本批按 `LEFTHOOK_EXCLUDE` 单钩排除，其余 pre-commit 全量通过，未放宽任何基线阈值/白名单。挂载恢复后需补跑 mobile 契约 smoke。

### 6.1 已补码（15）

| 模块 | Method | 路径 | 补入权限码 | 种子 |
|---|---|---|---|---|
| qms | PUT | `/api/qms/quality-tasks/{id}/status` | `qms:quality_task:write` | ✓ |
| gis | GET | `/geodata` | `gis:geodata:read` | ✓ |
| gis | GET | `/geodata/{id}` | `gis:geodata:read` | ✓ |
| gis | GET | `/geodata/{id}/features` | `gis:geodata:read` | ✓ |
| gis | GET | `/maps/{id}/layers` | `gis:map:read` | ✓ |
| mobile | GET | `/api/mobile/inventory/{id}` | `mobile:inventory:read` | ✓ |
| integration | GET | `/external-erp/export/mappings` | `integration:mapping:read` | ✓ |
| integration | GET | `/external-erp/export/sync-logs` | `integration:sync:read` | ✓ |
| integration | GET | `/external-erp/sync-logs/{log_id}` | `integration:sync:read` | ✓ |
| integration | POST | `/external-erp/sync/{log_id}/cancel` | `integration:sync:update` | ✓ |
| hrm | GET | `/api/hrm/roles` | `hrm:role:read` | ✓ |
| hrm | POST | `/api/hrm/roles` | `hrm:role:create` | ✓ |
| hrm | GET | `/api/hrm/roles/{id}` | `hrm:role:read` | ✓ |
| hrm | PUT | `/api/hrm/roles/{id}` | `hrm:role:update` | ✓ |
| hrm | DELETE | `/api/hrm/roles/{id}` | `hrm:role:delete` | ✓ |

### 6.2 挂起（5，未补码，待口径拍板）

| 模块 | Method | 路径 | 挂起原因 |
|---|---|---|---|
| crm | GET | `/api/crm/plugins/info` | 插件元信息端点，handler 无 claims/权限门；种子无 `crm:plugin:*` 合法码 |
| crm | GET | `/api/crm/plugins/health` | 健康检查端点，无 claims/权限门；种子无 `crm:plugin:*` 合法码 |
| gis | POST | `/devices/{device_code}/report` | public 设备双通道认证（`X-Device-Token` 或 JWT），非用户 scope 门；补用户权限码语义不符，应走豁免登记口径 |
| mobile | PUT | `/api/mobile/schedule/events/{id}` | 日程写操作；种子无 `mobile:calendar:write`，既有注解用漂移码 `mobile:write`，不沿用 |
| mobile | DELETE | `/api/mobile/schedule/events/{id}` | 同上，种子无对应日程写门码 |

### 6.3 待办

- 挂起 5 条：plugin 元信息/健康端点与 public 设备上报入口需单独定豁免口径（参照 IAM `/iam/auth/verify` 豁免先例）；mobile 日程写门码待种子补齐或口径确认后再回填。
- 后续批次：finance 56、portal 35、mes 21、communication 20、erp 9 及 unified-core 320 按域推进，逐端点核运行时门 + 种子码。

---

## 7. finance 56 收口（2026-12-07，已落地待提交）

> 权威口径：`svc/finance/src/modules/scopes.rs` 的 `WRITE_SCOPES` 前缀→资源域映射；码名以 `core_permissions` 种子字典为准，不自造。分支 `chore/openapi-security-finance-20261207`，基于 `origin/main` `9ca022d1f`。基线 456→**404**，finance 56→**4**。

### 7.1 补码 52 条（handler 37 + 别名 15，码均在种子典）

| 权限码 | 条数 | 说明 |
|---|---|---|
| `finance:treasury:write` | 10 | v58 资金池/调拨/合并/预测/流动性写 9 + 别名 `v58/forecast/scenario` 1 |
| `finance:treasury:read` | 1 | 别名 `v58/forecast/scenarios` |
| `finance:settlement:write` | 13 | center 2 + v55 11（整模块 `/finance-v55` 归 settlement 域） |
| `finance:settlement:approve` | 1 | v55 `match/{id}/approve` |
| `finance:settlement:read` | 1 | 别名 `v55/payments` |
| `finance:event:write` | 4 | 事件路由/处理、Saga 启动/补偿 |
| `finance:sales_invoice:write` | 3 | 销售发票增改删（种子仅 read/write） |
| `finance:reconciliation:write` | 2 | 对账匹配/完成 |
| `finance:voucher:update` | 2 | CQRS 凭证过账/冲销 |
| `finance:budget:write` | 2 | operational 预算增/改（权威块 budget 仅 read/write，create/update 细码已废弃，统一归 write，对齐 route 层门与 2301 行注释） |
| `finance:budget:read` | 5 | analyze 1 + 别名 forecasting alerts/ack/resolve 3 + v53 anomalies 1 |
| `finance:decision:create` / `:read` | 1 / 3 | v60 建场景 1；compare/active/scenarios 读 3 |
| `finance:risk:write` / `:read` | 1 / 1 | v59 stress scenario 写 / scenarios 读 |
| `finance:report:create` | 1 | 别名 v57 anomaly/detect（同族 analysis/forecast 生成端点） |
| `finance:audit:write` | 1 | 别名 audit-v52 alerts acknowledge（写门） |

### 7.2 挂起 4 条（无业务权限码对齐，不造码）

| 文件 | Method | 路径 | 原因 |
|---|---|---|---|
| cqrs_routes | POST | `/finance/cqrs/views/rebuild` | 视图重建运维操作，无业务域码 |
| cqrs_routes | POST | `/finance/cqrs/views/replay/{view_name}` | 视图重放运维操作，无业务域码 |
| forecast_v53 | POST | `/forecast-v53/cash-flow/retrain` | 模型重训运维操作，无业务域码 |
| main.rs | GET | `/api/finance` | 根路径文档占位，无资源域 |

### 7.3 别名复核结论（15 条 `_doc_` 影子，openapi.rs）

- 15 条**全部存活**（route 表均可定位挂载，无幻影）；与真实 handler 共用实现，handler 本身多无 `#[utoipa::path]` 注解。
- 定码依据：模块层 `require_permission` 中间件门 + 同族既有注解码惯例 + 种子在典 + 动作语义；漂移码（`finance:read/write/admin`、两段式）不沿用。
- 别名→真实 handler 映射见 `/tmp/apply_alias.py`；handler 簇映射见 `/tmp/apply_finance.py`。

### 7.4 spec 快照处置（重要坑位）

- **本批不重生成 `docs/api/openapi.json`**：release 重跑 `openapi-gen` 后，生成器对已有 method 以 base 为准、不覆盖 security；且本轮重跑会把 main 上 core/audit、core/iam、core/mdm 域 **50 条既有细码清空（回归）**。已 `git checkout origin/main -- docs/api/openapi.json` 回退，spec diff 为空，空占位 904 与 main 一致。
- 门禁口径：棘轮 `check-openapi-security-ratchet.py` 只数源码 `.rs` 内 NEEDLE 纯文本，不校验 spec json security 值；本批仅提交 10 个 finance `.rs` + `ratchet.json`。
- 遗留：finance 已补细码的端点在 main spec 快照中 security 仍为空，属 spec 同步债，待统一的 spec security 回填批次处理。

### 7.5 校验记录

- `cargo check -p topems-finance` 通过；`cargo fmt --check -p topems-finance` 通过。
- 棘轮 `--check`：229/229 持平 PASS，finance=4（rebase 到最新 main 后基线 281→229；旧 base 456→404 口径已随 rebase 废弃）。
- 远端：分支 `chore/openapi-security-finance-20261207`，PR #287（base main），commit `bdee96958`，11 文件 +55/-55。CI 在 runner 排队（queued），本地门禁全绿待远端结论。
- `audit_permission_consistency.py --gate`（perm-3way）PASS：本批码均在 FE generated 权威块（≡迁移最终态）。首轮误补 `budget:create/update`，二者已被 drop 迁移废弃、权威块不存在，门禁 FAIL；已改为现存 `budget:write`（对齐 route 层门与模块注释）。
- finance DB 集成测试本地 abort 于 `__sqlx_dsn_guard_entry`（无测试库 DSN，环境前置缺失，非本批回归），留 CI 跑。
- 隔离：rebase 前在途 FormBuilder.tsx + qa-playbook 4 文件暂存于 `stash@{0}`（`wip-rebase-finance-20261207`，pop 时与 main 新版 06-清理与归档.md 冲突，已回退 HEAD、stash 完整保留待原会话处理）；`stash@{1}` 为 `wip-finance-frontend-qa-ledger-20261207`；未跟踪备忘 md 不入库。
- 提交钩子：`openapi-gate`、`route-annotation-gate` 等全绿；`mobile-contract-smoke` 因本机 lsof 跟随死 SMB 挂载卡死，按 C 首批先例单钩排除（`LEFTHOOK_EXCLUDE=mobile-contract-smoke`），其余钩子全量跑。

## 8. portal 35 盘点草稿（2026-12-07，只读备料，未落地）

> 下一批。finance PR #287 未合并前不从 finance 分支叠 portal 改动；落地需从最新 main 切独立分支。

### 8.1 形态与存活
- 35 条空占位全在 `svc/portal/src/openapi.rs`，全部为 `_doc_portal_*` 影子别名；paths(...) 前 57 个为真实 handler。
- 存活复核：**35 条全部 LIVE，无幻影**。
  - 4 条个人自助端点（相对路径 + `/api/portal` 前缀 nest）：`GET /announcements/pinned`、`POST /announcements/{id}/pin`、`PUT /navigation/pinned/reorder`、`GET /monitoring/logs`；handler 在 announcements.rs / navigation.rs / monitoring.rs。
  - 31 条 graphql REST 管理端点（embedded.rs 773 段起）：security field-permissions / masking-rules / blacklist / config / stats / events / audits、ops auto-approval-policy / discovered-queries / performance / whitelist-health、audit-logs、cache-version、events、subscription-stats、whitelist 等。

### 8.2 权限码口径（关键落差）
- **FE 权威块（permissions.ts generated 块 ≡ 迁移最终态）portal 域仅 `portal:admin` 一个合法码**；迁移种子另存 read/admin/create/update/delete，但 FE 块只登记 admin。
- 源码既有非空注解用的细码（`portal:announcement:read/admin`、`portal:dashboard:read/write`、`portal:monitoring:read/write`、`portal:navigation:read/write` 等）**不在 FE 权威块**，属既有漂移码；不在本批空占位收口范围，另立债复查，本轮不动。

### 8.3 待下一批定性
- 4 条个人自助端点：embedded.rs 113 行注释明确「任意已认证用户可访问自身数据」，运行时只校验 JWT、无细粒度门——倾向 jwt-only 豁免登记（参照 IAM `/iam/auth/verify`、Core-Menu 9 条登录级端点先例），不强行套 admin 码。
- 31 条 graphql 安全/运维端点：需先核 `graphql_authz.rs` / `graphql_enterprise_security.rs` / `gateway_security.rs` 的运行时门与中间件，再定 `portal:admin` 对齐或挂起；无门对齐者不造码。

## 9. unified-core 剩余 127 盘点草稿（2026-12-07，只读备料，未落地）

> 主线 #62 最后大块。finance #287 / portal #349 / mes #378 / erp #406 已合并；communication 20 全挂起（0 回填，无代码改动）。
> **2026-12-07 落地**：iam 残留批次已提 PR **#422**（worktree `.worktrees/uc-iam-security`，分支 `chore/openapi-security-uc-iam-20261207`，base 最新 main）。回填 20、挂起 23；棘轮 169→149，unified-core 127→107。档 2 拍板：写→`iam:write`、删→`iam:delete` 粗码。
> **2026-12-07 落地**：零散批次已提 PR **#427**（worktree `.worktrees/uc-misc-security`）。回填 5（feature_flag system:read/write 4、subscription:read 1）；挂起 engagement 8、openapi.rs `_doc` 6、menu /me 1；棘轮 169→164，unified-core 127→122。剩余 flow 64 待下一批。
> **2026-12-07 落地**：flow 批次已提 PR **#429**（worktree `.worktrees/uc-flow-security`）。回填 64（workflow:read 44 / workflow:write 20，按后端门分组对齐粗码）；棘轮 149→85，unified-core 107→43。

### 9.1 计数与分布
- main 基线 177；unified-core per_module=127（源码 NEEDLE 字面量实测 128，口径差 1 落地前复核脚本计数）。
- 按文件归集（origin/main）：
  - **flow 流程引擎 64**：monitor 26、delegate 12、variable 11、category 9、rule 6。
  - **engagement 互动 8**：`modules/engagement/handlers.rs`。
  - **iam 残留 ~43**：auth 8、role 6、permission 4、user 目录（crud/batch/profile/profile_ext/roles/status/access_log）若干、permission_verify 1、permission_metadata 1。
  - **零散 12**：feature_flag 4、modules/openapi.rs 6、subscription 1、menu/handlers 1。

### 9.2 已核实事实
- 种子字典（PERMISSION_DEFS ∪ CORE_PERMISSION_CODES ≡ 迁移 core_permissions）：**flow 域有完整 `workflow:*` 码**（粗码 `workflow:read/write/admin/delete` + definition/instance/monitor/template/dashboard/statistics/approval 细码）；**engagement/comment/favorite 无任何域码**。
- iam / flow handler 内**无 `require_permission`/`check_permission` 强制细门**；`claims.has_permission(...)` 仅为断言/过滤，非中间件拦截。后端为模块级粗门（JWT+tenant），口径同 mes/erp 已合并批次。
- 源码既有非空注解使用的 `unified-core:iam:permission:read`、`unified-core:iam:role:read` 等 **`unified-core:` 前缀码不在种子并集**，属历史漂移码；本批不回填、不删除。
- 合法种子 iam 域码（无前缀）：`iam:permission:create/read/update/delete`；`iam:role:read/delete/write`（**无 role:create/update 单码**，写操作归 `iam:role:write`）；`iam:user:read/write/delete`；另存旧形 `iam:roles_*`、`iam:users_*`。

### 9.3 待下一批定性（不造码）
- **auth public/jwt-only 豁免**：`/iam/auth/refresh`、`logout`、`forgot-password`、`reset-password` 等登录级端点，沿用前序 IAM `/iam/auth/verify`、Core-Menu 9 条登录级先例，保留空占位登记豁免。
- **flow 64**：后端门分粗读 `workflow:read`、粗写 `workflow:write`（routes/flow.rs read/write 两组）；注解口径与后端门一致，读→`workflow:read`、写→`workflow:write`，不越级套细码。下一批次对齐。
- **engagement 8**：评论/收藏无细门（后端注释：登录即可用、作者本人改删、收藏按当前用户隔离），种子无 comment/favorite/engagement 码 → 挂起保留空占位。
- **iam permission/role/user 残留**：下一轮逐条读端点 method+动作，对齐合法种子码（permission CRUD 对齐 `iam:permission:*`；role 写对齐 `iam:role:write`、删对齐 `iam:role:delete`、读对齐 `iam:role:read`）；health 等系统探针无业务码者挂起。
- **零散**：subscription / feature_flag / modules/openapi.rs / menu / health 逐条核后端门与归属后定。

### 9.4 iam 残留 43 条逐条映射（2026-12-07 细化，未落地）

**合法码核查（FE 权威块 ≡ 迁移最终态）**：
- 齐全细码：`iam:permission:create/read/update/delete`；`iam:role:read`；`iam:user:read`；`iam:resource_acl:read/write/delete`。
- **权威块缺失**：`iam:role:write/delete`、`iam:user:write/delete`、`iam:audit_read`、`iam:system_logs`（仅迁移 SQL 旧形/漂移，不在 FE 块，不可回填）。
- 粗码 `iam:read/write/delete` 在权威块存在，但语义过宽，本批不擅自套用。

**档 1 · 可回填（6 条，有明确合法细码对齐）**

| 端点 | method | 对齐码 | handler |
|---|---|---|---|
| /iam/permissions | POST | `iam:permission:create` | create_permission |
| /iam/permissions/{id} | PUT | `iam:permission:update` | update_permission |
| /iam/permissions/{id} | DELETE | `iam:permission:delete` | delete_permission |
| /iam/roles/{id}/permissions | GET | `iam:role:read` | get_role_permissions |
| /iam/users/{id} | GET | `iam:user:read` | get_user |
| /iam/users/{user_id}/roles | GET | `iam:user:read` | get_user_roles |

**档 2 · 写/删端点 14 条（已拍板：套粗码 `iam:write` 9 / `iam:delete` 5；权威块无 role/user 写删细码，粗码为身份管理合法种子码）**
- role.rs：create_role POST /iam/roles、update_role PUT /iam/roles/{id}、delete_role DELETE /iam/roles/{id}、add_role_permission POST /iam/roles/{id}/permissions、remove_role_permission DELETE /iam/roles/{id}/permissions/{permission_id}（5）
- crud.rs：update_user PUT /iam/users/{id}、delete_user DELETE /iam/users/{id}（2）
- batch.rs：batch_update_users PUT /iam/users/batch-update、batch_delete_users POST /iam/users/batch-delete（2）
- roles.rs：assign_user_role POST /iam/users/{user_id}/roles/{role_id}、remove_user_role DELETE /iam/users/{user_id}/roles/{role_id}（2）
- status.rs：disable_user POST /iam/users/{id}/disable、enable_user POST /iam/users/{id}/enable、change_password PUT /iam/users/{id}/password（3）

**档 3 · 挂起/豁免 23 条（个人自助 / 系统探针 / 配置端点 / 日志写，无合法码对齐）**
- auth.rs 8：refresh_token POST /iam/auth/refresh、logout POST /iam/auth/logout、forgot_password POST /iam/auth/forgot-password（登录级豁免）；list_sessions GET /iam/auth/sessions、delete_session DELETE /iam/auth/sessions/{id}、revoke_all_sessions POST /iam/auth/sessions/revoke-all、get_password_policy GET /iam/auth/password-policy（静态策略常量）、get_security_settings GET /iam/auth/security-settings。
- permission.rs 1：health GET /iam/health（系统探针）。
- permission_metadata.rs 1：get_permission_metadata GET /iam/permissions/metadata。
- permission_verify.rs 1：get_my_permissions GET /iam/users/me/permissions（个人自助）。
- profile.rs 3：get_preferences / update_preferences / get_current_user（/me 个人自助）。
- profile_ext.rs 4：check_my_permission POST /iam/users/me/permissions/check、update_current_user PUT /iam/users/me、change_my_password POST /iam/users/me/password、update_my_avatar POST /iam/users/me/avatar（个人自助）。
- batch.rs 1：get_effective_permissions GET /iam/users/{user_id}/effective-permissions（读归属待定）。
- access_log.rs 4：get_login_history、list_access_logs、get_user_access_logs（审计读，无审计细码）；create_access_log POST /iam/access-logs（系统内部写）。

> 已落地（PR #422）：档 1 六条细码 + 档 2 粗码 14 条回填；档 3 保留空占位登记豁免/挂起。剩余 flow 64 + engagement 8 + 零散 12 待后续批次定性。

> 2026-12-07 续记：
> - PR #429（flow 64）：读 44 → `workflow:read`、写 20 → `workflow:write`；口径注解跟后端 `routes/flow.rs` 门，后端仅挂粗读粗写，不越级套 monitor/definition 细码；既有漂移码 `unified_core:read/write`、`flow:rule:read` 不动。OPEN，核心门禁过，Gitleaks/Glossary 排队。
> - PR #433（零散 5）：feature_flag list/get → `system:read`、update/refresh → `system:write`、subscription plans → `subscription:read`；棘轮 149→144、uc107→102。挂起 engagement 8（评论/收藏无细门无码）、openapi.rs `_doc` 6（K21 漂移）、menu /me 1。OPEN，核心门禁过，Gitleaks/Glossary 排队。
> - 待合并后棘轮收口：uc 剩余挂起 = engagement 8 + openapi.rs 6 + menu 1 + iam 23 + main.rs 全局声明 1（计数噪音）。

> 2026-12-07 合并落账：#429（flow 64）、#433（misc 5）均已 MERGED 入 main。main 棘轮基线 149→**80**，unified-core 107→**38**；本地 --check 80/80 持平、守卫 PASS，基线未被后合并批次回滚。
> uc 剩余 38（棘轮口径，不含 main.rs 全局声明噪音 1）：iam 23（auth8/profile_ext4/access_log4/profile3/batch1/permission health1/permission_verify1/permission_metadata1）、engagement 8、openapi.rs `_doc` 6、menu /me 1。全部无合法码对齐，保留空占位。

> 2026-12-07 非 uc 剩余盘点（main 基线 80 之后）：
> **可回填候选**：mes capacity 2 条——create POST /capacities → `mes:write`、delete DELETE /capacities/{id} → `mes:delete`（种子无 capacity:create/delete 细码，粗码合法兜底，口径同 iam 档2；既有漂移码 `mes:capacity:write` 4 处不动）。本地 worktree `.worktrees/mes-capacity-security`，棘轮 80→78，校验/编译通过，未推送未提 PR。
> **挂起定性**：
> - `_doc_` 幽灵/影子端点（K21 漂移，无真实 handler）：crm 2、mobile 2、gis 1、erp 1、portal 2 = 8。
> - ai 6：问答历史/删除/批量删/反馈 + 提示词收藏/模板引用，actor_id 个人隔离、后端无细权限门、种子无 history/feedback/favorite 码。
> - finance 4：home 探针 1；rebuild_views/replay_view/retrain 模型重训 3（运维内部，门口径混杂 event:read 路由层 / admin 网关层，种子无对应细码，不越级套码）。
> - lims health_check 1（探针）、scm scm_root 1（根路由契约探针）。
> - communication 20：个人自助（前序已定性 0 回填）。

> 2026-12-07：mes capacity 2 条已提 PR #446（分支 chore/openapi-security-mes-capacity-20261207，commit 383a60754）；棘轮 80→78、mes 2→0。CI 已派发 8 pending / 7 skipping，无 fail，待门禁收尾；未合并。

> 2026-12-07 合并落账：#446（mes capacity 2）已 MERGED（10:02:41Z）。main 棘轮基线 80→**78**，mes 清零；本地 --check 78/78 持平、守卫 PASS。
> 剩余 78 条全部定性挂起（无合法码对齐，保留空占位）：uc 38（iam23/engagement8/openapi.rs _doc6/menu1）、communication20、ai6、finance4、portal2、crm2、mobile2、lims1、scm1、erp1、gis1。可回填批次已穷尽。

> 2026-12-07 复核（防漏回填）：
> - finance retrain：路由层挂 finance:budget:read 纵深防御，注释称写端点网关层 require_finance_write→finance:admin；handler 自身无独立细门，tag=Auto-Backfill 运维类。finance:admin/event:read 虽合法，但代码门为读码/网关层，注解贴高权 admin 属越级误导，维持挂起。
> - finance rebuild_views/replay_view：handler 无 claims 入参（内部/运维触发），路由层 finance:event:read；无对外业务身份，维持挂起。
> - ai 6：history/delete/batch_delete/feedback/favorite/template 均按 actor_id 个人隔离，后端无细权限门；种子虽有 ai:prompt:read/chat:read/write 粗码，但属个人自助数据，参照 engagement 口径不贴业务码，维持挂起。
> - uc 档3：get_effective_permissions 归属待定、access_log 审计读待补审计细码，种子无对应码，维持挂起。
> 结论：78 条挂起定性成立，无新增可回填项。

> 2026-12-07 K21 台账核查（main a8ba8db0c）：coverage live 5897 / spec 5680，missing 217 = 假缺口 0 + 豁免 190 + 待办 27，新漂移 0，门禁 PASS。27 条 core 端点源码均真实注册（真缺口，非假阳性），根因三类：①注解完全缺失（rate-limit 4、file stats 1）；②handler 多路径复用（my_tasks/get_task_count 覆盖不全）；③注解前缀含 flow 段、live 归一不含（tasks/{id}/*、approval-tasks）。另 integration/external-erp 裸路径为 AST 前缀误抽假阳性。台账 known-gate-defects.md K21 段已补复核结论（本地未提交）。

> 2026-12-07 K21 根因①收口（本地落地，待推送建 PR）：分支 chore/openapi-k21-coverage-20261207（基于 origin/main d05d76cb3，commit 59554264a，worktree /tmp/topems-k21-coverage）。
> - 修 5 条：rate-limit config/anti-replay GET/PUT 4 条补 utoipa 注解并登记 openapi 聚合（system:read/write 合法粗码；后端门 system:rate-limit:read/write 漂移码另案）；file/files/stats 注解路径段 /file/stats→/file/files/stats（file:read）。
> - 附加：rate_limit_config 模块 mod 私有→pub(crate) 以供聚合引用；旧 /file/stats 同源兼容别名归 legacy-alias 豁免。
> - 复核：编译全链通过；coverage 待办 27→22、新出现 0、extra 0 ✅；棘轮 78/78 持平；占位守卫 ✅；三码种子合法命中；快照双向差集仅本批 5 增 1 别名丢。
> - 余 22 条根因②③待办（tasks/my/* 多路径复用 4；tasks/{p}/*、approval-tasks 前缀段不一致 18）。台账 K21 标 PARTIAL。

> 2026-12-07 PR #493 已提（https://github.com/paulwy/TOPEMS/pull/493，分支 chore/openapi-k21-coverage-20261207，commit 59554264a，base main）。CI 首轮：8 pass（Gate OA 棘轮 / Gate ST 自证 / Gate T / Gate SZ / Gate M 配置三向 / Glossary / Gitleaks / Detect Changes）、17 queued（Runner 全局积压，Rust 编译/Contract W6-C/Perm Matrix 等排队，非本批失败）、25 skip（前端/E2E 裁剪），无 fail。待 Runner 释放后复查 Contract Gate 与 Gate L 收尾。

> 2026-12-07 交叉批次核查：并行 PR #498（uc 46 条影子收口）与本批 #493 同改 `svc/unified-core/src/modules/openapi.rs`、`routes/mod.rs`（同区插入不同 handler，三方可错开，偶需手动解 openapi.rs 邻接冲突）；基线文件不重叠——#498 动 config/openapi-security-ratchet.json + docs/api/doc-placeholders.json，本批动 docs/api/openapi.json + baseline-gaps.json + 台账。Runner 全局积压（main 自身 Secret Scan/Glossary 亦 queued），非本 PR 独有。合并时后合者 rebase 解邻接冲突即可。

> 2026-12-07 K21 余 22 条实测根因重定性（修正早期②③归类；待 #493/#498 合并后落码）。live 前缀 /flow 已被 coverage 双侧折叠，前缀段并非致缺原因。
>
> **A 类·注解齐备缺聚合注册（9 条，task_contract 模块）**：GET /tasks/{p}/comments、attachments、variables、history、timeline；POST /tasks/{p}/comments、attachments、variables、urge。注解 path 已正确（/api/core/flow/tasks/{id}/…），但 `modules/openapi.rs` paths 枚举未引用 `flow::task_contract::*`。解法：补注册 9 个 handler，无需改注解。
>
> **B 类·注解 path 段错误（9 条，handler 已注册，仅改注解段）**：
> 1. POST /approval-tasks/{p}/approve：approve_task 注解误写 /approvals/{id}/approve
> 2. POST /approval-tasks/{p}/reject：reject_task 注解误写 /approvals/{id}/reject
> 3. GET /monitor/analysis/trend：get_trend_data 注解 /monitor/trends
> 4. GET /monitor/analysis/users：get_user_stats 注解 /monitor/users
> 5. GET /monitor/analysis/departments：get_department_stats 注解 /monitor/departments
> 6. GET /monitor/sla-compliance：get_sla_compliance 注解 /monitor/sla
> 7. POST /monitor/instances/{p}/force-complete：force_complete 注解 /instances/{id}/complete
> 8. POST /monitor/instances/{p}/force-terminate：force_terminate 注解 /instances/{id}/terminate
> 9. GET /monitor/instances/{p}：instance::get_instance 注解 /instances/{id}（缺 monitor 段）
>
> **C 类·handler 多路径复用（4 条，前端真实消费，不可豁免）**：GET /tasks/my/involved、/created、/cc 复用 my_tasks；GET /tasks/my/count 复用 get_task_count。前端 apps/web/src/api/workflow/task.ts 实测消费。utoipa 单 handler 单注解，需评估薄 wrapper handler + 独立注解，或生成器多 path 支持。
>
> **D 类·待复核 1 条**：GET /api/integration/external-erp（根路径，疑 integration 服务信息/兜底，需核 live 挂载与前端消费后定豁免或补注）。

> **D 类复核结论（2026-12-07）**：GET /api/integration/external-erp 根路径为前端 SPA 页面路由（apps/web/src/module-configs/integration/config.ts → ExternalErpConnectionsPage），后端 API 实际挂 /connections/* 子路径，根无后端 route；route-graph 误抽为 live 假缺口。处置：登记 design_exemptions（前端页面路由类），不补后端注解。

> 2026-12-07 K21 A/B 类备批落地（分支 chore/openapi-k21-ab-20261207，worktree /tmp/topems-k21-ab，基点 origin/main bbfa4c9b）。
> **定性修正**：实测 B 类纯段错为 0——原判为段错的 6 个 monitor handler、approval approve/reject、instance get_instance 均为「双路由复用同一 handler」（注解对齐旧别名 A 套），改注解段会丢 A 套 spec，归 C 类。
> **本批实际收口 A 类 9 条**：flow::task_contract 评论/附件/变量 读写 + 历史 + 时间线 + 催办，注解与 workflow:read/write 码已齐备，仅缺 openapi.rs 聚合注册；补注册 9 个 handler。快照 +6 path（GET/POST 同路径合并），gaps 待办对齐实测 18 条。
> 本地复核：编译通过、coverage 无新漂移（待办 18 已登记/新出现 0/extra 0）、棘轮 78/78 持平、占位守卫 431 一致；pre-commit 全门禁绿。commit b29aa08b5，未推送。
>
> **落地订正（2026-12-11）**：`b29aa08b5` 为未推送的本地提交，随 worktree `/tmp/topems-k21-ab` 清理后已被 gc，对象不可再解析（`git cat-file` 报 not a valid object）。A 类 9 条实际经 PR #524（`0db19b52a`，2026-12-07T19:55Z merged）重新落地并入 main，随后的 gap 清理 #551、C 类 13 条 #572、收尾 #594、补注册 #635 依次合并（至 12-08T00:16Z）。内容以 main 上这五个 PR 为准，本节"commit b29aa08b5"仅作过程记录，不可作为可复现锚点。
> **C 类复用 13 条另案**：my 别名 4（involved/created/cc/count）、approval-tasks approve/reject 2、monitor analysis trend/users/departments 3、monitor sla-compliance 1、monitor force-complete/terminate 2、monitor instances/{id} 详情 1。需薄 wrapper 独立注解或生成器多 path；前端两套/A 套消费情况已核。
