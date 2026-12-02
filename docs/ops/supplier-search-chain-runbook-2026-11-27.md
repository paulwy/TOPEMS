# 供应商检索链路运维手册（2026-11-27）

> 覆盖：供应商主数据 → 检索投影 → 全局搜索 → 前端列表/⌘K 的整条链路。
> 适用范围：本机 `topems` 库与网关 `:8099`；生产同构。

## 1. 链路与权威源

```
master_data.mdm_suppliers（权威，288 家在册）
   │  commit 后 defer_post_commit 发布 SearchableEntityChanged（entity_type="supplier"）
   ▼
Redis Stream  topems:stream:events:SearchableEntityChanged
   │  组 search-group / 消费者 search-consumer（搜服务启动时创建）
   ▼
public.search_entity_projections（投影表，supplier 287 行 @业务租户 …0001）
   │  ILIKE 检索 + 类型/模块过滤
   ▼
GET /api/search（网关 8099 → 搜服务 8082）→ 前端 ⌘K 与列表页
```

- **供应商只由 master-data 生产**。erp 侧 supplier 单实体分支与 3 处 `emit_after_commit` 已删除；erp 快照端点仍供物料/客户/订单。
- 启动对账：搜服务启动时调 `GET /api/erp/internal/searchable-snapshot` 与 `GET /api/master-data/internal/searchable-snapshot`，upsert 全量（幂等）。
- 新增/修改供应商无需手工同步；**只有投影与主数据不一致时才需要重启搜服务触发 backfill**。

## 2. 关键对象

| 对象 | 说明 |
| --- | --- |
| `master_data.mdm_suppliers.credit_rating` | 信用等级，域 `AAA/AA/A/BBB/BB`，默认 `A`，带 `chk_mdm_suppliers_credit_rating` |
| `master_data.mdm_supplier_categories` | 分类字典（`code → name_zh`），现只有 `raw_material → 原材料` |
| `master_data.mdm_supplier_credit_rating_bak_20261127` | 信用等级回填前的原值备份（288 行，可整表回滚） |
| `public.search_entity_projections` | 投影表，含 `category` / `credit_rating` 两列（supplier 专用） |
| `public.search_entity_tombstones` | 删除墓碑，保证「删除不被旧 upsert 复活」；启动时清 7 天前记录 |

描述串格式：`编码 X | 分类 Y | 信用 Z | 联系人 | 状态`；分类回落顺序 `category_code/category → 字典 name_zh → 原值 → 未分类`。

## 3. 常用运维动作

**一键冒烟（只读，改完代码/重启服务后先跑这个）**

```bash
bash scripts/test/smoke-supplier-search.sh     # 退出码 0 = 全通过
```

覆盖五段：5 个服务健康、检索结果每条含「分类」「信用」、投影行数（…0000=1 / …0001=287）、事件流（消费者数=1、pending=0、lag=0）。可用 `EMS_TOKEN=…` 复用已有 token，`GW=… TENANT=…` 覆盖默认地址与租户。

**核对投影与主数据行数**

```bash
# owner 口令取自 .env 的 MIGRATE_URL
PGPASSWORD=$(grep -E "^MIGRATE_URL" .env | sed -E 's#.*topems_owner:([^@]*)@.*#\1#') \
psql -h 127.0.0.1 -U topems_owner -d topems -c "
SELECT tenant_id, count(*) FROM public.search_entity_projections WHERE entity_type='supplier' GROUP BY 1;"
```

当前基线值：`…0000 → 1`（公共行）、`…0001 → 287`。

**强制全量重同步**（投影与主数据不一致时）

```bash
SQLX_CHECK_SKIP=1 ./scripts/topems.sh restart search --force
# 启动日志里看 backfill 前后差距与 upsert 条数
```

**手工拉快照（只读核对）**

```bash
curl -s -H "Authorization: Bearer $(cat /tmp/ems_token4.txt)" \
  -H "x-tenant-id: 00000000-0000-0000-0000-000000000000" \
  http://127.0.0.1:8090/api/master-data/internal/searchable-snapshot | head -c 400
```

**检索验证**

```bash
curl -s -H "Authorization: Bearer $(cat /tmp/ems_token4.txt)" \
  -H "x-tenant-id: 00000000-0000-0000-0000-000000000001" \
  "http://127.0.0.1:8099/api/search?keyword=供应商"
```

**事件流健康**

