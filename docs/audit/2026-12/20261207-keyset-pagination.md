# 工单列表 keyset 深翻页（2026-12-07）

> 关联：`20261207-c-group-closeout.md` §3.4 第 1 项。

## 问题

列表默认 `ORDER BY created_at DESC`，分页走 `OFFSET`。生产 10 万行、日期区间命中 68,360 行时：

| 位置 | 计划 | Buffers | 数据库耗时 |
|---|---|---|---|
| 第 1 页 | Index Scan，命中即停 | ~3.3k | 3–10 ms |
| OFFSET 99,980 | 必须跳过 10 万索引项 | ~100k | 313 ms |

接口层深翻页 167–172 ms，且随页号线性增长。

## 设计

- 新增可选参数 `cursor`，格式 `<created_at 微秒时间戳>:<uuid>`，取自上一页响应的 `next_cursor`。
- 传入 `cursor` 时忽略 `page`，条件改为行比较：
  `(wo.created_at, wo.id) < (to_timestamp(ts/1e6), cursor_id)`，排序 `created_at DESC, id DESC`。
- 响应用 `next_cursor` 字段；**满页才下发**，不满页即末页。
- 不传 `cursor` 时完全走原 `OFFSET` 分支，前端零改动即可上线。
- 索引 `20261207180000`：`(tenant_id, created_at DESC, id DESC) WHERE deleted_at IS NULL`。旧索引 `idx_work_orders_tenant_created` 保留（其它只按时间的查询仍用）。

## 关键点：id 决胜列不是可选项

生产压测数据 10 万行的 `created_at` 全是同一个值（`2026-12-01T03:43:26.466045Z`，批量直插同一 `now()`）。只靠 `created_at` 做游标会整页重复或跳页；改用 `(created_at, id)` 行比较 + `id DESC` 索引后，实测连续 8 页 160 行 **0 重复、created_at 单调非增**。

## 实测（生产 `topems_prod`，接口层 p50）

| 场景 | 耗时 |
|---|---|
| 第 1 页（offset 模式，含 total） | 100 ms |
| 第 500 页（offset 模式） | 88 ms |
| keyset 续页第 1–6 页 | **46.6–51.0 ms，恒定** |
| 第 4996 页（offset 模式） | 167 ms |

数据库层：keyset 深位置 `Index Scan` 命中 20 行即停，**0.13 ms / 23 buffers**（vs OFFSET 313 ms / 100k buffers）。

keyset 每页仍执行 `COUNT(*)` 拿 total（约 14–37 ms），所以接口稳定在 ~50 ms 而非 15 ms。若前端能接受「续页不重算 total」，可再加 `with_total=false`，把 keyset 续页压到 15–20 ms；这属下一项契约变更，本期不做。

> 2026-12-07 更新：该契约变更已按「默认跳过」落地（#468）：cursor 续页默认不计数、`total` 为 `null`，需要时显式 `with_total=true`。生产实测续页 p50 28–39 ms，详见 `20261207-p1-perf-baseline.md` 第八节。

## 兼容与风险

- 前端不改也能用（offset 分支保留）；要吃到收益需在列表翻页处改用 `next_cursor`。
- `cursor` 只做格式解析（`ts:uuid`），非法即 400，不做签名；因为游标只决定「从哪开始扫」，不放大可见范围（租户条件仍由 SQL 与 RLS 双重约束）。
- 新增索引增加写入成本（每个 INSERT 多维护一个 btree），10 万行实测建索引 < 1 s。

## 前端接入（2026-12-07）

`MesWorkOrderPage` 用「游标栈 + offset 回落」双轨，页码跳转保留：

- `cursorStack[i]` 记录第 `i+2` 页的起点游标（`cursorStack[0]` 恒为 `null`）。
- 当前页在栈里有游标 → 请求带 `cursor`（不传 `page`）；没有（首页或未走过的跳页）→ 传 `page` 走 offset。
- 响应有 `next_cursor`（满页才给）→ 写入 `cursorStack[currentPage]`；没有 → 截断后面的栈。
- 筛选条件、每页条数变化 → `cursorStack` 重置为 `[null]`。

效果：顺序前进/后退不随页深变慢；直接跳到未访问的页仍可用（走 offset，慢一次），跳过去之后的下一页又能继续走游标。代价是「点上一页」会重发首页请求（无缓存），这是 React Query per-page 查询的正常行为。

改动文件：`apps/web/src/api/mes/types.ts`（`cursor` 参数）、`apps/web/src/api/mes/workOrder.ts`（参数透传 + `next_cursor` 类型）、`apps/web/src/components/mes/MesWorkOrderPage.tsx`（游标栈与请求分支）。

验证：`npm run typecheck` 通过；`npm run build` 通过。`MesWorkOrderPage.test.tsx` 在本机 vitest 进程 OOM（DoubaoWork 沙箱 Node 内存限制，非断言失败），未能在本机跑通，需 CI 或本地正常 Node 环境复跑。

## 部署记录

- 迁移 `20261207180000` 已在本地与生产执行；生产账本 1094 → **1095**。
- 后端二进制 `d348fad74909`（本地 release 构建 16m22s）；部署前备份 `topems-server.bak-20261207-1715`；`launchctl kickstart` 后 health 200 / 35 ms。
- 回滚方式：`cp topems-server.bak-20261207-1715 topems-server && launchctl kickstart -k gui/501/com.topems.server`。
