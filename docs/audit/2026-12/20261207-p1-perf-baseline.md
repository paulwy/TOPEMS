# P1 性能基线（2026-12-07 空闲窗口重跑）

> 目的：给「工单列表深翻页改造（C 组）」一份可复核的 before/after，替换此前被同机编译/压测污染的数字。
> 机器：生产 `xingzhai` Mac mini（`ssh topems-prod`），PostgreSQL 18.4（Homebrew），库 `topems_prod`。
> 窗口：2026-12-07 18:27–18:40（北京时间）。此前 18:00–18:26 机上有 `build-release.sh b9480ca77`（cargo build -j6）与 `wms_gate` 的 `pgbench -c 20 -j 8 -t 5000`（直打 topems_prod），**两者结束后**才开测。

## 一、窗口与负载

| 时点 | load 1m / 5m / 15m | 机上活动 |
|---|---|---|
| 18:08 | 25.8 / 18.3 / 12.1 | 4 个 rustc 各 ~93%，`mds_stores` 192% |
| 18:15 | 97.1 / 52.6 / 29.3 | cargo build 收尾（topems-server） |
| 18:25 | 11.2 / 25.0 / 30.6 | `pgbench -c 20 -j 8 -t 5000 ... dbname=topems_prod`（wms_gate） |
| 18:27 | 4.2–4.8 / 18 / 27 | pgbench 结束，开测 |
| 18:39（三轮测量中） | **4.19 / 4.40 / 4.40** | 仅 DoubaoWork 常驻（~33% CPU、3.7 GB RSS） |

三次测量的 `os.getloadavg()[0]` 依次为 4.4、4.4、4.19，波动 <5%，满足「同窗口可比」。注意这台机器的**空载底噪就是 ~4**（DoubaoWork 工作台常驻），不存在真正的 load≈0 窗口；后续任何低于 100 ms 的结论都必须附 load 采样。

## 二、接口层结果（p50，3 轮 × 7 次取中位）

口径：`127.0.0.1:8099` 直连（不含公网 RTT），qa26_admin 登录，租户 `2029d3a7-...`（`mes.work_orders` 10 万行）；每轮 6 个固定用例 + keyset 续页，round-robin 交错执行以抵消慢变负载。

| 用例 | 请求 | p50 | p90 |
|---|---|---|---|
| health（固定开销） | `GET /api/mes/health` | 24.4 ms | 25.4 |
| size=1 单日 | `?page=1&page_size=1&planned_from=2026-12-07&planned_to=2026-12-07` | 18.6 ms | 20.1 |
| size=20 无筛选 | `?page=1&page_size=20` | 73.4 ms | 78.4 |
| size=20 日期区间 | `?page=1&page_size=20&planned_from=2026-08-01&planned_to=2026-12-01` | 52.7 ms | 57.8 |
| OFFSET 第 500 页 | `?page=500&page_size=20` | 78.0 ms | 81.1 |
| OFFSET 第 4996 页 | `?page=4996&page_size=20` | 124.4 ms | 130.8 |
| keyset 续页（第 2 页） | `?page_size=20&cursor=<page1.next_cursor>` | 72.3 ms | 75.6 |

要点：

- `size1_day`（18.6）低于 `health`（24.4）是真实的反常：health 端点本身要打 DB 健康检查 + 采集，不是纯内存接口；**不要拿 health 当"框架固定开销"的上限**。
- 业务段 = 总耗时 − health：无筛选列表 49 ms、区间列表 28 ms、第 4996 页 100 ms、keyset 续页 48 ms。
- keyset 续页 72.3 ms 与「size=20 无筛选」73.4 ms 基本同量级，说明**续页已经不再随页深退化**；剩下的 48 ms 业务段主要被每页必跑的 `COUNT(*)`（DB 层 14.5 ms）与整行序列化吃掉。

## 三、DB 层证据（app 角色 + RLS 真实生效）

口径：`SET ROLE topems_app`（`rolsuper=f`）、`SET LOCAL app.tenant_id`、`app.rls_system='off'`，`EXPLAIN (ANALYZE, BUFFERS)`。只用 `xingzhai`（superuser）测会绕过 RLS，计划里根本看不到策略谓词，结论无效。

| 查询 | 计划 | 耗时 | Buffers |
|---|---|---|---|
| 区间 COUNT（`status IN (...) AND plan_start_date ∈ [08-01, 12-02)`） | `Parallel Index Only Scan` on `idx_work_orders_tenant_plan_start`，`Heap Fetches: 0` | 14.459 ms | 538 hit |
| FETCH `LIMIT 20 OFFSET 99900` | `Index Scan` on `idx_work_orders_tenant_created_id` | 55.122 ms | **100,636 hit** |
| FETCH keyset（真实深层游标：第 4996 页末行做 `(created_at,id)` 比较，窄投影 `id, created_at`） | `Index Only Scan` on `idx_work_orders_tenant_created_id`，`Heap Fetches: 0` | **0.277 ms** | **3 hit + 1 read** |

同一深位置：OFFSET 55.1 ms / 100,636 buffers → keyset 0.277 ms / 4 buffers，**耗时约 199×、缓冲区约 25,000×**。这就是新索引 `idx_work_orders_tenant_created_id (tenant_id, created_at DESC, id DESC) WHERE deleted_at IS NULL` 的核心收益：`(created_at, id)` 行比较直接落成 Index Cond，扫 20 行即停。

两个必须说明的口径差异：

1. keyset 那条是**窄投影**（只取 `id, created_at`），能走 Index Only Scan；接口层要取整行 + 序列化 20 个对象，所以接口层不会出现 0.3 ms，只会看到「不随页深增长」。
2. 10 万行压测数据的 `created_at` 大量相同（同一批直插共用 `now()`），只按时间做游标会重复/跳页；必须 `(created_at, id)` 双列决胜，这也是索引必须带 `id DESC` 的原因。改造后连续 8 页 160 行 0 重复已验证。

## 四、与旧数字对比（同日早些时候，口径不同，仅作趋势参考）

| 场景 | 旧（17:30 前后，VACUUM 后） | 新（18:39，load 4.2–4.4） |
|---|---|---|
| health | 17.8 ms | 24.4 ms |
| size=1 单日 | 24.9 ms | 18.6 ms |
| size=20 列表 | 43.3 ms | 73.4 ms |
| 日期区间 size=20 | 57.1 ms | 52.7 ms |
| 深翻页 | OFFSET 99980：172.3 ms | OFFSET 99900：124.4 ms；keyset 续页：72.3 ms |

旧数字是在 16:30 前后、DoubaoWork + `validate.sh` 并行时采的，本身已被污染（同一脚本曾测出 1.5–6 s）。新数字是等 `cargo build` 与 `pgbench` 都退场、load 稳定 4.2–4.4 后采的，**以新表为准**。`size=20 列表` 变慢（43→73 ms）与新增 `ORDER BY created_at DESC, id DESC` 后 planner 改用新索引 + 每页 COUNT 走 Index Only Scan 10 万行有关，属于"用少量固定成本换掉深翻页的无界成本"。

## 五、复现

```bash
# 接口层（脚本在仓库 scripts/perf/，需在生产本机执行，因为要连 127.0.0.1:8099）
scp scripts/perf/p1-baseline.py topems-prod:/tmp/p1-baseline.py
ssh topems-prod 'uptime; python3 /tmp/p1-baseline.py'

# DB 层（必须走 app 角色，否则 RLS 被 superuser 绕过）
ssh topems-prod bash -s <<'EOSSH'
export PATH=/opt/homebrew/bin:$PATH
psql "postgres:///topems_prod?host=/tmp" -v ON_ERROR_STOP=1 <<SQL
BEGIN;
SET ROLE topems_app;
SET LOCAL app.tenant_id = '2029d3a7-9165-4710-b198-c72cbe970f60';
SET LOCAL app.rls_system = 'off';
EXPLAIN (ANALYZE, BUFFERS) SELECT wo.id, wo.created_at FROM mes.work_orders wo
 WHERE wo.deleted_at IS NULL AND wo.tenant_id = '2029d3a7-9165-4710-b198-c72cbe970f60'
   AND (wo.created_at, wo.id) < ('2026-06-11 11:43:26.466045+08'::timestamptz, '381a25e9-3645-4232-9b91-fcde9ade3089'::uuid)
 ORDER BY wo.created_at DESC, wo.id DESC LIMIT 20;
RESET ROLE;
ROLLBACK;
SQL
EOSSH
```

## 六、结论与下一步

1. P1 的核心目标（深翻页不再随页深线性变慢）在接口层与 DB 层都已达成：DB 层 199× / 25,000× buffers，接口层续页与首页同量级（72 vs 73 ms）。
2. 接口层剩余成本主要在**每页都跑的 COUNT**（14.5 ms）与整行序列化；要再往下压，只能做契约变更 `with_total=false`（续页不重算 total），预计把续页压到 30 ms 量级，需前端确认"续页 total 不刷新"可接受。**已于 #468 落地并实测 28–39 ms，见第八节。**
3. 这台机器的空载底噪 ~4（DoubaoWork 常驻），正式对外基线应约定「load 1m ≤ 5 且无 cargo/rustbench/pgbench」；本次窗口满足该条件。
4. 生产 `mes.work_orders` 的 `relallvisible` 曾长期为 0 导致 COUNT 回表（500 ms/68,898 buffers）；`VACUUM (ANALYZE)` 后 Heap Fetches 归零。这是运维动作、不落迁移，新库/造数库必须补做一次。

