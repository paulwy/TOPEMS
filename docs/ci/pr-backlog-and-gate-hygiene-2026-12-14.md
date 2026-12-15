# PR 积压与门禁假红治理（2026-12-14）

2026-12-13 夜间一次集中评审暴露出的问题不是「PR 写错了」，而是**判定链条不可靠**：
同一份代码在 infra 抖动时会被记成确定性红，之后不再重试；main 自带红会让在途分支
全部连带变红；定时评审依赖一台会睡觉的笔记本。本文把结论落成机制，不靠人肉识别。

## 一、问题与根因（按 2026-12-13 实测证据）

| 现象 | 根因 | 证据 |
|------|------|------|
| ci-fast 随机红 | `pnpm/action-setup@v4` 从 codeload 拉 tar.gz，100s×3 超时 | #1680 ci-fast 日志 |
| Rust 相关 job 崩溃 | sccache 缓存 99.94% 满（53.65G/53.69G），写满后连接被重置 | #1646、#1674 `Connection reset by peer (os error 104)` |
| 红 PR 无法自愈 | 守望把 infra 失败当 code 失败写入 bad-sha 黑名单 | #1663/#1664/#1665/#1687 |
| 一批 PR 长期红 | 分支基线早于 #1615（`681769e7b`），main 自带 clippy/SQL 红 | #1622、#1688 |
| 评审有 18 小时空窗 | Doubao cron 是本地 cron，机器睡眠不补跑 | 04:00→22:00 无执行 |
| 门禁红与代码无关 | runner 收 shutdown signal、sccache server 崩 | #1723 db-tests `The runner has received a shutdown signal`；#1724 Rust Lint `Connection reset by peer` |

## 二、六项措施与落地状态

### 1. 不再下载 pnpm action（已实现，待合入）

新增 `.github/actions/setup-pnpm/action.yml`：composite action，直接 `npm i -g pnpm@<版本>`，
版本从根 `package.json` 的 `packageManager` 解析，走 npm registry（可用 `NPM_REGISTRY` 覆盖），
prefix 固定为 `$HOME/setup-pnpm-<RUNNER_NAME 清洗后>`，保留 K62 的同宿主多 runner 隔离。
`ci.yml`(10) / `ai-tests` / `e2e`(3) / `e2e-web` / `storybook-docs` 共 16 处调用点全部替换。

判据：`grep -rn "pnpm/action-setup" .github/` 应为空；job 日志里不再出现 `codeload.github.com`。

### 2. sccache 上限下调（已实现，待合入；**根治还不止这一步**）

`SCCACHE_CACHE_SIZE` 50G → 28G，并写入 `docs/architecture/a2-build-cache.md`。
写满即崩是硬故障，不是慢；28G 仍覆盖 lib 编译产物，留出余量避免「先满后崩」。

改完上限不等于缓存变空：2026-12-14 07:00 的 Rust Lint 仍是 `sccache: error: failed to execute compile`
+ `Connection reset by peer`，同一次 run 自报 `cache_size=32197352626 / max=32212254720`（30G 用掉 99.95%），
`cache_writes=0`。上限只是不再往上顶，已有的满载目录要靠**在 runner 上 stop-server → 清 `SCCACHE_DIR` → start-server** 才回落。
当前 `SCCACHE_DIR=/opt/gh/runner-N/_work-N/TOPEMS/TOPEMS/.sccache`、`/opt/gh/sccache`（用户 tykj，Linux runner），
需在对应主机执行，本机（air）不跑 Rust 构建，不在本机做。

### 3. 基础设施失败不再拉黑（已实现，待合入）

`scripts/pr-infra-report.sh <PR>` 把失败分成 infra / cascade / code，输出 `VERDICT=`。
守望任务据此决定「重跑」还是「记红」，不再让 runner 抖动永久报废一条分支。

### 4. 基线旧的红自动 rebase（已实现，待合入）

`scripts/pr-rebase-stale.sh`（默认 dry-run，`--apply` 才动手）：落后 main 且所有失败文件都
不在本 PR diff 内的分支，rebase 到最新 main 并强推。只处理 head 仓库为 `paulwy/TOPEMS`
且作者在白名单内的非 draft PR，fork 一律不动。

判据来源只用 job 日志里的真实文件位置（`--> x.rs:1`），不采信 check-run 注解：
进程级失败会把 path 写成裸 `.github`，反而把「不是本 PR 的文件」判据弄脏。

### 5. 评审不再依赖机器醒着（已落地：本机 LaunchAgent）

`~/Library/LaunchAgents/net.topmap.topems-caffeinate.plist` 已装并 bootstrap：`caffeinate -i -m -s`，
`RunAtLoad` + `KeepAlive`，`pmset -g` 已显示 `sleep prevented by ... caffeinate`。
临时解除：`launchctl bootout gui/$(id -u)/net.topmap.topems-caffeinate`。生产机不是评审机，不把评审搬到 xingzhai。

### 6. 合批降扇出（流程约定，不新增脚本）

同作者、同模块、单文件的小 PR 不各自单独排队：一轮评审里按模块连续合入，
中途不再对每个 PR 单独触发全量；合完统一跑一次 `pr-rebase-stale.sh --apply` 收口。

## 三、执行顺序

1. 合入 `feat/ci-no-action-download`（本仓 action + 缓存），观察 3 个 run 确认无 `codeload` 请求。
2. 合入 `feat/pr-review-infra`（两个脚本 + 本文）。
3. 本机装 LaunchAgent，确认 `pmset -g` 显示 sleep 被阻止。
4. 守望任务改用 `pr-infra-report.sh` 的 VERDICT 决策；`--apply` rebase 交由守望串行执行。
5. 一周后回看：ci-fast 假红次数、bad-shas 条目增长、open PR 数与平均驻留时长。

## 四、不做的事

- 不给 PR workflow 加 `paths-ignore`：`ci-fast` 是 required context，整条 workflow 不触发
  会让 PR 永久 BLOCKED（#1468 已踩）。
- 不为了转绿改基线或 allowlist；不调 `MIN_INTERVAL` / `MAX_PER_HOUR` 换吞吐。
- 不把评审迁到生产机 xingzhai：它只安装、不构建、不跑评审。