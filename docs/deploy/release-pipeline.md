# TOPEMS 发布流程（airdeair 构建 → xingzhai 生产机安装）

> ## ⚠️ 已废弃（2026-12-02 起）
>
> **发布链路已从 air 迁到 xingzhai**，本文所述"air 构建 → xingzhai 安装"不再适用，仅作历史留痕。
>
> - 现行方案：`docs/deploy/release-role-split-2026-12-02.md`（角色契约、脚本、根因、执行结果）
> - 出包：`/Users/xingzhai/topems/scripts/release/build-release.sh`（含 A0/A1–A7 断言）
> - 安装回滚：`/Users/xingzhai/topems/scripts/release/install-release.sh <pkg.tar.gz>`
> - air 侧旧 `scripts/release/build-release.sh` 已加拒绝运行守卫（exit 3）
>
> 为什么反转原"生产机不构建"原则：① 不启用 CI 出包时，air 成为单点（合盖即不能发）；
> ② xingzhai 本身就是开发机，"生产机纯度"论据已不成立；③ air 磁盘最紧张，再养一份 target 最不划算。
> 隔离方式由"机器隔离"降级为"工作树隔离 + 共用 target"。

> 生效场景：main 有代码更新需同步到 xingzhai 生产环境时的**标准升级通道**。
> 原则：**生产机不构建、不拉源码构建**——airdeair 侧构建 arm64 交付包，xingzhai 侧只做替换与校验（生产机无 Rust 工具链依赖，降低环境风险）。
> 同架构前提：airdeair 本机 `uname -m` = `arm64`（与 xingzhai 回报一致）；若未来生产机换架构需交叉编译（另议）。

## 0. 前置检查（每次发布）

- [ ] `git status` 干净、已在 main 最新（`git fetch origin && git reset --hard origin/main` 仅限确认无误的 commit）
- [ ] 门禁绿：`cargo check --workspace`（SQLX_OFFLINE）、`tsc --noEmit`（前端若发布）、validate.sh 0 errors
- [ ] 含新迁移？→ 走 §4 迁移面流程（**生产禁 sqlx migrate run**，DDL 双轨治理约定）

## 1. airdeair 侧：构建交付包

```bash
cd /Users/air/TOPEMS
./scripts/release/build-release.sh            # 默认输出 ~/topems-release/
# 产物：topems-server-<version>-<ts>.tar.gz + .sha256 + VERSION（commit/arch/时间）
```

校验包内容：`tar tzf <pkg>.tar.gz` 应含 `topems-server`、`VERSION`、`README.txt`。

## 2. 交付到 xingzhai

```bash
# 任一方式（凭据/通道按现有约定）：
rsync -avzP ~/topems-release/topems-server-*.tar.gz xingzhai@<host>:~/topems/releases/
# 或 scp；到达后核对 SHA256：
shasum -a 256 <pkg>.tar.gz   # 与本机 .sha256 一致
```

## 3. xingzhai 侧：安装（免构建替换）

```bash
cd ~/topems/releases
tar xzf <pkg>.tar.gz && cd <pkg>
# ① 校验与现有版本
cat VERSION
file topems-server                    # 应 arm64
shasum -a 256 topems-server           # 与 airdeair 侧核对（可选）
# ② 备份当前二进制（回滚锚点）
cp ~/topems/bin/topems-server ~/topems/bin/topems-server.prev
# ③ 替换 + 重启（重启必须持发布锁，别直接 kickstart）
cp topems-server ~/topems/bin/topems-server
bash ~/topems/scripts/ops/restart-prod.sh --reason "安装 <pkg>"
# ④ 探针
sleep 2
curl -fsS http://127.0.0.1:8099/health && echo " BFF OK"
curl -fsS https://localhost/health --insecure && echo " nginx OK"
```

### 3.1 `releases/` 保留策略

`install-release.sh` 装完会自动调 `scripts/release/prune-releases.sh`：默认留最近 3 份（解包目录 + `tar.gz` + `sha256` 成组删除），并始终保留 `ops/release-ledger.jsonl` 里正在跑的那一份。

```bash
bash scripts/release/prune-releases.sh --dry-run      # 先看计划
bash scripts/release/prune-releases.sh --keep 3       # 真删
TOPEMS_KEEP_RELEASES=5 bash scripts/release/install-release.sh <pkg>   # 改安装时的份数
```

`RELEASES.md`、`VERSION`、`w7b4_mfg_*` 这类非发布名条目不参与清理。

