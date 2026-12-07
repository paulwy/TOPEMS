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

## 五、遗留

- `erp.repair_steps` / `repair_workflows` 生产不存在、仓库无迁移、本地 0 行：本次只做了缺表跳过，未删表。是否 DROP 需一次单独拍板（删结构属 D 级）。
- 深翻页 keyset 与 RLS 参数化物化，列下一批。
- 性能基线需在无负载窗口重跑一次，作为 P1 的正式 before/after。