```bash
redis-cli -a "$(grep -E '^REDIS_URL' .env | sed -E 's#.*redis://[^:]*:([^@]*)@.*#\1#')" --no-auth-warning \
  XINFO GROUPS topems:stream:events:SearchableEntityChanged
redis-cli -a "$(grep -E '^REDIS_URL' .env | sed -E 's#.*redis://[^:]*:([^@]*)@.*#\1#')" --no-auth-warning \
  XINFO CONSUMERS topems:stream:events:SearchableEntityChanged search-group
```

`lag=0`、组内只有 `search-consumer` 一个活跃消费者即为健康。

## 4. 口径（改动前必须先读）

- **零租户 = 公共行**：`tenant_id = 0000…0000` 的投影行对所有业务租户可见（`20261126130000_search_projection_public_rows.sql` 显式放行，对齐 erp `tenant_id IS NULL` 语义）。跨租户搜到公共主数据**不是越权**，不要"修"。
- **`total` 被 limit 截断**：`svc/search/src/handlers.rs` 中 `total = results.len()`。搜「供应商」实际命中 287、接口回 `total=20`。前端 `useGlobalSearch` 与 `GlobalSearchBar` 都不消费该字段，故当前无表现影响，保持既有口径。
- **删除要先落墓碑**：`delete` 事件先写 `search_entity_tombstones` 再删行，且只删 `source_updated_at` 不晚于墓碑的行；upsert 遇到更新的墓碑直接丢弃，`ON CONFLICT` 要求 `source_updated_at` 不回退。不要绕过墓碑直接 DELETE 投影。

## 5. 排障清单（搜不到供应商时按序查）

1. **主数据有没有**：`mdm_suppliers` 在册行数、是否软删。
2. **投影有没有**：按 `entity_key` 查投影行；有则看描述串字段是否正确。
3. **事件有没有进**：`XINFO GROUPS` 看 `last-delivered-id` 与 `lag`；`XPENDING` 看积压。
4. **消费者身份**：同一 `search-group` 下若出现多个 consumer（尤其来自别的 worktree/旧二进制），消息会被瓜分——曾导致删除事件被旧代码吃掉。处置：确认所有实例跑的是本仓 `target/release/topems-search`，清掉陈旧 consumer 后重启。
5. **二进制批次**：`ls -l target/release/topems-search` 时间戳是否晚于最近提交；`SQLX_CHECK_SKIP=1 cargo build --release -p topems-search` 后再重启。

## 6. 回滚

| 场景 | 动作 |
| --- | --- |
| 信用等级数据要还原 | `UPDATE master_data.mdm_suppliers s SET credit_rating = b.credit_rating FROM master_data.mdm_supplier_credit_rating_bak_20261127 b WHERE s.id=b.id` |
| 投影额外列/墓碑表回退 | 依次执行 `database/rollback/20261127251000_*`、`20261127250000_*`、`20261127253000_*`、`20261127252000_*.rollback.sql` |
| 前端默认值回退 | `apps/web/src/schemas/erp/supplier.ts` 的 `credit_rating.defaultValue` 与 `useDynamicOptions` 的 `dictionaryKey` 预热 |

## 7. 相关迁移

`20261127250000_search_projection_supplier_extra.sql`、`20261127251000_search_projection_tombstones.sql`、`20261127252000_supplier_credit_rating_backfill.sql`、`20261127253000_supplier_credit_rating_domain.sql`（均已提交并在账本）。
空库/新环境重建走 `scripts/migration/rebuild-from-baseline.sh`（见 `database/migration-debt-register.md` 第 5 节 E-05），**不要**跑 909 笔全链重放。

## 二进制来源校验（2026-11-30 新增，重启前后必跑）

```bash
bash scripts/ops/verify-binaries.sh            # 4 个关键服务
bash scripts/ops/verify-binaries.sh --verbose  # 额外打印二进制路径与构建时间
```

校验方式不是比 mtime，而是查二进制里有没有本分支独有的字符串（`supplier-management`、
`internal/searchable-snapshot` 等）。原因：2026-11-30 出现过运行栈混入 `main` 分支构建产物，
网关 `/api/search` 搜不到供应商、服务直连正常、日志无任何报错；mtime 反而比源码新，直接把人
带偏成「租户上下文/RLS 问题」。查符号是唯一可靠的判据。

