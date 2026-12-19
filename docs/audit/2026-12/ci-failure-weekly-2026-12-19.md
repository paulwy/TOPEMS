# CI 失败周报（2026-12-18 ~ 12-19）

数据源：GitHub Actions `ci.yml` 工作流近 40 条 run（`gh` 于 2026-12-19 04:20 UTC+8 取）。
本报告只覆盖 `ci.yml`，另外 7 个工作流（Secret Scan / Glossary Gate / E2E / Web E2E / Sweep Stale Runs / fmt-autofix 等）不在内。

## 一、怎么读这份报告

`run` 判红不等于代码红。本周 15 条红 run 里，能把根因落到「某一行代码 / 某一条迁移 / 某一个 i18n 键」的只有 9 条，其余是 runner 宿主问题（服务容器起不来、`sccache` 缺失、`not our ref` 掉线重试）。**先分类，再修**——否则会被「红 run 太多」压住，实际每周在修的是同一件事。

口径：

- 「判定完成」= conclusion 为 `success` / `failure`。`cancelled` 不计（K60 语义：cancelled 不是红）。
- 「出现次数」= 该 job 在判定完成的 run 里真正跑过的次数（`skipped` 不算），用来区分「老红」与「偶发」。
- 「连续红」= 按时间倒序，从最近一条跑过的 run 起连续 failure 的条数。这是「一直在红、没人管」的唯一可量化信号。

## 二、总量

| 指标 | 值 |
|---|---|
| 抓取 run | 40 |
| 判定完成 | 21（红 15 / 绿 6） |
| 红率 | 71% |
| 取消 | 7 |
| 仍在排队 / 进行中 | 12 |

12 条排队是单池 self-hosted runner 的正常表现，不是故障；但它意味着「run 结果晚于 PR 活动」是常态，只看 required check 的人不会等 run。

## 三、失败分布（job 级）

| job | 失败 | 出现 | 连续红 | 性质 |
|---|---|---|---|---|
| Frontend Tests (shard-5) | 11 | 13 | 0 | 代码（单测两例） |
| Gate · runtime SQL contract (all 29 crates) | 8 | 9 | **6** | 宿主（pgvector 容器） |
| ci-fast | 8 | 21 | 0 | 汇总（required） |
| Frontend Coverage | 7 | 13 | 0 | 代码（同 shard-5 那两例） |
| i18n Quality Gate | 6 | 14 | 1 | 代码（3 个键） |
| Migration Up-Down-Up Test | 4 | 7 | 1 | 代码（1 条迁移语句） |
| Frontend Build & Bundle Check | 3 | 13 | 1 | 未定位（见 4.8） |
| Rust Lint | 3 | 9 | 1 | 宿主（sccache / not our ref） |
| Gate · DB integration tests | 3 | 9 | 1 | 宿主（postgres 容器） |
| Gate · 静态检查合并组 | 3 | 15 | 0 | 代码（status-vocabulary） |
| Gate L · cargo check --all-targets | 2 | 9 | 0 | 代码 |
| OpenAPI Contract Gate (W6-C) | 2 | 9 | 0 | 代码 |
| Quality Gate | 15 | 21 | 0 | 汇总（每个红 run 都红） |
| Frontend Tests (shard-1 / 2 / 4) | 各 1 | 13 | 0 | 代码（偶发） |
| Rust Smoke / HRM smoke / Frontend Gate / Gate ST / Cargo Test | 各 1 | — | 0 | 混合 |

**唯一稳定红的是 `Gate · runtime SQL contract`：最近 6 次跑全红，且与代码无关。**

## 四、逐条根因

### 4.1 `Gate · runtime SQL contract` —— 宿主：pgvector 容器初始化超时

日志（run 50363150388，job 155372791090）：

```
fixing permissions on existing directory /var/lib/postgresql/18/docker ... ok
pg_ctl -D /var/lib/postgresql/18/docker -l logfile start
/usr/local/bin/docker-entrypoint.sh: ignoring /docker-entrypoint-initdb.d/*
##[error]Failed to initialize container pgvector/pgvector:pg18
```

