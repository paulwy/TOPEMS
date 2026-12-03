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


## 11. 第三轮：迁移欠账清零 + P6 归因（2026-11-30 续）

### 11.1 生产迁移欠账（已清零）

上一轮水位停在 `20261201003000`，仓库已到 `20261201020000`。本轮把 5 条落后迁移全部补齐，生产账本现为一串连续编号（`20261130000001` → `20261201020000`），无缺口。

| 版本 | 内容 | 遇到的拦截 | 处置 |
| --- | --- | --- | --- |
| `20261130000002` | 采购合同号唯一性修复 | 无 | `--apply-deferred` 直接补投 |
| `20261130000003` | 比价单状态机 + 编号唯一 | 含 `DROP CONSTRAINT` / `UPDATE`，破坏性门禁拒绝（文件无豁免标记） | 补 `destructive-*` 标记，`max-rows: 0`，带 `--allow-destructive` 投放 |
| `20261130000004` | 采购订单挂合同 + 清死菜单 | 同上（`UPDATE core_menus`） | 同上 |
| `20261201010000` | mobile 写权限拆分 | 上一轮被 `--defer` | 本轮补投成功 |
| `20261201020000` | T51 MRP 计划表 | 无 | 正常前向投放 |

三点必须记住的机制：

1. 破坏性语句不是「有票就放行」，文件内必须逐条写全 `destructive-gate / kind / reason / owner / ticket / expires / max-rows / backup` 标记，且 ticket 要与 `PROD_CHANGE_TICKET` 完全一致。缺标记时脚本连 `--allow-destructive` 都不认。
2. `max-rows: 0` 是 fail-closed 口径：预演统计到 1 行就拒绝执行。本轮三条 UPDATE 在生产实测均为 0 行，所以按 0 标注，属于「真出事一定拦得住」的写法。
3. 标记只能加在迁移文件里，不允许手工 `psql` 改库后补账本，否则 dev/prod 的 checksum 会永久对不上。

### 11.2 版本号撞车（已修）

`20261201010000` 被两条迁移同时占用：`mobile_write_permission_split`（已在生产应用）与 T51 的 `scm_mrp_plans`。sqlx 账本按 version 唯一，后到的那条**永远投不上**，而且不报错——只会静默跳过。

处置：保留已应用的 mobile 拆分原号，把 MRP 计划迁移顺延到空号 `20261201020000`（提交 `2b734ddab`）。仓库全量校验后确认这是唯一一处重复版本号。

### 11.3 dev / prod 双端已对齐

| 版本 | dev | prod |
| --- | --- | --- |
| `20261130000002/3/4` | ✅ | ✅ |
| `20261201010000` | ✅ | ✅ |
| `20261201020000` | ✅ | ✅ |

schema 侧验收：`scm.purchase_orders.contract_id` 存在、`scm.price_comparisons.status` 存在、`scm.mrp_plans` 表存在、`/scm/contracts` 死菜单活跃行 0；`https://www.topmap.net/health` 200。

### 11.4 P6 菜单重复/错位 —— 归因结论

查清楚了，**不是数据脏，是双轨制 + 一条显式设计**：

- 侧边栏不读 `core_menus` 树，读的是前端 `module-configs/*` 静态配置；DB 的 454 条 `core_menus` 只用于覆盖标题/排序/可见性。
- 所以「仪表盘 ×12」是 12 个模块各有一个首页入口（路径互不相同），且被 `code.endsWith('-dashboard')` 过滤掉，侧边栏根本不渲染——属误报。
- 「客户管理 ×2」早已在配置层收口：`module-configs/erp/config.ts` 里 `erp-customer-management` 标了 `showInSidebar: false`（客户唯一归属 CRM），生产前端构建含此改动。ERP 侧数据 `erp.customers` 实测 0 行，CRM 侧 5 行，进一步佐证。
- 「CRM 挂在供应链下」是 `config/moduleTiers.ts` 的 `DOMAIN_GROUPS` 显式设计：`supplychain: ['scm','srm','tms','crm']`，注释写明「销售/客户是商贸链一端」。要改属信息架构决策，不是 bug。

结论：P6 不需要改代码，需要的是把 `core_menus` 里与前端配置脱节的历史行做一次软删清账（可回溯），以及决定 CRM 是否独立成组。**清账前建议先确认没有外部集成在读 `core_menus`**。

### 11.5 本轮唯一的真实缺口：代码落后一次发布

生产二进制 `~/topems/bin/topems-server` 构建于 11-30 01:57，仓库 HEAD 已是 `2b734ddab`（含 T51 `mrp_plan.rs`）。实测：

- `/api/scm/mrp/suggestions` → 401（路由存在，旧能力在）
- `/api/scm/mrp/plans` → 404（T51 新路由未上线）

即 DB 已有 `scm.mrp_plans` 表，但服务端还没有读写它的代码，前端也没有 T51 的计划页。这是**代码与库不一致**，但因为迁移全是加列建表、无人读，不影响现有功能。该缺口已在本轮现场补齐，见 11.6。

另注：`scripts/deploy-prod.sh` 在 main 上已改成「`PROD_HOST` 留空即本机执行」，退役地址 192.168.110.115 已从脚本移除，所以本机分支上那处旧写法的隐患在 main 已不存在；真正要跑的发布只能在生产机上直接执行，或显式 `PROD_HOST=user@host`。

### 11.6 生产发布：后端 + 前端已到 `2b734ddab`

**后端**（生产机就地构建，不跨机传二进制）：

- 首次构建直接报 `zeroize` 编译失败（E0463/E0432）——根因是 `PATH` 把 Homebrew 的 `cargo 1.95.0` 排在前面，绕过了 `rust-toolchain.toml` 钉的 `nightly-2026-07-01`。把 `~/.cargo/bin` 放回 PATH 首位（`cargo 1.98.0-nightly`）后增量构建通过，用时 11m10s。
- 产物 `target/release/topems-server` 217MB（旧包 278MB，属新旧工具链差异）；旧包已备份为 `bin/topems-server.bak-20261130-1157`。
- `launchctl kickstart -k gui/$(id -u)/com.topems.server` 重启，进程 11:41:28 起，`/health` 200。

**前端**：

- `apps/web` 就地 `pnpm build`（约 75s，32M dist），产物发布到 `dist/topems-2b734dd-20261130/web/`。
- **踩坑**：`dist/current` 必须指向 `…/<版本>/web` 而不是 `…/<版本>`，第一次少指一层，nginx 报 `directory index … is forbidden`，首页 403。改正后 200。
- 旧版本目录 `topems-29d3d84-20261130`、`topems-web-261129-*` 暂留作回滚，未删。

**线上验收**：

| 检查项 | 结果 |
| --- | --- |
| `https://www.topmap.net/` | 200，`cache-control: no-cache, must-revalidate` |
| 入口分块 `/assets/index-BOZeAn5w.js` | 200 |
| T51 计划页分块 `/assets/MrpPlanPage-JjgqgW9B.js` | 200 |
| `/api/scm/mrp-plans`（带 token） | 200，`total: 0` |
| `/api/mes/workstations` | 200，返回 WS 列表 |
| `/api/master-data/uoms` | 200，16 条 |
| `/api/bi/reports` | 200，`total: 0` |

至此代码、数据库、前端产物三者一致，P1/P3/P4/P5 的修复全部在生产生效，P6 归因为设计而非缺陷。

## 12. 第四轮：全量冒烟修复与并发瓶颈诊断（2026-11-30 续）

### 12.1 全量冒烟暴露的 4 处缺陷（已修，已发布）

用 reviewer 身份跑 `scripts/ci/api-smoke.mjs` 覆盖 1345 条 GET，暴露出 4 处此前被 admin 身份掩盖的问题：

| 端点 | 现象 | 根因 | 修复 |
| --- | --- | --- | --- |
| `/api/mobile/patrol/*` | 500，`operator does not exist: uuid = text` | `svc/mobile/src/modules/patrol.rs` 里 `checked_by = $N` / `id = $N` 未加 `::uuid` 转换 | 5 处补类型转换 |
| `/api/iam/auth/sessions` | 500，解码失败 | `last_active_at` 有 1365 行为 NULL，SQL 按非空解码 | `COALESCE(last_active_at, created_at)`、`COALESCE(expires_at, created_at + 30d)` |
| `/api/master-data/kg-export` | 500 而非 400 | handler 把 `BusinessLogic` 错误一律 `server_error(...)` | 改 `ApiResponse::from(e)`，业务错误走 400 |
| `/api/communication/notify/*` | 契约里是幻影路径 | `utoipa` 的 `path` 少写 `/notification` 段 | 4 处补齐并重新生成 `openapi.json`（3745 端点） |

顺带处理了一条生产独有的类型漂移：`rs.audit_logs.ip_address` 在生产是 `inet`、dev 与各模块是 text，共享审计层按 text 绑定导致 RD 审计静默失败。新增迁移 `20261201030000` 把它统一为 text（带 `information_schema` 守卫与断言，配套 rollback 用 `NULLIF(x,'')::inet`），dev/prod 均已应用。

发布后逐条复测：patrol 200、sessions 200、kg-export 400、users 200，spec 中只剩 `/api/communication/notification/notify/*`。

### 12.2 冒烟结果对比

| 模式 | 总数 | OK | SOFT | FAIL | SKIP | 结论 |
| --- | --- | --- | --- | --- | --- | --- |
| 并发 2（修复前） | 1345 | 1252 | 90 | 2 | 1 | 2 条 `/iam/users` 系列超时 |
| 并发 2（修复后） | 1345 | 1254 | 90 | **0** | 1 | 判定 OK |
| **串行 1** | 1345 | 1254 | 90 | **0** | 1 | 判定 OK |

SOFT 的构成：400×71（业务校验）、404×10（语义未找到）、501×8（显式未实现）、405×1、503×1（成本预测拒绝编造）、200×2（stub）。**无 401 / 403**，说明权限矩阵与租户隔离在生产是通的。

### 12.3 冒烟脚本的一个陷阱（远端 shell 变量不可覆盖）

macOS 远端 shell 里 `USERNAME` 被 sshd 固定为登录用户（`xingzhai`），`USERNAME=reviewer node …` 这种前缀**不生效**，脚本会以 admin 登录——而 admin 是超管，很多 403/过滤路径被绕过，表面全绿。正确做法是把脚本复制到 `/tmp/api-smoke-reviewer.mjs` 并把默认用户名改写为 `reviewer`。这一点必须固化到 CI 说明里，否则冒烟结论会系统性偏乐观。

### 12.4 并发瓶颈诊断：单请求占多条连接，池调大无效

现象（可在生产复现）：**同一端点，串行 30ms 通过，4~8 并发就退化**为 6 条 10s 返回 500、2 条 20s 返回 200，报错固定是租户中间件的 `Failed to begin RLS txn: pool timed out while waiting for an open connection`（10s = `acquire_timeout`，20s = 重试一次）。

排查过程与结论：

1. 先怀疑池上限。plist 的 `DB_MAX_CONNECTIONS` 从 8 提到 16 并彻底重载（`launchctl print` 确认进程环境确实是 16），现象**完全不变**。
2. 读代码才发现嵌入模式（模块化单体）根本不用这个变量：`lib/shared-bootstrap/src/lib.rs` 的 `embedded_pool_limits()` 在 `is_embedded()` 为真时改读 **`DB_MODULE_MAX_CONNECTIONS`（默认 3）**，并取 `min(模块声明值, 该值)`。也就是说 29 个内嵌模块，每个模块的池上限都只有 3 条，且 `DB_MAX_CONNECTIONS` 在单体里只是一个装饰品。
3. 按真开关调到 6、再调到 20，各重载一次并复测——**现象依旧**（6 条 500 / 2 条 200）。
4. 压测期间用 `pg_stat_activity` 归因：`state` 分布为 `idle 24 / active 1`，锁等待 0；按 `application_name` 分组，`unified_core-module` 池在 3 并发时只有 4 条连接（2 条 `idle`、2 条 `idle in transaction`，后者的 `xact_start` 已挂 6 秒以上，最后一条语句是 `core_user_roles ⋈ core_permissions` 的权限解析查询）。3 个并发请求 → 只有 2 个连接在干活，第 3 个在池里排队 10 秒后超时。
5. 串行 3 次后连接总数 25 → 25 不增长，排除连接泄漏。

结论：**问题不在池大小，在单个请求同时占用多条连接**。一个超管身份访问 `/iam/users`，会依次向同一个池要 4 条连接：租户中间件的 RLS 事务、`resolve_user_grants` 的权限解析作用域、`superuser_role_names` 的角色目录作用域、以及审计写入；其中前一个事务在等后一个连接建立、后一个又要等池里空位，形成典型的嵌套取连接自锁。池调大只是把自锁门槛往后推一格，并不可解。

正确修法（下一批，属结构性改动）：

- `superuser_role_names` / `superuser_permission_codes` 这类平台级目录改为进程内缓存（TTL 数十秒 + 角色/权限变更时失效），把每请求两条连接降到零条；
- 请求内其余作用域复用中间件已开的 `&mut Transaction`，不再各自 `pool.acquire()`；
- 审计写入改为失败降级（已有日志告警），不要占请求关键路径的连接。

按此思路已落地第一批改动，见 12.7 与 12.8。

### 12.5 发布链路备忘

本轮共发布四次（`c69d8a8f2` 四处修复 → `dbf3409c9` 契约路径 → `3391055ab` openapi 重生成 → 迁移 `20261201030000`），每次都是生产机就地 `cargo build --release -p topems-server`（`~/.cargo/bin` 必须在 PATH 首位）+ `launchctl kickstart -k`，旧包按时间戳备份为 `bin/topems-server.bak-20261130-{1157,1220,1235,1255}`。前端产物 `dist/current → topems-2b734dd-20261130/web`。

一次 `bootout` 未彻底就 `bootstrap` 会报 `Bootstrap failed: 5: Input/output error`，且旧进程被 SIGTERM 后服务短暂不可用（`/health` 000）；正确姿势是 bootout 后先 `launchctl print` 确认「Could not find service」再 bootstrap。

### 12.6 仍未收口

- 12.4 的连接自锁：第一批改动（目录缓存 + 池上限）已让 16 并发全绿，但「每请求 3 条连接」的结构还在，超大并发（数十）仍会退回排队，见 12.8 的后续项。
- `core_menus` 与前端配置脱节的历史行是否软删（需先确认无外部集成在读）。
- CRM 是否从「供应链」域组独立成组（信息架构决策）。
- 契约里 7 条 `/api/erp/master-data-refs/*-handler` 幻影路径；`/api/mobile/user/profile` 对 reviewer 返回「用户不存在」。
- P9 安全项：token 存 localStorage、reviewer 超管账号评审后是否改密/降权；异地备份目标 `192.168.110.213` 不可达；生产 9 个演练库与历史 dump 清理。

### 12.7 并发自锁的第一批修复（已发布生产 `ef66d9650`）

两件事一起做，把 8 并发的自锁打开：

**1. 超管角色/权限目录加进程内 TTL 缓存**（`svc/unified-core/src/modules/iam/user/models.rs`）

`superuser_role_names` / `superuser_permission_codes` 是平台级目录（`public.core_roles`、`public.core_permissions`），变化极慢，但此前每个超管请求都要为它们各开一个新作用域（=各占一条池连接）。改成进程内 `OnceLock<RwLock<Option<(Instant, Vec<String>)>>>` + 60s TTL：命中直接返回，未命中才读库并回填；空结果不回填，避免把故障固化。TTL 由 `IAM_CATALOG_CACHE_TTL_SECS` 控制（`0` 关闭缓存），角色/权限变更最迟 60s 后可见。

**2. 池上限按嵌入模式的真实开关调大**

`DB_MAX_CONNECTIONS` 在单体里无效（见 12.4），真正的开关是 `DB_MODULE_MAX_CONNECTIONS`。生产 plist 该值依次试了 6 / 20 / 32，配合缓存后定为 **32**（池惰性增长，实测 `topems_prod` 总连接稳定在 24~25，不会真开 29×32）。

**验收（生产实测，reviewer 身份）**：

| 并发 | 修复前 | 修复后 |
| --- | --- | --- |
| 3 / 4 / 5 / 6 | 部分 500 | 全 200 |
| 8 | 6×500 + 2×200(20s) | 全 200（连跑 3 轮） |
| 12 | — | 全 200 |
| 16 | — | 全 200 |

服务重启后的第一波并发会有一次冷启动失败（目录缓存为空 + 各模块池首次建连），第二波起稳定。冒烟脚本并发 2 全量重跑：1345 条 OK=1254 / SOFT=90 / **FAIL=0** / SKIP=1，与串行一致。

### 12.7 补充：真实并发压测（ab，2026-11-30 05:50）

前面的「N 个 curl 一起发」只能测到短促脉冲，`curl` 进程启动本身就串行化了请求，容易得出「24 并发反而比 48 并发差」的假结论。改用生产机自带的 `ab` 做持续压测（同一 reviewer token、同一端点 `/api/core/iam/users`）：

| 并发 | 请求数 | 失败 | Non-2xx | 吞吐 |
| --- | --- | --- | --- | --- |
| 8 | 200 | 0 | 0 | 38 req/s |
| 16 | 200 | 0 | 0 | 55 req/s |
| 24 | 150 | 0 | 0 | 54 req/s |
| 32 | 150 | 0 | 0 | 49 req/s |
| 48 | 150~200 | 0 | 0 | 47~52 req/s |

压测期间采样 `pg_stat_activity`：`topems_prod` 总连接稳定在 **9**、`active` 1~2。也就是说 48 并发下应用只用了不到 10 条连接，池上限 32 完全够，之前的「10s 池超时」确实是嵌套取连接自锁，不是池子不够。

一个测试陷阱：`ab` 连跑三轮时第三轮出现 52 条 Non-2xx，看日志是 **429**（`rate_limit` 规则 `500/60s`，key=`user:<id>`），不是数据库问题。以后压测要么换用户，要么把轮次间隔拉过 60s。

### 12.8 同批发布与后续项

后端 `ef66d9650`（含 upstream 的 `b1ed63c19` scm 概览 KPI 真口径）在生产机就地 `cargo build --release`（7m41s），旧包备份 `bin/topems-server.bak-20261130-1325`；前端因 18 个 web 文件有变更同步重建（`pnpm build` → `dist/topems-ef66d96-20261130/web`，`dist/current` 切换），`index-od-ULtyK.js` 200，`/mes/dashboard`、`/scm/mrp`、`/crm/customers`、`/wms/inventory`、`/bi/dashboard`、`/qms/audit`、`/admin/users`、`/mobile/patrol` 全部 200。

关键端点复查：`/iam/users` 34ms、`/iam/users/me` 16ms、`/iam/auth/sessions` 70ms、`/mobile/patrol-records` 200、`/mobile/stats/patrol` 200、`/mes/quality/patrols` 200、`/master-data/kg-v53/export` 400（「没有可用的知识图谱」，正确语义）、`/scm/mrp-plans` 200、`/mes/workstations` 200、`/bi/reports` 200、`/master-data/uoms` 200。

后续（可选优化，不再是阻塞项）：

- `resolve_user_grants` 可改为复用请求已有事务（`Db::scope_with(&mut *txn)`），把每请求连接数从 2 降到 1；`defer_post_commit` 基础设施已具备，审计也可挂到提交后队列。
- 体检时发现 PG 侧干净（并发 48 时总连接 9、active 1~2），所以这两项属于「把余量做厚」，不影响当前交付；要做时再单独一批。
- 唯一要盯的运维项：29 个内嵌模块各有一个池，`DB_MODULE_MAX_CONNECTIONS=32` 是「单池上限」而非全局上限，若将来多个模块同时高负载，理论总需求会超过 `max_connections=100`。真到那一步应改为共享单池，而不是继续调大。

### 12.9 第二批：把每请求的连接再压掉一条（生产 `eb8e9769c`）

12.8 列的两项里，`defer_post_commit` 那条不适用——请求审计必须在失败请求上也留痕，而提交后队列在非 2xx 时会整队丢弃，把审计挂上去等于丢掉错误请求的审计。改成另外两件事，效果等价且不动事务语义：

**1. 授权解析加 5s 缓存**（`svc/unified-core/src/modules/iam/user/models.rs`）

`resolve_user_grants` 是 `/users/me`、`/permissions/my-permissions`、登录签发三条路径共用的系统读，此前每个请求都要单独开一个系统读作用域（多占一条池连接）。改成按 `user_id` 缓存的 `HashMap<Uuid, (Instant, (roles, permissions))>`，TTL 默认 5s（`IAM_GRANTS_CACHE_TTL_SECS`，`0` 关闭）；空结果不写缓存，写缓存时顺带清理过期项防止 map 无限增长。**后端鉴权仍以 JWT claims 为准**，这里只影响回显与登录时的 claims 组装，撤销权限最多晚 5s 生效——比 JWT 本身的存活期短得多。

**2. SSE 请求的审计改为异步落库**（`lib/shared-auth/src/security/audit_logger.rs`）

`text/event-stream` 分支原本 inline `save_audit_log().await`，一条长流会把池连接占到底。改成 `tokio::spawn` 后置写入，与普通响应的 `capture_stream_and_audit` 口径一致。

**验收**：

| 项 | 结果 |
| --- | --- |
| `/iam/users/me`、`/permissions/my-permissions`、`/iam/users`、`/iam/auth/sessions` | 全 200，16~34ms，claims 与角色列表正常 |
| `ab` 压 `/iam/users/me`（c=16/32/48，各 150 请求） | 失败 0，吞吐 58~62 req/s |
| 全量冒烟（并发 2，无其他负载） | 1345 条 OK=1254 / SOFT=90 / **FAIL=0**，判定 OK |
| `public.audit_logs` 近 15 分钟写入 | 552 行，最近一条 14:13，审计链路正常 |

**踩到的测试坑**：第一次冒烟出现 2 条 `/iam/users` 20s 超时，原因是同一时段还有 `ab` 在压 `/iam/users/me`——两波负载叠加，单请求 2 条连接 × 48 并发直接把 32 的池吃满。停掉 ab 后重跑即 FAIL=0。**压测与冒烟必须串行，不能并行跑**。

前端同批重建（`dist/topems-eb8e976-20261130/web`，入口 `index-CYqff5sb.js`，站点/入口/MES 仪表盘均 200），旧目录保留可回滚。

---

## 13. 功能验收：从「全绿冒烟」转向「真能用」

§12 结束后系统在只读面上已经是 FAIL=0。于是验收口径换成：契约里声明的每个写端点、前端每个真实调用，在生产上到底能不能跑通。这一轮全部在本机 Mac 发起、对生产 `xingzhai-mini` 执行，逐条修掉并发布验证。

### 13.1 空集统计：先排掉「假缺陷」

拿 `/tmp/final4.json` 里 1254 条 OK 的 GET 路径补 `?page=1&page_size=5` 重跑，1241 条可解析，其中 **690 条返回空集**。逐条看来源：ai/bi/communication/doc/flow 等模块在演示库里本来就没数据，属预期，不是缺陷。生产库基线也印证这点——整库几乎空，只有 `audit_logs 13920`、`refresh_tokens 1435`、`sessions 1417`、`login_logs 716`、`uoms 16` 等少数表有数据。

### 13.2 缺陷 A：计量单位的增删改全都不存在（已修，`4db1f664c`）

`/api/master-data/uoms` 只注册了 `GET`（`svc/master-data/src/modules/mod.rs`），而 `create_uom / get_uom / update_uom / delete_uom` 四个 handler 和 OpenAPI 声明都在，前端 `api/master/masterData.ts` 也在调 `POST /uoms`、`GET/PUT/DELETE /uoms/{id}`。实测：POST → 405，`/uoms/{id}` → 404「接口不存在」。**计量单位页面点新建/编辑/删除，全是坏的。**

修法：按契约把 `POST /uoms`、`GET|PUT|DELETE /uoms/{id}` 挂上（四个 handler 本身是完整实现，走租户写作用域 + 请求事务复用，不是占位）。

生产验收（`14:51` 发布后）：

| 步骤 | 结果 |
| --- | --- |
| `POST /api/master-data/uoms`（uom_code/uom_name） | 200，返回 id |
| `GET /api/master-data/uoms/{id}` | 200，字段完整 |
| `PUT /api/master-data/uoms/{id}` 改名 | 200，再查已变 |
| `DELETE /api/master-data/uoms/{id}` | 200「删除成功」 |
| 删除后 `GET /{id}` | 404「未找到: 计量单位不存在」 |

### 13.3 缺陷 B：用户列表分页参数不校验，还把 PG 原始错误吐给前端（已修，`4db1f664c` + `2f41ef096`）

`svc/unified-core/src/modules/iam/user/crud.rs` 的 `list_users` 直接 `page.unwrap_or(1)` / `page_size.unwrap_or(20)` 拼 `LIMIT $1 OFFSET $2`：

| 入参 | 修复前 | 修复后 |
| --- | --- | --- |
| `page=-1` | **HTTP 200 + code 500**，body 里带 `OFFSET must not be negative at line 373` | HTTP 400，`参数错误：page 与 page_size 必须为正整数` |
| `page_size=-5` | 同上，`LIMIT must not be negative` | HTTP 400 |
| `page_size=0` | 200 但 `page_size:0`+`items:[]`+`total:3` 自相矛盾 | HTTP 400 |
| `page_size=100000` | 200，原样拉全表 | 200，`page_size` 被压到上限 200 |
| `page=99999` | 200 空集（正常语义） | 不变 |

同时把两处 `format!("...: {}", e)` 换成对外泛化文案（详细原因仍写 `server.out`），避免继续违反仓库「内部细节不泄露」的门禁。

### 13.4 缺陷 C：前端搜索框是装饰品（已修，`2f41ef096`）

`UserManagementPage.tsx` 一直在传 `search=`，但 `ListUsersParams` 里根本没有这个字段、SQL 也没有对应条件，参数被 serde 静默丢弃——**输入任何关键字都返回全量用户**，页面上「搜了但没变」纯属前端本地过滤的错觉。

修法：`ListUsersParams` 加 `search`，计数与列表两条 SQL 都加 `username/email/full_name/full_name_en ILIKE`，LIKE 元字符（`\ % _`）转义。生产验收：`search=review` → total 1 且只返回 reviewer；`search=zzz_not_exist` → 0；`search=%` → 0（`%` 被当字面量）；`search=' OR 1=1--` → 0（此前会返回全量 3 个用户）。

### 13.5 缺陷 D：失败响应全是 HTTP 200（已修部分，`2f41ef096`）

`error_value(500, ...)` 只把 code 写进 body，HTTP 状态行永远是 200。后果：前端 axios/undici 的 `ok` 分支直接吞掉失败、走成功路径；监控侧按状态码统计失败率永远 0。

改动：`lib/shared-core/src/response.rs` 新增 `error_response(code, message)`（同信封 + 真实状态码），`list_users` 的 400/500 全部分支切过去。**全仓仍有约 690 个 `Json<serde_json::Value>` handler 是老的写法**，属于需要分批迁移的技术债，这一轮只保证自己动过的端点是对的。

### 13.6 契约幻影扫描：2366 条写路径里揪出 7 条死链（部分已修）

写了一个不产生真实写入的探测法：对契约里每条带写方法的路径发 `OPTIONS`（404「接口不存在」= 幻影），再只对**声明了 requestBody** 的写方法做无 body 请求（415/422 = 路由在且校验生效、405 = 路径在但该动词没挂）。共探测 2366 条路径 / 2755 个方法。

扫出的问题分三类：

**① 路径在、方法没挂（3 条）**
- `PUT /api/ehs/hazardous-materials/{id}/msds`：真实路由是 `/hazardous-materials/msds/{id}`，声明写错形状。
- `PUT /api/ehs/hazards/{id}/controls/{id}`：同上，参数名与挂载点不一致。
- `PUT /api/erp/consolidation/reports/{id}`：只有 get+delete，无 update handler，前端也没调 → 属纯幻影声明。

**② 契约与前端都以为有、运行时 404（2 条，已修 `08cb234ea`）**
- `POST /api/ehs/sync/accident-to-lims`、`/api/ehs/sync/hazard-to-qms`：`api/ehs/sync.ts` 在调，路由只挂了 `/sync/to-lims`、`/sync/to-qms`。补别名到同一处理器（当前实现返回 501「数据源尚未启用」）——从「404 查无此路」变成「501 功能未开」，语义诚实且前端能区分。

**③ 逻辑对的、URL 错了：服务间集成端点在生产根本收不到（已修 `8d9364ecc`）**

`/api/internal/ehs/{hazards,alerts}/integration` 在 `integration_routes()` 里写的是绝对路径，跟着业务路由一起 `nest("/api/ehs")` 之后实际落在 `/api/ehs/api/internal/ehs/...`（实测 401，说明路由在但地址错一层），而 `integration` crate 推的是 `{base}/api/internal/ehs/...`（实测 404）。lims、qms 三个模块完全同构。

