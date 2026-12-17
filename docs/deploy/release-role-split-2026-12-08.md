# 发布角色再调整（v3）：air 出包 / xingzhai 只安装 + 开发

> 生效时间：2026-12-08 06:20
> 取代：`docs/deploy/release-role-split-2026-12-02.md`（v2，xingzhai 出包）与
> `docs/deploy/notice-xingzhai-role-split-2026-12-04.md`
> 触发：2026-12-08 06:05 发布 `2ca3c6f0c` 前后做的两台机器核查（`docs/audit/2026-12/20261208-release-env-audit.md`）

## 1. 结论先行

**xingzhai 降级为「生产运行 + 安装 + 开发」，不再出包。出包回到 air。**

| 角色 | 归属 | 说明 |
|---|---|---|
| 生产运行 | xingzhai | `bin/topems-server`，launchd `com.topems.server`，127.0.0.1:8099 |
| 出包 | **air** | 本地 `cargo build --release -p topems-server`，打包 + sha256 + scp |
| 安装/回滚 | xingzhai | `scripts/release/install-release.sh`（唯一入口） |
| 开发 | xingzhai + air | 两机都可写代码；xingzhai 的开发边界见第 4 节 |

## 2. 为什么推翻 v2

v2 的三条论据在 12-08 的现场都不成立或已被改写：

| v2 论据 | 12-08 现场 |
|---|---|
| 「xingzhai 出包可共用 target，零增量磁盘」 | `~/topems/target` 已 8.7G，且 12-07 之后所有实际发布的包都不是它出的 |
| 「xingzhai 出包避免 air 单点」 | `~/topems-build` 这个 v2 的构建工作树**根本不存在**，`build-release.sh` 从未真正跑起来；实际每次都回到 air 构建 |
| 「air 磁盘紧张（91%）」 | air 已回到 160G+ 可用，磁盘不再是约束 |
| — | xingzhai 是同机多会话（核查时另一个 agent 会话正在对 8099 探针），在那里全量构建会直接挤压线上服务 CPU/IO |

一句话：v2 规定的出包链路没有落地，而 air 出包每次都能成，规则应当向事实收口，而不是继续让文档与现场相反。

## 3. 已落地的改动（2026-12-08）

1. **`build-release.sh` 加守卫**：顶部 `set -euo pipefail` 之后直接 `exit 3`，提示「出包请在 air 侧构建后 scp 安装」。确需本机构建时显式置 `TOPEMS_ALLOW_LOCAL_BUILD=1`。实测 `--check` 也被拦（符合预期）。
2. **`install-release.sh` 加包来源校验**（软校验，不阻断）：读包内 `VERSION` 的 `commit=`，在本机仓库里查该 commit 是否存在、是否是 `origin/main` 的祖先；不存在/不在主干时打 `警告`，正常时打「包来源校验通过」。目的不是拦截，而是把「这包是哪来的」写进发布日志。
3. **目录清理**：`releases/` 6.3G → 1.5G（保留最近 3 个包 `2ca3c6f0c` / `693e93def` / `0ae45a0a8` 及解包目录；删除其余 12 个包、`build-*.log`、旧的裸 `topems-server` 文件）；`bin/` 的 `.bak` 从 5 份减到 2 份。
4. **重号迁移归档**：`database/migrations/20261208080000_finance_ar_ap_table_comments.sql`（与仓库 `20261208070000` 内容相同）移到 `~/topems/.archive-20261208/`，不再被迁移扫描误认成新文件。
5. **脏台账处理**：`ops/release-ledger.jsonl` 设为 `skip-worktree`，本机追加记录不再让工作区变脏，`git pull` 不会被它挡住；文件内容仍保留、health-gate 仍能读到最新指纹。
6. 生产发布 `2ca3c6f0c` 本身（06:05），探针 BFF=200 / nginx=200 / menu=0，回滚锚点 `693e93def`。

## 4. xingzhai 还能做开发吗：能，边界如下

**能，而且应当继续做** —— 它本来就是开发机之一，降级只针对「出包」这一项职责。写代码、跑测试、跑门禁、开分支、建 worktree 都不受影响。

不允许的四件事（都是为了「线上二进制可追溯」）：