中间是 6 次 `docker inspect --format="{{... .State.Health.Status}}"` 轮询（18:46:40 → 18:48:16，约 96 秒），health 始终没转 `healthy`，Actions 就判「容器初始化失败」。entrypoint 本身已经跑起来了，所以这不是镜像坏，是 **health 判定等不到**：要么镜像内的 `pg_isready` 在这台 runner 上首次初始化太慢（9P 挂载盘写 `initdb` 慢是已知问题），要么 service 声明的 `--health-*` 参数过紧。

处置归宿主：在 runner 上手工 `docker run pgvector/pgvector:pg18` 看 `initdb` 到 `pg_isready` 通过要多久，再定 service 的 `--health-interval/--health-retries`。代码侧不需要改。

### 4.2 `Frontend Tests (shard-5)` + `Frontend Coverage` —— 代码：一个测试文件两例

日志（job 155469235468）：

```
× WMS 盘点列表 带数据渲染不崩溃且渲染样本
× QMS 内审计划列表 带数据渲染不崩溃且渲染样本
FAIL src/__tests__/extended-pages-data.smoke.test.tsx
AssertionError: WMS 盘点列表 未渲染样本数据（可能停留在 loading 或字段名不匹配）:
  expected '…' to contain 'ST-20261015-001'
AssertionError: QMS 内审计划列表 未渲染样本数据（可能停留在 loading 或字段名不匹配）:
  expected '…' to contain 'AUD-20261015-001'
```

同一次日志里还有 `[QMS Audit] List API failed: TypeError: Cannot read properties of undefined (reading 'plans')`——测试用的 mock 返回结构变了（少了 `plans` 字段），列表停在空态。

11/13 红，且 `Frontend Coverage` 的 7 次红里至少 2 次是同一个测试（coverage job 也跑单测）。**修一个文件里的两个用例，能同时消掉两个 job 的红。**

### 4.3 `i18n Quality Gate` —— 代码：三个键反复报

```
❌ 同值冗余超基线（基线 0）
  shared:shared.file_upload.k8 → missing_in_zh
  flat="Failed to mark as unread, please retry"  nested="Important markers feature is under development"
```

三类问题各一个代表：`shared.file_upload.k8` 在 zh 里缺失；有一处 flat/nested 键错配（两个完全不相干的文案被串到同一个 key）；同值冗余（两个语言的文案相同）。6/14 红，且每次都是这一批键——说明是某次 i18n 改动留下的尾巴，不是持续新增。

### 4.4 `Migration Up-Down-Up Test` —— 代码：一条迁移语句缺 destructive marker

```
❌ [new] database/migrations/20261219043118_notification_archive_config.sql — 1 条
20261219043118_notification_archive_config.sql:44 [update_set_no_marker]
  UPDATE public.core_notifications SET archived_at = COALESCE(archived_at, created_at)
  WHERE is_archived = TRUE AND archived_at IS NULL;
FAIL: 1 个新增/修改文件存在破坏性语句。
```

`check-destructive-sql` 要求 `UPDATE ... SET` 带豁免标记。要么加 marker 并写理由，要么把这条回填拆成带条件的分步迁移。属该分支自己的迁移，随分支收。

### 4.5 `Rust Lint` —— 宿主：掉线重试 + 缺 sccache

```
##[error]fatal: remote error: upload-pack: not our ref da2d31dc52aabd5fcf74c8a108b2c647fe83179b
The process '/usr/bin/git' failed with exit code 128
::error::宿主缺 sccache：先跑 ops/runner/host-baseline.sh --apply
```

`not our ref` 是 runner 掉线 / 并发组被掐后 checkout 到了已被回收的 ref，重跑即好。缺 sccache 是宿主基线没应用——这条会静默把 Rust 编译降级成无缓存，属于「红一次值得查，绿了也在拖慢所有人」。

### 4.6 `Gate · DB integration tests` —— 宿主：postgres 容器同样起不来

