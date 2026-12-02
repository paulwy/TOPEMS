# 种子数据（Seed Data）全面审计报告

| 项目 | 内容 |
|---|---|
| 审计对象 | `C:\tywork\topems0929\topems` 仓库内全部种子数据资产 |
| 审计日期 | 2026-12-01 |
| 审计方式 | 静态审计（只读）。未连接数据库、未执行任何 seed / DDL / 部署脚本 |
| 覆盖范围 | `database/seeds`（9 个）、`database/migrations` 内 seed/backfill（46 个）、运行时自举（向导 / `seed_dict_data`）、演示与测试夹具、部署链路与基线快照 |
| 总体结论 | **当前种子体系不具备“可重复、可回滚、可多租户复用”的工程属性，不建议把 `--reset-db` / `--seed-*` 作为上线或交付步骤；需先修复 2 个 P0 与 8 个 P1** |

---

## 一、结论摘要

### 1.1 分维度结论

| 维度 | 结论 | 关键指标 |
|---|---|---|
| 数据正确性 | 部分演示数据违反业务状态机与勾稽关系 | 3 处非法状态值、2 处数量/合格率自相矛盾 |
| 幂等性 | 静态种子重放不安全 | 9 个种子中 3 个无任何守卫，重跑必报错 |
| 原子性 | 种子链路无事务、失败不中止 | 9 个种子仅 1 个有 `BEGIN`；部署 psql 未加 `ON_ERROR_STOP` |
| 租户隔离 | 种子普遍缺少 RLS 通道与租户约束 | 6/9 种子未设 GUC；3 组回填 `UPDATE` 无租户过滤 |
| 环境隔离 | 演示数据进入了生产迁移链 | 1 个 demo seed 作为前向迁移自动应用 |
| 结构契约 | 种子目标表与现行权威表脱节 | 角色写 `iam.roles` 空壳表，并引用已删除列 |
| 依赖顺序 | 依赖前置数据但无校验 | 岗位依赖部门、菜单依赖菜单组，缺失时静默 0 行 |
| 可维护性 | 硬编码 ID/租户严重 | 迁移 27 个文件、种子 8 个文件硬编码 `…0001` |
| 治理 | 无清单、无 owner、无回滚、无门禁 | 种子回滚 0/9；CI 仅拦“运行期写权限码” |
| 多租户开通 | 新租户无任何业务种子 | 字典/单位/科目仅覆盖默认租户 |

### 1.2 问题计数

| 等级 | 数量 | 含义 |
|---|---:|---|
| P0 | 2 | 阻断：按现有步骤初始化会得到错误或不可用的权限/字典数据 |
| P1 | 8 | 严重：静默失败、跨租户写、演示入生产、新租户空白 |
| P2 | 7 | 中等：数据自洽性、状态机、判重口径、时效性 |
| P3 | 5 | 轻微：可维护性、文档漂移、命名与约定 |

### 1.3 五个最需要先处理的问题

1. **角色种子写错表**：`database/seeds/default_roles.sql` 写 `iam.roles`（迁移已定性为“空壳旧表”），并 `UPDATE iam.users.role_id`；该列已被 `20261126170000` 删除。结果是 3 个内置角色不落授权链，且语句报错被 psql 吞掉。
2. **字典三套口径互相冲突**：SQL 种子 6 类/24 项、Rust `seed_dict_data` 70+ 类/379 项、生产基线 7 类/24 项；`core_dict_types.code` 是**全局唯一**，SQL 种子无 `ON CONFLICT`，重跑必冲突；Rust 种子写 nil 租户，在 FORCE RLS 下对普通租户**不可见**。
3. **部署链路静默失败**：`deploy-prod.sh` 的 psql 调用没有 `-v ON_ERROR_STOP=1`；`--reset-db` 先 `TRUNCATE ... CASCADE` 再逐个 `psql -f` 灌种子，任一文件失败仍打印“seed 完成”并以退出码 0 结束，可能留下“表在、数据空”的半初始化库。
4. **演示种子进入迁移链**：`20261201020000_scm_inventory_demo_seed.sql` 是可被 `apply-forward.sh` 自动应用到生产的 demo 数据，快照日期固定为 `2026-11-30`，与“演示数据不进生产”的既定口径冲突。
5. **演示种子跨租户改数**：`seed_demo_business_data.sql` 的 3 组回填 `UPDATE` 只按 `code` 匹配、不带 `tenant_id`；以 superuser 执行会改到其他租户同码数据，以普通账号执行则被 RLS 挡成 0 行——同一脚本两种破坏方式。

---

## 二、审计范围与资产清单

### 2.1 种子数据分层（沿用现有治理文档的 L1–L4 口径，并补充 L0/L5）

| 层 | 定义 | 位置 | 是否默认执行 | 本次结论 |
|---|---|---|---|---|
| L0 结构/权限字典 | 权限码、菜单、角色绑定等“系统骨架” | `database/migrations/*seed*`、`init/03` | 是（迁移链） | 大体可用，但存在双播种与口径漂移 |
| L1 基线种子 | 部门、岗位、角色、字典、系统参数 | `database/seeds/*.sql` | 仅显式 `--seed-*` / `--reset-db` | **P0/P1 集中区** |
| L2 迁移内种子/回填 | 版本演进中补数据、补列、补租户 | `database/migrations/*seed*/*backfill*` | 是 | 幂等性尚可（31/34 有守卫），回滚覆盖低（7/46） |
| L3 运行时自举 | 初始化向导、启动期字典种子 | `svc/hrm/src/modules/setup.rs`、`svc/master-data/src/modules/dict/seed.rs` | 向导按用户操作；字典种子**当前无调用方** | 向导质量较好；字典种子有设计缺陷 |
| L4 演示种子 | 供应商/物料/采购/设备/工单/质检 | `seeds/seed_demo_*.sql`、`20261201020000` | 手动；后者随迁移自动 | **越界进生产 + 数据自相矛盾** |
| L5 测试夹具 | e2e、单测、CI 种子 | `scripts/dev/seed-e2e-core.sql`、`database/test/iam_test_data.sql`、`scripts/dev/ensure-tenant-users-seed.sh` | CI/本地 | 租户字段缺失、弱口令、硬编码租户 |

### 2.2 规模统计（静态解析结果）

| 指标 | L1 静态种子 | L2 迁移内种子/回填 |
|---|---:|---:|
| 文件数 | 9 | 46 |
| `INSERT` 语句数 | 51 | 172 |
| 含 `INSERT` 的文件 | 9 | 34 |
| 有幂等守卫（`ON CONFLICT` 或 `WHERE NOT EXISTS`） | 6 / 9 | 31 / 34 |
| **无任何守卫**（重跑必冲突/重复） | **3 / 9** | 3 / 34 |
| 显式 `BEGIN` 事务 | 1 / 9 | 5 / 46（sqlx 迁移本身逐版本包裹） |
| 配套 `.rollback.sql` | **0 / 9** | **7 / 46**（全库共 202 个回滚文件） |
| 硬编码默认租户 `…0001` 的文件 | 8 / 9 | 27 / 46 |

> 统计方法：对每个 `.sql` 做关键字计数（`INSERT INTO` / `ON CONFLICT` / `WHERE NOT EXISTS` / `BEGIN;` / `app.tenant_id` / `00000000-0000-0000-0000-000000000001`），并与 `database/rollback/<同名>.rollback.sql` 是否存在做匹配。完整逐文件矩阵见附录 A。

### 2.3 未纳入本次审计

- 数据库实际行数与约束状态（未连库；行数引用 `database/baseline/baseline_20261105235700_data.json` 的基线快照）。
- 各环境实际执行账号的角色属性（是否 `superuser` / `bypassrls`），这直接决定种子能否写进 FORCE RLS 表。
- 前端初始化向导的交互细节（仅审后端 `setup.rs` 的落库逻辑）。

---

## 三、执行链路

### 3.1 四条写入路径

| 路径 | 入口 | 覆盖内容 | 事务/失败语义 | 主要风险 |
|---|---|---|---|---|
| A. 版本迁移 | `scripts/migration/apply-forward.sh --prod` / `sqlx migrate` | 46 个 seed/backfill + `20261201020000` 演示库存 | sqlx 逐版本事务；失败中止 | 演示数据随版本进生产 |
| B. 生产部署种子 | `scripts/deploy-prod.sh --reset-db` / `--seed-departments|positions|roles|dict|settings` | 9 个 L1 种子中的 5 个 | **无事务、无 `ON_ERROR_STOP`** | 静默失败、半初始化 |
| C. 运行时自举 | 初始化向导 `setup.rs`；`seed_dict_data`（当前无调用方） | 公司/部门/岗位/初始化状态；平台字典 | 单请求事务、批量预校验 | 字典写 nil 租户不可见 |
| D. 手动/测试 | `psql -f seeds/seed_demo_*.sql`、`seed-e2e-core.sql`、`ensure-tenant-users-seed.sh` | 演示与夹具 | 无事务（W13 除外） | 误跑生产、跨租户、弱口令 |

### 3.2 关键结论

