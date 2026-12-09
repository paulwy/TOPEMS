# CI Runner 分流策略

**一句话**：能在这台局域网机器上跑的，一律上池；上池会把门禁挤死、或者自身逻辑要求「不能依赖这个池」的，才留 hosted。留 hosted 的每一条都在文件内写明了理由，不要凭感觉迁移。

## 1. 池构成

| lane | runner 名 | 规格 | label |
|---|---|---|---|
| lane-1 | `topems-win-01` | 16C / 48G | `self-hosted, Linux, X64, topems-ci, lane-1` |
| lane-2 | `topems-win-02` | 通用 | `self-hosted, Linux, X64, topems-ci, lane-2` |

实际标签是 `Linux`/`X64` 大写（GitHub 标签匹配不区分大小写，workflow 里写小写照样命中）。

**通用标签同时匹配两台机器**：只写 `[self-hosted, linux, x64, topems-ci]` 的作业，落在 win-01 还是 win-02 由 GitHub 调度决定——历史上 Glossary Gate、Gitleaks Scan 都出现过在 win-01 上跑。所以 lane-1 不是「把这台机器独占给重作业」，而是「让 9 条重作业互相串行、不会两条同时压在一台机上」；一条轻作业仍可能占着 win-01 让重作业等。

`lane-2` 原先是注册了没用——win-02 纯靠通用标签接活。2026-12-09 起有 14 条长作业显式钉 `lane-2`（清单与判据见 §4），其余作业仍写通用标签，两台都能接。

两台都是 WS04 上的 WSL2（Ubuntu），所以 `bash`、`/tmp`、`python3`、`sudo apt-get` 都可用。**但与托管 runner 的 python3 形态不同**：`/usr/bin/python3` 没有 pip，需要 PyYAML 时必须走 `ensurepip → pip --user → 显式失败` 三段兜底（模板见 `ci.yml` 的 `config-registry-gate → Ensure PyYAML`）。

`lane-1` 是独占闸门：同一时刻只有一条作业能上 lane-1。并发上限等于 lane 数，不是标签数。

**池上还有个 node 版本坑**：`setup-node` 的 `node-version` 必须写精确版本（`22.23.5`），不能写 LTS 别名（`'20'`/`'22'`）。别名要先拉 manifest 才能解析，而池的出口 IP 是共享的（同一条宽带的 60 次/小时 GitHub API 配额会被同池作业一起打满），manifest 拉不到就退化成直连下载，别名随即报 "Unable to find Node version '20'"——`run 48263632458` 就是这么在 18 秒内红的（日志里能看到 `API rate limit exceeded for 106.117.85.173`）。精确版本不会卡在这里：tool cache 已缓存 `22.23.5`，命中即秒过。本地由 `node-version-pinned` 门禁拦。

## 2. 分流规则

- **同仓 PR 与 push 同池**。`#1139` 取消了早期「PR 留 hosted、push 才上自托管」的分流，统一用 `head.repo.full_name == github.repository` 守卫。
- **fork PR 的作业直接跳过**，既不进自托管，也不回落 hosted。这是有意的：自托管机器长期在线、复用凭据，不适合跑外部贡献者的代码。
- 需要 hosted 独有的能力（浏览器、容器、多 OS、Pages 部署），无论触发方式如何，一律 `runs-on: ubuntu-latest`。

## 3. lane-1 独占的 9 条

`rust-smoke`、`rust-lint`、`cargo-check`(Gate L)、`cargo-test`、`rust-test`、`rust-coverage`、`db-tests`、`frontend-build`、`migration-test`。

它们吃满 CPU 或长跑，钉 lane-1 是为了让这 9 条**互相**串行，避免两条重作业同时压在一台机器上互相拖死。代价是这 9 条串行——这是 deliberate 的取舍，不是遗漏。

**吞吐事实**（2026-12-09 16:43 观测）：两台 runner 各自同时只跑 1 个 job，即全池并发上限 = 2。main CI 一次扇出 21 个作业 ≈ 10 轮串行；单条 `Rust Smoke` 当时已跑 >14 分钟。所以「全是 queued」是容量现实，不是池故障——判故障看 `busy` 与作业是否长期停在 0 步骤，别拿队列长度当指标。