## 七、附：wms 锁行争用 bench 改为只打门禁库

本次测量的污染源之一，是 `scripts/audit-wms-lock-budget.py` 调起的 `pgbench -c 20 -j 8 -t 5000` **直接连 `topems_prod`**（18:25 那次把 load 顶到 30+）。根因是 `scripts/wms/bench-lock-contention.py:47` 的默认值：

```python
DSN = os.environ.get('TOPEMS_BENCH_DSN', 'dbname=topems_prod')   # 改前
DSN = os.environ.get('TOPEMS_BENCH_DSN', 'dbname=topems_gate')   # 改后
```

这个 bench 只在 `bench_wms` 一次性 schema 里建表、结束 `DROP SCHEMA`，不碰 `wms.*` 业务表——即它**不需要生产数据**，指 prod 纯属图省事。

改动：

1. 默认库改为门禁库 `topems_gate`（生产已有，115 MB，owner `xingzhai`）。
2. 双防呆：`bench-lock-contention.py` 新增 `_guard_not_prod()`，DSN 含 `topems_prod` 时 `psql`/`pgbench` 直接拒跑（除非显式 `TOPEMS_BENCH_ALLOW_PROD=1`）；`audit-wms-lock-budget.py --check` 在加载后先查 DSN，指向 prod 直接 FAIL，不再"SKIP 连不上"。
3. 新增 `scripts/ops/ensure-bench-db.sh`：幂等确保库存在（拒绝库名含 `prod`），并给 `topems_app` 授 `CONNECT/CREATE`。

验证（生产 18:40–18:49）：

- `m.DSN = dbname=topems_gate`，`select current_database()` 返回 `topems_gate`。
- `TOPEMS_BENCH_DSN='dbname=topems_prod'` 跑 `--check` → `FAIL：压测目标指向生产库`，未发起任何连接。
- `ensure-bench-db.sh topems_prod` → 拒绝建库。
- `--selftest` PASS；真实 `--check --txns 200` PASS（p99 78.2→111.2 ms，0.73×）。
- 台账已登记 `config`（`2026-12-07T18:49:14`）。

## 八、keyset 续页默认跳过 COUNT（#468）

第六节留下的最后一项：续页每页仍要跑一次 COUNT（DB 层 14.5 ms），把续页抬到与首页同量级。本次按已批准的契约变更直接改默认行为：**cursor 续页不再重算 total**，响应里的 `total` 为 `null`；需要精确总数时显式传 `with_total=true`。

后端改动（`svc/mes/src/modules/work_order.rs`，PR #468 → `fe8da2ded`）：

1. `ListWorkOrdersQuery` 新增 `with_total: Option<bool>`，`need_total = cursor_state.is_none() || with_total == Some(true)`。
2. cursor 解析前置到 COUNT 之前，跳过计数时不再触碰 `COUNT(*)`。
3. 响应字段从 `total.unwrap_or(0)` 改为 `total`（跳过时序列化为 `null`，不伪装成 0）。
4. utoipa 注册 `with_total`；顺带修 `rows.len() as i64` 的 `cast_possible_wrap`（push 门禁 clippy 拦截）。

前端改动（`apps/web`）：

- `ListParams` 加 `with_total?: boolean`；`workOrder.list` 的 `total` 改 `number | null`，默认不传 `with_total`。
- `MesWorkOrderPage` 在 `total` 为 `null` 时保留上一次非空值（`lastTotalRef`）。分页器 `totalPages` 与 `total > 0` 的展示条件都依赖它，退回 0 会把页码塌成 1 页、列表被隐藏。

实测（2026-12-07 19:50–19:51，load 1m 10.7–12.8，无 cargo/pgbench；大租户 10 万行，`planned_from=2026-08-01&planned_to=2026-12-01` 过滤后 total=68,360，游标取 page=500 位置）：

| 请求 | 轮 1 | 轮 2 | total |
| --- | --- | --- | --- |
| 首页 offset（page=1） | — | 115.7 ms（单次） | 68,360 |
| keyset 续页默认 | p50 28.4 ms | p50 39.3 ms | null |
| keyset 续页 `with_total=true` | p50 60.6 ms | p50 63.0 ms | 68,360 |

对比第二节基线（load 4 时 keyset 续页 72.3 ms）：默认续页降到 28–39 ms（约 0.4–0.55×），每页省 24–32 ms，正好是 COUNT 的份额。机器当天已无 load≤5 的空载窗口（DoubaoWork Browser 常驻把底噪抬到 ~10–12），绝对值与基线不完全同口径，但「默认 vs `with_total=true`」是同窗口对照测得。

部署（2026-12-07 19:40）：

- 后端 `fe8da2ded`：本地 `cargo build --release -p topems-server`（8m15s）打包，`install-release.sh` 安装（sha256 校验 + codesign 重签 + 探针 BFF/nginx 200）。
- 前端 `topems-keyset-nototal-20261207`（入口 `index-DWW_iaEa.js`），`current` 已切换。
- 台账两条 `server fe8da2ded`、`web topems-keyset-nototal-20261207`（`2026-12-07T19:44:38`）。
- 复现脚本 `scripts/perf/keyset-nototal-check.py`（断言首页 total 精确、默认续页 total=null、`with_total=true` 精确）。

19:45 一台并行会话安装 `c4d44ab8b`（PR #470 的 merge commit，在 `origin/main` 上，含 #468）覆盖了 `fe8da2ded`；19:53 在该版本复验：续页 p50 33.7 ms / total=null，`with_total=true` p50 75.1 ms / total=68,360，首页 total 精确。台账已补登 `server c4d44ab8b`（`2026-12-07T19:53:31`）。

## 九、过滤条件改固定占位符（3.4.2 收口）

问题不在单据本身，而在 SQL 文本：`list_work_orders` 按「启用了哪些条件」动态拼 `$1..$n`，5 个可选条件最多产生 32 种 WHERE 文本、叠加 offset/cursor 两种分页形态。每种文本都是一条独立的 prepared statement，sqlx 语句缓存与 PG 计划缓存都复用不上——生产 `pg_stat_statements` 里同一列表查询因此分裂成 **3 条 queryid**。

改法（`svc/mes/src/modules/work_order.rs`，PR #490 → `7f4805c95`）：

| 占位符 | 含义 | 未启用时 |
| --- | --- | --- |
| `$1` | status | NULL，`$1::text IS NULL OR (wo.status)::text = $1::text` |
| `$2` | search（`%kw%`） | NULL，`$2 IS NULL OR` 4 列 ILIKE |
| `$3` | work_station | NULL |
| `$4` / `$5` | planned_from / planned_to | NULL，日期仍按 Asia/Shanghai 取日历日边界 |
| `$6` | tenant_id | 恒传 |
| `$7` / `$8` | cursor ts / id | NULL（offset 分页） |
| `$9` / `$10` | LIMIT / OFFSET | 续页 OFFSET=0 |

COUNT 与 FETCH 的 WHERE 由 `concat!` 拼同一片段，避免两处漂移；SQL 变成 `&'static str`，`AssertSqlSafe` 随之去掉。

**改前先在库里做计划预校验**（app 角色 + RLS，10 万行租户）：

| 场景 | 计划 | 耗时 |
| --- | --- | --- |
| 区间筛选，generic plan | Parallel Index Scan `idx_work_orders_tenant_created_id` + Filter | 9.3 ms |
| 区间筛选，custom plan | Index Scan 同上 | 3.0 ms |
| 深页 `offset 99900` | Parallel Index Scan 同上 | 63 ms（原动态文本 124 ms） |

代价是：区间筛选不再能走 `idx_work_orders_tenant_plan_start`（改写前 COUNT 是 Index Only Scan 14.5 ms），generic plan 下退化为按 `created_at` 索引扫 68k 行再 Filter。绝对值 +6 ms 级，无数量级回退——这正是不敢直接上的原因，先证伪才动代码。

部署（2026-12-07 20:47，`install-release.sh`）：release 构建 11m00s，sha256 校验、codesign adhoc 重签、DSN 断言 `topems_prod`、探针 BFF/nginx 200、menu gate 0；回滚锚点 `bin/topems-server.prev`（`c4d44ab8b`，19:39:58）。台账已登记 `server topems-server-7f4805c95-20261207-204744`（`20:48:57`）。

实测（20:48–20:49，load 4.1–4.5，无 cargo/pgbench）：

