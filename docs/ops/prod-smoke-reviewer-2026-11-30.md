# 生产环境登录与功能测试记录（reviewer / 2026-11-30）

## 一、域名与入口

| 项 | 结论 |
| --- | --- |
| `www.topems.net` | **不存在**：`dig`/AliDNS DoH 均返回 NXDOMAIN（Status 3，权威返回 `net.` 的 SOA），该域名没有委派，**不指向生产机** |
| `topems.net` | 同样 NXDOMAIN |
| 真实生产域名 | `www.topmap.net`、`app.topmap.net`（Cloudflare NS `peaches/sterling.ns.cloudflare.com`） |
| 链路 | Cloudflare（172.67.204.59 / 104.21.85.89）→ cloudflared tunnel（`www/app.topmap.net → http://127.0.0.1:80`）→ nginx → `127.0.0.1:8099` 单体 |
| 冒烟 | `https://www.topmap.net/` 200（1.6s）、`/health` 200、静态资源 6/6 命中 200、SPA 深链全 200 |

> 本机 `dig` 对 53 端口外发被拦（换 4 个公共 DNS 均无响应），但系统解析与 HTTPS 正常，域名结论用 DoH 校验，可信。

## 二、reviewer 登录

- 登录成功，返回 `role=admin`、`is_superuser=true`、`tenant_id=00000000-0000-0000-0000-000000000001`。
- 前端登录页正常渲染，登录后跳 `/dashboard`，工作台 KPI、模块状态、告警、待办均有数据。
- 页面级网络请求 148 条，**0 条失败**；控制台只有 1 条无关警告（`Deprecated API for given entry type`）。
- 无租户头请求 `crm.customers` / `iam.users` 均 400，RLS 上下文 fail-closed 生效。

## 三、发现的问题

### P1 工站管理列表恒为空（已定位到代码）

- 现象：`/mes/workstations` 页面「工作站总数 0」，MES 看板「工站利用率 TOP 0」。
- 数据侧：`mes.work_stations` 有 4 条（WS-01..04，`tenant_id` 正确，RLS 下 `topems_app` 能查到 4 条）。
- 根因：接口把状态硬编码成旧枚举
  - `svc/mes/src/modules/work_station.rs:221`：`WHERE ws.deleted_at IS NULL AND ws.status IN ('available','active','inactive')`
  - 同文件 `:488` 详情查询同样硬编码
  - 而库里实际状态是 `running` / `idle`，永远不匹配 → `total=0`。
- 影响：工站列表、工站详情、工站利用率、APS 里依赖工站的展示。

### P2 MES 看板「共 0 台设备」

- 接口 `/api/mes/equipment/statistics` 返回 `total=9, in_use=4, idle=4, maintenance=1`；`/api/mes/equipment` 返回 `total=9` 且 9 条明细。
- 页面仍渲染「共 0 台设备」→ 前端取值/字段映射错误（后端数据正常）。

### P3 基础数据为空，业务页大面积无数据

| 表 | 行数 |
| --- | --- |
| `master_data.uoms`（计量单位） | 0 |
| `master_data.materials`（物料） | 0 |
| `wms.inventory`（库存） | 0 |

- 「库存查询」显示「暂无数据 0-0 共 0 条」；物料/单位下拉为空，采购、生产、库存类单据无法正常录入。
- 这是功能可用性缺口，不是清理项。

### P4 生产库里残留测试数据

- `bi.reports` 全库只有 1 条报表：**`Smoke Report`**（冒烟测试遗留），会出现在报表列表中。

### P5 生产看板混入演示占位卡片

- MES 看板顶部出现「供应商评估报表（未更新）」「研发项目进度报表 10s」「试验记录报表 12 小时」「实验室检验统计」——与生产看板无关的静态占位（demo 残留），且 `bi.reports` 只有 1 条，说明这些卡片不是真实数据。

### P6 菜单树重复与错位

- `public.core_menus` 共 **454 条，`parent_id` 全部为 NULL**；**453 条 `tenant_id` 为 NULL**（1 条属于默认租户）。
- 同名重复：`仪表盘` 12 条（12 个模块各自的 dashboard）、`供应商管理` 4 条、`合同管理` 3 条、`采购订单` 3 条、`物料管理` 3 条、`客户管理` 2 条（`/crm/customers` 与 `/erp/customer-management`）。
- 侧边栏表现为：CRM 的「客户管理/销售漏斗/计费管理」被挂在「供应链」下，且「客户管理」出现两次，「供应链」标题重复。

### P7 工作台告警为误报

- 告警内容：「ERP 服务 0/2 实例在线」「CRM 服务 0/5 实例在线」。
- 生产是单体部署（一个 `topems-server` 进程、8099 端口），库里也没有服务实例表，这类「实例在线数」按微服务拓扑探测，必然为 0。

### P8 性能与抖动

- 抽样 58 个无参 GET：**57 个 200**，1 个 400（`/api/search` 缺 query 参数，属正常但无友好提示）。
- 慢请求（经 Cloudflare 全链路）：`/api/core/audit/access-logs` 3.6s、`/api/monitor/alerts` 3.5s、`/api/monitor/alerts/statistics` 3.5s、`/api/pm/analytics/project-trend` 3.3s、`/api/pdm/bom-compare` 3.1s、`/api/ehs/checks` 3.1s。
- 测试过程中出现 2 次 15s 超时（`/api/qms/inspections`、`/api/hrm/employees`），立即重测均 200（1.3s/2.2s）→ 首包/网关抖动，非稳定故障。

### P9 安全观察