```
##[group]Service container postgres failed.
```

与 4.1 同源（service container 初始化失败），只是镜像不同。两处一起查一次即可。

### 4.7 `Gate · 静态检查合并组` —— 代码：`status-vocabulary`

```
✗ 失败门禁： status-vocabulary
```

17 条子门禁里最常红的一条，B5-1 的横幅改动正是为了让这类结论出现在 summary 第一行（此前要点进 job 数 steps）。

### 4.8 `Frontend Build & Bundle Check` —— 未定位

日志里只有 `##[error]Process completed with exit code 1`，前面被 webpack 的 `url.parse()` 弃用警告刷满，拿不到真正的编译错误。3/13 红。下次复现时按 step 抓日志（`gh run view --job <id> --log | grep -E 'error TS|ERROR in|failed to'`），不在本报告里猜。

## 五、三个结构性发现

### 5.1 15 条红 run 里有 7 条 `ci-fast` 是绿的

| run | 分支 | ci-fast 绿但红的 job |
|---|---|---|
| 50389306061 | fix-pdm-document-file-ops | Frontend Tests (shard-5) |
| 50386099819 | feat/notification-archive-config | Migration Up-Down-Up, runtime SQL contract |
| 50381609267 | fix-pdm-document-file-ops | Frontend Coverage, Frontend Tests (shard-5) |
| 50374517214 | fix-export-real-formats | Frontend Tests (shard-5) |
| 50370348912 | feat/doc-workspace-real | Rust Lint, runtime SQL contract, Migration, shard-5, Coverage |
| 50368289787 | feat/local-batch-20261214 | Migration Up-Down-Up, shard-4 |
| 50363150388 | fix/wms-stocktake-honesty | 9 个 job 全红 |

`ci-fast` 只汇总分钟级门禁——这是刻意设计（`AGENTS.md` 写死「重活不进 required」）。代价是 **run 红不影响合并**：这 7 条 PR 都能带着红 run 合进去。要让这套设计成立，必须有「谁看 run」的落点，否则等于「重活没人看」。三条可选落点见第六节第 6 条。

### 5.2 `Quality Gate` 在 15/15 红 run 里都红，但只打一句通用横幅

`ci.yml` 的 `quality-gate` 会把 25 个 needs 的结果打成一张表，然后失败时只写 `❌ **Some quality checks failed. Please fix the issues before merging.**` 并 exit 1。run 页面第一屏看不到「哪一条红了」，而它 100% 跟着红——**run 级的「红」已经没有区分度**，人自然不点进去。

这与 B5-1 改的三个汇总步是同一类问题，用同一手做：先算失败子项名，横幅写 `### ❌ 质量闸门失败：<子项名列表>`，再出表（2026-12-19 已改，见 5.3）。

### 5.3 `quality-gate` 的判定名单漏了 `gate-selftest`（已修，2026-12-19）

`quality-gate` 的 `needs` 声明 24 个 job，判定名单 `RESULTS` 只有 23 个——缺 `gate-selftest`：

- 只有 Gate ST 红时，`quality-gate` 会打印 `✅ All quality checks passed` 并 **exit 0**；
- 但 run 仍然判红（有 job 失败），于是「汇总门禁说全绿、run 说红」，两个信号打架。

**改法不是「补一行」而是「消掉三份清单」**。原状是 `needs` 声明、判定名单、summary 表格三处各自维护同一批 job 名——补一行能治这一次，下次加 job 还会漏。改成一份 `NEEDS_LIST`（`id|横幅短名|表格长名|result`）同时派生判定、横幅、表格：清单从 24 条实际 `needs` 一一对应，`needs` 里加 job 而清单没加时，跑到这里就是漏判，评审看 diff 一眼可见。

同时把 5.2 的横幅一起做了：失败时 summary 第一行是 `### ❌ 质量闸门失败：<短名列表>`，表格在其后（`$GITHUB_STEP_SUMMARY` 只追加，横幅必须先写）。

