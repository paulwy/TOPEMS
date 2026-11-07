# W5-A 盘点：shared-constants 与组织字段命名

> 日期：2026-11-07
> 范围：只读盘点（未改代码、未改迁移、未新建迁移）
> 对应 TODO：§6 W5-A / W5-C 前置

## 1. `packages/shared-constants` 现状与决策

### 1.1 事实

| 检查项 | 结果 |
|---|---|
| 目录内容 | 仅 `node_modules/`（残留 `.bin/tsc`、`.bin/tsserver`），**无 `package.json`、无 `src/`、无入口文件** |
| Git 跟踪 | `git ls-files packages/shared-constants` 为空 → 整个目录未被版本控制，仅有本地残留 |
| workspace 声明 | 根 `package.json` 使用 `workspaces: ["apps/*", "packages/*"]`；没有 `package.json` 的子目录不会被 npm 当作 workspace 包 |
| 全仓 import | `from '@topems/shared-constants'` 引用 **0**；`package-lock.json`/`pnpm-lock.yaml`/`yarn.lock` 均无该包条目 |
| 迁移痕迹 | `packages/tokens/src/runtime-constants.ts` 头部注释：「Migrated from the deleted `@topems/shared-constants` package」 |
| 文档残留 | `docs/architecture/code-wiki.md`、`docs/developer/frontend/design-system.md` 仍把 `packages/shared-constants/src/colors.ts` 写为现行目录（已过时） |

### 1.2 选项与推荐

| 选项 | 说明 | 代价 | 风险 |
|---|---|---|---|
| **A. 删除残留目录（推荐）** | 删除未跟踪的 `packages/shared-constants/`（只有 node_modules 残留）；同步修正两处过时文档引用 | 极小 | 无：无 package.json、无引用、未跟踪、迁移已完成 |
| B. 重建为生成包 | 以 DB 字典为权威，生成状态枚举/常量的 TS union（与 W5-B 合并） | 中 | 需要生成脚本、CI 校验、与 Rust 枚举一致性测试 |
| C. 保留占位 | 保留空目录等待未来填充 | 极小 | 持续制造「这里有包」的误判，且目录未跟踪，任何人 clone 后都不存在 |

**推荐 A**。若后续确有跨端常量需求，按选项 B 在 W5-B 中以「DB 字典 → 生成物」重建，而不是恢复旧的空包名。

### 1.3 文档修正项

- `docs/developer/frontend/design-system.md`：Layer 3 已不是 `shared-constants/src/colors.ts`；现行运行时数值常量在 `packages/tokens/src/runtime-constants.ts`（本批已修正）。
- `docs/architecture/code-wiki.md`：共享 TS 包清单与目录树中的 `shared-constants` 条目需在 W6-E 目录收敛时一并移除（本批已加注说明）。

> 注：删除动作不在本批执行。本批只输出结论，删除需按 W5-A 验收口径（install/typecheck 通过、无隐式依赖）单独提交。

## 2. 组织字段映射：`company_id` / `organization_id` / `org_id`

### 2.1 总体结论（先看这里）

| 字段 | 权威语义 | 现状 | 建议归并方向 |
|---|---|---|---|
| `tenant_id` | **租户**（RLS 唯一隔离键；`app.tenant_id`，`TenantContext.tenant_id`） | 迁移中出现 **12,431** 次 | 保留，不改 |
| `company_id` | **法人公司 / 集团法人**（合并报表、银行账户、期初期末余额的核算主体） | 迁移 **45** 次；主要集中在 `erp` 与 `plugin_erp`/`plugin_hrm` 遗留副本 | **保留为独立业务维度**，不得并入 `org_id` |
| `org_id` | **组织层级 / 业务组织**（CRM 销售组织、WMS 组织、HRM 组织树） | 迁移 **112** 次；V69 统一后 CRM/WMS 使用该名 | 保留，作为「组织」维度的唯一名称 |
| `organization_id` | **历史租户别名 / 组织别名**（同一列在不同 schema 语义不同） | 迁移 **303** 次、现存 **18 张表**；V69 已做过一轮收敛但未清底 | 按表逐一定性后，**归并到 `tenant_id` 或 `org_id`**；不新增 |

V69 两条迁移已给出官方口径：

- `database/migrations/20260810000002_v69_rename_company_id_to_org_id.sql`：把 9 张「冗余 `company_id`」表改名为 `org_id`；但明确 **B 类（`consolidation_scope_companies`、`internal_transactions`、`company_relations`）与 C 类（`opening_balances`、`bank_accounts`）保留 `company_id`**，因为其法人语义合法。
- `database/migrations/20260810000003_v69_unify_organization_id.sql`：CRM/WMS 的 `organization_id` → `org_id`（组织层级）；HRM/GIS/AI/SRM/PM/SCM 删除 `organization_id`（`tenant_id` 已回填）；ERP 主 schema 与 public 表 `organization_id` → `tenant_id`（原列实际承担租户语义）。

因此：`company_id` 与 `org_id` 是**两个不同维度**，不能合并；`organization_id` 是待清退的历史名。

### 2.2 字段落点（迁移链证据）

**`company_id`（法人维度，保留）**

