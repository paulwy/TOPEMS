# RLS fail-closed 改造：前置阻塞点与实施方案（2026-11-27）

## 1. 结论先行

B 组（业务表 tenant_id 回填 + SET NOT NULL）已在 **dev 与生产双端落地**。
fail-closed（消除 `app.tenant_id` 空/空串/零 UUID/`tenant_id IS NULL` 全开方言）**不能只靠改策略文本**：
实测在应用角色 `topems_app`（无 BYPASSRLS）下，**不带任何 GUC** 直接查 `mes.production_orders` 返回 30 行——
说明策略放行完全依赖“未设 GUC 即全开”的空分支。若此时把 487 条策略的空分支删掉，
所有未在事务内 `set_config('app.tenant_id', ...)` 的查询都会**读到 0 行**，线上大面积失能。

## 2. 量化证据（dev）

| 指标 | 数值 |
|---|---|
| 含 `tenant_id IS NULL` 片段的策略 | 487 条（368 张表） |
| 已显式 `app.rls_system` 的策略 | 583 条 |
| `state.pool` 直接取连接查询点 | 414 处 / 79 个文件 |
| 调用 `set_config('app.tenant_id', ...)` 的文件 | 16 个 |
| 连接池创建点（`PgPoolOptions`） | 18 处（含测试） |
| 应用角色 `topems_app` 的 `rolbypassrls` | false（RLS 真实生效） |

414 个查询点里只有一小部分在事务内 `SET LOCAL` 租户上下文，其余全靠空分支放行。

## 3. 根因

`middleware/tenant_rls.rs` 的做法是：`pool.acquire()` 独占一条连接 → 在这条连接上 `set_config` →
`next.run(req)`。但 handler 里用的是 `state.pool`，**借到的是另一条连接**，GUC 不在其上。
所以“请求级租户上下文”其实从未贯通，RLS 目前只是“恰好没拦住”的纵深摆设。

## 4. 推荐方案（三步，按序不可颠倒）

### 第 1 步：请求级租户上下文贯通（代码改造，不加策略变更）
- 在 shared 层引入 `tokio::task_local! TenantCtx`（tenant_id + is_superuser）。
- 中间件：鉴权完成后 `TenantCtx::scope(ctx, next.run(req))`，不再手动 acquire 连接设 GUC。
- 连接池统一构造：`before_acquire` 里读 task-local，对每条被借出的连接执行
  `SELECT set_config('app.tenant_id', $1, false), set_config('app.rls_system', $2, false)`；
  `after_release` 里 `RESET` 两个 GUC（防串号）。
- 兼容期保留空分支放行（策略不动），先验证：健康检查、登录、各模块读写端点在“GUC 必然存在”下行为不变。
- 验收：把中间件临时改回不设 GUC，业务端点应能观察到差异（证明贯通生效）。

### 第 2 步：策略分批收口（迁移，prod 同步）
- 一批：NULL 行已清零的 18 张 B 组表之外的**业务表**（按 schema 分波：mes/erp/wms → crm/qms/finance → 其余）。
- 每波：快照原表达式 → 删空分支 → 统一加 `COALESCE(current_setting('app.rls_system', true), 'off') = 'on'` 超管分支 →
  后置断言（无 `tenant_id IS NULL` 片段且每表至少一条策略）。
- 豁免：`*_public_read`、`rls_platform_read`、`rls_global_read`、`*_platform_maintain`、
  平台目录表（core_permissions / core_role_permissions / core_roles / core_tenants / iam.permissions /
  core_menus / core_menu_groups / system_settings / monitor_settings 等 A 档，仍在表内保留 NULL 行）。

### 第 3 步：门禁
- CI 加检查：新增策略若含 `current_setting('app.tenant_id'...) IS NULL` 全开方言则失败。
- CI 加检查：业务模块新增 `state.pool` 查询的文件必须出现 `TenantCtx` 或事务内 `SET LOCAL` 标记。

