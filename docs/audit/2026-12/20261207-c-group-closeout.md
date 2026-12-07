# C 组收口：菜单 path / RLS fail-open / 端到端耗时分解（2026-12-07）

> 批次：2026-12-07 第五批（C 组）
> 状态：菜单 2 条与 RLS 5 张表已在生产收敛，账本 1092 → 1094；端到端分解完成并顺带定位到一次真实的 COUNT 性能回归。

## 一、菜单 path 对齐（2 条）

`menu-db-verify` 报的 `path_mismatch=2` 只在**本地/旧库**存在，生产两行本来就是正确值。

| code | 旧库落库 path | 前端真实路由 | 生产实际 | 结论 |
|---|---|---|---|---|
| `admin-bank-account` | `/admin/bank-account` | `/finance/bank-accounts` | `/finance/bank-accounts` | 生产正确，本地待修 |
| `erp-financial-analysis` | `/erp/financial-analysis` | `/finance/financial-analysis` | `/finance/financial-analysis` | 生产正确，本地待修 |

- 迁移：`20261207160000_core_menus_path_alignment.sql`（幂等 UPDATE，事务级 `app.rls_system='on'`）。
- 本地执行 `UPDATE 1 / UPDATE 1`；生产执行 no-op（两行已是正确值）。
- 注意：`scripts/audit_menu_consistency.py --gate` 比的是**前端 navItems ↔ 仓库种子**，不是活库，所以它在本地库错值的情况下仍报 PASS。要盯活库得单独跑 SQL（本文件第二节留了命令）。

## 二、RLS fail-open 收敛（5 张表）

`rls-coverage` 报的 5 张「无租户上下文即放行」表，策略原文都是
`current_setting('app.tenant_id', true) IS NULL OR ... = '' OR ... tenant_id IS NULL OR ...`——任何没设 GUC 的连接都能读全表。

| 表 | 来源 | 生产存在 | 行数 | 处理 |
|---|---|---|---|---|
| `public.core_flow_task_attachments` | `20261206093000` | 是 | 0 | 策略收敛 |
| `public.core_flow_task_comments` | 同上 | 是 | 0 | 策略收敛 |
| `public.core_flow_task_events` | 同上 | 是 | 0 | 策略收敛 |
| `erp.repair_steps` | 旧库手工遗留，仓库无迁移 | **否** | 0（本地） | 缺表跳过 |
| `erp.repair_workflows` | 同上 | **否** | 0（本地） | 缺表跳过 |

- 迁移：`20261207170000_rls_failopen_hardening.sql`。新策略统一为：
  `(current_setting('app.rls_system', true) = 'on') OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)`
  USING 与 WITH CHECK 同式；flow 三表 `FORCE ROW LEVEL SECURITY`；erp 两表用 `to_regclass` 守卫，缺表跳过。
- 已应用迁移不得改字节，故 `20261206093000` 原样保留，新迁移覆盖策略。
- 生产执行后 flow 三表 `qual` 已不含 `IS NULL) OR` 放行段；`audit-rls-coverage --gate` 与 `check-rls-policy-shape.sh` 均 PASS（「空上下文放行 0 张」）。
- 三表当前无代码引用（`svc/`、`lib/`、`apps/` 均无命中），0 行，收敛无数据与业务影响；后续接线写入时必须带 `tenant_id`，否则会被 WITH CHECK 拒绝——这是预期行为。

复现命令（活库，不是种子）：

```sql
select schemaname||'.'||tablename, policyname, qual
from pg_policies
where tablename in ('core_flow_task_attachments','core_flow_task_comments','core_flow_task_events',
                    'repair_steps','repair_workflows')
  and policyname like 'rls_tenant_isolation';
```

## 三、端到端耗时分解（含一次真实回归定位）

### 3.1 分解口径

本机 `127.0.0.1:8099`，排除公网 RTT；每项 6 次取 p50。以 `/api/mes/health` 作为「每请求固定开销」（鉴权 + 框架），其余项减去固定开销即业务段。

| 场景 | 首次（VACUUM 前） | 收口后（安静负载） | 说明 |
|---|---|---|---|
| health（固定开销） | 38.5 ms | 17.8 ms | 无 DB，纯框架 + 鉴权 |
| 最小查询 size=1 单日 | 233.6 ms | 24.9 ms | COUNT + FETCH 1 行 |
| 列表 size=20 | 88.5 ms | 43.3 ms | 全量 COUNT + LIMIT 20 |
| 日期区间 size=20 | 449.2 ms | 57.1 ms | 区间 COUNT + LIMIT 20 |
| 深翻页 OFFSET 99980 | 382.9 ms | 172.3 ms | OFFSET 全量跳过 |

### 3.2 回归根因：可见性映射缺失导致 COUNT 回表