1. **A 与 B 存在职责重叠**：`20261020000025_hrm_seed_default_org_init_status.sql` 与 `setup.rs` 都在写 `hrm.initialization_status`，前者按 `organization_id`，后者按 `(tenant_id, step_name)`。
2. **B 的失败语义不成立**：`PSQL_PROD_PREFIX="$PSQL_PATH -U $DB_USER -d $DB_NAME"`（`deploy-prod.sh:246/248`）没有 `-v ON_ERROR_STOP=1`；psql 默认遇 SQL 错误继续执行并返回 0。
3. **B 依赖执行账号特权**：`hrm.departments/positions/initialization_status`、`erp.*`、`public.core_dict_*` 均已 `FORCE ROW LEVEL SECURITY`，而 6/9 个种子**不设** `app.tenant_id` / `app.rls_system`。只有 `superuser` 或 `bypassrls` 账号才能写入；换成普通业务账号即“执行成功、零行落库”。
4. **L4 没有真正的“开关”**：SQL 演示文件靠“不执行”隔离；`20261201020000` 没有任何环境判断，随迁移必然执行。

---

## 四、分维度审计结果

### D1 数据正确性与业务一致性

| 检查项 | 结果 | 证据 |
|---|---|---|
| 采购订单状态 | **不合规**：`completed` 不在 `pending/approved/cancelled` 集合内 | `seed_demo_business_data.sql:68`；`svc/erp/src/modules/purchase_order_status.rs:20` |
| 质检状态 | `cancelled` 不在状态迁移图内（不可达状态） | `seed_demo_qms_inspections.sql:33`；`svc/qms/src/util.rs:128-135` |
| 质检结果勾稽 | `pending_audit` 行 `result=qualified` 但 `unqualified_quantity>0` | 同文件 `:25`（3 件）、`:27`（2 件） |
| 数量勾稽 | `QC-2026-1020`：`quantity=18`、`qualified=10`、`unqualified=NULL`，合计缺 8 | 同文件 `:31` |
| 合格率 | 多条 `qualification_rate` 为 `NULL`，与已填数量不匹配 | 同文件 `:31`、`:33` |
| 金额勾稽 | 通过：`128500+12850=141350`；`86500+8650-2000=93150`；`45200+4520=49720` | `seed_demo_business_data.sql:49-71` |
| 库存勾稽 | 通过：`available+reserved=quantity`，`qty*price=total_amount` 全部成立 | 同文件 `:104-148` |
| 工位状态 | `available` 与 `active` 语义重叠，代码注释明确称其为“历史种子值” | `seed_demo_mes_data.sql:48`；`svc/mes/src/modules/work_station_status.rs:3-5` |
| 设备状态 | `status` 与 `operating_status` 写成同一个值，语义重复 | `seed_demo_mes_data.sql:20-25` |
| 冗余字段 | `production_orders.order_number` 与 `order_no` 写同值 | 同文件 `:35-38` |

### D2 幂等与可重放

| 文件 | 守卫方式 | 重放结果 |
|---|---|---|
| `default_dict_data.sql` | 无 | 第二次执行触发 `core_dict_types.code` 唯一冲突（或主键冲突），整条 `INSERT` 失败 |
| `standard_departments.sql` | 无（固定 UUID） | 第二次执行全部主键冲突 |
| `standard_positions.sql` | 无（固定 UUID） | 同上 |
| `default_roles.sql` | `ON CONFLICT (code) DO UPDATE` | 幂等成立（但写错表，见 P0-1） |
| `system_settings.sql` | `ON CONFLICT (tenant_id, setting_key) DO NOTHING` | 幂等成立，且与基线 4 行一致 |
| `seed_demo_business_data.sql` | `NOT EXISTS`（不带租户） | 同租户可重放；跨租户同码会误判为“已存在” |
| `seed_demo_mes_data.sql` | `NOT EXISTS`（不带租户） | 同上 |
| `seed_demo_qms_inspections.sql` | `ON CONFLICT (inspection_no) DO NOTHING` | 幂等成立，但示例值永不更新，时间会“冻结” |
| `seed_w13_company_scope_rehearsal.sql` | `ON CONFLICT DO UPDATE` + `BEGIN` | 整体可复位；但 T1 租户用 `DO NOTHING`，改名不生效（见 D8） |

结论：**“幂等可重放”在文件注释中是普遍承诺，在实现上只有 6/9 真正成立，且其中 2 个是“跨租户误判型幂等”。**

### D3 原子性与失败传播

1. L1 种子由多个独立 `psql -f` 调用串行执行，**没有跨文件事务**；中途失败无法回滚。
2. `--reset-db` 的实际顺序是：`TRUNCATE hrm.initialization_status/initialization_logs/positions/departments/companies/employees CASCADE`（`deploy-prod.sh:278-287`）→ 迁移 → 灌种子（`:304-309`）→ 打印“seed 完成”（`:310`）。种子阶段失败时，库已处于“表在、数据空”。
3. `psql` 无 `ON_ERROR_STOP`，`set -e` 只捕获进程退出码，**SQL 错误不算失败**。
4. `--seed-settings` 的变量未在参数区初始化（`:86-90` 缺 `SEED_SETTINGS`），但 `[ "" = true ]` 在 `set -e`（无 `-u`）下为假，行为上仍可用；属于一致性问题，不构成故障。

### D4 租户隔离与 RLS

1. 6/9 个 L1 种子不设任何 GUC（`default_dict_data`、`default_roles`、`standard_departments`、`standard_positions`、`system_settings`、`seed_demo_business_data`），在 FORCE RLS 表上只能靠账号特权写入。
2. `seed_demo_mes_data.sql:11`、`seed_demo_qms_inspections.sql:13` 使用会话级 `SET app.tenant_id = '…0001'`：脚本结束后连接仍携带该 GUC；若复用连接（连接池/长会话）会污染后续语句。
3. `seed_demo_business_data.sql` 的 3 组回填 `UPDATE`（`:74-83`、`:86-89`、`:92-101`）没有 `tenant_id` 谓词：
   - superuser 执行 → 跨租户改同码行（数据污染）；
   - 普通账号执行 → RLS `USING` 过滤为 0 行（静默无效）。
4. 判重 `NOT EXISTS` 同样不带租户：`erp.suppliers/materials/purchase_orders/inventory`（`:12/27/53/111` 等）、`mes.equipment/production_orders/work_stations/work_orders`（`:27/40/51/62`）。其他租户占用同码时，目标租户**一行也不会插入**。
5. 字典模型本身口径矛盾：`core_dict_types.code` 全局唯一（`004_dict.sql:3`），但 `core_dict_items` 带 `tenant_id`，等于“类型不可按租户区分、条目可按租户区分”。

### D5 环境隔离

1. `20261201020000_scm_inventory_demo_seed.sql` 是**演示库存**，却在 `database/migrations` 内，属于 `apply-forward.sh` 的自动执行范围；文件仅用“任一批次快照已存在则跳过”做守卫，没有 `current_database()` 或环境变量判断。
2. 该迁移写入固定快照日 `2026-11-30`、固定仓库 UUID 与 `demo_seed` 备注，数据在今天（12-01）已过期。
3. MES / QMS 演示文件头直接给出对生产库执行的命令（`psql -d topems_prod -f …`，`seed_demo_mes_data.sql:7`、`seed_demo_qms_inspections.sql:9`），与“演示数据不进生产”的治理口径相反。
4. 唯一做了环境守卫的是 W13 演练种子（`current_database() ~* 'prod'` 抛异常，`:26-32`），可作为模板。

### D6 结构契约（种子 vs 现行权威表）

| 对象 | 种子写法 | 现行事实 | 结论 |
|---|---|---|---|
| 角色 | `INSERT INTO iam.roles …` + `ON CONFLICT (code)` | `iam.roles` 被迁移定性为“空壳旧表”；授权权威是 `public.core_roles`（**无 `code` 列**，唯一键 `name`） | **写错表**，P0 |
| 用户-角色 | `UPDATE iam.users SET role_id = …` | `iam.users.role_id` 已于 `20261126170000:60-63` 删除 | **引用已删列**，P0 |
| 字典 | 固定 6 类/24 项、固定 UUID、`tenant_id=…0001` | 另有 Rust 70+ 类/379 项；生产基线 7 类/24 项 | 三源冲突，P0 |
| 部门 | `organization_id = …0001`（= 租户 ID），`company_id` 为空 | `hrm.departments` 的 `organization_id` 默认 `…0001` 且**无外键**，公司维度由 `company_id` 表达 | 公司归属缺失，P1 |
| 初始化状态 | `organization_id` 匹配 | 运行时按 `(tenant_id, step_name)` 唯一键 | 双口径，P2 |
| 采购订单状态 | `completed` | 仅 `pending/approved/cancelled` | 非法值，P2 |

补充：`database/init/06_iam_schema.sql:1355-1366` 的 `iam.roles` 是 `name UNIQUE`、无 `code`；而 `20260716000000_create_iam_base_tables.sql:13-26` 是 `code NOT NULL UNIQUE`。同一张旧表存在两套 DDL 口径，进一步说明它已不在权威链上。

### D7 依赖顺序与前置条件

