# TOPEMS 架构 / 目录 / 公共模块 / UI / 文档 / 数据一致性审计

- 审计日期：2026-11-07
- 范围：`/Users/air/TOPEMS`（Rust 后端 workspace + `apps/web` + `svc/*` + `lib/*` + `database/*` + `docs/*`）
- 性质：**只读审计**。未修改源码、未执行 Git 写操作、未连接或变更数据库。
- 方法：目录与文件静态统计、workspace 依赖解析、现有质量门禁脚本实跑（`check-schema-prefix.mjs`）、关键代码抽查。文档描述仅作线索，结论以代码/目录事实为准。

## 0. 总体结论

| 维度 | 结论 | 评级 |
|---|---|---|
| 系统架构 | 依赖方向基本单向、无 svc→svc 依赖；但**进程级 `SEARCH_PATH` 全局污染**与**模块间直接读写对方 schema** 两处结构性缺陷仍在 | 中风险 |
| 目录设置 | 后端按功能划分基本清晰；前端出现**同一模块在 `pages/`、`modules/`、`components/`、`schemas/` 四处分散**，`schema/` 与 `schemas/` 近义并存 | 高风险 |
| 公共模块 | 共享组件/token 复用率较高；但共享库职责混杂、`shared-constants` 为空包、前端同名组件三套实现 | 中高风险 |
| UI 设计 | token 有单一来源且有校验脚本；实际样式为 MUI `sx` + CSS Modules 双轨，组件层三套并存，a11y/i18n 门禁未接入 | 中风险 |
| 文档分类 | 25 个一级目录职责重叠，根目录 22 份报告未归档，`docs/README.md` 统计与事实不符，OpenAPI 聚合文件已滞后约 2 个月 | 中高风险 |
| 数据统一 | 枚举/状态无单一来源、组织字段三套命名、1551 条裸表引用（含 3 条 AMBIGUOUS）、运行期 DDL 仍有 16 张中危表 | 高风险 |

严重度定义：**S1 阻断/可直接造成错误数据或静默读错表**；**S2 系统性技术债，已产生漂移或即将产生**；**S3 一致性与可维护性问题**；**S4 卫生问题**。

---

## S1-1 进程级 `SEARCH_PATH` 在模块化单体中被多个模块互相覆盖

- 状态：**确认存在**（代码与注释双重证据）
- 位置：
  - `svc/server/src/modules/crm_real_module.rs#L38`、`hrm_real_module.rs#L37`、`lims_real_module.rs#L35`、`finance_real_module.rs#L40`、`erp_real_module.rs#L38`、`mes_real_module.rs#L35`、`qms_real_module.rs#L39`、`scm_real_module.rs#L31`、`srm_real_module.rs#L34`、`wms_real_module.rs#L33`、`ehs_real_module.rs#L37`、`rd_real_module.rs#L30`、`analytics_real_module.rs#L31`、`master_data_real_module.rs#L33`、`unified_core_real_module.rs#L25`、`subscription_module.rs#L241`
  - 反向证据：`svc/server/src/modules/integration_real_module.rs#L29` 注释「不再修改进程级 SEARCH_PATH（避免污染宿主其他模块的会话基线）」
  - 反向证据：`svc/unified-core/src/embedded.rs#L47-50` 注释「server 各模块 build() 会互相覆盖全局 SEARCH_PATH」
  - 读侧：`lib/shared-db/src/database/mod.rs#L18`（建池默认值）、`#L352`（**运行期 DDL 辅助函数仍动态读取 `SEARCH_PATH`**）
  - 构建顺序：`svc/server/src/main.rs#L193-L648`（28 个模块顺序 `build()`）
