# 数据层缺陷审计（2026-12-15）

审计对象：`TOPEMS` 本地开发库 `127.0.0.1:5432/topems`（PostgreSQL 18.4）+ 磁盘迁移链 + 种子/字典/枚举资产生成链。
口径：全部只读查询，未执行任何 DDL/DML；未连接任何 `*_prod` 库。

库内实测规模：**1144 张表 / 916 张带 `tenant_id` / 4143 个索引 / 988 条 RLS 策略 / 迁移账本 1160 行 / 磁盘迁移 1155 个文件**。

---

## 一、结论分档

| 档 | 主题 | 条数 |
|---|---|---|
| P0 | 跨租户越权（租户管理员=平台超管、`x-tenant-id` 不校验） | 1 |
| P1 | 租户隔离的结构缺口（无 tenant 索引 / 全局唯一键 / 跨租户 FK / 可空 tenant_id / 硬编码默认值） | 5 |
| P1 | 审计表 RLS 实质失效、迁移链不可重建、单号生成会撞号 | 3 |
| P1 | 字典双源与新建租户空白、金额用浮点 | 2 |
| P2 | 索引冗余、软删唯一键、updated_at 无触发器、状态词表碎片、约束未验证 | 6 |

---

## 二、P0：租户管理员就是平台超管

**现象**：新建租户的 onboarding 直接把管理员写成平台超级用户。

- `svc/unified-core/src/modules/tenant/handlers.rs:475` — `INSERT INTO iam.users (..., is_superuser) VALUES (..., TRUE)`
- 同文件 `:491` — 把该用户挂到**全局** `superadmin` 角色（`core_roles.name` 全局唯一，注释 `:421-423` 承认这是 MVP 妥协）
- `lib/shared-auth/src/middleware/tenant.rs:595` — `is_superuser` 只要带 `x-tenant-id` 头就接受**任意合法 UUID**，不校验 `core_tenant_users` 成员关系
- `lib/shared-auth/src/middleware/tenant.rs:912` — 超管直接 `next.run(req)`，跳过全部权限码校验
- `lib/shared-auth/src/middleware/tenant_scope.rs:115` — 无租户头的超管落入 system 通道（等价于绕过 RLS）

**影响**：任何一个客户租户的管理员，改一个请求头即可读写其他租户的全部数据，且不受权限码约束。这是产品级越权，不是"待优化项"。

**修复方向**：租户 onboarding 只授予 `tenant_admin`（已有 `fn_tenant_admin_default_codes()` 兜住码集），`is_superuser` 仅由平台运营账号持有；`x-tenant-id` 必须校验成员关系；超管跳过权限码的分支加"平台租户"判定。

---

## 三、P1：租户隔离的结构缺口

### 3.1 493 张租户表没有以 `tenant_id` 开头的索引

RLS 策略一律是 `tenant_id = current_setting('app.tenant_id')`，等于每次查询都带一次 tenant 过滤；索引不以 `tenant_id` 开头时该过滤只能顺序扫。916 张租户表中 **493 张**命中，另有 **433 张表只有一个主键索引**（占全库 38%）。

典型：`ai.ai_training_samples`、`communication.im_messages`、`crm.customer_orders`、`ehs.health_records`、`bi.analytics_dashboards`。

### 3.2 155 个业务唯一键不含 `tenant_id`

单据号类几乎全是**全库唯一**，等于租户 A 的编号能"占位"租户 B：

```
ehs.qa_ehs_hazards.hazard_no、ehs.qa_ehs_inspection_plans.plan_no、
lims.qa_lab_instruments.instrument_no、mes.production_orders.order_no、
finance.sales_invoices.invoice_number、erp.receivables.invoice_number
```

主数据（`erp.materials.code`、`iam.positions.code`）全局唯一可视为有意设计，但 EHS/LIMS/MES/QMS 的 20+ 个 `*_no` 不是。

### 3.3 162 个外键不携带 `tenant_id`

子表、父表都有 `tenant_id`，但 FK 只指向 `id`，因此可以挂到别的租户的记录上：

```
ehs.qa_ehs_inspection_records -> ehs.qa_ehs_inspection_plans
finance.erp_collection_allocations -> finance.erp_receivables
finance.expense_approval_items -> finance.expense_approvals
communication.im_messages -> communication.im_rooms
```

全库只有 `erp.company_relations`、`mes.workshops` 等少数几处用了 `(tenant_id, id)` 复合外键。

### 3.4 514 张表的 `tenant_id` 可空

`tenant_id IS NULL` 的行在 RLS 下对任何租户都不可见（`NULL = uuid` 不为真），只能靠 system 通道捞出来——等于制造"只有超管能看见"的孤儿数据。字典表 `core_dict_types`/`core_dict_items` 也在其中。