| 组合 | 耗时 | total |
| --- | --- | --- |
| 无筛选 page=1 | 61.6 ms | 100000 |
| `status=completed` | 32.8 ms | 20000 |
| `search=WO` | 167.4 ms | 0 |
| 区间 `2026-08-01..2026-12-01` | 52.8 ms | 68360 |
| `page=500`（深页） | 60.4 ms | 100000 |
| status+search+区间 | 76.4 ms | 0 |

`search=WO` 的 167 ms 与本次改动无关，是 4 列 ILIKE 全表过滤的固有成本。

keyset 断言脚本复测：默认续页 p50 **23.7 ms**（改造前 33.7）、`total=null`；`with_total=true` p50 77.6 ms、total=68360；省 53.9 ms（3.28×）。

**收益的正面证据**在 `pg_stat_statements`：改造后恒定 **2 条 queryid**——COUNT（calls=17, mean 46.08 ms）与 FETCH（calls=26, mean 6.43 ms）；六种不同过滤组合各打一轮后条数不增长，而改造前是 3 条且组合继续新增还会分裂。COUNT 的 mean 偏高是区间/无筛选两类重查询混在一起，不代表单条退化。

残留：其余模块同样有动态拼占位符（crm/quality_management 等几十处），本次只收工单列表这条 P1 主路径，lims 已单独收口（见第十节），其余可分批推进。

## 十、lims 收口（预防性）

同一模式在 lims 有两处，一并收掉（PR #499 → `84ea53523`）：

1. `test_method::list_methods`：`$1` status / `$2` category_id / `$3` method_name / `$4` method_code 固定，LIMIT/OFFSET 固定 `$5`/`$6`。此前 4 个可选条件最多 16 种 WHERE 文本。
2. `analyte::list_analytes`：tenant/status/search 固定 `$1..$3`；原实现把 `LIMIT {page_size} OFFSET {offset}` **内插成常量**，`page_size` 1..100 × 任意 offset 等于无穷多文本，这次一并改 `$4`/`$5`。

顺带修掉一个静默 bug：`test_method` 的非法 `category_id` 原为 `unwrap_or(Uuid::nil())`，会静默返回空列表 200；现返回 400「category_id 需为 UUID」。

**证据边界要说清**：生产 `lims.qa_lims_test_methods`、`lims.qa_lims_analytes` 都是 **0 行**，`pg_stat_statements` 里也没有这两条列表查询的历史调用——所以 lims 这次**没有收益证据**，是预防性收口。可验证的只是「文本恒定 + 行为正确」：

- 部署（21:19–21:20，`install-release.sh`）：sha256、codesign、DSN 断言、探针 BFF/nginx 200、menu gate 0；台账 `server topems-server-84ea53523-20261207-211956`（`21:20:31`）。
- 接口：`GET /api/lims/test-methods` 200（52.2 ms，首请求冷）、`category_id=not-a-uuid` 400、`GET /api/lims/analytes` 无条件 26.1 ms / 带 status+search 25.8 ms 均 200。
- 再补 4 种不同组合（status / method_name+method_code / 翻页+category_id / analytes 翻页）各打一轮后，`pg_stat_statements` 里接口真实语句仍是：test_method **1 条**（calls=4）、analyte **COUNT + FETCH 各 1 条**（calls=3），不随组合增长。注意库里同时混有本次手工验证用的 `PREPARE tm/an(...)` 条目，那不是接口语句，统计时应排除。

lims 表一旦有真实数据，这套语句即按固定 2–3 条缓存，不会再分裂。

## 十一、crm 客户分群收口（预防性 + 修一处参数错位）

`crm/src/modules/customer_segmentation.rs` 有 `count_matching_customers`、`fetch_segment_customers` 两个同构函数，都在按「启用了哪些条件」拼 `$1..$n`，而且 **IN 列表按元素个数展开占位符**——条件组合 × 列表长度，语句文本完全不可复用（PR #504 → `20e75b090`）。

改为固定占位符：

| 占位符 | 条件 | 类型 / 写法 |
| --- | --- | --- |
| `$1..$4` | score_level / industry / company_size / status | `text[]`，`= ANY($n)`，空列表传 NULL |
| `$5` / `$6` | revenue min / max | numeric |
| `$7` / `$8` | score min / max | int |
| `$9` / `$10` | interaction_min / opportunity_min（相关子查询） | int |
| `$11` / `$12` | LIMIT / OFFSET（仅 fetch） | bigint |

参数抽成 `SegmentParams`（`from_criteria` 里把空列表折成 NULL），两个查询共用 `bind_segment_params!` 宏，避免两处 bind 顺序漂移；文件净减 131 行。

**顺带修掉一个会报错的 bug**：原 `score_max` 分支漏了 `param_idx += 1`，与紧随其后的 `interaction_min` 共用同一占位符；两者同时出现时 bind 数量多于占位符数，PG 报「bind message supplies N parameters, but prepared statement requires M」。现在各占 `$8`/`$9`。

验证（生产 psql，app 角色 + RLS）：

- COUNT 与 FETCH 两个形态各跑无条件、`score_levels=[A,B]`、`revenue_min+status`、以及原来必然出错的 `score_max+interaction_min+opportunity_min` 组合，均正常（无条件形态返回本租户可见的 3 行）。
- 部署后接口：`GET /api/crm/segments/auto` 200（52.9 ms，内建 8 个分群各跑一次 COUNT）、`GET /api/crm/segments` 200、`GET /api/crm/customers` 200。
- `pg_stat_statements`：接口分群 COUNT 只有 **1 条 queryid、calls=8** —— 8 个条件各不相同的内建分群共用同一条语句，这是本次最直接的证据。FETCH 形态 0 条（库里还没有已存分群，`GET /segments` 返回 0 条，fetch 路径未被调用，已用 psql 手工验证其正确性）。

数据边界：`crm.customers` 生产仅 8 行（本租户可见 3 行）、`customer_scores` 0 行，所以仍属小规模验证，绝对耗时无参考意义；收益体现在「语句不再随组合/列表长度分裂」。

## 十二、quality_management 三张列表收口（预防性，三表 0 行）

`mes/src/modules/quality_management/` 下三处列表函数同模式：`standard::list_standards`、`inspection::list_inspections`、`patrol::list_patrols`（PR #510 → `8826698e6`）。原来是「按启用条件拼 `$1..$n`」，search 用三个 ILIKE 塞同一个 idx，tenant 只在非超管时拼进去（导致语句个数还会随「超管/普通」二分裂）。

| 接口 | 占位符映射 | 备注 |
| --- | --- | --- |
| `GET /api/mes/quality/standards` | `$1` status、`$2` inspection_type、`$3` search（code/name/product_code 三 ILIKE 共用）、`$4/$5` LIMIT/OFFSET | |
| `GET /api/mes/quality/inspections` | `$1` tenant（NULL 即全量，超管用）、`$2` status、`$3` inspection_type、`$4` search（inspection_no/product_code/product_name）、`$5/$6` LIMIT/OFFSET | |
| `GET /api/mes/quality/patrols` | `$1` tenant、`$2` status、`$3` search（patrol_no/inspector/production_line）、`$4/$5` LIMIT/OFFSET | |

三处都用 `macro_rules!`（`qs_where!` / `qi_where!` / `qp_where!`）生成同一个 WHERE 片段，`concat!` 拼 COUNT/FETCH 常量语句，删除 `AssertSqlSafe`；`status` 枚举校验（非法值 400）保留在参数解析阶段，不进入 SQL。

生产预校验（psql `PREPARE` 固定文本）：无条件、全条件、超管无 tenant 三种形态 `EXPLAIN ANALYZE` 均正常，planner 对 `$n IS NULL` 短路有效。

部署后实测（`8826698e6`，22:01 CST）：

- standards 无条件 ×3 + status / inspection_type / search / 全条件，7 次调用全 200、total=0；inspections 无条件、`status=all`（应折叠为无条件）、inspection_type、search、`status=passed`、`status=failed`、全条件，7 次 200；`status=qualified` 这类非法值 400（旧版本同样 400，枚举值集是 pending/inspecting/passed/failed/rework/scrapped/concession_received）；patrols 5 次全 200。
- `pg_stat_statements`：三张表 COUNT 与 FETCH **各恰好 1 条 queryid**，共 6 条，calls 分别 7/7、7/7、5/5，与上述调用次数逐一对齐 —— search、status、类型条件完全不同的请求仍共用同一语句。
- 重启后首个请求出现一次 502（约 15 s），随后连续 3 次 200；与旧版重启后的首请求冷启动同类，非本次改动引入。

数据边界：`mes.quality_standards` / `quality_inspections` / `quality_patrols` 生产均为 0 行，索引只有主键；本次属**预防性收口，无收益数字**。可验证的是行为不变（200/400、total）与「语句不随组合分裂」（pgss 恒定 6 条）。





## 十三、svc/mes 全模块批量收口（预防性，21 张表 0 行）

前面四批是「单模块试点」，本节是**整服务扫尾**：`svc/mes` 剩下的 19 个模块、24 处动态拼 SQL 一次收完，把 `AssertSqlSafe` 从代码里清零（PR #516 → `a7c508e1f`，22:24 部署）。

