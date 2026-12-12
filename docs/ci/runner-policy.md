# CI Runner 分流策略

**一句话**：能在这台局域网机器上跑的，一律上池；上池会把门禁挤死、或者自身逻辑要求「不能依赖这个池」的，才留 hosted。留 hosted 的每一条都在文件内有理由，不要凭感觉迁移。

本文所有数字取自 `.github/workflows/ci.yml` 的当前内容，改完 workflow 用 §8 的命令重算，不要手抄旧版数字——2026-12-10 之前这一版抄错了三处（§1 的池台数、§3/§4 的 lane 清单、§6 的 job 分布）。

## 1. 池构成

注册了 17 台（2026-12-11 池 API 实测）：`topems-win-01/02/03/04/05/08/09`、`topems-ws09-01…06`、`topems-ws10-01…04`，均为 WSL2 上的 Ubuntu，系统用户 `tykj`、`$HOME=/home/tykj`。命名里的 `win` / `ws09` / `ws10` 是宿主分组；改池后按同一命令重数，别沿用旧台数。

| lane 标签 | label 写法 | 承接 |
|---|---|---|
| lane-1 | `[self-hosted, linux, x64, topems-ci, lane-1]` | 17 个作业（§3） |
| lane-2 | `[self-hosted, linux, x64, topems-ci, lane-2]` | 27 个作业（§4） |
| 无 lane 标签 | `[self-hosted, linux, x64, topems-ci]` | 3 个全局作业：`changes`（diff 判定）、`ci-fast`（必过汇总）、`quality-gate`（收敛判定） |

标签组合并不整齐：多数台同时带 `lane-1,lane-2`，`topems-win-02` 只带 `lane-2`，`win-06`/`win-07` 额外带 `quarantine` 且长期 idle。**所以并发上限不是固定值，而是「那一刻同时在线、且带该标签的机器数」——当前有效并发约 7 槽。** 不要拿池 API 的 `status=offline` 判断可用性，它和作业能不能派发是脱钩的，看作业记录（`runner_name` 与 `busy`）才准。

实际标签是 `Linux`/`X64` 大写（GitHub 标签匹配不区分大小写，workflow 里写小写照样命中）。

### 共享 HOME 带来的坑

1. **写死路径的缓存会互踩**。`pnpm/action-setup` 的默认 `dest` 是 `~/setup-pnpm`，9 台共用同一目录：一台在 `pnpm install` 里用它的 `worker.js` 下载，另一台正在 `rm -rf` 同一目录 —— 表现为 `MODULE_NOT_FOUND: .../setup-pnpm/node_modules/.pnpm/pnpm@9.15.9/node_modules/pnpm/dist/worker.js` 或 `ENOTEMPTY: directory not empty, rmdir '.../setup-pnpm/...'`。2026-12-10 的两条 main 红门禁（`Frontend Lint`、`Design System Token Check`）就是这个，逐 step 核对下来全是安装期冲突，本地复跑是绿的。现在 15 处 `dest` 已改成 `~/setup-pnpm-${{ runner.name }}`，按 runner 隔离。
2. **`setup-node` 在池上是空转**。所有 `setup-node@v5` 都带 `if: runner.environment == 'github-hosted'` —— 池上被跳过，node 用 runner 自带的 `22.23.5`，`cache: 'pnpm'` 也随之不生效。改下载源（`mirror:` 输入）或改版本号，只影响 hosted。
3. **node 版本必须精确**。`node-version` 不能写 `'20'`/`'22'` 这类 LTS 别名：别名要先拉 manifest 才能解析，池的出口 IP 共享，60 次/小时的 API 配额被同池作业一起打满后 manifest 拉不到，就退化成直连下载并报 `Unable to find Node version '20'`（`run 48263632458` 18 秒红，日志里 `API rate limit exceeded for 106.117.85.173`）。精确版本命中 tool cache 秒过。本地由 `node-version-pinned` 门禁拦。
4. **`/usr/bin/python3` 没有 pip**。需要 PyYAML 的作业必须走 `ensurepip → pip --user → 显式失败` 三段兜底（模板见 `config-registry-gate` 里的 `Ensure PyYAML`）。