### 3.5 156 张表给 `tenant_id` 写了硬编码默认值

DDL 默认值直接把漏传租户的插入落到演示租户：

```
156 张表: DEFAULT '00000000-...-0001'（其中 0000 平台租户 40 张）
包括 finance.payables / finance.receivables / hrm.companies /
     core_dict_types / core_dict_items / ticket.core_tickets / wms.replenishment_orders
```

漏传上下文时应该报错，而不是静默写进 1 号租户。

### 3.6 类型不一致

`iam.tenant_permissions.tenant_id` 是 `character varying(64)`，全库其他 915 张表是 `uuid`。该表还是 `(tenant_id, user_id)` 唯一，文本比较路径与其余租户隔离逻辑不同源。

---

## 四、P1：审计表 RLS 形同开关

**9 张表**开着 RLS，但策略只有"系统通道"一条：

| 表 | 策略表达式 |
|---|---|
| crm.audit_logs / erp.audit_logs / hrm.audit_logs | `COALESCE(current_setting('app.rls_system',true),'off')='on'` |
| public.core_login_logs / core_sessions / core_refresh_tokens | 同上 |
| public.search_entity_projections_v2、scm.schema_defense_ledger | 同上 |
| public.core_migration_history | `true`（完全放行） |

代码侧确认这是"设计"：`lib/shared-db/src/audit.rs:620-632` 明确写 erp/crm/hrm 的 audit_logs"仅系统通道"，写入/读取前显式 `set_config('app.rls_system','on')`。也就是说审计表的 RLS 只区分"应用"和"非应用"，**不区分租户**：任何走到该通道的查询都能看到全部租户的审计流水。同一个文件 `write_scope()` 还有一条 `current_request_tenant().is_none()` 的兜底，后台任务无请求上下文时静默升级为系统作用域。

另外 9 个模块各自维护一份**结构近似**的 `audit_logs`（crm/erp/hrm/mes/qms/lims/rs/scm/srm，16~23 列不等）+ `public.audit_logs`，除 `public.audit_logs` 有 6 个单列索引外，其余只有主键或仅 `tenant_id` 索引——按"某租户最近操作"查询必然全表扫。全库 0 张分区表，审计流水没有归档/保留策略。

---

## 五、P1：迁移链不可重建

### 5.1 8 个"只存在于库、磁盘已删"的版本

```
20261103170000  db04 unify remaining naive timestamps 5433
20261103173000  db04 prod unify remaining naive timestamps 174cols
20261103180000  db05 tenant permissions tenant id varchar to uuid
20261103190000  db06 jsonb text align test
20261103200000  db07 test timestamp uuid align prod
20261104080000  db19 index batch2 4cols
20261105190000  db25 restore cascaded fks
20261105235000  test baseline 20 reverse tables
```

描述本身暴露它们是一次性热修（含 `test` 字样），删文件后**任何新环境都复现不出当前 schema**。其中 `20261103180000` 声称把 `iam.tenant_permissions.tenant_id` 转成 uuid，而现库该列仍是 varchar——这条热修要么没生效、要么被后续覆盖，属真空区。

### 5.2 3 个磁盘有、库没有

- `20261213041458`、`20261213114426`：正常待应用（12-13 新增）
- `20261004000001_u3c_public_qa_lab_tasks_skeleton.sql`：**版本号回填到 10-04**，晚于库内最大版本 `20261212123018`。它自己就是为修"空库重放 300/909 断链"（`database/migration-debt-register.md` E-03）而补的，但回填版本号意味着在已迁移库上无法按序应用，只能靠重建路径绕开。

### 5.3 演示数据在迁移链里

6 个 demo 迁移仍在活动链上（`20261201040000`、`20261202000032/35/49`、`20261201050000/060000`），清退脚本 `20261202000100` 靠 **库名正则**判断环境：

```sql
is_prod BOOLEAN := current_database() ~* '(prod|production)';
```

生产库若命名不是 `*prod*`（本项目 `.env` 里就叫 `topems`），演示合同/采购单/库存会留在生产。

### 5.4 48 个迁移写了显式 `BEGIN`

sqlx 每个迁移自带事务，文件里再 `BEGIN/COMMIT` 会让 `COMMIT` 提前提交外层事务，失败时留下半应用状态。

### 5.5 汇总