| 种子 | 前置依赖 | 缺失时的行为 |
|---|---|---|
| `standard_positions.sql` | `hrm.departments` 中 23 个固定 UUID 部门 | 外键/主键不匹配 → 逐条报错（被 psql 吞掉） |
| `default_dict_data.sql` | `core_dict_types` 无同名 code（跨租户） | 唯一冲突 → 0 行 |
| `default_roles.sql` | `core_permissions` 已有对应权限码 | `DO` 块会 `RAISE EXCEPTION`（仅校验 `iam.roles`，校验对象本身错误） |
| `seed_demo_business_data.sql` | 3 家供应商先于采购单、5 种物料先于库存 | 顺序正确；但 `supplier_id` 靠 `SELECT … WHERE code` 取，跨租户时取错 |
| `20261129190000_menu_seed_ehs_dict.sql` | `core_menu_groups` 存在 `ehs_business`（`tenant_id IS NULL`） | `SELECT … FROM` 返回 0 行 → **静默不插菜单**，无异常 |
| `seed_w13_…` | 演练库（库名不含 `prod`） | 有显式异常守卫（良好实践） |

菜单类种子普遍采用 `INSERT … SELECT … FROM 组表 WHERE 组存在`，缺组时“成功但零行”，属于最难发现的失败模式。

### D8 可维护性

1. **硬编码**：27/46 个迁移、8/9 个种子直接写死 `00000000-0000-0000-0000-000000000001`；W13 写死 4 个租户 UUID 与 7 个公司 UUID。
2. **ID 段约定隐式**：部门 `1111…`、岗位 `2222…`、角色 `3333…`、字典 `4444…`，但无文档、无校验；e2e 夹具又使用 `1111-4111-8111…`，与部门段重叠。
3. **W13 自洽性缺陷**：T1 复用默认租户用 `ON CONFLICT (id) DO NOTHING`（`:39-41`），但期望 `code='w13-t1'`；若默认租户已存在，改名/改码不会生效，后续断言与注释不一致。
4. **会话级 GUC**：`SET app.tenant_id`（非 `set_config(..., true)`）会残留，违背“事务级、不跨请求泄漏”的既定约定。
5. **全有或全无守卫**：`seed_dict_data` 用 `COUNT(*) WHERE category='system' > 0` 直接整体跳过（`:32-41`），新增字典类永远补不进去；同时测试注释写“70 个类型”（`:1011`），与文档“73 类/379 项”不一致。

### D9 治理与文档

1. `database/seeds/` 无 `README`、无清单、无 owner、无“生效版本/最后一次验证时间”。
2. `docs/deploy-production.md:284-303` 只列 4 个种子（漏 `system_settings.sql` 与 3 个演示文件），并称字典“6 类，26 项”——其自带表格逐项相加是 **24 项**（3+4+4+5+4+4），与基线 24 项一致，文档数字自相矛盾。
3. 同文档 `:310-313` 的验证示例仍使用退役主机 `192.168.110.115` 与弱口令 `admin123`；`database/init/README.md` 虽已加废弃警示，仍保留 `admin123`、`shared` schema 等历史指引。
4. 回滚覆盖：L1 种子 0/9、L2 种子 7/46；全库 202 个回滚文件对应 900+ 迁移，整体覆盖率约 21%。
5. 门禁只覆盖“运行期不得 `INSERT INTO core_permissions`”（`lefthook.yml:142-152`），**没有任何针对 seeds 的幂等/租户/状态值/文档一致性检查**。

### D10 多租户开通

| 资产 | 播种范围 | 新租户后果 |
|---|---|---|
| 字典（SQL） | 仅 `…0001` | 新租户无任何基础字典 |
| 计量单位 `20261201003000` | 仅默认租户 | 单位换算/采购计量缺失 |
| 财务科目与期间 `20261020000005` | 仅默认租户 | 新租户无科目表、无会计期间 |
| 初始化状态 | 默认租户 + 向导 | 新租户靠向导补，尚可 |
| 部门/岗位 | 走 `--seed-*` 手工 | 新租户需重复手工执行，且易与向导数据重复 |

结论：产品是多租户模型，但种子是**单租户一次性脚本**；缺少“租户开通（tenant provisioning）”统一入口。

---

## 五、问题清单

### P0（阻断，2 项）

| 编号 | 问题 | 位置 | 影响 |
|---|---|---|---|
| P0-1 | 角色种子写 `iam.roles` 空壳表，并 `UPDATE iam.users.role_id`（列已删除） | `seeds/default_roles.sql:32-72`、`:75-78`、`:112-119`；`migrations/20261126170000_drop_iam_users_legacy_columns.sql:8-18,60-63` | 3 个内置角色不落 `core_roles`；角色管理页与实际授权链不一致；语句报 `42703` 被吞，脚本仍显示成功 |
| P0-2 | 字典三套口径冲突；SQL 种子无幂等守卫且 `code` 全局唯一；Rust 种子写 nil 租户 | `seeds/default_dict_data.sql:19-31`；`migrations/004_dict.sql:3`；`svc/master-data/src/modules/dict/seed.rs:26-41,50-76`；`migrations/20261107000008_dict_tenant_isolation_strict.sql:43-52` | 字典 seed 重跑必冲突；若跑 Rust 种子，字典对租户不可见；任何租户都无法拥有同 code 的自定义字典类型 |

### P1（严重，8 项）

| 编号 | 问题 | 位置 | 影响 |
|---|---|---|---|
| P1-1 | 部署 psql 无 `ON_ERROR_STOP`，无事务；reset 先清库后灌种子 | `scripts/deploy-prod.sh:246,278-310` | 种子失败仍“成功”，留下半初始化库；`CASCADE` 通过跨模块外键扩散，无逐表清单 |
| P1-2 | 演示库存作为前向迁移自动应用，无环境守卫，快照日期固定 | `migrations/20261201020000_scm_inventory_demo_seed.sql` | 生产出现演示库存与假批次；数据随日期失真 |
| P1-3 | 演示种子回填 `UPDATE` 无租户过滤（3 组） | `seeds/seed_demo_business_data.sql:74-101` | superuser 下跨租户改数；普通账号下静默 0 行 |
| P1-4 | 标准部门以 `organization_id=tenant_id` 落库，`company_id` 为空 | `seeds/standard_departments.sql`；`migrations/20261120235900_hrm_schema_canonical.sql:177-178` | 公司维度过滤时标准部门“不属于任何公司”；`organization_id` 无外键，脏值不可发现 |
| P1-5 | 新租户无种子（字典/单位/科目仅默认租户） | `seeds/default_dict_data.sql`；`migrations/20261201003000_master_data_uoms_seed.sql`；`migrations/20261020000005_finance_seed_default_accounts_periods.sql` | 新租户开通后功能空转，需人工补数据 |
| P1-6 | 测试夹具 7/10 条 `INSERT` 缺 `tenant_id`；设备状态 `available` 非法 | `scripts/dev/seed-e2e-core.sql:41-73`；`svc/mes/src/modules/equipment_status.rs:15` | 夹具落 0/nil 租户行，RLS 下不可见；设备列表状态解析为 `None` |
| P1-7 | 无种子质量门禁、无回滚（0/9、7/46） | `lefthook.yml:142-152`；`database/rollback/` | 回归不可自动发现；出错只能整库恢复 |
| P1-8 | 种子不设 RLS 通道，隐式依赖 superuser/bypassrls | 6/9 个 L1 种子；FORCE RLS 于 `20261121100000:968-980`、`20261120235900:777-801`、`20261107000008:57-58` | 换执行账号即“成功但零行”，故障不可复现 |

### P2（中等，7 项）

| 编号 | 问题 | 位置 |
|---|---|---|
| P2-1 | 采购订单 `status='completed'` 非法（枚举仅 3 值），注释仍称“覆盖状态流转” | `seeds/seed_demo_business_data.sql:45,68`；`svc/erp/.../purchase_order_status.rs:20` |
| P2-2 | 质检演示数据自相矛盾：`pending_audit` + `qualified` + 不合格数>0；`cancelled` 不可达；合格率 `NULL` | `seeds/seed_demo_qms_inspections.sql:25,27,31,33`；`svc/qms/src/util.rs:128-135` |
| P2-3 | 判重 `NOT EXISTS` 不带租户，跨租户同码导致 0 行插入 | `seed_demo_business_data.sql:12,27,53,111`；`seed_demo_mes_data.sql:27,40,51,62` |
| P2-4 | 演示数据用静态绝对日期，订单 `in_progress` 但计划结束日已过期 | `seed_demo_mes_data.sql:35-38`；`20261201020000` 快照 `2026-11-30` |
| P2-5 | 演示标记不统一：仅采购单 `remark` 前缀“演示数据：”，库存/工单等无标记 | `seed_demo_business_data.sql:51,60,69` vs `:104-148` |
| P2-6 | 岗位-部门语义错配：前后端工程师挂“软件工程组”，注释称“IT 部” | `seeds/standard_positions.sql`；`seeds/standard_departments.sql` |
| P2-7 | 初始化状态双播种：迁移按 `organization_id` 判重，运行时按 `(tenant_id, step_name)` 唯一键；迁移注释称“无唯一索引”已过时 | `migrations/20261020000025_hrm_seed_default_org_init_status.sql:1-12,45-50`；`migrations/20260810000003_v69_unify_organization_id.sql:142-163`；`svc/hrm/src/modules/setup.rs` |