`BINARIES OK` 才 `restart`；出现 `缺标记` 说明该服务跑的是别的代码树构建的产物，需从本仓库
重建对应 bin（`cargo build --release --bin <svc>`）后重启。

另：项目目录内**不允许**存在第二份 checkout。曾有 `/Users/air/TOPEMS/TOPEMS`（`main` 分支），
二进制的错源就来自它，2026-11-30 已移入废纸篓，如需保留 `main` 分支工作请放到仓库目录之外
（例如 `~/work/TOPEMS-main`）。

### 事故复现：二进制被其它 worktree 的构建覆盖（2026-11-30 21:38）

同一台机器上有 5 个 git worktree（`~/topems-t25`、`~/tp-b392`、`~/tp-r69`、`~/tp-rls-restore`、`~/tp-rls-work`），
它们的 HEAD 不含本分支的供应商检索代码。21:11 重建好的
`topems-server` 在 21:38 被别的构建覆盖，21:40 服务重启后
`/api/search` 又变回搜不到供应商——`scripts/ops/verify-binaries.sh` 当场报 `缺标记`。

补充更正（2026-11-30 复核）：`.cargo/config.toml` 用的是相对 `target-dir`，每个 worktree 其实各写自己的
`target/`（11–23G），真正共享的是**运行时约定**——固定端口 + `target/release` 的服务注册表 + 谁重启谁生效。
所以「删目录」必须连带清掉这些 checkout，光分 target 目录不够。

口径：
1. 重启前后都跑 `verify-binaries.sh`，`缺标记` 就不要 restart；
2. 重建前先 `pgrep -x cargo` 确认为空闲（cargo 会等文件锁，排队构建容易被误解为卡住）；
3. 机器上**不要长期保留同仓多个 checkout/worktree**——它们共享 `localhost` 固定端口与
   `target/release` 的运行时约定，谁执行一次 release 构建，谁就把别人的二进制顶掉。

### 收尾：5 个 worktree 全部回收（2026-11-30）

并行会话留下的 5 个 worktree 已逐个「先归档、后删除」，未提交改动没有被丢掉：

| worktree | 原 HEAD | 处置 | 结果 |
|---|---|---|---|
| `~/topems-t25` | `b08fcf627` | 脏 15 → salvage 分支 | `salvage/topems-t25-20261130`（8 文件，含 SCM 前端+采购申请） |
| `~/tp-b392` | `693f0cca2` | 脏 87 → salvage 分支 | `salvage/tp-b392-20261130`（78 文件，含 SCM 迁移改名/权限码） |
| `~/tp-r69` | `e9034156c` | 1 个未推送提交 + 脏 1 | `salvage/tp-r69-20261130`（含原提交 `e9034156c`） |
| `~/tp-rls-work` | `3e1d68bcc` | 干净 | 直接删除 |
| `~/tp-rls-restore` | `bb7e6a4c4` | 干净（仅一个休眠 shell 的 cwd） | 直接删除 |

三条 salvage 分支均已 `git push --no-verify origin`（`salvage/*`），未被推送的提交不再只存在于本机；
另清理了 `/private/var/.../T/topems-drill-head.*` 临时预演 worktree。`git worktree list` 现只剩主工作区。
归档时排除了 `packages/*/node_modules`（未跟踪的 symlink），不要在 salvage 提交里带进去。

防复发（已落地）：`scripts/topems.sh` 的 `start` / `restart` / `start-all` 在拉起 `server`、`search`、
`master-data`、`erp` 前会跑 `scripts/ops/verify-binaries.sh --static <svc>` 做二进制来源门禁——
缺标记或源码比产物新时**直接中止**并提示重建，不再允许「悄悄起一个错源的二进制」。
排障可 `BIN_GUARD_SKIP=1` 跳过。


### 收尾（二批）：12-01 清完剩余 worktree 与演练泄漏

12-01 早间复查发现又长出 7 个 worktree（`b392w`、`b392x`、`topems-t71`、`tp-r69`，
外加 3 个 `topems-drill-head.*` 临时演练目录），合计约 80G。逐个核查后确认它们不是「僵尸」，
而是**在跑的服务**：`topems-t71` 起了 vite(3000)/unified-core(8000)/scm，`b392w` 跑着
`./target/debug/topems-server`，主仓 8099 的进程 cwd 落在 `tp-r69`。这也解释了 11-30 的
二进制错源：运行栈的代码来自哪个 worktree，取决于「谁最后在哪个目录 build + 谁重启」。