## 5. 已完成的前置代码改动

### 5.1 中间件显式系统标记
`svc/unified-core/src/middleware/tenant_rls.rs`：新增 `rls_system_value(is_superuser)`（超管 `on` / 普通 `off`），
请求结束一并 `RESET`。在当前策略下不改变可见性。

### 5.2 请求级租户上下文贯通（灰度）
- 新增 `lib/shared-db/src/tenant_ctx.rs`：`TenantScopeCtx`（tenant / system）、`scope()`、`current()`、
  `apply_pool_hooks(options, default_tenant)`。
  - `before_acquire`：有上下文则单条查询写入 `app.tenant_id` + `app.rls_system`（一次往返）；
    无上下文回落 `DEFAULT_TENANT_ID`（多租户部署为空）；
  - `after_release`：归还前把两个 GUC 置空/`off`，防池化串号；
  - 钩子内错误只记日志不阻断取连接（否则等于全站断连）。
- 挂载点：`lib/shared-db/src/database/mod.rs`（主业务池）与 `lib/shared-bootstrap/src/lib.rs`（quick bootstrap 池）。
- 中间件改为 `tenant_ctx::scope(ctx, next.run(req))`，不再自行 acquire 连接设 GUC（旧实现设在无人使用的连接上）。
- 灰度开关 `TOPEMS_RLS_CTX`（1/true 开启）：未开启时 `current()` 恒返回 `None`，行为与改造前完全一致。
  dev `.env` 已置 `TOPEMS_RLS_CTX=1`；prod 待发版后单独打开。

### 5.3 实测证据（`lib/shared-db/examples/tenant_ctx_probe.rs`）

以应用角色 `topems_app` 连 dev 库、`TOPEMS_RLS_CTX=1`：

```
outside scope      : ("<null>", "<null>")
inside tenant scope: ("00000000-0000-0000-0000-000000000001", "off")
inside system scope: ("<null>", "on")
after scopes       : ("<null>", "off")
```

说明 task-local 确实在 `before_acquire` 可见（sqlx 在调用方任务内 await hook），
且作用域外/归还后不留任何租户状态。

### 5.4 尚未覆盖的池
以下自建池未挂 hook（多为模块内独立连接或测试）：`ehs/event_handlers`、`ehs/integration`、
`communication/{notification,mail,im}`、`rd/project_repository`、`analytics/bi/datasource`、
`unified-core/routes/business_tools/database_permission_store`（后者是用户库目标，不应受本库租户上下文影响）。
收口这些模块的策略前，需要把它们并入共享池或同样挂 hook。

## 7. 第一波（mes/erp）演练结果（2026-11-27/28）

迁移 `20261127260000_rls_failclose_wave1_mes_erp.sql`（已推送 `99fe5bea0`，尚未投 dev/prod）。

- 演练环境：`topems_fc`（从 dev 全量 pg_dump 还原的克隆库，564MB），不触碰 dev 在用库。
- 投放：收紧 **39 条**、跳过 5 条（平台共享策略）、失败 0 条；两条后置断言通过。
- 回滚：`DROP + CREATE` 按快照还原 39 条，表达式回到带 `tenant_id IS NULL` 原样；再投放复验通过，
  说明 snapshot 结构（polcmd/permissive/roles/qual/with_check）足以精确重建。
- 语义实测（角色 `topems_app`，`erp.materials` 等收紧表）：
  无 GUC → **0 行**；本租户 GUC → 自有行；`app.rls_system='on'` → 全量。
- 端到端（新二进制 `topems-server`，`TOPEMS_RLS_CTX=1`，连克隆库，端口 8123）：
  `health 200`、`login 200`、`/api/core/iam/users`、`/api/core/menus`、`/api/crm/customers`、
  `/api/mes/{teams,production-plans,audit-logs}`、`/api/erp/materials` 全部 200 且有数据，
  与 `TOPEMS_RLS_CTX=0` 的对照实例（8124）在本次抽样的接口上无差异。