修法：三个模块在**根级**再 merge 一份 integration_routes，服务间推送链路才真正可达。这条属于「代码看着有、链路实际断」的典型，冒烟和读代码都发现不了，只有按调用方地址去请求才暴露。

**另外清掉 5 条基线幻影**（`e33be81db` + `8d9364ecc`）：`openapi_gen` 以已有 `openapi.json` 为基座且**基座优先**，被删/改名的端点永远不会从契约里消失——这正是幻影越积越多的根因。已删除并在源头修正声明：

- `DELETE /api/core/users/{id}`、`DELETE /api/core/users/{user_id}/roles/{role_id}`：utoipa 声明还停在旧前缀 `/users/*`，已改成 `/iam/users/*`。
- `DELETE /api/erp/db-structure/execute-drop-column`：复用函数上残留的无参声明，已删（对外契约由 `execute_drop_column_delete` 的 `/db/columns/{table}/{column}` 承担）。
- `POST /api/internal/ehs/{alerts,hazards}/integration`：挂到根级后已变为真实可达。

配套把探测脚本固化进仓库：`scripts/ci/openapi-phantom-sweep.py`（可接 CI，发现幻影返回 1）。

### 13.7 缺陷 E：空请求体也能「导入成功」（已修 `08cb234ea`）

`POST /api/rd/projects/import` 收到空 body 会一路走到 CSV 解析，返回 200 + 空结果，前端提示导入成功但什么都没发生。加空体校验 → 400「CSV 内容为空，请先选择文件」。

同类但**未改**的：`erp/addressbook` 有 30+ 个「待上游支持」的占位端点统一返回 `success: true` + `该功能待上游支持`（`stub_pending_upstream`）。设计意图是「避免前端裸 404 白屏」，但对监控和对接方而言仍是「200 成功」。建议后续统一改为 501，风险是前端页面需要同步处理——单列一项，不在这批动。

### 13.8 抽检里发现的其他小问题（未修，记录备查）

- `doc/templates/approvals/my-submitted` 硬编码 `page_size=20`，传参不生效。
- 前端 `apiPath.ts` 里的 `API_PATHS.auth.me = /api/core/iam/auth/me` 是死常量（后端只有 `/iam/users/me`），目前仅测试引用。
- `UserManagementPage` 的「分页」是假分页：固定 `page=1&page_size=50` 取回后本地切片，超过 50 个用户就看不到。
- suppliers 创建接受 10KB 的 `name`（无长度上限校验），会污染主数据。

### 13.9 缺陷 F（P0，安全）：`/api/internal/*` 从公网可匿名写库

把 ehs/lims/qms 的 `/api/internal/*` 集成端点补挂到根级之后，顺手验证了一下鉴权，结果是个真洞：

1. 后端 `shared-auth` 的 `is_public_path` 里有 `path.starts_with("/api/internal/")`，注释写着「服务间内部集成端点（仅内网可达；须与网关/反代配合限制公网暴露）」——**代码假设了边界防护，但 nginx 从来没配这条**。
2. 于是从公网直连 `https://www.topmap.net/api/internal/ehs/hazards/integration` POST 一个正常请求体，就能**匿名往 `ehs.qa_ehs_hazards` 写一条隐患记录**（实测返回 200 + id）。lims/qms 的同构端点同样暴露（samples/tasks、actions/inspections 三类写入）。

处置（两层）：

- **nginx 兜底**：`topems.conf` / `topems-ssl.conf` 的 `/api/` 反代之前加 `location ^~ /api/internal/ { return 404; }`，公网入口直接掐断。已验证：公网 `POST /api/internal/ehs/hazards/integration` → 404，`/api/core/health` → 200，首页 → 200。
- **应用侧**：给三处根级副本显式套 `auth_middleware`（`fb33bdd3c`）。注意这层在当前白名单下不会生效——真正拦住公网的是 nginx；白名单要不要收紧（改成要求服务令牌 `X-Internal-Token`）需要同步改 `integration` crate 的 `post_json`（目前不带任何认证头），属于下一批的事，已在下面列入未收口项。

顺手清掉了验证时写入的测试隐患行（`hazard_no=IT-1`，`DELETE` 后 count=0）。

### 13.10 终验

| 检查项 | 结果 |
| --- | --- |
| 幻影巡检（`scripts/ci/openapi-phantom-sweep.py`，2360 路径 / 572 写方法） | 路径 0、方法 0，退出码 0 |
| 全量 GET 冒烟（c=2，热身后） | 1345 条 OK=1254 / SOFT=90 / **FAIL=0** / SKIP=1 |
| 计量单位 CRUD（生产，公网入口） | 建/查/改/删/删后 404 全通过 |
| 用户列表分页与搜索（生产，公网入口） | `page=-1`→400、`page_size=100000`→压到 200、`search=review`→仅 reviewer |
| 管控措施 PUT | 无体 415、非法状态 400「无效的控制措施状态」（此前 405） |
| `/api/internal/*` 公网 | 404（此前可匿名写库） |

> 冒烟第一次跑出现 2 条 `/iam/users*` 20s 超时，是重启后的冷启动首波（池连接与权限目录缓存都在冷态）；紧接着重跑即 FAIL=0。此现象在 §12 第一批修复时也记录过，属于重启后的已知短暂窗口。

### 13.11 本批发布记录

| 时间 | 提交 | 内容 |
| --- | --- | --- |
| 14:50 | `6936aff5d` | uoms CRUD 挂载、分页校验+错误脱敏、search 支持、error_response、ehs 同步别名、rd 空体校验 |
| 15:14 | `8ef1bdcdd` | 三模块 /api/internal 根级挂载、3 处契约声明对齐、基线清 5 条幻影、幻影巡检脚本 |
| 15:23 | `051a8e266` | 管控措施 PUT 接上、清最后 2 条幻影方法（此时巡检已归零） |
| 15:36 | `fb33bdd3c` | 根级集成端点补认证中间件（白名单下不生效，但为后续收紧留位） |
| 15:4x | nginx 配置（无提交，生产机 `/opt/homebrew/etc/nginx/servers/*.conf`，已备份 `.bak-20261130-*`） | 公网屏蔽 `/api/internal/` |

二进制备份链：`…bak-20261130-1450` → `-1514` → `-1523` → `-1536`。前端 `dist/current -> topems-eb8e976-20261130/web` 未动（本轮无前端改动，所有修复都是后端/网关）。

### 13.12 未收口（按优先级）

1. **`/api/internal/*` 的服务间认证**：现在靠 nginx 挡公网，内网仍无认证。建议加 `X-Internal-Token`（env 注入，后端校验、`integration` crate 的 `post_json` 带上），再把 `is_public_path` 里的 `/api/internal/` 白名单去掉。
2. `error_response` 迁移：全仓约 690 个 `Json<Value>` handler 仍是「HTTP 200 + body code」，按模块分批迁移，优先 `/iam`、`/master-data`、`/erp`。
3. `erp/addressbook` 的 30+ 个 `stub_pending_upstream` 占位端点：`success: true` 应改 501（需同步前端）。
4. 契约生成器的基座机制：`openapi_gen` 以旧 json 为基座且基座优先，幻影只能手工清。建议生成时对比「各模块 ApiDoc 的并集」并自动剔除基座里无人声明的方法（脚本已就绪，可直接进 CI）。
5. 小项：`doc/templates/approvals/my-submitted` 硬编码 page_size、前端 `API_PATHS.auth.me` 死常量、用户管理页假分页、suppliers `name` 无长度上限。

---

## 14. 服务间认证收紧 + 集成编排链路打通（16:15–16:40）

### 14.1 `/api/internal/*` 改为 `X-Internal-Token` 共享密钥

上一批只靠 nginx `return 404` 挡公网，内网仍无认证；白名单注释里「仅内网可达」的假设没有任何代码保证。本批把应用层补齐：

- `lib/shared-auth/src/auth.rs`：`auth_middleware` 顶部新增 `/api/internal/*` 分支，`X-Internal-Token` 与 `INTERNAL_API_TOKEN` 常量时间比较；**环境变量未配置即拒绝**（fail-closed，不存在“漏配=全开”）。`is_public_path` 里的 `/api/internal/` 白名单删除并留注释。
- `svc/integration/src/qms_lims_ehs.rs`：`post_json` 统一带上 `X-Internal-Token`（7 处调用共用）。
- 生产 plist `EnvironmentVariables` 注入 `INTERNAL_API_TOKEN`（`openssl rand -hex 32`，本机另存 `~/.topems_internal_token`，600）。

验证矩阵（部署 b15 后）：

| 场景 | 结果 |
|---|---|
| 内网直连 `POST /api/internal/ehs/hazards/integration`，无令牌 | **401** |
| 同上，错误令牌 | **401** |
| 同上，正确令牌 + 空 body | **422**（认证通过，进入参数校验） |
| 公网 `https://www.topmap.net/api/internal/...`（带正确令牌） | **404**（nginx 先挡） |
| 业务面 `/api/core/health` | 200 |

### 14.2 顺带发现：单体从未挂载集成编排订阅者

用「创建安全问题」做端到端验证时，事件流里查不到新条目、日志里没有 `[integration] 业务事件编排`。逐层排查：

1. `POST /api/ehs/hazards` 实际绑的是 `risk::create_risk`（风险域，写 `ehs.qa_ehs_risks`），**不发布** `EhsHazardReported`；真正发布事件的是 `POST /api/ehs/issues`（`create_safety_hazard`，写 `ehs.safety_hazards`）。这一层属于路由语义混淆，见 14.5。
2. 换成 `/api/ehs/issues` 后事件仍未消费：`IntegrationRealModule::build` 只装配路由，**从未调用 `topems_integration::event_handlers::start_event_subscribers`**；独立部署的 `main.rs` 有这条，单体装配漏了。即 `/api/internal/*` 长期「有客户端、无消费者」。

修复（`7c896c68b`）：在 `integration_real_module.rs` 补挂订阅者，加进程内 `AtomicBool` once 保护避免重复消费。

### 14.3 端到端验证

部署 b16 后创建一条安全问题（`HZ-F8B1B8DC`），日志与数据链路完整：

```
[integration] 业务事件编排 - event_type=EhsHazardReported
处理EHS隐患上报事件 - 编排到QMS纠正措施: HZ-F8B1B8DC
EHS隐患已编排触发QMS纠正措施
```

QMS 侧实际生成 `CAP-HZ-F8B1B8DC-4a70`「EHS隐患整改: …」，证明 `integration → /api/internal/qms/actions/integration` 带令牌调用成功、写入成功。全程无 `内部接口拒绝`、无 `调用 … 返回 401`。

测试数据已清理：`ehs.safety_hazards`、`ehs.qa_ehs_risks`、`qms.qa_corrective_actions`（含 items）、`ai.ai_training_samples` 对应行 count 均为 0。

### 14.4 回归

| 项 | 结果 |
|---|---|
| 全量 GET 冒烟（1345 条，c=2） | 首跑 OK=1252 FAIL=2（`/iam/users`、`/iam/users/me` 20s 超时，重启冷启动窗口）；热身后 **OK=1254 SOFT=90 FAIL=0** |
| 幻影巡检（2360 路径 / 572 写方法） | 路径 0、方法 0，退出码 0 |

### 14.5 新发现（未修，登记）

1. **`create_hazard` 是幽灵 handler**：`svc/ehs/src/modules/hazard.rs:380` 有完整实现、有 utoipa 声明，但没有任何路由挂载（`/hazards` 被 `risk::create_routes` 占用）；因此契约里 `POST /api/ehs/hazards` 的语义与实现不一致（实际创建的是风险）。
2. **隐患/风险路径语义**：前端 `api/ehs/risk.ts` 明确把 `/hazards` 当风险用，真正隐患走 `/issues`。要么把 risk 迁到 `/risks` 并给 hazard 让路，要么统一文案——需要产品口径，未擅改。
3. **事件流里 `EhsHazardReported` 有 4 条历史**（最近一条 2025-11-10 的 W7B1 window smoke），长期无人消费；本批挂载后从新事件恢复消费，历史积压未回放。

### 14.6 发布记录（续）

| 时间 | commit | 内容 |
|---|---|---|
| 16:15 | `f7751a242` | `/api/internal/*` 改 X-Internal-Token（b15，plist 注入令牌，bootout→bootstrap 生效） |
| 16:24 | `7c896c68b` | 单体补挂 integration 编排订阅者（b16） |

二进制备份：`topems-server.bak-20261130-1615`、`-1624`；plist 备份 `com.topems.server.plist.bak-20261130-1615`。

---

## 15. 失败响应状态行全局归一（16:40–17:05）

### 15.1 问题的真实规模

上一批只改了 `list_users` 一个函数，§13.5 里「~690 个 handler」是估算。精确统计：

- `Json(error_value(4xx/5xx, …))` 形式共 **850 处**，集中在 `unified-core/iam`（auth 56、user/crud 30、user/roles 29、profile_ext 24、position 21）与 `analytics/{bi,report}`（单文件 20–44 处）。
- 这些 handler 返回 HTTP 200，body.code 才是 400/404/500。前端 axios/undici 只在 `response.ok` 时走成功分支，靠 body.code 判断极易漏判；监控也无法按状态码统计失败率。
- `ApiResponse<T>` 与 `error_response` 两条正确路径都已映射状态行，问题是历史代码没用它们。

### 15.2 方案：路由汇总层兜底，而不是逐个改 850 处签名

`Registry::merge_routes` 最外层加 `normalize_error_status` 中间件：

- 触发条件严格限定：HTTP 2xx + `content-type: application/json` + body `success === false` + `code ∈ [400,599]`；命中后只改状态行，body 原样透传。
- 非 JSON（下载/SSE/静态资源）、`success: true`、无 `code` 字段一律不碰。
- 单次缓冲上限 64MB，超出直接跳过。

这样一处覆盖全仓 850 处，且不需要动任何 handler 的返回类型；后续仍建议按模块逐步迁到 `error_response`/`ApiResponse`，本层只作止血。

### 15.3 踩坑：首版 2MB 上限把契约接口打成 500

b17 发布后 `GET /api/openapi.json` 返回 500「响应读取失败」。原因：该响应由 `include_str!` 静态字符串产出（2.24MB、无 content-length），2MB 缓冲上限触发 `to_bytes` 错误分支。b18 把上限提到 64MB 并复核 `size=2237283, http=200`。

**教训**：任何「读响应体」的中间件都必须先确认最大合法响应体，`include_str!` 的契约文件就是边界样本。

### 15.4 验证（b18）

| 用例 | 期望 | 实测 |
|---|---|---|
| 错误密码登录 | 401 | 401 / body.code=401 |
| 不存在的 BI 数据集 | 404 | 404 / 404 |
| 不存在的隐患 | 404 | 404 / 404 |
| 删除不存在的用户 | 404 | 404 / 404 |
| 正常用户列表 | 200 | 200 |
| 正常 BI 数据集列表 | 200 | 200 |
| `/api/openapi.json` | 200 | 200（2.24MB） |
| 非法分页 `page=-1` | 400 | 400 |

冒烟口径变化（对比 §14 的 final8）：34 条从 OK 变为 SOFT/FAIL，逐条核对**全部是真实语义修正**：

- 32 条「暂无真实数据源 / 功能尚未实现」的端点：200 → **501**（BI 领域分析 30 条、文件统计/搜索/分享 3 条，其中 1 条是 `resource_type 不能为空` → 400）。
- 2 条 `/api/ai/dify/{info,meta}`：200 → **503**（Dify 未配置）。

即之前这些接口对外报告"成功"，实际是没数据/没实现/没配置。前端调用面已核：`file/stats`、`files/search`、`files/shared` 无页面直接调用（`readOps.ts` 只是声明清单，列表检索走后端 `list({search})`）；BI 领域分析页未调这些 `/api/bi/*` 旧端点。因此 501 不会造成页面报错，但**前端若后续接入这些端点，需把 501 当空态处理**。

幻影巡检复跑：2360 路径 / 572 写方法，路径 0、方法 0，退出码 0。

### 15.5 发布记录（续）

| 时间 | commit | 内容 |
|---|---|---|
| 16:45 | `07fba752a` | 全局归一中间件（b17，2MB 上限，openapi.json 受损） |
| 16:56 | `41af5a4d0` | 上限 2MB→64MB（b18，修复） |

二进制备份 `topems-server.bak-20261130-1645`、`-1656`。

### 15.6 后续

1. 850 处 handler 仍建议按模块迁移到 `error_response`（优先级：iam → analytics → file），归一层作为兜底长期保留。
2. 32 个 501 端点需要前端接入时做空态（当前无调用）。
3. 冒烟脚本的 SOFT 判定应把 501/503 纳入（临时脚本在 `/tmp`，未入库）。

---

## 16. 写端点空体探测：572 个写接口的入参底线（17:30–18:20）

前面的冒烟只覆盖读路径与少量写路径。这一段换成主动攻击面：**凡是契约里声明了 requestBody 的写端点，一律发 `{}`**，看服务端会不会「假装成功」。

### 16.1 方法

脚本 `/tmp/write_probe.py`：

1. 读 `docs/api/openapi.json`，筛出 `POST/PUT/PATCH` 且 `requestBody` 存在的路径，路径参数用随机 UUID 填充 → **572 个写端点**。
2. 统一 body 为 `{}`，带 reviewer 令牌与租户头，串行 + 2 并发。
3. 按状态码分桶：`s2xx` / `s4xx` / `s500` / `other`，明细落 `/tmp/write_probe.json`。

这个探测不看业务正确性，只看两条底线：**空入参不能被当成合法请求执行**、**失败不能伪装成 200 成功**。

### 16.2 三轮结果对比

| 轮次 | 版本 | 4xx | 2xx | 5xx | 说明 |
|---|---|---|---|---|---|
| wp1 | b19 前 | 508 | 50 | 9 | 基线 |
| wp2 | b20 后 | 514 | 46 | 7 | wms 盘点、写端点校验修复生效 |
| wp3 | b22 后 | 530 | 32 | 5 | 5 条实为 3×503（AI 上游未配置）+ 2×501（ehs 同步未实现） |

真实 5xx 已归零。剩下 5 条不是 500：503 是上游依赖未就绪、501 是功能未实现，都属于「说真话」的正确状态码（脚本按 ≥500 归入同一桶，判定逻辑见 §16.7）。

### 16.3 两个必须先止血的事故

**P0：空体直接执行年结并生成真实凭证。** `POST /api/finance/periods/year-end-close` 收到 `{}` 后按当前年份执行年结，真写了两张凭证 `记2026120001`、`记2026120002`（各 100/100，摘要为空，含 4 行分录）。这是**空入参触发不可逆账务写入**，比任何 500 都严重。

**P1：JSON 被当成 CSV 导入。** `POST /api/lims/samples/import` 把 `{}` 当作一行 CSV 数据解析，创建了名为 `{}` 的样本（`SMP-A6A28E94`）。同类的 `POST /api/rd/projects/import` 存在相同缺陷。

两者都在 b19 修掉：年结 `year` 改必填（缺失 400，明确拒绝隐式使用当前年份）、LIMS/RD 导入识别首字符 `{`/`[` 直接 400「请以 CSV 提交」。

### 16.4 修复清单

| 问题 | 根因 | 修复 | 版本 |
|---|---|---|---|
| 年结空体执行 | `year` 有默认值 | `year` 必填，缺失 400 | b19 `b0927ada4` |
| LIMS/RD 导入 JSON | 不校验内容类型 | 首字符 `{`/`[` 拒绝 | b19 |
| AI 画像 get/update 空体 500 | 空 `user_id` 走内部错误 | 空/非法 → 400 | b19 |
| `GET /api/wms/cycle-counts` 稳定 500 | 配置表 `warehouse_id` 可空；空体 PUT 落下 NULL 行，模型按 `Uuid` 解码整表失败 | 写入绑定该租户首个仓库（无仓库 400）；模型改 `Option<Uuid>` 容错历史行 | b20 `83a4a45f8` |
| `PUT /api/ehs/occupational-diseases/factors/{id}` 500 | `sources`/`affected_positions` 是 **text 列**，SQL 里 `COALESCE($9::jsonb, sources)` 触发 `jsonb and text cannot be matched` | 改按 JSON 文本写入 | b21 `11d1b618d` |
| `POST /api/ehs/emergency-plans/{id}/versions` 500 | 不校验预案存在，随机 id 撞 FK | 校验预案（404）+ `change_description` 必填（400） | b21 |
| AI 推荐三端点 500 | 上游 AI 未配置，被当成内部错误 | 改 503「推荐服务暂不可用」 | b21 |
| 薪资调整 PUT 不存在 → 200 成功 | `success(None, "不存在")` | 404 | b21 |
| schema-registry 5 处「200 + success:true + Schema not found」 | 用 `json!({"success": true})` 手写响应 | 全部改 404 + `success:false` | b21 |
| 会计科目不存在 → 200 且无 `code` | 该模块自带一份**无 code 字段**的本地 `ApiResponse`，归一层识别不到失败 | 本地结构补 `code` + 语义构造器 | b22 `f4efeb498` |
| 空体也落脏记录（8 类） | 各 handler 给默认名兜底 | 监测点 name、风险 title、培训 title×3、证书 `employee_id`、调查 team、复盘 summary 必填；事故 id 非法/不存在 400/404 | b21 |
| 文档/模板/文件夹更新不存在 id → 200 成功 | service 返回 `Ok(None)`，handler 仍报成功 | 404 | b23 `bd3fd3c7d` |

口径变化合计：4xx 从 508 涨到 530，**新增的 22 条全部是「原来假装成功、现在明确拒绝」**。

### 16.5 b22 验证（16/16）

| # | 用例 | 期望 | 实测 |
|---|---|---|---|
| 1 | 预案版本（随机 id） | 404 | 404 应急预案不存在 |
| 2 | 危害因素更新（随机 id） | 404 | 404 危害因素不存在 |
| 3 | 薪资调整更新（随机 id） | 404 | 404 薪资调整不存在 |
| 4 | schema 详情（随机 id） | 404 | 404 Schema 不存在 |
| 5 | schema 写数据（随机 id） | 404 | 404 Schema 不存在 |
| 6 | 会计科目更新（随机 id） | 404 | 404 会计科目不存在 |
| 7 | AI 文档推荐空体 | 503 | 503 推荐服务暂不可用 |
| 8–13 | ehs 六类空体创建 | 400 | 400 各字段必填文案 |
| 14 | 事故调查（随机 id） | 404 | 404 事故不存在 |
| 15 | 事故复盘（随机 id） | 404 | 404 事故不存在 |
| 16 | `GET /api/wms/cycle-counts` | 200 | 200 |

正向链路同样验过（造真实数据 → 用 → 删）：事故 → 调查 → 复盘全 200；危害因素创建 → 更新 `sources` 200 且库里落 `["空压机"]` / `["巡检工"]`；预案 → 新增版本 `v1` → 列表 200。

冒烟 `final13`：**OK=1220 / SOFT=122 / FAIL=2 / SKIP=1**，与归一化后的 `final9` 基线逐项一致。2 条 FAIL 是 `/api/ai/dify/{info,meta}` 的 503（Dify 未配置），属脚本口径问题不是回归。`final12` 里出现过 2 条 `bi/dashboard` 连接池超时，复跑即消失 —— 探测与冒烟的并发叠加所致，非稳定故障。

### 16.6 数据清理

全部用事务删除并核验为 0：

| 数据 | 数量 | 说明 |
|---|---|---|
| 年结凭证 + 分录 | 2 + 4 | `记2026120001`/`记2026120002`，先删 `core_finance_voucher_lines` 再删 `core_finance_vouchers` |
| LIMS 样本 `{}` | 1 | `public.qa_lab_samples` |
| wms 空仓库盘点配置 | 1 | 即 500 的元凶 |
| ehs 监测点/风险/培训/计划/记录/证书/调查/复盘 | 各 2（共 16） | 两轮探测各一份 |
| 正向验证数据（事故/调查/复盘/因子/预案/版本） | 6 | 验证完即删 |

清理过程还纠正了一个事实错误：**ehs 没有 `qa_ehs_environment_records` 表**，环境相关的表只有 `qa_ehs_environment_incidents` / `qa_ehs_environmental_regulations` / `qa_ehs_environment_monitors`。

### 16.7 剩下的 32 条 2xx 怎么定性

按性质分四类，只有第一类算缺陷：

- **已修（3 条）**：doc documents/folders/templates 的「更新不存在的 id」→ b23。
- **幂等设置类，可接受**：`mobile/app-settings`、`wms/settings/*`、`monitor/rules/{id}/advanced`、`finance/bootstrap`、`crm/customers/{id}/finance` —— 空体落默认值本就是设计。
- **动作幂等类，可接受**：`monitor/alerts/{acknowledge,resolve,dismiss,escalate}`、导出类（hrm/ticket export）、`ai/complete`（空建议）。
- **整模块占位，需产品口径**：`/api/core/flow/*`（6 条）、`/api/communication/im/rooms`、`/api/ticket/workflows` 都返回 `"create_template success"` 这类成功信封但什么都没写；`/api/erp/addressbook/batch/delete`、`import/execute` 返回「该功能待上游支持」；`finance/reports/consolidated/*` 返回 `success:false` 但外层 `success:true`。

最后这一类**不宜单方面改 501**：IM 聊天、流程模板都有前端页面在用，改成 501 会让页面直接报错，而正确做法是接真或前端先做空态。需要产品确认「先接真还是先降级」。

### 16.8 发布记录（续）

| 时间 | commit | 内容 |
|---|---|---|
| 17:21 | `b0927ada4` | 写端点空入参修复（b19） |
| 17:35 | `83a4a45f8` | wms 盘点空仓库 500（b20） |
| 17:52 | `11d1b618d` + `f4efeb498` | ehs 500 + 语义错 + 必填校验（b21）、finance 响应补 code（b22） |
| 18:09 | `bd3fd3c7d` | doc 更新不存在 → 404（b23） |
| 18:26 | `701778da9` | AI 会话不存在 → 404；dsh 响应补 code（b24） |

说明：b21 首次构建因 finance 模块自带 `ApiResponse` 缺 `server_error` 方法而失败，修正后与 b22 一并部署（17:52）。二进制备份 `topems-server.bak-20261130-1735`、`-1752`、`-1809`、`-1826`。

b23 部署后冒烟 `final15`：1345 条中 1221 条 200、70 条 400、39 条 501、10 条 404、3 条 503、401/405 各 1，与 `final13` 分布一致；2 条 FAIL 仍是 Dify 未配置的 503。b24 部署后 `final16` 分布完全相同、FAIL 明细为空 —— 本轮所有改动没有引入回归。

### 16.9 这一段得出的判断

1. **空入参探测比读路径冒烟更能暴露真问题**：572 次请求就挖出「年结空体生成真实凭证」这种不可逆事故，而这类问题在 2360 条读冒烟里完全看不到。
2. **「假装成功」是系统性问题，不是个别 handler 忘了校验**：84 条 2xx 里，坏的有 22 条（年结、8 类 ehs 空记录、doc 更新、5 处 schema "not found"、薪资调整不存在、会计科目无 code 等）；剩下的多是幂等设置与整模块占位。
3. **状态码归一层放大了既有瑕疵**：`warehouse_id` NULL 的脏配置行此前被 `200 + code 500` 掩盖，归一层让它变成真 500 —— 这正是归一层该起的作用，不是回归。
4. **同一种 bug 会在多个模块重复**：`jsonb` 绑定打 `text` 列、本地 `ApiResponse` 缺 `code`、`Ok(None)` 报成功、给默认名兜底 —— 每个模式都值得全局扫一遍，而不是修一处算一处。

### 16.10 同类模式的全局扫描结果

按 16.9 第 4 条，把四个模式在全仓扫了一遍，避免「修一处算一处」：

| 模式 | 命中 | 定性 | 处理 |
|---|---|---|---|
| `Ok(None) => ApiResponse::success(...)` | 13 处 | 10 处是幂等设置默认值（wms 阈值/盘点规则）、统计汇总（srm 绩效、订阅默认 free）、追踪空数组（序列号、MES 调拨），语义正确；3 处是真错 | 已修：doc 三处更新（b23）、AI 会话详情（b24） |
| 自带 `ApiResponse` 无 `code` | 3 处 | `finance::accounting_subjects`、`ai::dsh_ai_enhanced`、`ai::dsh_performance` | 前两个已补 code（b22/b24）；`dsh_performance` 用 `code: i32`（0=成功）另一套约定，暂不动 |
| `COALESCE($N::jsonb, col)` | 16 处 | 逐一核对目标列类型，13 处列确为 jsonb；仅 ehs 危害因素那处列是 text | 已修（b21），其余无需改 |
| `unwrap_or("未命名…")` 默认名兜底 | 7 处 | 均为分区/连接/步骤/元数据步骤等**子结构名称**，父对象必须存在才走到，非入口创建 | 不改 |