盘点口径：`grep -rc AssertSqlSafe svc/mes/src` 得 20 个文件、44 处；`basics.rs` 最多（8 处），其余多为每文件 2 处。收口后 `grep -rn AssertSqlSafe svc/mes/src | wc -l` = **0**。共 20 文件、+775/−1142（净减 367 行）。

### 13.1 统一写法

每个 `list_*` 函数按同一套模板改写，不做花样：

1. **条件一律写成 `$n IS NULL` 短路表达式**：`($2::text IS NULL OR status = $2::text)`，布尔组合用 `AND` 串联，全部条件常驻 WHERE，不删分支。
2. **占位符次序固定**：tenant `$1` → 业务过滤 → search → `LIMIT`/`OFFSET` 固定占末两位。tenant 写成 `$1::uuid`，NULL 表示全量（超管），不再「非超管才拼 tenant」。
3. **search 多列共用同一占位符**：`(col_a ILIKE $3 OR col_b ILIKE $3 OR ...)`，参数侧 `filter(!empty).map(|s| format!("%{s}%"))`。
4. **`macro_rules!` 生成 WHERE 片段 + `concat!` 拼常量 SQL**：COUNT 与 FETCH 共用同一宏，杜绝两处漂移；`total: Option<i64>` 改 `i64`，去掉末尾 `unwrap_or(0)`。
5. **枚举/白名单校验留在参数层**：非法状态值直接 400，不进 SQL；原 `status IN ('available','active',...)` 这类**常量**白名单保留在 SQL 里（它们不随请求变化，不需要参数化）。

### 13.2 逐表占位符映射

| 接口 | 表 | 占位符 |
| --- | --- | --- |
| `GET /api/mes/teams` | `mes.teams` | `$1` tenant、`$2` status、`$3` search(team_code/team_name)、`$4/$5` |
| `GET /api/mes/workstations` | `mes.work_stations` | `$1` tenant、`$2` status、`$3` search(station_no/station_name)、`$4/$5` |
| `GET /api/mes/work-reports` | `mes.work_reports` | `$1` tenant、`$2` status、`$3` search(4 列)、`$4/$5` |
| `GET /api/mes/wips` | `mes.wips` | 无 tenant 谓词；`$1` status、`$2` search(4 列)、`$3/$4` |
| `GET /api/mes/traceability/quality-records` | `mes.quality_records` | `$1` status、`$2` record_type、`$3` order_id `::uuid`、`$4` batch_no、`$5` search(5 列)、`$6/$7` |
| `GET /api/mes/schedules` | `mes.production_schedules` | `$1` tenant、`$2` status、`$3` search(4 列)、`$4/$5` |
| `GET /api/mes/records` | `mes.production_records` | `$1` tenant、`$2` status、`$3` search(notes/operator_id::text)、`$4/$5` |
| `GET /api/mes/processes` | `mes.production_processes` | `$1` tenant、`$2` status、`$3` search(3 列)、`$4/$5` |
| `GET /api/mes/orders` | `mes.production_orders` | `$1` tenant、`$2` status、`$3` search(3 列)、`$4/$5` |
| `GET /api/mes/process-routes` | `mes.process_routes` | `$1` tenant、`$2` status、`$3` search(route_code/route_name)、`$4/$5` |
| `GET /api/mes/process-flows` | `mes.process_flows` | `$1` tenant、`$2` status、`$3` search(code/name)、`$4/$5` |
| `GET /api/mes/material-requirements` | `mes.material_requirements` | 无 tenant；`$1` status、`$2` search(4 列)、`$3/$4` |
| `GET /api/mes/boms` | `mes.material_boms` | 无 tenant；`$1` status、`$2` search、`$3/$4` |
| `GET /api/mes/material-issues` | `mes.material_issues` | 无 tenant；`$1` status、`$2` search、`$3/$4` |
| `GET /api/mes/material-returns` | `mes.material_returns` | 无 tenant；`$1` status、`$2` search、`$3/$4` |
| `GET /api/mes/equipment` | `mes.equipment` | `$1` tenant、`$2` status、`$3` search(3 列)、`$4/$5` |
| `GET /api/mes/equipment-oee` | `mes.equipment_oee` | `$1` tenant、`$2` shift、`$3` search（`LEFT JOIN mes.equipment` 取 equipment_name/equipment_code + oee.operator）、`$4/$5`；COUNT 与 FETCH 同带 join |
| `GET /api/mes/workshops` | `mes.workshops` | `$1` tenant、`$2` status、`$3` search(name/code)、`$4/$5` |
| `GET /api/mes/production-lines` | `mes.production_lines` | `$1` tenant、`$2` status、`$3` search、`$4/$5` |
| `GET /api/mes/shifts` | `mes.shifts` | `$1` tenant、`$2` status、`$3` search、`$4/$5` |
| `GET /api/mes/work-calendars` | `mes.work_calendars` | `$1` tenant、`$2` calendar_type、`$3` search(name/code)、`$4/$5` |

两处结构性问题单独处理：

- **`basics.rs` 四张表**（workshops / production_lines / shifts / work_calendars）原来是「空串 = 不过滤」+ `LIMIT {page_size} OFFSET {offset}` 直接把常量内插进 SQL，**分支数无上界**（任意页大小都产生一条新语句）。现在统一为 `Option` 参数 + `$4/$5`，四套宏 `ws_l_where!` / `pl_where!` / `sh_where!` / `wc_where!`。
- **`aps_scheduling::fetch_pending_orders`** 原按 `id IN ($1..$n)` 逐元素展开，批量大小直接决定语句文本；改为 `($1::uuid[] IS NULL OR id = ANY($1::uuid[]))` + `$2` tenant，`Some(vec![])` 仍在参数层 early-return 空结果。
- `work_order.rs` 仅剩一处**静态字符串**上多余的 `AssertSqlSafe` + `.to_string()`，直接删掉（该模块的 WHERE 已在第九节收口）。

### 13.3 验证

- 编译/静态：`cargo check -p topems-mes` 干净；`cargo clippy -p topems-mes --no-deps --all-targets` 0 warning；`cargo test -p topems-mes --lib` 458 passed。
- 生产预校验：本轮涉及的 21 张表**全部 0 行**（`mes.work_orders` 10 万行不属本轮任何表），故 SQL 正确性靠 `PREPARE` + `EXPLAIN ANALYZE` 手工验：teams 全条件、equipment_oee 带 join 的 COUNT、basics workshops 模板三代表均 0.16–0.26 ms、计划正常，`$n IS NULL` 短路生效。
- 部署（22:22–22:24，`install-release.sh`）：`cargo build --release -p topems-server` 8m01s（1 个既有 warning）；包 `topems-server-a7c508e1f-20261207-222239`，sha256 `3a0a7cfc44d5896bb10cb4f7a7988b7300635b42adaa7ff415f9d45dfdf207ce`；六步全过（sha256 → 解包验 arm64 → 备份 `.prev` → adhoc 重签 + DSN 断言 `topems_prod` → 重启 `gui/501/com.topems.server` → 探针 BFF/nginx 200、menu gate 0），回滚锚点 `bin/topems-server.prev` 指向 `8826698e6`。
- 接口：21 个列表端点 × 2 种形态（无条件、带 status/search 组合）全部 200、`total=0`，无 400/500。
- `pg_stat_statements`：21 张表 **COUNT 与 FETCH 各恰好 1 条 queryid**，合计 42 条，calls 均为 2（每端点打 2 次），不随条件组合增长。口径上有两个容易误判的干扰项，需排除：
  - 每张表还有一条历史遗留 `SELECT count(*) FROM mes.X WHERE tenant_id = $1`（calls=2，旧代码/其它路径产生），**不是本轮 SQL**；
  - 一条 `SELECT $1 t, count(*) FROM mes.teams UNION ALL ...`（calls=1）是多表行数统计，会把 `%count(*)%` 命中到多张表，按表统计时会重复计数。
  - `equipment_oee` 的 COUNT 形状是 `SELECT COUNT(*) as total FROM mes.equipment_oee oee LEFT JOIN mes.equipment ...`，在 pgss 里查 `%COUNT(*) as total%equipment_oee%` 会返回 0 行 —— 原因是 `pg_stat_statements` 按 queryid 合并同一归一化语句，本轮预校验时手工 `PREPARE o_cnt(...) AS SELECT COUNT(*) FROM mes.equipment_oee oee LEFT JOIN ...`（不带 `as total`）先入表，接口请求（2 次）+ 复测（3 次）+ 该次 EXPLAIN（1 次）共 6 次全部记在 `PREPARE o_cnt` 这一条上（`calls` 5+1=6），FETCH 侧仍是独立 1 条。把 `PREPARE%` 条目一起统计后，OEE 也是 COUNT/FETCH 各 1。

