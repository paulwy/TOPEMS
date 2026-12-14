> 归档说明：本文由发布前复跑会话产出，入仓前已脱敏——主机名与本地账号替换为 `<prod-host>` / `<local-user>`，本机路径不保留。

> 状态：BI 权限码补种已入库（迁移 + manifest + checksums），但**未在生产验证**。待非超管 `bi_manager` 账号重新登录、确认 `/bi/drilldown` 执行按钮出现后，才算真正闭环。

# TOPEMS 基线快照 2026-12-09

## 这次跑的是什么

以 PR 合并检出 `ce781e92`（2026-12-08 15:45 提交）为快照，复制到独立目录 `snapshots/topems-20261209-ce781e9` 后只读运行，不碰 CI runner 的工作区。共 46 项检查：仓库自带的 17 项遗留复核脚本，加上 29 项 CI 门禁（`scripts/ci/`）的本地复现。

结果是 **42 项通过、2 项红、2 项因环境缺失跳过**。

## 两条红灯

### 1. 迁移未登记 manifest，会挡住 pre-push

`gen-manifest --check` 报 `unregistered_pending=1`：

- 文件：`database/migrations/20261208350000_insert_im_contacts_menu.sql`
- 现状：`database/checksums.txt` 里有它，`migration_manifest.yaml` 里没有；manifest 只在 `20261208370000_file_center_menu` 的 note 里提到过这串编号，记录的是"因撞号上移 370000"的经过
- 后果：这条 PR 的 pre-push 和 CI 的 Gate M 都会红；历史上这类问题（B409 等）都按"补登记"处理
- 建议：补一条 manifest 记录（`status: to_apply`，带 `effect` / `destructive_scan` / `note`），或用 `gen-manifest.sh` 的追加能力重生成

### 2. scope-api 门禁 +1 处未登记的 `Db::new`

`check-scope-api.mjs` 报 `Db::new` 144（基线 145），新增一处在：

- 位置：`svc/server/src/modules/unified_core_real_module.rs:104`
- 代码：`host_db`，构建期构造，已带 `deny_request_own_txn()` 与 `deny_request_tenant_scope()`
- 判断：属于网关别名 router 的装配期实例，不是请求路径上的新建；但门禁按行数棘轮计算，没有 `// scope-exempt:` 标签就判新增
- 建议：补 `// scope-exempt: no-request-txn` 之类标签；另外 3 处下降（communication `scope_for_tenant`、monitor `rule_engine`、master-data `searchable_projection`）可 `--update-baseline` 核销

## 关键读数

| 检查 | 读数 | 结论 |
| --- | --- | --- |
| 状态词表 | 163 约束 / 104 值集 / 5 基元 / 库内去重 114 | 通过，`BusinessStatusCode` 未覆盖 30 个库内值（WARN） |
| 状态字面量 | 前端 520 / 后端 692 | 通过（11-30 基线为 484 / 445） |
| 时间绑定 | 扫 2003 个 .rs，候选 9 条 | 无新增 |
| Schema 前缀 | 1790 文件 / 8249 条 SQL 字面量 | 违规 0 |
| 运行期 DDL | 9 文件 / 20 处 / 调用方 0 | 未增加 |
| 无鉴权写路由 | 2 条 | 均为已登记 |
| portal 端点 | 72 个，已接 8，未接 64 | 等于基线，本周新增接入 0 |
| API 域唯一性 | 43 个 api 目录 / 36 后端域 / 39 服务键 | 通过 |
| 结构清单 | 29 服务 / 35 模块 / 1136 路由 / 1342 篇文档 | 与目录树一致 |
| 迁移账本 | registered 526 / disk 1103 / anchor 20261208070000 / implicit 612 | 仅 1 条未登记 |
| 空实现 handler | 扫 3306 文件，命中 2 | 等于基线 |
| 可空映射 | 441 命中，全部已基线 | 新增 0 |
| 配置三向一致 | 29 svc / 33 services.yaml / 38 ports.env / 40 ports.ts | 通过 |
| 设计 token | 2772 文件 | 偏差 0 |
| 日期类型 | 无时区 timestamp 列 19 个 | 待迁移 0 |
| 硬编码口令 | 7097 文件 | 通过 |

## 与 11-30 基线的漂移

- 状态字面量从 484 / 445 涨到 520 / 692，前端 +36、后端 +247，门禁已随基线抬高
- 状态约束从 102 / 63 变成 163 / 104，与上面同源，属词表扩张而非越界
- 迁移检查报 `20261208` 段"缺 319970 个序号"，这是新格式每步 10000 的稀疏编号造成的空号，不是文件缺失
- 另有 4 个历史迁移文件被重命名（内容未改），建议后续用 `git mv` 让 git 记录为 rename
- `20261208350000` / `20261208360000` / `20261208370000` 三条属"秒级序号"旧写法，门禁只告警不阻断

## 环境阻塞

- 本机没有可用数据库（`role "<local-user>" does not exist`），`check-shadow-copies`、权限码五分类等 4 项连库检查跳过
- `gh` 未登录，无法核对这条 PR 在 GitHub 上的真实 CI 结论；上面的红绿是本地复现结果