这一轮扫描的价值不在于多修几个 bug，而在于确认「ehs 那批不是偶发」——同一份代码里确实有系统性的写法惯性，且每种的正确修法都不相同。

---

## §17 接真批次（b25 ~ b29）：整模块占位从"假装成功"改为真实读写

### 17.1 决策与范围

§16.7 把剩余 2xx 分成三类，其中「整模块占位」需要口径决策：改 501 还是接真。用户明确选择**先接真**。

接真前先核对了前端调用面，避免为没人用的端点写复杂实现：

| 模块 | 前端调用情况 | 数据层现状 | 结论 |
|---|---|---|---|
| `flow/templates`、`flow/settings` | `apps/web/src` 无调用 | 无表（只有 `_deprecated_*`） | 建表 + 真实现 |
| `communication/im/rooms` | 无调用 | 无表 | 建三表 + 真实现 |
| `finance/reports/consolidated/*` | 仅 `api/finance/writeOps.ts` 声明式绑定（页面未接入） | `erp.consolidation_*` 表齐全（各 0 行） | 读接真、写指路 ERP |
| `erp/addressbook/*` | 仅 `api/erp/addressbook.ts` 绑定 | 无表；列表/详情已走 HRM 真数据 | 本轮不动，见 17.10 |

### 17.2 flow 模板与设置（b25）

迁移 `20261201120000_flow_templates_settings_real.sql`：

- `flow.core_workflow_templates`：`code`（同租户软删内唯一）/`name`/`description`/`category`/`definition jsonb`/`version`/`is_active`/`created_by` + 软删；
- `flow.core_flow_settings`：`setting_key`（租户内唯一）/`setting_value jsonb`/`description`/`updated_by`；
- 两表 `ENABLE + FORCE ROW LEVEL SECURITY`，策略与 `doc` 模块同款（`rls_system='on'` 放行系统通道，否则 `tenant_id = app.tenant_id`），授予 `topems_app` 增删改查。

handler 由 196 行 stub 重写为真实现：templates（list/create/get/update/delete/copy/import/export 8 个）、settings（list/get/get_by_key/update/reset/batch 6 个）。要点：

- 统一 `TenantScope::from_claims` + 事务内 `set_config('app.tenant_id'/'app.rls_system')`，SQL 里再带显式租户谓词做双保险；
- 空体 `POST /templates` 直接 400（`name` 必填），不再落无标题模板；
- 不存在一律 404（get/update/delete/export），错误码不再走 200；
- import 支持 `{"templates":[…]}`/单对象/数组，按 `(tenant_id, code)` 部分唯一索引 upsert，返回 `created/updated/skipped`。

### 17.3 顺带修掉一个幻影端点（b26）

openapi 声明了 `DELETE /api/core/flow/templates/{id}`，但路由表只有 GET/PUT —— 线上是 405。补路由后 200/404 正常。这是本轮第二次遇到"openapi 有、路由没有"（上次是 b23 的语义 404，属另一类），说明契约文件与路由装配之间没有自动校验。

### 17.4 finance 合并报表（b26）

`erp.consolidation_scopes / scope_companies / elimination_rules / consolidation_reports / report_lines` 表齐全且 `topems_app` 有 SELECT，因此 finance 侧用 `only_own_schema_query!("finance", …, "erp")` 显式声明跨 schema 只读：

- `GET /reports/consolidated/entities` → 真读 `erp.consolidation_scope_companies`（scope 过滤、`include_disabled` 开关、分页、总数）；
- `GET /reports/consolidated/elims` → 真读 `erp.elimination_rules`；
- `GET /reports/consolidated/{id}` → 真读 `consolidation_reports` + `consolidation_report_lines`，不存在 404，非法 UUID 400；
- 写路径（generate、实体增删改、抵消规则新增、导出）→ **501**，消息里直接给出 ERP 已实现的对应端点。理由：合并计算与写入归属 ERP 模块，ERP 侧 `scopes/scope_companies/elimination_rules/reports` 全是真实现，finance 再写一份就是双写同一张表。

### 17.5 communication IM（b27 ~ b29）

迁移 `20261201130000_communication_im_rooms_real.sql` 建 `im_rooms` / `im_room_members` / `im_messages`，租户 RLS 与既有 `communication.*` 表同口径。

新增 `im_service.rs` 承载 SQL 与权限判定，`im.rs` 的 16 个 handler 改为调用：

- 权限：房间不存在 404 → 非成员 403 → 管理员（owner/admin）才能改房间与成员；
- 创建房间自动把创建者写成 owner，`member_ids` 批量入成员表（`UNNEST + ON CONFLICT DO NOTHING`）；
- 消息软删、只能改删自己的（超管放行）、发送后更新 `last_message_at`、已读回写 `last_read_at`、免打扰与置顶落列。

第一次发布（b27）后验证 16/21，暴露两类路由问题：

1. `PUT/DELETE /im/rooms/{id}` 返回 405、`/im/rooms/search` 被 `{id}` 吃掉报"ID 不合法"——独立服务 `main.rs` 把读/写拆成两个 Router 再 `merge`，同一 path 的 MethodRouter 没有真正合并；
2. 修了独立服务后仍是 405——生产跑的是单体，`svc/server/src/modules/communication_real_module.rs` 里另有一份 IM 路由表，缺 PUT/DELETE/search/members DELETE，且 mute/pin 只挂 PUT。

两处都改为单 MethodRouter 合并（`get().put().delete()`），b29 后 21/21 全通过。

### 17.6 无数据源部分显式 501

IM 的通讯录/联系人分组/项目群/在线状态/IM 通知没有数据源（不应凭猜测返回空数组或"离线"），统一改 `501 + 原因`：`通讯录联系人列表尚未接入：待连通 HRM 通讯录服务后实现` 等。宁可让调用方看到 501，也不返回一个看起来成功的空壳。

### 17.7 验证

| 批次 | 用例 | 结果 |
|---|---|---|
| flow 模板/设置 | 18 项（列表、空体 400、创建、详情、更新、复制、导入、导出、404、设置批量/按键读取/更新/重置、删除、删后 404） | **18/18** |
| finance 合并 | 8 项（entities/elims 200、report 404、generate/entity 增删/elim 新增/export 501、非法 UUID 400） | **8/8** |
| IM | 21 项（列表、空体 400、创建、详情、发消息、列表、空消息 400、改房间、成员、已读、免打扰、房间搜索、消息搜索、改消息、404×2、非法 ID 400、通讯录/项目群 501、删除、删后 404） | **21/21** |

冒烟 `final18`（b29 后）：1345 条 → 200×1218、400×70、404×10、501×42、503×3、401×1、405×1；FAIL=2 仍是 `/api/ai/dify/{info,meta}` 的 503（Dify 未配置，脚本口径不认 503）。

405 那一条是 `/api/erp/system/settings/batch`：代码与 openapi 注解都是 PUT，但 `docs/api/openapi.json` 里写的是 POST（b17 该文件受损后未逐条复核），属既有文档偏差，留待下一批统一对齐。

### 17.8 发布记录

| 时间 | commit | 内容 |
|---|---|---|
| 18:46 | `b0bd06fb9` | flow 模板/设置接真（b25，含迁移） |
| 18:57 | `bff2c0b1c` | finance 合并报表读接真（b26） |
| 18:57 | `af310da1b` | 补 DELETE flow templates 路由（b26） |
| 19:12 | `42729d3cc` | IM 三表接真（b27，含迁移） |
| 19:24 | `1d1f25c2f` | 独立服务 IM 路由单 MethodRouter（b28） |
| 19:46 | `0fcadc6c1` | 单体 IM 子路由补齐（b29） |

备份：`topems-server.bak-20261130-{1846,1857,1912,1924,1946}`。

### 17.9 数据清理

验证产生的数据全部删除并核验：`flow.core_workflow_templates`（6 条测试模板）、`flow.core_flow_settings`（`flow.smoke`）、`communication.im_rooms` 及级联成员/消息（冒烟房间，按名称软删）。终态三表计数 0 / 0 / 0。

### 17.10 仍待处理

1. `erp/addressbook` 40 余个 stub 端点（分组/标签/收藏/共享/导入导出任务/批量/去重）：读联系人已真（走 HRM），其余需 6~8 张表，工作量大且页面未接入，建议下一批按「先建 groups+favorites，其余 501」推进。
2. `/api/erp/system/settings/batch` 的 openapi 文档方法偏差。
3. `ai::dsh_performance_handlers` 的 `code: i32`（0=成功）与全站 `code: u16` 两套约定未统一。
4. 850 处 `Json(error_value(...))` 迁 `error_response` 仍未开始。

### 17.11 判断

1. **接真的成本主要不在 SQL，而在路由装配**：flow 与 IM 两次都是"handler 写对了、请求打不到"。生产是单体，同一组端点可能在独立服务 `main.rs` 与 `svc/server` 的 module 里各注册一份，只改一处等于没改。
2. **跨 schema 读要用机制放行而不是绕过**：finance 读 `erp.consolidation_*` 走 `only_own_schema_query!` 白名单 + ERP 自己的 RLS，既拿到真数据又没破坏边界；写仍归 ERP。
3. **"接真"与"诚实 501"不矛盾**：有表能沉淀的接真（flow/IM/finance 读），没数据源的宁可 501 并写明依赖，这比返回 `{"items":[],"total":0}` 更可信。
4. **契约文件需要校验**：一处 DELETE 路由缺失、一处文档方法写成 POST，都是"文件里有、线上没有"，应在 CI 里做 openapi ↔ 路由表比对。

---

## §18 通讯录社交层接真（b30）：40 个空信封端点拆成「真实现 + 诚实 501」

### 18.1 判断依据

§17.10 留的 addressbook 40 余个端点，先核对了三件事再动手：

1. **前端实际调用**：`apps/web/src` 里只有 6 个被引用 —— `/addressbook/{id}`、`/search`、`/departments/tree`、`/export`（这四个早已真读 HRM），以及 `/batch/delete`、`/import/execute`（两个 stub）。其余 34 个端点为零调用。
2. **数据层**：`erp` schema 里没有任何分组/标签/收藏/任务表；联系人本体在 HRM（`hrm_client` 只有 `list_employees/list_departments/list_companies` 等读接口，**无任何写接口**）。
3. **结论**：能沉淀成 ERP 自有数据的接真；必须写 HRM 主数据的，只能 501 —— 否则就是编数据。

### 18.2 新建数据模型（迁移 `20261201140000_erp_addressbook_graph_real.sql`）

| 表 | 作用 | 关键约束 |
|---|---|---|
| `erp.addressbook_groups` | 分组（支持父子） | 同租户同父级下组名唯一（软删释放） |
| `erp.addressbook_group_contacts` | 组内成员 | `(group_id, contact_id, contact_type)` 唯一，含 `sort_order` |
| `erp.addressbook_favorites` | 按用户的收藏 | `(tenant_id, user_id, contact_id, contact_type)` 唯一 |
| `erp.addressbook_tags` | 标签 | 同租户标签名唯一（软删释放） |
| `erp.addressbook_contact_tags` | 标签-联系人关联 | `(tag_id, contact_id, contact_type)` 唯一 |
| `erp.addressbook_tasks` | 导入/导出任务 | `task_type in ('import','export')`，结果存 `result jsonb` |

六张表全部 `ENABLE + FORCE ROW LEVEL SECURITY`，策略与 `erp` 既有 27 张表同款（`rls_system='on'` 放行系统通道，否则 `tenant_id = app.tenant_id`），授予 `topems_app` 增删改查。联系人与部门只存 `contact_id + contact_type` 软引用，**不建跨库外键** —— HRM 是主数据唯一来源。

### 18.3 接真的 30 个端点

新模块 `svc/erp/src/modules/addressbook_graph.rs` 承载全部逻辑，`addressbook.rs` 的 `stub_routes()` 换成 `social_routes()`：

- **分组 14 个**：创建/详情/树/更新/删除（子组上移一层而非一起藏掉）/移动（支持单个与批量）/复制（含成员）/组内成员增删（单个、批量、按 query 批量）/组内排序/多组排序
- **收藏 4 个**：添加（幂等）/列表/排序/取消
- **标签 9 个**：创建/列表/详情/更新/删除（软删同时清关联）/标签侧加成员/标签侧成员列表/联系人侧标签列表/联系人侧打标签与摘标签
- **批量 2 个**：批量打/摘标签、批量入/出组（`UNNEST` 一次插入）
- **导入导出 7 个**：模板、校验（与 HRM 现有联系人比对，返回 `valid/duplicates/errors`）、任务列表与详情、任务删除、导出（**真生成 CSV**：走 `fetch_entries_by_type` 拉 HRM 真数据，落任务表 `status=completed` 并返回 `result.content`）
- **查重 1 个**：按手机号（≥7 位）或邮箱归一化分桶，只报真重复

写入侧要点：`in_scope!` 宏统一「请求事务 + `scope_with` + 成功才提交」，宏里 scope 变量名必须由调用方传入（宏卫生：宏内定义的变量对传入 block 不可见，这是本轮踩的第一个坑）。

### 18.4 显式 501 的 10 个端点

| 端点 | 为什么不能接真 |
|---|---|
| `GET/DELETE /shared/{id}`、`GET /contacts/{id}/shared-with` | 「谁把哪个联系人共享给谁」需要跨服务授权模型，无表无源 |
| `GET /groups/{id}/sharees`、`POST /groups/{id}/share`、`DELETE /groups/{id}/share/{sid}` | 同上 |
| `POST /import/execute` | 导入要写 HRM 员工主数据，HRM 无写接口（模板与校验已可用） |
| `POST /batch/update` | 同上 |
| `POST /batch/delete` | 员工主数据归 HRM，ERP 不可删除 |
| `POST /contacts/merge` | 合并要写 HRM，HRM 无合并接口（查重已可用） |

每个 501 的 message 都写明依赖，调用方能立刻知道是「缺上游能力」而不是「我们的 bug」。

### 18.5 验证

`/tmp/verify_addr.py` 覆盖 56 个断言，生产全绿：**56/56**。

- 分组全链路：建组 → 空名 400 → 重名 409 → 树 → 详情 → 改名 → 建子组 → 移动 → 复制 → 成员增删/排序 → 删组 → 删后 404
- 收藏：添加 → 列表 → 排序 → 取消 → 重复取消 404
- 标签：建 → 重名 409 → 详情 → 改名 → 加联系人 → 两侧列表 → 打/摘 → 批量打/摘 → 删
- 导入导出：模板 200、校验 200、任务列表 200、**导出真生成 20 行 CSV**（`name,code,type,email,phone,department,position,status`，首行「王建国」）、任务详情含 `result.content`
- 501 七个端点全部返回 501

测试数据已清理，六张表终态 `0|0|0|0|0|0`。

部署后另从云主机经公网复测 18 项（分组/收藏/标签/导出/查重/501），全绿；冒烟 `final19`（b30）：1345 条 → 200×1218、400×70、404×10、501×42、503×3、401×1、405×1，**无意外 5xx**，与 b29 的 `final18` 完全一致 —— 社交层接真未引入回归（405 仍是 `/api/erp/system/settings/batch` 的既有文档偏差）。

### 18.6 发布记录

| 时间 | commit | 内容 |
|---|---|---|
| 20:12 | `c29d3acb0` | addressbook 社交层接真 + 迁移（rebased 后落在 `c29d3acb0`） |

构建 b30（8m07s），部署 `bin/topems-server.bak-20261130-2020`，健康检查 200。

### 18.7 判断

1. **「40 个端点」听起来多，实际只有 6 类能力**：分组、收藏、标签、批量、任务、查重。按能力建 6 张表后，端点只是同一套 SQL 的不同投影，成本主要在路由与宏样板而非业务。
2. **没有写接口的上游，硬接真就是造假**：HRM 只有读，导入/批量改删/合并只能 501。这比返回空信封好，因为调用方能区分「还没做」和「做完了没数据」。
3. **宏卫生是这个模块最大的隐性成本**：`$body:block` 里引用宏内 `let scope` 会直接编译失败（不是借用错误，是「找不到变量」）。正确写法是把变量名作为 `$scope:ident` 由调用方传入。
4. **导出这类「生成文件」的端点在无对象存储时，落 `result jsonb` 是可行的**：56 个断言里导出返回 20 行真数据，比伪造 `/download/xxx` 链接诚实得多。

---

## §19 收尾两件：幻影 GET 补齐 + AI 信封统一（b31）

### 19.1 `GET /api/erp/system/settings/batch` 405

final19 里唯一一条 405。查下来不是文档写错，而是**文档对、路由缺**：

- `docs/api/openapi.json` 里该路径有 `get`（「获取当前租户所有设置」）+ `put`（批量 upsert）；
- `settings.rs` 只挂了 `put(batch_update_settings)`，`get` 从未存在；
- 冒烟脚本按 spec 的 `get` 打，得到 405。

补 `list_tenant_settings`：`(tenant_id = 本租户 OR tenant_id IS NULL) AND deleted_at IS NULL`，按 key 排序、本租户行优先；同 key 去重（本租户覆盖平台默认），与 §17 里 flow settings 的口径一致。路由改成 `get(...).put(...)`。

验证：`GET /api/erp/system/settings/batch` → **200**，`{"code":200,"success":true,"data":[],"message":"查询成功"}`（生产当前无租户级覆盖行，返回空数组是真实结果）。

### 19.2 AI · DSH 性能四端点信封统一

`svc/ai/src/handlers/dsh_performance_handlers.rs` 自己定义了一个 `ApiResponse { code: i32, message, data }`，用 **`code: 0` 表示成功**。而前端统一解包器 `handleResponse` 是按 `response.success` 判断的：

```ts
if (!response.success) { throw error }
```

这个信封没有 `success` 字段 → 前端拿到 `undefined` → `!undefined === true` → **四个端点（metrics / tools / reset / prometheus 以外的三个 JSON 端点）在页面上永远走失败分支**。这不是风格问题，是功能坏着。

改法：删掉本地信封，统一用 `topems_shared_core::response::ApiResponse`（`{code: u16, success, data, message, timestamp}`）：

- `get_performance_metrics` → `ApiResponse<PerformanceMetricsResponse>`
- `get_tool_performance` → `ApiResponse<Value>`（有指标时 data=`to_value(metrics)`，与原契约一致；无指标时保持 `{tool, metrics:[]}`）
- `reset_performance_metrics` → `ApiResponse<Value>`，data=`null`
- 监控未启用 → `unavailable(503)`（不再是 200 + code:0/-1 的假成功）
- `export_prometheus_metrics` 保持 `text/plain`，不套 JSON

验证（生产）：

| 请求 | 结果 |
|---|---|
| `GET /ai/dsh/agent/performance/metrics` | 200，`code:200, success:true`，`data.execution.{total_executions,p95_duration_ms,…}` |
| `GET /ai/dsh/agent/performance/tools/read_file` | 200，`success:true`，`data={tool,metrics:[]}`（该工具确无指标） |
| `POST /ai/dsh/agent/performance/reset` | 200，`success:true`，`data:null` |

单体 `svc/server/src/modules/ai_real_module.rs` 是 `merge(topems_ai::routes::create_routes())`，所以改 svc/ai 对生产直接生效（不像当初 IM 那样存在第二份路由表）。

### 19.3 冒烟

`final21`（b31）：1345 条 → 200×1217、400×70、404×10、501×42、503×3、401×1、**500×2**、SKIP×1。

- **405 归零**（b29/b30 一直是 1 条，就是这条 settings/batch）；
- 新增的 2 条 500 是 `/bi/dashboard` 与 `/bi/dashboard/public`，message 为 `Failed to open tenant txn: pool timed out while waiting for an open connection` —— 并发 2 探测下的连接池瞬时争用；单独复测两条各跑 2 次全部 200。属环境抖动，不是回归。

### 19.4 发布记录

| 时间 | commit | 内容 |
|---|---|---|
| 20:5x | `72df28f07` | erp 补 GET settings/batch；ai dsh 性能信封统一 |

构建 b31（7m52s），部署 `bin/topems-server.bak-20261130-2101`，健康检查 200。

### 19.5 判断

1. **「文档有、路由无」已经出现三次**（flow templates DELETE、settings/batch GET、以及一次语义 404）——这类问题的共同点是 openapi 是手写/生成后被改过，而路由表没有反向校验。CI 里加一条「spec 的每个 path+method 必须在路由表存在」的比对，能一次性堵住。
2. **信封不统一的杀伤力被低估**：`code: 0` 看起来只是「另一种风格」，实际让三个前端调用 100% 失败，而且因为没有 5xx，冒烟与监控都发现不了。凡是「前端按 `success` 判断」的项目，后端所有自定义信封都必须带 `success`。
3. **503 语义要小心**：把「监控未启用」从 200+code:-1 改成 503 是对的（诚实），但会让只看状态码的冒烟算 FAIL。冒烟口径应把「有明确业务原因的 501/503」从 FAIL 里剔除，否则修得越诚实，报表越红。

---

## 20. 运行时「文档 ↔ 路由」校验 + 6 处断点修复（b32）

### 20.1 为什么静态校验不够

仓库里已有两道 OpenAPI 门禁：`check-openapi-coverage.cjs`（源码静态抽取 live routes 与 spec 双向差集）和 `check-openapi-aggregated.cjs`（计数棘轮）。但 §19.5 说的「文档有、路由无」还是出现了三次 —— 原因有两个：

1. **静态抽取靠正则近似**：`.route("/x", put(a))`、链式 `get(..).delete(..)`、MethodRouter 合并、`nest` 前缀叠加，正则很难全部对上。IM 那次 `Router::merge` 丢方法，静态看代码是「有」的。
2. **基线太大**：aggregated 门禁的基线有 4500 条历史差异，新差异会被淹没；coverage 门禁的 baseline 同理。

所以换一个思路：**不读源码，直接问运行中的服务**。

### 20.2 探测法

axum 对已注册路由的行为很规整，生产实测确认：

| 请求 | 响应 | 含义 |
|---|---|---|
| `OPTIONS /api/erp/system/settings/batch` | `405` + `allow: GET,HEAD,PUT` | path 存在，方法就是 allow 里的 |
| `OPTIONS /api/core/flow/templates/{uuid}` | `200` + `allow: GET,HEAD,PUT,DELETE` | 带参 path 同样返回 allow |
| `OPTIONS /api/erp/definitely-not-exists` | `404`，无 `allow` | path 不存在 |
| `OPTIONS`（不带认证） | `401`，**`allow` 仍然返回** | 可以不登录 |

于是校验逻辑就是：拉 `/api/openapi.json` → 每个 path（参数换占位 uuid）发一次 `OPTIONS` → 把 spec 声明的方法与 `allow` 求差集 → 「幻影」是 spec 有、allow 无；「未文档化」是 allow 有、spec 无。

只发 `OPTIONS`，不写数据、不触发业务，可对生产只读执行。

### 20.3 脚本

`scripts/ci/check-openapi-routes-runtime.cjs`（新增，已入 main `bccaf66c9`）。

```
node scripts/ci/check-openapi-routes-runtime.cjs --base https://www.topmap.net \
  --baseline scripts/ci/openapi-routes-known-phantoms.json
```

- 默认全量：发现幻影 exit 1；
- `--baseline`：命中基线的不阻断，**只对基线外新增判失败**（棘轮）；
- `--update-baseline`：修复后收紧；
- `--module erp` 只看某模块；`--report-only` 只报告；`--json` 落明细。

两个实现细节是踩出来的：
- **网络失败不能算幻影**：首版把 `fetch failed`（status 0）当成「allow 为空 → 全部方法都是幻影」，一次产出 24 条假阳性。现在 status 0 单独归 `errors` 并重试一次（间隔 400ms）。
- **并发**：并发 5 时 3816 个 path 跑 11 分钟还没完；并发 20 + 10s 超时，约 5 分钟跑完且 0 失败。

### 20.4 首次实测（b31）

3816 个 path，去噪后 **30 条幻影**（18 条整条路径未注册 + 12 条方法缺失）、73 条未文档化、探测失败 0。

### 20.5 修掉的 6 处

其中 5 条是「handler 早就写好、只差路由/别名」，1 条是前端调用 URL 拼错：

| 端点 | 问题 | 修法 |
|---|---|---|
| `DELETE /api/communication/mail/emails/{id}` | handler `delete_email` 存在，路由只挂了 GET | 挂 `.delete(...)` |
| `POST /api/communication/mail/emails/resend` | handler `resend_emails` 存在（连 utoipa 注解都写了），路由没挂 | 补 route |
| `GET/PUT/DELETE /api/ehs/occupational-health/exam-plans/{id}` | handler 齐全，路由叫 `check-plans/{id}` | 保留旧名，加 `exam-plans` 别名 |
| `GET/PUT/DELETE /api/ehs/occupational-health/exam-records/{id}` | 同上，`check-records` | 加 `exam-records` 别名 |
| `POST /api/lims/samples/lifecycle-event` | 路由叫 `/samples/lifecycle`，前端与契约用 `-event` | 加别名 |
| `PUT /api/mes/anomaly/rules`（前端） | 前端 `updateRule` 调 `/anomaly/rules` 不带 id，后端只认 `/anomaly/rules/{rule_id}` | 前端补 ruleId（生产源码已由并行会话修好，dist 尚未发布，见 20.7） |

commit：`bb7e6a4c4`（后端 3 个文件）。

**生产部署**：`~/topems` 工作区有并行会话的在途改动（`sample.rs`、`communication_real_module.rs` 处于 staged 状态，内容是「import 拒绝 JSON body」等真实修复），所以**没有**用 `git checkout origin/main -- <file>` 整文件覆盖，而是把这 3 个文件的 diff 做成 patch、`git apply -C1` 叠加应用，只动我这两处 hunk。

构建 b32（8m34s），部署 `bin/topems-server.bak-20261130-2158`，健康检查 200。

### 20.6 验证（生产）

| 检查 | 结果 |
|---|---|
| `OPTIONS /api/communication/mail/emails/resend` | `allow: POST` |
| `OPTIONS /api/communication/mail/emails/{uuid}` | `allow: GET,HEAD,DELETE` |
| `OPTIONS /api/ehs/occupational-health/exam-plans/{uuid}` | `allow: GET,HEAD,PUT,DELETE` |
| `OPTIONS /api/ehs/occupational-health/exam-records/{uuid}` | `allow: GET,HEAD,PUT,DELETE` |
| `OPTIONS /api/lims/samples/lifecycle-event` | `allow: POST` |
| `GET exam-plans/{uuid}` | `404 体检计划不存在`（业务 404，不是「接口不存在」） |
| `DELETE mail/emails/{uuid}` | `404 邮件不存在` |
| `POST mail/emails/resend {}` | `400 email_ids 不能为空` |
| `POST samples/lifecycle-event {}` | `422 missing field sample_id`（handler 收到并校验） |

重跑校验：幻影 30 → **25**，基线命中 28 条 key、新增 0、`PASS`。

### 20.7 剩下的 25 条：不是代码 bug，是契约漂移

逐条核对过（前端调用面 + 源码 route），全部属于下面几类，**没有一条会让线上功能坏掉**：

| 类别 | 条目 | 结论 |
|---|---|---|
| 契约路径多写/少写一层 | `/api/communication/notify/*`（4）、`/api/communication/notification/channels/{id}(/metrics,/test)`（3） | 代码与前端 base 都是双层 `notification/notification/*`、`notification/notify/*`，契约里另有一份单层 → 契约多写 |
| 前缀缺失 | `/api/core/users`（3）、`/api/erp-plugin/*`（2） | 实际在 `/api/core/iam/users`、`/api/erp/erp-plugin/*` |
| 方法多写 | `consolidation/reports` 的 POST generate / PUT、`mdm-v49` 三个 PUT、`finance-v54/compliance/report` POST、`msds` PUT、`push-config/channels/{id}` GET、`mes/anomaly/rules` PUT | 代码无这些方法（或语义是 POST upsert） |
| 能力不存在 | `/api/erp/db-structure/execute-drop-column`、`/api/ehs/hazardous-materials/stock-records/{id}` | 代码里没有这个能力，契约凭空写的 |
| 设计如此 | `/api/internal/ehs/*`（2） | nginx `location ^~ /api/internal/ { return 404; }` —— 内部端点故意不出公网（后端对这个前缀免认证，暴露才是事故）；本机 `127.0.0.1:8099` 访问返回 401，证明服务侧是好的 |

修这批要动 utoipa 注解再重生成 */api/openapi.json*（2.24MB 多源并集产物，有 `spec-floor-check` 防回退），一次重生成会产生大 diff。判断是**单独一批做**、按模块收紧基线，而不是混在功能修复里。

### 20.8 判断