1. 不把 `target/release/topems-server` 直接 `cp` 到 `bin/topems-server`；
2. 不手工改 `bin/`（替换、改权限、改签名都算），安装只走 `install-release.sh`；
3. 不 `rm -rf target`（开发缓存，`disk-guard` 会按门限处理，手工删会白跑一轮构建）；
4. 不在发布窗口内并发跑全量 `cargo build --release`（`build-prod-mac.sh` 与 `build-release.sh` 共用 target，锁已由脚本持）。

建议的开发姿势：`~/topems` 继续作为开发树（它当前停在 `chore/ci-push-subset-20261207`，分支状态不影响生产）；要基于主干开发就另开 worktree：

```bash
git -C ~/topems fetch origin
git -C ~/topems worktree add ~/ws/topems-main origin/main
```

## 5. 发布流程（v3 标准动作）

```bash
# air 侧
cargo build --release -p topems-server
# 打包：/tmp/relN/topems-server-<commit>-<ts>/ {topems-server, VERSION}
shasum -a 256 topems-server-<commit>-<ts>.tar.gz > ....sha256
scp 两个文件 → topems-prod:~/topems/releases/

# xingzhai 侧（唯一安装入口）
./scripts/release/install-release.sh ~/topems/releases/topems-server-<commit>-<ts>.tar.gz
```

## 6. 遗留与待办

- ~~xingzhai 的 `~/topems` 仍停在 `chore/ci-push-subset-20261207`~~ → 06:45 已切到 `main` 并跟到主干，新包也已装上（见 §8、§9）。
- `~/topems` 还有一批未跟踪的历史 csv/md 与 `.stash-archive/`，属他人工作产物，未处理。
- 一个约 2 天 19 小时的孤儿 `(topems-server)` 进程，不占端口，下次重启自然消失。

## 7. 清理与调配记录（2026-12-08 06:30）

按 v3 角色做了一次双向清理，两侧都只动可再生产物与明确废弃的目录，用户数据、stash、`.shots/`、别人有未提交改动的 worktree 一律不动。

### 7.1 air（构建端）

| 动作 | 对象 | 回收 |
|---|---|---|
| 删 | `~/cargo-target/topems/debug`（共享 target 的 debug 缓存） | 171G |
| 删 | `~/cargo-target/topems/llvm-cov-target`（覆盖率产物） | 30G |
| 删 | `~/topems-t90`（只剩 `target/`、无源码的孤儿目录） | 34G |
| 删 | `~/TOPEMS/target-web-smoke`（冒烟构建缓存，可再生） | 20G |
| 删 | `/tmp/rel2`~`/tmp/rel13`（历次发布打包临时目录，包已在生产） | 4.4G |

结果：**可用 10Gi（98% 满）→ 270Gi（38%）**。

保留：`~/cargo-target/topems/release`（7G，出包复用缓存）、`~/TOPEMS/releases/archives`（20 个 `TOPEMS-V453~V45x` 历史归档包，1.6G，不属可再生产物）、本地 `stash@{0..3}`、未跟踪的 `.shots/`。

调配：`~/.cargo/config.toml` 的 `target-dir = /Users/air/cargo-target/topems` 保持不变（12-06 起所有 worktree 共用一份 target，避免 N 份缓存）；`jobs = 4` 保持，兼顾 16GB 内存。

注意：debug 缓存清空后，下一次 `cargo check`/`cargo test` 会全量重编（依赖只需一次），`--release` 侧不受影响（release 缓存保留）。

### 7.2 xingzhai（安装 + 开发）

| 动作 | 对象 | 回收 |
|---|---|---|
| 删 | `releases/` 12 个旧包、`build-*.log`、旧的裸 `topems-server` 文件（保留最近 3 包） | 4.8G |
| 删 | `bin/` 的 3 份旧 `.bak`（保留最近 2 份） | ~1G |
| 回收 | `git worktree remove /private/tmp/topems-erp-560`（干净）、`/private/tmp/topems-k21-ab2`（干净，10G） | 10.2G |
| 归档 | `database/migrations/20261208080000_…` → `~/topems/.archive-20261208/` | — |
| 置 skip-worktree | `ops/release-ledger.jsonl` | — |

结果：**可用 74G → 89G（56%）**。