行为验证（把 `${{ needs.<id>.result }}` 替换成场景取值后 `bash -e` 实跑）：

| 场景 | rc | summary 首行 |
|---|---|---|
| 全绿 | 0 | `## Quality Gate Results` |
| 只有 `gate-selftest` 红 | 1 | `### ❌ 质量闸门失败：Gate ST 门禁自证` |
| i18n + Migration 两条红 | 1 | `### ❌ 质量闸门失败：i18n Quality Gate / Migration Up-Down-Up` |
| 1 条 cancelled（<1/2） | 0 | `## Quality Gate Results`，另有 ⚠️ 1/24 行 |
| 13/24 cancelled（过半） | 1 | 走 K60 的「过半取消」判红 |

另外用 pyyaml 校验：`needs` 24 条与 `NEEDS_LIST` 24 条**双向无差集**。

## 六、处置建议（按性价比）

1. ~~**5.3 补 `gate-selftest`（1 行）**~~ → 已改，且改成单一清单派生（2026-12-19），见 5.3。
2. **4.1 / 4.6 宿主容器**——这是唯一连续 6 红的门禁，且每天污染 8 条 run。先在 runner 上量一次 `pgvector/pgvector:pg18` 的 `initdb`→`pg_isready` 耗时，再定 `--health-retries`（或换更小的镜像 tag）。属 ops/runner 基线，不属代码。
3. **4.2 修 `extended-pages-data.smoke.test.tsx`**——一个文件，直接消掉两个 job 的红（shard-5 + coverage）。
4. **4.3 i18n 三键**——`shared.file_upload.k8` 补 zh、flat/nested 错配的那一对拆开、同值冗余改成真译文。
5. **4.4 迁移 marker**——该分支自己补，或按 `check-destructive-sql` 的规则写豁免理由。
6. **5.1 给「谁看 run」一个落点**：① PR 模板加「run 全绿」勾选；② 把 `migration-test` / `db-tests` 按改动面（改 `database/**` 时）设为 required；③ 把 `quality-gate` 的失败子项（5.2）做成 PR 评论。三者成本递增，建议先做 ①②。
7. ~~**5.2 给 `quality-gate` 加失败横幅**~~ → 已随 5.3 同一次改动落地（与 B5-1 同构）。

## 七、与 B5 方案的关系

- **容量结论被印证**：50 个 job、单池排队（40 条 run 里 12 条还在排队），`ci-fast` 只收 10 个分钟级门禁是对的；错峰/合并 cron 的收益不在「少跑」，在「别一起抢池」。
- **B5-1 的方向被印证**：`quality-gate` 是第四个该做「失败子项直出」的汇总步，本报告第 5.2 节给了证据。
- **补上方案 §5 验收里「周报能列出连续红 job」这一条**：本周唯一连续红 = `Gate · runtime SQL contract` 6 连，且是宿主问题。这就是「连续红 ≠ 代码坏」的具体例子。

## 八、复跑

```powershell
$gh = 'C:\Users\admin\AppData\Local\Programs\GitHubCLI\bin\gh.exe'
# 1) run 列表（只要 ci.yml）
& $gh run list --repo paulwy/TOPEMS --workflow ci.yml --limit 40 `
  --json databaseId,conclusion,status,headBranch,createdAt,attempt

# 2) 某条 run 的失败 job
& $gh api "repos/paulwy/TOPEMS/actions/runs/<run_id>/jobs?per_page=100" `
  --jq '.jobs[]|select(.conclusion=="failure")|.name'

# 3) 失败日志（定位到具体断言 / 具体门禁名）
& $gh run view <run_id> --repo paulwy/TOPEMS --log-failed
#   或单个 job：
& $gh run view --job <job_id> --repo paulwy/TOPEMS --log |
  Select-String -Pattern '##\[error\]|FAIL|✕|failed to'
```

局限：本机 `gh` 在 Windows 侧（WSL 无 gh），所以命令写成 PowerShell；第 4.8 节的具体错误未取到；另 7 个工作流未统计。