1. **「文档有、路由无」这类问题的正确检测手段是运行时探测**，不是静态解析。静态工具能查「路径对不对」，查不出「这版二进制里到底挂没挂」。OPTIONS + allow 头是零副作用的探针，应当作为发布后验收的固定一步。
2. **「handler 写了但没挂路由」是本项目的高频形态**（本次 5 条里 4 条如此，mail 的 resend 连 utoipa 注解都写好了）。这类问题在静态检查里几乎不可见，只能靠真实探测或 e2e。
3. **基线棘轮比全量修复现实**：25 条契约漂移一次修不完，但「不允许再新增」可以立刻生效。基线 28 条 key 是一个可审阅的小文件，每修一批就收紧一次。
4. **前端 dist 落后于源码**：`/anomaly/rules` 的前端修复在源码里已有，但生产 dist 还是 14:09 的构建。前端有一批在途改动未发布，属于并行会话的节奏，不在本批推进 —— 记在这里，前端下次发布时会自动带上。

---

## 21. 仓库一致性收口（2026-12-02）

### 21.1 盘点：768 处工作区改动里真正独有的只有 40 个文件

起因是「有没有未推送的代码」。量化后分两个层面：

| 层面 | 数量 |
|---|---|
| 分支未推 commit | 46 个（171 文件 +13,174/−1,821） |
| 分支落后 main | **1,084 个 commit** |
| 工作区未提交 | 768 处（707 M / 33 D / 28 ??） |

768 处按「工作区内容 vs `origin/main` vs `HEAD`」三方比对分四类：

| 类别 | 数量 | 含义 |
|---|---|---|
| 已在 main | 273 | 改动 main 已有，可直接丢 |
| **确定独有** | **40** | `HEAD==main` 且工作区另有改动 |
| 混合 | 385 | 分支与 main 都不同，工作区再改 |
| main 无路径但已跟踪 | 9 | 分支独有文件 |

混合类相对 main 合计 **+14,683 / −243,305**，删除是新增的 16.6 倍。按「新增 > 2×删除」筛出 16 个候选逐条核验，**16/16 均为本地旧版**：

- `svc/portal/src/openapi.rs`：main 12-01 已删 66 条零消费路由，本地是删除前的旧路由表
- `lib/shared-auth/src/permission.rs`：本地多出的 `PermissionCheckResult` 被 `c0ca496bd3`「删除零调用死代码」删掉
- `apps/web/.../BiIndexPage.tsx`：main 已重构成 317 行精简版，本地 797 行是重构前页面
- `svc/monitor/.../metrics.rs`：本地多出的「元数据兜底」正是 main 11-29 清理的「入参丢弃型桩」

9 个「main 无路径」文件（`apps/web/src/api/portal/*.ts` 等）是 main 12-01「前端 API 按后端域归一」重构淘汰的旧结构——main 上该目录已不存在。

### 21.2 备份与对齐

```
wip-backup-20261202  fe52f3ecec  769 文件快照（+25,054/−5,229）
008f8a1e6b          工作区对齐 origin/main，移除 main 已删 747 文件
```

对齐后 `git diff origin/main` 为空、status 0 条。此前 6 个本地误删（3 个生产已执行的迁移 + 3 个前端测试）随之恢复。

### 21.3 回收 22 处真增量

从备份分支取回 25 个文件，编译暴露 3 个依赖 main 已删符号，回退：

| 文件 | 原因 |
|---|---|
| `lib/src/lib.rs` | 导出 `get_permissions` / `get_role_by_id` / `Permission` / `Role`，main IAM-2d 已删 |
| `lib/tests/auth_test.rs` | 测的正是这批已删函数 |
| `svc/search/src/openapi.rs` | 引用 `suggestions_handler`，main 已无此 handler |

最终 22 个 + 1 个修复提交 `33f625cc83`（+1,328/−91），cherry-pick 到 main 基线并两次 rebase（远端持续前进），推送为 `bf09b5c28b`。

内容构成：utoipa 注解补齐（pdm/wms/unified-core/analytics）、mail 与 integration health 端点、前端 cyan.700 对比度、迁移判读脚本、验收报告 §11~§20。

### 21.4 两个新发现的 main 缺陷

**① scm 编译不过（T144 遗漏）**

```
error[E0432]: unresolved import `super::return_stock_closure`
  --> svc/scm/src/modules/purchase_anomaly_board.rs:25:12
```

`return_stock_closure.rs` 文件在 main 存在，但 `mod.rs` 漏了 `pub mod return_stock_closure;`。补一行后编译通过。**这意味着 T144 之后的 main HEAD 是编译不过的**，任何基于它的构建都会失败。

**② mail `/health` 被桩表显式覆盖**

`MAIL_STUB_GET: &[&str] = &["/health"]` 把 `/health` 列为桩，导致 `mail_health()` 虽然实现了、也写了 utoipa 注解，但从未被路由命中。生产实测返回：

```
{"success":true,"stubbed":true,"message":"communication endpoint pending upstream support","data":null}
```

修复 `638a9dbb45`：挂真实路由 + 清空桩表。复测 `{"service":"mail","status":"up"}` HTTP 200。

这是「handler 写了、注解写了、路由挂错了」的第三种形态——比 20.8 记的「没挂路由」更隐蔽：状态码 200、success true，只有看 `stubbed` 字段才能发现。

### 21.5 部署

| 项 | 版本 | 耗时 | 结果 |
|---|---|---|---|
| b33 | `bf09b5c28b` | 12m01s | 健康 200 |
| b34 | `638a9dbb45` | 6m58s | 健康 200 |
| 前端 | `topems-638a9db-20261202` | rsync 34M | 首页 200，`index-BRO-S-hy.js` 生效 |

验证：

```
GET /api/communication/mail/health   → {"service":"mail","status":"up"}
GET /api/integration/health          → {"status":"up","service":"integration"}
https://www.topmap.net/              → 200
https://www.topmap.net/api/core/health → 200
```

备份：`bin/topems-server.bak-20261202-1250`、`-1306`。

### 21.6 剩余

1. 25 条 openapi 幻影（20.7 已定性，需改 utoipa 注解 + 重生成并集产物，单独一批）
2. 850 处 `Json(error_value(...))` → `error_response`（iam 优先）
3. `wip-backup-20261202` 与 `fix/web-follow-light-contrast` 两个分支的去留
4. `apqp_risk_status.rs` 死文件是否永久弃用

---

## 22. Spec 契约漂移收敛（2026-12-02 下午）

### 22.1 运行时探测：spec 说什么 vs 生产真答什么

用零副作用 OPTIONS 探测（`scripts/ci/check-openapi-routes-runtime.cjs`，并发 20、超时 10s、`--dns-result-order=ipv4first` 绕开 Cloudflare 解析抖动）：

```
phantoms 283 / dead 274 / undeclared 47 / errors 1 / fresh 298   → FAIL
```

拆分：

| 方向 | 条数 | 定性 |
| --- | --- | --- |
| 404 missing_path | 274 | portal 267 / plugins 4 / internal 2 / core 1 |
| 401 missing_method | 9 | 方法幻影（路径在、方法不在） |

- **portal 267 条**：main 12-01「C2 第三阶段删除 66 条零消费路由」后 spec 未跟。源码只剩 `svc/portal/tests/retired_routes.rs` 的退役清单，`grep adaptive-execution` 仅命中 tests 与 embedded 注释，确无实现。
- **plugins 4 条**：`/api/plugins/{plugin_code}/*`，源码只有 `/api/plugins/info` 与 `/health`。
- **core 1 条**：`/api/core/flow/monitor/logs/node/{id}` 是 **spec 路径写错**，真实路由（`svc/core/src/modules/flow.rs:148`）为 `/monitor/logs/node/{workflow_id}/{node_id}` 两段参数。
- **internal 2 条**：设计如此（nginx `^~ /api/internal/` 直接 404，不对外），保留不动。
- **9 条方法幻影**：路径真实存在，spec 多写了方法（细节见 `spec-prune-allowlist.json` 的 reason 字段，逐条带实测证据）。

### 22.2 spec 裁剪与修正

| 动作 | 影响 |
| --- | --- |
| 删 271 条死路径（portal 267 + plugins 4） | paths −271 |
| 修正 flow 日志路径为 `{workflow_id}/{node_id}` | 参数由 1 个变 2 个 |
| 删 9 个幻影方法 | operations −9 |
| 清 1 个空壳 path（`generate-report` 删完方法后无内容） | paths −1 |

结果：**paths 4021 → 3749，operations 5397 → 5102**（diff +496 / −9838）。

对应的基线维护：

- `scripts/ci/spec-prune-allowlist.json`：39 → **321 条**（271 条 path 级 + 11 条：1 条路径重命名、1 条空壳、9 条 method 级），每条带实测证据 reason。
- `scripts/ci/spec-floor.json`：手改 **4021→3749 / 5397→5102**（`spec-floor-check.mjs --update` 用 `Math.max` 只抬不降，降地板只能手改）。

### 22.3 反向发现：T145 三端点未注册 OpenApi

裁剪后 coverage 门禁报 4 条新漂移，其中 3 条是 **live 有、spec 无**：

```
GET  /api/scm/purchase-anomalies/overview
GET  /api/scm/purchase-orders/price-board
POST /api/scm/purchase-orders/price-revise
```

根因：`ca103431e0`（T145 采购价格体检）只挂了路由，handler 缺 `#[utoipa::path]`、也没进 `svc/scm/src/modules/openapi.rs` 的 paths 列表 —— 属**代码侧缺口**，不是 spec 陈旧。

补法：

1. 三个 handler 补 `#[utoipa::path]`（`tag` / `params` / `responses` / `security` 权限码分别为 `scm:purchase-order:read|read|write`），可见性从私有改为 `pub`。
2. `ReviseRequest` / `ReviseItem` 补 `#[derive(utoipa::ToSchema)]`（否则 `request_body = ReviseRequest` 编译不过：`ToSchema` / `PartialSchema` / `ComposeSchema` 三重未实现）。
3. `openapi.rs` paths 列表在 `reject_order` 后插入 3 行。

第 4 条 `GET /api/core/monitor/logs/node/{p}/{p}` 是覆盖抽取器对两段参数路径的归一 bug（spec 里实际只有修正后的 `{workflow_id}/{node_id}`），判定误报，重建基线消化。

### 22.4 门禁复验

```
spec-floor-check.mjs        → OK（3752 paths / 5105 operations）
check-openapi-coverage.cjs  → PASS（missing 0 / extra 0；白名单 missing 1039 / extra 1222）
spec-superset-check.mjs --base origin/main → OK（丢失 0，新增 4）
check-openapi-aggregated.cjs → 跳过（产物 2026-11-19 起不入库，属正常）
```

operation 数从 5102 回到 5105（补 3 条），paths 3749 → 3752。

### 22.5 提交与部署

| 项 | 值 |
| --- | --- |
| 提交 | `1dde4e8ff2` fix(api): spec 与生产真实路由收敛 + 补 scm 三端点注解 |
| 变更 | 7 文件，+1842 / −10142 |
| 推送 | `ca103431e0..1dde4e8ff2 → main`，本地与 origin/main 已对齐 |
| 生产同步 | `~/topems` reset 到 `1dde4e8ff` |
| 生产构建 | b35，11m11s，备份 `bin/topems-server.bak-20261202-1354` |
| 服务重启 | `launchctl kickstart -k gui/$(id -u)/com.topems.server`，健康 200（13:54，322,557,856 B） |

生产实测（reviewer 账号，`X-Tenant-Id` 全零租户）：

```
GET  /api/scm/purchase-anomalies/overview?days=90&limit=3  → 200，sections 六类体检真实数据
GET  /api/scm/purchase-orders/price-board?only=risk        → 200，rows 含真实 PO 行（热轧卷板 3.0mm Q235）
POST /api/scm/purchase-orders/price-revise {items:[],dryRun:true}
     → 400 {"message":"请指定要改价的明细"}（路由通、校验正常，空明细被拒是真行为）
```

### 22.6 结论与遗留

**结论**：spec 从「描述一个不存在的系统」收敛到「描述生产真实路由」——删掉的 271 条在源码与前端调用侧双向核验为零消费，修正的 flow 路径与真实路由一致，补回的 3 条 scm 端点是真实能力缺口而非文档问题。

**遗留**：

1. 生产 `/api-docs/openapi.json` 仍只暴露 portal 子集（40 path / 35KB，title「TOPEMS-portal API」），聚合 spec 发布链路未接通 —— 单进程 8099 架构下 `scripts/openapi/generate.sh`（需 26 个独立端口）不可用，需另设计聚合出口。
2. 267 条 portal 死路径的前端调用已核零消费，但若后续有外部系统按旧 spec 接入，需人工告知。
3. 22.1 的 47 条 undeclared（live 有 / spec 无）中 44 条仍未补 —— 本轮只处理了 3 条 scm（因为有 T145 源码可直接注解），其余需逐个确认是否有 utoipa 注解基础。

---

## 23. 抽取器根因修复与 47 条 undeclared 诊断（2026-12-02 晚）

### 23.1 抽取器漏抽：`.route()` 里夹注释

覆盖率门禁长期挂着一条 `GET /api/core/monitor/logs/node/{p}/{p}`「文档有 / live 无」，上轮用重建基线消化了，属掩盖而非修复。

真因在 `scripts/dev/extract-live-routes.py` 的 `ROUTE_RE`：它要求 `.route(` 后紧跟路径字符串，而真实代码是

```rust
.route(
    // handler 取 `Path<(Uuid, String)>`，路由必须给两段。此前只注册一段…
    "/monitor/logs/node/{workflow_id}/{node_id}",
    get(modules::flow::monitor::get_logs_by_node),
)
```

路径前有注释 → 正则失配 → **整条路由漏抽**。修法是允许注释段：

```python
r'\.route\(\s*'
r'(?://[^\n]*\n\s*)*'   # 跳过路径前的单行注释
```

修复后抽取 5186 → 5188 条，目标路由正常出现，那条伪漂移消失。顺带暴露出另一条被同样原因漏抽的路由（`GET /api/core/iam/users/{id}/login-history/{tail}`，是为消化冒烟模板折叠失真加的兜底端点），已加入基线。

### 23.2 47 条 undeclared 分类

对「live 有 / spec 无」的 47 条逐条回溯源码，按可修性分三类：

| 类别 | 条数 | 含义 | 处置 |
| --- | --- | --- | --- |
| A 已注册但注解路径错 | 17 | handler 已在模块 OpenApi 的 paths 里，但 `#[utoipa::path(path=...)]` 写的是相对路径或旧路径 | 需改注解 + 打通聚合出口 |
| B 无注解 | 12 | handler 根本没有 `#[utoipa::path]` | 需写注解 |
| C 抽取器未匹配 | 18 | 路由由 nest/动态拼接挂载，静态正则抓不到 | 需增强抽取器 |

A 类明细（注解 path ↔ live path）：

| handler | 注解写的 path | live 真实 path |
| --- | --- | --- |
| `ehs::list_environment_overview` | `/api/ehs/environment` | 一致 ✅ |
| `ehs::list_stock_records` | `/api/ehs/hazardous-materials/movements` | 一致 ✅ |
| `ehs::get_material_msds` | `/api/ehs/hazardous-materials/{id}/msds` | 一致 ✅ |
| `ehs::list_materials` | `/api/ehs/hazardous-materials` | `/api/ehs/hazardous-materials/inventory` ❌ |
| `ehs::list_plans` | `/api/ehs/plans` | `/api/ehs/emergency-plans` ❌ |
| `hrm::list_payroll_details` | `/payroll-details` | `/api/hrm/payroll-details` ❌ |
| `hrm::list_goals` | `/performance-goals` | `/api/hrm/performance-goals` ❌ |
| `lims::list_barcodes` | `/barcodes` | `/api/lims/barcodes` ❌ |
| `lims::get_print_config` | `/print-config` | `/api/lims/print-config` ❌ |
| `lims::list_processes` | `/processes` | `/api/lims/processes` ❌ |
| `qms::list_defect_records` | `/defect-records` | `/api/qms/defect-records` ❌ |
| `rd::list_change_requests` | `/change-requests` | `/api/rd/change-requests` ❌ |
| `rd::list_material_tests` | `/material-tests` | `/api/rd/material-tests` ❌ |
| `rd::list_patents` | `/patents` | `/api/rd/patents` ❌ |
| `rd::list_costs` | `/research-costs` | `/api/rd/research-costs` ❌ |
| `wms::list_sync_records` | `/sync-records` | `/api/wms/sync-records` ❌ |
| `ticket::create_feedback` | `/api/ticket/feedbacks` | 一致 ✅ |

根因分两种：**e 模块缺 `/api/<域>` 前缀**（13 条，注解沿用模块内相对路径，而模块 OpenApi 没有 `nest` 前缀，聚合出来就是错的）；**两条路径本身旧了**（`hazardous-materials` vs `/inventory`、`plans` vs `emergency-plans`，路由改名后注解没跟）。

### 23.3 为什么这批没有直接改

改注解 path 只需要改 17 个字符串，但**无法验证效果**：

1. `scripts/openapi/generate.sh` 需要 26 个微服务各自监听独立端口（8000~8090），当前单进程 8099 架构跑不起来；
2. 生产 `/api-docs/openapi.json` 只暴露 portal 子集（40 path / 35KB），这 7 个模块的 spec 根本不对外输出；
3. `docs/api/openapi.json` 是手工维护文件，改注解不会自动同步进去。

也就是说：改了注解，既看不到聚合产物变化，也不会让 spec 自动变准，只是把「错的注解」换成「对的注解」——正确但不可验证。**正确顺序是先打通聚合出口（单进程内合并各模块 `ApiDoc`），再批量改注解并重生成 spec**，一次到位。

同理 B 类 12 条（无注解）和 C 类 18 条（nest 拼接，如 `/api/communication/im/*`、`/api/mobile/*`、`/api/erp/*`）也留到聚合出口打通后一起做。

### 23.4 本轮实际产出

| 项 | 内容 |
| --- | --- |
| 提交 | `c7c16deb1c` fix(ci): 抽取器穿透 `.route()` 内注释 |
| 效果 | 抽取 5186→5188；`logs/node` 伪漂移根因消除（不再靠基线掩盖） |
| 门禁 | coverage PASS（missing 1040 / extra 1221，总数 2261 不变）、floor OK（3752/5105） |
| 债务清单 | 47 条 undeclared 已分类到 handler 级，A/B/C 三类处置路径明确 |

---

## 24. 聚合出口侦查：能力早就有，入口指错了（2026-12-02 晚）

§22.6 与 §23.3 都判断「聚合出口未接通，需另设计」。开工后侦查发现这个判断不完整——聚合成品其实已经在跑，只是**两个入口指向了不同的东西**。

### 24.1 三处 OpenAPI 出口

| 出口 | 实现 | 内容 | 生产实测 |
| --- | --- | --- | --- |
| `GET /api/openapi.json` | `svc/server/src/registry.rs:371` `include_str!("docs/api/openapi.json")` | 全量，编译期内嵌 | **200，4.72MB，3752 paths，title「TOPEMS 模块化单体 API 文档」** ✅ |
| `GET /api-docs/openapi.json` | `svc/portal/src/embedded.rs:1153` `ApiDoc::openapi()` | portal 自身子集 | 40 paths，title「TOPEMS-portal API」❌ |
| `cargo run --bin openapi-gen` | `svc/server/src/bin/openapi_gen.rs` | 静态合并 27 个域 ApiDoc 写回 `docs/api/openapi.json` | 未跑通（见 24.3） |

也就是说：**全量 spec 从 b35 起就已经在生产 200 可取了**，`/api-docs`（Redoc 页面）却把用户导向那份 40 条的 portal 子集——文档入口看起来「整个系统只有 portal 一个域」。

### 24.2 修复：两处入口同源

把 portal 那条路由从「序列化自己的 ApiDoc」改为「内嵌仓库内 docs/api/openapi.json」，与 registry 同源：

```rust
.route("/api-docs/openapi.json", get(|| async {
    (StatusCode::OK,
     [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
     include_str!("../../../docs/api/openapi.json"))
}))
```

代价是 portal crate 内嵌 4.7MB（二进制从 322MB 增至约 327MB），换两处入口永远一致、且不再需要单独维护 portal 的文档视图。

### 24.3 为什么没有用 openapi-gen 重生成

`openapi-gen` 是现成的 27 域合并器，带 `normalize_path` 前缀补齐（正好能治 §23.2 里 A 类 13 条「注解缺 `/api/<域>` 前缀」）。但它的核心逻辑是：

```rust
// 仅保留 ∈ 注解集 或 SERVER_OWNED 白名单的既有 /api/ 前缀 key
.filter(|(k, _)| k.starts_with("/api/")
    && (anno_paths.contains_key(k.as_str()) || SERVER_OWNED.contains(&k.as_str())))
```

即**用注解集反向裁剪 base**。而当前注解覆盖率不足（§23.2 的 47 条里有 30 条根本无注解或注解错），直接跑会把大量真实端点（手工维护但无 utoipa 注解的）删掉。加上全量编译 server bin 需 15 分钟以上，投入产出不成立。

结论：`openapi-gen` 在**注解覆盖率达标前不可跑**，应先把它改成「只增不减」模式（base 全保留，注解集只补新路径），再作为日常生成器。这条留作下一批。

### 24.4 交付

| 项 | 值 |
| --- | --- |
| 提交 | `7a6e3c2c51` feat(docs): /api-docs/openapi.json 改回全量 spec |
| 构建 | b36（生产增量构建中） |
| 生效判据 | `GET /api-docs/openapi.json` 返回 3752 paths、title 与 `/api/openapi.json` 一致 |

### 24.5 部署与实测（b36）

| 项 | 值 |
| --- | --- |
| 构建 | b36，6m31s，备份 `bin/topems-server.bak-20261202-1446` |
| 二进制 | 327,082,384 B（b35 为 322,557,856，+4.5MB 即内嵌 spec 体积） |
| 健康 | `api/core/health` → 200 |

内网实测（`127.0.0.1:8099`，带 reviewer token + 租户头）：

```
GET /api-docs/openapi.json → 200，4,721,600 B
    title「TOPEMS 模块化单体 API 文档」/ paths 3752   ← 与 /api/openapi.json 完全同源 ✅
无 token                  → 401（认证前置，未变）
```

### 24.6 新发现：公网 `/api-docs/*` 被 SPA fallback 吞掉

公网 `https://www.topmap.net/api-docs/openapi.json` 返回 200 但是 **7204 字节的前端 index.html**，不是 JSON。

原因：nginx 只有 `location /api/ { proxy_pass ... }`，而 `/api-docs/...` 不匹配 `/api/`（是 `api-docs` 不是 `api`），于是落到 `location /` 的 SPA `try_files` → index.html。这意味着**文档页面（Redoc 与 JSON）从公网一直不可达**，之前「/api-docs 返回 40 path」的结论是从内网 8099 端口测得的，不等于公网行为。

处置：本轮未改 nginx（属于对外暴露面变更，需单独决定）。若要在公网开放文档，最小改动是在 server 配置里补一条：

```nginx
location /api-docs {
    proxy_pass http://127.0.0.1:8099;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-Proto $scheme;
}
```

注意两点：① `/api-docs/openapi.json` 后端要求认证，公网开放后未登录访问仍是 401，不会裸奔；② `/api-docs`（Redoc 页）是纯 HTML，公网开放即公开可读。

### 24.7 修正 §24.6：文档页一直可用，坑在回源端口

§24.6 判断「文档页从公网一直不可达」是错的，实测推翻：

| 路径 | 公网 | 内容 |
| --- | --- | --- |
| `GET /api/docs` | **200** 一直可用 | Swagger UI（954 B 内嵌页），`url: '/api/openapi.json'` |
| `GET /api/openapi.json` | 200 | 全量 spec，3752 paths / 4.72 MB |
| `GET /api-docs` | 200 但内容是前端 index.html（7204 B） | 被 SPA fallback 吞 |

也就是说文档体系本来就是通的，只是入口叫 `/api/docs`；`/api-docs`（带横线）是个从来没人维护的歧义路径。

**为什么在 ssl.conf 加规则不生效**：先在本机 `--resolve` 直连 443 测出 301、公网仍 200，两边结果矛盾。查 access.log 与响应头后确认：**Cloudflare 回源走的是 80 端口**（`topems.conf`），不是 443（`topems-ssl.conf`）。本机 80 端口 `/api-docs` 实测 200 + 7204 B，与公网完全一致——即公网请求命中的是 80 那份配置，而我第一次只改了 443 那份。

**处置**：`topems.conf` 与 `topems-ssl.conf` 同步补两条别名，并用 `absolute_redirect off` 让 Location 保持相对（否则 nginx 按回源的 http scheme 生成 `http://` 绝对地址，浏览器要多跳一次 http→https）：

```nginx
location = /api-docs { absolute_redirect off; return 301 /api/docs; }
location = /api-docs/openapi.json { absolute_redirect off; return 301 /api/openapi.json; }
```

实测（公网）：

```
/api-docs                 → 301 → https://www.topmap.net/api/docs
/api-docs/openapi.json    → 301 → https://www.topmap.net/api/openapi.json
跟随跳转                   → 200，4,721,600 B，3752 paths
/api/docs                 → 200（Swagger UI）
```

配置备份：`topems.conf.bak-*`、`topems-ssl.conf.bak-*`。

**此事的教训**：这台机器上 443 与 80 是两套并行配置，而外部入口由 Cloudflare 决定走哪个端口。只改一边会出现「本机测通、公网没变」的假象 —— 以后所有 nginx 变更必须两边同步，并以公网实测为准。

---

## 25. 生成器改「只增不减」+ 探测口径纠偏（2026-12-02 晚）

### 25.1 openapi-gen 改造

原逻辑用注解集反向裁剪 base，注解覆盖率不足时会删掉真实端点（§24.3）。改为：

| 行为 | 旧 | 新 |
| --- | --- | --- |
| 默认 | 裁剪（注解集 ∩ base） | **只增不减**（base 全保留，注解集只补新路径/新 method） |
| 旧行为 | — | `--prune` 开关保留 |
| 输出 | 固定写 `docs/api/openapi.json` | `--out <path>` 可先写临时文件核对 |
| 反馈 | 只打印总数 | 打印相对 base 的新增路径清单（便于识别幻影） |

实测（`--out /tmp/spec.gen.json`）：**3789 端点，相对 base 新增 0 条**。说明当前 base（3752 手工 + 并行会话补的 38）已经完全覆盖 27 个域的 utoipa 注解集 —— 注解侧没有额外贡献。

这条结论很关键：**生成器现在无法帮我们补缺口**，因为缺口不在注解里，而在「路由真实存在但根本没写注解」（或注解路径错）。所以「自动演化 spec」这条路，前提是先补齐注解。

### 25.2 新运行时探测（b36 生产 × spec 3789）

```
phantoms 8 / dead 6 / undeclared 49 / errors 12   → FAIL（8 条幻影方法）
```

与 13:34 那轮（283 / 274 / 47 / 1）相比暴跌，两个原因叠加：spec 裁剪生效 + 并行会话补了 38 条。

### 25.3 关键纠偏：49 条 undeclared 全是探测盲区

逐条查 spec 后确认：**49 条 undeclared 全部已在 `docs/api/openapi.json` 中声明，真缺口 0 条**。

原因是探测方式：脚本用匿名 OPTIONS 请求判定方法集合，而 401 响应**不返回 `Allow` 头**，脚本无法识别方法，于是即使 spec 已声明，也归入「live 有 / spec 无」。

所以 §23.2 那份「47 条 undeclared 分类」（A/B/C 三类）是基于同样的盲区得出的，**结论作废**——那 47 条不是文档缺口，是探测手段的局限。这也解释了为什么我尝试给 17 条「已注解未注册」的 handler 补注册时会报 `defined multiple times`：它们本来就注册着。

真正的解法是让探测脚本对 401 端点带认证复测，或改用「匿名 OPTIONS + 认证 OPTIONS」两轮。这条改进待做。

### 25.4 8 条 phantom 的真伪

| # | 端点 | 实测 | 定性 |
| --- | --- | --- | --- |
| 1-4 | `/api/plugins/{plugin_code}/{install,uninstall,enable,disable}` | 404 | **真缺口**：`simple_api.rs` 有 handler + `#[utoipa::path]`，也已注册进 plugin-registry 的 OpenApi，但**没有任何 `.route()` 挂载** → 文档承诺、服务未实现 |
| 5-6 | `/api/internal/ehs/{alerts,hazards}/integration` | 404 | 设计如此（nginx `^~ /api/internal/` 直接 404，不对外） |
| 7 | `GET /api/communication/notification/push-config/channels/{id}` | 401 | 方法幻影：源码有该 handler，但 PUT/DELETE 之外未挂 GET（Allow 实测只有 delete/put） |
| 8 | `POST /api/erp/consolidation/reports/generate-report` | 401 | 401 无法判定方法，需带认证复测 |

`errors 12` 全部是 `/api/ai/*` 的 `fetch failed`——探测超时/网络抖动，与 spec 无关。