- 局限（下一波要补的验证）：本轮 HTTP 抽样命中的读路径多为平台/未收紧表，尚未对「收紧表 + 普通租户用户」
  组合做端点级差分；第二波起按「先挑收紧表对应的真实路由 → 造普通租户 token → 对比 0 行/自有行」做验证。

## 8. 第二波（crm/qms/finance/hrm）与数据侧新发现

- `20261127270000`（已推送 `84f8813267`，未投 dev/prod）：克隆库收紧 **140 条**、跳过 2 条（finance 两张表 56 行 NULL）、0 失败。
- 端点差分（8123，克隆库，超管 vs 铸造的普通租户 token）：
  `/api/crm/customers` 超管 **275** 行、普通租户 **0** 行。
- 根因不是策略写错，而是**数据归属**：业务行大量挂在零 UUID 租户下。全库零租户行（表有 tenant_id 列）：
  `mes` 20128 行、`wms` 12844、`public` 9926、`scm` 4895、`crm` 3871、`ehs` 3185、`hrm` 2312、`master_data` 2311、`erp` 1630 …
- 已收紧表里零租户行只有 7 张 / 1042 行：`mes.core_menus` 902（历史菜单副本）、`mes.core_menu_groups` 130、
  `hrm.attendance_records` 5、`erp.materials` 2、`crm.customer_finance` 1、`hrm.initialization_logs` 1、`erp.assets` 1。
- 含义：**fail-closed 必须配一轮 B2 数据归一化**（零 UUID 业务行 → 真实租户），否则收口后普通租户看到的业务数据会「凭空消失」。
  平台共享主数据（master_data.*、菜单/权限目录等）仍应留零 UUID，靠 `*_platform_read` 策略或 `rls_system` 通道读。
- 第三波（public 83 张 / 100 条）**必须排在 B2 之后**：public 是业务主战场，9926 行零租户数据如果先收口会直接清空业务视角。

## 6. 风险与回滚

- 第 1 步失败面：连接池 hook 抛错会导致全站取连接失败 → 必须 `if let Err` 记日志而非中断，先灰度 dev 全端点冒烟。
- 第 2 步失败面：漏掉某些表的前端/任务读写 → 每波迁移配 rollback（按快照还原表达式），并跑 login + 各模块列表冒烟。
- 生产：策略收口与代码同批发布，先 dev 冒烟 24h，再 prod；prod 当前仅 15 条旁路策略（平台菜单 + 0 行表），改造风险远小于 dev。

## 9. 执行结果（2026-11-28/29，dev 完成收口）

### 9.1 数据归一化 B2（`20261128005000_zero_tenant_business_backfill`）
- 版本号说明：原 `20261127280000` 因 14 位时间戳「小时位 28」非法被命名门禁拦下，且 dev 账本水位已到
  `20261127253000`，最终定为 `20261128005000`（提交 `a6b3fe9eb`）。
- 白名单：23 个业务 schema + `public`；按正则排除平台目录/日志/字典（`core_*`、`audit_logs`、`*_dict_*`、
  `search_*`、`tenants`、`navigation_menu` 等）。
- 单表冲突（唯一键 / CHECK）只 `NOTICE` 跳过并登记，不中断整批；整行 jsonb 快照
  `archive.rls_zero_tenant_backfill_before_20261129`；两条后置断言（白名单内零 UUID 行必须为 0、快照落盘）。
- 演练：克隆库首轮 58 表 / 26302 行，纳入 public 后 3 表 / 22 行（累计 26324 行）；dev 实投快照 **15336 行**，
  `crm.customers` 零 UUID 行归零。
- 回滚：按「除 tenant_id 外整行内容比对」还原，克隆库正反向往返验证通过。