**证据边界**：21 张表生产数据 0 行、机上 `work_orders` 之外的 mes 表没有真实负载，本次属**预防性收口，没有可量化收益**；能证明的只有「语句文本恒定、行为不变（200/total=0）、AssertSqlSafe 归零」。真正收益（sqlx 预编译缓存复用率、prepare 次数）要等这些表进量后，用 `pg_stat_statements` 的前后 calls/条数对比来体现。

`where_clause` 类动态拼 SQL 的**剩余影响面**只有「sqlx 语句缓存复用率与 prepare 次数」，不改结果语义；至此 `svc/mes` 已清零，其他服务（`svc/lims` 之外）按同一模板单独立项、单独 PR 推进。
## 十四、finance 第一批：科目 / 币种 / 审计 / 税务列表收口（8 表 0 行 + 币种 24 行）

`svc/mes` 清零后按同一模板转向 `svc/finance`（全服务 27 文件 / 77 处，是剩余最大的一个）。本批先做**列表特征最明确、SQL 拼接最直白**的四个模块（PR #522，squash `3d59d90f7`；生产包由分支 HEAD `97042bdc3` 构建，22:48 部署）：4 文件、+123/−274、`AssertSqlSafe` 77 → 61（16 处归零）。

| 函数 | 表 | 原写法 | 收口后 |
| --- | --- | --- | --- |
| `currencies::list_currencies` | `core_finance_currencies` | `conditions` + `params: Vec<String>` 拼接，search 占 2 符，`is_active` 以 **String 绑定 bool 列** | `$1` search(共用 code/name)、`$2::bool` is_active、`$3/$4` LIMIT/OFFSET |
| `accounting_subjects::list_accounting_subjects` | `accounting_subjects` | 同上三条件各自占位，`deleted_at IS NULL` 前缀 | `$1` search、`$2` category、`$3` status、`$4/$5` |
| `audit_v52::list_rules` | `finance_audit_rules_v52` | category / is_active 二维分支 | `$1` category、`$2::bool` is_active |
| `audit_v52::get_findings` | `finance_audit_findings_v52` | 三条件 + `$LIMIT/$OFFSET` **字符串替换内插** | `$1` status、`$2` severity、`$3` entity_type、`$4/$5` |
| `audit_v52::get_alerts` | `finance_anomaly_alerts_v52` | 同上，含 `is_resolved` 布尔 | `$1` detection_type、`$2` severity、`$3::bool` is_resolved、`$4/$5` |
| `audit_v52::get_alert_history` | `finance_alert_history_v52` | 同上，两个布尔 | `$1` channel、`$2::bool` is_delivered、`$3::bool` is_acknowledged、`$4/$5` |
| `tax_v56::get_forms` | `finance_v56_tax_forms` | status 的占位序号随 form_type 有无在 `$1/$2` 间切换 | `$1` form_type、`$2` status（`LIMIT 500` 常量） |
| `tax_v56::get_rate_schedule` | `finance_v56_tax_rates` | 同上 | `$1` rate_type（入参名 tax_type）、`$2` jurisdiction（`LIMIT 200`） |
| `tax_v56::get_tax_plans` | `finance_v56_tax_plans` | 单条件 | `$1` status（`LIMIT 200`） |

顺带清掉 `tax_v56` 里两处**静态字符串**上多余的 `AssertSqlSafe`（`get_summary` 的 `GROUP BY form_type`、`get_draft_forms` 的 `status='draft'` 常量查询）——它们不含任何插值，包装只是噪声。

三个值得记的点：

1. `currencies` 原代码把 `is_active`（`Option<bool>`）`to_string()` 后绑到 `is_active = $n` 的参数上；sqlx 对 bool 参数会按列类型推断，String 绑定要么运行期报类型错、要么走隐式转换。改为 `$2::bool` 直接绑 `Option<bool>`，语义不变且消除了这个隐患。
2. `get_forms` / `get_rate_schedule` 原来的「有无前一个条件决定本条件是 `$1` 还是 `$2`」逻辑，在 `params` 绑定侧是隐式对齐的（None 时少 bind 一次，恰好对上序号）；这类写法一旦有人调整 bind 顺序就会错位（crm `score_max` 那次就是这么坏的）。固定占位符后两个 `Option` 都显式 bind，不再依赖「跳过一个 bind」的巧合。
3. `audit_v52` 的 `execute_rules` 用 `rule.condition["sql"]` 里**配置驱动的 SQL**，这是业务上的动态 SQL，必须保留 `AssertSqlSafe`；`update_rule` 的动态 SET 片段同理，属另一类（写入路径），不在本轮列表范围。

验证（生产 `97042bdc3`，22:48 CST）：

- 编译/静态：`cargo check -p topems-finance` 干净；`cargo clippy -p topems-finance --no-deps --all-targets` 0 warning；`cargo test -p topems-finance --lib` 非 DB 用例 **1237 passed / 4 failed / 1 ignored**，4 个失败全部是 `b3_collection_tests` 等需要 `TEST_DATABASE_URL` 的用例（本机 `topems_test_runner` 角色走 TCP 报 `28P01 password authentication failed`、走 socket 报 peer auth，属环境凭据问题，与本次改动无关，未计入回归）。
- 生产预校验（`SET ROLE topems_app` + `app.tenant_id` + RLS）：currencies 模板两形态 `EXPLAIN ANALYZE` 0.435 ms / 0.095 ms（16 行 / 2 行）；tax_forms 0.486 ms、findings COUNT 0.351 ms，`$n IS NULL` 短路正常。
- 接口：9 个列表端点 × 2 形态（无条件、带条件组合）**全 200**。`tax/forms?form_type=VAT&status=filed` 首次 400 是**参数层枚举校验**（`TaxFormStatus` 只收 draft/calculated/submitted/accepted/rejected），换 `status=draft` 后 200 —— 与本次 SQL 改动无关，旧版同样 400。`currencies?search=C&is_active=true` 返回 `total=1`（本租户可见 8 行中命中 1），是唯一有真实行返回的端点。
- `pg_stat_statements`：9 张表**共 13 条新 queryid**（currencies / accounting_subjects / findings / anomaly_alerts / alert_history 各 COUNT+FETCH 一对，audit_rules / tax_forms / tax_rates / tax_plans 只有 FETCH，本就无分页 COUNT），calls 2–4，与「base + combo + 首轮重试」次数对齐；条件组合完全不同的请求仍共用同一文本。
  - 其中 currencies 的 FETCH、findings 的 COUNT、tax_forms 的 FETCH 在 pgss 里显示为 `PREPARE p_c1 / p_a1 / p_t1` 开头，是本次预校验手工 `PREPARE` 先入表、接口调用按 queryid 合并进去（calls 3 而非 2），与前一轮 `o_cnt` 是同一现象。
  - 另注意 pgss 把 `WHERE TRUE` 归一化成 `WHERE $4`（常量 -> 参数），看文本时不要误判成语法错误。

数据边界：9 张表里 8 张生产 **0 行**，只有 `finance.core_finance_currencies` 有 24 行（NULL 租户 8 / platform 8 / 零租户 8），因此仍是**预防性收口**：可证的是「行为不变 + 文本恒定 + 两个参数错位隐患被消除」，没有可量化收益。

剩余 `finance` 61 处按模块分下一批：`sales_invoice`(4)、`mod.rs`(4)、`settlement_v55`(3)、`forecast_v53`(3)、`services/finance/{report,reconciliation,voucher,voucher_generation,refund,receivable,prepayment,payment_record,payable,collection,aging}`(各 1–3)、`risk_v54/risk_v59`、`reports_v57`、`decision_v60`、`compliance_v51`、`pg_materialized_views`；其中 `rule.condition["sql"]` 配置驱动 SQL 与 `update_rule` 动态 SET 属保留项，不按「清零」处理。

## 十五、finance 第二批：销售发票 / 结算 / 预测 / 风险 / 合规 / 报告 / 决策列表收口（8 文件 18 处 + 3 处坏 SQL 修复）

范围与处置：