- 现象：每个模块在 `build()` 开头调用 `std::env::set_var("SEARCH_PATH", ...)`。虽然建池时通过 `after_connect` 捕获到各自池基线，但该环境变量是**进程级单值**，最终值等于最后构建模块的取值；任何运行期再读取该变量的路径（DDL 辅助、工具函数）都会使用错误 schema。
- 影响：schema 解析漂移是**静默**的——同名表会被解析到另一份副本，不报错但读到错数据；在 RLS 场景下还可能绕过预期过滤。另 `std::env::set_var` 在多线程运行时属不安全/数据竞争用法。
- 建议：删除全部模块级 `set_var`；把 `search_path` 作为显式参数进入 `Db::new(pool, search_path)`（该 API 已存在，见 `lib/shared-db/src/scope.rs#L58`）与建池配置；运行期 DDL 辅助改为接收显式 schema，不读环境变量。改造后加一条 CI 规则禁止 `svc/server/src/modules/**` 出现 `env::set_var`。

## S1-2 裸表引用 1551 条（含 3 条同名歧义表），读错表风险仍在

- 状态：**确认存在**（实跑门禁脚本）
- 证据：`node scripts/ci/check-schema-prefix.mjs` 输出
  - 违规 1551：`AMBIGUOUS=3`、`CROSS_SCHEMA=2`、`SEARCH_PATH_DEPENDENT=884`、`UNKNOWN=662`，全部在基线内（`scripts/ci/schema-prefix-baseline.json`，326 条键）
  - 按模块：`mes=308`、`unified-core=263`、`finance=228`、`lims=174`、`analytics=166`、`pdm=151`、`erp=105`、`integration=46`、`communication=44`、`portal=22`、`rd=16`、`monitor=10`、`pm=10`，其余 1-2
  - 最危险：
    - `svc/monitor/src/modules/monitor/metrics.rs#L786`、`#L887` 裸 `projects`（`rs`/`pm` 同名）
    - 同文件 `#L897` 裸 `inventory`（`erp`/`wms` 同名）
    - 同文件 `#L907` 裸 `employees`、`departments`（归属 `hrm`，monitor 的 search_path 为 `public`）→ `CROSS_SCHEMA`
- 影响：与 S1-1 叠加后，任何一个 `SEARCH_PATH` 变化都可能让这些语句改读另一份表。`AMBIGUOUS` 三项是当前最容易出事的位置。
- 建议：先把 `AMBIGUOUS=0` 设为硬门禁（3 条立即改全限定名），再按「mes → unified-core → finance → lims → analytics → pdm」逐个模块清基线；每批只减不增，基线文件按模块拆分以便 review。

## S1-3 前端同一模块在四个顶层目录并存，模块边界失效

- 状态：**确认存在**（目录统计）
- 位置：`apps/web/src/`
  - `pages/`：43 个目录，1052 个 `.tsx`（真正页面）
  - `modules/`：36 个目录，**0 个 `.tsx`，仅 38 个 `.ts`**（如 `modules/crm/config.ts`，实为路由/菜单配置）
  - `components/`：含 `hrm`、`mes`、`qms`、`crm` 等 17 个业务模块目录
  - `schemas/`：按模块存放 zod/表单 schema（`crm`、`hrm`、`finance`…）
  - `pages` 与 `modules` **28 个模块名完全重名**（admin/ai/aps/asset/automation/bi/crm/doc/ehs/erp/finance/gis/hrm/iam/im/integration/lims/master/mes/mobile/monitor/notification/oa/pdm/plugin/pm/qms/rd/report/scm/srm/ticket/tms/wms/workflow）
  - `components` 与 `modules` **16 个模块名重名**（ai/aps/bi/ehs/gis/hrm/im/mes/mobile/notification/plugin/pm/qms/report/tms/wms/workflow）
  - `schema/`（CRUD 适配器）与 `schemas/`（业务 schema）近义并存；`types.ts`（仅 2 行）与 `types/` 并存
- 影响：新人无法判断「模块代码该放哪」；`modules/` 名称暗示模块实现但实际只有配置，导致检索与重构成本高；按类型（pages/components/schemas）而非按功能切分，使单个模块散落 4 处。
- 建议：`modules/<m>/` 收敛为「模块配置 + 路由 + 菜单 + 权限」并改名为 `module-configs/`（或并入 `config/modules/`）；页面与模块专属组件下沉到 `modules/<m>/pages|components`；`schema/` 改名 `crud-adapter/`，与 `schemas/` 区分。先做 1 个模块（建议 `crm`）试点再批量。