## 4. lane-2 承接的 14 条

`openapi-gate`、`frontend-lint`、`gate-selftest`、`frontend-typecheck`、`design-system-check`、`mes-online-check`、`runtime-sql-contract-gate`、`rust-audit`、`security-scan`、`hrm-setup-smoke`、`frontend-test`、`frontend-coverage`、`lighthouse`、`cargo-deny`。

判据两条，命中任一即钉 lane-2：单次实测 ≥ 4 分钟；或属编译/浏览器类（`cargo check/build/test`、`pnpm install/build/typecheck/audit`、浏览器驱动）。理由是同一条：通用标签下一条 13 分钟的作业占住 win-01，后面排着的 lane-1 重作业只能干等；重作业等不起，30 秒级的脚本门禁等几秒无所谓。所以**只搬长的，短门禁继续留通用**，让两台机器都能捡。

实测耗时只有一条可信样本（`run 48258175830`；其余历史 run 的作业多在启动前就被取消，`runner_name` 为空、无耗时可以引用）：

| 作业 | 单次耗时 | 处置 |
|---|---|---|
| OpenAPI Contract Gate（W6-C） | 820s | 通用 → lane-2 |
| Frontend Lint | 453s | 通用 → lane-2 |
| Gate ST · 门禁自证 | 281s | 通用 → lane-2 |
| Code Quality | 36s | 留通用 |
| Gate M · 配置三向校验 | 33s | 留通用 |

上面 14 条里另外 11 条**没有实测**，是按代码特征归的类（编译/浏览器），属推断而非测量。首批真实运行后要回来核对：实测偏短的应退回通用，否则 lane-2 会变成新的瓶颈。

**一处未验证的风险**：`mes-online-check`、`runtime-sql-contract-gate`、`hrm-setup-smoke` 带 `services:`（容器化 postgres），`db-tests` 同样带。历史 jobs 里这几条**从未在池上跑出过结论**（全是 `cancelled` 且 `runner_name` 为空），即「WSL2 runner 能不能起 services 容器」至今没有成功先例。本次分流不改变这个可运行性，但首批真机运行要盯这一项。

## 5. 排队治理：单作业 timeout，不用共享 concurrency 组

**不要给 9 条重作业设同一个 concurrency group**。GitHub 的语义是同一 group 最多 1 个 running + 1 个 pending，第三条进入时会**取消**已经在 pending 的那条——`cancel-in-progress: false` 也拦不住，它只决定 running 那条是否被杀，不保护 pending 那条。于是扇出 9 条重作业时必然有作业被静默丢弃，丢的还是门禁。run 级已有顶层 `concurrency: ci-${{ github.ref }}-${{ github.event_name }}`，同 ref 同事件只留最新一次，够用了。

替代做法是给独占槽上的长作业加 `timeout-minutes`：槽只有 2 条 lane，一条作业挂死就等于整条 lane 停摆（2026-12-08 那次 `setup-node` 下载卡 50 分钟就是这么堵住的）。本次新增 15 条超时值：

| 作业 | 新增 | 依据 |
|---|---|---|
| `rust-smoke` | 45 | 实测 836s |
| `rust-lint` | 30 | 实测 262s |
| `cargo-check`(Gate L) | 45 | 实测 394s |
| `rust-test` | 60 | 无实测，按 cargo-test 同量级放宽 |
| `db-tests` | 45 | 无实测 |
| `openapi-gate` | 40 | 实测 820s |
| `frontend-lint` | 30 | 实测 453s |
| `gate-selftest` | 20 | 实测 281s |
| `frontend-typecheck` | 25 | 无实测 |
| `design-system-check` | 15 | 无实测 |
| `mes-online-check` | 40 | 无实测 |
| `runtime-sql-contract-gate` | 45 | 无实测 |
| `rust-audit` | 30 | 无实测 |
| `security-scan` | 20 | 无实测 |
| `cargo-deny` | 20 | 无实测 |

取值原则是实测值的 2.5~3 倍：既能兜住偶发慢机，又不至于让真挂死拖满一小时。原本已有 `timeout-minutes` 的（`cargo-test` 30、`rust-coverage` 110、`frontend-build` 10、`migration-test` 30、`hrm-setup-smoke` 30、`frontend-test` 10、`frontend-coverage` 15、`lighthouse` 15）不动。