## 4. 前端发布（`publish-web.sh`）

前端不随二进制包走，单独发。入口只有一条：

```bash
cd ~/topems
bash scripts/release/publish-web.sh                 # 从 HEAD 构建并发布
bash scripts/release/publish-web.sh --prebuilt <dir> # 用现成产物
bash scripts/release/publish-web.sh --dry-run        # 只打印计划
```

- 目录固定 `dist/topems-web-<9位sha>-<YYYYMMDD-HHMMSS>/web`，`dist/current` 指向上面的目录，nginx 的 `root` 是 `dist/current/web`。
- 与 `install-release.sh` / `restart-prod.sh` 共用 `~/.topems-release.lock`；拿不到锁 `exit 3`，不排队。
- 发布后自动核对：站点 200 且线上 `index.html` 与落盘逐字节一致，不一致回滚 `current` 并 `exit 1`。
- 旧目录默认保留 3 个（`--keep N` 可改），只清理 `topems-web-*`，永远跳过 `current` 指向的那个。
- 默认拒绝在 `HEAD != origin/main` 或 `apps/web` 有未提交/已暂存改动（`git status --porcelain -uno` 非空即算）时构建（`--allow-non-main` 可越过）。手工发版前先 `git fetch && git status`。
- 前端回滚：`bash scripts/release/rollback-web.sh`（自动挑最近一份验真通过的脚本发布版本；`--to <目录名>` 指定版本，`--dry-run` 预览）。`dist/current` 的改写只经 `switch-web-link.sh`（`publish-web.sh` / `rollback-web.sh` 调用，二者均持发布锁），禁止手工 `ln -sfn`。
- **手工切 `dist/current` 视为发布事故**：2026-12-11 出现两次（03:16、16:33），都没有 `VERSION`、也没有 `logs/web-release.log` 记录，线上跑的是哪份代码查无凭据。判据与兜底：`bash scripts/release/verify-web-release.sh` 检查「指针 → 目录 → VERSION(name/sha) → 发布/回滚日志 → index.html」五环，`health-gate.sh` 每 30 分钟调一次；不合规时默认先由 `rollback-web.sh` 自愈回滚到上一份可用版本（`TOPEMS_WEB_AUTO_HEAL=0` 关闭自愈，只告警），自愈仍失败才 FAIL；`publish-web.sh` 自己在 `publish done` 之后也调同一个脚本自证（`--expect-sha`）。真要应急手工切，切完立刻补一次脚本发布并接受健康门禁告警。
- `scripts/deploy-prod.sh --frontend` 在本机模式下**直接转交** `publish-web.sh`（不再自行 sed nginx root）；只有 `PROD_HOST` 非空时才走原来的 ssh + rsync 路径。

## 5. 迁移面（仅当新版本含迁移）

- **生产禁 sqlx migrate run**（治理定案：迁移由迁移链逐条执行 + checksum 登记）。
- 流程：将新增迁移文件（`database/migrations/<新文件>.sql`）随包或另行交付 → 在 xingzhai 上按迁移链顺序手工执行 → 校验 `validate.sh` 0 errors → 再启动新二进制（启动会检查迁移版本）。
- 含回滚性变更（删列/改类型）时：先 `pg_dump`（见 macos-production-ops.md §2 备份）再执行。

## 6. 回滚

```bash
# 二进制回滚（迁移未执行时）
cp ~/topems/bin/topems-server.prev ~/topems/bin/topems-server
bash ~/topems/scripts/ops/restart-prod.sh --reason "回滚到 .prev"
# DB 变更不可逆时：先恢复备份再回滚二进制（顺序不可反）
```

## 7. 回报模板（xingzhai → airdeair）

```markdown
## 版本升级回报（<日期>）
- 升级版本/commit：<VERSION 内容>
- 迁移：<无 / 执行了哪些，validate 结果>
- 替换结果：<bin 替换 + 重启完成>
- 探针：BFF health <code> / nginx health <code>
- 回滚锚点：<.prev 时间>
- 异常：<无 / 描述>
```

## 8. 与既有文档关系

- 日常运维/备份/证书/外网：`docs/deploy/macos-production-ops.md`
- 首装部署（一次性）：`docs/deploy/xingzhai-ai-runbook.md` + `docs/deploy/macos-deployment.md`
- 本文件只负责**版本升级循环**；首装后的一切代码更新均走本流程。
