# MES 工单列表：分页/搜索/状态 + 车间/日期筛选下推（2026-12-07）

## 背景

B4 浏览器实测发现工单列表三处缺陷：只返回 10 条（未走服务端分页）、搜索框输入无反应、状态 Tab 不生效；车间下拉是 i18n 文案（`workshop_1/2/3`），与真实值域 `pp.work_station_name` 完全错配；车间与日期都在当前页内过滤，翻页即失效。本批一并收口。

## 后端（`svc/mes/src/modules/work_order.rs`）

- `ListWorkOrdersQuery` 新增 `work_station`（精确匹配 `pp.work_station_name`）、`planned_from` / `planned_to`：
  - `planned_from` → `wo.plan_start_date >= ($n::date)`
  - `planned_to` → `wo.plan_start_date < (($n::date) + INTERVAL '1 day')`
  - 会话时区 Asia/Shanghai；先用 `NaiveDate::parse_from_str(raw, "%Y-%m-%d")` 校验，非法直接 400（`planned_from 需为 YYYY-MM-DD`），不落到 PG cast 变 500。
- COUNT 与 LIST 同步补 `LEFT JOIN mes.production_processes pp ON pp.id = wo.process_id`——原 COUNT 只 `FROM mes.work_orders wo`，引用 pp 会报列不存在。
- 新增 `GET /api/mes/work-orders/work-stations`：`SELECT DISTINCT pp.work_station_name … ORDER BY 1`，返回 `{data:{work_stations:[...]}}`。
- **路由顺序**：静态段 `/work-orders/work-stations` 必须注册在 `/work-orders/{id}` 之前，否则请求被当成 id（首版实测报「无效的工单ID」）。

## 前端

- 工位下拉改由 `workStations()` 端点驱动，值域与列表展示同源。
- 日期区间用原生 date 输入，`planned_from`/`planned_to` 直接下推。
- `queryKey` 加入工位、起止日期四个槽位；客户端过滤全部移除，分页复用后端 total。

## 验证读数（qa26_admin 真实 JWT）

| 场景 | API total | SQL 对拍 | 浏览器 |
| --- | --- | --- | --- |
| `planned_from=2026-12-01&planned_to=2026-12-07` | 3891 | 3891 | 共 3891 条，第 1/390 页 |
| 单日 `2026-12-07` | 555 | 555 | — |
| `work_station=CNC 加工工位` | 0 | — | — |
| 日期 + `status=completed` | 556 | — | — |
| `planned_from=abc` | 400 提示 | — | — |
| 清空日期 | 100000 | — | 共 100000 条，第 1/10000 页 |

说明：QA26 演练租户 `mes.work_orders` 100,003 行（10 万 `QA26-PERF-*`），`work_station_id`/`process_id` 全为 NULL、`plan_start_date` 全填充（2026-06-11 ~ 2026-12-07）。因此工位下拉值域为空（只剩「全部车间」）属正确表现；真实租户值域为 `CNC 加工工位` / `总装工位` / `激光切割工位`。

## 构建与部署纪律

- `cargo check -p topems-server` 绿灯不代表可构建：增量缓存会掩盖缺件，release 全量编译才暴露（本批曾统一报 `topems_shared_core::search` 不存在）。
- release 构建必须 `SCCACHE_DISABLE=1`：sccache 会复用不带新字段的旧 `shared-core` 产物。
- 分支与 `origin/main` 曾互补缺件（本地 `ci/green-main-20261203` 有 `search.rs` 缺 7 个 `scopes.rs`，main 相反，且仓库为 shallow clone 无共同祖先）。本批改为**基于 `origin/main` 重放三个提交**，避免把缺件带上主干。
- 发版二进制必须 `strings <bin> | grep -c planned_from` 校验新增参数确实进包。
- 部署：server sha `a8dc484165d4`（316M，备份 `topems-server.bak-20261207-1416`）；前端 `dist/topems-datefilter2-20261207/web`（`current` 已切换）。回滚：`cp ~/topems/bin/topems-server.bak-<ts> ~/topems/bin/topems-server && launchctl kickstart -k gui/501/com.topems.server`。

## 遗留

- 10 万条演练数据暂未清理（`DELETE FROM mes.work_orders WHERE work_order_no LIKE 'QA26-PERF-%'`），按用户要求保留。
- 工位筛选在 QA26 租户下无可选值域，需真实租户或补 `process_id` 演练数据才可实测。
