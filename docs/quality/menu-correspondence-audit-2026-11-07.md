# TOPEMS 菜单—功能—模块—路由—API—数据库对应性审计

- 审计日期：2026-11-07
- 审计范围：第 1 项（菜单/功能/模块/前端路由/后端 API/数据库是否一一对应）与第 3 项（菜单过长优化方案）
- 审计方式：只读静态扫描 + 生产库只读查询；未修改源码、未执行 Git 写操作、未改数据库
- 对应矩阵（449 行明细）：[menu-route-api-db-matrix-2026-11-07.csv](file:///Users/air/TOPEMS/docs/quality/menu-route-api-db-matrix-2026-11-07.csv)

---

## 一、执行摘要

**结构链路（菜单 → 路由 → 页面）是完整的；语义链路（菜单 → API → 表）和元数据链路（config / DB / 权限）是断的。**

| 结论 | 证据 |
|---|---|
| 菜单 449 条、模块 35 个、一级域组 10 个、路由对象 522 个 | 全量解析 35 个 `modules/*/config.ts` 与 `routes` 声明 |
| 有菜单无路由：**0**；有路由无页面：**0**；菜单与路由 code 不一致：**0** | 449 条菜单全部命中路由与页面组件 |
| 前端 449 条菜单 vs 生产库 423 条：**26 条前端菜单在生产 DB 中不存在** | `bi` 12 条、`im` 2 条、`mobile` 12 条；DB 无任何前端缺失的菜单项 |
| 菜单权威默认是 DB（`?menu_authority=db`），DB 无记录的子项会被隐藏 | [useMenuAuthority.ts](file:///Users/air/TOPEMS/apps/web/src/hooks/useMenuAuthority.ts#L6-L20)、[GlobalLayoutV3.tsx](file:///Users/air/TOPEMS/apps/web/src/layouts/GlobalLayoutV3.tsx#L139-L148) |
| DB 权限码与前端菜单权限码不一致：**72 条**；名称不一致：**132 条**；路径不一致：**0 条** | 生产库 `core_menus` 与 registry 对比 |
| DB 有 **122 个菜单分组**，其中 **51 个分组只有 1 条菜单**；前端实际只消费 **10 个域组 + 35 个模块** | DB `core_menu_groups` 与 [moduleTiers.ts](file:///Users/air/TOPEMS/apps/web/src/config/moduleTiers.ts#L129-L200) 对比 |
| 权限目录 1109 个码，后端仅声明 593 个，两者交集 **133 个**；后端独有 **460 个**、目录独有 **976 个** | 生产 `public.core_permissions` 与 `svc/**/*.rs` 的 `security(...)` 扫描 |
| 17 个业务服务完全没有 `require_permission` 调用；仅 11 个服务有 | 端点级权限中间件缺失面 |
| 30 条菜单对应页面没有静态 API 引用，其中 13 个是 mock/占位实现、4 个是空壳设置页、3 个是空仪表盘、1 个为硬编码演示数据 | 页面源码扫描 |
| 25 组同名菜单跨模块重复；`mes` 内部“生产看板”重复 1 次 | 菜单名精确重复统计 |
| 生产库 1345 张表，存在无服务/无入口的遗留 schema | `analytics`(18)、`report`(1)、`rs`(24)、`core`(15)、`unified_core`(3)、`mail`(2)、`notification`(1) 等 |

**结论：不能把“能点开页面”当作功能闭环。当前是“导航骨架完整、权限与数据底座各自为政”。**

---

## 二、方法与证据

1. 解析 35 个前端模块配置：模块 meta、`navItems`、`routes`、路由常量、别名、路径常量（含 `paths.ts`、嵌套常量）。
2. 以生产库只读查询为准（SSH + `psql` 只读 SELECT）：`public.core_menus` 423 行、`core_menu_groups` 122 行、`core_permissions` 1109 行、1345 张表；本地 dev 库仅 184 条菜单，不作为权威。
3. 扫描 `svc/**/*.rs`：`.route("...")`、`security(("BearerAuth" = ["..."]))`、`require_permission`。
4. 页面 → API：页面直接 import + 一层本地 import 的 `@/api`、`@/services` 文件，抽取 `apiClient.<domain>.<method>('path')`。
5. 局限：静态扫描无法覆盖运行时动态拼接 URL、网关重写、宏生成路由；报告中的“疑似双前缀”“无 API”均标注为静态证据，需联调复核。

---

## 三、总量与结构统计

| 指标 | 数值 |
|---|---|
| 前端菜单总数 | **449** |
| 业务模块数 | **35** |
| 一级业务域组 | **10**（生产制造、供应链、财务、人力资源、研发、质量、设备资产、平台管理、数据分析、协同办公） |
| 菜单呈现层级 | **3 层**：域组 → 模块 → 菜单项（模块内还有 NavGroup 折叠层） |
| 单个模块下最多菜单 | **39**（mes） |
| 单个域组下最多模块 | **4**（供应链、数据分析、协同办公） |
| 前端路由对象 | **522**（去重 path+code） |
| 生产库菜单 | **423**，`parent_id` 全为空 → **DB 侧是 0 层平铺** |
| 生产库菜单分组 | **122**，51 个分组仅 1 条菜单 |
| 生产库表总数 | **1345** |

### 菜单规模 Top 10 模块

| 模块 | 菜单数 | 路由数 | 生产 DB 行数 |
|---|---:|---:|---:|
| mes 制造执行 | 39 | 41 | 39 |
| wms 仓储物流 | 26 | 34 | 26 |
| erp 企业资源 | 23 | 24 | 23 |
| hrm 人力资源 | 21 | 25 | 21 |
| pdm 产品数据 | 21 | 21 | 21 |
| admin 系统管理 | 20 | 22 | 20 |
| scm 供应链 | 20 | 20 | 20 |
| finance 财务 | 19 | 24 | 19 |
| qms 质量管理 | 19 | 28 | 19 |
| rd 研发管理 | 17 | 20 | 17 |

---

## 四、对应矩阵说明

CSV 每行 = 一个菜单项，列定义：

| 列 | 含义 |
|---|---|
| `domain_group` / `domain_code` | 一级业务域组（中文名 / code） |
| `module` / `module_name` | 模块 code / 中文名 |
| `menu_code` / `menu_name` / `path` / `permission` | 菜单项、中文名、前端路径、前端权限码 |
| `route_found` / `route_code` / `route_perms` | 是否命中路由、路由 code、路由 `requiredPermissions` |
| `page_file` / `page_exists` | 页面组件文件、文件是否存在 |
| `api_endpoints` / `api_domains` / `api_paths` | 页面静态引用的 API 端点数量、API 域、端点样例 |
| `svc` / `api_prefix` / `schemas` | 对应后端服务、API 前缀、预期 schema |
| `db_prod_present` / `db_path` / `db_perm` / `db_group` | 生产库是否存在、DB 路径、DB 权限码、DB 分组 |

> 说明：`api_paths` 最多记录 40 个端点，用于定位“页面→API”证据；`api_endpoints` 是去重计数，不代表运行时实际全部调用。

---

## 五、断链清单（按类型）

### 5.1 有菜单无路由：0

449 条菜单全部命中路由；此前人工怀疑的 3 条（`admin-account`、`report-viewer`、`wms-inbound`）经复核为路由别名/类型断言，已排除，不是断链。

### 5.2 有路由无页面：0（注册表内）

35 个模块的 522 个路由对象均能解析到页面文件；没有“路由指向不存在组件”的情况。

### 5.3 前端有菜单 / 生产 DB 无记录：26（**P0**）

DB 为默认权威，且 [GlobalLayoutV3.tsx](file:///Users/air/TOPEMS/apps/web/src/layouts/GlobalLayoutV3.tsx#L139-L148) 对 DB 中不存在的子项执行 `Boolean(dbItem)` 过滤：

| 模块 | 缺失条数 | 代表菜单 |
|---|---:|---|
| `bi` 数据决策 | 12 | 分析概览、报表中心、对比分析、空间分析、数据源管理、权限管理 |
| `im` 即时通讯 | 2 | 消息概览、会话管理 |
| `mobile` 移动端 | 12 | 移动工作台、移动库存、移动审批、移动设置等 |

影响：生产环境走 DB 菜单时，`bi` 与 `im` 两个模块 **整组消失**；`mobile` 在 Web 侧本来就被隐藏，但 DB 仍应作为移动端菜单权威。这与“菜单总数约 423、前端 449”的差额完全对应。

### 5.4 有页面无 API：30 条菜单，其中 21 条是占位/空壳

| 类型 | 数量 | 代表菜单（真实名称） | 证据 |
|---|---:|---|---|
| mock/占位返回 | 13 | `admin` 银行账户、`admin` 插件管理、`ai` 提示词管理、`asset` 资产调拨、`doc` 知识库、`integration` 集成设置/集成概览、`plugin` 插件市场/插件上传、`notification` 消息概览、`rd` 研发总览、`scm` 采购总览、`hrm` 人力总览 | `mock`、`MOCK`、`placeholder`、`queryFn: async () => true` |
| 空壳设置页 | 4 | `mes` 质检模板、`mes` BOM版本策略、`mes` APS配置、`wms` FIFO 策略 | 页面仅 `sections={[]}`、`actions={[]}` |
| 空仪表盘 | 3 | `asset` 资产概览、`oa` 办公概览、`plugin` 插件概览 | `stats/charts/quickActions` 全为空数组 |
| 硬编码演示报表 | 1 | `report` 报表设计器 | 页面内硬编码 `task-001` 等演示 ID |

其余 9 条页面通过共享组件或 hooks 间接取数，静态扫描未识别到 API，归入“需联调复核”，不直接判为断链。

### 5.5 有 API 无对应表 / 有表无入口

**无持久化表的 API 面**：`monitor` 59 个路由，生产库仅有 `public.monitor_settings`、`public.monitor_thresholds` 两张表，其余端点应为运行时指标聚合或代理，不需要业务表；`plugin-registry` 61 个路由，业务数据主要落在 `public` 与 `plugin_*` 小 schema，属插件元数据，可接受。

**有表无入口的遗留 schema（生产库）**：

| schema | 表数 | 判断 |
|---|---:|---|
| `analytics` | 18 | 服务实际 `SEARCH_PATH = "bi, public, shared"`，见 [svc/analytics/src/main.rs](file:///Users/air/TOPEMS/svc/analytics/src/main.rs#L32-L32)；该 schema 无任何入口 |
| `report` | 1 | 报表模块由同一个 analytics 服务提供，实际读 `bi`，此 schema 无入口 |
| `rs` | 24 | 仓库内无 `svc/rs`，无模块、无路由、无菜单 |
| `core` | 15 | 历史核心库；当前由 `unified-core` / `iam` / `public` 承担 |
| `unified_core` | 3 | 与 `unified-core` 命名重复，非当前主 schema |
| `mail` / `notification` | 2 / 1 | `communication` 服务实际使用 `communication` schema；`im/mail/notification` 作为子路由而非独立 schema |
| `shared` / `storage` | 1 / 1 | 基础设施表，非业务入口 |

这类表不是“必须删”，但必须先决定：归档、迁移到主 schema、还是明确标注为内部基础设施。否则“有表无入口”会持续扩大。

### 5.6 菜单权限码与后端权限门不一致（**P0**）

生产权限目录与后端声明的交集极低：

| 集合 | 数量 |
|---|---:|
| `public.core_permissions` 权限码 | **1109** |
| 后端 `security(BearerAuth=[...])` 声明的权限码 | **593** |
| 两者交集 | **133** |
| 仅目录存在（后端不校验） | **976** |
| 仅后端存在（目录中无此码，若严格校验必然拒绝） | **460** |
| 前端 448 个菜单权限码在目录中存在 | **448 / 448** |
| 前端菜单权限码与后端声明精确匹配 | **109 / 448（24%）** |

模块级前缀错配（前端模块权限 vs 后端 security 前缀）：

| 前端模块 | 前端权限前缀 | 后端服务 | 后端权限前缀 | 判断 |
|---|---|---|---|---|
| `bi`、`report` | `bi:`、`report:` | `analytics` | `analytics:` | 典型命名错配；报表无独立后端服务 |
| `admin`、`iam`、`workflow`、`doc`、`automation` | `admin:`、`iam:`、`workflow:`、`doc:`、`automation:` | `unified-core` | `unified-core:` | 一个后端承载 5 个前端模块，权限码不通用 |
| `im`、`notification` | `im:`、`notification:` | `communication` | `communication:` | 同上 |
| `master` | `master-data:` | `master-data` | `master_data:` | 连字符 vs 下划线 |
| `plugin` | `plugin:` | `plugin-registry` | `plugin-registry:` | 目录名与权限码不一致 |
| `asset` | `asset:` | `erp` | `erp:` | asset 是 ERP 子能力 |
| `oa` | `oa:` | `portal` | `portal:` | 同上 |
| `aps` | `mes:aps...` | `mes` | `mes:` | 前缀能对上，但资源粒度不同 |

**端点级权限中间件覆盖**：`require_permission` 仅出现在 11 个服务（`unified-core` 55、`finance` 44、`ai` 21、`plugin-registry` 14、`server` 6、`portal` 6、`communication` 2、`analytics` 2、`search`/`qms`/`lims`/`ehs` 各 1）。`mes`、`erp`、`hrm`、`crm`、`scm`、`srm`、`wms`、`pdm`、`pm`、`rd`、`tms`、`gis`、`mobile`、`integration`、`monitor`、`ticket`、`master-data` **完全没有端点级权限调用**，主要依赖模块接入或租户中间件。

具体样例：

| 菜单 | 前端权限码 | 路由权限 | 问题 |
|---|---|---|---|
| `ai` 治理看板 | `ai:governance:read` | `ai:dashboard:read` | 同一菜单两套码 |
| `erp` 销售订单 | `erp:sales_order:read` | `erp:sales:read` | 资源名不一致 |
| `mes` 生产订单 | `mes:production_order:read` | 后端声明 `mes:production:read` | 菜单能显示，后端校验可能拒绝 |
| `finance` 预算明细 | `finance:budget:read` | 后端声明 `finance:read` | 粒度不一致 |
| `crm` RFM分析 | `crm:rfm:read` | 后端声明 `crm:read` | 同上 |

同时，DB 菜单里的 `permissions` 字段与前端 registry 也有 **72 条**不一致（`mes` 15、`wms` 11、`qms` 8、`scm` 8、`hrm` 6、`finance` 5、`pdm` 5、`pm` 5、`crm` 4 等）。而 UI 渲染只消费 DB 的 `titleKey/order/path/icon`，不消费 DB 权限码 → **config、DB、后端三套权限源**，改任何一套都不会形成闭环。

### 5.7 模块命名错配

| 前端模块 | 后端目录 | API 前缀 | DB schema | 备注 |
|---|---|---|---|---|
| `bi` / `report` | `svc/analytics` | `/api/bi` | `bi` | 目录名 analytics、前缀 bi、权限 analytics:* |
| `notification` / `im` | `svc/communication` | `/api/communication` | `communication` | 子路由 `/notification/*`、`/im/*`、`/mail/*` |
| `master` | `svc/master-data` | `/api/master-data` | `master_data` | 权限 `master_data:*` |
| `plugin` | `svc/plugin-registry` | `/api` | `public` + `plugin_*` | 权限 `plugin-registry:*` |
| `asset` | `svc/erp` | `/api/erp` | `erp` | 前端独立模块，后端无独立服务 |
| `oa` | `svc/portal` | `/api/portal` | `portal` + `public` | 同上 |
| `aps` | `svc/mes` | `/api/mes` | `mes` | `/api/aps` 兼容层已退役 |
| `admin` | `svc/unified-core` | `/api/core` | `iam` + `public` | 无独立 admin 服务 |
| `monitor` | `svc/monitor` | `/api/monitor` | `public` | 无独立 schema |
| `registry` | 无 | 无 | 无 | 仅存在 `modules/registry` 目录，未进入路由/菜单 |

**notification 路径疑似双前缀（静态证据，需联调确认）**：前端 `notification` baseURL 是 `/api/communication/notification`（[runtime.ts](file:///Users/air/TOPEMS/apps/web/src/config/runtime.ts#L78-L78)），后端实际路由是 `/api/communication/notification/notifications`、`/api/communication/notification/channels`（[communication/src/main.rs](file:///Users/air/TOPEMS/svc/communication/src/main.rs#L54-L104)）。因此：
- 调用 `/notifications/unread-count` → 正确；
- 调用 `/notification/channels`（`api/notification/channel.ts` 等）→ 实际变成 `/api/communication/notification/notification/channels`，多一层 `/notification`；
- 共 **62 个** `apiClient.notification` 调用以 `/notification...` 开头，需逐个核对。

---

## 六、菜单统计：重复与语义重叠

### 6.1 精确同名（25 组，跨模块）

| 菜单名 | 出现位置 |
|---|---|
| 银行账户 | `admin` /admin/bank-account、`erp` /erp/bank-account |
| 数据字典 | `admin` /admin/dictionary、`erp` /erp/dict-management |
| 数据库管理 | `admin` /admin/database、`erp` /erp/database-management |
| 审计日志 | `admin` /admin/audit-log、`erp` /erp/audit-log |
| 供应商管理 | `erp`、`scm`、`srm`、`wms` 四处 |
| 财务报表 | `erp` /erp/financial-report、`finance` /finance/reports |
| 应收应付 | `erp`、`finance` |
| 预算管理 | `erp`、`finance` |
| 客户管理 | `crm`、`erp` |
| 物料管理 | `erp`、`pdm`、`rd` |
| 采购订单 | `erp`、`scm` |
| 车辆管理 | `erp`、`oa`、`tms` |
| 公告管理 | `erp`、`oa` |
| 组织架构 | `hrm`、`iam` |
| 合同管理 | `hrm`、`pm`、`srm` |
| 绩效管理 | `hrm`、`srm` |
| 知识库 | `ai`、`doc` |
| 知识图谱 | `ai`、`master` |
| 流程设计器 | `automation`、`workflow` |
| 版本管理 | `master`、`pdm` |
| 配方管理 | `pdm`、`rd` |
| 批次管理 | `pdm`、`wms` |
| 权限管理 | `bi`、`iam` |
| 消息概览 | `im`、`notification` |
| 生产看板 | `mes` 内部重复（`/mes/production-kanban`、`/mes/production-dashboard`） |

### 6.2 语义重叠（不精确同名但功能相近）

- **报表/分析类**：`bi`（报表中心、报表设计器）、`erp`（财务报表）、`finance`（财务报表、合并报表、合并报表中心）、`hrm`（人事报表）、`mes`（报工报表）、`pm`（项目报表）、`aps`（计划达成分析）、`crm`（RFM 分析）、`master`（血缘分析）等 19 个“报表”菜单、22 个“分析”菜单。
- **设置/配置类**：`admin`（系统设置、配置调试、限流配置）、`ai`（AI 设置）、`integration`（集成设置、映射配置）、`mobile`（移动设置）、`monitor`（监控设置）、`notification`（消息设置）、`finance`（审批配置）、`mes`（APS配置）、`pdm`（产品配置）、`qms`（检验标准配置）。
- **审批类**：`finance`（审批配置、费用审批）、`mobile`（移动审批）、`pdm`（文档审批流）、`workflow`（审批管理）。
- **库存类**：`erp`（库存管理）、`mobile`（移动库存）、`scm`（库存周转）、`wms`（库存查询、库存报表、库存周转分析、库存阈值设置）。
- **35 个 `*-dashboard`**：在侧边栏被统一隐藏（[GlobalLayoutV3.tsx](file:///Users/air/TOPEMS/apps/web/src/layouts/GlobalLayoutV3.tsx#L139-L141)），但 DB 与路由仍保留，形成“菜单统计中的幽灵项”。

### 6.3 层级与“过长”的真实来源

- 一级不是 35 个模块，而是 10 个域组（已做过一次收敛）。
- 真正过长的是 **三级**：`mes` 39 项、`wms` 26 项、`erp` 23 项、`hrm/pdm` 21 项；模块内虽有 `NavGroup`，但仍是一次性展开整个模块的 39 项。
- DB 侧还有 122 个分组，其中 51 个单条分组，说明“菜单分组元数据”本身也碎片化，但没有被前端消费。

---

## 七、菜单优化方案

### 方案 A：统一菜单元数据源（基础治理，低风险）

**做什么**
1. 以 `config` 为唯一“菜单结构源”，DB 只存“租户可见性 / 排序 / 文案覆盖”，不再存 122 套业务分组。
2. 补齐 26 条缺失菜单（`bi` 12、`im` 2、`mobile` 12），或明确在租户模块激活中关闭，不能再让“前端有、DB 无”导致静默隐藏。
3. 把 DB 的 122 个 `group_id` 收敛为 10 个域组 code；单条分组（51 个）合并到所属模块组。
4. 保留 `?menu_authority=config` 作为回滚开关。

**改动面**：`database/migrations/*menu*`、`core_menu_groups` 数据、`apps/web/src/api/core/menus.ts`、`GlobalLayoutV3.tsx` 的 DB 字段消费。
**影响范围**：生产菜单接口返回结构；所有租户的侧边栏。
**风险**：中。DB 菜单变更会影响线上可见性；但可用 `menu_authority=config` 立即回退。
**收益**：消除 26 条隐藏菜单、132 条名称漂移、72 条权限漂移中的结构性部分。

### 方案 B：语义收敛与去重（中风险，收益最大）

**做什么**（用真实菜单名举例）

| 重叠组 | 收敛建议 |
|---|---|
| `admin` 银行账户 / 数据字典 / 数据库管理 / 审计日志 vs `erp` 同名 4 项 | `admin` 作为唯一入口；`erp` 四项改为只读跳转或删除，保留 301 重定向 |
| `erp` / `scm` / `srm` / `wms` 供应商管理 | `srm` 为供应商主数据权威；`scm` 保留采购视角；`wms` 只读“供应商管理”；`erp` 删除重复入口 |
| `erp` / `finance` 财务报表、应收应付、预算管理 | 全部收口到 `finance`；`erp` 保留财务总账入口并链接到 `finance` |
| `crm` / `erp` 客户管理 | `crm` 为权威；`erp` 改为“客户查询”只读入口或删除 |
| `erp` / `pdm` / `rd` 物料管理 | `pdm` 为物料/产品数据权威；`erp`、`rd` 只读引用 |
| `erp` / `scm` 采购订单 | `scm` 为采购执行权威；`erp` 删除重复采购订单 |
| `hrm` / `pm` / `srm` 合同管理 | 按语义拆分：`hrm` 劳动合同、`pm` 项目合同、`srm` 供应商合同；菜单名改为“劳动合同/项目合同/供应商合同” |
| `mes` 生产看板重复 | 合并为 1 项，保留 `/mes/production-kanban`，`/mes/production-dashboard` 做重定向 |
| 35 个 `*-dashboard` | 统一从 DB 菜单表移除，仅保留模块 landing 路由（不再计入 449） |

**改动面**：路由 redirect、菜单 seed、权限码别名、书签兼容。
**影响范围**：用户书签、角色权限分配、审计日志中的旧路径。
**风险**：中高。删除入口可能影响习惯与外部链接；必须保留旧 path 的 301/前端 redirect，至少一个版本周期。
**收益**：菜单可从 449 收敛到约 400；消除最明显的“同一功能四个入口”。

### 方案 C：渐进式披露 + 搜索 + 角色精简（低风险，体验收益快）

**做什么**
1. 一级固定 10 个域组；二级模块默认折叠，仅当前模块自动展开；三级 `NavGroup` 默认只展开第一组。
2. 顶部固定 6 个“常用”：`mes` 生产看板、`mes` 工单管理、`scm` 采购订单、`wms` 库存查询、`workflow` 审批管理、`notification` 消息中心。
3. 全局命令面板（Ctrl/Cmd+K）搜索 449 条菜单，支持中文名、code、路径；最近访问 5 条。
4. 角色预设包：一线主管（mes/wms/qms）、计划员（aps/scm/wms）、财务（finance/erp）、HR（hrm）、系统管理员（admin/iam/integration/plugin），结合 `useTenantModules` 的 `activeDomains` 做模块级精简。
5. 首屏可见项从“10 组 + 35 模块 + 当前模块 39 项”降到“10 组 + 6 常用 + 当前模块 1 组”。

**改动面**：`GlobalLayoutV3.tsx`、`SideRail.tsx`、`NavigationRegistryV2.getSidebarNavGrouped`、i18n 文案；不动路由与权限。
**影响范围**：纯前端交互。
**风险**：低。主要风险是可发现性下降，用搜索与“常用”补偿。
**收益**：不删任何菜单也能把首屏扫读成本降一个量级。

### 推荐路线

**A（先修数据源）→ B（分模块去重）→ C（交互收敛）**，不建议直接做 B 的删除。

1. **第 1 阶段（P0，1–2 天）**：补齐 26 条 DB 菜单；修 `notification` 双前缀；修 2 条路由权限码；合并 `mes` 重复生产看板。
2. **第 2 阶段（P1）**：建立“权限码单一来源”——后端从 `core_permissions` 生成校验宏，17 个无权限调用的服务先补 `require_module_access` 或端点码；前端只消费一套码。
3. **第 3 阶段（P2）**：按方案 B 逐模块做重定向式收敛（先 `admin/erp` 4 项、供应商 4 项、财务 3 项）。
4. **第 4 阶段（P3）**：方案 C 上线搜索、常用、角色预设。

### 推荐目标分组示例（真实菜单名）

```
生产制造
  制造执行(mes)     生产看板 / 生产订单 / 工单管理 / 报工报表 / OEE分析
  仓储物流(wms)     库存查询 / 入库管理 / 出库管理 / 库存报表
  高级排程(aps)     生产计划 / 物料计划 / 计划达成分析

供应链
  供应链(scm)       采购订单 / 采购合同管理 / MRP 计划
  供应商关系(srm)   供应商管理 / 供应商准入 / 供应商评估
  运输管理(tms)     运输订单 / 车辆管理
  客户管理(crm)     客户概览 / 客户管理 / RFM 分析

财务
  财务(finance)     财务报表 / 应收应付 / 预算管理 / 费用审批
  企业资源(erp)     总账 / 凭证 / 固定资产（采购订单、客户管理、供应商管理、物料管理不再重复挂载）

平台管理
  系统管理(admin)   用户管理 / 角色权限 / 审计日志 / 数据字典
  主数据治理(master) 数据资产目录 / 数据质量 / 知识图谱
  集成/插件        集成中心 / 插件市场

协同办公
  流程引擎(workflow) 审批管理 / 流程设计器
  项目管理(pm)       项目概览 / 任务看板 / 项目合同
  消息中心(notification) 消息概览 / 通知模板 / 渠道管理
  OA 办公(oa)        公告管理 / 车辆管理
```

---

## 八、优先修复清单（按严重度）

| 优先级 | 事项 | 证据/入口 | 建议 |
|---|---|---|---|
| P0 | `bi` 12 条、`im` 2 条菜单生产 DB 缺失，DB 权威下整组隐藏 | `core_menus` 423 vs registry 449 | 补 seed 或明确关闭租户模块 |
| P0 | `notification` 62 个调用疑似双 `/notification` 前缀 | [runtime.ts](file:///Users/air/TOPEMS/apps/web/src/config/runtime.ts#L78-L78) vs [communication main.rs](file:///Users/air/TOPEMS/svc/communication/src/main.rs#L54-L104) | 统一 baseURL 或统一路径前缀，联调验证 |
| P0 | 权限目录/后端/前端三套码，交集仅 133 | `core_permissions` 1109、后端 593 | 先修 analytics/bi、master_data/master-data、unified-core 五模块、communication 两模块 |
| P1 | 17 个服务无端点级权限调用 | `svc/**/*.rs` | 至少补模块级 `require_module_access`，再按资源补码 |
| P1 | 13 个占位页、4 个空壳设置页、3 个空仪表盘 | 见 5.4 | 上线前标注“建设中”或从菜单隐藏 |
| P1 | `analytics`/`report`/`rs`/`core`/`unified_core` 遗留 schema | 生产库 1345 表 | 制定归档/迁移清单，禁止新表落入遗留 schema |
| P2 | 25 组同名菜单、`mes` 生产看板重复 | 见第六节 | 按方案 B 做重定向式收敛 |
| P2 | 122 个 DB 分组、51 个单条分组 | `core_menu_groups` | 收敛到 10 个域组 |

---

## 九、附：关键源码位置

- 导航注册表：[NavigationRegistryV2.ts](file:///Users/air/TOPEMS/apps/web/src/lib/navigation/NavigationRegistryV2.ts)
- 布局与 DB 菜单消费：[GlobalLayoutV3.tsx](file:///Users/air/TOPEMS/apps/web/src/layouts/GlobalLayoutV3.tsx#L131-L210)
- 菜单权威开关：[useMenuAuthority.ts](file:///Users/air/TOPEMS/apps/web/src/hooks/useMenuAuthority.ts#L6-L20)
- 域组定义：[moduleTiers.ts](file:///Users/air/TOPEMS/apps/web/src/config/moduleTiers.ts#L129-L200)
- 菜单 DB 接口：[menus.ts](file:///Users/air/TOPEMS/apps/web/src/api/core/menus.ts#L29-L29)
- 生产菜单 DDL/CRUD：[handlers.rs](file:///Users/air/TOPEMS/svc/unified-core/src/modules/menu/handlers.rs#L272-L334)
- analytics 实际 schema：[main.rs](file:///Users/air/TOPEMS/svc/analytics/src/main.rs#L32-L32)
- 通知路由：[main.rs](file:///Users/air/TOPEMS/svc/communication/src/main.rs#L54-L104)

> 本报告为只读审计产物；未改动任何项目源码、Git 状态或数据库。