| 函数 | 表 | 原写法 | 收口后 |
| --- | --- | --- | --- |
| `sales_invoice::list_sales_invoices` | `finance.sales_invoices` | WHERE 已是 `$1..$5` 的 `IS NULL` 常量 `where_sql`，但外层套 `AssertSqlSafe(format!(...))` | 删 `where_sql`，子句直接内联进字面量；`ORDER BY created_at DESC LIMIT $6/$7` |
| `sales_invoice::list_collection_records` | `erp_collection_records erc` | 同上（含相关子查询取 `si.id`） | 同上，`$5/$6`（原样保留子查询） |
| `settlement_v55::get_results` | `finance_v55_reconciliation_results` | 单条件 `match_status = $1` 拼接 | `WHERE 1=1 AND ($1::text IS NULL OR match_status = $1)` |
| `settlement_v55::list_invoices` | `finance_v55_invoices` | `status = $1` | 同上（`status`） |
| `settlement_v55::list_payments` | `finance_v55_payment_requests` | `id IN (SELECT request_id … WHERE status = $1)` | `($1::text IS NULL OR id IN (…))` |
| `forecast_v53::get_predictions` | `finance_cash_flow_predictions_v53` | 三条件拼接 + `$LIMIT/$OFFSET` **字符串 replace 内插** | `$1::uuid` entity_id、`$2` period、`$3` scenario，`is_synthetic = false` 常量前缀，分页改绑 `$4/$5`（COUNT 只到 `$3`，文本各自恒定） |
| `forecast_v53::get_variance` | `finance_budget_variances_v53` | 三条件拼接 | `$1::uuid` budget_item_id、`$2` period、`$3` classification |
| `risk_v54::evaluate_risk` | `finance_v54_risk_*` | **坏 SQL**：`conditions = vec!["$1"]` 从不 bind；category 用 `format!("'{}'")` 字符串内插（注入面）；`FROM table` 后直接 `AND category = $2`，无 WHERE 无 bind | `WHERE ($1::text IS NULL OR category = $1)`，绑 `req.category.as_deref()` |
| `risk_v54::get_review_results` | `finance_v54_review_results` | 两条件拼接 | `$1` entity_type、`$2` entity_id，`LIMIT 500` |
| `risk_v59::get_signals` | `finance_v59_fraud_signals` | **坏 SQL**：写 `AND signal_type = $2` 却只 bind 一次，带条件必报 `no parameter $1` | `$1` 单占位符 + `IS NULL` 短路 |
| `compliance_v51::ControlPoint::list` | `finance.finance_control_points` | 三条件，占位序号由 `match (is_some, is_some)` 算 | `$1` category、`$2::bool` is_active、`$3` risk_level，`ORDER BY code, created_at DESC` |
| `compliance_v51::RiskAssessment::list` | `finance.finance_risk_assessments` | control_point_id / risk_level 二维切换 | `$1::uuid`、`$2` risk_level |
| `reports_v57::list_reports` | `finance_v57_generated_reports` | `deleted_at IS NULL` + status 拼接 | `$1` status，`LIMIT 500` |
| `reports_v57::get_insights` | `finance_v57_insights` | insight_type 拼接 | `$1` insight_type，`LIMIT 200` |
| `decision_v60::get_active_alerts` | `finance_v60_alerts` | severity / metric_name 二维，`placeholder` 变量决定 `$1/$2` | `$1` severity、`$2` metric_name，`WHERE status = 'active'` 常量前缀，`LIMIT 200` |
| `decision_v60::list_executions` | `finance_v60_schedule_executions` | task_id 拼接 | `$1::uuid` task_id，`LIMIT 200` |

保留不动的 4 处：`mod.rs` 的 `count_rows` / `count_by_status` / `sum_amount` / `sum_overdue`，表名是运行时传入的标识符，`format!` 拼接属 `AssertSqlSafe` 的合法用途（标识符无法参数化）。

三个修掉的既存缺陷：

1. **`evaluate_risk` 带 category 时语句非法**。原代码把 category 值直接字符串化进 SQL，SQL 里又没有 `WHERE`，实际执行必然是「`FROM finance_v54_risk_assessments AND category = …`」这种语法错误——这个分支此前只要传 category 就 500。同时它是明确的 SQL 注入面（值来自请求体，未转义引号）。改为参数绑定后两个问题一并消除。
2. **`get_signals` 缺 `$1`**。原 SQL 在有 signal_type 时是 `… FROM t AND signal_type = $2`，既没有 WHERE 又只有 `$2`，Postgres 报 `there is no parameter $1`。改为单占位符后恢复正常。
3. **`get_predictions` uuid 列绑 text**。`finance_cash_flow_predictions_v53.entity_id` 在 `information_schema` 里是 `uuid`，原代码 `.bind(eid: &String)` 落到 uuid 列（`uuid = text` 无运算符），带 entity_id 必失败。改为函数入口 `Uuid::parse_str` 成 `Option<Uuid>`，失败返回 `sqlx::Error::Protocol`；`get_variance` 的 `budget_item_id` 同为 uuid，一并按此处理。

这三处都是**只在带条件时才炸**，所以此前一直没在无条件列表上暴露——这也说明「固定占位符」顺带把隐藏的分支 bug 翻了出来，是本轮除缓存复用之外的实质收益。

数据边界：本批涉及 15 张表，其中 12 张生产 **0 行**；有真实数据的三张是 `finance.sales_invoices`(2)、`finance.erp_collection_records`(2)、`finance_v57_insights`(39)。所以发票列表、回款列表、洞察列表三个端点可以给出真实行返回，其余仍属预防性收口。

生产预校验（`SET ROLE topems_app` + `app.tenant_id`，`PREPARE` + `EXPLAIN (ANALYZE, BUFFERS) EXECUTE` 全 NULL）：6 条代表语句（发票 COUNT/FETCH、预测 COUNT/FETCH、活跃告警、控制点）全部可准备可执行，执行时间 0.16–0.34 ms；计划里 Filter 只剩 RLS 条件，说明 `$n IS NULL` 已被优化器常量折叠掉，短路不产生运行期开销。

验证（生产 `91d960ac8`，2026-12-08 03:56 CST，包 `topems-server-91d960ac8-20261208-035618.tar.gz`，sha256 `83f153fb…`）：

- 编译/静态：`cargo check -p topems-finance` 干净；`cargo clippy -p topems-finance --no-deps --all-targets` 0 warning；`cargo test -p topems-finance --lib`（`--skip _db_tests`）**1237 passed / 4 failed / 1 ignored**，4 个失败仍全是 `b3_collection_tests` 的 DB 凭据问题，与本批无关。
- 接口：15 个列表端点无条件**全 200**；带条件 23 次调用**全 200**。两处非 200 都在参数层：`finance-v55/invoices?status=validated` 400（该接口枚举只收 pending/recognized/verified，换 `verified` 后 200）；`forecast-v53/cash-flow/predictions?entity_id=not-a-uuid` 在首版部署里是 500（`sqlx::Error::Protocol` 透传），补了 handler 侧预校验后返回 400 并带明确提示——这条是本批唯一一次「部署后回改再重发」，包因此从 `f383c98ae` 换成 `91d960ac8`。
- 真实行返回：`sales-invoices` 无条件 `total=2`、`?status=issued` `total=1`、`?status=issued&invoice_type=standard` `total=0`；`sales-collections` 无条件 `total=1`（`erp_collection_records` 与 `sales_invoices` 各 2 行）；`finance_v57/insights` 表里 39 行但本租户 RLS 下可见 0 行。
- `pg_stat_statements`：15 张表共 **18 条 queryid**，与「3 种发票形态 × 3 次 + 其余各 2–4 次」逐一对齐。`sales_invoices` COUNT/FETCH calls 各 9，`erp_collection_records` 各 4，`predictions` FETCH 5；`predictions` 的 COUNT 在 pgss 里显示为 `PREPARE fc_c(uuid,text,text)`（calls 5），是生产预校验的 `PREPARE` 先入表、接口调用按 queryid 合并进去，与 mes 那轮 `o_cnt`、第一批 `p_a1/p_c1` 是同一现象，统计时已合并计数。其余各表 1 条 FETCH、calls 3–4。
  - 注意 `finance_v55_invoices` 的 FETCH 在 pgss 里被归一化成 `WHERE $2=$3`（原文本是 `$1::text IS NULL OR status = $1`），是 pgss 的常量/参数归一化，不是语法问题。
  - 列表里那条 `SELECT $1, count(*) FROM finance.sales_invoices UNION ALL …`（calls 1）是表水位统计脚本，属干扰项。

## 十六、finance 第三批：services 层列表与报表查询收口（12 文件 24 处）

| 函数 | 表 | 原写法 | 收口后 |
| --- | --- | --- | --- |
| `collection::list_collections` | `erp_collection_records` | `sql`+`count_sql` 两串拼接，`limit_idx` 三元判断 | `$1` tenant、`$2` status（`COALESCE(status,'pending')`）、`$3` customer_id、`$4/$5` 分页 |
| `payable::list_payables` | `erp_payables` | 同上（supplier_id） | `$2/$3` 短路 + `$4/$5` |
| `receivable::list_receivables` | `erp_receivables` | 同上（customer_id） | 同上 |
| `prepayment::list_prepayments` | `erp_customer_prepayments` | 同上 | 同上 |
| `payment_record::list_payment_records` | `erp_payment_records` | 同上（supplier_id） | 同上 |
| `refund::list_refunds` | `erp_refund_records` | 三条件 + `2 + cond.len()` 算序号 | `$2` status、`$3` source_type、`$4` customer_id、`$5/$6` 分页 |
| `reconciliation::list_sessions` | `core_finance_reconciliation_sessions` | `data_param_idx`/`count_param_idx` 双游标 | `reco_type::text = $2`、`status::text = $3`、`$4/$5` |
| `reconciliation::get_items` | `core_finance_reconciliation_items` | `param_idx` 从 3 递增 | `source_type::text = $3`、`match_status::text = $4` |
| `report::get_ledger` | `core_finance_ledger` | 三条件各自按前序有无切换 `$2/$3/$4` | `$2::uuid` account_id、`$3` account_code、`$4` period |
| `report::get_balance_items` | `accounts`+`ledger` | `format!` 把 `SUM(debit-credit)` / `SUM(credit-debit)` 三分支拼进 SQL | SQL 内 `CASE WHEN $2::text IN ('liability','equity')`，文本恒定 |
| `report::get_income_items` | 同上 | `format!` 两分支 | SQL 内 `CASE WHEN $2::text = 'income'` |
| `voucher::list_vouchers` | `core_finance_vouchers` | status/period 二维切换 | `$2::text IS NULL OR status = $2::public.voucher_status`、`$3` period |
| `voucher::export_vouchers` | `core_finance_vouchers`+`lines` | status/period/ids 三条件递增 | `$2` status（同上转型）、`$3` period、`$4::uuid[]` + `ANY()` |
| `voucher_generation::list_generation_rules` | `finance_voucher_generation_rules` | 两条件 | `$2/$3` |
| `voucher_generation::generate`（payment 源） | `core_finance_payments` | `id = ANY($2)` 只在 ids 非空时拼；空/非空两种文本 | `$2::uuid[] IS NULL OR id = ANY($2::uuid[])` |
| `voucher_template::list_templates` | `finance_voucher_templates` | 两条件 | `$2/$3` |
| `u8_import::list_import_records` | `finance_u8_import_records` | `param_idx` 递增 | `$2/$3` |