## S1-4 同名基础组件三套实现，调用方无法判断来源

- 状态：**确认存在**
- 位置与重复对：
  - `DataTable`：`packages/shared-components/src/components/DataTable.tsx` vs `apps/web/src/components/common/DataTable.tsx` vs `apps/web/src/components/redesign/data/DataTable.tsx`
  - `EmptyState`：`@topems/shared-components` vs `apps/web/src/components/redesign/feedback/EmptyState.tsx`
  - `FormField`：`@topems/shared-components/src/components/FormField.tsx` vs `apps/web/src/components/common/FormField.tsx`、`FormFieldGroup.tsx`
  - `NumberField/CurrencyField/PercentField`：shared 三个字段组件 vs `apps/web/src/components/common/NumberFields.tsx` 同文件内重复实现
  - `StatusBadge`：shared vs `apps/web/src/components/wms/StatusBadge.tsx` vs `apps/web/src/components/tms/StatusBadge.tsx`
  - `PageContainer`：shared vs `components/common/PageContainer.tsx`（`components/index.ts#L21` 注释「使用 web 增强版本」，即有意 fork）
  - `Pagination`：shared vs `components/redesign/data/Pagination.tsx`
  - `components/index.ts` 又把 shared 组件 re-export 一遍（`BackButton/ProgressBar/Stepper/ConfirmDialog/AlertDialog/...`），同一符号存在两条导入路径
- 影响：样式与交互在模块间漂移；修 bug 需改多处；tree-shaking 与包体积受损。
- 建议：确立「shared 为唯一来源，web 只允许薄包装（带业务默认值）」规则；`components/common/*` 同名文件逐个比对后删除或改为 re-export；`components/index.ts` 停止二次导出 shared 组件，调用方统一从 `@topems/shared-components` 导入（用 lint 规则 `no-restricted-imports` 固化）。

---

## S2-1 数据字典 / 状态枚举 / 常量无单一来源

- 状态：**确认存在**
- 证据：
  - Rust 侧 `pub enum *Status` 共 **108** 个（`svc/*/src`）
  - 前端 `type *Status =` 共 **113** 个（`apps/web/src`）
  - `packages/shared-constants` 目录**没有 `src/`，只有 `node_modules/`**，且全仓 `from '@topems/shared-constants'` 引用数 **0**（仅 `apps/web/src/docs/design-system/Introduction.mdx` 提及）
  - 数据库字典在 `public.core_dict_types / core_dict_items`（`database/migrations/004_dict.sql`），前端另有字典组件与常量
- 影响：状态值三侧（DB CHECK/枚举、Rust enum、TS union）各自演进，新增状态易漏改；空包占位还会误导后来者以为已有公共常量层。
- 建议：以 DB 字典表为权威，生成 `shared-constants`（或 `shared-types` 子导出）的状态常量与 TS union；Rust 侧对「与 DB CHECK 对应」的枚举加一致性测试；删除空包或补齐实现，二选一。

## S2-2 组织/租户标识字段三套命名并存

- 状态：**确认存在**（命名并存）；**需进一步验证**（各列真实语义是否同一概念）
- 证据：
  - `svc/ + lib/` Rust 代码出现次数：`company_id` 111、`organization_id` 227、`org_id` 361
  - 迁移 `database/migrations/20260810000002_v69_rename_company_id_to_org_id.sql` 只重命名 9 张 A 类表，并注明部分 `company_id` 属业务语义（集团/母公司，如 `svc/erp/src/schema_defense.rs#L102` `parent_company_id`、`#L104` `child_company_id`）
  - `svc/ai/src/schema_defense.rs#L28/#59/#83/#101`：`organization_id` 定义为 `UUID NOT NULL DEFAULT gen_random_uuid()`——组织标识默认随机生成，疑似错误（应为租户/组织外键）