| 表 | 迁移 | 说明 |
|---|---|---|
| `erp.assets` | `20260725000000_business_base_tables.sql` | 资产归属法人 |
| `erp.bank_accounts` | `20261007000010_align_missing_columns_selfheal4.sql` | 银行账户所属法人（NOT NULL） |
| `erp.company_relations` | 同上 | `parent_company_id` / `child_company_id` 法人家族树 |
| `erp.consolidation_scope_companies` | 同上 | 合并范围法人 |
| `erp.internal_transactions` | 同上 | `from_company_id` / `to_company_id` 内部交易双方 |
| `erp.opening_balances` | 同上 | 期初余额核算主体 |
| `hrm.departments` / `hrm.positions` | `20260725000000`、`20261007000010` | 与 `org_id` 并存，见 2.3 漂移 |
| `hrm.employees` | `20260725000000` | 员工所属法人 |
| `plugin_erp.assets` | `20260924110000_create_fk_indexes.sql`（索引） | 遗留 plugin 副本 |

**`org_id`（组织维度）**

| 表 | 迁移 | 说明 |
|---|---|---|
| `crm.customers`、`contacts`、`contracts`、`opportunities`、`interactions`、`tags`、`customer_tags` | `20260908000006_crm_datalayer.sql`、`20260918000064_crm_contracts.sql` | 销售组织 |
| `wms.replenishment_suggestions` | `20261007000009_align_orphan_tables_selfheal3.sql` | 仓储组织 |
| `hrm.departments`、`positions`、`employees`、`finance.financial_reports`、`plugin_erp.assets`、`plugin_hrm.positions`、`plugin_hrm.attendance_records`、`public.departments`、`public.employees` | `20260810000002_v69_rename_company_id_to_org_id.sql` | 由 `company_id` 改名而来 |
| `wms.locations`、`batches`、`serial_numbers`、`sync_records`、`discrepancy_records`、`cycle_count_configs` 等 | 各 WMS 迁移/测试 | 与 `tenant_id` 同时存在，值相同（见 2.3） |

**`organization_id`（历史名，现存 18 张表）**

| 表 | 迁移 | 语义推断 |
|---|---|---|
| `finance.accounting_subjects`、`plugin_erp.accounting_subjects`、`plugin_finance.accounting_subjects` | `20260918000051`、`20260826000000`、`20260827000002` | 核算主体/法人（更接近 `company_id`） |
| `mes.equipment`、`equipment_inspection_records`、`equipment_maintenance_records`、`process_routes`、`production_orders`、`production_records`、`work_reports`、`work_stations` | `20260926120000_app_schema_tables.sql`、`20260905000001` | 工厂/组织，与 `tenant_id` 并存 |
| `lims.maintenance_records` | `20260918000019` | 组织/租户（代码中与 `tenant_id` 同值插入） |
| `hrm.attendance_records`、`hrm.initialization_status`、`hrm.companies`、`hrm.departments`、`hrm.positions`、`hrm.initialization_logs` | `20260911000004`、`20261030000001/0002` | 初始化组织 = `DEFAULT_ORG_ID`（与 `tenant_id` 默认值相同） |
| `wms.inbound_orders`、`wms.inventory`、`wms.labor_shifts` | `20260918000028`、`20260918000026`、`20260918000025` | 与 `tenant_id`/`org_id` 同值插入 |
| `crm.customers` | `20260918000052_write_path_round2.sql` | 与 `org_id` 并存，见 2.3 |

### 2.3 已确认的语义漂移（后续改列前必须先核对）

1. **WMS 三列同值**：`wms.cycle_count_configs` 等表的插入语句把 `tenant_id`、`org_id`、`organization_id` 全部绑定同一个 `$2`（`svc/wms/tests/cycle_count_e2e.rs:74` 等）；`svc/wms/src/modules/outbound_order.rs` 还把 `organization_id AS tenant_id` 返回给前端。三列实际都承担租户语义。
2. **HRM 双列并存**：`hrm.departments` / `hrm.positions` 在 `20260810000002` 把 `company_id` 改名为 `org_id`，又在 `20261007000010` 重新 `ADD COLUMN company_id`；`20261030000001/0002` 继续给 `organization_id` 设默认值 → 同一表可能同时存在 `tenant_id`、`org_id`、`company_id`、`organization_id` 中的 3–4 列。
3. **ERP 双副本**：`erp.assets` 用 `company_id`（法人），`plugin_erp.assets` 用 `org_id`（V69 改名结果），同一业务对象在两个 schema 语义名不同。
4. **CRM 双列**：`crm.customers` 先由 `20260908000006` 建 `org_id`，又由 `20260918000052` 增加 `organization_id`，需核对哪一列是写路径权威。
5. **代码引用面**：`company_id` 153 处、`organization_id` 230 处、`org_id` 383 处（`svc`/`lib`/`apps` 的 `.rs`/`.ts`/`.tsx` 文本命中，含测试），说明改列会同时影响前后端与测试。

### 2.4 推荐归并方案（供 W5-C 改列依据）

| 阶段 | 动作 | 前置 |
|---|---|---|
| 0 | 对 18 张 `organization_id` 表逐表定性：标记为 `T`（租户别名）或 `O`（组织）或 `C`（法人） | 只在本地/克隆库 `\d` 核对最终列，prod 保持只读 |
| 1 | `T` 类：`organization_id` 归并到 `tenant_id`；保留双读过渡，新增写路径只写 `tenant_id` | W2-B 同表完成；需回填与回滚脚本 |
| 2 | `O` 类：`organization_id` 归并到 `org_id`；HRM 先消除 `company_id` 重复列 | 产品确认 HRM 组织/法人口径 |
| 3 | `C` 类：保留独立 `company_id`，不改名；补充注释与 `docs/database/database-design.md` 字段字典 | 无 |
| 4 | 新增门禁：新代码禁止新增 `organization_id`（lint/SQL 检查基线化） | W6 接线 |

**明确不做**：不把 `company_id` 合并进 `org_id`（违反 V69 对 B/C 类的保留决定）；不在本批创建任何迁移或修改历史迁移字节。