- `access_token` 与 `refresh_token` 都存在 `localStorage`（`token_expiry_ts`、`refresh_token`、`csrf_token_expire` 亦在），一旦有 XSS 即可直接取走会话。
- `reviewer` 是 `is_superuser=true` 的超管账号，用于演示评审时可接受，但不宜长期保留。

## 四、结论

- 域名问题明确：**www.topems.net 不存在**，生产入口是 **www.topmap.net**。
- 系统整体可登录、可导航、核心列表（CRM 客户、MES 工单、MES 设备、SCM 供应商/采购单、WMS 库存、BI、财务、移动端设置）接口全 200。
- 真正需要修的是 P1（状态枚举写死，工站全空）、P2（设备数前端取值）、P6（菜单重复/错位）、P4/P5（演示与冒烟残留）、P3（基础字典补种子）；P7 属产品口径问题（单体不该按实例数报警）。

---

## 10. 处置记录（2026-11-30 第二轮：P1/P2/P3/P4/P5）

### 10.1 P1 工站恒为 0 —— 数据归一 + 取值约束（已生效，双端）

- 迁移 `20261201002000_mes_work_station_status_normalize.sql`：`running`/`maintenance`/`in_use` → `active`，`idle`/`free` → `available`，空值兜底 `active`，并加 `chk_work_stations_status` 约束锁死取值集合（`available|active|inactive`），末尾断言集合外取值为 0。
- 回滚 `database/rollback/20261201002000_*.rollback.sql`（仅删约束，映射不可逆）。
- 不重发二进制：接口 SQL 的 `status IN (...)` 与新枚举一致，数据归一后立即返回。
- 验收：dev 全量归一通过；生产 4 条 → WS-01/02/04 `active`、WS-03 `available`；`/api/mes/workstations` 返回行集，看板「工站利用率 TOP 4」有数据。

### 10.2 P3 基础字典为空 —— 补计量单位（已生效，双端）

- 迁移 `20261201003000_master_data_uoms_seed.sql`：默认租户补 16 条通用单位（PCS/EA/SET/UNIT/BOX/PKG/ROLL/KG/G/T/M/MM/M2/M3/L/H），按 `tenant_id + uom_code + deleted_at` 幂等。
- 只补字典，不造物料/库存业务数据（`materials`、`wms.inventory` 仍为 0，需业务录入）。
- 验收：`/api/master-data/uoms` 返回 16 条。

### 10.3 P4 冒烟残留 —— 删除（已完成）

- 生产 `bi.reports` 仅 1 条 `Smoke Report`（id `00000000-0000-0000-0000-000000000099`），删前确认 `bi` 下无子表外键（`report_execution_records` 表不存在），已删除。
- 验收：`/api/bi/reports` 返回 `data: [] , total: 0`。

### 10.4 P5 看板错位文案 —— 修正键位（已进生产构建）

根因：`pages.index.k0..k16` 这一整段被错误写成「报表清单」（研发项目进度报表/试验记录报表/实验室检验统计…），而 MES 看板把它当作「自动刷新间隔 / 产量趋势 / 设备状态分布 / 待保养台数 / 最后更新 / 连接中」等标签复用，导致看板出现「研发项目进度报表 10s」「1研发项目进度报表」这类串词。

处置（不动共享 `pages.index.*`，避免影响其它页面）：
- `apps/web/src/components/mes/ProductionDashboardPage/index.tsx` 全部改用 `mes.index.*` 语义键。
- `apps/web/src/components/mes/ProductionDashboardPage/components/EquipmentStatusPanel.tsx` 改用 `mes.equipment_status.*`（标题「设备状态」、右上「共 N 台设备」、图例 运行/维护/故障）。
- `apps/web/src/i18n/locales/{zh,en}/mes.json` 新增 20 个语义键。
- P2「共 0 台设备」复测为 **9 台**（后端 `total=9/in_use=4/idle=4/maintenance=1`，前端取值正常），原 0 属旧构建 + 旧数据叠加，不再单列修复。

### 10.5 前端发布与缓存事故（重要经验）

- 发布方式：本地 `pnpm build` → `rsync` 到生产 `~/topems/dist/topems-29d3d84-20261130/web/` → `ln -sfn` 切 `dist/current` → `nginx -t && -s reload`。
- **事故**：切换后先用 `--delete` 整目录覆盖，导致 Cloudflare/浏览器仍持有的旧 `index.html` 指向已被删除的旧分块 → 新增分块 404、页面白屏。
- **处置**：把上一版 `topems-web-261129-2023/web/assets/` 合并回新目录（两台前端产物共存，3372 个文件），旧入口恢复可用。
- **加固**：`topems.conf` / `topems-ssl.conf` 增加
  `location = /index.html { add_header Cache-Control "no-cache, must-revalidate"; }`，
  先 `nginx -t`（含零 warn 门禁）后 reload；此后入口 HTML 不再被缓存，`/assets/*` 仍为 7d immutable。
- 验收：`curl https://www.topmap.net/` 200 且 `cache-control: no-cache, must-revalidate`；新入口引用的 40 个资源经 CF 全部 200。

### 10.6 仍未处理（需另行决策）

- **P6 菜单重复/错位**：侧边栏「供应链」下挂了 CRM 的客户管理/销售漏斗/计费管理，「客户管理」出现两次（CRM `/crm/customers` 与 ERP `/erp/customer-management` 都是有效路由）。导航由前端 `module-configs/*` 静态配置驱动，非 `core_menus` 数据；改动涉及信息架构，需先定归口再动。
- **P9** token 存 localStorage（XSS 可取会话）、reviewer 超管账号评审后回收。
- 异地备份目标不可达、生产演练/门禁库与历史 dump 清理，见 `prod-deploy-audit-2026-11-30.md`。