另外，`bash`、`/tmp`、`sudo apt-get` 在 WSL2 上都能用；容器化 `services:` 的可运行性仍是未验证项——带 `services:` 的 `db-tests`、`mes-online-check`、`runtime-sql-contract-gate`、`hrm-setup-smoke` 在池上还没有跑出过成功结论（历史作业多为 `cancelled` 且 `runner_name` 为空）。

## 2. 分流规则

- **同仓 PR 与 push 同池**。`#1139` 取消了早期「PR 留 hosted、push 才上自托管」的分流，统一用 `head.repo.full_name == github.repository` 守卫。
- **fork PR 的作业直接跳过**，既不进自托管，也不回落 hosted。这是有意的：自托管机器长期在线、复用凭据，不适合跑外部贡献者的代码。
- 需要 hosted 独有的能力（浏览器、容器、多 OS、Pages 部署），无论触发方式如何，一律 `runs-on: ubuntu-latest`。
- **hosted 化例外现在只剩 `ci-converge`**：它没有任何 `actions/checkout`（只有一段写 `$GITHUB_STEP_SUMMARY` 的 echo），不暴露托管 checkout 的截断问题，且职责就是「无论如何都要拿到终态」，托管永远有槽（K39）。
- `Detect Changes`（#1284 挪 hosted）、`ci-fast`（#1327 挪 hosted）在 2026-12-11 回到通用池（#1367 / #1370），`quality-gate` 同步回池并补 `timeout-minutes: 20`；原因是托管 runner 在本仓 checkout 系统性 `early EOF`，详见 `docs/database/known-gate-defects.md` K39。

## 3. lane-1 的 17 条

`core-menu-tenant-gate`、`db-tests`、`environment-check`、`frontend-audit`、`frontend-build`、`frontend-coverage`、`hrm-setup-smoke`、`lighthouse`、`mes-online-check`、`migration-test`、`nightly-failure-notify`、`runtime-sql-contract-gate`、`rust-coverage`、`rust-test`、`schema-defense-gate`、`seed-quality`、`slow-db-startup-test`。

判据：单次实测 ≥ 4 分钟，或属编译/容器服务类。放在同一组是为了让这些长作业**互相**串行，而不是同时压在同一台上互相拖死；代价是它们排队等彼此。这是 deliberate 的取舍。

**吞吐事实**（2026-12-09 16:43 观测）：单条 `Rust Smoke` 跑过 14 分钟以上，一次 run 的扇出远大于当时可用的并发槽。所以「全是 queued」是容量现实，不是池故障——判故障看 `busy` 与作业是否长期停在 0 步骤，别拿队列长度当指标。

## 4. lane-2 的 27 条

`api-audit-gate`、`axum-layer-gate`、`cargo-check`、`cargo-deny`、`cargo-test`、`changelog-gate`、`code-quality`、`connection-governance`、`error-silent-gate`、`frontend-gate`、`frontend-test`、`frontend-typecheck`、`gate-selftest`、`gate-static-lite`、`i18n-quality-gate`、`menu-health-gate`、`openapi-gate`、`permission-matrix-gate`、`prod-ledger-gate`、`rust-audit`、`rust-lint`、`rust-smoke`、`schema-boundary-gate`、`security-scan`、`shellcheck`、`status-provenance-gate`、`web-form-value-gates`。

`ci-converge` 与 `quality-gate` 已不在本组：前者留 hosted（无 checkout）、后者回通用池（见 §3 与 K39）。

判据与 lane-1 相同但方向相反：这些作业要么本身 30 秒到几分钟、要么必须 `pnpm install` 之后才能跑。钉 lane-2 是为了别让它们抢 lane-1 的槽。

**三个合并后的作业需要注意**（2026-12-10）：