`pg_stat_statements` 抓到真实 COUNT（带 `LEFT JOIN mes.production_processes`，planner 会自动消除无用 join）：

```sql
SELECT count(*) FROM mes.work_orders wo
WHERE wo.deleted_at IS NULL
  AND wo.status IN ('pending','in_progress','paused','completed','cancelled')
  AND wo.plan_start_date >= '2026-08-01' AND wo.plan_start_date < '2026-12-02'
  AND wo.tenant_id = '<大租户>';
```

大租户（10 万行）实测：

| 状态 | 计划 | Buffers | 耗时 |
|---|---|---|---|
| VACUUM 前 | `Index Scan`（INCLUDE status 但每行回表） | 68,898 shared hit | **约 500 ms**（镜像 p50 最高 1.4 s） |
| VACUUM (ANALYZE) 后 | `Index Only Scan`，`Heap Fetches: 0` | 539 | **约 14 ms**（复测波动 10–120 ms，取决于 CPU 竞争） |

- 索引定义本身没问题（`(tenant_id, plan_start_date, created_at DESC) INCLUDE (status) WHERE deleted_at IS NULL`）。
- 问题是表 `relallvisible` 长期为 0（从未 VACUUM，10 万行全是压测直插），部分索引无法做 Index Only，只能逐行回表。
- 处置：生产执行 `VACUUM (ANALYZE) mes.work_orders`（1.25 s）→ `VACUUM (ANALYZE)` 全库（90 s，库 402 MB）。这是**运维动作，不落迁移**；新库/压测库造数后同样要跑一次，否则 P1 的索引收益拿不到。

### 3.3 测量受同机负载污染的实证

同一台机器（`xingzhai` 的 Mac mini，同时开着 DoubaoWork 工作台）在 VACUUM 后几分钟内测得接口 1.5–6 s，`load average` 25/42/32，`DoubaoWork` 主进程 87% CPU、3.9 GB RSS，另有 `scripts/migration/validate.sh --check` 在跑。负载回落到 load ≈ 8 后同一脚本复测即为上表 57 ms。

结论：**这台生产机不适合做性能基线**，任何低于秒级的结论都要先确认 `uptime` 与 `ps aux | sort -nrk 3 | head`。后续性能验收建议单独找空闲窗口，或改用独立测量节点直连。

> 更新（2026-12-07 18:27–18:40）：已在 `cargo build` 与 `pgbench` 都退场、load 稳定 4.2–4.4 的窗口重跑正式基线，接口层 + DB 层双证据见 `20261207-p1-perf-baseline.md`。注意本机空载底噪即 ~4（DoubaoWork 常驻），不存在 load≈0 窗口，低于 100 ms 的结论必须附 load 采样。

### 3.4 剩余明确优化点

1. **深翻页 172 ms**：`OFFSET 99980` 必须扫 10 万索引项，keyset（`created_at < last` + `id` 决胜）能压到与首页同量级。属 C 组下一项，有契约变更（`cursor` 参数）需前端配合。
2. **每次请求 SQL 文本随参数数量变化**：`where_clause` 动态拼 `$1..$n`，sqlx 预编译缓存复用率低；可改为固定占位符 + 条件表达式（如 `($1::text IS NULL OR status = $1)`）。
3. **RLS 附加代价**：应用角色执行同一 FETCH，带 RLS 约 40 ms，`superuser` 约 3.5 ms，说明策略谓词让 planner 无法完全折叠。可评估把 `current_setting` 结果在事务内物化为参数（`SET LOCAL app.tenant_id` 已有，需确认策略里用参数而非函数）。此项需谨慎，属下一批。

## 四、生产证据

```
账本：1094 行，max 20261207170000，failed 0
菜单：admin-bank-account=/finance/bank-accounts，erp-financial-analysis=/finance/financial-analysis
flow 三表 qual：已无 IS NULL) OR 放行段
审计：audit-rls-coverage --gate PASS（L1 裸奔 0）；check-rls-policy-shape PASS
台账：deploy-registry.tsv 新增两条 migration（160000、170000）
```

## 五、erp 两表处置（追加 · 2026-12-07）

两张表是本地 dev 库的手工遗留对象：仓库从无迁移、生产从未存在、代码零引用（erp 质量闭环的修复流落在内存 `OnceLock`，见 `svc/erp/src/modules/master_data_quality_loop.rs:981`「不具备落库修复能力」）。本地各 0 行，唯一依赖是 `repair_steps.workflow_id -> repair_workflows` 外键。

处置：

