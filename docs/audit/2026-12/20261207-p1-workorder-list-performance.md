# P1 工单列表性能：`COUNT` 与深翻页（2026-12-07）

> 范围：`GET /mes/work-orders`（`svc/mes/src/modules/work_order.rs::list_work_orders`）。
> 环境：生产 `topems_prod`，租户 `2029d3a7…`（QA26 演练数据，10 万行工单 + 3 行演示行），测量时另起事务并 `SET LOCAL app.rls_system='on'`。
> 关联迁移：`20261207150000_mes_work_orders_tenant_plan_start_index.sql`（生产已执行并登记，账本 `1091 → 1092`）。

## 问题定位

列表接口每次请求都跑一条精确 `COUNT(*)`，再跑 `LIMIT/OFFSET` 取页。生产实测计划显示：

- `COUNT`（租户 + 计划开始日期区间）：`Parallel Seq Scan on work_orders`，`Rows Removed by Filter 48056`，`shared hit=2128` —— 冷态 **483ms**、热态 **8.4ms**；
- 现有索引只有 `idx_work_orders_tenant_created (tenant_id, created_at DESC) WHERE deleted_at IS NULL`，`plan_start_date` 区间没有可用索引，只能全表过滤；
- 深翻页 `ORDER BY created_at DESC LIMIT 10 OFFSET 99980`（无筛选）：基线 **77ms / 100,091 buffers**（含 6.3MB 磁盘排序）。

结论：`COUNT` 的成本不在聚合本身，而在**缺少 `(tenant_id, plan_start_date)` 前缀索引**；深翻页的成本在排序，索引本身不提供筛选区间上的有序性。

## 处置：一条覆盖索引

```sql
CREATE INDEX IF NOT EXISTS idx_work_orders_tenant_plan_start
    ON mes.work_orders (tenant_id, plan_start_date, created_at DESC)
    INCLUDE (status)
    WHERE deleted_at IS NULL;
```

- `tenant_id` 前缀定位租户，`plan_start_date` 紧随其后直接产出区间扫描；
- `created_at DESC` 让「区间内按创建时间倒序」在索引内有序；
- `INCLUDE(status)` 让 `COUNT` 命中 `status IN (…)` 时仍可 index-only；
- `WHERE deleted_at IS NULL` 与查询谓词一致，索引更小。

## 读数（生产，同一事务，热缓存）

| 场景 | 处置前 | 处置后 | 计划变化 |
|---|---|---|---|
| `COUNT`（租户 + 日期区间 + status） | 冷 483ms / 热 8.4ms | **0.99ms**（34 buffers） | `Parallel Seq Scan` → `Index Only Scan`，`Heap Fetches: 0` |
| `COUNT`（租户 + status，无日期） | 热 8.4ms / 冷约 480ms 量级 | 16ms（789 buffers，冷读 780） | `Parallel Seq Scan` → `Parallel Index Only Scan` |
| 深翻页 `OFFSET 99980`（无筛选） | 77ms / 100,091 buffers | **23ms**（Sort 外部归并 3.3MB） | 仍 `Seq Scan + Sort`，排序量受行数约束 |
| 深翻页（日期区间内 `OFFSET 3880`） | 未单测（同量级） | **5.9ms**（`Index Scan` + quicksort 370kB） | 区间扫描从索引来，排序在内存完成 |

日期筛选是列表最常用的入口（默认就是近一周），因此「483ms → 1ms」是本轮的主要收益；全量计数在热缓存下与原先持平（8–16ms 波动），冷态明显改善。

## 没有做的两件事及原因

1. **应用层 `COUNT` 缓存**：实现过（`InMemoryCache<i64>`，10s TTL，key = 租户 + 规范化筛选参数），编译通过，但索引把 `COUNT` 打到 1ms 后收益不足 1ms，却引入「新建工单后总数 10s 不变」的语义副作用，已回退，未进本批。
2. **keyset 分页替换 `OFFSET`**：深翻页已从 77ms 降到 23ms（筛选场景 5.9ms），而 keyset 需要把前端的「页码 + 总页数」交互改成「游标 + 上一页/下一页」，属契约改造，成本与收益不匹配，登记到 C 组按季度窗口评估。

## 复现

```bash
# 生产（本机 xingzhai 为 superuser，可直接 psql -d topems_prod）
psql -d topems_prod -At <<'SQL'
BEGIN;
SET LOCAL app.rls_system = 'on';
EXPLAIN (ANALYZE, BUFFERS) SELECT count(*) FROM mes.work_orders wo
 WHERE wo.deleted_at IS NULL
   AND wo.status IN ('pending','in_progress','paused','completed','cancelled')
   AND wo.tenant_id = '2029d3a7-9165-4710-b198-c72cbe970f60'::uuid
   AND wo.plan_start_date >= (('2026-12-01'::date)::timestamp AT TIME ZONE 'Asia/Shanghai')
   AND wo.plan_start_date < ((('2026-12-07'::date)+1)::timestamp AT TIME ZONE 'Asia/Shanghai');
COMMIT;
SQL
```