| job | 合并了谁 | 为什么合 |
|---|---|---|
| `gate-static-lite` | `config-registry-gate`、`openapi-security-ratchet`、`date-type-audit`、`nullable-nonoption-gate`、`schema-defense-drift` | 全部只做「checkout + 跑仓库内脚本」，5 次 checkout 里有 4 次是重复 |
| `frontend-gate` | `frontend-lint`、`design-system-check` | 前置步骤逐字相同（checkout → pnpm setup → setup-node → `pnpm install`），合并省一次完整安装 |
| `error-silent-gate` | `error-handling-gate`、`silent-fallback-gate` | 都带 `fetch-depth: 0` 的完整历史 checkout，合并后深历史只拉一次 |

三者共同做法：**每个检查步 `continue-on-error`，末尾「汇总判定」读各步 `outcome`，任一 `failure`/`timed_out` 即 `exit 1`，`skipped` 不算红**。job 数少了，但「哪一条门禁红了」不丢——SUMMARY 会打出逐条表格，step 名保留原始语义。

## 5. 排队治理：单作业 timeout，不用共享 concurrency 组

**不要给重作业设同一个 concurrency group**。GitHub 的语义是同一 group 最多 1 个 running + 1 个 pending，第三条进入时会**取消**已经在 pending 的那条 —— `cancel-in-progress: false` 也拦不住，它只决定 running 那条是否被杀。于是扇出多条重作业时必然有作业被静默丢弃，丢的还是门禁。

workflow 级现状（`ci.yml` 顶层）：

```yaml
concurrency:
  group: ci-${{ github.event_name == 'pull_request' && format('pr-{0}-{1}', github.event.pull_request.head.repo.full_name, github.event.pull_request.head.ref) || format('push-{0}', github.sha) }}-${{ github.event_name }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

PR 侧按 `head.ref` 分组（#1295 已合入），同一分支的新 push 会取消旧 run —— 2026-12-10 实测 18 条在跑的 PR run 里有 10 条是同分支的历史 sha，全部在等槽。push 上不取消是有意的：2026-12-07 那轮 `#317`~`#320` 40 分钟连进，取消策略让 main「刚起就被掐断」，没有任何一条拿到完整结论。

替代做法是给独占槽上的长作业加 `timeout-minutes`：一条作业挂死就等于一个槽停摆（2026-12-08 那次 `setup-node` 下载卡 50 分钟就是这么堵住的）。

当前已设超时的作业：

| 作业 | timeout | 依据 |
|---|---|---|
| `rust-coverage` | 110 | llvm-cov 全量插桩，最贵 |
| `rust-test` | 60 | 含 `#[sqlx::test]` |
| `rust-smoke` / `cargo-check` / `db-tests` / `runtime-sql-contract-gate` | 45 | 实测 836s / 394s / — / — |
| `mes-online-check` / `openapi-gate` | 40 | — / 实测 820s |
| `rust-lint` / `cargo-test` / `rust-audit` / `migration-test` / `hrm-setup-smoke` / `frontend-gate` | 30 | 实测 262s 及其余无实测 |
| `frontend-typecheck` | 25 | 无实测 |
| `cargo-deny` / `security-scan` / `gate-selftest` / `error-silent-gate` / `gate-static-lite` | 20 | — |
| `frontend-test` / `frontend-build` / `schema-boundary-gate` / `schema-defense-gate` / `prod-ledger-gate` / `ci-fast` | 10 | — |
| `frontend-coverage` / `lighthouse` | 15 | — |
| `slow-db-startup-test` / `ci-converge` | 5 | 纯锚点 |

取值原则是实测值的 2.5~3 倍：兜住偶发慢机，又不至于让真挂死拖满一小时。**还有一批自托管作业没设超时**（`web-form-value-gates`、`connection-governance`、`shellcheck`、`changelog-gate`、`i18n-quality-gate`、`permission-matrix-gate`、`menu-health-gate`、`axum-layer-gate`、`api-audit-gate`、`code-quality`、`environment-check` 等）。它们是分钟级脚本门禁，暂不为害；但新增长作业必须同时给 timeout，否则一条挂死会静默吃掉一个槽。