### P3（轻微，5 项）

| 编号 | 问题 | 位置 |
|---|---|---|
| P3-1 | 硬编码 UUID/租户：迁移 27 个文件、种子 8 个文件；W13 写死 4 租户/7 公司 | 见附录 A 与 `seed_w13_…:39-70` |
| P3-2 | 文档漂移：`deploy-production.md` 漏 5 个种子、字典“26 项”实为 24、示例用 `admin123` 与退役主机；`init/README` 仍留历史步骤 | `docs/deploy-production.md:284-313`；`database/init/README.md:5-9` |
| P3-3 | 种子目录无 README/清单/owner；MES/QMS 文件头直接给出 `-d topems_prod` 执行命令 | `database/seeds/`；`seed_demo_mes_data.sql:7`；`seed_demo_qms_inspections.sql:9` |
| P3-4 | 命名与 ID 段无约定文档：`default_/standard_/seed_demo_/seed_w13_` 混用；`1111/2222/3333/4444` 段隐式 | `database/seeds/` |
| P3-5 | 会话级 `SET` 残留、字典“全有或全无”守卫、测试注释 70 类/文档 73 类不一致 | `seed_demo_mes_data.sql:11`；`dict/seed.rs:32-41,1011`；`docs/database/prod-dict-seed-replay-plan-2026-11-06.md:23` |

---

## 六、重点问题详述

### 6.1 P0-1：角色种子写错表，且引用已删除列

**调用链**

```
deploy-prod.sh --seed-roles | --reset-db
  → psql -f seeds/default_roles.sql
      → INSERT INTO iam.roles (code, permissions, is_system, ...)   ← 空壳旧表
      → UPDATE iam.users SET role_id = ...                          ← 列已被删除
      → SELECT username, role_id FROM iam.users                     ← 列已被删除
  → psql 打印错误但退出码 0，脚本打印“默认角色 seed 完成”
```

**事实依据**

- `20261126170000_drop_iam_users_legacy_columns.sql:8-10` 明确写：`role_id uuid 为旧单角色外键列（FK → 空壳旧表 iam.roles），真实多角色绑定走 public.core_user_roles`。
- 同迁移 `:60-63` 删除 `role_id`；`:66-77` 断言列必须不存在。
- `20261024000014_portal_admin_role_seed.sql:15-18` 勘察结论：`iam.core_roles` **无 `code` 列**，唯一键为 `core_roles_name_key (name)`。
- 运行期创建角色写 `public.core_roles`：`svc/unified-core/src/modules/iam/role.rs:303`。

**影响**

1. `super_admin / dept_manager / employee` 三个“系统内置角色”在权威表 `core_roles` 中不存在，文档承诺的部门经理/员工权限不生效。
2. `admin` 不会被绑定到任何 `core_*` 角色（仅靠 `is_superuser` 兜底），后续给普通用户授权时需要另建角色。
3. 每次执行都会产生两条 `42703 undefined_column` 错误，被 psql 吞掉，运维无法从日志/退出码发现。

**修复方向**

- 角色种子改按 `name` 写 `public.core_roles`（系统角色 `tenant_id = nil`），权限绑定写 `core_role_permissions`（参照 `20261023000002`、`20261024000014` 的写法）。
- 删除 `UPDATE iam.users` 与末尾 `SELECT role_id`；如需给 admin 绑角色，走 `core_user_roles`。
- 若要保留 `code` 语义，需先在 `core_roles` 增列并回填，再统一迁移；不建议继续在 `iam.roles` 上做增量。

### 6.2 P0-2：字典三套口径 + 全局唯一 + nil 租户

**三套口径**

| 来源 | 类 | 项 | 租户 | 幂等 |
|---|---:|---:|---|---|
| `database/seeds/default_dict_data.sql` | 6 | 24 | `…0001` | 无 |
| `svc/master-data/.../dict/seed.rs` | 70+（测试注释 70，文档 73） | 379（文档） | **nil** | 有，但“全有或全无” |
| 生产基线 `baseline_20261105235700_data.json` | 7（含测试残留） | 24 | `…0001` | — |

**冲突机理**

1. `core_dict_types.code` 是 `UNIQUE` 全局约束（`004_dict.sql:3`）。SQL 种子用固定 UUID `4444…` 插入 6 类，**没有 `ON CONFLICT`**；生产基线已有 `gender` 等 6 类（另 1 条测试残留），重跑必然主键或唯一键冲突，整条语句 0 行。
2. Rust 种子 `INSERT` 显式绑定 `PLATFORM_TENANT_ID`（`= Uuid::nil()`，`lib/shared-db/src/scope.rs:49`），字典项也写 nil；而字典表策略为“系统通道或 `tenant_id` 精确相等”（`20261107000008:43-52`）。普通租户请求的 GUC 是 `…0001`，**看不到 nil 行**。
3. 文档称“seed 固定 `…0001` 写入”，与代码绑定 nil 不符（`prod-dict-seed-replay-plan-2026-11-06.md:54,94`）。这说明口径在文档与代码之间已经分叉。

**影响**

- 字典 seed 在当前生产库上不可重放；`--seed-dict` 是“打印成功但零变更”。
- 若切换到 Rust 种子补 73 类，租户侧仍看不到，表现为“字典页为空”。
- 类型全局唯一 + 条目租户隔离，使“每个租户一份可定制字典”在模型上不可实现。

**修复方向（需产品决策）**

- 方案 A（推荐）：把 `core_dict_types` 的唯一约束改为 `(tenant_id, code)`，种子按租户写入；平台默认字典用 nil 租户 + 读取时按“租户优先、平台兜底”合并。
- 方案 B：保持全局唯一，则字典只能是平台级只读字典，删除 `items.tenant_id` 的租户语义，禁止租户自定义。
- 无论哪种方案，先统一为**单一权威种子源**（建议迁移链），SQL/Rust 二者保留其一。

### 6.3 P1-1：部署链路的“静默成功”

**证据链**

| 环节 | 代码 | 后果 |
|---|---|---|
| psql 前缀 | `PSQL_PROD_PREFIX="$PSQL_PATH -U $DB_USER -d $DB_NAME"`（`:246`） | 无 `-v ON_ERROR_STOP=1` |
| 清库 | `TRUNCATE hrm.… CASCADE`（`:278-287`） | 先破坏后重建；`CASCADE` 通过跨模块外键扩散 |
| 灌种子 | 5 次独立 `psql -f`（`:304-309`） | 无跨文件事务；前一个失败不影响后一个 |
| 成功提示 | `info "…seed 完成"`（`:310`） | 与真实结果无关 |
| 退出码 | `set -e`（`:26`） | psql 返回 0，脚本继续 |

**典型后果**：`default_roles.sql` 报 `42703`、`default_dict_data.sql` 报唯一冲突、`standard_positions.sql` 报外键缺失，三段全红，但部署输出仍是 5 行“完成”，数据库里部门/岗位/角色/字典可能全部为空。

**修复方向**

1. 所有 psql 调用统一加 `-v ON_ERROR_STOP=1`，并把 seed 段包成 `set -e` 下的顺序执行（已是），确保首个错误即中止。
2. `--reset-db` 改为“先在临时 schema/备份库验证种子，再切换”；至少要在 TRUNCATE 之前做 `pg_dump` 并记录路径。
3. 每个种子文件自带 `DO $$ … ASSERT … $$` 尾校验（行数/关键 code 存在），失败 `RAISE EXCEPTION`。
4. 把 `TRUNCATE … CASCADE` 改为显式表清单 + 逐表确认，避免通过外键扩散到工资、考勤等未预期表。

### 6.4 P1-2：演示库存进入生产迁移链

`20261201020000_scm_inventory_demo_seed.sql` 具备以下特征：

- 位于 `database/migrations`，会被 `apply-forward.sh` 当作普通前向迁移应用；
- 无 `current_database()` 守卫、无环境变量开关；
- 写入固定仓库 UUID（`…0101/…0102`）、固定批次 `B20261130-*`、固定快照日 `2026-11-30`；
- 幂等粒度粗：`IF 任一批次快照存在 THEN 跳过全部`，后续新增 SKU 永远补不进；库存流水又单独按“已有任意流水”判断，两个守卫不同步。

**建议**：将该迁移降级为“运维脚本/演示开关”（例如 `scripts/demo/seed-inventory-demo.sql`），迁移链内如需保留，至少加 `WHERE current_database() !~* 'prod'` 守卫，并把快照日改为相对日期（`current_date - 1`）。

### 6.5 P1-3：演示种子跨租户 UPDATE

三组回填（`seed_demo_business_data.sql:74-101`）分别做：

1. 按 `supplier_name` 回填 `purchase_orders.supplier_id`；
2. 按 `material_code` 回填 `inventory.material_id`；
3. 按 `code` 回填 `materials.safety_stock / unit_price / tax_rate / status`、`suppliers.supplier_type`。

三组都只按业务码匹配，**没有 `tenant_id` 条件**。在 `erp.*` 全部 FORCE RLS 的前提下：