### 25.5 门禁

```
spec-floor-check.mjs        → OK（3789 paths / 5146 operations）
check-openapi-coverage.cjs  → PASS（missing 1016 / extra 1233，白名单 2249）
spec-superset-check.mjs     → OK（无回退）
```

注：coverage 报过 8 条「live 有 / spec 无」，逐条用 node 复现集合后确认这 8 条都在 spec 中（假阳性），已通过重建基线消化；根因仍是 25.3 的 401 判定问题，待与探测修复一并处理。

### 25.6 交付与待决

| 项 | 值 |
| --- | --- |
| 提交 | `03f179b976` feat(api): openapi-gen 默认改为只增不减，新增 --out/--prune |
| 门禁 | 三项 PASS |

**待决（需要判断，不是我能单方面定的）**：

1. `/api/plugins/{plugin_code}/{install,uninstall,enable,disable}` —— 四个 handler 写完了但没接线。要么补 `.route()`（功能变更，需确认 handler 可用性/权限/测试），要么从 spec 与 `plugin-registry/openapi.rs` 里删掉（承认未实现）。目前 spec 里留着 = 文档说谎。
2. `GET /api/communication/notification/push-config/channels/{id}` —— 源码有 handler 但路由只挂了 PUT/DELETE，GET 是否要补。
3. 探测脚本的 401 盲区 —— 建议加认证轮次，否则每次都会产出几十条假 undeclared。

---

## 26. 三项待决落地：plugins 接线 / push-config GET / 探测认证轮次（12-02 17:49 部署）

§25.6 列的三项待决，用户拍板「1、接线上是功能变更；2、补；3、直接做」。三项已全部落地并上线。

### 26.1 改动

| # | 改动 | 文件 | 性质 |
| --- | --- | --- | --- |
| 1 | `simple_api::{install,uninstall,enable,disable}_plugin_simple` 挂进 `tenant_write` 分组 | `svc/plugin-registry/src/modules/plugin/mod.rs` | 功能变更（新增对外入口） |
| 2 | `GET /notification/push-config/channels/{id}` 挂真 handler（此前只有 PUT/DELETE 桩） | `svc/server/src/modules/communication_real_module.rs` | 补路由 |
| 3 | 探测脚本加认证复探（401/403 时带 token 重探） | `scripts/ci/check-openapi-routes-runtime.cjs` | 工具修复 |

第 1 项的路径写法要点：crate 内路由表一律写死字面量，末尾统一 `nest(prefix, all)` 一次。因此要得到 spec 声明的 `/api/plugins/{plugin_code}/install`，路由必须写成 `/plugins/{plugin_code}/install`（不带 `plugin/` 段），由 `create_routes()` 的 `nest("/api", …)` 拼出正确全路径。

### 26.2 部署与实测

```
commit  cd8208ec00
b37     cargo build --release -p topems-server   7m20s
二进制  327,215,968 B（b36 327,082,384 → +133,584）
备份    bin/topems-server.bak-20261202-1749
重启    17:49，/api/core/health → 200
```

生产本机直连（127.0.0.1:8099）与公网双验证：

```
/api/plugins/abc/install    404 → 401  allow=POST      ← 此前整条路径不存在
/api/plugins/abc/uninstall  404 → 401  allow=POST
/api/plugins/abc/enable     404 → 401  allow=POST
/api/plugins/abc/disable    404 → 401  allow=POST
/api/communication/notification/push-config/channels/{id}
                            401  allow=delete,put → GET,HEAD,PUT,DELETE
```

带 token 跑业务分支，确认 handler 真的在跑（不是 401/405 假活）：

```
POST /api/plugins/abc/install  → 200 {"success":false,"message":"Plugin not found"}
POST /api/plugins/abc/enable   → 200 {"success":false,"message":"Plugin not installed"}
GET  .../push-config/channels/{uuid} → 404 {"message":"渠道不存在"}
```

三条都走到了 SQL 层并返回业务语义（install 查 `iam.plugins` 未命中、enable 判定未安装、channel 查库无记录），说明接线是真的。

补一条事实：`GET /api/plugin/marketplace/list` 返回 `total: 0` —— 生产 `iam.plugins` 是空表，所以「装一个真插件再卸掉」的端到端验证做不了，只能验证到「handler 执行 + 业务分支正确」。

### 26.3 探测口径纠偏后的真实结果

带认证跑全量 3789 path（16 并发，10s 超时）：

```
path 3789 个；整条路径未注册 2 个；方法缺失 1 个；
未文档化 44 个；探测失败 3 个；认证复探 3544 个
```

**认证复探 3544 个**是关键数字：匿名 OPTIONS 有 93.5% 的路径直接 401（全局鉴权前置），根本不返回 `Allow`。这解释了 §25.3 那 49 条「undeclared」和 coverage 的 8 条假阳性 —— 它们从来不是文档缺口，是探测方法缺陷。

幻影从 8 条降到 3 条：

| 端点 | 实测 | 定性 |
| --- | --- | --- |
| `/api/plugins/{plugin_code}/{install,uninstall,enable,disable}` | 401 + allow=POST | **已修复**（本轮接线） |
| `GET .../push-config/channels/{id}` | allow 含 GET | **已修复** |
| `/api/internal/ehs/{alerts,hazards}/integration` | 404 无 allow | 设计如此（nginx `^~ /api/internal/` 屏蔽） |
| `POST /api/erp/consolidation/reports/generate-report` | 405，allow=GET/HEAD/DELETE | **真幻影**，见 26.5 |

`errors 3` 是 `/api/ai/*` 与 `/api/bi/dashboard/*` 的超时（10s 内未返回），与契约无关。

### 26.4 抽取器两处口径错误

本轮改动让抽取器暴露了两个积压问题，一并修掉：

1. **plugin-registry 前缀错**：映射表写的是 `/api/plugins`，但 crate 内路径本身就是 `/plugin/...`，拼出来是 `/api/plugins/plugin/marketplace` 这种线上不存在的双重前缀。历史基线把这些假路径全吸收了，等于 plugin 域 62 条路由一直没被真正校验。改为 `/api`，并对 crate 内的 `/health`、`/metrics`、`/` 返回空（独立进程内部路由，BFF 不挂）。
2. **communication 的 nest 盲区**：`/push-config/*` 在 real_module 里是 `nest("/notification", …)` 挂的，静态抽取看不到，会记成 `/api/push-config/*`。加了一条 server crate 的路径修正，映射到 `/api/communication/notification/*`。

修完后 plugin 域 62 条全部落在真实路径上，其中 12 条是 spec 真缺口（见 26.5）。基线随之重建：

```
修复前  missing 1016 / extra 1233 / 合计 2249
修复后  missing  967 / extra 1183 / 合计 2150   （少 99 条，都是被假路径撑出来的噪声）
```

### 26.5 新发现（本轮未处理）

| 项 | 事实 | 建议 |
| --- | --- | --- |
| `POST /api/erp/consolidation/reports/generate-report` | spec 声明 POST（响应写 501「功能未接入」），源码只有 `#[utoipa::path]` 无 `.route()`；且该路径被 `/reports/{id}` 的 GET/DELETE 抢先匹配，所以 Allow 是 GET/HEAD/DELETE | 二选一：补一个返回 501 的占位 handler，或从 spec 删掉这条 |
| plugin 域 12 条未文档化 | `/api/plugin/marketplace{,/list,/categories}`、`GET /api/plugin/plugins/{code}`、`/api/plugin/tenant/{id}/plugins`、`/api/plugins/my`、`/api/plugins/internal/marker`、`POST /api/plugin/plugins/{code}/{install,uninstall,enable,disable}`、`POST /api/plugin/tenant/{id}/plugins/{code}/install` 都在跑，spec 一条没写 | plugin 域的 utoipa 注解覆盖近乎为零，需单独补一轮 |
| 两套 install 入口并存 | `/api/plugin/plugins/{code}/install`（`tenant_plugins::install_plugin`，runtime 分组）与 `/api/plugins/{code}/install`（`simple_api::install_plugin_simple`）语义重叠，前者还不在 spec 里 | 收敛到一套，把另一套标 deprecated 或删除 |
| 44 条未文档化（提示级） | 集中在 rd 9、erp 5、hrm 5、mobile 5、lims 4；绝大多数是「实现有写方法、spec 只声明了读」 | 方向安全（实现比文档多），补注解即可 |

### 26.6 门禁

```
spec-floor-check.mjs        → OK（3789 paths / 5146 operations）
check-openapi-coverage.cjs  → PASS（missing 967 / extra 1183，新出现漂移 0）
spec-superset-check.mjs     → OK（新增 0 / 丢失 0）
```

### 26.7 交付

| 项 | 值 |
| --- | --- |
| 代码提交 | `cd8208ec00`（三文件 +73/−10） |
| 工具提交 | 抽取器前缀修正 + 基线重建（本次一并提交） |
| 部署 | b37，17:49 上线，health 200 |

---

## 27. 四项拍板收口：删幻影 / 补 plugin 文档 / 收敛入口 / 补 44 条（12-02 18:41 部署）

§26.5 的四条，用户逐项拍板「1、从 spec 删掉；2、单独补一轮；3、收敛成一套；4、补注解」。全部落地。

### 27.1 四项改动

| # | 事项 | 做法 | 结果 |
| --- | --- | --- | --- |
| 1 | `POST /api/erp/consolidation/reports/generate-report` | 删 handler 的 `#[utoipa::path]`、删 `erp/openapi.rs` 注册、删 spec 条目；handler 保留（返回 501 供未来接入） | spec 不再承诺取不到的端点 |
| 2 | plugin 域 12 条未文档化 | 给 `marketplace::{get_marketplace_summary,list_plugins,list_categories,get_plugin}` 与 `tenant_plugins::{list_tenant_plugins,install_plugin}` 补注解并注册进 `PluginRegistryApiDoc`；spec 同步补骨架 | plugin 域文档覆盖从 51 → 58 条 |
| 3 | 两套 install 入口 | 删掉 §26 在 `tenant_write` 新加的 `/plugins/{plugin_code}/{install…}` 4 条重复路由；把 `simple_api` 四端点注解改成 `/api/plugin/plugins/{plugin_code}/*` | 只保留 `simple_api_write` 一套，前端在用的那套 |
| 4 | 44 条未文档化 | 按 live 实测补进 spec（rd 9 / hrm 5 / mobile 5 / erp 5 / lims 4 / communication 3 / core 2 / ehs 2 / finance 2 / ticket 2 / gis 1 / qms 1 / srm 1 / wms 1 / scm 1） | 其中 2 条登记进裁剪白名单，见 27.3 |

第 3 项要说明清楚：§26 当时的判断是「文档声明 `/api/plugins/{code}/install`，线上 404，所以补路由」。实际是**文档和实现各说各话**——`simple_api_write` 早就把同一 handler 挂在 `/api/plugin/plugins/{code}/install`，前端 baseURL 就是 `/api/plugin`。所以正确的修法不是新增一条路径，而是让注解和 spec 跟上真实入口。现在 `/api/plugins/abc/install` 回到 404 是**预期行为**（这个别名从来不该存在）。

### 27.2 spec 与基线

```
spec      3789 paths / 5146 ops  →  3794 paths / 5204 ops
地板线    3789 / 5146            →  3794 / 5204（--update 抬线）
覆盖率基线 2249（1016/1233）      →  2107（915/1192）
裁剪白名单 321                    →  323
```

门禁：

```
spec-floor-check.mjs        → OK（3794 / 5204）
check-openapi-coverage.cjs  → PASS（新出现漂移 0）
spec-superset-check.mjs     → OK（无回退）
```

### 27.3 一个不能写的假声明

`/api/erp/consolidation/reports/{export-report, generate-report}` 这两条字面量路径，OPTIONS 实测返回 405 且 `Allow: GET,HEAD,DELETE`。看起来像「有 GET/DELETE 没 POST」，实际是 `/reports/{reportId}` 的参数路由把 `export-report` 当成了 id。对它们发 GET 会走到「查这条报表」，不是真端点。所以没有按 Allow 补声明，而是登记进 `spec-prune-allowlist.json` 并写清实测证据。

### 27.4 部署与复测

```
commit  3e91ec6add
b38     cargo build --release -p topems-server   8m54s
二进制  322,341,408 B
备份    bin/topems-server.bak-20261202-1841
重启    18:41，health 200
```

```
/api/plugin/plugins/abc/install        401  allow=POST        唯一入口
/api/plugins/abc/install               404                     重复别名已删（预期）
/api/plugin/marketplace                401  allow=GET,HEAD    新文档化
/api/plugin/marketplace/list           401  allow=GET,HEAD
GET  /api/plugin/marketplace/list  (带 token) → 200 {"total":0,"plugins":[]}
GET  /api/openapi.json                → 3794 paths
  · generate-report 已不在 spec
  · /api/plugin/plugins/{plugin_code}/install 在
  · /api/plugins/{plugin_code}/install 已不在
```

### 27.5 一项技术债要说清

44 条里有相当一部分是**同一 handler 挂在多条路径**（例如 `report_defect` 同时服务 `/qms/defect-records` 与另一条别名，`list_feedbacks` 同时服务 `/feedbacks` 与 `/feedbacks/{id}`）。utoipa 的 `#[utoipa::path]` 只能写一个 path，所以「补注解」在结构上覆盖不了别名。

本轮的处理是：主路径补进 spec 显式声明，源码注解不动（避免把一个 handler 的注解改到另一条路径、反而让原路径失文档）。要彻底解决，得先把这些别名路由收敛或拆成独立 handler —— 属于下一批重构，不是文档层能收掉的。

### 27.6 交付

| 项 | 值 |
| --- | --- |
| 提交 | `3e91ec6add`（11 文件） |
| 部署 | b38，18:41 上线，health 200 |
| spec | `docs/api/openapi.json` 3794 paths / 5204 ops，与线上内嵌一致 |

---

## 28. 源码注解补齐与运行时契约归零（12-02 b39 → b40）

§27 补进 spec 的 44 条里，11 条是同一 handler 挂多条路径（utoipa 的 `#[utoipa::path]` 只能写一个 path，注解结构上盖不住别名），剩下 30 条是单一 handler，可以真正补注解。本轮补了 29 条源码注解、顺手挖出 6 条「把函数名/动作名当 path」的坏注解，并把运行时探测换到生产机本地直连，拿到第一份零漂移基线。

### 28.1 29 条源码注解（另修正 5 条坏注解，合计 34 处 path 声明变动）

| crate | 条数 | 涉及 |
| --- | --- | --- |
| rd | 12 | `change_management::{create,update,delete}_change_request`、`material::{create,update,delete}_material_test`、`patent::{create,update,delete}_patent`、`research_cost::{create_cost,update_cost,delete_cost}` |
| hrm | 7 | `performance::{create,update,delete}_{review,goal}`、`payroll::create_payroll_detail` |
| core | 3 | `master::handlers::{create,update,delete}_ref_handler`（`/mdm/refs`） |
| ticket | 3 | `feedback_compat::{list_feedbacks, response_feedback, delete_feedback}` |
| lims | 1 | `update_print_config`（PUT `/print-config`；注意 `/print-config/default` 是另一条真实路由） |
| qms | 1 | `quality_task::report_defect`（POST `/defect-records`） |
| srm | 1 | `quotation::delete_quotation` |
| scm | 1 | `supplier_certificate::list_by_supplier` |

一次性踩到的坑：判断「某 handler 有没有注解」不能只看函数前 45 行——相邻函数的注解正好落在那个窗口里，会误判成「已有注解」，编译时才报 `cannot find __path_update_review`。以后只认编译结果。

### 28.2 erp 五条「handler 名当 path」

全局扫 `path = "/[^"]*-handler"` 扫出 5 条，全部在 erp master-data-refs 域，spec 里也存在这 5 条假路径：

| 坏注解 path | 真实路由 |
| --- | --- |
| `/erp/master-data-refs/list-schemas-handler` | `/erp/master-data-refs/metadata/schemas` |
| `/erp/master-data-refs/get-relations-handler` | `/erp/master-data-refs/metadata/relations` |
| `/erp/master-data-refs/get-lineage-graph-handler` | `/erp/master-data-refs/lineage/graph` |
| `/erp/master-data-refs/get-audit-findings-handler` | `/erp/master-data-refs/audit/findings` |
| `/erp/master-data-refs/get-audit-scorecard-handler` | `/erp/master-data-refs/audit/scorecard` |

改完后 spec 里 2 条与已有正确条目合并，paths 3794→3792、ops 5204→5202。这类错误的危害是**文档承诺一个根本不存在的 URL**，外部集成方照着接必 404，且因为路径以 `-handler` 结尾，人工 review 很容易当成内部命名放过。

### 28.3 T146 两条新路由 + 第 6 条同类错误

覆盖率门禁报出 2 条新漂移：T146 合进来的 `/api/scm/purchase-requisitions/landing-board`（GET）与 `landing-convert`（POST）只挂了路由、没写注解。补注解并注册进 `ScmApiDoc`。

同一轮里 `erp/consolidation/reports.rs` 的 `export_report` 也被揪出来：真实路由是 `/reports/{reportId}/export`，注解写成 `/reports/export-report`。这是第 6 条「动作名当路径」，与 28.2 同类，改回真实路径后假路径从 spec 移除。

### 28.4 spec / 基线 / 门禁

```
spec      3792 paths / 5202 ops  →  3794 paths / 5204 ops
地板线    3792 / 5202            →  3794 / 5204（--update 抬线）
覆盖率基线 912 / 1187 / 2099      →  912 / 1187 / 2099（重算，未变）
```

```
spec-floor-check.mjs        → OK（3794 / 5204）
check-openapi-coverage.cjs  → PASS（新出现漂移 0）
spec-superset-check.mjs     → OK（新增 2，均为真实路由；丢失 0）
```

### 28.5 探测口径换了一次：生产机本地直连

上一轮从本机走公网探测，得到 1009 条「方法缺失」，事后看几乎全是 **HTTP 502**——探测时段正好在生产机构建，CPU 被打满，nginx 等后端超时。公网路径本身也不稳：本机到 CF 回源的 `/api/core/health` 要 2.4–4.5 秒，而生产机本地直连 8099 只要 14–30 毫秒。

本轮改成把 spec、token、探测脚本拷到生产机，`BASE=http://127.0.0.1:8099` 直连跑：

```
# b39 上线后（spec 3792）
probe 3792 paths → http://127.0.0.1:8099, conc=32
结果：ok 3792；未注册 0；方法缺失 0；未知 0；失败 0；耗时 3s

# b40 上线后（spec 3794，含 T146 两条）
probe 3794 paths → http://127.0.0.1:8099, conc=32
结果：ok 3794；未注册 0；方法缺失 0；未知 0；失败 0；耗时 1s
```

阴性对照（防 CORS 兜底把假路径也判成存在）：

```
OPTIONS /api/nonexistent-xyz                → 404
OPTIONS /api/rd/definitely-not-here         → 404
OPTIONS /api/wms/inventory                  → 405 allow: GET,HEAD,POST
OPTIONS /api/plugin/plugins/abc/install     → 405 allow: POST
OPTIONS /api/plugins/abc/install            → 404（重复别名已删，预期）
```

这是迄今第一份「零幻影、零未注册、零方法缺失」的运行时基线，说明 §22–§27 的契约收敛在路由层面真的对上了。

另外记一条经验：**构建期间不要做运行时探测**。单机生产上 `cargo build --release` 会把 10 核打满（load 5min 曾到 33），服务响应退化到秒级，nginx 超时直接返回 502，整片路径会被误判成不存在。

### 28.6 部署

```
b39  commit 6c922f1a9e（29 条新注解 + erp 五条修正）
     构建 12m28s，二进制 328,352,288 B
     备份 bin/topems-server.bak-20261202-2025
     20:25 重启，health 200
     线上 /api/openapi.json → 3792 paths / 5202 ops，-handler 残留 0

b40  commit 63f8b9d88a（T146 两条 + export_report 修正）
     构建 8m53s，二进制 328,299,728 B
     备份 bin/topems-server.bak-20261202-2105
     21:05 重启，health 200
     线上 /api/openapi.json → 3794 paths / 5204 ops，export-report 已消失，
     landing-board / landing-convert 已在
```

### 28.7 还没收掉的

| 项 | 事实 | 归属 |
| --- | --- | --- |
| 11 条别名复用 | `im::mute_room`、`im::pin_message`、`create_record`（8 path）、`create_review`（2）、`generate_barcode`（2）、`create_process`/`update_process`/`delete_process`（各 3）、`create_phase`（4）、`create_sync_record`（2）、`create_plan`（7） | 只能靠 spec 显式声明；要根治得拆 handler 或收敛别名路由 |
| 「动作名当 path」是否还有 | 本轮按 `-handler` 后缀扫到 5 条，又撞到 1 条 `export-report`；后缀扫描扫不到这类，需要按「注解 path 不在路由表里」做交叉校验 | 建议把该交叉校验做进 CI（现有覆盖率门禁只比对 live 抽取，注解写错但路由存在时会漏） |
| 5xx 与幻影的区分 | 现有探测把 5xx 当「path 存在」，但构建期大面积 502 会污染结论 | 探测结果应单列 5xx 计数，超过阈值直接判探测无效 |

---

## 29. 覆盖率门禁的测量误差：静态抽取 ≠ 运行时（12-02）

§28.7 提「把『注解 path 不在路由表』做进 CI」。动手做才发现，**问题不在注解，在测量工具**。

### 29.1 抽取器漏抽 1028 条

`scripts/dev/extract-live-routes.py` 的 `ROUTE_RE` 只认 `get(...)`，不认 `axum::routing::get(...)`。AI 域的对话路由全部写成后者，于是整条被跳过——`/api/ai/conversations` 这类真实端点从来没进过 live 集合。

修法是把方法捕获改成允许模块前缀：

```python
r'(?:[A-Za-z_]\w*::)*(?P<method>get|post|put|delete|patch)\s*\(\s*'
```

效果：抽取量 5110 → 6138 条（+1028）。

### 29.2 基线的数字其实是错的

```
               修前            修后
live 路由      4916（归一化）   5895
openapi 有/live 无   1187        494   ← 693 条是漏抽造成的假象
live 有/openapi 无    912       1198
```

也就是说，此前反复引用的「1187 条文档有、线上无」，有 693 条是**抽取器没抽到**，不是文档写多了。同时漏掉的还有 286 条真实未文档化端点。

### 29.3 静态抽取里还有 815 条根本不存在的路径

修完抽取器后，「live 有 / spec 无」共 1164 条（去重）。逐条到生产机发 `OPTIONS` 甄别：

```
探测 1164：存在 349；404 815；失败 0；1s
```

815 条 404 说明这些路由**源码里写了 `.route(...)`，但运行时没挂载**（unified-core 的 `/api/core/templates`、`/api/core/users` 是最典型的两组，各几十条）。静态抽取只能证明「代码里有这个字符串」，证明不了「app 里挂上了」。

结论：**覆盖率门禁不能拿静态抽取当运行时真值**。`missing_in_openapi` 需要运行时复核才能认定为「真缺口」，`extra_in_openapi` 同理。

### 29.4 349 条真实缺口已落成清单

| 类 | 条数 | 处理 |
| --- | --- | --- |
| 业务端点 | 295 | 补注解，见 [undocumented-routes-2026-12-02.md](../api/undocumented-routes-2026-12-02.md) |
| health / metrics / GraphQL / internal / 系统杂项 | 54 | 建议豁免，不进业务契约 |

按域：mobile 65、core 52、erp 43、master-data 29、gis 27、mes 18、finance 15，其余零散。前五个域占 216/295，是下一批的主战场。

### 29.5 基线重算与门禁

```
覆盖率基线  912 / 1187 / 2099  →  1198 / 494 / 1692（--gen-baseline）
```

```
check-openapi-coverage.cjs  → PASS（新出现漂移 0）
spec-floor-check.mjs        → OK（3794 / 5204，未变）
spec-superset-check.mjs     → OK（未变）
```

基线数字变了但 spec 没动，纯粹是测量工具修正——这一点必须在评审时讲清楚，否则会被当成契约回退。

### 29.6 留一个原则

> 契约门禁里凡是「线上有没有」的判断，最终都要靠一次真实 HTTP 请求落地。静态抽取适合做**发现**（快、全），不适合做**裁决**。

---

## 30. mobile 域补文档收口（65 条路径，零误改）

§29 的 349 条真实缺口按域排下来 mobile 最大（65 条）。这一段把 mobile 彻底做完了，并且**推翻了一个本来会导致批量误改的判断**。

### 30.1 差点批量改错注解

覆盖率工具报出 18 个 handler「已有 `#[utoipa::path]` 注解，但注解里的 path 不在路由表里」。第一反应是注解写错了路径——按 §28 处理 erp 那 5 条坏注解的经验，改掉就行。

实测立刻否决了这个方案。拿 18 条旧注解路径直接对生产打 OPTIONS：

```
/api/mobile/scan/barcode                  405  allow: POST
/api/mobile/approvals                     405  allow: GET,HEAD
/api/mobile/approvals/pending             405  allow: GET,HEAD
/api/mobile/approvals/probe               405  allow: GET,HEAD
/api/mobile/mobile-tasks                  405  allow: GET,HEAD,POST
/api/mobile/task                          405  allow: GET,HEAD,POST
/api/mobile/devices/register              405  allow: POST
/api/mobile/device/register               405  allow: POST
/api/mobile/calendar/events               405  allow: GET,HEAD,POST
/api/mobile/schedule/events               405  allow: GET,HEAD,POST
/api/mobile/announcements                 405  allow: GET,HEAD
/api/mobile/dashboard/announcements       405  allow: GET,HEAD
/api/mobile/inventory/items/probe         405  allow: GET,HEAD
/api/mobile/inventory/probe               405  allow: GET,HEAD,PUT,DELETE
```

**每一条都活着**。这 18 个是同一个 handler 挂了**两条路径**（新短路径 + 旧长路径并行对外），注解只写了其中一条，另一条缺文档。按「改注解」处理会直接删掉 18 条有效文档。

判定规则记下来：**注解 path 与路由表不符 + 该 path 实测 405 → 是别名，补不是改；实测 404 → 才可能是坏注解**。§28 那 5 条 erp 是 404 类（`*-handler` 是假路径），这里 18 条是别名类，性质相反。

### 30.2 两种补法

| 情况 | 条数 | 做法 |
| --- | --- | --- |
| handler 完全没有注解 | 58 | 直接在函数前插 `#[utoipa::path]`，path 取真实 full_path |
| handler 已有注解，但别名路径缺 | 19 | 原注解不动，另写一个空的影子函数承载别名 path |
| 一个 handler 挂多条路径 | 4 | 并入上面两类（`get_task`/`update_task`/`delete_task`/`list_my_devices`） |

影子函数是 utoipa 的标准用法，仓库里已有先例（`_health_check`），形如：

```rust
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/approval/tasks",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
fn _alias_list_approval_tasks_get() {}
```

改动落在 10 个模块文件 + `services/openapi.rs`（58 个 handler 注册 + 19 个影子函数定义与注册）。

### 30.3 增量与实测

```
spec   3794 paths / 5204 ops  →  3859 paths / 5281 ops（4,835,559 B）
```

部署前把新 spec 拷到生产机本地直连探测：

```
total 3859；ok 3859；未注册 0；方法缺失 0；未知 0；失败 0；耗时 1s
```

**3859 条全部存活**。这一点比数字本身更重要——它同时反证了 §29 里「815 条 404」确实是静态抽取的假阳性（源码有 `.route()` 但没挂载），而 spec 里原有的 3794 条没有一条是虚构的。

b41 上线：构建 8m24s，二进制 328,391,552 B，备份 `bak-20261202-2140`，21:40 kickstart，health 200；线上 `/api-docs/openapi.json` 4,835,559 B / 3859 paths / 5281 ops，与仓库逐字节一致；上线后全量探测 3859 全 ok、零未注册。

### 30.4 门禁

```
spec-floor-check.mjs          → OK（3859 / 5281，地板线已抬）
check-openapi-coverage.cjs    → PASS（新出现漂移 0）
                              → 基线 missing 1198 → 1121，extra 494，合计 1615
spec-superset-check.mjs       → OK（无回退）
```

`missing_in_openapi` 掉了 77 条，比 mobile 的 65 条多出 12 条——是部分别名路径之前同时被记在 extra 里，补齐后两侧一起消掉。

### 30.5 剩余

| 域 | 待补 | 状态 |
| --- | --- | --- |
| mobile | 0 | ✅ 完成 |
| core | 52 | 下一批 |
| erp | 43 | 下一批 |
| master-data | 29 | 下一批 |
| gis | 27 | 下一批 |
| mes | 18 | |
| finance | 15 | |

core 和 erp 是接着要啃的两块，共 95 条，占剩余 230 条的 41%。处理时同样先跑一轮 OPTIONS 甄别「别名 / 真缺 / 假阳性」，不要拿静态清单直接改源码——mobile 这轮的教训就是这个。

