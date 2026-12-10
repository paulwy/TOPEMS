# 发布节奏 v4：开发直连生产快车道（2026-12-09 起）

> 取代 `docs/deploy/release-role-split-2026-12-08.md` §5 的「人工按需发布」节奏。
> 角色分工不变：**air 出包、xingzhai 只安装**；变的是触发方式与频率。

## 1. 结论

www.topmap.net 由 xingzhai 生产机直接对外，开发需要及时看到最新代码。发布从「攒够再手工发」改成：

- **提交即进队**：origin/main 有新提交就进入下一轮；
- **5 分钟一拍**：launchd 每 300 秒跑一次 `fastlane-release.sh --run`；
- **守卫拦截**：迁移、磁盘、限速、失败隔离任一条不满足就跳过，不让坏东西上线；
- **先冒烟再上线**：构建完成先在本机空库 + 备用端口起一次，`/api/server/health` 200 才允许上传；
- **前后端同一轮**：后端装完后，若本轮含 web 相关变更，自动构建并切换 `dist/current`（失败只跳过前端）；
- **安装仍是唯一入口**：`install-release.sh`（备份 → 重签 → DSN 断言 → 探针 → 自动回滚 → 记账）。

实测时延 ≈ 5 分钟轮询 + 20–25 分钟 release 构建（全量重编时 25 分钟，增量 5–10 分钟），**合并进主干后 25–35 分钟上线**，期间的新提交进入下一轮。

## 2. 节奏参数（可调，均为环境变量）

| 参数 | 默认 | 含义 |
|---|---|---|
| `TOPEMS_FASTLANE_MIN_INTERVAL` | 480s | 两次发布最小间隔；实际由构建耗时决定节奏（约 25 分钟一轮） |
| `TOPEMS_FASTLANE_MAX_PER_HOUR` | 6 | 每小时发布上限，防发布踩踏 |
| `TOPEMS_FASTLANE_TIP_AGE` | 0 | 合批冷却；提交持续不断时保持 0，按轮次快照发 |
| `TOPEMS_FASTLANE_MIN_FREE_GB` | 20 | air 磁盘水位门限 |
| `TOPEMS_FASTLANE_KEEP_PKGS` | 3 | 本地保留包数（生产端同样只留 3 包、前端目录同样只留 3 个） |
| `TOPEMS_FASTLANE_SMOKE_PORT` | 18199 | 启动冒烟端口起点；18199 被占用时自动顺延找空闲口，最多试 20 个 |
| `TOPEMS_FASTLANE_SMOKE_DB` | `topems_smoke` | 冒烟空库；不存在时自动建，不承载业务数据 |
| `TOPEMS_FASTLANE_WEB` | 1 | 是否跟随发布前端静态；0 = 只发后端 |

构建固定 `CARGO_TARGET_DIR=~/cargo-target/topems`，与其它工作树共用 release 缓存，避免每轮全量重编。

## 3. 闸门（脚本内逐条实现）

1. **暂停开关**：`~/topems-release/PAUSE` 存在即停。
2. **双层互斥**：air 本地 `run.lock`（含陈旧回收）+ 生产 `install-release.sh` 的 `release-lock`。
3. **生产版本可追溯**：读 `ops/release-ledger.jsonl` 最后一条的 `commit/revision`；不是 `origin/main` 祖先（分叉、回滚态、未知 commit）一律停。
4. **迁移闸门**：见 §4。
5. **磁盘/限速/小时配额**：任一不满足跳过并写 `status.json`。
6. **失败隔离**：构建或安装失败的 sha8 写入 `bad-shas.txt`，同一份代码不再自动重试，等新提交覆盖。
7. **产物新鲜度**：二进制 mtime 必须晚于本轮构建开始，避免误拿旧缓存。
8. **启动冒烟**：本机 `topems_smoke` 空库 + `127.0.0.1` 空闲端口（从 18199 顺延）起进程，180s 内 health=200 才继续（每 2s 探一次，进程提前退出即判启动崩溃）；启动失败即黑名单，不碰生产。端口全占 / 冒烟库连不上属环境问题，本轮卡住但不拉黑代码。

## 4. 迁移怎么处理

- 生产账本（`_sqlx_migrations` max）与构建树里的迁移文件比对，得到 pending 清单。
- **每一条 pending 先过破坏性 SQL 守卫**：`node scripts/ci/check-destructive-sql.mjs --check-file <f>`。
  - 全部通过（加表、加列、加索引、种子数据等）→ 自动应用：sha256 比对/上传文件 → 迁移前结构快照 → `migrate.sh apply --only <v>` → `deploy-record --kind migration`。
  - 任一条命中（DELETE/UPDATE/TRUNCATE/删列/改类型/DROP）→ **整轮停止**，状态记为 `destructive_migration`，等人走窗口。自动发布不越过迁移窗口。