### 9.2 五波策略收口（版本与结果）
| 波次 | 版本 | 范围 | 克隆库演练 | dev 投放 |
| --- | --- | --- | --- | --- |
| wave1 | `20261127260000` | mes / erp | 收紧 39、跳过 5、0 失败 | 补投成功 |
| wave2 | `20261127270000` | crm / qms / finance / hrm | 收紧 140、跳过 2、0 失败 | 补投成功 |
| wave3 | `20261128005500` | public | 收紧 90、跳过 10、0 失败 | 成功 |
| wave4 | `20261128005600` | master_data/flow/rs/gis/doc/bi/tms/portal/ticket/unified_core/lims/mobile/pdm/doc_service/communication/mail/pm/plugin_* | 收紧 143、跳过 5、0 失败 | 成功 |
| wave5 | `20261128005700` | iam / core | 收紧 52、跳过 1、0 失败 | 成功 |

- wave1/wave2 因版本号低于 B2 水位，dev 改走 `--apply-deferred <ver> --ticket RLS-FAILCLOSE-20261127` 补投入口。
- 每波均配 `database/rollback/` 同名回滚（按快照 `DROP + CREATE` 还原），克隆库均做过往返验证。
- 语义务实：`topems_app` 无 GUC → 0 行；本租户 GUC → 自有行；`app.rls_system='on'` → 全量。

### 9.3 dev 收口后现状
- 全库「未设 GUC 即全开」旁路：**487 → 23 条**，且 23 条全部是登记在案的 skip：
  `public` 10（6 表仍有 NULL 行 + 4 条平台共享策略）、`erp` 5、`finance` 2、`doc_service` 2、
  `iam` 1 / `mail` 1 / `mobile` 1 / `pm` 1（表内仍有 NULL 行）。
- 功能验收：`/health` 200、admin 登录 200、`/api/core/iam/users` 200、`/api/core/menus` 200；
  无租户头访问返回 `400 缺少租户上下文`（上下文链路在线）。
- 身份底座（iam / core）已可收口：登录与令牌刷新链路走 `scope_read_system()` 系统通道，不依赖策略空分支。

### 9.4 待办
- 生产：`xingzhai-mini` 长时间不可达（22 端口超时），B2 + wave1~5 一条都未投；可达后按同序补投，
  其中 wave1/wave2 走 `--apply-deferred`。
- 23 条 skip 的后续处置需业务确认：6+1 张表的 `tenant_id` 为空行归属、平台共享策略是否改为显式只读白名单。
- 第五波之后的存量结构问题：`public.search_recent` 等表缺 `tenant_id` 列，两端结构未收敛。

### 9.5 生产投放结果（2026-11-29，本次完成）

生产 `xingzhai-mini` 恢复可达后，按 dev 同序投放完成，账本水位 `20261127240000` → `20261201001000`。

| 版本 | 内容 | 生产结果 |
| --- | --- | --- |
| `20261128005000` | B2 零租户业务数据归一化 | 成功（另 7 条 pending 显式 defer） |
| `20261127260000` | wave1 mes/erp | 成功 |
| `20261127270000` | wave2 crm/qms/finance/hrm | 成功 |
| `20261128005500` | wave3 public | 成功 |
| `20261128005600` | wave4 其余业务 schema | 成功 |
| `20261128005700` | wave5 iam/core 身份底座 | 成功 |
| `20261201000000` | wave6 目录表全局只读 + 租户严格写（原 `20261128005800`） | 成功（加缺列/缺表守卫后） |
| `20261201001000` | `public.search_recent` 补 `tenant_id`（原 `20261128005900`） | 成功 |

验收（生产 `topems_app` 三段语义 + 接口）：