保留：`target/debug` 4G（开发编译用）、`target/release` 5.3G（`TOPEMS_ALLOW_LOCAL_BUILD=1` 逃生路径仍可用）、`node_modules` 1.7G、`backups` 2.9G、`dist` 904M（前端静态产物，生产在用）。

当时因有未提交改动、未回收的 worktree：`/private/tmp/topems-k21-d`（2 处）、`~/TOPEMS/.worktrees/ar-ap-drift`（1 处）、`/private/tmp/wtmig`（13 处，air 侧）——均属他人工作现场。这三处在 06:45 前的仓库治理中已被各自会话清理，现不再占用（见 §8）。

### 7.3 进程与定时任务

- `com.topems.server` pid 21817 正常运行，`bin/topems-server` = `2ca3c6f0c`（sha256 `d2d184ae…`）。
- 所有 `com.topems.*` 定时任务末次退出码均为 0（backup / disk-guard / tc-mount / patrol-migration-drift / api-metrics-snapshot / log-rotate / restic 等）。
- 一个 `(topems-server)` 僵尸进程（约 2 天 19 小时，父进程未回收）`kill -9` 无效——僵尸不占资源，随 launchd 下次回收父进程自然消失，不需要处理。

### 7.4 后续维护建议

1. 共享 `cargo-target/topems/debug` 会再次增长到百 G 级（编译器缓存特性）；建议在低水位时按 `du -sh` 排序手工清 debug，不要动 `release`。
2. `releases/` 保留 3 个包即可（回滚只需 `.prev` + 上两版），超过的手工删。
3. `bin/` 的 `.bak` 只留 2 份；`install-release.sh` 自己维护的 `.prev` 不要删。

## 8. xingzhai 仓库治理（2026-12-08 06:45）

### 8.1 工作树回到主干

主工作树原停在 `chore/ci-push-subset-20261207`（`8928c60fa`，#565），落后 `origin/main` 22 个提交。治理后切到 `main` 并 `--ff-only` 跟随主干（本次到 `ae1ff4d89`，主干仍在推进）。

切换前丢弃的本地修改：`scripts/release/build-release.sh`、`scripts/release/install-release.sh` 两处。核对 md5 与 `origin/main` 版本完全一致（`5a4904d5…` / `e4138dc7…`），属旧树上重复打的 v3 补丁，丢弃无损失。

### 8.2 分支处置

| 分支 | 原状态 | 处置 |
|---|---|---|
| `chore/openapi-k21-ab-20261207` | PR #524 已合并 | 删（本地 + 远端） |
| `docs/k25-zombie-cleanup-20261208` | PR #544 已合并 | 删（本地 + 远端） |
| `docs/k26-expense-limits-resolved-20261208` | PR #589 未合并（4 行 gate 文档） | 合并后删 |
| `chore/openapi-md-shadow-closeout-20261208` | 无 PR，HEAD 即 #586 合并提交，无独有提交 | 删（本地 + 远端） |
| `fix/db-debt-k24-k26-k28-20261208` | ahead 0（指向 #548） | 删 |
| `fix/k28-missing-rollbacks-20261208` | ahead 0，但 worktree 里 staged 两个回滚 SQL 未提交 | 提交 `f5f46ee3c` → PR #599 → 合并 → 删 |
| `fix/finance-rp-i18n-gate-20261208` | 干净，ahead 0 | 删（含 worktree） |

其中 `fix/k28-missing-rollbacks` 是唯一有实质未交付内容的：`20261207140000_finance_loan_menu_icon_align` 与 `20261207150000_mes_work_orders_tenant_plan_start_index` 两条迁移缺回滚脚本（K28 门禁要求），已补齐并收进主干。

### 8.3 worktree 回收

回收 6 个：`.worktrees/k24-k26-k28`、`.worktrees/k25-zombie`、`.worktrees/k26-resolved`、`.worktrees/k28-rollbacks`、`.worktrees/fin-rp-gate`、`/private/tmp/topems-md34`。治理后 `git worktree list` 只剩主树一条。

回收前逐个核对：干净的直接删；有 staged 改动的（k28-rollbacks）先提交成 PR 再删；不确认内容的（md34）先刷新 status 排除「stat 陈旧」再删。

### 8.4 治理后的边界