- 影响：租户过滤与组织维度统计容易出现「按 A 字段过滤、按 B 字段展示」的口径错位；随机组织 ID 会制造脏数据。
- 建议：先出一张「字段名 → 语义（租户 tenant / 法人组织 org / 集团 company）」清单并逐列标注；`ai` 的默认值必须核对生产实际行为后修正（前向迁移，不改历史文件）。此后新表统一 `tenant_id` + 业务组织字段命名，并加迁移静态检查。

## S2-3 BFF 与独立服务双构建路径重复，且连接治理仅完成一部分

- 状态：**确认存在**
- 位置：
  - 28 个 `svc/server/src/modules/*_real_module.rs` 与 28 个 `svc/*/src/main.rs` 各自重复构造 `ServiceConfig`、`AppState`、加密服务、缓存、服务客户端（例：`crm_real_module.rs#L34-L95` vs `svc/crm/src/main.rs`）
  - 连接池收敛进度：`svc/server/src/main.rs#L112` 注释显示仅 monitor / plugin-registry / subscription 已迁移共享运行时池
- 影响：同一模块两套装配逻辑，任何一侧改动都可能只改一半（历史上已出现独立服务与 BFF 权限口径不一致）；池数量与连接预算仍偏高。
- 建议：把每个模块的「装配」抽成 `pub async fn build_module_state(ctx) -> ApiState`（`real_service_adapter.rs#L1-L86` 已有该设计草案但 `adapter_status()` 仍返回 `connected_services: 0`、`lib_factory_ready: false`），BFF 与独立 main 共用同一工厂；按连接治理既定批次继续推进，不在本次修。

## S2-4 跨 schema 直接 SQL 访问（数据所有权边界模糊）

- 状态：**确认存在**（部分已被有意允许）
- 证据：
  - `svc/finance/src/modules/mod.rs#L4148`、`#L4168`、`#L4262`、`#L4347`、`#L4363`、`#L4426` 直接读写 `erp.opening_balances`
  - `scripts/schema_boundary.json` 显式 allow：`erp → [finance, crm, master_data]`、`finance → [erp]`、`hrm → [mobile]`、`scm/srm → [master_data]`
  - 已改善样例：`svc/crm/src/modules/aftersales.rs#L1629-L1857` 已把原先直接写 `erp.fin_reconciliations` / `erp.vouchers` / `erp.inventory` 改为 HTTP 服务调用（注释保留「原 SQL」）
- 影响：财务模块写入 ERP 拥有的期初余额表，绕过 ERP 的校验与审计；一旦 ERP 改表结构，财务会先坏。允许列表本身也在扩大耦合面。
- 建议：把 `opening_balances` 归属明确到一方（建议 ERP 拥有、财务经 `shared-service-client` 调用），在 `schema_boundary.json` 中把 direct-SQL allow 加「到期日」并在 CI 阻止新增；存量按模块排期迁移到服务调用。

## S2-5 运行期 DDL 复活已删除表：高危已处置，中危仍在

- 状态：**确认存在（残余）**
- 证据：
  - `docs/quality/runtime-ddl-shadow-audit.md`：607 条 `TABLE_DEFS`、22 个服务仍调用 `run_schema_migration_and_verify`（统一 `CREATE TABLE IF NOT EXISTS {schema}.{table}` 循环）、高危 4 张已处置、**中危 16 张未处置**（portal 联邦/网关 10 张、master-data 自造 2 张等）
  - 代码仍有裸 DDL 入口：`svc/pm/src/schema_defense.rs#L354`、`svc/unified-core/src/schema_defense.rs#L449`、`svc/lims/src/models/schema_defense.rs#L796`
  - 仓库 `CREATE TABLE IF NOT EXISTS` 共 152 处（含测试代码）
- 影响：迁移链 DROP 的表会在下次启动复活，裸名 SQL 命中空壳副本 → 功能静默失效、租户隔离绕过（该风险此前已在 prod 发生）。
- 建议：保留现有「先删代码定义、再前向迁移 DROP」顺序；本轮不扩大范围，但应把中危 16 张排入明确批次，并把「`TABLE_DEFS` 中的表必须存在于当前迁移链」做成 CI 断言，防止新增。

## S2-6 文档与代码失同步，OpenAPI 聚合产物滞后

