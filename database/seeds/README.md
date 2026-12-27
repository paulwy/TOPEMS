# 数据库种子（database/seeds）

> 本目录是**可重放的种子脚本**（seed），与 `database/migrations/` 有本质区别：
> 迁移改 schema 且只跑一次；种子灌基线/演示数据，允许在任意环境重复执行。
>
> 审计基线：[`docs/database/seed-data-audit-2026-12-01.md`](../../docs/database/seed-data-audit-2026-12-01.md)（v1.0，22 项问题）
> 治理门禁：`scripts/ci/check-seed-quality.mjs`（lefthook `seed-quality`，2026-12-01 起）

## 1. 清单

| 文件 | 内容 | 幂等键 | 生产可执行 | 事务 |
|---|---|---|---|---|
| `standard_departments.sql` | 23 个标准部门（12 顶级 + 11 二级，固定 ID `1111…`） | `id` | ✅ | ✅ |
| `standard_positions.sql` | 20 个标准岗位（固定 ID `2222…2001..020`） | `id` | ✅ | ✅ |
| `default_roles.sql` | 3 个系统角色（`public.core_roles`，nil 租户）+ 权限绑定 | `core_roles.name` / `(role_id, permission_id)` | ✅ | ✅ |
| `default_dict_data.sql` | 6 类 / 24 项系统字典（按 `code` 解析父类型，租户跟随父类型） | `core_dict_types.code` / `(dict_type_id, code)` | ✅ | ✅ |
| `system_settings.sql` | 4 个默认系统参数（密码策略/会话超时/上传上限） | `(tenant_id, setting_key)` | ✅ | ✅ |
| `seed_w13_company_scope_rehearsal.sql` | W13 公司范围演练数据（带环境守卫） | 业务键 | ⚠️ 需显式参数 | ✅ |
| `seed_demo_business_data.sql` | 演示：3 供应商 / 5 物料 / 3 采购单 / 5 库存 | 业务码 + `tenant_id` | ❌ 有守卫 | ✅ |
| `seed_demo_mes_data.sql` | 演示：6 设备 / 4 生产工单 / 4 工站 / 3 作业工单 | 业务码 + `tenant_id` | ❌ 有守卫 | ✅ |
| `seed_demo_qms_inspections.sql` | 演示：14 张质检单（覆盖 5 种状态） | `inspection_no`（UPSERT 刷新） | ❌ 有守卫 | ✅ |
| `seed_demo_finance_sales_data.sql` | 演示：3 客户 / 3 销售订单 / 3 销售发票 / 3 应收 / 3 应付（财务销售闭环） | 业务码 + `tenant_id` | ❌ 有守卫 | ✅ |
| `seed_demo_asset_budget_data.sql` | 演示：1 公司 / 3 车辆 / 3 银行账户 / 3 年度预算（资产/资金/预算域） | 业务码 + `tenant_id` | ❌ 有守卫 | ✅ |
| `seed_demo_expense_admin_data.sql` | 演示：3 费用 / 3 审批 / 3 公告 / 3 会议室 / 2 预约 / 3 用品 / 2 用车（费用 + 行政域） | 业务码 + `tenant_id`（用品按 name） | ❌ 有守卫 | ✅ |
| `seed_demo_users_data.sql` | 演示：3 个演示用户（张伟/李娜/王强，固定 UUID，统一密码 `Demo@2026`） | `iam.users.username` | ❌ 有守卫 | ✅ |
| `seed_demo_user_assignment_data.sql` | 演示：演示用户默认租户归属（`core_tenant_users`） | `(tenant_id, user_id)` | ❌ 有守卫 | ✅ |
| `seed_demo_collab_data.sql` | 演示：3 条 OA 公文 + 3 条 OA 会议 | `(tenant_id, title)` | ❌ 有守卫 | ✅ |
| `seed_demo_doc_library_data.sql` | 演示：5 个文档目录 + 8 篇知识文档 | 目录 `(tenant_id, name, parent_id)` / 文档 `(tenant_id, title)` | ❌ 有守卫 | ✅ |
| `seed_demo_notification_data.sql` | 演示：协同通知（按演示用户分发） | `(user_id, title)` | ❌ 有守卫 | ✅ |
| `seed_demo_im_data.sql` | 演示：IM 项目群 + 成员 + 消息 | 群 `(tenant_id, name)` / 成员 `(room_id, user_id)` / 消息 `(room_id, sender_id, content)` | ❌ 有守卫 | ✅ |
| `seed_demo_workflow_data.sql` | 演示：流程定义 / 版本 / 实例 / 审批任务 | 定义 `(tenant_id, name)` / 版本 `(workflow_id, version)` / 实例 `(tenant_id, title)` / 任务 `(instance_id, node_id, assignee_id)` | ❌ 有守卫 | ✅ |
| `seed_demo_pm_scm_gis_finance.sql` | 演示：3 项目 / 3 SCM 供应商 / 3 采购订单 / 3 SRM 供应商 / 3 GIS 设备 / 3 财务凭证（PM+供应链+GIS+财务跨域） | 业务码 + `tenant_id`（财务凭证按 `voucher_no`） | ❌ 有守卫 | ✅ |
| `seed_demo_master_data.sql` | 演示主数据**权威侧**：8 供应商分类 / 5 公司 / 20 员工 / 20 客户 / 20 供应商 / 30 物料 / 8 仓库 / 21 科目 | 确定性 UUID（uuid5 由业务码派生） | ❌ 有守卫 | ✅ |