- 治理当时代码与主干一致而二进制仍是 `2ca3c6f0c`，存在代差；**06:52 已按 §9 发布 `5b31e3c15` 对齐**。
- 治理当时主干上 8 条 notification/flow 迁移未 apply；**发版时连同 `mf_registry` 共 9 条已统一 apply 成功**。
- 主工作树保留的未跟踪物：`.archive-20261208/`（归档的撞号迁移）、`.stash-archive/`、`docs/audit/*.csv` 等分析产物。
- 仍在推进的远端分支：`fix/main-gates-assets-20261208`、`fix/migration-drift-20261208070000`、`main`、`main-20261207`。

### 8.5 分支处置规则（后续照做）

1. 已合并 PR 的分支：合并后 24 小时内删本地与远端，不留 `--no-merged` 噪音。
2. ahead 0 但 worktree 里有 staged 改动的：先判断内容是否有价值，有就提交成 PR，无就 `git restore --staged` 后再回收。
3. 一次性的验证 worktree（`k*` 命名）：用完即 `git worktree remove`；确需保留现场的在任务文档里写明路径和原因。

## 9. 主干跟版发布（2026-12-08 06:52）

基线 `5b31e3c15`（#602），上一版 `2ca3c6f0c`，跨 19 个提交。

| 项 | 值 |
|---|---|
| 包 | `topems-server-5b31e3c15-20261208-065200.tar.gz`（91.6MB） |
| 包 sha256 | `45dfcd0eb30bd74aac3269a38c750939f5ebbdbb76b91f70ba2b2f0dbc047e45` |
| 二进制 sha256 | `2c8976d0518661c12f703f582d7aaef4276ca0899ce39eddea1650eb51d53417` |
| 构建 | air，`cargo build --release -p topems-server`，8m41s，1 个既有 linker warning |
| 回滚锚点 | `bin/topems-server.prev` = `2ca3c6f0c`（该版 tar 保留在 releases） |
| 迁移 | 9 条全部成功，账本 max `20261208170000` |

覆盖范围：flow 端点五批（表单定义 19 / 表单实例 14 / 任务 9 / 实例扩展 12 / 定义对比导出 7）、file 附件 5 端点（#600）、i18n 死键清理（#575/#587）、审计模板假 miss 修复（#591/#593）、迁移门禁收口（#592）、v3 角色与清理文档（#585/#590/#602）、K26 gate（#589）、K28 回滚脚本（#599）。

迁移明细：notification 六条（groups/topics、digest、webhooks、providers、template_versions、bulk_tasks）+ flow 两条（form_definitions、form_instances）+ `mf_registry_reports` 一条。

探针全过：sha256 校验、arm64、包来源校验（commit 在 origin/main）、adhoc 重签、DSN 断言 `topems_prod`、BFF=200 nginx=200 menu=0。启动日志（server.out）无 panic、无 ERROR；`public` 下 19 张 `core_notification_*` / `core_form_*` 表就位。

留痕：`ops/release-ledger.jsonl` 追加（via install-release.sh，06:52:35）、`releases/RELEASES.md` 追加、`deploy-registry.tsv` 手工补一行。

收尾：releases 只留 3 包（`5b31e3c15` / `2ca3c6f0c` / `693e93def`），旧解包目录已删；本机 `/tmp/rel-5b31e3c15` 已清。

## 10. 低优先技术债处置（2026-12-08 07:20）

| 项 | 结论 | 动作 |
|---|---|---|
| `scripts/deploy/production-deploy.sh`（Linux/systemd 版） | 只适用于老拓扑；macOS 误跑时会走到 `systemctl` 分支静默失败 | 顶部加平台守卫：`uname -s != Linux` 直接 `exit 2`，并打印正确入口（`install-release.sh` + §5）。`bash -n` 通过，实跑已验证拒绝 |
| `MesWorkOrderPage.test.tsx` 本机跑不起来 | 不是缺 vitest 依赖：对照测试 `a11y-layout.test.tsx` 3.17s / 2 用例全过，说明环境正常 | 该文件在 collect 阶段就撑满 8G 堆，加到 12G 仍持续增长（8 分钟 CPU 30%+，人工中止），属该文件依赖图/内存问题。不改测试语义，建议后续拆分文件或给该测试单独放开 `execArgv` |
| 台账表金额列 `NOT NULL DEFAULT 0` | 需要改生产表结构 | 留待下一次建表类迁移一并做（见 triage §十二 建议） |
| `ci/green-main-20261203` 长期分叉 | 远端分支已不存在 | 自动消解 |