## 5.5 action 预置：让 `uses:` 不再走 codeload

自建 lane 的出口访问 `codeload.github.com` 不稳，runner 在 `Set up job` 阶段拉 action 包
100 秒超时 ×3 次就直接判红（日志只有 `Failed to download archive ... after 3 attempts`，
`run actions/checkout@v5` 这一步），与改动内容无关。runner 只在 `_work*/_actions` 里没有
该 action 时才下载，所以把 action 提前铺进去就能彻底绕开这条链路。

**唯一入口**：`ops/runner/preseed-actions.sh`（在 runner 宿主上执行）。

```bash
ops/runner/preseed-actions.sh --list                       # 本仓 workflow 需要哪些 action（含 ref→sha）
ops/runner/preseed-actions.sh --check                      # 只读核对，有缺口退 1：给巡检用
ops/runner/preseed-actions.sh --apply                      # 补齐，可重复执行
ops/runner/preseed-actions.sh --apply --bundle /data/acts   # 完全离线：从本地 tar 目录铺
```

三条不能凭直觉改的口径（K50 实测）：

1. **缓存键是 `uses:` 的字面量**：`actions/checkout@v5` 落在 `_actions/actions/checkout/v5/`；
   只有 sha 钉住的 action 才用 sha 作键。脚本两种都铺，少一种就有一半不命中。
2. **完成标记是同级的 `<key>.completed` 文件**，内容必须是 `MM/DD/YYYY HH:MM:SS-`
   （`date "+%m/%d/%Y %H:%M:%S"` 再接 `-`）。写空文件或 `instant` 之类占位，runner 解析失败
   等于没缓存，照旧下载。
3. **必须连 `.github/actions/*/action.yml` 一起扫**：只扫 `workflows/*.yml` 会漏掉复合动作里
   嵌的 `uses:`，而 `Swatinem/rust-cache@v2` 恰好写在 `setup-rust/action.yml` 里——它才是
   `Migration Up-Down-Up` / `Rust Lint` 那条红的真凶。

维护约定：

- workflow 新增或升级任何 `uses:`，同一批改动里在宿主跑一次 `--apply`，再跑 `--check` 确认全绿。
  升级 ref（`v4`→`v5`）等同于新增一个键，旧键留着不删也无害。
- 巡检脚本可直接接 `--check`：退出码 1 就是「这台机器上又有 job 会去下载 action」。
- 历史上这套预置是宿主上的 `distact4.sh`（未入仓、按需手改），已由本脚本取代；宿主上的旧脚本
  可以删，避免两份实现各按一半口径铺。

## 6. 仍然守 hosted 的作业，以及理由

| workflow | 作业 | 留 hosted 的理由 |
|---|---|---|
| `ci.yml` | `Detect Changes` | 1 秒级判定，占池槽是负收益（#1284） |
| `ci.yml` | Desktop Build（3 个 OS 矩阵） | Tauri 要 macOS/Windows 产物，Linux 侧还要 `libwebkit2gtk` 等系统库 |
| `ai-tests.yml` | ai-unit / ai-e2e / ai-performance / summary | `services:` 拉 postgres/redis、`sudo apt-get` 装 postgresql-client 与 k6、`playwright install --with-deps` |
| `e2e.yml`、`e2e-web.yml` | 5 条 UI/E2E 作业 | Playwright 浏览器依赖 + 长跑，且 PR 高频触发 |
| `docker-build.yml` | 构建与推送镜像 | 需要 docker-in-docker，WSL2 池不具备 |
| `deploy-k8s.yml` | 部署 | 发布链路，凭证与集群访问需要隔离 |
| `storybook-docs.yml` | Pages 部署 | 依赖 GitHub Pages 的 environment/token |
| `main-guard.yml` | main 红灯开 Issue | **它监控的就是这个池的红灯**，自身不能依赖该池可用 |
| `cache-cleanup.yml` | 缓存清理 | 整条 job 依赖 `gh` CLI，池上可用性未验证 |
| `fmt-autofix.yml` | 格式化回写 | 持 `contents: write` 往别人分支推提交，一次性托管机器更干净 |
| `openapi-aggregated.yml` | 聚合 spec 生成 | `cargo run openapi-gen`（build 级，timeout 240 分钟），会长期占用 lane |