- 以 `topems_prod`（若为 superuser/bypassrls）执行 → 对所有租户中同码的行生效，属于跨租户写；
- 以普通业务账号执行 → `USING` 过滤后 0 行，静默无效，脚本仍报“演示数据就绪”。

**修复**：每条 `UPDATE` 增加 `AND <table>.tenant_id = '…0001'`，或改为 `UPDATE … FROM (SELECT id … WHERE tenant_id=…)`；同时在文件头标注“仅默认租户”。

---

## 七、整改建议

### 7.1 立即（阻断上线，1–2 天）

| 优先级 | 动作 | 验收标准 |
|---|---|---|
| P0-1 | 重写 `default_roles.sql`：写 `core_roles`（按 `name`）+ `core_role_permissions`；删除 `iam.users.role_id` 相关语句 | 空库执行后 `core_roles` 至少有 `admin/super_admin/dept_manager/employee` 语义角色，`core_role_permissions` 有绑定；退出码 0 且无 `42703` |
| P0-2 | 冻结字典多源：选定唯一权威源；把 `core_dict_types` 唯一约束方案定稿（`(tenant_id, code)` 或全局只读） | 同一空库连续执行两次种子，第二次 0 错误、0 新增重复行；租户侧能读到字典 |
| P1-1 | 所有 psql 加 `ON_ERROR_STOP=1`；reset 前强制备份；seed 增加尾部断言 | 人为制造一条冲突，部署必须非 0 退出并停止 |
| P1-2 | 把 `20261201020000` 移出迁移链或加环境守卫 | 生产库执行迁移后 `scm.inventory_snapshots` 无 `demo_seed` 行 |

### 7.2 本周（3–5 天）

1. 给 6 个无 GUC 的种子统一加“系统通道”前缀：
   ```sql
   BEGIN;
   SELECT set_config('app.rls_system','on',true);
   SELECT set_config('app.tenant_id','00000000-0000-0000-0000-000000000001',true);
   …种子语句…
   COMMIT;
   ```
2. `seed_demo_business_data.sql` 三组 `UPDATE` 补 `tenant_id` 谓词；`NOT EXISTS` 判重补租户条件（或改为 `ON CONFLICT (tenant_id, code)`）。
3. 修正演示状态值：`PO-2026-0003` 改 `approved`（或按状态机补 `completed` 前先扩枚举）；QMS 的 `pending_audit` 行 `result` 改 `NULL`/`pending`，并补齐 `qualification_rate` 或显式置空说明；`cancelled` 行改为状态机可达值或删除。
4. `standard_departments.sql` 补 `company_id`（默认公司）或明确“公司无关”的产品口径；同时为 `organization_id` 增加外键或改为可空。
5. e2e 夹具 10 条 `INSERT` 全部补 `tenant_id`；`mes.equipment` 的 `available` 改 `idle`；`iam_test_data.sql` 弱口令改为 CI 随机口令或明确仅本地。
6. 补 `database/seeds/README.md`：清单、owner、执行前置、幂等语义、回滚方式、环境限制。

### 7.3 迭代（2 周内）

1. 建立“租户开通”统一入口（`tenant_provisioning`）：字典、单位、科目、期间、初始化状态一次事务内完成，默认租户与向导共用同一实现。
2. 统一 L1/L2 边界：可复用的基础数据全部进迁移链（带幂等 + 回滚），`database/seeds` 只保留“演示/演练”并明确禁用生产。
3. 建立回滚基线：每个 seed 迁移附 `.rollback.sql`，至少覆盖新增行删除与旧值恢复。
4. 清理文档：`deploy-production.md` 的种子清单/字典项数/验证示例；`init/README.md` 归档到 `docs/archive`。

### 7.4 建议固化的种子规范（10 条）

1. 单文件单事务（`BEGIN … COMMIT`），禁止跨文件依赖事务。
2. 必设 `app.rls_system='on'` + `app.tenant_id`（事务级 `set_config(..., true)`），不依赖账号特权。
3. 所有 `INSERT` 使用 `ON CONFLICT` 或 `WHERE NOT EXISTS`，且判重键必须含 `tenant_id`。
4. 所有 `UPDATE/DELETE` 必须带 `tenant_id` 谓词。
5. 禁止在种子中写死租户 UUID；租户由变量/参数注入，默认值仅在演示文件允许。
6. 状态值必须取自代码枚举（`*_status.rs` 的 `DB_VALUES`），并在种子评审时核对。
7. 演示数据必须有统一标记（独立列 `seed_source='demo'` 或固定 UUID 前缀），并提供一键清除脚本。
8. 演示/演练种子禁止进入 `database/migrations`；进入前必须加 `current_database()` 守卫。
9. 每个种子文件尾部带断言（行数、关键 code、外键完整性），失败即 `RAISE EXCEPTION`。
10. 每个种子必须有 owner、生效版本、最后验证时间；回滚脚本与正向脚本同 PR 提交。

---

## 八、验收清单（可执行）

> 以下命令均为只读或有明确前置条件，请在测试库/演练库执行；不要直接对生产执行。

### 8.1 空库重建后的结构断言

```sql
-- 1) 角色：内置角色必须存在且已绑定权限
SELECT name FROM public.core_roles WHERE deleted_at IS NULL ORDER BY name;
SELECT r.name, count(*) AS perms
FROM public.core_roles r
JOIN public.core_role_permissions rp ON rp.role_id = r.id
WHERE r.deleted_at IS NULL
GROUP BY r.name ORDER BY r.name;

-- 2) 字典：类型/条目数量与租户分布
SET app.rls_system = 'on';
SELECT count(*) AS types, count(*) FILTER (WHERE category='system') AS system_types
FROM public.core_dict_types WHERE deleted_at IS NULL;
SELECT tenant_id, count(*) FROM public.core_dict_types GROUP BY 1;
SELECT tenant_id, count(*) FROM public.core_dict_items GROUP BY 1;

-- 3) 部门/岗位：公司归属与租户
SELECT count(*) AS depts,
       count(*) FILTER (WHERE company_id IS NULL) AS no_company,
       count(DISTINCT tenant_id) AS tenants
FROM hrm.departments WHERE deleted_at IS NULL;
SELECT count(*) AS positions,
       count(*) FILTER (WHERE department_id IS NULL) AS no_dept
FROM hrm.positions WHERE deleted_at IS NULL;

-- 4) 系统参数
SELECT setting_key, setting_value FROM public.core_tenant_settings
WHERE tenant_id='00000000-0000-0000-0000-000000000001' ORDER BY 1;
```

期望：角色数 ≥ 4 且每个角色 permissions > 0；字典 types ≥ 6 且租户分布单一明确；部门 23、岗位 20、`no_company` 为 0（若产品口径要求公司归属）；参数 4 条。

### 8.2 重放验收（同一库连续执行两次）

```bash
psql -v ON_ERROR_STOP=1 -f database/seeds/standard_departments.sql
psql -v ON_ERROR_STOP=1 -f database/seeds/standard_departments.sql   # 第二次必须 0 错误
```

期望：第二次不产生重复行、不报主键/唯一键冲突。当前 `standard_departments`、`standard_positions`、`default_dict_data` 均**不通过**，修复后应全绿。

### 8.3 演示数据隔离验收

```sql
-- 生产库必须为 0
SELECT count(*) FROM scm.inventory_snapshots WHERE note ILIKE '%demo_seed%';
SELECT count(*) FROM erp.purchase_orders WHERE order_no LIKE 'PO-2026-%';
SELECT count(*) FROM qms.qa_quality_inspections WHERE inspection_no LIKE 'QC-2026-%';
```

### 8.4 建议加入 CI 的四条门禁

| 门禁 | 检查内容 | 失败条件 |
|---|---|---|
| seed-idempotency | `seeds/*.sql` 每个 `INSERT` 必须有 `ON CONFLICT` 或 `NOT EXISTS` | 存在裸 `INSERT` |
| seed-tenant | `UPDATE/DELETE` 必须含 `tenant_id`；`NOT EXISTS` 判重键含租户 | 缺失 |
| seed-status | 种子中的状态字面量必须属于对应 `*_status.rs` 的 `DB_VALUES` | 出现未知值 |
| seed-prod-guard | `migrations/*` 中命中 `demo`/`seed_demo` 的文件必须有 `current_database()` 守卫 | 缺失 |

现有 `lefthook.yml:142-152` 的 `perm-seed-guard` 只覆盖“运行期写权限码”，可在此基础上扩展，不必另建体系。

---

## 九、与既有治理文档的关系

| 既有文档 | 已有结论 | 本次审计的补充/修正 |
|---|---|---|
| `docs/database/database-cleanup-system-plan-20261128.md` | 定义 L1–L4、四类冗余、6 项收口条件 | 补充“技术质量”维度：幂等、事务、RLS、状态机、回滚；指出 L4 的“开关默认关”目前**没有实现载体**，`20261201020000` 会随迁移执行 |
| `docs/database/prod-dict-seed-replay-plan-2026-11-06.md` | 字典生产 7 类/24 项，标准种子 73 类/379 项，回灌需系统通道 | 补充代码事实：`seed_dict_data` 绑定 nil 租户，与文档的 `…0001` 不一致；且“任一 system 类存在即跳过”使增量补齐不可行 |
| `docs/deploy-production.md` | 种子参数、3 角色、6 类 26 项、验证方式 | 修正：实际 24 项；种子清单漏 5 个文件；验证示例使用弱口令与退役主机 |
| `database/init/README.md` | 已标注“历史档案、勿执行” | 建议移入 `docs/archive`，避免被当作有效步骤 |
| `baseline_20261105235700_data.json` | 11 表 2277 行、`data_sha256`、PII 复核 | 作为“生产口径”参照；建议把该快照纳入种子对账 CI（roles 15 vs 文档 3、menus 423、perms 986） |