说明：`production-deploy.sh` 的守卫只是防御性提示，不改其 Linux 行为；生产机上的旧副本仍在原地，下次 `git pull` 后自动带上新守卫。

## 11. 台账金额列 NOT NULL 落地（2026-12-08 07:36）

- 迁移 `20261208190000_finance_erp_ar_ap_amount_notnull.sql`：`finance.erp_receivables` 的 `amount/received_amount`、`finance.erp_payables` 的 `amount/paid_amount` 由「可空 + DEFAULT 0」收紧为「NOT NULL + DEFAULT 0」。先回填历史 NULL→0（生产实测 0 行，仅新环境兜底），再 `SET NOT NULL`。回滚脚本同号 `.rollback.sql` 只 `DROP NOT NULL`。
- 生产已应用：账本 `20261208190000 = finance erp ar ap amount notnull`，四列 `is_nullable=NO`、`default=0`。
- nullable 棘轮基线删掉 4 条 `finance.erp_*` 登记，`--gate` 的 `stale=0`。

**改号插曲（值得记）**：首次用 `20261208180000`，与 #609 合入的 `20261208180000_file_attachments` 撞号，且该号已在 manifest/checksums 登记。处置：删生产账本 180000 行、文件改号 190000、重放并记账；180000 由 file_attachments 重新 apply。教训：新建迁移前先 `ls database/migrations | grep <版本号>` **并且**查 `migration_manifest.yaml`，只看本地目录不够——并行批次抢号是常态。

**顺带暴露的既有欠账**：刷新列快照（19363 行，`ledger_max=190000`）后 `check-nullable-mapping --gate` 报 20 条 new，其中旧快照下就已红 8+ 条，全部来自并行批次：communication 1 条（`core_notification_templates.notification_type`）、scm po_health 10 条（`po_health_actions.owner_name/flags`、`po_health_closure_audits.batch_no/flags_*`、`po_health_followup_escalations.owner_name`）、flow/unified-core 9 条（`core_form_definition(_versions).name/category`、`core_workflow_instances.variables/status`、`core_workflow_tasks.status`）。这批属各自模块的收口项（COALESCE / `Option<T>` / 补 NOT NULL），本次**没有**写进基线（棘轮不放水），需模块负责人跟进。

资产同步：`database/checksums.txt` +1、`migration_manifest.yaml` 人工补 `effect/destructive_scan`、`prod_cols.psv` 与 `.meta.json` 刷新。`regen-assets.sh` 复核 PASS。

## 12. nullable 门禁 20 条新命中收口（2026-12-08）

§11 暴露的 20 条既有欠账（communication 1 / scm po_health 10 / flow 9）已收口，做法与结论见
`docs/audit/2026-12/20261208-finance-ar-ap-dual-impl-triage.md` §十四：

- 只做读侧 `COALESCE` 兜底，不改表结构、不改可空语义；顺带把 4 处 `row.get::<String>` 硬解码降为 `try_get`。
- 生产八张相关表行数均为 0，无数据迁移；`--gate` 回到 `new=0 stale=0`。
- 无发版，生产二进制仍为 `5b31e3c15`。

## 13. 主干跟版发布 daa4c0d66（2026-12-08 09:17）

第一阶段收口后的跟版，把凌晨以来不在 `5b31e3c15` 里的修复送上生产。

- 基线 `daa4c0d66`（#647），air 侧 `cargo build --release -p topems-server` 15m57s。
- 包 `topems-server-daa4c0d66-20261208-091630.tar.gz`（79M），sha256 `98bf8a4731db1f375b2d2c6e261c6f333b05d3a2b9aab458a56885f86d475417`。
- `install-release.sh` 六步全过：sha256 一致 → 包来源校验 `commit=daa4c0d66 在 origin/main` → codesign adhoc 重签 → DSN 断言 `topems_prod` → 探针 `BFF=200 nginx=200 menu=0` → 台账写入。
- 账本 max 仍 `20261208190000`，本次无新迁移。
- 二进制 sha256 `049837a82e7cdcfd…`（size 232138768），进程 pid 46892；回滚锚点 `bin/topems-server.prev` = `5b31e3c15`。
- `deploy-registry.tsv` 已补 09:17 一行；`RELEASES.md` 与 `ops/release-ledger.jsonl` 由脚本自动追加。