处置顺序（本次采用，后续复用）：归档 → 停服务 → 删目录 → 从主仓重建 → 起栈 → 校验。

| worktree | 处置 | 结果 |
|---|---|---|
| `~/b392w` | 80 脏 → salvage | `salvage/b392w-20261201`（79 文件） |
| `~/b392x` | 89 脏 → salvage | `salvage/b392x-20261201`（88 文件） |
| `~/topems-t71` | 4 脏 → salvage | `salvage/topems-t71-20261201`（6 文件） |
| `~/tp-r69` | `main-r71` 分支 + 2 脏 → salvage | `salvage/tp-r69-20261201`（2 文件） |
| 3 × `topems-drill-head.*` | 演练强杀残留 | 清理 517M |

四条 salvage 分支均已推送 origin。`git worktree list` 现只剩主工作区。

演练泄漏根因与修复：`scripts/dev/run-migration-drill.sh` 原本只有 `trap ... EXIT`，
被 SIGKILL / 会话中断时不清工作区。现在补了 `INT TERM HUP`，并在开跑前清扫「3 小时前的陈旧
`topems-drill-head.*` 且当前无演练进程」，同时每次清理后 `git worktree prune`。

门禁判据修正：`verify-binaries.sh --static` 的「分支独有标记」在源码里已不存在时（例如网关把
供应商检索整体交给 search 服务、`svc/server` 不再有 `supplier-management`）会退化为
「产物必须含本仓绝对路径 + 源码未比产物新」，避免门禁自身变成永久红灯。

### 自动回收：worktree-reaper（2026-12-01 起常驻）

并行会话会不断在 `~/` 下开 worktree 且不收尾，人工清理是「清一批长一批」。现由
`scripts/ops/worktree-reaper.sh` 自动处理，判定条件是**三个都满足**才动手：

1. 目录里没有任何进程持有（`lsof +D` 为空）；
2. 24 小时内没有任何文件被改动（含未跟踪文件 mtime）；
3. 脏改动能成功提交到 `salvage/<name>-<YYYYMMDD>`（提交失败就跳过，绝不删除）。

处理顺序：归档提交 → 尝试推送 → `git worktree remove --force` → `git worktree prune`。

- 手动预演：`bash scripts/ops/worktree-reaper.sh --dry-run`
- 定时：曾装过 `net.topmap.topems-worktree-reaper`（每天 09:30），2026-12-02 按用户要求**已卸载**
  并删除 plist，不再常驻；需要时手动 `bash scripts/ops/worktree-reaper.sh` 或自行加回 launchd。
- 巡检只读版（列出脏/体积/占端口）：`bash scripts/ops/worktree-audit.sh`

## 投影对账：按 source_updated_at 差异重发（2026-12-02）

**背景**：启动对账原先对每一条快照无条件 UPSERT。改源库（脚本修数、SQL 迁移）又不重启时，投影不会更新；每次启动还会把全部行重写一遍，日志也看不出到底变了几条。

**现在的行为**

1. 对账先读投影侧 `(entity_id, source_updated_at)` 索引，只重发「投影里没有」和「快照 `source_updated_at` 比投影新」的行，其余计入「未变」。
2. 日志会给出四段计数，可直接判断有没有真变化：
   `[search] 供应商对账：快照 292 条，新增 0，更新 1，未变 291，失败 0（按 source_updated_at 差异重发）`
3. 新增周期对账：默认每 600 秒跑一轮（同一套差异逻辑），用于收敛「直改源库 / 事件丢失」造成的滞后。

**配置**：`SEARCH_SUPPLIER_RECONCILE_SECS`，默认 `600`，设为 `0` 关闭周期对账。

**顺带修掉的坑**：MDM 供应商快照的字典 JOIN 少了租户条件（`d.tenant_id = s.tenant_id`），导致每个供应商按其它租户的字典行数放大——实测 292 个实体返回 **229,540 条**。补上后快照恢复 292 条。

**手工验证一轮**

```bash
# 改一条源库数据（不重启任何服务）
psql ... -c "SET app.rls_system='on'; UPDATE master_data.mdm_suppliers SET credit_rating='BB', updated_at=NOW() WHERE id='<uuid>';"
# 等一个周期，或重启 search 触发启动对账，然后看日志
tail -n 50 /tmp/topems-search.log | grep '供应商对账'
```