- 迁移应用失败立即停止，不安装二进制；此时库可能半途，需人工按 `migrate.sh plan` 接着走。

## 5. 失败与回滚

- 构建失败：不进生产，sha 进黑名单，桌面通知。
- 冒烟失败：不打包、不上传、不装生产，sha 进黑名单，桌面通知；端口/库不可用则本轮 block，不拉黑。
- 安装失败：`install-release.sh` 用 `bin/topems-server.prev` 自动回滚并重启，探针复验，sha 进黑名单。
- 手工回滚（任一时刻）：

```bash
ssh topems-prod 'cd ~/topems/bin && cp -p topems-server.prev topems-server && \
  launchctl kickstart -k gui/$(id -u)/com.topems.server'
ssh topems-prod 'cd ~/topems && bash scripts/ops/deploy-record.sh --kind rollback --target <sha> --note "手工回滚：<原因>"'
# 停掉快车道，避免它 5 分钟后又把新版本装回去
touch ~/topems-release/PAUSE
```

## 6. 运维入口

```bash
# 只判定该不该发（不构建、不碰生产）
bash scripts/release/fastlane-release.sh --check

# 手动跑一轮
bash scripts/release/fastlane-release.sh --run

# 暂停 / 恢复
touch ~/topems-release/PAUSE && rm ~/topems-release/PAUSE

# 看状态
cat ~/topems-release/status.json
tail -50 ~/topems-release/fastlane.log

# 定时任务
launchctl print gui/$(id -u)/com.topems.release-fastlane | head -20
launchctl bootout   gui/$(id -u)/com.topems.release-fastlane   # 停用
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.release-fastlane.plist
```

## 7. 观察指标（每周看一次）

- 待发代差：`git rev-list --count <生产 sha>..origin/main`，常态应 ≤ 20。
- 发布成功率：`releases.log` 中成功条数 / 总轮次。
- 回滚次数与原因；同一 sha 反复失败说明主干门禁漏了。
- 构建耗时趋势（缓存失效、依赖膨胀会先体现在这里）。

## 8. 前端静态（已并入）

后端装完后执行，判定与顺序：

1. 读 `~/topems-release/last_web_sha`，与本轮基线 diff；`apps/web/`、`packages/`、根 `package.json`、`pnpm-lock.yaml`、`pnpm-workspace.yaml` 无变更则跳过。
2. 有变更：`pnpm install --frozen-lockfile --prefer-offline` → `pnpm --filter topems-portal build` → 产物必须含 `apps/web/dist/index.html`。
3. 打包成 `topems-web-<sha8>-<ts>/web`，上传 → 解到 `~/TOPEMS/dist/<name>` → `ln -sfn <name> current`（nginx root = `dist/current/web`）。
4. 切换后校验 `https://localhost/` 200，通过才写 `last_web_sha` 并 `deploy-record --kind web`；失败保留旧 `current`，只告警不回滚后端。
5. 生产端 `dist/` 只保留最近 3 个 web 目录。

## 9. 与既有约定的关系

- `docs/deploy/release-role-split-2026-12-08.md`：角色分工继续有效（air 出包 / xingzhai 安装 + 开发，禁止手工改 `bin/`）。
- `docs/deploy/部署登记与迁移单入口-2026-12-07.md`：动生产必须登记、迁移只走 `migrate.sh`——快车道内部代跑这两步，留痕格式不变。
- `docs/deploy/release-pipeline.md`：历史流程，已被本文取代。

## 10. 首次上线记录（2026-12-09）

| 时间 | 事件 | 结果 |
|---|---|---|
| 09:04–09:20 | 首轮：构建 `687b78c14`（907s）并安装 | 新进程启动 panic：`Overlapping method route GET /plugins/health`（hrm 聚合层重复注册）→ 120s 未就绪 → **自动回滚到 `72cf37add`**，BFF/nginx 恢复 200 |
| 09:25 | launchd 第二轮：基线 `52e6ae337` | 自动应用非破坏性迁移 `20261209130000`（nav 权限码），结构快照留底，迁移后构建 |
| 09:51 | 安装 `52e6ae337` | sha/来源/重签/DSN 全过，探针 BFF=200 nginx=200 menu=0；账本 + deploy-registry 双留痕；生产包清理到 3 个 |
| — | 根因修复 | `#1030`（`9987b9fff`）去掉重复插件路由，已在 `52e6ae337` 之前合入 |

首轮失败暴露的缺口是**运行时启动 panic 只能在安装后被发现**。已补上启动冒烟（§3 第 8 条）：
构建后先用 `topems_smoke` 空库 + `127.0.0.1` 空闲端口（18199 起顺延）起进程，health 200 才允许上传；同类 panic 从此挡在 air 上，不再需要生产探针+回滚兜底。首轮实测：18199 被旧冒烟进程占住时脚本跳过了冒烟，已改成顺延端口，不再允许静默跳过。
前端静态也已并入同一轮（§8），失败只跳过前端、不影响后端。