| 项 | 结果 |
| --- | --- |
| `crm.customers` / `mes.production_orders` / `public.core_menus`，无 GUC | `0 / 0 / 452` |
| 同上，本租户 GUC | `5 / 7 / 452` |
| 同上，`app.rls_system='on'` | `5 / 7 / 452` |
| `/health`、admin 登录、零 UUID 残留 | `200` / `OK` / `0` |
| 全库「未设 GUC 即全开」旁路 | `7` 条，全在豁免名册（`rls_global_read` 2、`rls_platform_read` 1、`*_platform_maintain`/`*_company_select` 4） |

生产两处结构漂移由守卫吸收，未做破坏性对齐：`public.core_permissions` 无 `tenant_id` 列（只保留全局只读）、无 `doc_service` schema（跳过该段与后置断言）。

### 9.6 仓库完整性事故与处置

- `e87b7bbc9`（fix(stubs)，55 文件批量回退）误删了 wave6/5900 两条迁移、同名 rollback、manifest/checksums 登记与 `scripts/migration/deploy-rls-failclosed-prod.sh`。
- 处置：内容从 `1b8b6b8c9` / `93573d120` 取回，因仓库水位已到 `20261129240000`，改号 `20261201000000` / `20261201001000`（内容逐字一致，dev 账本按改号平移、校验和重算）。
- 发布脚本修了三处缺陷：defer 清单改为逐步动态计算（排除本轮目标）、`--allow-destructive` 真正传入 apply-forward、空清单在 `set -u` 下不再 unbound。
- 遗留：生产仍有 23 条其他分支的 pending 迁移（`20261128010000`~`20261129240000`），本批一律显式 defer，需按各自分支节奏投放。

### 9.7 收尾（2026-11-29 晚）

- **删除门禁**：新增 `scripts/ci/check-migration-deletion.py` + `migration-deletion-allowlist.txt`，接入 pre-commit（`migration-deletion`）。`database/migrations`、`database/rollback`、`scripts/migration` 下出现 git 删除即阻断，改号/废弃须在 allowlist 写清理由。用 `e87b7bbc9` 实测命中其误删的 5 个文件。
- **生产二进制**：`build-prod-mac.sh build|deploy` 完成，产物 278,292,144 字节（旧 221,226,688），旧二进制备份 `bin/topems-server.bak-20261129-2313`。发布后 `/health`、`/api/server/health` 均 200，admin 登录 200，无租户头 `400 缺少租户上下文`、带头 200，RLS 语义 `0|0` / `5|7` 与投放时一致。
- **日志**：重启后新进程 0 条 ERROR；`server.err` 里的 `svc/rd/.../project_report.rs:140` panic 属 11-27 遗留（文件 mtime 停在 11-27 22:23），当前代码已按 `Option<i64>` 取值，不再触发。
- **待观察（非本批引入）**：`topems_shared_event` 1759 次 `XAUTOCLAIM 失败`（Redis 认证/流消费）、51 次「系统通道身份校验失败」，属基础设施配置面，建议单独立项排查。

### 9.8 Redis 僵尸消费者清理（2026-11-29）

- **现象**：生产日志 1759 条 `XAUTOCLAIM 失败 - Stream: ... timed out`；每个事件流消费组挂着几十个 `*-consumer-<uuid>`。
- **根因**：旧二进制消费者名拼随机 UUID，每次重启新建 consumer、永不过期。现行代码已是稳定名 `{service}-consumer`（`lib/shared-event/src/event/stream_subscriber.rs`），但历史僵尸仍在，XAUTOCLAIM 每轮都要扫这些空 PEL。
- **处置**：新增 `scripts/dev/prune-stale-redis-consumers.sh`，只删「名字以 UUID 结尾 + pending=0 + 近 10 分钟不活跃」的消费者（有未 ACK 消息的一律保留并打印）。生产删 24663 个（事件流 16479 + master_data 8184，0 错误），dev 删 13195 个，复扫均为 0。
- **结果**：生产 83 条流共 151+ 个消费者（每组 1 个）、内存 14.54M→13.58M、重启后 XAUTOCLAIM 告警 0；dev 9656→174 个消费者，`/health` 仍 200。
- **「系统通道身份校验失败」51 条**：最后一条停在 2026-11-28 05:06，属历史记录（mobile-service 冒用 service_token 申请 `mes:admin` 被拒），非当前活跃问题，保留在案。