四个枚举列（`reconciliation_type` / `reconciliation_status` / `item_source` / `match_status`）都是 `information_schema` 里的 `USER-DEFINED` 类型，SQL 侧必须 `列::text = $n` 才能与 text 参数比较；Rust 侧 `Option<Enum>` 先 `to_string()` 再绑 text。`voucher_status` 走的是原代码已有的「文本绑定 + `$n::public.voucher_status` 显式转型」，这个写法是为了规避 sqlx 在无缓存连接上自省未知自定义类型、覆盖 unnamed 语句槽触发 26000，原样保留。

报表那三处是本批唯一改变**表达式结构**的地方：原来 `amount_expr` 是三个常量字符串之一，由 `AccountType` 决定，再 `format!` 拼进 SELECT。改为 SQL 内 `CASE` 后，`$2` 既是筛选条件（`account_type::text = $2`）又是分支判据，一条语句覆盖全部类别。语义等价（income→贷方、liability/equity→贷方、其余→借方），代价是 `CASE` 每行多一次文本比较，在几十行科目规模下不可测。

**一个必须记下来的发现**：`payable::list_payables` 与 `receivable::list_receivables` 目前**没有任何路由调用**（`grep '\.list_payables('` / `\.list_receivables('` 只命中定义自身）。线上 `/api/finance/payables`、`/api/finance/receivables` 走的是 `modules/operational.rs` 里的 handler，查的是 `finance.payables` / `finance.receivables`——和 service 层的 `erp_payables` / `erp_receivables` 是**两套表、两套 SQL**。所以这两个方法的收口是纯预防，没有接口证据可给；同时这也暴露了 finance 列表的重复实现，值得单独立项收敛（不在本轮范围）。

保留 18 处（均为不可参数化标识符或配置驱动 SQL）：`aging`(2：`direction` 白名单选 `erp_receivables/erp_payables` 与 `customer_name/supplier_name` 列)、`pg_materialized_views`(1：bucket 列名白名单)、`modules/mod.rs`(4：表名运行时参数)、`audit_v52`(2：`rule.condition["sql"]` 配置驱动 + 动态 SET)、`accounting_subjects`(6)、`currencies`(3：写路径动态 SET)。

验证（生产 `3cb11c7c8`，2026-12-08 04:21 CST，包 `topems-server-3cb11c7c8-20261208-042144.tar.gz`，sha256 `bb4b0b75…`）：

- 编译/静态：`cargo check` 干净；`clippy --no-deps --all-targets` 0 warning；单测 1237 passed / 4 failed（仍为 `b3_collection_tests` 库凭据）。
- 生产预校验：7 条代表语句（payables、refunds、对账会话、对账明细、报表 `CASE`、凭证导出、源付款单）`PREPARE + EXPLAIN ANALYZE` 全部通过，0.08–0.26 ms；枚举 `::text`、`uuid[]` 短路、`voucher_status` 转型都实测可用。
- 接口：14 个 GET 端点无条件全 200；13 条带条件全 200；`POST /vouchers/export` 用 `format=csv/excel/pdf` 各一次全 200（`total_count=14` 行凭证行）。`/api/finance/payables`、`/receivables` 的 `total=1` 来自 `finance.payables`/`finance.receivables`，与本批改的 `erp_*` 表无关。
- `pg_stat_statements`：本批实际产生 queryid 的表 11 张 / 约 17 条（collection、payment_records、prepayments、refunds、对账两表、ledger、vouchers 列表+导出、生成规则、模板、u8 导入、报表两处 `CASE`），calls 2–3；`erp_payables`、`erp_receivables` 无 queryid（未接线）。
  - 报表两条在 pgss 里归一化成 `IN ($2 /*, ... */)` 与 `= $4`，是参数化列表/常量折叠后的显示，不是文本分裂。
  - `PREPARE p1..p7` 各 1 次是预校验语句，与接口调用分属不同 queryid，未合并计数。
  - 干扰项：`SELECT $1,count(*) FROM finance.erp_payables UNION ALL …` 是表水位脚本。

数据边界：`core_finance_vouchers` 9 行（接口 `items=7`，差 2 行是软删/租户过滤）、`core_finance_voucher_lines` 18、`core_finance_accounts` 56、`core_finance_ledger` 8、`core_finance_payments` 2 有真实数据；`erp_payables`、`erp_refund_records`、对账两表、生成规则、模板、u8 导入、预付款、付款记录均 0 行。因此列表类多数仍属预防性，可证的是行为不变、文本恒定、枚举类型比较正确。

## 十七、finance 应收应付页字段对齐（P1a）

起因是第三批收尾时发现的「双表双实现」：前端 `FinanceReceivablePayablePage` 的数据源是 `GET /api/finance/receivables` / `/payables`（`operational.rs`，查 `finance.receivables` / `finance.payables`），但两个 schema 的字段是按 `apps/web/src/api/erp/types.ts` 的 ERP 口径定义的（`receivable_no` / `payable_no` / `invoice_no` / `currency` / `balance` / `settlement_status` / `collection_progress`）。后端实际返回 `invoice_number` / `received_amount` / `paid_amount`，没有编号、币种、余额、核销状态列。

三处错配（均为静默失败，不报错）：

| 位置 | 错配 | 后果 |
| --- | --- | --- |
| 字段名 | 前端写 `invoice_no`，后端读 `invoice_number` | 列表编号列空白；创建必填校验通过但提交后后端 `invoice_number` 为空 → 400「发票号不能为空」 |
| 台账状态枚举 | 前端 options 是 `active/inactive/archived`，后端 `ReceivablePayableStatus::DB_VALUES` 是 `draft/approved/posted/cancelled` | 状态列显示原始值、chip 颜色回 default |
| 筛选参数 | 应收 filters 的 `id` 是 `settlement_status`，后端列表只认 `status` | 筛选条件被忽略 |

处置：

- 后端 `row_to_receivable_json` / `row_to_payable_json` 补三个派生字段，不新增表列：
  - `balance = max(amount - received_amount/paid_amount, 0)`（`Decimal` 计算）
  - `settlement_status`：`received<=0 → unpaid`、`received>=amount → paid`、其余 `partial`、`status=cancelled → written_off`
  - `currency`：固定 `CNY`，两张表没有币种列，按本币记账（注释已写入代码）
- 前端：`invoice_no → invoice_number`；删 `receivable_no` / `payable_no`（后端无此列，不做假编号）及对应的列表列、搜索字段、表单分组；状态 options 与 colorMap/labelMap 改 `draft/approved/posted/cancelled`，新增 i18n `k105-k108`；应收 filters 改 `status`。`collection_progress` / `payment_progress` 前端本来就用 `amount` 与已收/已付计算，不需要后端补。
- 代码 PR #547（squash `f4ed7979e`），分支 `feat/finance-ar-ap-p1a`。

验证（生产 `abf1dd830`，2026-12-08 04:49 CST，包 `topems-server-abf1dd830-20261208-044901.tar.gz`，sha256 `7c1e7fbdf…`）：

- `cargo check -p topems-finance --lib` 干净；`tsc --noEmit` 干净；`eslint` 单文件干净（本机 `vitest` 缺模块，前端单测未跑，靠 tsc 与接口实测兜底）。
- `GET /receivables` → `invoice_number=QA26-SINV-2612-001`、`amount=120000.00`、`received_amount=0`、`balance=120000.00`、`settlement_status=unpaid`、`currency=CNY`、`status=approved`。
- `GET /payables` → 同上，`balance=48000.00`、`settlement_status=unpaid`。
- `POST /receivables`（`{"invoice_number":…,"customer_name":…,"amount":100}`）→ 200，返回 `status=draft`、`balance=100.00`、`settlement_status=unpaid`；`DELETE` → 200。应付同，测试数据已清理。
- 台账：`2026-12-08T04:49:00+0800 … topems-server-abf1dd830-…tar.gz finance 应收应付页字段对齐(P1a)`。