### 10.1 全链路实测（12:10–12:24）

| 阶段 | 实测 |
|---|---|
| 构建 | `5ce108d55`，651s（同机并发跑测试，负载 90+ 时耗时可翻倍） |
| 启动冒烟 | `topems_smoke@18200`，9s 内 `/api/server/health=200`（18199 被一台上一个本地服务占着，自动顺延） |
| 安装 | ledger `2026-12-09T12:23:32+08:00 5ce108d55`，探针/回滚未触发 |
| 前端静态 | `pnpm --filter topems-portal build`（74s），`current → topems-web-5ce108d55-20261209-122447`，`deploy-registry` 记 web 行，首页与 `assets/index-BL6E1qBc.js` 均 200 |

### 10.2 并发发布事故与处置

11:54 生产被另一路发布从 `b509893fb`（第 42 批）刷回 `177dc246f`（第 40 批，属祖先提交，版本回退），前端还停在 42 批产物上，出现短暂「前后端差 2 批」。
原因是同一台 air 上有第二个发布进程，用的还是旧版 8 阶段脚本、共享同一个构建工作树 `~/ws/topems-release`。

处置：
1. launchd 改为运行受控副本 `~/topems-release/bin/fastlane-release.sh`（`sync-from-pr.sh` 从 PR 分支同步），不再受仓库内文件被改写影响；
2. 安装后回读 ledger 最新 commit 与本轮目标比对，不一致即告警 + 桌面通知（可发现并行发布/被回滚）；
3. 12:23 一轮把前后端一起推到 `5ce108d55`，版本重新对齐。

遗留：仓库内 `scripts/release/fastlane-release.sh` 在 12:02 被另一个会话用旧内容覆盖过一次，运行态不受影响；PR 合并后以 tracked 文件为准，建议不要在同一台机器上再跑第二套发布脚本。

## 11. 防「旧版本覆盖」

旧内容覆盖有两个面：仓库里的脚本被别的会话写回旧版，以及生产版本被另一路发布刷回旧提交。三层收口：

1. **运行态与仓库文件解耦**：launchd 只跑 `~/topems-release/bin/fastlane-release.sh`，该副本由 `sync-from-pr.sh` 从 PR 分支同步，同步完加 `chflags uchg`（不可变标记），同用户也无法覆盖；要更新必须先 `chflags nouchg`，只能走同步脚本。仓库内 `scripts/release/fastlane-release.sh` 降级为源码，被写回旧版只影响阅读，不影响发布。
2. **脚本自证**：每轮启动记录自身 sha，与仓库内副本比对，不一致就写日志提示「以运行副本为准」，便于发现被覆盖。
3. **防回退闸门**：读生产账本后做双向祖先判定。`生产 ∉ 主干祖先` → 拒绝（分叉）；`主干 ∈ 生产祖先` → 说明生产装了主干之外的更新提交，本轮会把生产往回带 → 拒绝，确需降级才设 `TOPEMS_FASTLANE_ALLOW_DOWNGRADE=1`。安装后仍回读账本再比对一次，被并发写入立刻告警。

约定：同一台 air 只保留一套发布脚本和一个 launchd 任务；手工排障跑 `--check`，不要另起 `--run`（`run.lock` 只能挡住共享 `$DIR` 的实例）。

## 12. 冒烟判定：崩溃 vs 慢启动

13:00 那轮 `500c36ccf` 冒烟 65s 未就绪、stderr 为空，被按失败处理并拉黑。空 stderr + 进程仍在跑说明不是启动 panic，而是高负载下的慢启动（同机当时负载 90+，构建本身 24 分钟）。已改成区分两种：

- **进程已退出**：判启动崩溃，sha 进黑名单，不发布；
- **进程仍存活但 180s 未就绪**：判慢启动/环境抖动，本轮 block 不发布、**不拉黑**，等下一轮重试；
- 每轮 stderr 归档到 `~/topems-release/smoke/<sha8>.err`，事后可分辨 panic 原文。

### 12.1 冒烟被外部 pkill 误杀

按脚本参数手动复现时，`./topems-server` 启动 25s 后以 **退出码 137（SIGKILL）** 结束、stderr 为空；同一二进制改名成 `smokerun` 后 40s 内 `/api/server/health=200`，进程存活。结论：有另一路脚本按进程名 `topems-server` 清理残留（`pkill`/`stop-all` 一类），把冒烟进程一起杀了，脚本误判为「启动崩溃」并拉黑（`500c36ccf`、`1cd46d340` 两条都是假阳性，已移出黑名单）。

对策：冒烟二进制拷成 `topems-smoke-<sha8>` 再启动，名字不含 `topems-server`，外部按名清理不会再误伤；冒烟库也按 sha 隔离。