1. 本地以**表 owner 身份**（这两张表 owner 是 `air`，不是迁移角色）先子后父 DROP，事后核对 `to_regclass` 双双为空。
2. 迁移 `20261207190000_drop_legacy_erp_repair_tables.sql`：`DROP TABLE IF EXISTS` + destructive 标记（ticket `ERP-LEGACY-REPAIR-DROP`、rows-at-review 0），在本地与生产均为幂等 no-op，作用是把处置落进版本账本，避免后续快照检查继续把这两张表算成「dev 超前迁移」。
3. 顺带修本地属主漂移：flow 三表 owner `air` → `topems_owner`，否则 170000 在本地 `apply-pending` 会 `must be owner of table` 中断（生产是 xingzhai superuser，不受影响）。这条漂移本身说明「本地手工建表 + 迁移角色"两套属主"会长期互相绊倒」。

结果：本地/生产账本均 1096，max `20261207190000`，failed 0；生产 `erp.repair_steps` / `erp.repair_workflows` 均为 absent；本地两表已不存在。

## 六、RLS 谓词物化：实测后决定「不做」

原判断（3.4.3 那行「应用角色 40 ms vs superuser 3.5 ms」）不成立——那次比对跨了角色、也没有固定执行计划，`xingzhai` 本身是 superuser（`rolsuper=t`），所有「superuser 视角」的 EXPLAIN 里 RLS 谓词根本没进计划，不能当基线。

重测口径：生产 PG18.4，`SET ROLE topems_app`（`rolsuper=f`，RLS 真实生效）+ `SET LOCAL app.tenant_id` / `app.rls_system='off'`，大租户 10 万行，`EXPLAIN (ANALYZE)`。

| 场景 | 现行策略 | 子查询物化 | 说明 |
|---|---|---|---|
| 显式带 `tenant_id`（真实业务路径） | 0.019 ms | 0.055 ms | 只扫 20 行，RLS filter 只比较 20 次；物化反而多一次 InitPlan 固定开销 |
| 不带 `tenant_id`（人为构造） | 25.3 ms | 7.5 ms | 全索引扫 100k 行；物化把逐行 `current_setting` 去掉，但 tenant 前缀仍无法下推成 index cond |
| 现行 · 不带条件（前一次口径） | 25.3 ms | — | Filter 里每行 2 次 `current_setting` + uuid cast |

结论：

1. **不做全库物化**。821 张表用的是同一 fail-closed 模板；改子查询只对「不带显式 tenant 条件」的查询有收益，而 fail-closed 下这类查询本来就只能读到 0 行，线上不存在可用业务路径（真存在就是功能空白，早该暴露）。
2. 真实业务路径上 RLS 成本 ≤0.14 ms，可忽略。瓶颈从来不是 `current_setting`，而是（a）VACUUM 缺失导致的回表、（b）深翻页 OFFSET（已由 keyset 解决）。
3. 若将来真出现「靠 RLS 过滤做大范围扫描」的诉求，再对单表启用子查询形式：PG18.4 实测 `CREATE POLICY` + `EXPLAIN` 均可用（planner 会把它折成 `InitPlan`、`loops=1`）；**PG16 未验证**，启用前必须在目标版本上双测。
4. 落地约定：list/detail 查询一律显式带 `tenant_id = $n`，不依赖 RLS 过滤——既为索引下推，也为计划可解释。

## 七、遗留