### 9.9 清理动作常态化

- `scripts/deploy/build-prod-mac.sh deploy` 收尾自动执行 `prune-stale-redis-consumers.sh --yes`：每次换二进制顺手清一次历史僵尸，失败只记日志不阻断发布（脚本里 `|| log ...`）。
- 2026-11-29 23:30 用该链路发布第二版（278,457,776 字节，备份 `bin/topems-server.bak-20261129-2330`），清理步骤输出「83 条流，0 个可清理」——说明第一次清理已经把该清的清完，钩子本身工作正常。
- 发布后核验：进程 `bin/topems-server`（23:30:40 启动）、`server.out` 0 ERROR / 0 panic、重启后 XAUTOCLAIM 0 条、事件流消费者 151 个（每组 1 个）、`/health` 200、无租户头 `400` / 带头 `200`、语义 `0|0|452` → `5|7|452`（tenant 与 system 一致）。

### 9.10 生产 28–29 批次 23 条迁移一次性补投（2026-11-30）

生产账本水位 `20261201001000` 高于这批迁移，故全部走 `--apply-deferred <ver> --ticket PROD-BACKLOG-20261130`，按版本升序逐条投放：

`20261128010000`（hrm 月薪）→ `28120000`（mobile 用户设置）→ `28130000`（mobile 应用设置）→ `28140000`（wms 拣货策略）→ `28150000`（mes 异常规则）→ `28160000`/`28170000`（doc 协作锁 / 模板治理）→ `28180000`（ehs 同步明细）→ `28190000`（iam 会话吊销）→ `28200000`（mobile 审批增强）→ `29120000`（mobile 状态约束对齐）→ `29140000`（scm 比价可选）→ `29150000`（lims 维保外键）→ `29160000`（ehs 物料分类）→ `29170000`（finance 报表订阅）→ `29180000`/`29190000`（ehs 字典源 + 菜单种子）→ `29193000`（scm 询价供应商）→ `29200000`（scm 定标）→ `29210000`/`29220000`/`29230000`/`29240000`（scm 订单明细 / 请购关联 / 请购明细 / 合同供应商名）。

- 结果：**23/23 成功**，0 失败；`20261127000000` 之后无 pending（剩余 85 条是 11 月 3 日起的历史定向迁移，按锚点设计本就不投生产）。
- 抽样：`mobile.user_settings` / `mobile.app_settings` / `wms.picking_policy` 均已建；`scm.purchase_inquiries` 已有 `awarded_quote_id/awarded_supplier_id/awarded_at`；供应商物料菜单种子 1 行。

**途中发现并修掉的权限坑**：`/api/mes/anomaly/rules` 首次冒烟 500，日志 `permission denied for table anomaly_rules`。根因是生产迁移由超管 `xingzhai` 执行，新表属主是 `xingzhai`，而 `pg_default_acl` 只给 `topems_owner` 配了自动授权，`topems_app` 拿不到新表权限。处置：

- 新增 `scripts/migration/grant-app-role.sh`：全 schema `GRANT`（表/序列/函数）+ 给 `xingzhai` 补同样的 `ALTER DEFAULT PRIVILEGES`，幂等、只动授权不动 RLS；
- `build-prod-mac.sh deploy` 收尾自动调用，之后新对象自动授权；
- 生产实跑：授权前缺权限对象 0（说明本次已补全）、补后 0。

复测：`/api/mes/anomaly/rules`、`/api/scm/inquiries`、`/api/mobile/user/settings`、`/api/wms/picking/strategies`、`/api/finance/reports/subscriptions` 全 200，`/health` 200，近 300 行日志 0 ERROR。