| 项 | 数 |
|---|---|
| 迁移文件 | 1155（含 14 个 3 位短版本 `000_create_schemas` ~ `013_login_log`） |
| 无 `BEGIN` 文件 | 496（可接受，sqlx 自带事务） |
| 显式 `BEGIN` | 48（问题） |
| `DROP TABLE` | 107 处 |
| `DROP COLUMN` | 15 处 |
| `TRUNCATE` | 4 处（均为临时表，安全） |
| 派生资产一致性 | `regen-derived.sh` 全绿（checksums/manifest/module-map/status-vocab） |

---

## 六、P1：字典库双源，新租户空白

| 源 | 体量 | 租户 | 问题 |
|---|---|---|---|
| `database/seeds/default_dict_data.sql` | 6 类 / 24 项 | `...0001` | 注释自称"唯一权威源" |
| `database/baseline/dict_reference_seed.sql` | ~78 类 / 475 条 INSERT | `...0000` + `...0001` 混写 | 生产导出，含冒烟测试行 `TST_DICT_1796019869`（"冒烟字典类型改名"）、软删行、`name_en` 为空 |

两者口径差 20 倍，且第二个以 `ON CONFLICT (id) DO NOTHING` 落库——id 不同就静默插入重复字典。它还优先用 `session_replication_role=replica` 绕过约束（这能解释下一条）。

实测本机开发库：`core_dict_types`/`core_dict_items` **均 0 行**。种子只被 `scripts/deploy-prod.sh` 调用，开发引导与 CI 都不灌；租户开通流程（`seed_tenant_defaults`）也不写字典。结果：任何新环境、任何新租户的字典下拉都是空的。

**附带的数据完整性证据**：`public.core_role_permissions` 有 4333 行、17 个 `role_id`，而 `public.core_roles` **0 行**；FK 已 `convalidated=true` 却存在孤儿——说明某次恢复/播种是以绕过 RI 的方式写入的（`session_replication_role=replica` 会连带关掉 FK 触发器）。这类恢复无法自证一致。

---

## 七、P1：单号生成会撞号

| 位置 | 实现 | 后果 |
|---|---|---|
| `svc/wms/src/modules/inventory_movement.rs:27-56` | `SELECT COUNT(*) ... LIKE 'MV-<日期>%'` 后 `+1` | 删除任一流水即重号；DB 异常时兜底 `format!("{}-000001")` 直接产出重复号（`tests/inventory_movement_numbering.rs:133-134` 自己断言了两次都是 `-000001`） |
| `svc/ehs/src/modules/occupational_health.rs:51` | `MAX(regexp_replace(...)) + 1` | 并发两个请求拿到同号；`{:03}` 满 1000 单/天静默溢出；`regexp_replace` 使该列索引不可用 |
| `svc/ehs/src/modules/occupational_disease.rs:2522` | 同上，复制粘贴第二份 | 两份实现独立演化 |

叠加 3.2 的全局唯一键：撞号直接变成 500。

---

## 八、P2：结构与索引卫生

| 缺陷 | 数量 | 证据 |
|---|---|---|
| 重复索引（同表同列同序） | **192 组 / 176 张表** | 按 schema：finance 57、ehs 30、qms 16、pdm 14、lims 14、public 12、mes 11。`finance_v5x` 80 张表都有 `idx_finance_v5x_*_tenant_id` + `idx_v5x_*_tenant` 两份 tenant 索引；ehs/lims/qms 普遍是"唯一索引 + 同列普通索引"；`core_dict_types` 的 `ux_*` 与 `idx_*` 同列 |
| 软删表唯一键未排除 `deleted_at` | **198** | 923 张表有 `deleted_at`，唯一索引大多不带 `WHERE deleted_at IS NULL` → 软删后同 code/单号无法重建，只能靠"恢复旧行"绕过（字典 seed 注释里正是这么写的） |
| `updated_at` 有列无触发器 | **665 / 681** | 全库仅 16 个非内部触发器；`updated_at` 完全依赖应用层，漏更即失真 |
| 金额用 `double precision` | **110 列** | 含 `erp.purchase_orders.total_amount/payable_amount/tax_amount`、`finance.finance_v55_invoices.total_amount`、`finance.reconcile_orders.*`、`pm.budgets.*`；另有 62 个 `numeric` 未指定精度 |
| 主键类型混乱 | uuid 1009 / **text 63** / bigint 3 / varchar(64) 2 | text 主键集中在 `master_data.mdm_*`，索引体积与类型安全都吃亏 |
| 宽表 | 6 张 > 50 列 | `wms.outbound_orders` 78 列、`mes.equipment` 65、`wms.inbound_orders` 59 |
| 无主键表 | 4 | `ehs.qa_ehs_detection_records`、`qa_ehs_health_abnormalities`、`qa_ehs_protection_measures`、`archive.rls_backfill_tenant_before_20261127` |
| 原生 enum 类型 | 17 个，其中 **5 个 0 引用** | `finance.diff_reason/item_source/match_status/reconciliation_status/reconciliation_type` 与 `public.*` 同名同值，属迁移遗留 |
| 死表 | archive 352 张（9.5 MB）+ 63 张 `_deprecated_*`/`flow` 表 | 仍在库里、可被查询 |
| 大小写敏感唯一键 | 2 | `iam.users.email` / `username` 是 `text` 直接唯一 → `A@x.com` 与 `a@x.com` 可注册两个账号 |