### `ci.yml` 的 49 个 job 怎么分布

| 去向 | 数量 |
|---|---|
| `ubuntu-latest` | 1（`ci-converge`） |
| `${{ matrix.os }}`（3 个实例） | 1（`desktop-build`） |
| 池 lane-1 | 17 |
| 池 lane-2 | 27 |
| 池通用标签（`changes` / `quality-gate` / `ci-fast`） | 3 |
| **合计** | **49** |

其余 workflow（`glossary-gate.yml`、`secret-scan.yml`、`derived-assets-drift.yml`）早已上池，无需再讨论。

## 7. 回滚

单条回滚：把该 job 的 `runs-on` 改回 `ubuntu-latest`（原为 `ubuntu-24.04` 的改回原值），提交即可，不需要动标签或 runner 注册。

整体回滚：`git revert` 引入池的提交。

池本身故障（runner 离线）：所有自托管 job 会停在 queued，**不会**自动回落 hosted。急用时按单条改 `runs-on` 临时绕过，事后再改回来。

**合并类改动单独回滚**：`gate-static-lite` / `frontend-gate` / `error-silent-gate` 各自是独立 commit，revert 单个 commit 即可回到「多个独立 job」的旧形态，不牵动迁移与数据。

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

**数字自查**（改完 `ci.yml` 跑一遍，本文 §3/§4/§6 的数字必须与它一致）：

```bash
python3 - <<'PY'
import collections, yaml
jobs = yaml.safe_load(open('.github/workflows/ci.yml'))['jobs']
c = collections.Counter()
for n, j in jobs.items():
    ro = j.get('runs-on')
    c[ro if isinstance(ro, str) else ','.join(ro)] += 1
print('总 job =', len(jobs))
for k, v in c.most_common():
    print(f'{v:>3}  {k}')
PY
```

## 9. 变更历史

| 日期 | 变更 | 出处 |
|---|---|---|
| 2026-12-08 | 三条最重 Rust job + `changes` 在 push 事件上试分流到 lane-1 | 原 `ci.yml` 注释块 |
| 2026-12-09 | `ci.yml` 全部 job 迁池，取消「PR 留 hosted」，9 条重作业钉 lane-1；同仓 PR 守卫统一 | #1139 |
| 2026-12-09 | `derived-assets-drift` 迁通用池并补 PyYAML 兜底；过期分流注释改写；留 hosted 的 5 条作业各自写明理由 | 同批提交 |
| 2026-12-09 | 14 条长作业显式钉 lane-2；15 条作业补 `timeout-minutes`；明确不用共享 concurrency 组 | 同批提交 |
| 2026-12-10 | `pnpm/action-setup` 的 `dest` 按 `runner.name` 隔离（15 处：`ci.yml` 10 / `e2e.yml` 3 / `ai-tests.yml` 1 / `e2e-web.yml` 1），消除共享 HOME 的安装期互踩 | #1270 |
| 2026-12-10 | `Detect Changes` 迁 `ubuntu-latest`，不再占池槽 | #1284 |
| 2026-12-10 | 5 条静态门禁合并为 `gate-static-lite`、前端两条合并为 `frontend-gate`、错误出口与静默归零合并为 `error-silent-gate`；`ci.yml` job 53 → 49（三次合并合计 55 → 49） | #1309 / #1310 / #1313 / #1314 |
| 2026-12-11 | `Detect Changes` 回通用池（托管 checkout 系统性 `early EOF`） | #1367 |
| 2026-12-11 | `ci-fast` 回通用池；`quality-gate` 回池并补 `timeout-minutes: 20`；`ci-converge` 留 hosted（无 checkout 的 echo 锚点）；同批把台数 / lane-2 27 / 通用 3 的计数与 §3 的例外清单同步为实测值 | #1370 / 本 PR |