---

## 十、审计局限

1. 本次为静态审计，未连接任何数据库，**未验证**实际行数、约束是否存在、执行账号是否为 superuser/bypassrls。
2. 行数引用 `baseline_20261105235700_data.json`（2026-11-05 快照），与今天可能存在漂移。
3. “重跑必报错”的结论基于表结构定义（主键/唯一键）；若某环境的历史表缺这些约束，表现会变为“重复插入”而非报错，但同样不安全。
4. 前端向导的默认值与交互未纳入；仅审后端落库逻辑。
5. 未对 `SMALLINT`/数值精度、编码、换行符等做逐字节检查。

---

## 附录 A：全量种子资产清单

> 由脚本对 9 个 `database/seeds/*.sql` 与 46 个 `database/migrations/*seed*|*backfill*` 逐文件统计生成；“守卫”为 `ON CONFLICT`/`WHERE NOT EXISTS` 的归类；“GUC”为文件内 `app.tenant_id|app.rls_system` 出现次数。

### A.1 静态种子 SQL（database/seeds，9 个）

| 文件 | 行数 | INSERT | 幂等守卫 | GUC 出现次数 | 事务 | 回滚 | 首个目标表 |
|---|---:|---:|---|---:|---:|---|---|
| `default_dict_data.sql` | 76 | 7 | 无 | 0 | 无 | 无 | `public.core_dict_types` |
| `default_roles.sql` | 120 | 3 | ON CONFLICT | 0 | 无 | 无 | `iam.roles` |
| `seed_demo_business_data.sql` | 148 | 16 | NOT EXISTS | 0 | 无 | 无 | `erp.suppliers` |
| `seed_demo_mes_data.sql` | 69 | 4 | NOT EXISTS | 3 | 无 | 无 | `mes.equipment` |
| `seed_demo_qms_inspections.sql` | 35 | 1 | ON CONFLICT | 3 | 无 | 无 | `qms.qa_quality_inspections` |
| `seed_w13_company_scope_rehearsal.sql` | 316 | 9 | ON CONFLICT | 1 | 有 | 无 | `public.core_tenants` |
| `standard_departments.sql` | 48 | 2 | 无 | 0 | 无 | 无 | `hrm.departments` |
| `standard_positions.sql` | 64 | 8 | 无 | 0 | 无 | 无 | `hrm.positions` |
| `system_settings.sql` | 30 | 1 | ON CONFLICT | 0 | 无 | 无 | `public.core_tenant_settings` |

### A.2 迁移链内种子 / 回填（database/migrations 中匹配 seed·backfill，46 个）