---

## 九、P2：状态词表与常量

DB：174 个 status/state 约束，去重后 **114 套不同词表**；`status` 列**无任何 CHECK** 的 106 个；**26 个 CHECK 是 `NOT VALID`**（只约束新行，历史数据未验证），其中 3 条把状态冻结为 `status='active'`。

三个生成物之间的口径已经分叉：

1. `docs/database/status-check-catalog.json`：7 条约束写成 `status = ANY (string_to_array('a,b,c', ','))`，解析器把整串当**单个值**收进来，产出 `[',', 'active,inactive,deleted']` 这类伪值。
2. `packages/shared-types/src/status-registry.generated.ts`：同一批约束被正确按逗号拆开 → 与 catalog 不一致；且收进了 `archive.drop_20261211_li__iam__roles.status`（已归档的死表）。
3. `packages/shared-types/src/business-status.ts`：`BusinessStatusCode` 被门禁的"覆盖率"要求强行补齐，长出 `DB_ACCEPTED/DB_DEPLOYED/…` 一串成员，语义互斥的值（`draft` vs `draft_active`、`pending` vs `pending_review`）并列；文件头自称 `@deprecated`，正文却规定"必须覆盖库内全部状态值"。
4. `status-registry.generated.ts:3` 的生成指令指向 `node scripts/gen-status-enums.mjs --gate` —— **该脚本不存在**（实际是 `scripts/check-status-enums.mjs`），照文档执行必失败。

`check-status-enums.mjs` 自己的输出也在告警：`BusinessStatusCode 未覆盖 39 个库内值`，门禁仍判 PASS。

---

## 十、已核对为"绿"的项（避免误报）

- 派生资产（checksums / manifest / module-service-map / status-vocab）`regen-derived.sh` 全部 PASS。
- 无 `timestamp`（不带时区）列——3340 个时间列全是 `timestamptz`。
- 无 `SECURITY DEFINER` 且缺 `search_path` 的函数。
- 租户表无 RLS 的仅 9 张 `flow._deprecated_*`，无"开了 RLS 却没策略"的表。
- `public` schema 未对 PUBLIC 授 `CREATE`；PUBLIC 的 194 条表级授权全是 `information_schema`/`pg_catalog` 系统视图。

---

## 十一、建议的修复顺序

| 批次 | 内容 | 判据 |
|---|---|---|
| 本周 | 租户 onboarding 去掉 `is_superuser`/全局 `superadmin`；`x-tenant-id` 校验成员关系；`core_migration_history` 策略 `true` → 收紧 | 两租户交叉越权用例 |
| 本周 | 单号生成统一改成 `(tenant_id, 日期) + advisory lock` 或表级序列；`-000001` 兜底删除 | 并发 100 单不重号 |
| 2 周 | 补 `tenant_id` 首列索引（先做 493 张中行数>1万的）+ 删 192 组重复索引 | 同一条典型查询前后 `EXPLAIN` |
| 2 周 | 金额列 `double precision` → `numeric(18,4)`；`iam.users` 邮箱/用户名改 `lower()` 唯一 | 迁移 + 回填校验 |
| 1 月 | 唯一键补 `WHERE deleted_at IS NULL`；`updated_at` 统一触发器；`tenant_id` 默认值全部删除 | 软删后重建同码成功、漏传租户报错 |
| 1 月 | 字典收敛为单一源 + 租户开通自动播种；清退 `TST_*` 与软删行；`baseline` 种子改 UPSERT on `(tenant_id, code)` | 新租户字典非空、重放不重复 |
| 1 月 | 状态词表：`string_to_array` 的 7 条改字面量、26 条 `NOT VALID` 补 `VALIDATE`、catalog 过滤 `archive`、修 `gen-status-enums.mjs` 引用 | `check-status-enums` 无 WARN |
| 持续 | 迁移链：8 个幽灵版本在 `migration-debt-register.md` 登记为"仅库内热修"并纳入重建脚本；`20261004000001` 版本号纠正；demo 迁移清退改显式环境变量而非库名嗅探 | 空库/基线重建 RC=0 |