- 状态：**确认存在**
- 证据：
  - `Cargo.toml#L113-L114` 注释「svc/monitor → 功能已整合到 unified-core/modules/monitor（2026-07）」「路由由 /api/core/monitor/* 提供」，但 `svc/monitor` 仍是 workspace 成员（`Cargo.toml#L34`），且 `docs/architecture/overview.md#L195` 明确 monitor 是独立服务 8095
  - `docs/api/openapi-aggregated.yaml` 修改时间 **2026-08-23**、`openapi-aggregated.json` **2026-09-06**、`openapi.json` **2026-10-07**；仓库当前 2026-11-07
  - 生成脚本 `scripts/openapi/generate.sh` 存在，但 `lefthook.yml`/`.github/workflows/*.yml` 未接入该生成/校验（CI 仅接入 `check-schema-prefix.mjs`，见 `.github/workflows/ci.yml#L249`）
  - `docs/modules/` 仅 21 篇（business 15 + core 5 + README），而 `svc/` 有 28 个服务；缺 portal、mobile、ticket、communication、integration、search、monitor、plugin-registry、master-data、tms、unified-core、subscription
- 影响：以文档为准的协作（新人、外部集成、契约对齐）会得到过期结论；OpenAPI 产物若被下游使用会直接错。
- 建议：删掉 `Cargo.toml` 过时注释；把 OpenAPI 生成接入 CI（生成后 `git diff --exit-code` 校验）；`docs/modules` 按模块补齐并加索引校验脚本；文档更新纳入改动清单（改路由/权限的 PR 必须同步 `docs/api`）。

---

## S3-1 共享库职责混杂，分层出现反向依赖

- 状态：**确认存在**
- 证据：
  - `lib/shared-core/src` 平铺 20+ 主题：`api/ api_version cache common_types compression config cors crud error feature_flag fsm health hrm http_client id l2_cache layers locale logging metrics n_plus_one_detector plugin response service_config service_port supplier testing validation`
  - `lib/shared-db` 依赖 `topems-shared-auth`（数据层依赖认证层，见 `lib/shared-db/Cargo.toml`）
  - `lib/shared-bootstrap` 同时依赖 core/db/auth/event/observability，成为装配上帝 crate
  - `lib/src` 仍有 1 个残留文件；`shared/lib` 仅剩 `Cargo.lock`
- 影响：任何小改动都可能触发大面积重编译；`shared-core` 逐渐变成杂物间，新人难以判断放置位置；`shared-db → shared-auth` 会让数据层单测被迫拉起认证依赖。
- 建议：`shared-core` 按「协议类型 / 基础设施 / 业务共性」拆子 crate；把 `hrm.rs`、`supplier.rs` 这类业务语义模块上收到对应域或独立 `shared-business-types`；解除 `shared-db → shared-auth`（把需要的类型下沉到 shared-core）。

## S3-2 样式方案双轨 + 组件层多处并行

- 状态：**确认存在**
- 证据：`apps/web/src` 共 1572 个 `.tsx`；**741 个文件使用 MUI `sx`**、**307 个 `.module.css`（312 个 css）**、3 个文件用 `styled()`；无 tailwind。token 单一来源策略正确（`apps/web/src/theme/tokens.ts#L1-L10` 明确「不要修改，改 `packages/tokens/src/tokens.ts`」），但 `apps/web/src/theme` 下同时有 `generated-tokens.css`、`redesign-tokens.css`、`design-tokens.ts`、`tokens.ts` 四个入口；`*.tsx` 内硬编码 hex 64 处（抽查集中在 stories/tests，少量在业务组件）
- 影响：同一页面可同时出现 `sx` 与 module.css，主题切换/暗色模式覆盖不完整；token 入口多导致「改了没生效」。
- 建议：保留「MUI sx 为默认 + CSS Modules 仅用于复杂动画/伪元素」的口径并写入门禁；把 `generated-tokens.css` 标记为生成物并加入 CI 校验（`scripts/check-design-tokens.mjs` 已存在但未在 lefthook，见 S3-4）；清理 theme 多入口，仅保留 `tokens.ts → packages/tokens`。

## S3-3 无障碍与国际化门禁未生效，硬编码文案仍有残留

- 状态：**确认存在**
- 证据：
  - `apps/web/package.json` 有 `lint:a11y`、`check:a11y` 脚本与 `eslint.a11y.config.js`，但 `lefthook.yml` 中 **未引用** a11y 相关命令（全仓 grep 无命中）
  - `useTranslation` 覆盖 555 个文件，但仍有 **30 个 `.tsx` 含硬编码中文**，非测试约 25 个，集中在 `pages/rd/*`、`pages/srm/*`、`pages/scm/ScmSupplierPage.tsx`、`schemas/{integration,monitor,notification,doc,report,mobile,crm,lims}/*`、`layouts/GlobalLayoutV3.tsx`
- 影响：无障碍问题不会被阻断；多语言页面出现中英混排，i18n key 覆盖无法保证。
- 建议：把 `check:a11y` 接入 pre-commit（仅对改动文件）；加 `i18n/no-literal-string` 类规则对 `pages/**` 生效，存量进基线后逐模块清零。

## S3-4 文档目录职责重叠、根目录报告未归档、索引统计失真

- 状态：**确认存在**
- 证据：
  - `docs/` 一级目录 **25 个**（`docs/README.md#L12-L14` 自述 22 个）
  - 实际 Markdown **582** 篇（README 自述 387）、`docs/archive` 实际 149 个文件（README 自述 126）
  - 职责重叠：`reports/`（1 篇）、`audit/`（51 篇）、`quality/`（28 篇）、`archive/`、`design/`、`frontend-engine/`（1 篇）、`docs-center/`（**空目录**）
  - 根目录 22 个 md/html，其中 9 份为一次性审计/修复/状态报告（`TOPEMS全面评估与审计报告-2026-11-01.html`、`TOPEMS全项目测试与审计报告-2026-10-23.md`、`修复清单与验证报告-2026-10-15.md`、`审查报告-脚本健康与约定一致性-2026-10-15.md`、`MCP修复方案-2026-10-23.md`、`notification-路由对齐清单-2026-10-18.md`、`工程门禁一致性登记-2026-10-23.md`、`验证执行清单-2026-10-15.md`、`状态存档-测试补强与契约回归-2026-10-18.md`）
- 影响：查找成本高；同一主题报告散落三层；README 统计失真会直接误导读者；空目录制造「这里应该有文档」的错觉。
- 建议：收敛为 6 类：`architecture/`、`modules/`、`api/`、`database/`、`quality/`（含 audit+reports，按时间归档到 `quality/archive/`）、`operations/`（deploy+onitoring）；根目录一次性报告迁入 `docs/quality/archive/`；README 统计改为脚本生成（带 CI 校验），删除 `docs-center/`。

## S3-5 遗留目录与未跟踪产物长期滞留

- 状态：**确认存在**
- 证据（未跟踪、文件数）：`backups/` 445、`tmp/` 411、`.i18n_cleanup/` 123、`__pycache__/`、`.stash-backup-20260921/` 5、`releases/` 20、`vendor/` 45、`dist/` 2、`data/` 1、`lib/src/` 1、`shared/lib/` 2
- 影响：仓库噪音大、备份含数据文件（`backups/` 与 `pg_dump` 产物）存在误提交/泄密风险；`shared/lib` 与 `lib/src` 属改名遗留。
- 建议：备份与临时目录移出工作区（或确保 `.gitignore` 覆盖并定期清理）；删除 `shared/`、`lib/src`、`dist/`、`releases/` 等死目录；`vendor/` 明确用途或移除。

---

## S4 / 需进一步验证

| 项 | 位置 | 说明 |
|---|---|---|
| numeric ↔ float 解码残余 | `svc/crm/src/modules/aftersales.rs#L1667-L1703`（Decimal→f64 后发 HTTP）；`svc/ai/src/dsh/governance_dashboard/mod.rs#L326-L380`（金额用 f64） | 2026-11-05 审计已修 13 项高危且复扫 high=0；剩余属 API 层面以 float 表达金额，是否造成精度损失需结合下游解析确认 |
| 解码门禁未接入 | `scripts/ci/check-decode-contract.mjs` | 脚本存在但 CI/lefthook 未调用（仅 schema-prefix 在 CI），回归风险 |
| 同一健康端点两处注册 | `svc/unified-core/src/routes/mod.rs#L94` `/api/monitor/health`；`svc/monitor` 亦提供 `/api/monitor/*` | BFF 通过 `build_router_embedded` 跳过冲突路由规避，但独立部署语义重叠，需确认哪一侧是权威 |
| `components/common/ProgressBar.tsx` 与 re-export 并存 | `apps/web/src/components/common/ProgressBar.tsx` vs `components/index.ts` 的 shared re-export | 需确认该文件是否死代码 |
| 文档 API 真源 | `docs/api/API_*.md` vs `openapi-aggregated.*` | 需确认哪一侧被外部集成引用，避免修复方向反向 |
| 桌面端构建覆盖 | `Cargo.toml#L74-L76` 将 `apps/desktop/src-tauri` 排除在 workspace | 是否纳入 CI/安全检查需确认 |
| `organization_id` 随机默认值 | `svc/ai/src/schema_defense.rs#L28` 等 | 需对照 prod 实际列定义与写入路径确认是否为缺陷 |

---

## 已确认健康的部分（避免误伤）

- 后端依赖方向：`svc/*` 仅依赖 `lib/shared-*`，`svc/server` 单向依赖全部业务 crate，**无 svc→svc 依赖、无循环**（逐 crate 解析 `Cargo.toml` 得出）。
- 数据库访问封装：`lib/shared-db/src/scope.rs` 的 `Db` 不实现 `Deref`、不暴露 `PgPool`，用 `SET LOCAL search_path` 做事务级隔离，结构上堵死会话级泄漏。
- 模块权限门：BFF 与独立服务已统一使用 `require_module_access`（见 `docs/quality/module-permission-unification-2026-11-07.md` 与 memory 记录）。
- token 单一来源意识：`apps/web/src/theme/tokens.ts` 明确指向 `packages/tokens`。
- 前端共享组件实际复用：`@topems/shared-components` 182 处、`@topems/tokens` 230 处引用。

---

## 建议推进顺序

1. **第一批（S1，1-2 天量级）**：消除 `SEARCH_PATH` 全局写入 → 3 条 `AMBIGUOUS` 改全限定名并把 `AMBIGUOUS=0` 设为硬门禁。
2. **第二批（S1/S2 前端）**：`crm` 试点前端目录收敛（pages/components/schemas → modules/crm），确认后批量；同时冻结新增同名组件。
3. **第三批（S2 数据）**：组织字段语义清单 + 状态枚举生成；OpenAPI 生成接入 CI；`docs/modules` 补齐 28 模块。
4. **第四批（S2/S3 结构）**：`build_state` 工厂抽取、连接治理批次延续；`schema_boundary.json` allow 加到期；运行期 DDL 中危 16 张排期。
5. **第五批（S3 卫生）**：文档 6 类收敛 + 根目录报告归档；遗留目录清理；a11y/i18n/design-token 门禁接入。

---

## 复现命令

```bash
# 裸表引用现状（含 AMBIGUOUS/CROSS_SCHEMA 明细）
node scripts/ci/check-schema-prefix.mjs
node scripts/ci/check-schema-prefix.mjs --json --report-only

# 前端目录/样式/组件统计
find apps/web/src -name '*.tsx' | wc -l
find apps/web/src -name '*.module.css' | wc -l
grep -rl "sx=" apps/web/src --include='*.tsx' | wc -l
find apps/web/src/modules -name '*.tsx' | wc -l

# 文档统计
find docs -name '*.md' | wc -l
find docs -maxdepth 1 -type d | wc -l
ls docs/*/ -d

# 枚举/字段命名
grep -rn "pub enum .*Status" svc/*/src --include='*.rs' | wc -l
grep -rn "type .*Status =" apps/web/src --include='*.ts' | wc -l
```