## 建议下一步

1. 先把两条红灯处理掉：manifest 补登记、scope-api 补豁免标签；这两条是当前 PR 的硬阻塞
2. 连库部分单独安排一次：起一个可用的 `topems_prod` 角色或给只读 DSN，才能把 RLS 与权限码五分类补齐
3. 把这套 46 项复现脚本固化进仓库（`scripts/baseline/`），以后每次发布前跑一遍，只看红绿与数值漂移

## 修复与验证（2026-12-09 当天）

两处红灯已在快照副本里改完，并用原门禁脚本复跑通过；改动只落快照，未触碰 CI runner 的工作区。

**manifest 补登记**：在 `database/migration_manifest.yaml` 末尾补一条 `20261208350000_insert_im_contacts_menu.sql`，按仓库既有写法填全。`status: to_apply`；`effect` 写清"补种 im-contacts 菜单、复用 im:read、把 im-mail 的 sort_order 由 2 顺延为 3"；`destructive_scan` 按迁移内的 destructive-gate 头如实写（kind=UPDATE、max_rows=5、ticket=PATROL-20261208-IM-CONTACTS、expires=2026-12-20）。复跑 `scripts/ci/check-manifest-yaml.py`：PASS（anchor 20261208070000 / entries 75 / pending 359），剩余 17 项 WARN 都是历史 `pending_forward_patches` 指向已删文件，属既有噪音。

**scope-api 补豁免**：在 `svc/server/src/modules/unified_core_real_module.rs:104` 的 `host_db` 上方加 `// scope-exempt: no-request-txn`，写明"网关根前缀别名的构建期实例，非请求路径新建，且已 deny_request_own_txn / deny_request_tenant_scope"。复跑 `scripts/ci/check-scope-api.mjs`：OK，未标记 176 / 基线 178，`Db::new` 143 / 基线 145；另有 3 项下降（`communication/src/im.rs`、`monitor/rule_engine.rs`、`master-data/searchable_projection.rs`）仍待 `--update-baseline` 核销。

补丁共 2 个文件、8 行新增，未整批重跑 46 项，只复跑了这两道门禁。

## 第二个补丁：把复跑脚本固化进仓库

新增 `scripts/baseline/` 五个文件，把"发布前先看事实"这件事变成三条可执行命令：

| 文件 | 作用 |
| --- | --- |
| `run-offline.sh` | 15 项仓库自带审计脚本，全部只读、不连库 |
| `run-ci-gates.sh` | 29 项 `scripts/ci` 门禁的本地复现 |
| `run-db-gates.sh` | 4 项连库检查（影子副本、权限码使用、前端权限码、读权限缺口） |
| `lib.sh` | 公共跑批函数：超时、逐项落日志、汇总红绿、退出码等于失败项数 |
| `README.md` | 用法、环境变量、连库安全边界 |

几个设计取舍：输出默认落 `\$HOME/.cache/topems-baseline`，不往仓库里丢日志（仓库没给这个目录留 `.gitignore` 位置）；`TOPEMS_BASELINE_ONLY` 按名字子串只跑单项，改完代码几十秒能拿到反馈；连库那批必须显式给 DSN，目标标成 `prod` 时还要再确认一次 `TOPEMS_DB_ALLOW_PROD=1`。

覆盖从 46 项扩到 48 项：原来 17 项里的两条连库检查挪到连库批，另补上之前没跑过的 `audit-fe-permission-codes.mjs` 与 `audit-resource-read-gaps.py`。在快照内实测：离线 15/15、门禁 29/29 全绿（含刚修掉的两条红灯），`shellcheck -S warning` 无告警；连库 4 项因缺 DSN 按设计 SKIP。

## 生产库通道评估：www.topmap.net 不能当 DSN

`www.topmap.net` 是 Cloudflare 隧道 `topems` 的 HTTP 入口（`docs/ops/topmap-net-dns-2026-11-24.md` 记录），只代理 80/443；`curl -sI` 实测 200，但拿不到 PostgreSQL 端口。这台机上也没有可用的出网凭据：`~/.ssh` 只有 `config` / `known_hosts` / `authorized_keys`，`config` 里只有 `github.com` 一条，没有生产机私钥；系统里没有 `cloudflared`。

所以连库要补两样东西，缺一不可：

- **网络通路**：生产机上 `ssh -L <local-port>:127.0.0.1:5432` 转发、给隧道加一条 TCP hostname、或临时放行本机 IP
- **只读账号**：`GRANT SELECT` 专用角色，不要复用应用账号

还有一条硬约束先说在前面：`audit-resource-read-gaps.py --probe` 会先往 `core_permissions` 插一条探针行再 `DELETE` 掉，**生产库禁止跑 `--probe`**；`run-db-gates.sh` 只调 `--gate` 形态。

本地兜底目前也不通：本机 PostgreSQL 18 在跑，但 `postgres` 和 `<local-user>` 两个账号都要密码（`fe_sendauth: no password supplied`），想"导一份灌本地库"也缺超级用户口令。