覆盖内容：nullable 20 条读侧 COALESCE 兜底（#628）、破坏性 SQL 基线（#630）、deps 升级 unzipper 0.12.4 / dompurify 3.5.0（#631）、master-data 注解对齐（#638）、spec-legacy 回退（#647）。

复查：`server.err` 里 `axum-prometheus SetRecorderError` 的 panic 属 12-07 12:23 历史日志（mtime 未变），本次 `server.out` 启动后只有常规 INFO；生产同时观察到一条他人会话拉起的 `cargo run openapi-gen` 进程，与本发布无关。

## 14. 受限发布通道容量、并发与审计（2026-12-15，#1824）

`scripts/ops/remote-release.sh`（xingzhai 服务端，forced-command）与
`scripts/ops/air-release.sh`（air 客户端）的上传防护口径：

- **单包上限**：`REMOTE_RELEASE_MAX_BYTES`，默认 `2GiB`（`2*1024^3`）。
- **卷保留余量**：`REMOTE_RELEASE_RESERVE_BYTES`，默认 `1GiB`。`releases/` 与
  生产库 dump/日志同卷，可用空间扣除保留后不足即拒绝上传。
- **未声明大小也有硬上限**：客户端不传 `--size`（或 `stat` 失败、显式传 `0`）时，
  服务端流式写入上限取 `min(MAX_BYTES, 可用-保留)`，不会把预留余量吃穿；空包由
  落盘后的字节数检查拒绝。客户端 `stat` 取不到大小时应省略 `--size`，不要传 `0`。
- **并发串行**：上传经独立锁 `releases/.upload.lock`（复用 `release-lock.sh`，
  陈旧锁回收；上传侧 TTL 默认放宽到 180 分钟，可用 `TOPEMS_UPLOAD_LOCK_TTL_MIN`
  覆盖，避免慢链路大包被误判陈旧）串行化，使“余量检查→落盘”相对其它上传原子；
  该锁不与 install 的 `~/.topems-release.lock` 互斥，长上传不会阻塞安装。
- **跨平台 stat**：字节数探测先 GNU `stat -c %s` 后 BSD `stat -f %z`（GNU 的 `-f`
  会把文件系统信息打到 stdout，放前面会污染变量）；客户端取不到大小则省略 `--size`。
- **侧车原子性**：`.sha256` 写入失败（如磁盘满）会回滚删除已落盘的包，避免留下
  “有包无 sha”的残包；成功上传后清理超过 1 小时的 `.upload-*.tmp`。
- **审计**：拒绝（超限/空包/sha 不符/非法包名/空间不足/df 失败/写盘失败）均写
  `logs/remote-release.log`，含时间、来源 IP（`SSH_CLIENT`）、原始命令与原因；
  成功上传记录实际字节数与 sha 来源。
- **客户端报错现象**：服务端在落盘前拒绝时会提前关闭 stdin，`cat | ssh` 常先以
  非零（ssh 255 / cat SIGPIPE 141）退出，操作者可能只看到 ssh 报错；服务端的
  拒绝文案经 ssh stderr 透传，需往上翻日志。`--size` 预检让绝大多数拒绝发生在
  传输字节之前。

调整方式（在 xingzhai 生产的 launchd/部署环境中设置，勿写入仓库）：

```bash
# 例如把单包上限调到 4GiB、保留 2GiB（需同时确认卷容量与 dump 增长）
REMOTE_RELEASE_MAX_BYTES=$((4*1024*1024*1024)) \
REMOTE_RELEASE_RESERVE_BYTES=$((2*1024*1024*1024))
```

> 注意：保留余量只防“上传瞬间写满”，不替代 dump/日志的容量治理；并发上传被
> 串行化后，上传期间 dump 暴涨仍可能在写入过程中逼近卷满，此时 `head` 写失败会
> 被显式记录并中止（临时文件清理），不会留下半截包被安装。