三个 `seed_demo_*` 文件在库名含 `prod` / `production` 时直接 `RAISE EXCEPTION`，
避免“演示数据进生产”。

## 2. 执行顺序

新库/重置库按以下顺序执行（有依赖：角色 → 权限，字典条目 → 字典类型）：

```bash
psql -v ON_ERROR_STOP=1 -d <db> \
  -f database/seeds/standard_departments.sql \
  -f database/seeds/standard_positions.sql \
  -f database/seeds/default_roles.sql \
  -f database/seeds/default_dict_data.sql \
  -f database/seeds/system_settings.sql
```

`scripts/deploy-prod.sh --reset-db` 已内置该顺序 + 汇总校验（`topems-seed-verify.sql`）。

演示数据（仅 dev / 演示库）：

```bash
psql -v ON_ERROR_STOP=1 -d topems_dev \
  -f database/seeds/seed_demo_business_data.sql \
  -f database/seeds/seed_demo_mes_data.sql \
  -f database/seeds/seed_demo_qms_inspections.sql \
  -f database/seeds/seed_demo_finance_sales_data.sql \
  -f database/seeds/seed_demo_asset_budget_data.sql \
  -f database/seeds/seed_demo_expense_admin_data.sql \
  -f database/seeds/seed_demo_pm_scm_gis_finance.sql
```

协同办公域（依赖：先落演示用户基线，再落归属/通知/IM/流程；公文/会议/文档库不依赖用户）：

```bash
psql -v ON_ERROR_STOP=1 -d topems_dev \
  -f database/seeds/seed_demo_users_data.sql \
  -f database/seeds/seed_demo_user_assignment_data.sql \
  -f database/seeds/seed_demo_notification_data.sql \
  -f database/seeds/seed_demo_im_data.sql \
  -f database/seeds/seed_demo_workflow_data.sql \
  -f database/seeds/seed_demo_collab_data.sql \
  -f database/seeds/seed_demo_doc_library_data.sql
```

## 3. 前置条件

1. schema 已迁移到最新（`sqlx migrate run` 或部署脚本的迁移阶段已成功）；
2. 默认租户 `00000000-0000-0000-0000-000000000001` 与 nil 平台租户已存在（`seed_default_tenant` / 迁移链）；
3. 执行账号能设置 `app.rls_system` / `app.tenant_id`（迁移账号或 superuser）；
4. **不要**在事务外单独执行文件中间片段——每个文件自带 `BEGIN…COMMIT`。

## 4. 幂等语义（重要）

| 写法 | 语义 | 用在 |
|---|---|---|
| `ON CONFLICT (id) DO NOTHING` | 已存在则跳过，不覆盖人工修改 | 部门、岗位、系统参数 |
| `ON CONFLICT (name) DO UPDATE … deleted_at = NULL` | 存在则刷新定义并复活软删 | 角色（口径随代码演进） |
| `ON CONFLICT (code) DO UPDATE` | 存在则刷新类型定义 | 字典类型 |
| `WHERE NOT EXISTS (… AND tenant_id = …)` | 按业务码判重，**必须带 tenant_id** | 演示数据（业务码不是唯一键） |

约定：