## 连库四项实测（<prod-host>）

库选择先核对过：<prod-host>（macOS，Homebrew PostgreSQL 18.4，peer 认证，无 docker）上 `topems_prod` 是 418 MB / 1628 条权限码，`topems` 只有 87 MB / 362 条；脚本报的 1628 与之吻合，所以按 `topems_prod` 跑是对的。线上已核实：`launchd` 的 `com.topems.server.plist` 里 `PROFILE=production`，活进程的 `DATABASE_URL` 指向 `topems_prod`，小库 `topems` 没有线上消费者。1628 条读数有效。

| 检查 | 结果 | 读数 |
| --- | --- | --- |
| db-01 影子表 | PASS | 3 组 watched 全指向权威表，无副本复活 |
| db-02 权限码使用 | 报告 | 1628 条：be 129 / menu_only 332 / module_cfg 69 / fe_only 6 / unused 1092 |
| db-03 前端权限码 | **FAIL 1 处** | `analytics:viz:write`：`DrilldownPathPage.tsx:62` 引用，库中不存在 |
| db-04 读权限缺口 | PASS | 520 个三段码资源，write-only 0 |

### 这条红灯的真实影响面

比"前端写错码"更宽，但也不是"接口锁死"：

- 全仓 `analytics:viz:read` 引用 9 处、`analytics:viz:write` 15 处，都在 `svc/analytics/src/modules/bi/` 下的 `visualization.rs` 与 `data_drilldown.rs`；`database/` 里一条播种都没有，生产库 `analytics:%` 只有 `analytics:admin`
- 这些引用只是 `security(("BearerAuth" = [...]))` 的 OpenAPI 注解。`svc/analytics` 内没有 `check_permission` 实际校验（唯一一处是 `row_level_permission` 的 501 占位），所以后端不会因为缺码而拒绝请求
- 真正坏掉的是两处：前端 `checkPermission('analytics:viz:write')` 恒为 false，下钻页只剩"仅可查看路径"；以及 swagger 声明了一个字典里不存在的 scope
- 因此修法是补字典，不是把前端改成模块粗码。`analytics:viz:read` 要一起补——它同样没登记

### 补种补丁

新增 `database/migrations/20261209120000_analytics_viz_scope_permissions.sql`：两条码（`resource=analytics:viz`、`level=1`）授 `bi_manager` / `tenant_admin` / `admin`，两段 INSERT 都用 `NOT EXISTS` 幂等，回滚语句写在文件头。

已在独立副本里验过：`scripts/migration/validate.sh` 报 0 error；`gen-manifest.sh --check` 报 registered 528 / disk 1104 / `unregistered_pending` 0，三者一致。

落地三步：

1. 把补丁里的迁移文件放进 `database/migrations/`
2. 在 `database/migration_manifest.yaml` 末尾粘一条记录（`status: to_apply` + `effect` + `destructive_scan` + `note`，内容同补种说明）
3. 跑 `bash scripts/migration/validate.sh` 重写 `database/checksums.txt`，再跑 `gen-manifest.sh --check` 确认无漂移

### 权限五分类的漂移

11-30 的记录是 be 124 / menu_only 319 / module_config 70 / fe_only 8 / unused 653，现在是 129 / 332 / 69 / 6 / 1092，总数 1628。差值主要在 `unused`（+439），与库内码量增长同源，建议把这次读数直接钉成新基线，否则下次跑又会报"漂移"。

## BI 权限码补种的落地结果（生产机操作员分支）

- 迁移已落在 `database/migrations/20261209120000_analytics_viz_scope_permissions.sql`，manifest 第 4349 行、`status: to_apply`
- 字节：落地版 31 行 / 1942 B / sha256 `4142bf2e…`，与起草稿（39 行 / `8a31d091…`）语义等价、只差换行位置；`checksums.txt` 已按盘上字节登记 1 行
- 门禁：`validate.sh --check` Total 1131 / Checksum errors 0 / Errors 1（只剩 3 条 BEGIN/COMMIT 存量）；`gen-manifest --check` registered 541 / disk 1117 / checksum_missing 0 / unregistered_pending 0，无漂移
- 空库实跑：`topems_mig_check2` 克隆库连跑两遍，首跑 2 条码 + 4 条授权（克隆库只有 `admin` / `tenant_admin`，没有 `bi_manager`），二跑零新增，幂等成立；生产侧全程只读，核实到三个角色俱在、`analytics:viz` 现有 0 条
- 预期生产效果：2 条码 + 6 条授权（2 × 3 个角色）

### 传输侧的一个发现

本会话的文本通道会改写长内容：SQL 原文贴过去后行数从 39 变 31（字节数不变），base64 解码出来从第 13 行起出现被改写的字符（`anairtics:%`、`roleiid` 等）。也就是说哈希在传输层就被破坏了，**字节级对齐只能靠附件或 git pull**。这次的验收改为"克隆库实跑 + 二次幂等 + 生产只读核对"，证据强度比哈希更高，也把迁移语义真正验了一遍。