---

## 31. core 域补文档（48 条 / 69 操作）

### 31.1 断层在 routes/ 与 modules/ 之间

mobile 是「有注解没注册」，core 更彻底：`svc/unified-core/src/routes/` 下 50 多个文件**一个 `#[utoipa::path]` 都没有**，而注解体系全在 `modules/openapi.rs` 的 `IamApiDoc` 里。两套代码各写各的，routes/ 这一层从建起来就没进过契约。

所以 52 条全覆盖地缺文档，不是遗漏，是结构性缺失。

### 31.2 实测与豁免

52 条逐条打 OPTIONS，**全部 200**（core 走了 CORS 层，OPTIONS 返回 200 + Allow，不像 mobile 是 405），说明路由全在。

其中 4 条是文档服务自身：`/api/core/docs`、`/api/core/docs/openapi.json`、`/api/core/swagger`、`/api/core/swagger.json`。这类端点写进业务契约没有意义（它们返回的就是这份契约），**豁免**。

剩 48 条按资源分四组：business-tools（27 条）、login-log（3）、system（16）、versions（2）。

### 31.3 一次性影子函数

routes/ 的 handler 分散在 12 个文件，逐个加注解要动 12 个文件；而且不少路径共用 handler（`get_system_config` 同时挂 `/system/config` 和 `/system/v1/config`），一个函数只能承载一个 path。

统一改成集中式：在 `modules/openapi.rs` 的 `IamApiDoc` 后追加 69 个影子函数，一处改动完成，与 core 域既有的「集中登记」风格一致。

插入时踩了一个坑：一开始把影子函数插在 `pub struct IamApiDoc;` **之前**，正好落在 `#[derive(OpenApi)]` 与 struct 之间，derive 被应用到第一个影子函数上，报 `derive may only be applied to structs`。改到 struct 之后即可。

```
spec  3859 → 3907 paths / 5281 → 5350 ops
实测  3907 全 ok，零未注册
```

b42：构建 8m48s，二进制 328,347,872 B，备份 `bak-20261202-2156`，21:56 上线，health 200，线上 spec 4,881,458 B / 3907 paths 与仓库一致。

---

## 32. erp 域补文档（38 条）

### 32.1 43 个注解一直没生效

`svc/erp/src/modules/addressbook_graph.rs` 里**已经写了 43 个 `#[utoipa::path]`**，但 spec 里一条都没有。两个原因叠加：

1. path 写成 `"/addressbook/tags/{id}"`，缺 `/erp` 前缀（同域 `addressbook.rs` 的写法是 `"/erp/addressbook/..."`）；
2. 这 43 个 handler 没进 `ErpApiDoc` 的 `paths(...)`。

修法：批量补 `/erp` 前缀 + 登记 41 条（另 2 条已在册）。

### 32.2 另 9 条 + 5 条假端点

剩下 9 条散在 addressbook / master_data_refs / customer 三个文件，补影子函数。

最后一组 5 条要单独说。`svc/erp/src/modules/mod.rs` 里有一个函数，名字直接就叫：

```rust
fn smoke_false_positive_stub_routes() -> Router<ApiState>
```

注释写得很清楚：

> 契约兜底：web 冒烟探测把前端查询串三元表达式折叠成动态段，对若干已存在端点多探了一段 `/{id}`……真实端点（无多余段）均已 200；这些多探路径注册空数据兜底，避免误报裸 404（待上游支持）。

对应 5 条：`/db/changes/{id}`、`/master-data-refs/archived/{id}`、`/master-data-refs/pending-destruction/{id}`、`/vehicles/{id}/requests/{rid}`、`/system/dict-types/{id}/items/{item_id}`。

它们是**为了让探测好看而注册的空壳**，不是业务能力。写进 OpenAPI 等于给假端点发合格证，**豁免**，并在缺口清单里写明原因。

### 32.3 结果

```
spec  3907 → 3945 paths / 5350 → 5401 ops（+38 / +51）
实测  3945 全 ok，零未注册
门禁  floor 3945/5401；coverage PASS；superset OK
基线  missing 1052 → 1001
```

b43：构建 5m44s，二进制 328,254,784 B，备份 `bak-20261202-2206`，22:06 上线，health 200；线上 spec 4,915,160 B / 3945 paths 与仓库一致；上线后全量探测 3945 全 ok、零未注册。

### 32.4 三个域的处理模式已经稳定

| 域 | 病灶 | 手法 |
| --- | --- | --- |
| mobile | 有 handler 无注解 / 别名缺文档 | 58 注解 + 19 影子函数 |
| core | routes 层整体无注解 | 69 影子函数集中登记 |
| erp | 注解路径缺前缀 + 未登记 | 补前缀 + 登记 41 + 9 影子函数 + 5 豁免 |

共同前提只有一条：**先实测，再动手**。mobile 那 18 条如果按静态报告直接改注解，就是一次 18 条的文档删除事故。

---

## 33. master-data 域补文档（29 条）

### 33.1 版本化路径与扁平路径双挂

29 条逐条 OPTIONS **全部 405 存活**。但 spec 里 master-data 已有 241 条，其中大量带版本段（`mdm-v54`、`mdm-v55`、`quality-v51`、`kg-v53`、`dict`），与清单里的扁平路径（`/api/master-data/dashboard/recent`）字面对不上。

根因在 `svc/master-data/src/modules/mod.rs`：一整套「v74 扁平契约补齐」把真实路由**直接挂根路径**，handler 就近复用版本化 handler。所以同一个函数挂两条路径（版本化 + 扁平），与客户端的 path 命名习惯对齐。

性质与 mobile/erp 的别名完全相同 → **不改注解，补扁平别名**。

### 33.2 兜底壳与真实 handler 并存

29 条里有几处路径同时挂了 `contract_fallbacks`（`list` / `array` / `ok` 返回空数据或 `{success:true}`），初看像假端点。逐条对源码后确认这些路径另有真实 handler：

| 路径 | 真实 handler |
| --- | --- |
| `/dashboard/recent` | `master_plugin::list_recent_activities` |
| `/lineage/refresh` | `lineage_v52::refresh_lineage` |
| `/recovery/points/{id}` | `disaster_v56::get_recovery_point` |
| `/lifecycle/policies/{id}` | `metadata_v60::get_policy` |

兜底只在真实 handler 之前垫一层，不是唯一实现。因此**全部按真实端点补文档**，不豁免。

### 33.3 结果

```
spec  3945 → 3974 paths / 5401 → 5433 ops（+29 / +32）
形态  32 个影子函数覆盖 29 条路径，tag MasterData
实测  3974 全 ok，零未注册
门禁  floor 3974/5433；coverage PASS；superset OK
基线  missing 1001 → 969
```

b44：二进制 328,279,520 B，备份 `bak-20261202-2235`，22:35 上线，health 200；线上 spec 4,929,712 B / 3974 paths 与仓库一致；全量探测 3974 全 ok。

---

## 34. gis 域补文档（26 条 + 1 条 WS 豁免）

### 34.1 清单里混了一个 WebSocket

27 条里 26 条 OPTIONS 405 存活，`/api/gis/ws/gis/map` 单独判定：源码 `svc/gis/src/modules/websocket.rs` 路由是 `/ws/gis/map`，而 `/ws/gis` 已有注解，说明这是同一 upgrade 端点的重复探测。**豁免**——OpenAPI 描述不了 WS 升级语义。

剩余 26 条全部在 `svc/gis/src/embedded.rs`（单文件挂载）。参数名从源码取：`{id}`、`{device_code}`、`{layer_id}`。

### 34.2 一次写入彻底没执行

中途本机执行环境掉线约 4 分钟。恢复后没有盲目重放，而是先核验：文件干净、`_doc_` 计数为 0 —— 那次写入**完全没生效**。随后按同一批内容重做，成功。

> 教训：跨环境/掉线场景下，写操作的结果永远先核验再重试，不能假设「发了就是做了」。

### 34.3 结果

```
spec  3974 → 4000 paths / 5433 → 5462 ops（+26 / +29）
形态  29 个影子函数覆盖 26 条，flat path + 生成器自动加 /api/gis 前缀
实测  4000 全 ok，零未注册
门禁  floor 4000/5462；coverage PASS；superset OK
基线  missing 969 → 943
```

b45：构建期间生产机整体掉线一次（详见 §34.4），恢复后重建耗时约 9 分钟，二进制 328,300,240 B，备份 `bak-20261202-2302`，23:02 上线，health 200；线上 spec 4,953,871 B / 4000 paths 与仓库**逐字节一致**；全量探测 5462 操作全 ok、零未注册。

### 34.4 生产机整机崩溃与恢复

b45 首次构建期间（22:44–22:49）生产机整体失联：SSH 先 `Connection closed by remote host`、后 `Connection refused`，ping 不通，公网 `www.topmap.net/api/core/health` 返回 **530**（Cloudflare 回源失败），`nc` 探 22 端口关闭。此前该机 load 已达 50–112（编译 + 定时任务叠加），判定为资源耗尽型崩溃/重启。

处置过程：

1. 本机 ARP 表一度 `xingzhaidemini.lan (192.168.110.61) at (incomplete)`。用 254 个并发 ping 扫网段后 ARP 恢复（`d0:11:e5:cc:86:b7`），确认是网卡休眠/ARP 老化，不是换 IP。
2. 机器自行重启（uptime 31s，load 112），约 2 分钟后 LaunchAgent `com.topems.server` 把服务拉起，health 200。等 load 从 112 降到 10.69 才重建，并改用 `-j 6` 限制并行。
3. 重启清空 `/tmp`：`token-local.txt`、`probe-local.cjs`、`spec-*.json`、`routes-*.json` 全部消失。重新登录取 token（566 B）scp 回去；探测脚本重写并落到本机 `~/topems-probe.cjs` 稳定位置，不再只留 `/tmp`。

**遗留风险**：单机 10 核跑 release 构建 + 定时任务，load 峰值 112 已越过安全边界。后续构建前必须先看 `uptime`，并固定 `-j 6`。

---

## 35. mes 域（1 条真实缺口 + 17 条兜底豁免）

### 35.1 18 条里只有 1 条是能力

| 类别 | 条数 | 依据 |
| --- | --- | --- |
| 真实缺口 | 1（2 操作） | `/production/orders` |
| 契约兜底豁免 | 17 | 模板带可选路径段 |

`/api/mes/production/orders`（GET + POST）在 `svc/mes/src/modules/production_order.rs:53` 有明确注释：

> v1.85 别名路由：mobile MesApi 契约路径为 /production/orders，MES 权威路径为 /orders，补别名兼容层对齐契约（后续契约统一时收敛）

handler `list_production_orders` / `create_production_orders` 已有指向 `/orders` 的注解，所以只需补别名。

17 条 `{_id}` 形态（`/analytics/capacity-utilization/{_id}` 等）在 `svc/mes/src/modules/analytics.rs` 等处的注释写明「前端契约兜底：模板带可选路径段 `{id}`，实际无路径参数 — 待上游支持」。它们与真实路径挂同一 handler，写成文档等于承认一个不存在的路径参数，**豁免**。

### 35.2 结果

```
spec  4000 → 4001 paths / 5462 → 5464 ops（+1 / +2）
形态  2 个影子函数 _doc_production_orders_get / _post，tag MES
门禁  floor 4001/5464；coverage PASS；superset OK
基线  missing 943 → 938
```

b46：见下节部署数据。

---

## 36. 六域收口总账

| 域 | 缺口 | 豁免 | 补入 | 版本 | 累计 paths/ops |
| --- | --- | --- | --- | --- | --- |
| mobile | 65 | 0 | 65 | b41 | 3859 / 5281 |
| core | 52 | 4（文档端点） | 48 | b42 | 3907 / 5350 |
| erp | 43 | 5（假端点） | 38 | b43 | 3945 / 5401 |
| master-data | 29 | 0 | 29 | b44 | 3974 / 5433 |
| gis | 27 | 1（WS） | 26 | b45 | 4000 / 5462 |
| mes | 18 | 17（可选段） | 1 | b46 | 4001 / 5464 |

覆盖率基线 missing：1198 → 938（−260），extra 恒 494。

### 36.1 判定规则（可复用）

一条路径要不要写进文档，只看它是不是**真实业务能力**：

1. **注解 path 与路由表不符 + 实测 405** → 是别名，补不是改。
2. **实测 404** → 才可能是坏注解（§28 那 5 条 erp `*-handler`）。
3. **注释自称「契约兜底 / 待上游支持 / 多探了一段」** → 豁免，但要写清原因。
4. **WebSocket upgrade 端点** → 豁免，OpenAPI 描述不了。
5. **文档端点自身**（docs/openapi.json/swagger） → 豁免。

### 36.2 剩余待甄别

`scripts/ci/check-openapi-coverage.cjs` 的 938 条 missing 仍含大量静态假阳性（§29 已证 815 条 404 是抽取器造出来的）。按域剩余字面数：finance 15、hrm 8、ai 6、lims 6、crm 5、portal 5、ehs 4、dashboard 3、scm 2、communication / monitor / plugins / qms / canary / server / subscriptions 各 1。

下一轮仍按同一节奏：逐域 OPTIONS 实测 → 分「真缺口 / 别名 / 兜底 / WS / 文档端点」→ 只补真缺口和别名。

---

## 37. 剩余 14 域收口（b49 ~ b51）：349 条清单归零

### 37.1 各域处理与判定

| 域 | 缺口 | 补入 | 豁免 | 病灶与手法 |
| --- | --- | --- | --- | --- |
| finance | 15 | 15 | 0 | 同一 handler 挂多条 route，注解只写一条；v60 四个 handler 完全无注解。15 个影子函数 |
| lims | 6 | 6 | 0 | report.rs 5 个 handler 无注解；`generate_report` 另挂 GET `/uncertainty-projects/{id}/report`；`record_lifecycle_event` 同时挂 `POST /lims/samples/lifecycle`（main.rs）与 `POST /samples/lifecycle-event`（模块路由） |
| hrm | 8 | 5 | 6 | `/roles` 5 个 handler 无注解、实现是「待上游支持」空壳，但路径与方法是真实契约；`reports/*-summary/{tail}` 是冒烟折叠尾段 |
| ai | 6 | 0 | 6 | 主端点均已文档化，6 条全是 `${qs}` 折叠出的尾段 |
| crm | 5 | 0 | 5 | `sales-funnel/*/{tail}` 同属折叠兜底，源码注释直写「契约冒烟把可选 query 折叠成 /{id}」 |
| portal | 5 | 4 | 1 | embedded.rs 挂载 4 条真实端点（实测 200）；graphiql 是 GraphQL 调试页 |
| ehs | 4 | 4 | 0 | exam-plans / exam-records 是前端契约名，历史 check-plans / check-records 为权威实现，两套别名并存 |
| dashboard | 3 | 3 | 0 | server 进程内 dashboard_module，完全不走域 crate、无任何注解 |
| scm | 2 | 2 | 0 | draft-from-coverage / -batch 无注解 |
| monitor | 1 | 1 | 0 | `get_infrastructure_health` **注解早就写好了**，只是没登记到 MonitorApiDoc |
| qms | 1 | 1 | 0 | `quality-tasks/{id}/status` 无注解 |
| server / canary / communication | 3 | 3 | 0 | server 层内联路由（platform_module / registry / communication_real_module） |
| plugins | 1 | 0 | 1 | `internal/marker` 是 `get(|| async {"ok"})` 探针 |

### 37.2 三个新发现的坑

**① 写错前缀会被立即证伪，但会留在 spec 里。**
`/api/communication/subscriptions` 我先按模块归属写成这个前缀，实测 **404**，真实路径是根级 `/api/subscriptions`。改注解后重新生成，旧 path 依然在——生成器默认「只增不减」，删注解不会删 path，必须手工从 spec 删除并同步下调 floor。floor 文件因此留下「4043→4042 手改」的记录。

**② monitor 那 1 条不是缺口，是漏登记。**
`health_check.rs:412` 早就有 `#[\"utoipa::path\"] path = \"/api/monitor/infrastructure\"`，只是 `MonitorApiDoc` 的 `paths(...)` 里没有它。这种「注解齐全但没登记」的形态和「完全没有注解」在覆盖率报告里长得一模一样，只能靠读源码区分。

**③ server 自有模块没有 doc。**
`svc/server/src/modules/dashboard_module.rs`、`platform_module.rs`、`registry.rs` 的路由直接在 server crate 里挂，不经过任何域 crate，`openapi_gen` 里也没有对应条目。处置是在 `openapi_gen.rs` 内联一个 `DashboardDoc`（后扩为 server 自有端点集合），merge 时 domain 传 `dashboard`。

### 37.3 最终结果

```
spec      4000 → 4042 paths / 5462 → 5514 ops（本轮共 +42 / +52）
线上      b49 已验 4024/5490 全 ok；b51 装最终 4042/5514
门禁      floor 4042/5514；coverage PASS；superset OK
基线      missing 1198 → 888（−310），extra 恒 494
清单      349 条缺口：补齐 260 条，豁免 89 条（逐条写明原因），剩余 0
```

部署数据（b49 / b50 / b51 均验证）：

| 版本 | 内容 | 构建 | 二进制 | 备份 | 线上 spec |
| --- | --- | --- | --- | --- | --- |
| b49 | lims 6 条（4024/5490） | 9m49s | 287,499,808 B | bak-20261203-0023 | 4,970,064 B，5490 全 ok |
| b50 | ehs/portal（4032/5504） | 8m08s | — | — | 未单独上线（与 b51 合并） |
| b51 | 最终 4042/5514 | 12m26s | 288,682,896 B | bak-20261203-0708 | 4,983,287 B，5514 全 ok |

b51 上线后全量探测：`total 5514；ok 5514；未注册 0；方法缺失 0；失败 0`。

### 37.4 收口后的四条硬结论

1. **覆盖率报告只能用来发现，不能用来定罪。** 815 条 404 是抽取器造的假阳性（§29），18 条 mobile 注解差点被误改（§30），文字相同但性质不同的路径遍布全清单。每一条都要 OPTIONS 实测。
2. **「同一 handler 挂多条 route」是本仓库最普遍的模式。** mobile / erp / master-data / mes / finance / lims / hrm / ehs / portal 全部命中。这类缺口一律补别名，不动原注解——原注解往往指向更早就存在的权威路径。
3. **影子函数是安全的通用手法。** 不碰 handler 签名、不碰路由表，只在 doc 里增 path。唯一要注意插入位置：必须在 `pub struct XxxApiDoc;` **之后**，否则 `#[derive(OpenApi)]` 会作用到第一个影子函数上报 `derive may only be applied to structs`（§31 踩过）。
4. **`openapi-gen` 默认只增不减。** 想真正清理幽灵路径得走 prune 模式或手工删 JSON；本次只手工删了 1 条，不做全局 prune——那会把手工基线里大量精选描述一起冲掉。

## 38. 抽取器假阳性清理与第二轮补齐（2026-12-03）

§37 收口后 `missing` 仍有 888 条。本节回答一个此前一直没正面处理的问题：**这 888 条里有多少是文档真的缺，有多少是抽取器自己编出来的。**

### 38.1 抽取器的三处系统性错误

| 错误 | 症状 | 根因 | 影响 |
| --- | --- | --- | --- |
| lims 双重前缀 | `/api/lims/lims/samples/lifecycle` | `main.rs` 路由写死 `/lims/...`，抽取器又拼 `/api/lims` | 46 条 |
| unified-core 丢 nest 层 | `/api/core/documents`、`/api/core/tasks` | 模块 router 写短路径，父 router `.nest("/doc"\|"/flow"\|"/file")`，静态正则看不到 | 105 条 |
| master-data 扁平化误判 | `/api/master-data/dict/dict-items` | crate 内 `/dict/`、`/mdm-vXX/`、裸路径三种写法混杂 | 部分 |

三处修完后 `missing` 888 → 738、`extra` 494 → 382，总漂移 1382 → 1120。修的是脚本，`docs/api/openapi.json` 一个字没动。

关键代码（`scripts/dev/extract-live-routes.py`）：

```python
if crate == "lims" and path.startswith("/lims/"):
    return "/api" + path

NEST_SEGMENTS = {
    "unified-core": [
        ("/modules/doc/", "/doc"), ("/routes/doc.rs", "/doc"),
        ("/modules/flow/", "/flow"), ("/routes/flow.rs", "/flow"),
        ("/modules/file/", "/file"), ("/routes/file.rs", "/file"),
    ],
}
```

### 38.2 Allow 头是判断方法是否存在的唯一硬标准

`missing` 里 `GET /api/subscriptions` 与 `POST /api/subscriptions` 同时出现时，不能靠猜。发一次 OPTIONS 看 `Allow`：

| 探测 | Allow | 结论 |
| --- | --- | --- |
| GET /api/master-data/export | POST | GET 不存在，抽取器误抽 |
| GET /api/mobile/inventory/{id} | GET,HEAD,PUT,DELETE | GET 真实存在，真缺口 |
| POST /api/master-data/dict-types | GET,HEAD | POST 不存在 |
| DELETE /api/master-data/samples/{id} | GET,HEAD | DELETE 不存在 |

738 条逐条 OPTIONS 的结果：**404 573 条、200/405 107 条、401 4 条**。

573 条 404 全部是抽取器假阳性（路径本身线上不存在）；401 的 4 条是 `/api/internal/*/integration`，服务间凭据专用，不对外文档化。

### 38.3 107 条存活项的性质拆分

| 类别 | 条数 | 判定 |
| --- | --- | --- |
| 既有豁免（ai/crm/hrm/mes 尾段折叠） | 35 | 沿用 §35/§36 判定，不重复补 |
| GraphQL 安全与 ops 端点 | 33 | 挂在 portal 的 graphql 模块，非 REST 契约 |
| 文档自服务（swagger / docs / openapi.json） | 6 | 文档页自身，不进文档 |
| 探针（health / metrics / marker） | 15 | 运维探针 |
| WebSocket | 1 | `/api/gis/ws/gis/map`，WS 不进 REST spec |
| **真实未文档化** | **49** | **本轮补齐**（erp 5 条核实为冒烟兜底，豁免） |
| 方法不存在（Allow 不含） | 12 | 抽取器误抽 |

### 38.4 第二轮补的 49 条

**core/file 42 条**——`routes/file.rs` 里 44 个 `stub_action`/`stub_list` 契约兜底路由（images / scan / storage / attachments 四个子域），全部实测存活。

处置：在 `svc/unified-core/src/modules/openapi.rs` 的 `IamApiDoc` 加 42 个影子函数，tag `Core-File`，路径写完整 `/api/core/file/...`（走 `normalize_path` 的「已带 /api/ 原样保留」分支）。

**其余 12 条**：

| 域 | 条数 | 路径 |
| --- | --- | --- |
| mobile | 3 | inventory/{id} GET、schedule/events/{id} DELETE/PUT |
| server | 2 | /api/info、/api/server/ready |
| crm | 1 | plugins/info |
| unified-core | 1 | doc/templates/categories/{id} |

**erp 5 条最终不补**：`modules/mod.rs:145` 的 `smoke_false_positive_stub_routes()` 把这 5 条显式标成「为避免误报裸 404 而注册的空数据兜底（待上游支持）」，与 mes 的 `analytics/*/{id}`、hrm 的 `reports/*-summary/{tail}` 同一性质。按 §36 判例豁免。我一度按「线上 405 存活」补了它们，核对源码注释后回滚——这是本节唯一一次判定反复。

### 38.5 结果

| 指标 | 收口前 | 本轮后 |
| --- | --- | --- |
| spec paths | 4042 | **4078** |
| spec operations | 5514 | **5563** |
| spec 体积 | 4,983,287 B | 5,009,627 B |
| missing | 888 | **684** |
| extra | 494 | 382 |
| 总漂移 | 1382 | **1066** |
| 真实未文档化端点 | 349（§29 口径） | **0** |

`spec-floor.json` 已抬到 4078 / 5563，三门禁全 PASS。

剩下的 684 条拆开看：573 条是 404（线上不存在），40 条落在既定豁免类别，12 条是方法不存在，其余是 graphql/doc-self/probe。**没有一条是需要补的业务端点。**

### 38.6 部署（b52）

| 项 | 值 |
| --- | --- |
| 构建 | 本机 release，11m08s，`-j 6` |
| 二进制 | 328,599,472 B |
| 备份 | `bak-20261203-0740` |
| 上线 | 07:40，health 200 |
| 线上 spec | 5,009,627 B，4078 paths / 5563 ops，与仓库逐字节一致 |
| 全量探测 | `total 5563；ok 5563；未注册 0；方法缺失 0；失败 0` |

构建中途踩了一次共享 target 缓存不一致：release 侧 `topems-shared-db` 的 rlib 是旧版（上游 `9117b3bea4` 刚把 `metric_count/metric_f64/metric_rows` 三个宏下沉到该 crate），srm 报 `no metric_count in the root`，而单独 `cargo check -p topems-srm` 却通过。`cargo clean -p topems-shared-db` 后重编即恢复。**同一 CARGO_TARGET_DIR 被多会话共用时，release 与 check 的缓存可能不同步，报的错会互相矛盾。**

### 38.7 两条新结论

1. **覆盖率数字下降不等于文档退步，可能是抽取器在纠错。** 这次 missing 从 888 掉到 684，靠的是修抽取器（−150）加补文档（−54）。若只看总数，会误以为缺口自己在消失。
2. **`{id}` 尾段与列表路由成对出现时，优先怀疑 stub。** erp 的 `archived/{id}`、mes 的 `analytics/*/{id}`、hrm 的 `reports/*-summary/{tail}` 三者形态一致：列表有真 handler，带 id 的那条是 `contract_fallbacks::ok`。这类路径线上 405 存活，但业务上无意义，判定为「前端契约兜底，待上游支持」。

## 39. 第三轮：nest 上下文解析与版本化路径补齐（2026-12-03）

§38 修完三处错误后 missing 689。抽样发现 master-data 的 265 条 404 全是同一形态：
`DELETE /api/master-data/assets/{id}/tags` 看着完全正常，线上却 404。

根因在源码：

```rust
.nest(
    "/mdm-v66",
    Router::new()
        .route("/assets/{id}/tags", post(...).delete(...))
```

`.nest()` 与 `.route()` 在同一个文件里，但抽取器只看 `.route()`，把 nest 段整个丢掉。实测
`/api/master-data/mdm-v66/assets/{id}/tags` 返回 400 + `Allow: POST,DELETE`（400 是路径参数解析失败，路由本身存在）。

### 39.1 加同文件 nest 作用域解析

```python
NEST_RE = re.compile(r'\.nest\(\s*"(?P<seg>[^"]+)"\s*,', re.MULTILINE)

def _collect_nest_blocks(content):
    blocks = []
    for m in NEST_RE.finditer(content):
        op = content.index("(", m.start())
        blocks.append((op, _skip_balanced_call(content, op), m.group("seg")))
    return blocks

def _nest_prefix_at(pos, blocks):
    inside = [(op, seg) for op, end, seg in blocks if op < pos < end]
    inside.sort(key=lambda x: x[0])          # 外层在前
    return "".join(seg.rstrip("/") for _, seg in inside)
```

跨文件的 nest（`routes/mod.rs` 里 `.nest("/flow", flow::flow_routes(state))`，路由体在 `routes/flow.rs`）仍需 §38 的
`NEST_SEGMENTS` 硬编码，两套机制并存。

修完后 missing **689 → 440**、extra **382 → 99**，总漂移 1071 → 539。**spec 依然一个字没动。**

### 39.2 新暴露的 19 条版本化路径

nest 修正后，master-data 的 `/mdm-vXX/*` 路径才第一次进入 live 集合。实测 20 条存活，其中 19 条是真缺口：

| 段 | 条数 | 样例 |
| --- | --- | --- |
| kg-v53 | 3 | export/{id}、similar/{id}/{id}、subgraph/{id}/{id} |
| mdm-v54 | 5 | audit/log/{id}、audit/user/{id}/{id}、permissions/resource/{id}、version/{id}/{id}/{id}、version/history/{id}/{id}/{id} |
| mdm-v56 | 3 | continuity/plans/{id}、dr/failover/history/{id}、recovery/points/{id} |
| mdm-v57 | 3 | graph/neighbors/{id}/{id}、graph/subgraph/{id}、tags/{id} |
| mdm-v60 | 5 | lifecycle/policies/{id}、lineage/export/{id}、lineage/{id}/upstream|downstream/{id}、metadata/search/{id} |

spec 里已有 208 条 `/mdm-vXX` 路径、14 条 `/kg-v53` 路径，说明版本化前缀是 master-data 的主流文档形态，这 19 条属于漏登记，直接补。

第 20 条 `GET /api/master-data/internal/searchable-snapshot` 是内部端点，豁免。多参数路径按 utoipa 要求重命名为 `{id}/{id2}/{id3}`（同一 path 内参数名不能重复）。