- 性能基线（原「需在无负载窗口重跑」）**已完成（2026-12-07 18:27–18:40）**：等 `build-release.sh` 与 `pgbench` 退场、load 稳定 4.2–4.4 后重跑。DB 层同位置 OFFSET 55.1 ms / 100,636 buffers vs keyset 0.277 ms / 4 buffers（199× / 25,000×），接口层续页 72.3 ms 与首页 73.4 ms 同量级；其后 #468 让续页默认跳过 COUNT，实测续页 p50 28–39 ms。详见 `20261207-p1-perf-baseline.md`。
- `where_clause` 动态拼 `$1..$n` **已在工单列表收口（2026-12-07 20:47 部署 `7f4805c95`，PR #490）**：改为 `$1..$10` 固定占位符 + 条件表达式，COUNT 与 FETCH 共用同一 WHERE；`pg_stat_statements` 从 3 条分裂 queryid 收敛为恒定 2 条（COUNT + FETCH），六种过滤组合打一轮后不增长；续页 p50 23.7 ms。代价是区间筛选 generic plan 退化为按 `created_at` 索引扫 68k 行（9.3 vs 3.0 ms custom），已量化接受。详见 `20261207-p1-perf-baseline.md` 第九节。lims 两处（`test_method` / `analyte`）已一并收口（PR #499，`84ea53523`，21:19 部署）：接口 4 种组合后 queryid 恒定 1 条 / COUNT+FETCH 各 1 条；因两表 0 行属预防性，无收益证据，详见基线第十节。其余 crm/quality_management 等仍待分批：crm 分群两处已收口（PR #504，`20e75b090`，21:33 部署，顺带修 `score_max` 漏 `param_idx += 1` 的参数错位），8 个内建分群共用 1 条 COUNT（calls=8），详见基线第十一节；quality_management 三张列表（standard/inspection/patrol）亦已收口（PR #510，`8826698e6`，22:01 部署）：6 条 queryid（每表 COUNT/FETCH 各 1）与 19 次接口调用次数逐一对齐，三表 0 行属预防性，详见基线第十二节。其余 mes 子模块（team / process_flow / equipment / work_report 等）**已全部收口（PR #516，`a7c508e1f`，22:24 部署）**：19 模块 / 24 处、20 文件 +775/−1142，`svc/mes` 的 `AssertSqlSafe` 归零；21 张表 COUNT/FETCH 各恒 1 条 queryid（共 42 条），21 端点 × 2 形态全 200、total=0；21 表 0 行属预防性，详见基线第十三节。`svc/mes` 之外，`svc/finance` **第一批已收口（PR #522，squash `3d59d90f7`；生产包由 `97042bdc3` 构建，22:48 部署）**：currencies / accounting_subjects / audit_v52 四列表 / tax_v56 三列表，4 文件 +123/−274、`AssertSqlSafe` 77→61（16 处），顺带修 `is_active` String→bool 绑定与 `$1/$2` 靠「少 bind 一次」对齐的两个隐患；9 端点 × 2 形态全 200，pgss 13 条新 queryid；8 表 0 行 + currencies 24 行，预防性，详见基线第十四节。`svc/finance` **第二批已收口（PR #529，squash `297879f08`；生产包由分支 HEAD `91d960ac8` 构建，2026-12-08 03:57 部署）**：销售发票/回款、v55 结算三列表、v53 预测/差异、v54 风险评估、v59 欺诈信号、v51 控制点/风险评估、v57 报告/洞察、v60 活跃告警/调度执行，8 文件 18 处，`AssertSqlSafe` 61→42；顺带修三处**仅带条件才触发**的既存缺陷（`evaluate_risk` 无 WHERE + category 字符串内插的注入面、`get_signals` 缺 `$1`、`get_predictions` 把 String 绑到 uuid 列），并让 `predictions?entity_id=not-a-uuid` 从 500 归为 400。15 端点无条件全 200、带条件 23 次调用全 200，pgss 15 表 18 条 queryid；15 表中 12 张 0 行，`sales_invoices`(2)/`erp_collection_records`(2)/`finance_v57_insights`(39) 有数据，详见基线第十五节。finance 余 **42 处**（`mod.rs` 4 处为表名运行时参数、保留；`services/finance/` 13 文件 26 处 + `pg_materialized_views` 1 处待第三批）。**第三批已收口（PR #537，squash `e70951fca`；生产包由分支 HEAD `3cb11c7c8` 构建，2026-12-08 04:22 部署）**：services 层 12 文件 24 处（collection / payable / receivable / prepayment / payment_record / refund / reconciliation 两列表 / report 三处 / voucher 与导出 / voucher_generation / voucher_template / u8_import），`AssertSqlSafe` 42→18；对账四个 USER-DEFINED 枚举列改 `::text` 比较，报表两处把 `format!` 拼的 SUM 表达式换成 SQL 内 `CASE`。顺带查明 `payable::list_payables`、`receivable::list_receivables` **无路由调用**，线上 `/payables`、`/receivables` 走 `operational.rs` 且查的是 `finance.payables`/`finance.receivables`（与 service 层 `erp_*` 两套表两套 SQL），双实现收敛单独立项。14 GET 端点无条件 + 13 带条件 + 导出三格式全 200，pgss 11 表约 17 条 queryid，详见基线第十六节。finance 剩 **18 处**：`aging` 2、`audit_v52` 2、`accounting_subjects` 6、`currencies` 3、`pg_materialized_views` 1、`mod.rs` 4，均为标识符拼接或配置驱动 SQL，按口径保留。其后按用户拍板执行应收应付收敛方案 1，P1a 先行（PR #547，squash `f4ed7979e`，生产 `abf1dd830`，2026-12-08 04:49）：`operational.rs` 两个响应组装函数补 `balance` / `settlement_status` / `currency` 派生字段，前端 `invoice_no→invoice_number`、删 `receivable_no/payable_no`、状态枚举对齐 `draft/approved/posted/cancelled`、应收筛选改 `status`；`GET /receivables`、`/payables` 与 POST/DELETE 实测通过。P1b（废弃 `finance.erp_*`、核销走事件）未动，涉及约 160 处 SQL 与列语义映射，另行分批。
- 生产 `20260918000068_deep_smoke_fixes_pdm_schema.sql`：**2026-12-07 复核已 apply**（`_sqlx_migrations` 中 `success=true`，description `deep smoke fixes pdm schema`；账本 1096 行、failed=0）。此前「长期 pending 且被 bootstrap 规则拒绝」的判断作废，无需再单独定性。