- 所有种子必须是**单事务**：任何一条失败全部回滚，不允许“半套数据”。
- 会话状态必须用 `set_config('app.rls_system','on', true)`（第三参数 `true` = 事务级）；
  禁止 `SET app.rls_system = on`（会话级，会在连接池里残留）。
- 所有写操作必须带 `tenant_id` 谓词，禁止跨租户 UPDATE/DELETE。
- 文件尾部要有 `DO $$ … RAISE EXCEPTION … $$` 断言，校验行数/状态合法性；
  静默成功等于没校验。

## 5. 生产环境限制

- `seed_demo_*`：**禁止**进生产（文件自带守卫，库名匹配即报错）。
- 演示数据集不允许再以**前向迁移**形式提交（2026-12-01 的
  `20261201020000`、`2026120104/05/06/08/100100` 就是反例，已在
  `20261201200000_scm_purge_demo_seed_data.sql` 中按指纹清退）。
  新增演示数据只能放本目录，并带守卫。
- 生产重置（`deploy-prod.sh --reset-db`）会先 `pg_dump --data-only` 备份到
  `/tmp/topems-pre-reset-<时间戳>.sql`，备份失败即中止；所有 seed 以
  `psql -v ON_ERROR_STOP=1` 执行，任一失败立即终止部署。

## 6. 回滚与恢复

| 场景 | 做法 |
|---|---|
| 种子执行失败 | 事务已回滚，修复 SQL 后重跑；无需手工清理 |
| 重置后需要回滚 | 用 `/tmp/topems-pre-reset-*.sql` 恢复：`psql -d topems_prod -f <备份>`（先停应用写入） |
| 演示数据需要撤销 | dev 库直接 `TRUNCATE` 对应业务表或重建库；生产由 purge 迁移处理 |
| 角色/字典被改错 | 重跑 `default_roles.sql` / `default_dict_data.sql`（DO UPDATE 会纠正定义，但不会删多余行） |

## 7. 所有权与变更流程

- Owner：数据库/后端（`svc/master-data`、`svc/iam` 相关变更需同步本目录）。
- 新增种子前先确认：**是否应该做成迁移**？只有“可重复灌入的基线/演示数据”才放这里。
- 提交前本地跑门禁：

```bash
node scripts/ci/check-seed-quality.mjs          # 全量
node scripts/ci/check-seed-quality.mjs --staged # 仅暂存（lefthook 自动执行）
```

门禁规则：E1 缺事务、E2 会话级 `SET app.*`、E3 非幂等、E4 演示无生产守卫、
E5 复用废弃 ID 段（`3333…` / `4444…`）；W1/W2 为租户谓词与固定日期的提示。
历史豁免登记在 `scripts/ci/seed-quality-baseline.json`，**只减不增**。
CI 侧对应 job `seed-quality`（`database/**` 或 CI 脚本变更时触发）。

### 7.1 对账（只读）

幂等种子只增不删，误加的角色/字典项不会被自动清掉。用只读对账脚本核对“库里的现状”
与“种子定义”：

```bash
psql -v ON_ERROR_STOP=1 -d <db> -f scripts/checks/seed-reconcile.sql
```

输出三部分：

1. 基线计数表（角色/权限绑定/部门/岗位/字典/参数），`PASS` / `FAIL` 一目了然；
2. 多余项清单（多余角色、多余字典类型/条目，逐条列出租户）；
3. `NOTICE`：关键业务表 `tenant_id` 为空的行数、演示数据残留计数。

脚本以 `ROLLBACK` 结束，**不写库**；`FAIL` 不等于错误，需先判断是多租户自定义还是历史脏数据。

## 8. 已知遗留（待产品/架构决策）

1. `public.core_dict_types.code` 目前是**全局唯一**，因此字典只能有一套系统口径，
   多租户自定义字典需要改成 `(tenant_id, code)` 唯一（未改 schema）。
2. Rust 侧 `svc/master-data/src/modules/dict/seed.rs` 仍会在启动时写一套 70+ 类
   字典（nil 租户），与本目录 SQL 种子口径重叠；以 SQL 种子为准，Rust 侧待收敛。
3. `hrm.departments.company_id` 在多公司租户下无法自动归属，种子保持 `NULL`
   并在文件内注释；需要产品确认归属规则后再回填。
4. `seed_w13_company_scope_rehearsal.sql` 为演练脚本，执行前需确认目标库与租户。