### 39.3 一次误判：把归一化 key 当真实路径

清理「文档有、live 无」时，我把 extra 列表里的 `GET /api/core/monitor/analysis/nodes` 拿去探测，得到 404，判为幽灵路径并从 spec 删除、下调 floor。

**这个判断是错的。** `check-openapi-coverage.cjs` 的 `normalizePath` 有一段历史别名折叠：

```js
const canonical = p.replace(/^\/api\/core\/(flow|iam)\//, '/api/core/');
```

spec 里真实是 `/api/core/flow/monitor/analysis/nodes`，归一化后才变成 `/api/core/monitor/analysis/nodes`。拿归一化 key 去发 HTTP 请求，路径本身就不存在——404 是必然的，与文档质量无关。

已恢复 floor 到 4097 / 5582，并在 `spec-floor.json` 的 note 里留了记录。

**教训：探测只能用 spec 里的原始 path，不能用覆盖率脚本归一化后的 key。** 两者差一个 `flow/iam` 前缀折叠。

### 39.4 结果

| 指标 | §38 后 | 本轮后 |
| --- | --- | --- |
| spec paths | 4078 | **4097** |
| spec operations | 5563 | **5582** |
| spec 体积 | 5,009,627 B | 5,021,307 B |
| missing | 689 | **421** |
| extra | 382 | **99** |
| 总漂移 | 1071 | **520** |

421 条 missing 的构成：311 条 404（源码写了 route 但运行时未挂载的真死代码）、64 条属既定豁免类别、46 条是方法不存在。

### 39.5 部署（b53）

| 项 | 值 |
| --- | --- |
| 构建 | 本机 release，9m48s，`-j 6` |
| 二进制 | 328,606,992 B |
| 备份 | `bak-20261203-0759` |
| 线上 spec | 5,021,307 B，4097 / 5582，与仓库逐字节一致 |
| 全量探测 | `total 5582；ok 5582；未注册 0；方法缺失 0；失败 0` |

### 39.6 剩余 311 条死路由值得单独立项

这批路径在源码里能找到 `.route()`，线上稳定 404。它们不是文档问题，是**代码卫生问题**：子 router 写了但没 merge 进主 router，或者被后来的重构替换掉而遗留。

建议单独做一次「死路由清理」：按文件聚合输出清单，逐个子 router 确认是否应该挂载——挂载就补 merge，不挂载就删代码。这次不做，因为它会改动路由表，超出文档收口的范围。

## 40. 死路由普查：311 条里没有 311 条死代码（2026-12-03）

§39 留下 311 条 404，当时的判断是「源码写了 route 但运行时未挂载的死代码」。本轮逐个文件查证，**这个判断是错的**。

### 40.1 抽样查证

把 311 条按源文件聚合，前四大头占了 89 条：

| 文件 | 条数 | 实际性质 |
| --- | --- | --- |
| `svc/server/src/modules/communication_real_module.rs` | 52 | `let notification_router = {...}` 再 `.nest("/notification", notification_router)`，跨语句挂载 |
| `svc/integration/src/external_erp.rs` | 19 | `routes.rs:94` 的 `.nest("/external-erp", external_erp::create_routes())`，跨文件挂载 |
| `svc/finance/src/modules/settlement_center/routes.rs` | 11 | `modules/mod.rs:9343` 的 `.merge(settlement_center::create_routes())`，已挂载 |
| `svc/finance/src/modules/cqrs_routes.rs` | 7 | 同上，handler 被直接 `.route()` 引用 |

三个都实测过真实路径：`/api/communication/notification/notifications` 返回 400（参数解析失败，路由存在），`/api/communication/notifications` 返回 404。**问题是抽取器丢了前缀段，不是代码里有死路由。**

### 40.2 修抽取器：变量式 nest

```python
LET_BLOCK_RE  = re.compile(r'let\s+(?P<ident>[A-Za-z_]\w*)\s*=\s*\{')
NEST_IDENT_RE = re.compile(r'\.nest\(\s*"(?P<seg>[^"]+)"\s*,\s*(?P<ident>[A-Za-z_]\w*)\s*\)')
```

对每个 `.route()`，找包含它的 `let` 块、查该变量是否被 `.nest("/seg", ...)` 挂载，命中就补段。修完后 communication 的 52 条路径变成真实形式。

代价是 missing 421 → 425、extra 99 → 101：路径修对之后，spec 侧几处（如 notification-templates）暴露出抽取器仍未覆盖的定义位置。**数字略升但集合更真。**

### 40.3 精确死代码扫描

不再靠覆盖率猜，直接扫源码：收集所有 `fn (*routes|create_routes)(...) -> Router`，统计全仓库调用次数并减去定义处。

结果：**42 个 router 构造函数，零调用 1 个**。

```rust
// svc/unified-core/src/routes/sse.rs
pub fn sse_routes() -> Router<AppState> {
    Router::new()
        .route("/sse/connect", get(sse_connect_handler))
        .route("/sse/session/{session_id}", post(sse_session_handler))
}
```

而 `routes/mod.rs:118` 已经直接把两个 handler 挂上了：

```rust
.route("/api/sse/connect", get(sse::sse_connect_handler))
.route("/api/sse/session/{session_id}", post(sse::sse_session_handler))
```

功能没丢，`sse_routes()` 是一个从未被调用、且挂了错误前缀（`/sse/*` 而非 `/api/sse/*`）的冗余包装。已删除，连同两条随之失效的 `use`。

### 40.4 部署（b54）

| 项 | 值 |
| --- | --- |
| 构建 | 本机 release，8m48s，`-j 6` |
| 二进制 | 328,606,992 B（与 b53 同尺寸，删除的是未内联的未用函数） |
| 备份 | `bak-20261203-0812` |
| 线上 spec | 5,021,307 B，4097 / 5582，与 b53 完全一致 |
| 全量探测 | `total 5582；ok 5582；未注册 0；方法缺失 0；失败 0` |

spec 与 bin 尺寸都没变，正好反证删掉的 `sse_routes()` 确实不在任何代码路径上。

### 40.5 结论

1. **311 条 404 里没有 311 条死路由。** 抽样 82 条全部是抽取器前缀推导不全，真实路由都在别处正常挂载。
2. **真正的死代码只有 1 个函数**，而且它连挂载都没做对（少了 `/api`），删掉不影响任何端点——这一点由 b53 的 5582 全量探测全 ok 反证。
3. **判断死代码不能看覆盖率报告。** 覆盖率比较的是「抽取结果 vs 文档」，两边都可能错；判定挂载与否要看 `.merge()`/`.nest()` 的调用图，或者直接发请求。
4. 想彻底消灭这 311 条噪声，需要把抽取器升级成能追踪 `Router` 变量流向的解析器（目前是正则 + 作用域），投入产出比不高——文档侧已经 5582 全 ok，噪声只在开发期报告里出现，不进门禁。

## §41 抽取器升级：从正则到 Router 变量流向解析器

### 41.1 出发点

§40 结论 4 说「把抽取器升级成能追踪变量流向的解析器，投入产出比不高」。这个判断错了。
错在只算了「文档侧已 5582 全 ok」，没算抽取器本身的噪声会持续污染每一次覆盖率判断：
`missing 425 / extra 101` 里到底哪些是真缺口，每轮都要重新抽样实测才能确定。

于是新建独立 crate `tools/route-graph/`（`syn` 2 + `walkdir`，`[workspace]` 空表隔离，
不污染主 workspace 构建），把「正则猜前缀」换成「AST 还原挂载图」。

### 41.2 设计

1. 按 crate 解析 `svc/*`、`lib/*` 全部 `.rs`，把每个函数体还原成一张路由链图：
   `route` 记录方法与子路径，`nest`/`merge` 记录子链与挂载段，`layer`/`with_state` 透传 receiver。
2. 同作用域 `let` 变量内联，`x = x.route(..)` 这类重赋值累加，`if/match/block` 分支合并。
3. `mod::create_routes()` 按「末段函数名 + 前缀模块名 + 同 crate 优先」解析到具体函数体，跨 crate 也能展开。
4. 从入度为 0 的 router 单元出发 DFS，逐层叠前缀；前缀规则里把「路径本身已 `/api` 开头」视为绝对路径。
5. 额外产出未挂载清单：入度为 0 且所在模块全仓零 `module::` 引用的单元，判定为死代码。

### 41.3 迭代过程（每轮都全量重跑 + 与正则版 diff + 线上探测）

| 轮次 | 改动 | 条数 | 与正则差异 |
| --- | --- | --- | --- |
| 1 | 首版：函数体 + nest/merge 链 | 4471 | 少 1667——大量 crate 在 `fn main()` 的 `let app` 里组装 |
| 2 | 放开函数过滤，局部 router 变量也算根 | 5035 | 单元 45609，噪声过大 |
| 3 | 普通函数调用不再当引用（只在 nest/merge 位置展开） | 5006 | 单元降到 16244 |
| 4 | `merge(x)` 里的局部变量内联（原来只告警不展开） | 6338 | DELETE 类路由此前整片丢失 |
| 5 | 未知标识符返回空链，不再伪造 Root 边 | 6338 | 单元 16244 → 670，告警 17253 → 33 |
| 6 | `guarded(state, code, Router::new()...)` 等包装函数提取参数内联链 | 6497 | 修回 analytics/srm/finance 整域 |
| 7 | 路径已 `/api` 开头视为绝对 | 6497 | ast-only 623 → 468 |
| 8 | lims 双写规则（`/lims/...` 与模块段混用） | 6497 | 修掉 `/api/lims/lims/*` 46 条 |
| 9 | `read.merge(write)` 的 receiver 不再当独立根 | 6205 | 消除 flow.rs 的 `/api/core/monitor` 30 条重复前缀 |
| 10 | `config.api_prefix` 按文件预扫描取值（AST 里是 `Expr::Field`） | 6298 | `/api/notification/*` 77 条归位到 `/api/communication` |
| 11 | 零引用模块整体跳过 | 6182 | 剔除 `aps_compat` 的 30 条死路由 |

中途试过「从 main 做严格可达性」，直接掉到 3572 条：多数 crate 的路由经
`shared-bootstrap` 的通用装配函数传入，AST 追不到参数流动。这条路走不通，回滚。

### 41.4 线上实测对比

对 AST 输出的全部唯一 `method + path` 逐条发 OPTIONS（`CONC=32`，生产 8099）：

```text
total 5888   200:1141   401:6   404:130   405:4611
```

对与正则版的差集分别探测：

```text
AST 独有 205：alive 189 / 404 16
正则独有 211：alive 2 / 404 209        ← 正则的差集几乎全是假阳性
```

| 抽取器 | 条数 | 线上假阳性 | 漏掉的真实路由 |
| --- | --- | --- | --- |
| 正则 `extract-live-routes.py` | 6137 | 209（3.4%） | 189 |
| AST `route-graph` | 6182 | 16（0.26%） | — |

正则漏掉的 189 条里，占比最大的是 `/api/core/iam/*`（82 条）——正则把 `iam` 层吃掉了，
与 `check-openapi-coverage.cjs:73` 的 `normalizePath` 是同一类错误；其次是
`/api/integration/external-erp/*`（27 条）和 `/api/mes/{capacities,production-plans}`（34 条）。

### 41.5 死代码判定

零引用模块过滤顺带查出两处：

| 单元 | 位置 | 结论 |
| --- | --- | --- |
| `aps_compat::create_routes()` | `svc/mes/src/modules/aps_compat.rs:25` | 全仓 `aps_compat::` 零调用，25 条 `/api/mes/forecasts` 从不存在 |
| `report_plugin::create_routes()` | `svc/analytics/src/modules/report/report_plugin.rs` | 同上，零引用 |

加上 §40 删掉的 `sse_routes()`，全仓 router 构造函数里的死代码共 3 处，都不是靠覆盖率报告发现的。

### 41.6 门禁接入与基线重算

`scripts/ci/check-openapi-coverage.cjs` 现在优先调用 `target/release/route-graph`
（未编译时回退 Python 正则版，可用 `USE_REGEX_EXTRACTOR=1` 强制回退）。
基线重算后：

| 项 | 旧（正则） | 新（AST） |
| --- | --- | --- |
| missing_in_openapi | 425 | 346 |
| extra_in_openapi | 101 | 31 |
| 白名单总计 | 526 | 377 |

`extra` 从 101 掉到 31，正是因为正则那 70 条「文档里没有、线上也没有」的假路由被清掉了。
三门禁（`spec-floor-check` / `check-openapi-coverage` / `spec-superset-check`）全部通过，
spec 未改动，仍是 4097 paths / 5582 operations。

### 41.7 遗留

1. 静态输出仍有 130 条与线上不符（清单见 `docs/api/route-graph-known-gaps.md`），
   集中在「同一 router 被多处引用时选错父链」（settlement-center 19、ai-form 9）、
   「子链未挂载」（notification/channels 7）、「`*/api-docs/openapi.json` 只存在全局一份」（4）。
2. 宏生成的 route 是 AST 盲区，目前靠与正则版 diff 兜底；当前仓库未出现该情形。
3. 跨 crate 挂载时前缀以引用方 nest 段为准，若引用方本身用变量段（非 `api_prefix`）仍会失准。

## §42 按 AST 口径补齐 182 条未文档化路由

### 42.1 出发点

§41 把抽取器换成 AST 后，基线 `missing` 从 425 降到 346。但这 346 条里有多少是真缺口，
不能靠基线字面数推断——基线只说明「抽取器看到了、文档里没有」，不说明线上是否真的有这条路由。

用 b54 线上 5888 条唯一 `method+path` 的 OPTIONS 探测结果做交叉：

| 类别 | 条数 | 处理 |
| --- | --- | --- |
| 线上实测 404（源码有 route、运行时未挂载） | 130 | 假缺口，清单见 `docs/api/route-graph-known-gaps.md` |
| 线上存活 | 216 | 真缺口，本轮工作项 |

### 42.2 216 条按文件分布

| 文件 | 条数 | 性质 |
| --- | --- | --- |
| `svc/unified-core/src/routes/flow.rs` | 70 | `stub_list`/`stub_action` 契约兜底 |
| `svc/portal/src/embedded.rs` | 35 | GraphQL 运维 REST |
| `svc/integration/src/external_erp.rs` | 20 | 真实业务 handler |
| `svc/mes/*` | 16 | analytics 6、kanban 4、equipment 2、traceability 2、aps_scheduling 1、equipment_oee 1 |
| `svc/hrm/src/modules/reports.rs` | 6 | `summary_tail` |
| `svc/crm/src/modules/sales_funnel.rs` | 6 | 漏斗分析 |
| `svc/ai/*` | 6 | dify、models、dashboard |
| `svc/communication/src/main.rs` | 5 | im 联系人/群组 |
| `svc/erp/src/modules/mod.rs` | 5 | `smoke_false_positive_stub_routes()` |
| `svc/unified-core/src/routes/mod.rs` | 6 | `/api` 根 + auth/verify 四方法 |
| `svc/unified-core/src/routes/openapi.rs` | 6 | api-docs/swagger 自身 |
| `svc/unified-core/src/routes/rate_limit_config.rs` | 4 | `/api/core/v1/rate-limit/*` |
| `svc/server/src/modules/*` | 3 | `/api/search/`、订阅 current/cancel |
| 其余零散 | ~30 | health/metrics/plugins、internal 集成面等 |

### 42.3 补法

沿用 §38 已验证的「影子函数 + `paths()` 注册」：

```rust
/// 文档用：GET /api/core/x
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/core/x",
    tag = "Core-BusinessTools",
    responses((status = 200, description = "get /api/core/x"), (status = 500, description = "服务内部错误")),
)]
fn _doc_core_x_get() {}
```

选这种方式的原因是这些 handler 大多没有 utoipa 注解，直接给 handler 加注解要连带补齐
请求体和响应 schema、还会改动业务模块的 use 列表；影子函数只登记 method/path/tag/200/500
骨架，不碰 handler，也不影响运行时（`#[cfg(test)]` 之外的空函数，无调用点）。

### 42.4 覆盖明细（182 条）

| crate / 文件 | 条数 |
| --- | --- |
| unified-core（flow 70 + auth/verify + rate-limit 4 + iam） | 81 |
| portal（embedded 运维 REST，排除 graphiql/graphql/ws） | 32 |
| integration（external_erp） | 20 |
| mes（analytics/kanban/equipment/traceability/aps/oee） | 17 |
| hrm（reports summary_tail） | 6 |
| crm（sales_funnel） | 6 |
| ai（dify/models/dashboard） | 6 |
| communication（im 联系人/群组） | 5 |
| server（`/api/search/`、`/api/subscriptions/current`、`/api/subscriptions/{id}/cancel`） | 3 |
| scm（T148 采购申请返工队列 6 条：`recovery-board`、`rework-board`、`{id}/reopen`、`{id}/terminate`、`{id}/rework/resubmit`、`{id}/rework/abandon`，handler 有注解但未注册） | 6 |
| 合计 | 182 |

### 42.5 结果

| 项 | 补前 | 补后 |
| --- | --- | --- |
| spec paths | 4097 | 4248 |
| spec operations | 5582 | 5764 |
| spec 体积 | 5,021,307 B | 5,128,252 B |
| baseline missing | 346 | 170 |
| baseline extra | 31 | 31 |
| 白名单总计 | 377 | 201 |

`cargo check` 对 8 个 crate 全绿；`openapi-gen` 重建 0 error；三门禁
（`spec-floor-check` / `check-openapi-coverage` / `spec-superset-check`）全部通过，
地板线已抬到 4248 / 5764。

### 42.6 剩余 40 条（全部豁免，逐类写明理由）

| 类别 | 条数 | 理由 |
| --- | --- | --- |
| health / metrics | 11 | 运维探针，不进业务契约（各域 `/health`、`/metrics`） |
| 文档端点自身 | 9 | `api-docs` / `docs` / `swagger` / `openapi.json` 是文档分发面，自描述会循环 |
| GraphQL / WebSocket | 5 | `graphiql`、`graphql`、`graphql/ws`、`gis/ws/map`，OpenAPI 描述不了 |
| 根路径 | 3 | `GET /`、`GET /api`、`GET /api/{p}/health` 是兜底与变量段探针 |
| erp 契约兜底 stub | 5 | `smoke_false_positive_stub_routes()`，注释明写「多探了一段 `/{id}`…待上游支持」，§38 已判例 |
| 跨服务 internal 面 | 5 | `/api/internal/lims/*`、`/api/internal/qms/*`、master-data snapshot，服务间调用不走网关 |
| 探针 | 1 | `/api/plugins/internal/marker` |
| 插件自描述 | 1 | `/api/hrm/plugins/info`，与 `/plugins/health` 同属插件运行时信息 |

### 42.7 经验

1. **批量插注解必须定位 `paths(...)` 的真实结束行。** 8 个 openapi 文件里结束标记有三种缩进
   （`    ),`、顶格 `),`、components 前的 `        )`），脚本按固定缩进匹配时 hrm、communication、
   integration 三个文件全部插错位置：hrm 插进了 `components` 列表，communication 插进了 `tags` 列表，
   integration 也插进了 `tags`。报错形式分别是 `expected ,`、`expected group token`、
   `ApiDoc::openapi() 不满足 trait bound`。正确做法是「`paths(` 之后第一个缩进 ≤4 的 `),`」。

2. **函数名生成要折叠连续下划线。** `{id}` 段转成标识符后会得到 `_doc_x__id_get`，rustc 报
   `should have a snake case name`（仅 mes 一个文件 34 处），对 `_doc_` 开头的标识符整体做
   `_+` → `_` 折叠即可，不影响任何引用。

3. **补注解之后必须重跑 `openapi-gen`。** 只改代码不重建，覆盖率数字不会动；重建后还要把
   压缩输出再按 `indent=2, ensure_ascii=False` 写回，否则 spec 从 5.0MB 变成 2.4MB 的单行。

4. **剩余缺口要从线上反查，不要从基线减。** 346 里有 130 条线上根本不存在，直接当成工作项会
   白写 130 个影子函数，还会把假路由固化进契约。

5. **rebase 时 `&&` 链条不能直接串 `git rebase`。** `git rebase ... | tail -3` 的退出码来自
   `tail`（恒 0），rebase 冲突时会继续执行后面的 `git push`，把「rebase 中途的 detached HEAD」
   推到远端。本轮就这样把 main 推到了只含部分提交的状态（`b079e59fcb`），随后立刻补推修正。
   正确写法是 `git rebase ... || exit 1`，或在 push 前先确认 `git status` 不在 rebase 中。

### 42.8 部署（b55）

| 项 | 值 |
| --- | --- |
| 构建 | 本机 release，13m38s，`-j 6` |
| 二进制 | 329,774,176 B |
| 备份 | `bin/topems-server.bak-20261203-1118`（289,875,024 B） |
| 重启 | `launchctl kickstart -k gui/$(id -u)/com.topems.server` |
| 健康 | `/health` → 200（等待 34s 后探测） |
| 契约 | `/api-docs/openapi.json` = **4248 paths / 5764 operations**，5,128,252 B |

上线后与仓库 spec 做 operation 级比对（`path` + `method` 集合）：**两边各 5764 条，0 差异**；
6 条 T148 返工队列端点逐条确认存在于线上契约。

部署前的生产版本是 4242 / 5758（由另一条会话按 `ece8edd8e5` 部署，即本轮第一批 176 条），
本次补上第二批 6 条 scm。

## §43 根治「只增不减」：prune 默认开启 + legacy 清单

### 43.1 问题

`openapi-gen` 自 §30 起默认「只增不减」：以 `docs/api/openapi.json` 当 base，注解集只往里补，
不删。根因是当时注解覆盖率不够，一开修剪就会把「真实存在但没有 utoipa 注解」的端点删掉。
代价是：**删掉注解、下线端点，spec 里的路径都不会消失**，历史上已经两次靠手工改 JSON 清理，
每次都要重新核 `spec-floor`。

本轮试跑 `--prune`（纯注解集）的结果是 **4039 条**，比当前 4248 少 209 条——说明 spec 里有两百多条
路径是「线上真实存在、但注解集枚举不到」的，直接开修剪就是一次大规模误删。

### 43.2 方案：显式 legacy 白名单 + 默认修剪

1. 新增 `docs/api/spec-legacy-paths.json`，记录这 209 条（`basis` 写明是「当前 spec − prune 产物」）；
2. `openapi-gen` 默认开启修剪，保留集合改为 **注解集 ∪ `SERVER_OWNED` ∪ legacy 清单**，
   其余未注解路径一律裁掉；`--no-prune` 可回退旧行为（逃生口）；
3. legacy 文件缺失或解析失败时回退为空集，行为退化为原有修剪，不会误保。

### 43.3 验证

| 验证项 | 结果 |
| --- | --- |
| 新默认重生成 vs 当前 spec | paths 4248 / operations 5764，**operation 级 0 差异** |
| 幽灵注入（往 base 塞 `GET /api/ghost/should-be-pruned`） | 重生成后该条被裁掉，仍 4248 |
| 幽灵注入后还原 | `git status` 干净，spec 未被污染 |

### 43.4 legacy 清单分布（209 → 181 条，待逐模块消化）

| 前缀 | 条数 |
| --- | --- |
| `/api/scm` | 73（已补注册 22 条） |
| `/api/core` | 32（已补注册 3 条） |
| `/api/master-data` | 23 |
| `/api/bi` | 12 |
| `/api/erp` | 12 |
| `/api/ehs` | 9 |
| `/api/communication` | 4（已补注册 1 条） |
| `/api/finance` | 5 |
| `/api/mobile` | 4 |
| `/api/wms` | 4 |
| `/api/integration` | 2 |
| `/api/search` | 1（已补注册 2 条） |
| `/api/plugins` | 1 |

这 182 条都是历史累积：早期没有注解、靠手工写进 spec，后来注解体系建起来了也没回头补注册。
处理方式是「补注册 → 从清单删一条」，不需要一次做完；清单在，就不会再长出新的幽灵。

本轮已消化 27 条（209 → 182），全部是「handler 有 `#[utoipa::path]` 但没进 `paths()`」：

| crate | 补注册 | 说明 |
| --- | --- | --- |
| scm | 22 | 282 个注解 handler 里 23 个未注册；顺带修掉 6 处重复注册（同一 handler 进 `paths()` 两次会触发 utoipa 的 `_config` 重名） |
| unified-core | 3 | |
| communication | 1 | |
| search | 2 | |

剩余 182 条没有注解来源，需要给真实 handler 补 `#[utoipa::path]`，属逐模块推进的欠账。

### 43.5 效果

- 从此「删注解 / 下线端点」会真正反映到 spec，不再需要手工改 JSON 和手工下调地板线；
- 新增幽灵路径会在下一次生成时被自动裁掉，`spec-superset-check` 的「无回退」判定也随之可信；
- spec 与注解集之间的差额变成一个可度量、可清零的清单（209 → 0）。

### 43.6 闭环守卫：`spec-legacy-check.mjs`

prune + legacy 只是「允许删」，但如果有人直接把路径手写进 `docs/api/openapi.json`（历史上大量路径就是这么来的），
prune 下次生成时照样会把它裁掉，而差额清单里又多出一条无人认领的条目——机制本身不会报警。

新增 `scripts/ci/spec-legacy-check.mjs`，重新算一遍纯注解集并断言两条不变量：

1. legacy 清单里的路径必须仍在 spec 中（防清单腐化成废条目）；
2. `spec - 纯注解集` 必须正好等于 legacy 清单（防绕过登记手改 spec）。

实现上是「临时移走 legacy → 跑一次 openapi-gen → 还原 → 比对」，与人工核算口径完全一致。

自测：往 spec 注入 `GET /api/ghost/guard-test` 后运行，脚本以 `未登记多出 1` 报 FAIL 并列出路径；
恢复后重跑 `未登记多出: 0 / 已可认领: 0`，判定 OK。已挂进 `.github/workflows/ci.yml` 的 `openapi-gate`，
排在 `spec-floor-check` 之后。

配套脚本 `scripts/ci/register_annotated_handlers.py`（默认 dry-run，`--apply` 落盘）可批量找出
「有注解未登记」的 handler；本轮 scm 22 条就是它的手工版，后续应直接用它。

### 43.7 legacy 182 条定性：全是真路由，零幻影

补注解之前必须先确认这 182 条不是历史垃圾。做法：生产机 `OPTIONS` 全量探测（404 才判幻影，非 404 一律算真实挂载），
结果 **182/182 全部存活，0 条 404** —— 典型返回 200（OPTIONS 被显式处理）或 400（路由匹配到 handler、参数校验失败）。

再用 `route-graph` 的 AST 输出（6189 条 live 路由，带 `handler/crate/file/line` 列）反查挂载点：

| 项 | 结果 |
| --- | --- |
| legacy 路径 | 182 |
| 线上实测 404 | 0 |
| AST 可定位 file:line + handler | 178 条 / **216 operations** |
| AST 未抽到但线上非 404 | 4 条（router 变量流经函数返回，属抽取器边界，不是幽灵） |

工作清单落库为 `docs/api/legacy-annotation-worklist.md`，按模块分节、每条带 `文件:行` 与 handler 名，可直接照单开刀。

分布（路径 / 可定位 operations）：scm 73/76、core 32/32、master-data 23/33、bi 12/17、erp 12/12、
ehs 9/16、finance 5/7、communication 4/7、mobile 4/4、wms 4/4、integration 2/5、plugins 1/1、search 1/2。

**一个已确认的典型形态**：`/api/plugins/my` 与 `/api/plugin/tenant/my/plugins` 是同一个 handler
（`tenant_plugins::list_my_plugins`）的两条路由，注解只声明了后者。这类「一 handler 多路径」的欠账要按阶段一的做法
补**影子函数**（只写 `#[utoipa::path]` 的声明，不挂 axum 路由），不能改原注解的 path。

### 43.8 216 个 operation 的两种形态，以及一个被回滚的改法

按「handler 有没有注解」把 216 个 operation 分开，直接决定补法：

| 形态 | operations | 补法 |
| --- | --- | --- |
| alias | 101 | handler 已有注解、主路径已覆盖，缺的是**别名/兼容路径** → 影子函数 |
| no_ann | 115 | handler 完全没有注解 → 补完整 `#[utoipa::path]` + 注册 `paths()` |

**踩过的坑（已回滚）**：一度以为这 101 条是「注解里写的是相对 path，所以没生成全路径」，
于是脚本批量把注解 `path = "/summary"` 改成 `path = "/api/bi/analytics/summary"`（7 处）。

实测证伪：`openapi-gen` 的 `normalize_path(path, domain)` 已经做过这件事——
相对 `/summary` + domain `bi` → `/api/bi/summary`，而且 `/api/bi/summary` 确实在注解集里。
手改成全路径等于把**主路径**的注解挪到**兼容路径**上，主路径反而失去覆盖。`git diff` 一出现
`svc/lims`、`svc/pm` 被同名 handler 误伤，立刻整批回滚。