## 6. 仍然守 hosted 的作业，以及理由

| workflow | 作业 | 留 hosted 的理由 |
|---|---|---|
| `ci.yml` | Desktop Build（3 个 OS 矩阵） | Tauri 要 macOS/Windows 产物，还要 Linux 侧的 `libwebkit2gtk` 等系统库 |
| `ai-tests.yml` | ai-unit / ai-e2e / ai-performance / summary | `services:` 拉起 postgres/redis 容器、`sudo apt-get` 装 postgresql-client 与 k6、`playwright install --with-deps` 下载浏览器 |
| `e2e.yml`、`e2e-web.yml` | 5 条 UI/E2E 作业 | Playwright 浏览器依赖 + 长跑，且是 PR 高频触发 |
| `docker-build.yml` | 构建与推送镜像 | 需要 docker-in-docker，WSL2 池不具备 |
| `deploy-k8s.yml` | 部署 | 发布链路，凭证与集群访问需要隔离 |
| `storybook-docs.yml` | Pages 部署 | 依赖 GitHub Pages 的 environment/token |
| `main-guard.yml` | main 红灯开 Issue | **它监控的就是这个池的红灯**，自身不能依赖该池可用 |
| `cache-cleanup.yml` | 缓存清理 | 整条 job 依赖 `gh` CLI，池上可用性未验证 |
| `fmt-autofix.yml` | 格式化回写 | 持 `contents: write` 往别人分支推提交，一次性托管机器更干净 |
| `openapi-aggregated.yml` | 聚合 spec 生成 | `cargo run openapi-gen`（build 级，timeout 240 分钟），会长期占用 lane |

已上池、无需再讨论的：`ci.yml` 全部 job（除 Desktop Build 的 3 个 OS 矩阵外，53 处 `runs-on` 全在池上：9 条 lane-1、14 条 lane-2、其余 30 条通用）、`glossary-gate.yml`、`secret-scan.yml`（gitleaks / trivy 两条，早于 #1139 上池）、`derived-assets-drift.yml`。

## 7. 回滚

单条回滚：把该 job 的 `runs-on` 改回 `ubuntu-latest`（原为 `ubuntu-24.04` 的改回原值），提交即可，不需要动标签或 runner 注册。

整体回滚：`git revert` 引入池的提交。

池本身故障（runner 离线）：所有自托管 job 会停在 queued，**不会**自动回落 hosted。急用时按单条改 `runs-on` 临时绕过，事后再改回来。

## 8. 怎么验证一条作业该不该迁

```bash
# 1) 查它现在实际跑在哪个 runner 上（含历史结论）
gh api repos/paulwy/TOPEMS/actions/runs/<run_id>/jobs \
  --jq '.jobs[] | {name, labels, runner_name, conclusion}'

# 2) 查它有没有 hosted 独有能力（有输出就别迁）
grep -nE 'services:|sudo |apt-get|playwright|docker|macos-|windows-' .github/workflows/<file>.yml

# 3) 查池上有没有先例（同款命令已在自托管 job 上成功跑过，才算验证过）
grep -rn 'gh cache\|gh api' .github/workflows/ci.yml   # 例：gh CLI 无先例 → 不迁
```

判据是「有能力缺口就别迁」，不是「能用 hosted 就别迁」。

## 9. 变更历史

| 日期 | 变更 | 出处 |
|---|---|---|
| 2026-12-08 | 三条最重 Rust job + `changes` 在 push 事件上试分流到 lane-1 | 原 `ci.yml` 注释块 |
| 2026-12-09 | `ci.yml` 全部 job 迁池，取消「PR 留 hosted」，9 条重作业钉 lane-1；同仓 PR 守卫统一 | #1139 |
| 2026-12-09 | `derived-assets-drift` 迁通用池并补 PyYAML 兜底；过期分流注释改写；留 hosted 的 5 条作业各自写明理由 | 本文件同批提交 |
| 2026-12-09 | 14 条长作业显式钉 lane-2；15 条作业补 `timeout-minutes`；明确不用共享 concurrency 组 | 本文件同批提交 |