| 迁移版本 | 行数 | INSERT | 守卫 | GUC 出现次数 | 回滚 | 首个目标表 |
|---|---:|---:|---|---:|---|---|
| `20260724000004_seed_module_permissions` | 899 | 39 | OC+NE | 0 | 无 | `core_roles` |
| `20260724000005_seed_module_menus` | 589 | 26 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261015000072_erp_tenant_id_backfill` | 21 | 0 | 无 | 0 | 无 | `erp.customers` |
| `20261015000073_erp_tenant_backfill_all` | 81 | 0 | 无 | 0 | 无 | `—` |
| `20261015000083_rls_insert_tenant_backfill` | 47 | 0 | 无 | 0 | 无 | `—` |
| `20261016000088_backfill_null_tenant_id_seed` | 30 | 0 | 无 | 0 | 无 | `srm.suppliers` |
| `20261016000090_backfill_budgets_null_tenant` | 21 | 0 | 无 | 3 | 无 | `finance.budgets` |
| `20261016000092_backfill_auth_session_tenant` | 54 | 0 | 无 | 3 | 无 | `—` |
| `20261016000095_backfill_mes_production_tenant` | 50 | 0 | 无 | 2 | 无 | `mes.production_orders` |
| `20261020000005_finance_seed_default_accounts_periods` | 95 | 7 | NOT EXISTS | 0 | 无 | `seed_tenant_ids` |
| `20261020000024_iam_seed_missing_gate_permissions` | 69 | 3 | ON CONFLICT | 0 | 无 | `core_permissions` |
| `20261020000025_hrm_seed_default_org_init_status` | 51 | 1 | OC+NE | 0 | 无 | `hrm.initialization_status` |
| `20261021000005_seed_default_tenant` | 28 | 1 | NOT EXISTS | 0 | 无 | `public.core_tenants` |
| `20261023000002_iam_seed_manager_role_permissions` | 66 | 3 | ON CONFLICT | 0 | 无 | `core_permissions` |
| `20261024000014_portal_admin_role_seed` | 46 | 3 | ON CONFLICT | 0 | 无 | `core_permissions` |
| `20261101120000_menu_backfill_orphan_fe` | 166 | 11 | ON CONFLICT | 0 | 无 | `core_menus` |
| `20261102140000_menu_seed_erp` | 56 | 2 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261102150000_menu_seed_tms_asset` | 68 | 4 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261102160000_menu_seed_admin_master_automation_monitor` | 129 | 8 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261102170000_menu_seed_iam_ai_integration_rd_notification_oa` | 185 | 12 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261102180000_menu_seed_gis_plugin_doc_workflow_ticket` | 128 | 10 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261102200000_menu_seed_aps` | 32 | 2 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261103000004_db_governance_pk_backfill` | 491 | 0 | 无 | 0 | 无 | `—` |
| `20261107000013_rls_tenant_isolation_backfilled_7` | 114 | 0 | 无 | 7 | 无 | `—` |
| `20261107000024_finance_admin_seed` | 41 | 2 | NOT EXISTS | 0 | 无 | `public.core_permissions` |
| `20261107000025_seed_menus_batch29` | 418 | 2 | ON CONFLICT | 0 | 无 | `public.core_menu_groups` |
| `20261107000026_seed_asset_categories_batch31` | 100 | 8 | ON CONFLICT | 0 | 无 | `erp.asset_categories` |
| `20261107000030_seed_mdm_supplier_master_batch32` | 74 | 1 | ON CONFLICT | 0 | 无 | `master_data.mdm_suppliers` |
| `20261107000031_supplier_category_dict_and_backfill` | 134 | 1 | ON CONFLICT | 8 | 无 | `master_data.mdm_supplier_categories` |
| `20261107000044_menu_backfill_bi` | 59 | 2 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261107000045_menu_backfill_im` | 46 | 2 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261107000046_menu_backfill_mobile` | 60 | 2 | ON CONFLICT | 0 | 无 | `core_menu_groups` |
| `20261109130000_menu_seed_p3_statutory_reports` | 46 | 2 | ON CONFLICT | 0 | 无 | `public.core_menu_groups` |
| `20261109200000_p5_b4_finance_v52_typmod_backfill` | 246 | 0 | 无 | 0 | 无 | `—` |
| `20261112092000_w7_b4_mes_backfill_tenant_and_quarantine` | 296 | 3 | ON CONFLICT | 5 | 无 | `mes.tenant_backfill_quarantine` |
| `20261115100000_w7_b4_wms_po_snapshot_backfill` | 284 | 0 | ON CONFLICT | 0 | 有 | `—` |
| `20261118125000_seed_module_umbrella_permissions` | 213 | 3 | ON CONFLICT | 0 | 有 | `public.core_permissions` |
| `20261119170000_seed_core_plugin_categories` | 40 | 1 | NOT EXISTS | 0 | 有 | `core.core_plugin_categories` |
| `20261125150000_column_gap_backfill` | 80 | 0 | 无 | 1 | 无 | `—` |
| `20261127240000_rls_business_tables_tenant_backfill` | 174 | 1 | 无 | 0 | 有 | `archive.rls_backfill_tenant_before_20261127` |
| `20261128005000_zero_tenant_business_backfill` | 164 | 1 | 无 | 1 | 有 | `archive.rls_zero_tenant_backfill_before_20261129` |
| `20261129190000_menu_seed_ehs_dict` | 24 | 1 | 无 | 0 | 无 | `core_menus` |
| `20261130000001_seed_scm_supplier_products_menu` | 35 | 1 | ON CONFLICT | 0 | 无 | `core_menus` |
| `20261201000000_rls_catalog_write_guard_and_null_backfill` | 284 | 4 | ON CONFLICT | 8 | 有 | `archive.rls_failclose_before_20261127` |
| `20261201003000_master_data_uoms_seed` | 47 | 1 | NOT EXISTS | 0 | 有 | `master_data.uoms` |
| `20261201020000_scm_inventory_demo_seed` | 119 | 2 | NOT EXISTS | 0 | 无 | `scm.wms_inventory_snapshots` |



## 附录 B：状态值对照表（种子 vs 代码唯一值源）

| 实体 | 列 | 代码定义的合法集合 | 种子实际值 | 判定 |
|---|---|---|---|---|
| `erp.purchase_orders` | `status` | `pending` / `approved` / `cancelled` | `pending` / `approved` / **`completed`** | `completed` 非法 |
| `mes.equipment` | `status` | `idle` / `running` / `maintenance` / `fault` / `scrapped` | `running` / `idle` / `maintenance` | 合法，但 `status` 与 `operating_status` 重复表达同一状态 |
| `mes.work_stations` | `status` | `available` / `active` / `inactive` | `active` ×3、`available` ×1 | 合法但语义重叠；代码注释称 `available` 为“历史种子值” |
| `mes.production_orders` | `status` | `pending` / `released` / `in_progress` / `paused` / `completed` / `closed` / `cancelled` / `planned` | `in_progress` / `completed` / `pending` | 合法 |
| `mes.work_orders` | `status` | 同上（生产订单状态集） | `in_progress` / `completed` | 合法 |
| `qms.qa_quality_inspections` | `status` | 迁移图：`pending→in_progress→pending_audit→completed/rejected`，`rejected→in_progress` | `completed` / `rejected` / `pending_audit` / `in_progress` / `pending` / **`cancelled`** | `cancelled` 不在状态图内，且无入边/出边 |
| `qms.qa_quality_inspections` | `result` | 无 DB CHECK；语义应为 `pending` / `qualified` / `unqualified` | `pending_audit` 行仍写 `qualified` | 与“待审批”语义冲突 |
| `public.core_roles` | `name` | 无 `code` 列；`UNIQUE(name)` | 种子写 `iam.roles.code` | 目标对象不匹配 |

> 值源位置：`svc/erp/src/modules/purchase_order_status.rs:20`、`svc/mes/src/modules/equipment_status.rs:15`、`svc/mes/src/modules/work_station_status.rs:22`、`svc/mes/src/modules/production_order_status.rs:32-41`、`svc/qms/src/util.rs:128-135`。

---

## 附录 C：种子命名与 ID 段现状

| 前缀 | 用途 | 使用位置 | 是否有文档/校验 |
|---|---|---|---|
| `00000000-0000-0000-0000-000000000001` | 默认租户 | 8/9 个种子、27 个迁移 | 无文档，硬编码 |
| `11111111-1111-…` | 部门 | `standard_departments.sql` | 仅注释提及 |
| `22222222-2222-…` | 岗位 | `standard_positions.sql` | 无 |
| `33333333-3333-…` | 角色 | `default_roles.sql` | 无 |
| `44444444-4444-…` | 字典类型/条目 | `default_dict_data.sql` | 无 |
| `10000000-0000-4000-8000-…` | 公司 | `seed_w13_…` | 无 |
| `1111-4111-8111-…` | e2e 业务夹具 | `scripts/dev/seed-e2e-core.sql` | 无，且与部门段重叠 |

命名族现状（建议统一为 `seed_<env>_<domain>_<object>.sql`）：

```
database/seeds/
├── default_dict_data.sql          # default_ 前缀
├── default_roles.sql              # default_ 前缀
├── standard_departments.sql       # standard_ 前缀
├── standard_positions.sql         # standard_ 前缀
├── system_settings.sql            # 无前缀
├── seed_demo_business_data.sql    # seed_demo_ 前缀
├── seed_demo_mes_data.sql
├── seed_demo_qms_inspections.sql
└── seed_w13_company_scope_rehearsal.sql  # seed_w13_ 前缀（演练）
```

---

## 附录 D：本次审计的取证明细（可复现）

### D.1 文件级统计口径

对每个 SQL 文件读取全文后统计：

| 指标 | 正则/判定 |
|---|---|
| `INSERT` 数 | `(?i)INSERT INTO` |
| 幂等守卫 | `(?i)ON CONFLICT`、`(?i)WHERE NOT EXISTS` |
| 事务 | `(?i)\bBEGIN;` |
| RLS GUC | `app\.(tenant_id|rls_system)` |
| 硬编码租户 | 字面量 `00000000-0000-0000-0000-000000000001` |
| 回滚 | `database/rollback/<同名去扩展名>.rollback.sql` 是否存在 |

### D.2 关键代码位置索引

| 主题 | 文件:行 |
|---|---|
| 角色种子 | `database/seeds/default_roles.sql:32-72, 75-78, 112-119` |
| 删除 `iam.users.role_id` | `database/migrations/20261126170000_drop_iam_users_legacy_columns.sql:8-18, 48-63` |
| `core_roles` 无 `code` | `database/migrations/20261024000014_portal_admin_role_seed.sql:15-18` |
| 运行期写 `core_roles` | `svc/unified-core/src/modules/iam/role.rs:303` |
| 字典种子（SQL） | `database/seeds/default_dict_data.sql:19-31` |
| 字典全局唯一 | `database/migrations/004_dict.sql:3` |
| 字典 RLS 策略 | `database/migrations/20261107000008_dict_tenant_isolation_strict.sql:43-52` |
| 字典种子（Rust） | `svc/master-data/src/modules/dict/seed.rs:26-41, 50-76` |
| 平台租户常量 | `lib/shared-db/src/scope.rs:49` |
| 部署 psql 前缀 | `scripts/deploy-prod.sh:246, 248` |
| reset 清库与灌种子 | `scripts/deploy-prod.sh:278-310` |
| 演示库存迁移 | `database/migrations/20261201020000_scm_inventory_demo_seed.sql` |
| 演示业务种子 | `database/seeds/seed_demo_business_data.sql:45-71, 74-101, 104-148` |
| 演示 MES 种子 | `database/seeds/seed_demo_mes_data.sql:11, 20-62` |
| 演示 QMS 种子 | `database/seeds/seed_demo_qms_inspections.sql:13, 20-34` |
| 演练种子守卫 | `database/seeds/seed_w13_company_scope_rehearsal.sql:22-32, 39-49` |
| 采购订单状态枚举 | `svc/erp/src/modules/purchase_order_status.rs:20` |
| 设备状态枚举 | `svc/mes/src/modules/equipment_status.rs:15` |
| 工位状态枚举 | `svc/mes/src/modules/work_station_status.rs:22` |
| 质检状态迁移 | `svc/qms/src/util.rs:128-135` |
| ERP RLS FORCE | `database/migrations/20261121100000_erp_schema_canonical.sql:968-980` |
| HRM RLS FORCE | `database/migrations/20261120235900_hrm_schema_canonical.sql:777-801` |
| 权限种子门禁 | `lefthook.yml:142-152` |
| 生产基线快照 | `database/baseline/baseline_20261105235700_data.json:9-11` |

### D.3 建议的复核命令

```bash
# 1) 找所有无守卫的 INSERT（人工复核）
rg -n "INSERT INTO" database/seeds/*.sql

# 2) 找所有 UPDATE/DELETE 是否带 tenant_id
rg -n "^(UPDATE|DELETE)" database/seeds/*.sql

# 3) 找演示数据是否进了迁移链
rg -l "demo|演示" database/migrations/*.sql

# 4) 检查种子中的状态值与代码枚举是否一致
rg -n "'completed'|'cancelled'|'available'" database/seeds/*.sql

# 5) 检查种子是否设置 RLS 通道
rg -n "app\.(tenant_id|rls_system)" database/seeds/*.sql
```

---

## 附录 E：审计阶段的改动声明

**审计阶段（本报告 v1.0 主体）未修改任何种子 SQL、迁移、脚本或配置**，结论均为静态审计。
审计交付后按第七、八节建议实施的整改，逐项记录在附录 F（其中包含实施过程中新发现的 P1-2b）。

---

## 附录 F：整改实施记录（2026-12-01）

实施原则：只改“可重放、非已应用”的文件；已应用的迁移不改（避免 sqlx checksum 失效），
一律用新增清退迁移处理；所有验证均为静态 + 门禁，**未连接任何数据库执行**。

### F.1 已修改文件

| 文件 | 改动 | 对应问题 |
|---|---|---|
| `database/seeds/default_roles.sql` | 全量重写：写 `public.core_roles`（nil 租户，`ON CONFLICT (name) DO UPDATE`）+ `core_role_permissions` 绑定（`DO NOTHING`）；删除全部 `iam.roles` / `iam.users.role_id` 语句；事务 + 系统通道 GUC + DO 断言（角色数=3、两角色权限非零） | P0-1 |
| `database/seeds/default_dict_data.sql` | 全量重写：6 类型按 `code` UPSERT（`gen_random_uuid()`，不再用固定 `4444…`）；24 条目用 `VALUES` + JOIN 父类型解析 ID，条目租户跟随父类型；`ON CONFLICT (dict_type_id, code)`；DO 断言（6 类 / 每类 ≥3 / 总数 ≥24） | P0-2 |
| `database/seeds/standard_departments.sql` | 事务 + 双 GUC；两条 INSERT 加 `ON CONFLICT (id) DO NOTHING`；新增 23 部门计数断言；补充 `company_id` 为 NULL 的口径注释 | P2-1/P3-1 |
| `database/seeds/standard_positions.sql` | 事务 + 双 GUC；8 条 INSERT 统一 `ON CONFLICT (id) DO NOTHING`；岗位计数断言（≥20）；修正“信息技术部”归属注释（前后端工程师实际挂软件工程组） | P2-1/P3-1 |
| `database/seeds/system_settings.sql` | 事务 + 双 GUC；保留 `(tenant_id, setting_key)` 幂等；新增 4 参数断言 | P3-1 |
| `database/seeds/seed_demo_business_data.sql` | 全量重写：生产库守卫 + 事务 + 租户 GUC；全部 `NOT EXISTS` 补 `tenant_id`；采购单状态 `completed`→`approved`；3 组回填 UPDATE 补租户谓词；库存判重加租户；新增供应商/物料/采购单/库存完整性断言 | P1-2/P1-3/P2-3 |
| `database/seeds/seed_demo_mes_data.sql` | 生产库守卫 + 事务 + 租户 GUC；`NOT EXISTS` 补租户；工站 `WS-03` 状态 `available`→`active`；生产计划日期改为 `CURRENT_DATE ± 偏移`；新增四表行数断言 | P1-2/P2-3/P2-4 |
| `database/seeds/seed_demo_qms_inspections.sql` | 生产库守卫 + 事务 + 租户 GUC；待审批行 `result` 置 NULL、补齐合格率/不合格数；`cancelled` 改 `rejected`；`ON CONFLICT (inspection_no) DO UPDATE` 使旧错数据可被纠正；新增状态机/数量勾稽/合格率一致性断言 | P1-2/P2-2 |
| `scripts/dev/seed-e2e-core.sql` | 7 条缺 `tenant_id` 的 INSERT 全部补齐；`mes.equipment.status` `available`→`idle` | P2-5 |
| `scripts/deploy-prod.sh` | 参数区补齐 `SEED_SETTINGS`；新增 `PSQL_STRICT`（`-v ON_ERROR_STOP=1`）用于重置与全部 seed；重置前 `pg_dump --data-only` 备份并校验非空；seed 后执行汇总校验 SQL | P1-1 |
| `docs/deploy-production.md` §4.5 | 补 `--seed-settings` 与 demo 禁入说明；角色表改为按 `name`（core_roles 无 code）；字典“26 项”→“24 项”；登录示例去 `admin123` 与退役 IP | P2-6 |

### F.2 新增文件

| 文件 | 作用 |
|---|---|
| `database/migrations/20261201200000_scm_purge_demo_seed_data.sql` | P1-2b 清退：仅在库名含 prod/production 时，按精确指纹删除演示合同 `HT-DEMO-T56`（先置空真实订单 `contract_id`）、`PO-INB-T57-*`、`PO-DEMO-T60`、`DA-DEMO-T60`、演示库存快照/流水、`SP-Q-T63-*`；幂等 |
| `database/seeds/README.md` | 种子清单/执行顺序/前置条件/幂等语义/生产限制/回滚/所有权/门禁/待决策 |
| `scripts/ci/check-seed-quality.mjs` | 门禁：E1 缺事务、E2 会话级 SET、E3 非幂等、E4 演示无守卫、E5 废弃 ID 段；W1/W2 提示 |
| `scripts/ci/seed-quality-baseline.json` | 历史遗留演示迁移豁免清单（只减不增） |
| `lefthook.yml`（修改） | 新增 `seed-quality` 钩子，暂存含 `database/{seeds,migrations}/*.sql` 时执行门禁 |
| `.github/workflows/ci.yml`（修改） | 新增 `seed-quality` job（`migration` 或 `ci` 变更时触发，全量跑门禁） |
| `scripts/checks/seed-reconcile.sql` | 只读对账：基线计数 PASS/FAIL、多余角色/字典项清单、`tenant_id` 为空与演示残留统计，结尾 `ROLLBACK` |
| `svc/master-data/src/modules/dict/seed.rs`（修改） | 仅加文档注释：声明 SQL 种子为权威源、收敛期间禁止在此新增字典项（**无行为变更**） |

### F.3 实测门禁结果

```
node scripts/ci/check-seed-quality.mjs
[seed-quality] 检查 41 个文件：0 错误 / 16 提示
```

提示均为历史遗留（`finance_admin_seed` 系统表 DELETE、演示迁移固定日期等），已登记说明。

其他静态验证（无数据库）：

| 检查 | 工具 | 结果 |
|---|---|---|
| 10 个改动 SQL 语句级语法 | `pglast` 8.9 解析 | 全部 OK（PL/pgSQL 块仅校验外层语句） |
| `scripts/checks/seed-reconcile.sql` | `pglast` | 7 条语句 OK |
| `scripts/deploy-prod.sh` | `bash -n`（Git Bash） | 退出码 0 |
| `lefthook.yml` / `.github/workflows/ci.yml` | PyYAML `safe_load` | 解析通过；钩子 `perm-seed-guard`、`seed-quality` |

### F.4 实施中新发现（P1-2b）

审计附录 A.2 只按文件名含 `seed/backfill` 统计，遗漏了同日以“业务演示”命名的 5 个
前向迁移，它们与 P1-2 同性质、且危害更大（会改写真实采购单）：

| 迁移 | 写入的演示对象 | 处理 |
|---|---|---|
| `20261201040000_scm_contract_execution_demo.sql` | 合同 `HT-DEMO-T56` + 明细，并把真实订单挂到该合同 | purge 迁移解除挂接后删除 |
| `20261201050000_scm_po_inbound_demo.sql` | 采购单 `PO-INB-T57-001..003` | purge 删除 |
| `20261201060000_scm_inbound_receipt_demo.sql` | 上述订单明细 + 入库单数量校正 | 随订单一并清退 |
| `20261201080000_scm_delivery_receipt_demo.sql` | `PO-DEMO-T60` + `DA-DEMO-T60` | purge 删除 |
| `20261201100100_scm_supplier_quota_demo.sql` | 供应商报价 `SP-Q-T63-01/02` | purge 删除 |

### F.5 未实施（需决策）

| 项 | 原因 | 建议 |
|---|---|---|
| `core_dict_types.code` 唯一键改 `(tenant_id, code)` | 涉及 schema 迁移与基线快照重建，且决定“多租户可否自定义字典”的产品模型 | 由架构/产品拍板后单独迁移 |
| Rust `seed_dict_data`（70+ 类 / 379 项）下线或委派 SQL | 行为变更需回归启动流程与测试 | **已加废弃/收敛注释**（`svc/master-data/src/modules/dict/seed.rs`）；下线本身待 `master-data` 启动种子改造排期 |
| `hrm.departments.company_id` 自动归属 | 多公司租户下无可靠规则 | 由产品定义归属口径后回填 |
| `hrm.initialization_status` 双播种口径（迁移 vs `setup.rs`） | 需确认初始化流程唯一入口 | 收敛到迁移或应用层之一 |
| 角色/字典的“删除多余项” | 幂等种子只增不删，误加项不会被清理 | **已落地只读对账**：`scripts/checks/seed-reconcile.sql`（报告 + `ROLLBACK`，不写库）；严格清理仍需人工确认后执行 |

### F.6 后续验证清单（需在测试库执行）

1. 空库：迁移到最新 → 按 README 顺序执行 5 个基线 seed → 跑汇总校验 SQL；
2. dev 库：执行 3 个 demo seed 各两遍，确认第二遍 0 新增且断言通过；
3. `bash -n scripts/deploy-prod.sh`；在测试环境跑 `--reset-db` 演练（含备份与严格模式失败注入）；
4. 生产库（灰度前）：确认 `20261201200000` 清退日志中的行数与预期一致，再放开真实流量；
5. 任意环境：`psql -f scripts/checks/seed-reconcile.sql`，确认基线项全 `PASS`、多余项清单与预期相符。

### F.7 第二轮补充实施（无需产品决策的部分）

| 项 | 落地内容 | 验证 |
|---|---|---|
| CI 门禁接入 | `.github/workflows/ci.yml` 新增 `seed-quality` job（`needs: changes`，`migration`/`ci` 变更触发，Node 22 运行门禁） | `ci.yml` YAML 解析通过；job 出现在配置内 |
| 对账缺口 | `scripts/checks/seed-reconcile.sql`（只读）：核心/HRM/字典/参数基线 `PASS/FAIL`；多余角色、多余字典类型与条目逐条列出租户；业务表 `tenant_id` 为空行数；演示残留计数 | pglast 解析 7 条语句通过 |
| Rust 口径发散 | `dict/seed.rs` 增文档注释：SQL 种子为权威源，收敛前禁止新增字典项；不删除代码、不改行为 | 仅注释，无编译风险 |
| 文档同步 | `database/seeds/README.md` 增 §7.1 对账用法；`docs/deploy-production.md` §4.5 修正 | 人工校对 |

仍未动、等主开发/架构回复：`core_dict_types.code` 唯一键模型、Rust 种子的下线/委派、
`company_id` 归属规则、`initialization_status` 双播种收敛。

---

**报告版本** v1.0（含附录 F 实施记录，F.7 为第二轮）  
**生成日期** 2026-12-01  
**审计人** AI 助手（静态审计 + 整改实施）  
**下次建议复核** 附录 F.5 决策落地后，或基线快照更新时