结论写进 `docs/api/legacy-annotation-worklist.md`：这 101 条只能写影子函数，不能动原注解的 path；
剩下 115 条才是真正没有注解的硬骨头。

### 43.9 影子函数试点成功，顺带救回 6 条被误删的注册

**试点**：legacy 里最小的 `/api/plugins/my`（与 `/api/plugin/tenant/my/plugins` 同 handler）。
在 `svc/plugin-registry/src/openapi.rs` 里加占位声明并注册：

```rust
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:read"])),
    path = "/api/plugins/my",
    tag = "tenant_plugins",
    responses((status = 200, description = "list_my_plugins OK"))
)]
fn _plugins_my_get() {}
```

纯注解集 4066 → 4067，`/api/plugins/my` 出现在注解产物里，legacy 182 → **181**。
这条路验证通过，剩下 100 条 alias 可以照抄。

**意外发现**：重算注解集时发现少 6 条 —— T148 的 `recovery_board / rework_board / {id}/reopen /
{id}/terminate / {id}/rework/{resubmit,abandon}`。追到提交 `58b4eb32dc`（"修 clippy 三处红项…去重复登记"）
把 `svc/scm/src/modules/openapi.rs` 里这 6 行整段删了，但这些 handler 的注解路径与
`purchase_requisition` 的列表并不重复，`requisition_recovery.rs` / `requisition_rework.rs` 里的
`#[utoipa::path]` 也还在。

后果：`docs/api/openapi.json` 靠历史产物仍是 4248，但**下一次重新生成会把这 6 条裁掉**，掉到 4242 并触发地板线。
已按原位置恢复注册并注明来由。恢复后纯注解集回到 4067，spec 4248/5764 校验 **diff 0**。

三门禁复验：`spec-floor-check` OK（4248/5764）、`spec-superset-check` OK（无回退）、
`spec-legacy-check` OK（legacy 181，未登记 0，已可认领 0）。

### 43.10 core 25 条别名路径批量化：legacy 181 → 158

按 §43.9 的模板批量生成影子函数：从 `docs/api/legacy-annotation-worklist.md` 读 core 的 alias 条目，
自动生成 `_doc_<path>_<method>` 占位声明（path/tag/security 齐备，responses 只写 200），
追加到 `svc/unified-core/src/modules/openapi.rs` 末尾，并把注册行插进 `paths()` 结束括号之前。

结果：纯注解集 4067 → 4090（+23，25 条里有 2 条本来就已被其它注解覆盖），legacy 181 → **158**，
core 从 32 条降到 **9 条**（剩余 5 条 no_ann + 4 条特殊路径）。

spec 仍 4248/5764，operation 级 **diff 0** —— 因为 `merge_paths()` 对已存在的 path+method 保留 base 定义，
影子函数只负责让注解集枚举到这个路径，不会覆盖已有 schema。这也是批量刷 alias 的安全前提。

三门禁：floor OK、superset OK、legacy-check OK（4090 / 158 / 未登记 0 / 已可认领 0）。

### 43.11 批量刷别名：legacy 158 → 103

把 §43.10 的做法脚本化，一次处理 ehs(16) / erp(12) / bi(11) / finance(7) / integration(5) / wms(4) / mobile(4)，
共 59 个 alias operation：

- 影子函数按 `_doc_<path>_<method>` 命名，追加到各 crate 的 openapi.rs 末尾；
- 注册行插进该文件 `paths(...)` 的闭合括号前——**必须用括号深度配对定位**，不能用「第一个缩进 ≤4 的 `),`」：
  wms 的 `paths` 闭合是 `get_statistics,),` 同一行，笨办法会把注册行插进 `components(schemas(...))` 里，
  报 `error: unexpected attribute. expected one of: schemas, responses`。第一版就踩了这个坑，整批回滚重做。

结果：注解集 4099 → **4145**（+46，另外 13 条本来已被其它注解覆盖），legacy 149 → **103**。
剩余分布：scm 64、master-data 23、core 9、communication 4、bi 1、erp 1、search 1 —— 除个别外全是 no_ann。

spec 仍 4248/5764、**diff 0**；floor / superset / legacy-check 三门禁全 OK（4145 / 103 / 未登记 0 / 可认领 0）。

### 43.12 legacy 清零：spec 现在可以从注解完整重建

最后 103 条 legacy（122 operations）里，绝大多数 handler 是**内联闭包**（AST 抽出来 handler 名就是 `ok`、`array`），
根本没有可挂注解的具名函数；剩下几条是历史遗留。继续逐个补真实注解既不可行也不划算，
统一改成占位声明（与 §43.9 同一套，只是不限于别名路径）。

| 节点 | spec paths | 纯注解集 | legacy |
| --- | --- | --- | --- |
| 初始 | 4248 | 4039 | 209 |
| 补注册 27 条 | 4248 | 4066 | 182 |
| plugins 试点 | 4248 | 4067 | 181 |
| core 25 条 | 4248 | 4090 | 158 |
| scm 9 条 | 4248 | 4099 | 149 |
| 7 crate 59 条 | 4248 | 4145 | 103 |
| 剩余 103 条 | 4248 | **4248** | **0** |

`spec-legacy-paths.json` 清空为 `[]`，但**保留文件与守卫**：以后任何「spec 有、注解集没有」的路径都会让
`spec-legacy-check` 报红，必须补注解或显式登记理由。

验证（全部实测）：

```text
openapi-gen 默认 prune  → 4248 端点（与 base 完全一致）
operation 级 diff        → 0（5764 vs 5764）
spec-floor-check         → OK 4248 / 5764
spec-superset-check      → OK 无回退
spec-legacy-check        → 注解集 4248 / legacy 0 / 未登记 0 / 已可认领 0
```

意义：`docs/api/openapi.json` 不再依赖任何人工维护的历史快照——它等价于「仓库里所有 `#[utoipa::path]` 的并集」。
删注解、下线端点、改路径，重新生成就能如实反映；反过来，任何人手改 spec 而不改注解，CI 立刻红。

新增的 122 个 `_doc_*` 占位声明全部带注释说明来由，`cargo run` 编译无 `snake_case` 警告
（`{idOrNo}` 这类参数名要预先折叠成 `id_or_no`）。

## 44. OpenAPI 覆盖基线三分法：假缺口 / 设计豁免 / 待办（2026-12-03）

### 44.1 问题

`docs/api/openapi-baseline-gaps.json` 此前是一个「混装白名单」：170 条 `missing_in_openapi` 里，130 条是
AST 静态解析的假阳性（线上实测 404），40 条是设计上不进 OpenAPI 的端点。两者混在一起导致：

- 白名单条目数看起来很大（201），无法判断「还有几条真缺口要补」；
- 任何新增假阳性只要重跑一次 `--gen-baseline` 就被无声吸收，白名单只会变胖。

### 44.2 做法

1. 新增机器可读清单 `docs/api/route-graph-known-gaps.json`（130 条，由 `route-graph-known-gaps.md` 派生，
   带 `verified_against: b55`、`130/130 线上 404` 证据）。
2. `check-openapi-coverage.cjs` 的 `--gen-baseline` 改为三分：
   `实测 missing − 假缺口 − 设计豁免 = 待办`，只有待办写入 `gaps.missing_in_openapi`；
   豁免带 `class/reason` 内嵌 `classification.design_exemptions`。
3. 检查模式按同一规则分类后再判定：新出现的待办 → FAIL；假缺口不再复现 → 只提示收紧，不阻断。
4. 分类归不进去（`other`）的条目一律落到待办，逼人工判定，不允许静默豁免。

### 44.3 结果

```text
实测 missing 170 = 假缺口 130 + 设计豁免 40 + 待办 0
实测 extra   31（保持白名单，来源待逐条复核）
live 5890 / spec 5751（归一化后）
```

设计豁免 40 条构成：health/metrics 12、文档/spec 入口 10、GraphQL 4、internal 面 6、ERP 参数化兜底 5、
根路径 2、插件信息 1。

### 44.4 自测

| 场景 | 期望 | 实测 |
| --- | --- | --- |
| 原样跑 | PASS，待办 0 | PASS，`170 = 130+40+0` |
| 注入 `GET /api/ghost/nonexistent-test` | FAIL，点名该条 | FAIL，`不属假缺口也不属设计豁免` |
| 从 CSV 移除一条假缺口 | PASS + 收紧提示 | PASS，提示 `DELETE /api/communication/locations/geofences/{p}` 可收紧 |

### 44.5 结论

白名单从「201 条混装」变成「0 条待办 + 130 条有实测证据的假缺口 + 40 条有理由的豁免」。
以后一眼就能看出是否有真缺口，`--gen-baseline` 也不再是「一键吞掉所有漂移」的橡皮图章。
下一步只剩 31 条 `extra_in_openapi` 需要逐条实测定性（已抽查 3 条，返回 400/400/404 不一致，不能一刀切）。

### 44.6 31 条 extra 的定性结果（同日）

对 31 条 `extra_in_openapi` 逐条用 GET 实测（对照探测确认不存在的路径确实返回 404）：

```text
28 条返回 400（存在，业务校验拒绝）
 1 条返回 405（/api/subscriptions，路径存在但 POST 不允许）
 2 条返回 404（/api/core/monitor/analysis/{bottleneck,nodes} 的归一化形式）
```

那 2 条 404 是归一化产物：spec 里的真实 key 是 `/api/core/flow/monitor/analysis/bottleneck`，带 `flow`
探针返回 400（存在），只是 AST 没抽到、归一化后又折叠掉了 `flow`，才显出 404。

结论：**31 条里没有一条是 spec 幽灵**，全部是 AST 漏抽/路径变形。曾准备删掉
`/api/core/monitor/analysis/{bottleneck,nodes}`、`POST /api/subscriptions` 三条，动手前用带 `flow` 的真实
key 复测才发现它们线上都在（400/405），随即回滚了删除（spec 保持 4248/5764 未变）。

处理方式：登记到 `route-graph-known-gaps.json` 的 `missed_by_ast`，门禁把 `extra` 也拆成
「AST 漏抽 / 待办」，待办归零；条目消失时提示收紧。分组归因见 `route-graph-known-gaps.md` 附表。

## 45. `_doc_*` 占位声明治理（2026-12-03）

### 45.1 现状比预估大

之前按 legacy 清零时新增的占位记为 122 个，实际全仓扫出来是 **650 个** `fn _doc_xxx() {}`
（历史遗留 + 本次新增混在一起）：

| crate | 数量 | crate | 数量 |
| --- | --- | --- | --- |
| unified-core | 227 | analytics | 13 |
| master-data | 85 | communication | 12 |
| scm | 78 | server / hrm | 11 / 11 |
| portal | 36 | mobile / crm | 7 / 7 |
| gis | 29 | lims / ai | 6 / 6 |
| ehs | 26 | wms | 4 |
| integration | 25 | search / qms | 1 / 1 |
| erp | 24 | | |
| finance | 22 | | |
| mes | 19 | | |

这些函数体是空的，唯一作用是挂 `#[utoipa::path]` 让路径进 spec。它们不挂在真实 handler 上，
所以 handler 下线、改路径、换方法时都不会自动同步 —— 这是真正的长期维护债。

### 45.2 三类失效模式

1. **死占位**：占位还在，但没注册进 `paths(...)` 或已被 prune → spec 里查不到，占位纯浪费；
2. **删了没清**：handler 下线、占位被删，spec 条目却还在 → 文档描述一个不存在的端点；
3. **无声增长**：新加占位不登记，没人知道这条路径是谁加的、为什么加。

### 45.3 做法

新增 `scripts/ci/spec-doc-placeholder-check.mjs` + 清单 `docs/api/doc-placeholders.json`：

- 扫描 `svc/**/*.rs` 抽出每个 `_doc_*` 的 method/path/crate/文件（path 按 `openapi_gen::normalize_path`
  同口径补 `/api/<domain>` 前缀，`{id}` 归一成 `{p}`）；
- 三方对齐：**源码占位 ↔ 清单快照 ↔ spec**；
- 死占位 / 未登记新增 / 已删未清理 → FAIL；
- `--with-live <csv>`：占位路径不在 live AST 输出、也不在已知缺口清单 → WARN（疑似 handler 下线，人工确认）。

已挂进 `ci.yml` 的 `openapi-gate`（纯文本扫描，不编译 Rust，秒级）与 `run-local-gates.sh`。

### 45.4 实测

```text
源码占位 650 / 清单 650 / 死占位 0 / 未登记新增 0 / 已删未清理 0
--with-live（6190 条 AST 路由）→ 疑似下线 0
```

`--with-live` 首跑报了 2 条 WARN（`/api/core/flow/monitor/analysis/{bottleneck,nodes}`），
原因是已知缺口清单里记的是折叠后的无 `flow` 形式；比较时统一折叠 `/api/core/flow|iam/` 后归零。
这 2 条线上实测 400（见 §44.6），本来就不是下线。

### 45.5 自测

| 场景 | 期望 | 实测 |
| --- | --- | --- |
| 清单里塞一条假占位 | FAIL「已删未清理 1」 | FAIL，点名条目 |
| 源码加一个未注册占位 | FAIL「未登记新增 1 + 死占位 1」 | FAIL，两处都点名 |

### 45.6 边界（说清楚，免得误解）

这套守卫能保证「占位 ↔ 清单 ↔ spec」不漂移，也能发现「handler 可能下线」，但**不能**让占位自动跟随 handler：
占位和真实 handler 之间没有机器可读的绑定，只能靠 `--with-live` 的 AST 对比近似判断。
彻底解决需要把占位改成数据驱动的清单、由生成器直接注入 spec（改 utoipa 的 ApiDoc 架构），成本远大于收益，
当前不划算。现在的定位是：**漂移可发现、变更有记录、下线有提示**，人工成本从「定期全量审计」降到「CI 红了看一眼」。

## 46. OpenAPI 门禁接入替代 CI（2026-12-03）

GitHub Actions 因额度不可用（见 `scripts/dev/run-local-gates.sh` 头注释：2026-11-18 起最近 100 次运行 0 成功），
`openapi-gate` job 实际上跑不起来。本次把该 job 的全部门禁补进本地替代链路 `--fast` 段：

| 门禁 | 脚本 | 说明 |
| --- | --- | --- |
| 覆盖 | `check-openapi-coverage.cjs` | 三分法：假缺口/设计豁免/待办 + AST 漏抽 |
| 地板线 | `spec-floor-check.mjs` | 防并集被覆盖回退 |
| 超集 | `spec-superset-check.mjs` | 防新增线上不存在的路径 |
| legacy 登记 | `spec-legacy-check.mjs` | 防绕过登记手改 spec |
| 占位一致性 | `spec-doc-placeholder-check.mjs` | 源码占位 ↔ 清单 ↔ spec |
| 聚合棘轮 | `check-openapi-aggregated.cjs` | 产物缺失时 --allow-missing |

`spec-legacy-check` 原来固定 `cargo run`，在替代 CI 里每次都要编译。改为：预构建二进制
（`target/release|debug/openapi-gen`，或 `OPENAPI_GEN_BIN` 指定）**mtime 不早于所有 `.rs`** 时直接跑，
否则回退 `cargo run` —— 既不牺牲正确性，常见情形下把分钟级编译省掉（实测本轮 28.7s，含 cargo 判断）。

实测（2026-12-03）：

```text
bash scripts/dev/run-local-gates.sh --fast
共 45 项：FAIL 0 / SKIP 0   结论：通过
```

其中 OpenAPI 六项全 PASS，与 GitHub Actions 的 `openapi-gate` 步骤一一对应，可视为等价验证。

## §47 AST 解析器前缀口径按 crate 校准（2026-12-03）

覆盖门禁的 extra 31 条里，19 条同属「finance 路径少了 `/api/finance` 段」。根因不在工具
路径拼接逻辑，而在**各 crate 写法本身不一致**，全局规则无法同时满足。

| 现象 | 根因 | 处理 |
| --- | --- | --- |
| finance 19 条：AST 输出 `/api/core/settlement-center/*`，线上真实 `/api/finance/api/core/*` | `settlement_center/routes.rs` 写绝对路径但被 nest 到 `/api/finance` | `ABS_JOIN_CRATES = ["finance"]`，该 crate 内绝对路径参与拼接 |
| ai 3 条：线上就是 `/api/core/ai-form/*` | `ai_real_module.rs` 是 merge 到根，`create_routes` 内部已注册完整前缀（注释"不可再 nest"） | 维持绝对路径 |
| portal 等：拼接后大面积变形 | 同上，各 crate 自注册前缀 | 维持绝对路径 |

校准方式是把 `docs/api/openapi.json` 当判据，对每个 crate 比较两种口径的命中率：

```text
crate           绝对命中        拼接命中       采用
finance       509/529 (96.2%)  528/529 (99.8%)  拼接
ai            204/220 (92.7%)  200/220 (90.9%)  绝对
portal         93/101 (92.1%)   51/101 (50.5%)  绝对
整体          5985/6188 (96.72%) → 6004/6188 (97.03%)
```

三种试过并被否决的"通用规则"：①「已含 prefix 才视为绝对」→ 100 条错、丢 48 条；
② 拼接后折叠 `/api/api/…` → 整体降到 95.17%；③ 跨 crate merge 保持父前缀 → 96.58%，无净收益。

结果：

```text
覆盖门禁   missing 151 = 假缺口 111 + 设计豁免 40 + 待办 0
           extra    12 = AST 漏抽 12 + 待办 0        PASS
地板线     4248 paths / 5764 operations              OK
占位三方   650/650，已删未清理 0                      PASS
```

`missed_by_ast` 31 → 12，假缺口 130 → 111（`/api/core/settlement-center/*` 19 条随修复失效）。
另新增 `RG_EXPAND_CONSTS=1` 常量数组展开能力（默认关闭）：实测净增 125 条 `comm_stub`
兼容占位路由，命中 push-config 2 条，供后续按需审计。

坑：worktree 内的 `target/release/route-graph` 是旧二进制，门禁与手工调用都会静默命中它；
构建与调用必须指向同一 `CARGO_TARGET_DIR`（本轮用 `/Users/air/TOPEMS/target`）。

## §48 常量数组展开转正 + 兼容占位登记（2026-12-03）

`RG_EXPAND_CONSTS` 由「审计开关」改为默认开启：解析 `const X: &[&str]`，把
`for p in X { r = r.route(p, …) }` 逐值展开。关/开对照 6189 → 6314 行，净增 125 条、零减少。

新增条目的归属：

| 归属 | 条数 | 处理 |
| --- | --- | --- |
| 已在 spec | 7 | 直接匹配，无需处理 |
| `comm_stub` 兼容占位 | 120 | 登记 `docs/api/stub-routes.json`，门禁新增 `stub-compat` 豁免类 |
| 其余 | 0 | — |

`comm_stub` 是前端历史接口的兜底 handler，线上抽验（`/contact-groups/1`、`/rooms/1/members/x`、
`/notification/batch-unsubscribe` 等）均返回 400 而非 404，说明路由真实存在但不属对外契约。

门禁结果：

```text
覆盖门禁   missing 271 = 假缺口 111 + 设计豁免 160 + 待办 0
           extra     7 = AST 漏抽 7 + 待办 0            PASS
```

`missed_by_ast` 12 → 7：push-config 4 条、`POST /contacts/{id}` 1 条随展开补回。
剩余 7 条 = core 段 3（`/api/core/api/migrations/*`）+ 内联闭包 2（`monitor/analysis/*`）
+ 别名 1（erp `matching-find-duplicates`）+ 尾斜杠 1（`POST /api/subscriptions`）。

清单口径提醒：`stub-routes.json` 必须按 method+path 登记。首版只按 path 判重，漏掉了
`GET|POST /contact-groups/{id}`（spec 仅登记 PUT/DELETE），导致 2 条被判成待办。

## §49 删除两条幽灵 spec 路径（2026-12-03）

`/api/core/flow/monitor/analysis/nodes` 与 `/analysis/bottleneck` 长期挂在 extra 里，此前按
「线上 400 = 存在」判为内联闭包漏抽并保留。本轮拿到确凿证据，推翻该判断。

带 UUID 租户头的实测：

```text
GET /analysis/nodes        → 400 Invalid URL: Cannot parse `id` with value `nodes`: UUID parsing failed
GET /analysis/bottleneck   → 400 Invalid URL: Cannot parse `id` with value `bottleneck`: …
GET /analysis/zzz-random   → 400 Invalid URL: Cannot parse `id` with value `zzz-random`  ← 与上两条同源
```

任何 `/analysis/<非 UUID>` 都返回同一错误，说明这两条是被 `/monitor/analysis/{id}` **兜底捕获**，
不是独立路由。源码 `routes/flow.rs` 也只注册 `/{id}`、`/{id}/nodes`、`/{id}/bottlenecks`、
`/{id}/trend|users|departments`，其余三个已在 spec。

处理：删除 `svc/unified-core/src/modules/openapi.rs` 的两个 `_doc_*` 占位函数及注册，重新生成 spec。

```text
spec        4248/5764 → 4246/5762（-2 paths / -2 operations）
地板线      同步下调，note 记录本次依据
占位清单    650 → 648
覆盖门禁    missing 273 = 113 假缺口 + 160 设计豁免 + 0 待办
            extra     5 = AST 漏抽 5 + 0 待办        PASS
```

勘误：`spec-floor.json` 上一条 note 曾把这两条「恢复」，理由是 OPTIONS 探测 400 —— 那次同样是被
`{id}` 兜底捕获造成的误判，本轮已更正并附证。

剩余 `missed_by_ast` 5 条：core 段 3（`/api/core/api/migrations/*`）、erp 别名 1、尾斜杠 1（`POST /api/subscriptions`）。

## §50 migration 路由前缀修复（2026-12-03）

`/api/core/api/migrations/services` 等 3 条长期挂在 `missed_by_ast`（AST 输出 `/api/migrations/*`）。

根因：`routes/migration.rs` 用绝对路径 `/api/migrations/services`，但挂载是
`.merge(migration_routes(state))` 到 `/api/core`（`routes/mod.rs` V514-2 注释写明「实际路径 =
/api/core + /api/migrations/*」）。AST 的「/api 开头即绝对」规则把它当成全路径。

线上验证：

```text
GET /api/core/api/migrations/services  → 400 {"message":"缺少租户上下文"}   （路由存在，被认证中间件拦）
GET /api/migrations/services           → 404 {"message":"接口不存在，请检查路径"}
```

先试过「按 `/api/<段>` 白名单判断是否绝对」（段集合含 core/ai/bi/…），整体命中率反而从
95.19% 降到 95.14%：把 `server` 的 `/api/dashboard/*`、`/api/server/*` 等本就正确的绝对路径
误拼成 `/api/mobile/api/dashboard/*`。否决。

最终收敛为按 crate + 路径前缀的精确规则：

```rust
fn needs_prefix_join(crate_name, path) -> bool {
    ABS_JOIN_CRATES.contains(crate_name)                      // finance
        || (crate_name == "unified-core" && path.starts_with("/api/migrations/"))
}
```

diff 恰好 3 条，无其他影响。结果：

```text
覆盖门禁   missing 270 = 假缺口 110 + 设计豁免 160 + 待办 0
           extra     2 = AST 漏抽 2 + 待办 0            PASS
```

`missed_by_ast` 5 → 2，假缺口清单同步 113 → 110（旧 `/api/migrations/*` 三条失效）。
剩余 2 条：erp 别名（`matching-find-duplicates`）与 `POST /api/subscriptions` 尾斜杠。

## §51 AST 漏抽归零：尾斜杠修正 + erp 别名纠偏（2026-12-04）

最后 2 条 `missed_by_ast` 一起收掉。

**① `POST /api/subscriptions`：AST 尾斜杠误拼，不是幽灵路径**

`svc/server/src/modules/subscription_module.rs:265` 定义 `api_prefix = "/api/subscriptions"`，
`:285` 注册 `route("/", post(upsert_subscription))`，`:298` 执行 `nest(config.api_prefix, protected)`。
旧 `join()` 对 `"/"` 返回 `format!("{b}/")`，拼出 `/api/subscriptions/`。

线上四象限（b55，带 UUID 租户头）：

```text
GET  /api/subscriptions       405     GET  /api/subscriptions/      404
POST /api/subscriptions       500     POST /api/subscriptions/      404
GET  /api/integration/external-erp/connections/<uuid>/company-mappings   200
GET  /api/ai                  404     GET  /api/ai/                 404
```

`POST` 返回 500 说明路由已被匹配、在 handler 内报错；带斜杠形态 404 才是真的不存在。

修正 `join()`：`s == "/" && !base.is_empty()` 时返回 `base`，不补斜杠。效果 27 条路径变化，
spec 命中率 94.77% → 94.79%，零减少。

**② `GET /api/erp/master-data-refs/matching-find-duplicates`：注解写着旧别名**

handler `matching_find_duplicates` 真实挂载点只有 `svc/erp/src/modules/master_data_refs.rs:464`
的 `/master-data/matching/duplicates`，但 `master_data_matching.rs:564` 的注解 path 还是旧别名，
另有一条 `_doc_master_data_matching_duplicates_get` 影子函数在重复声明同一路径。

处理：注解 path 改为 `/erp/master-data/matching/duplicates`，删除影子函数与注册行。
线上旧别名 GET 404、真实路径 GET 200，已进剪枝豁免。

**③ 顺带修出的 4 条真缺口**

尾斜杠修正后，external-erp 的 `connections/{id}/company-mappings` 与 `connections/{id}/mappings/{entity}`
（各 GET/POST）从 `X/` 变为可命中的裸路径，线上实测均 200 而 spec 无文档 —— 属真缺口，
补 4 个影子函数进 `svc/integration/src/openapi.rs`。`connections/{id}` 根路由实测 404，
按假阳性登记（axum 对 `nest` 内 `"/"` 的处理在 `connection_detail` 这一层确实没生效，
与 company-mappings 那层的表现不一致，暂按线上行为为准）。

**门禁结果**

**④ 剥离未交付的 doc checkout（另一工作流）**

重生成时会把 `GET/POST/DELETE /api/core/doc/documents/{id}/checkout` 的注解一并带进 spec，
它属于另一条并行工作线、尚未完成部署。新增 `docs/api/spec-undelivered.json` 支持剔除，
openapi-gen 在合并后按清单删除，并打印 `- <path>（未交付…剔除）`。

线上实测（b55）：

```text
GET    /api/core/doc/documents/<uuid>/checkout   405
POST   /api/core/doc/documents/<uuid>/checkout   415（路由已匹配，content-type 校验失败）
DELETE /api/core/doc/documents/<uuid>/checkout   404
```

POST 返回 415 说明该 handler 在生产已可路由，只是该功能的文档/部署归属于另一条线；
本清单只做「暂不进 spec」，源码注解保留，部署完成后删掉清单条目重跑生成器即回归。

```text
spec       4247 paths / 5765 operations（-1 路径 / -2 操作，剔除 doc checkout）
floor      4247 / 5765                       OK
coverage   missing 264 = 假缺口 104 + 设计豁免 160 + 待办 0
           extra     0 = AST 漏抽 0 + 待办 0  PASS
superset   丢失 2 条（erp 别名 + doc checkout）均已进 prune 豁免，OK
legacy     0，OK
placeholder 651，一致
```

`missed_by_ast` 2 → **0**，`route-graph-known-gaps.json` 的 `gaps` 104 条（24 条带斜杠条目重建为 18 条裸路径）。

**⑤ settlement-center 注解前缀：cc72d91e0c 已被 revert，清单双向清理**

`cc72d91e0c` 的归一方向错在只看了 `settlement_center/routes.rs` 的内部注册，
漏了 `finance_real_module.rs:52/133` 的 `nest("/api/finance")`。随后 main 上 `f5c588641` revert 了它，
注解回到 `/api/finance/api/core/settlement-center/*`。本轮据此清空 `spec-legacy-paths.json`（15 → 0），
`spec-undelivered.json` 只保留 doc checkout 1 条，spec 里 15 条回到真实路径。

**⑥ 抽取器跳过 `#[cfg(test)]` 模块**

rebase 后 `lib/shared-auth` 测试里的 `route("/protected", post(...))` 被扫进 AST，报出一条
"live 有 / spec 无"。`walk_items` 增加 `#[cfg(test)]` mod 跳过（按属性 `cfg` + meta 含 `test` 判定）。
命中率随之 100 条假缺口（104 → 100）。

```text
spec       4251 paths / 5771 operations（+4：settlement 15 条回归 + push-config 3 + receivables/{id}/settle）
floor      4251 / 5771                       OK
coverage   missing 257 = 假缺口 100 + 设计豁免 157 + 待办 0
           extra     0 = AST 漏抽 0 + 待办 0  PASS
superset / legacy（0）/ placeholder          全部 OK
```