未做（P1b，见 §十六 收尾与本文件同目录的 `20261208-finance-ar-ap-dual-impl-triage.md`）：回款、预付、核销、账龄仍读写 `finance.erp_receivables` / `finance.erp_payables`，与页面所示 `finance.receivables` / `payables` 是两套表。按模块边界（`erp.*` 由 `svc/erp` 事件消费者维护，finance 不跨写），正确方向是废弃 `finance.erp_*`、核销回写走 `PaymentReceived` / `PaymentMade` 事件。该项涉及约 160 处 SQL 与列语义映射，未在本批动。

## 十八、finance 应收应付页收敛到台账表（方案 B）

第十三至十七节之后，应收应付页与台账分属两套表的两条链路。方案 B 把页面整体切到台账表，是唯一不破坏状态机与回款链的做法。

**迁移** `20261208060000_finance_erp_ar_ap_page_align.sql`（生产已应用）：`finance.erp_receivables` 补 `project_id / contract_id / project_name / payment_schedule`；`finance.erp_payables` 补同 4 列 + `settlement_status`（`NOT NULL DEFAULT 'unpaid'`）；按「同租户同票号不存在」条件迁入 `finance.receivables` / `finance.payables` 的单据行；建 `(tenant_id, invoice_no)` 部分索引。应收侧现有 1 行单据与台账同票号（`QA26-SINV-2612-001`），按条件跳过——台账那行 135600 来自销售发票自动建单，是真源，不能用 120000 的手测单覆盖。应付侧迁入 1 行（`QA26-PINV-2612-001`，48000，`active/unpaid/CNY`）。

**后端** `operational.rs` 的应收应付 7 个 handler 全部改读写 `finance.erp_receivables` / `finance.erp_payables`：

| 点 | 变化 |
|---|---|
| 列表/详情 | 列名 `invoice_no`；补 `receivable_no / payable_no / settlement_status / currency`；搜索命中票号或编号 |
| 状态筛选 | `ReceivablePayableStatus` → `ErpLedgerStatus`（`active/inactive/archived`） |
| 创建 | 接受 `invoice_no`（兼容 `invoice_number`）；默认 `active`；生成 `AR/AP + YYYYMM + 4 位` 编号；写 `settlement_status='unpaid'`、`currency='CNY'` |
| 更新 | 状态流转走 `ErpLedgerStatus::can_transition_to`（`archived` 终态）；`received_amount / paid_amount / settlement_status / payment_schedule` 改 `COALESCE`，只在显式传值时覆盖 |
| 删除 | `can_delete` 只放 `inactive/archived`；并发条件由 `COALESCE(status,'pending')` 改为 `status = 当前值` |

同批修两个真实缺陷：更新接口原来无条件写 `received_amount`/`paid_amount`，前端不传就归零，会把已收/已付金额清空；`aging.rs` 的账龄明细与趋势按 `status = 'unpaid'` 过滤，而台账 `status` 只有 `active/inactive/archived`，条件恒不成立、账龄永远为空——改为 `settlement_status IN ('unpaid','partial')`（应付侧随本次补列后同样成立）。

**前端** `receivablePayable.ts`：字段 `invoice_number` → `invoice_no`；状态选项与筛选改三态；新增 `receivable_no` / `payable_no` 只读列；`settlement_status` 直接展示台账列。i18n 中 `k105/k106/k107` 改为「启用/停用/已归档」，新增 `k109/k110`；同时补齐 en 侧 `k82–k110` 缺失项（P1a 只落了 zh，英文页面此前显示原始 key）。

**验证**：`cargo check -p topems-finance` 干净；单测 `1237 passed / 4 failed`，四个失败仍是 `b3_collection_tests` 的 TCP 凭据问题，与基线一致；`tsc --noEmit` 与 eslint 干净；迁移后生产台账 5/1 行，应付迁入行 `active/unpaid/CNY`。

**部署**：commit `0ae45a0a8`，包 `topems-server-0ae45a0a8-20261208-051953.tar.gz`（sha256 `3722909c…`），05:19 安装，探针全绿。接口复验：应收列表 5 行、应付 1 行，字段为 `receivable_no/payable_no + invoice_no + settlement_status + currency + active`；账龄由空转为 `0-30天 504.00 / 4 条`；创建 `QA26-B-TEST-001` 生成 `AR2026120006`（`active/unpaid/CNY`，项目名落库），停用后删除成功；对已收 135600 的行做更新，`received_amount` 保持不清零。测试行已物理删除，台账回到 5 行。

## 十九、finance 应收应付 P2 死码与表边界清理

方案 B 之后 `finance.receivables / payables` 的写路径清零。P2 做三件事，全部零行为变更：

**删掉 8 个未挂路由的 handler**。`modules/mod.rs` 里应收、应付各有 `get / create / update / delete` 四个 `*_handler`，定义完整（含 JWT 与租户解析）却从未出现在任何 Router；路由只注册了 `operational.rs` 的实现和 `aging / batch / settle`。这四对是「看着能用、挂上就绕过 P1a 契约」的隐患入口，本次整体删除，连带删掉只为它们服务的 `ReceivableQueryParams` / `PayableQueryParams`。`cargo check` 无新增警告。

**表注释**（迁移 `20261208070000`，生产已应用）：四张表写清边界——`finance.receivables / payables` 标为历史单据表、写路径停用；`finance.erp_receivables / erp_payables` 标为应收应付台账真源，并注明 `status`（`active/inactive/archived`）与 `settlement_status`（`unpaid/partial/paid/written_off`）两套状态的含义。只写注释、不改结构，可回滚。

**保留项与残留**：service 层 `get/update/delete_receivable(_payable)` 仍有单测覆盖、暂无生产调用，作为内部 API 保留（`create_*`、`batch_*`、`settle`、`ensure_*`、`aging` 均为活跃）。`list_receivables` / `list_payables` 依旧无调用，与 handler 一起标注待后续清理，不在本批扩大范围。

**验证**：单测 `1237 passed / 4 failed`（与基线相同，四个仍是 `b3_collection_tests` 的 TCP 凭据）；`cargo check` 干净；发布后 `/api/finance/receivables`、`/payables` 列表与 CRUD 复验通过。

## 二十、应收应付收尾：死方法与演示种子

P2 留下的两处尾巴一并清掉，均不涉及运行面。

**删 `list_receivables` / `list_payables`**（`services/finance/receivable.rs`、`payable.rs`）：全仓无调用，页面列表早已由 `operational.rs` 的 SQL 承担。方法体连同 `derive_settlement` 相关分支一起移除，`cargo check` 无未用警告。

**演示种子切台账**（`database/seeds/seed_demo_finance_sales_data.sql`）：原 seed 把 3 条应收、3 条应付写进 `finance.receivables/payables`，而页面已读台账表——新环境初始化后页面会是空的。现改为写 `finance.erp_receivables/erp_payables`：编号 `AR/AP-2026-000x`，`status` 映射 `posted/approved → active`、`draft → inactive`，`settlement_status` 按已收/已付比例设 `unpaid/partial/paid`，币种 `CNY`；幂等键从 `invoice_number` 改为 `receivable_no/payable_no`；校验块同步改表、改状态集合（`active/inactive/archived` + `unpaid/partial/paid/written_off`）。

**为什么不重新发布**：两处改动都不在服务运行路径上（一个是无调用方法，一个是只在初始化时执行的 seed），`693e93def` 之后没有新的路由/行为变化；下一次有功能变更时一并带上即可。

**验证**：`cargo check` 干净；单测仍为 `1237 passed / 4 failed`（基线同）。

### 部署（2ca3c6f0c）

本批与后续并行批次的变更一起上线：包 `topems-server-2ca3c6f0c-20261208-060503.tar.gz`（sha256 `4ee3617241c8ff967f869d520da8fbf453640860a419ff02442f62d4aaafaef5`，87MB），2026-12-08 06:05 安装，探针 BFF=200 / nginx=200 / menu=0，回滚锚点 `.prev` = `693e93def`。`release-ledger.jsonl` 记 commit `2ca3c6f0c`，`bin/topems-server.sha256` = `d2d184ae524c450ea842e3c193f2b357f3769cb729e7ca1480cc3d641df6b991`。

发布基线说明：构建起点是 `db1a2dfc4`（本批收尾），构建开始前主干已推进到 `2ca3c6f0c`（含 communication 端点批次 #570/#574~#579），故按 `2ca3c6f0c` 出包；安装时主干又前进到 `80c40edd9`（#572/#575/#580 的 openapi/i18n/flow 变更），这两个 commit 未纳入本包，下一次发布补齐。生产接口复验：health 31 模块、`degraded_count=0`，应收列表 200（`AR2026120005/4/3`），账龄 `0-30天 504.00 / 4 条`。
