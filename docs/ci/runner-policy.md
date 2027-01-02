# CI Runner 分流策略

**一句话**：push 事件能上池的一律上池；PR 事件按重量分层——重型作业（Rust 编译、DB/前端 build）PR 也上池吃本地缓存，分钟级静态门禁、`tail` 收尾、`changes` 和 `ci-converge` 留 hosted，因为「监控池子的 job 不能依赖池子可用」。留 hosted 的每一条都在文件内有理由，不要凭感觉迁移。

本文所有数字取自 `.github/workflows/ci.yml` 的当前内容，改完 workflow 用 §8 的命令重算，不要手抄旧版数字——2026-12-10 之前这一版抄错了三处（§1 的池台数、§3/§4 的 lane 清单、§6 的 job 分布）。

**池的台数与标签的唯一来源是 `docs/ci/runner-inventory.json`**（逐台登记，`scripts/ci/check-runner-labels.py --check` 在每次 PR 校验，每日还有 API 对账）。本文 §1 的台数是**人读快照**，只用于讲分流逻辑；两者不一致时以 JSON 为准，并把本文改过来——文档里手抄的台数一定会过期，2026-12-24 这一天就过期了两次（46 → 47 台，`rust` 5 → 6 台，`ws01-02` 上线）。

## 1. 池构成

注册了 **49 台**（2026-12-28 06:40 UTC 池 API 实测，全部 `online`）：`topems-ws01-01…02`、`topems-ws03-01…08`、`topems-ws04-01…09`、`topems-ws06-01…04`、`topems-ws07-01…04`、`topems-ws08-01…02`、`topems-ws09-01…06`、`topems-ws10-01…14`。全部是 WSL2 上的 Ubuntu，系统用户 `tykj`、`$HOME=/home/tykj`。

命名的第一段是**宿主**（`ws01` / `ws03` / `ws04` / `ws06` / `ws07` / `ws08` / `ws09` / `ws10`），第二段是该宿主上的实例序号。2026-12-13 那版写的 `topems-win-01…11` 已经不存在：原来的 `win-*` 是 WS04 上的旧注册名，现统一为 `topems-ws04-01…09`。翻旧日志时注意这两套名字指的是同一批宿主。

标签已从「lane-1 / lane-2 二分」改成「按作业重量分组」，**六组并存**：

| 标签 | label 写法 | 台数 | 承接 |
|---|---|---|---|
| `io` | `[self-hosted, linux, x64, topems-ci, io]` | 30 | 12 个 IO / 服务型作业（§3.1）。2026-12-30 从 22 增量到 30：`ws10-01…08` 八条原本只带 `lane-2`+`tail` 的空闲 lane 增量补 `io`（原标签全部保留），依据是近 24 小时 543 个 job 的排队实测——唯一有真实等待的就是 `io`（avg 1.6min / p90 6.8min / max 11.8min，全是 `Frontend Tests`·`Coverage` 的 shard-4/5），`heavy`/`db`/`rust`/`spec`/`lane-1`/`lane-2` 全部 ≤0.1min 零排队，因此只补 `io`、不扩其它池。这 8 台 `MemoryHigh=12G`（`ws10-01` 为 17G）、`MemoryMax=16–23G`，既有 `io` lane 实测峰值 6.6–7.5G，远低于门槛，故未动内存上限 |
| `db` | `[self-hosted, linux, x64, topems-ci, db]` | 8 | **DB 长跑专用**（§3.4）：`ci-heavy.yml` 的 `db-tests`（180min）、`migration-test`、`hrm-setup-smoke`、`runtime-sql-contract-gate`（2026-12-31 从 `lane-1` 迁入）。`ws03-01/05/06/08` + `ws04-05/06/08/09`。⚠ 2026-12-30 实测：这 8 台**全部同时带 `io`**（`db ⊂ io`）。2026-12-27 记录的「从 `io` 拆出 7 条纯 io lane 并摘掉其 `io`」没有落到 runner 侧，`db` 与 `io` 的隔离并未真正建立，容量规划要按重叠算 |
| `heavy` | `[self-hosted, linux, x64, topems-ci, heavy]` | 20 | 4 个 Rust / 编译型作业（§3.2）。**2027-01-01 起口径是「每条 `CI Heavy` run 占 2 个 heavy 槽」**，不是 4 个——合并了 `rust-smoke`/`rust-lint`/`cargo-check`/`cargo-test` 四条（见 §3.2 与 `runner-hardening.md` 坑 G）。槽位数改看现状：2026-12-31 `#2698` 把 16 抬到 20（`ws03-03/04` + `ws04-01/02` 增量补 `heavy`，原标签保留） |
| `tail` | `[self-hosted, linux, x64, topems-ci, tail]` | 14 | 2 个收尾作业：`ci-fast`、`quality-gate`（§3.3），仅 push 事件。⚠ 2026-12-30 实测 14 台（`ws10-01…14` 全部带 `tail`）：2026-12-28 记录的「从 14 收到 6（只留 `ws10-09…14`）」没有落到 runner 侧，因此 `lane-2 ⊂ tail` 的重叠仍然存在（`ws10-01…08` 同时带 `lane-2` 与 `tail`） |
| `lane-1` | `[self-hosted, linux, x64, topems-ci, lane-1]` | 4 | 6 个长静态门禁（§4.1），`ws09-01…04`；PR 侧 `runtime-sql-contract-gate` 已于 2026-12-31 迁 `db` |
| `lane-2` | `[self-hosted, linux, x64, topems-ci, lane-2]` | 10 | 15 个分钟级静态门禁（§4.2），`ws10-01…08` + `ws06-03`/`04`（2026-12-28 新增第二宿主，消掉 lane-2 单点） |
| `spec` | `[self-hosted, linux, x64, topems-ci, spec]` | 8 | **OpenAPI spec 门禁专用**：`ws03-01`/`02`/`07` / `ws06-02` / `ws07-01`/`02`/`04` / `ws09-06`（2026-12-28 从 6 扩到 8：`ws03-01/02` 是两条空闲 `io` lane，同时带 `io` 与 `spec`），已由 `#2276` 把 `W6-C · spec` 从共享 `lane-2` 切过来，`runner-inventory.json` 里该池 `required: true`。此前的形态是 spec 与 15 条分钟级门禁抢同一批 `lane-2`，队列一深就先丢 spec（`runner=null` + `cancelled`） |
| `rust` | `[self-hosted, linux, x64, topems-ci, rust]` | 9 | **Rust Tests 专用子集**（核数由宿主 cgroup `CPUQuota` 决定、不承诺机型，见 `runner-hardening.md` 坑 E）。⚠ 2026-12-30 实测 9 台：`ws01-01/02`、`ws06-01/02`、`ws07-04`、`ws08-01/02`、`ws09-01/02`（2026-12-25 记录的 6 台已过期）。2026-12-25 `#2205` 起 `ci-heavy.yml` 的 `rust-test` 已显式 `runs-on: …, rust`，不再是零引用 |

按宿主看实际标签组合（2026-12-30 按池 API 实测）：

| 宿主 | 台数 | 自定义标签 |
|---|---:|---|
| WS01 | 2 | `heavy,rust` |
| WS03 | 8 | 1× `db,io,spec`（`01`）+ 1× `io,spec`（`02`）+ 2× `io`（`03`/`04`）+ 3× `db,io`（`05`/`06`/`08`）+ 1× `spec`（`07`） |
| WS04 | 9 | 5× `io`（`01…04`、`07`）+ 4× `db,io`（`05`/`06`/`08`/`09`） |
| WS06 | 4 | 2× `heavy,rust`（`01`，其中 `02` 另带 `spec`）+ 2× `lane-2`（`03`/`04`） |
| WS07 | 4 | `heavy`（`01`/`02` 另带 `spec`，`04` 另带 `rust,spec`） |
| WS08 | 2 | `heavy,rust` |
| WS09 | 6 | `heavy`（`01…04` 另带 `lane-1`，`01`/`02` 另带 `rust`，`06` 另带 `spec`） |
| WS10 | 14 | 8× `io,lane-2,tail`（`01…08`）+ 6× `io,tail`（`09…14`） |

组合并不整齐，三处要点，都是踩过的：

- **`rust` 不是 `heavy` 的子集别名。** 9 台全部同时带 `heavy`（`ws01-01/02`、`ws06-01/02`、`ws07-04`、`ws08-01/02`、`ws09-01/02`）——一台机器同一时刻只跑一个 job，所以 `rust` 作业是**直接和 `heavy` 抢这 9 台**；`ws01-01/02` 是 WS01 上的两个实例；按 `#2162` 正文自述，该机跨境链路 SYN 重传 20–30%、曾在 `#10466` 丢过一次 Cargo Test。`#2162` 的现场：同一条 `rust-test` 落到 `ws01-01` 时 `Build tests with nextest` 跑 90 分钟仍未出 `Summary`、整条 run 被 cancel，落到 `ws08-01` 则 90 分钟以上才走完编译。**算 `rust` 的期望值要把 `ws01-01/02` 单独拎出来。** 落 `ws01-01/02` 的 `rust-test` 一律按「跨境链路问题」处理——允许直接重跑，**不作为门禁结论**（判据：`Build tests with nextest` 超 90 分钟，**拉全量日志命中 `Could not resolve host` 即判**；无该串但 build 步没有 `Summary`——被上限终止时日志尾部常常为空——同样按跨境归因处理，不当作代码结论）。
- **`tail` / `lane-2` / `io` 在 `ws10-01…08` 上三者重叠。** 2026-12-30 实测 `ws10-01…08` 同时带 `io,lane-2,tail`：12-28 计划的「`tail` 收到 6 台、把 `lane-2` 与 merge 后的 `ci-fast` 拆开」没有落到 runner 侧，所以「一次 merge 的 `ci-fast` 和 PR 的 `lane-2` 抢同一 8 台」的问题**依然存在**；`tail ⊂ io`（14 台全在 `io` 的 30 台内）同理。若要按 12-28 的设计真正拆开，得对 `ws10-01…08` 执行摘 `tail` ——属 RL-9 方向的变更，需先改 `runner-inventory.json` 再动 runner 侧。
- **`lane-1` / `lane-2` 互不重叠，也不再同池。** `lane-1` 4 台 = `ws09-01…04`（同时带 `heavy`），`lane-2` 10 台 = `ws10-01…08` + `ws06-03`/`04`（2026-12-28 新增，使 `lane-2` 不再单宿主）。其余宿主不带静态门禁标签。

**并发上限不是固定值，而是「那一刻同时在线、且带该标签的机器数」——`io` 30、`db` 8、`heavy` 16、`tail` 14、`lane-1` 4、`lane-2` 10、`rust` 9、`spec` 8。** 池的总并发天花板是 49，`heavy` 的实际天花板是 20（20 台里 18 台兼了 `rust` / `io` / `lane-1` / `spec`，纯 `heavy` 只有 2 台）；`rust` 最多 9 并发，且 9 台全部与 `heavy` 共享；`db` 8 台与 `tail` 14 台都落在 `io` 之内。不要拿池 API 的 `status=offline` 判断可用性，它和作业能不能派发是脱钩的，看作业记录（`runner_name` 与 `busy`）才准。

**台数是快照，改池后按下面的命令重数，别沿用本文数字**（2026-12-13 这版写 29 台、2026-12-15 的只读审计 33 台、现在是 49 台——两周涨 14 台，这一行烂得很快）：

```bash
# 这个接口要 repo admin：hbtykj / topmap163 的 token 都是 403，
# WS04 上 `gh` 登录的 paulwy（`gh auth status` 的 Active account）可以。
gh api --paginate 'repos/paulwy/TOPEMS/actions/runners?per_page=100' \
  --jq '.runners[] | [.name, .status, (.busy|tostring), ([.labels[].name]|join("+"))] | @tsv' | sort

# 标签覆盖（每档台数）
gh api --paginate 'repos/paulwy/TOPEMS/actions/runners?per_page=100' \
  --jq '.runners[].labels[].name' | sort | uniq -c | sort -rn
```

改标签用 `PUT /repos/{owner}/{repo}/actions/runners/{runner_id}/labels`（2026-12-13 实测可用）：只替换自定义标签，`self-hosted` / `Linux` / `X64` 三个只读标签保留，runner 不重启、正在跑的 job 不中断，**不需要 `config.sh remove` + 重新注册**。

实际标签是 `Linux`/`X64` 大写（GitHub 标签匹配不区分大小写，workflow 里写小写照样命中）。

### 共享 HOME 带来的坑

1. **写死路径的缓存会互踩**。`pnpm/action-setup` 的默认 `dest` 是 `~/setup-pnpm`，全池共用同一目录（当时 29 台，现 47 台）：一台在 `pnpm install` 里用它的 `worker.js` 下载，另一台正在 `rm -rf` 同一目录 —— 表现为 `MODULE_NOT_FOUND: .../setup-pnpm/node_modules/.pnpm/pnpm@9.15.9/node_modules/pnpm/dist/worker.js` 或 `ENOTEMPTY: directory not empty, rmdir '.../setup-pnpm/...'`。2026-12-10 的两条 main 红门禁（`Frontend Lint`、`Design System Token Check`）就是这个，逐 step 核对下来全是安装期冲突，本地复跑是绿的。现在 15 处 `dest` 已改成 `~/setup-pnpm-${{ runner.name }}`，按 runner 隔离。

   `dest` 只隔离了 pnpm 二进制，**store 是另一层**，默认 `~/.local/share/pnpm/store/v3` 同样全池共享：同宿主多实例并发 `pnpm install` 会把 store 索引写坏，报 `ERR_PNPM_READ_FROM_STORE Unexpected end of JSON input`（`#1590` 的 run `49017274089` 里 `Frontend Gate` 与 4 条 Rust / 扫描 job 同时红，`runner_name` 全落在 `topems-ws10-0*`）。现在 9 个 `pnpm install` 步骤与 7 个带 `cache: 'pnpm'` 的 `setup-node` 步骤成对带 `npm_config_store_dir: ${{ runner.temp }}/../.pnpm-store`——`runner.temp` 是 `_work-N/_temp`，`..` 即 `_work-N`，隔离粒度落在实例上：同实例跨 job 复用所以缓存仍热，不同实例互不可见。**成对是硬约束**：`setup-node` 的 `cache: 'pnpm'` 靠 `pnpm store path` 算目录，install 换了 store 而它不换就永远不命中；新增 job 漏一处直接退回假红。前提是每个实例各有独立 `_work*`，共享就退化成同宿主共享。细节与踩坑见 `known-gate-defects.md` K62。
2. **`setup-node` 在池上是空转**。所有 `setup-node@v5` 都带 `if: runner.environment == 'github-hosted'` —— 池上被跳过，node 用 runner 自带的 `22.23.5`，`cache: 'pnpm'` 也随之不生效。改下载源（`mirror:` 输入）或改版本号，只影响 hosted。
3. **node 版本必须精确**。`node-version` 不能写 `'20'`/`'22'` 这类 LTS 别名：别名要先拉 manifest 才能解析，池的出口 IP 共享，60 次/小时的 API 配额被同池作业一起打满后 manifest 拉不到，就退化成直连下载并报 `Unable to find Node version '20'`（`run 48263632458` 18 秒红，日志里 `API rate limit exceeded for 106.117.85.173`）。精确版本命中 tool cache 秒过。本地由 `node-version-pinned` 门禁拦。
4. **`/usr/bin/python3` 没有 pip**。需要 PyYAML 的作业必须走 `ensurepip → pip --user → 显式失败` 三段兜底（模板见 `config-registry-gate` 里的 `Ensure PyYAML`）。

另外，`bash`、`/tmp`、`sudo apt-get` 在 WSL2 上都能用；容器化 `services:` 在池上是可用的，但**宿主机端口必须随机映射**（写 `- "5432"` 而不是 `- "5432:5432"`），否则同一宿主上的两个 runner 会撞端口，第二个 job 死在服务启动阶段。修法与完整的 job 清单见 `runner-hardening.md` 第一节。

## 2. 分流规则

- **PR 事件分层，push 全上池**。`#1139` 曾取消「PR 留 hosted」，2026-12-12 的 K56 又把它分层（见 `ci.yml` 顶部 `concurrency` 上方的注释块）：
  - **重型（`io` / `heavy`，外加 `openapi-spec-gate` / `openapi-ast-gate`、`runtime-sql-contract-gate`、`seed-quality`、`core-menu-tenant-gate`、`gate-selftest`）PR 也走自建 lane**，吃本地常驻缓存与工具链。
  - **托管保留**：`changes`（最先跑、必须最快）、`lane-1` / `lane-2` 的分钟级静态门禁（17 个）、`tail` 收尾（`ci-fast` / `quality-gate`）、`ci-converge`——即「监控池子的 job 不能依赖池子可用」。
  - 落到 `ci.yml` 的写法：这 20 个 job 的 `runs-on` 是 `${{ github.event_name == 'pull_request' && 'ubuntu-latest' || fromJSON('[...]') }}`，PR 走托管、push 走池；其余 24 个自托管 job 直接写死标签。
- 同仓守卫 `head.repo.full_name == github.repository` 仍在（`ci.yml` 里 44 处），fork PR 的作业直接跳过，既不进自托管，也不回落 hosted。这是有意的：自托管机器长期在线、复用凭据，不适合跑外部贡献者的代码。
- 需要 hosted 独有的能力（浏览器、容器、多 OS、Pages 部署），无论触发方式如何，一律 `runs-on: ubuntu-latest`。
- **`ci-fast` / `quality-gate` 现在钉 `tail` 标签，不再落通用池**。它们 PR 走托管、push 走 `tail`；`tail` 组 6 台（§3.3，且与 `io` 重叠），保证这两条必过汇总不会因为通用的 `io` / `heavy` 槽被重活占满而排队。
- 历史沿革：`Detect Changes`（#1284 挪 hosted）、`ci-fast`（#1327 挪 hosted）在 2026-12-11 回到通用池（#1367 / #1370），`quality-gate` 同步回池并补 `timeout-minutes: 20`，起因是托管 runner 在本仓 checkout 系统性 `early EOF`（`docs/database/known-gate-defects.md` K39）。K48 让 47 处 checkout 显式钉 `head.sha` 后该根因消除，K56 才把 PR 侧重新按重量分层。

## 3. 重作业组：io / heavy / tail

### 3.1 `io` 的 12 条

`db-tests`、`frontend-build`、`frontend-coverage`、`frontend-gate`、`frontend-typecheck`、`hrm-setup-smoke`、`lighthouse`、`migration-test`、`security-scan`、`slow-db-startup-test`、`web-form-value-gates`。

判据：要么起 `services:` 容器（pg 类，见 `runner-hardening.md` 第一节），要么必须完整 `pnpm install` / browser 依赖，要么是扫描器。共同点是**重 IO、轻 CPU**，跑在 30 台带 `io` 的机器上（2026-12-30 实测），不会挤占 Rust 编译的 CPU。

### 3.2 `heavy` 的 5 条

`rust-static`、`rust-unit`、`rust-doctest`、`mes-online-check`、`rust-coverage`。

**2027-01-01 合并（每 run 槽位 4→2）**：原 `rust-smoke` / `rust-lint` / `cargo-check` / `cargo-test` 四条只 `needs: changes`、彼此不依赖，因此**一条 `CI Heavy` run 的峰值会同时占 4 个 heavy 槽**——20 槽只够 5 条 run 并发，而当天实测 heavy 队列 39 个 job / 23 条 run、最久等 59 分钟，同期单个 heavy job 只有 7–30 分钟，20 台 heavy lane 一条都没进 ≥20% 限流名单：**瓶颈是「每条 run 要几个槽」，不是 CPU 配额、也不是任务失败**（24 小时 35 条 heavy run 里 `failure=0`）。合并口径：

| 新作业 | 由谁合并 | 判定体 |
| --- | --- | --- |
| `rust-static`（`Rust Static (fmt + clippy + cargo check)`） | `rust-lint` + `cargo-check`（Gate L） | `cargo fmt --check --all`、`cargo clippy <affected> --all-targets -- -D warnings`、`RUSTFLAGS="-D warnings" SQLX_OFFLINE=true cargo check <affected> --all-targets`，三条逐字保留；job 上限 75→90 |
| `rust-unit`（`Rust Unit (5-service smoke + route parity)`） | `rust-smoke`（2027-01-02 起只保留这一半） | 5-service `smoke` + scm `openapi_route_parity`，job 上限 45 |
| `rust-doctest`（`Rust Doctest (workspace --doc)`） | `cargo-test` 的 doctest 半（2027-01-02 从 `rust-unit` 拆回独立作业） | `cargo test --workspace --doc`，step 上限 110、job 上限 150；**不再挂 `RUSTC_WRAPPER=""`**，改复用宿主 sccache |

槽位账：合并前每条 run 约 4 槽 × 20 分钟 ≈ 80 槽·分，合并后约 2 槽 × 40 分钟 ≈ 80 槽·分——**总工作量不变，峰值并发腰斩**，因此 20 槽从「5 条 run」变成「10 条 run」并发。代价已知并接受：单 PR 的 heavy 墙钟由 ~23 分钟拉长到 ~50–60 分钟，且 fmt/clippy 红会连带挡住 `cargo check` 的结论（同一份日志里按步骤名定位）。`rust-test` / `rust-coverage` 的 `needs` 同步改成 `[changes, rust-static]`；`heavy-verdict` 的 needs / `RESULTS` / 两条 `want` / step summary 表格同步按新作业名一一对应（判据口径未变：`rust-static` 带 `NO_SKIP`，`rust-unit` 沿用原 `cargo-test` 不看 `skip_rust` 的老口径）。

**2027-01-02 再拆（每 run 槽位 2 → 3）**：合并的代价在原记录里是「单 PR 的 heavy 墙钟由 ~23 分钟拉长到 ~50–60 分钟」，当天实测兑现成了阻塞——三条 PR 的 `Rust Unit` 分别在 `ws03-03` / `ws04-01` / `ws07-01` **三条不同 runner** 上同时跑到 48–52 分钟仍未收尾，`Heavy Verdict · 长跑汇总` 迟迟不能绿（它是必过 check），整条合入队列被这一个串行作业拖住；而 50 分钟的主体是 doctest 侧按老口径 `RUSTC_WRAPPER=""` 全量重编 43 个 crate。

处置：把 doctest 拆回独立作业 `rust-doctest`，并把 doctest 侧改回用 sccache（`cargo-test` 的 `enable-sccache: false` 是合并前的保守默认）。效果：`rust-unit` 只需 45 分钟就够（smoke ≤20 + parity ≤5 + 余量），轻量准入的红 ~12 分钟即可见；doctest 并行占自己的槽位且编译段可命中跨 run 缓存。槽·分不再按「相加」而是「取大」，加一条槽换来更短的墙钟。

`rust-test` 已于 2026-12-25（`#2205`）迁到 `rust` 档：它在 `heavy` 落 4 核 lane 时 `Build tests with nextest` 三次撞满 60 分钟 step 上限（job `159392824875` ws09-02 60m13s、`159606542446` ws09-03 60m16s、`159774532871` ws07-04 60m31s），而 `rust` 档是从 `heavy` 长跑里拆出来的 6 条独立 lane（核数由 cgroup `CPUQuota` 决定，不按机型承诺）。另有一次 `159706925628` 是 `cancelled`（51m52s，被新 run 取代），不算超时，仅作旁证。

判据：Rust 编译 / llvm-cov 插桩，单条峰值 8–10 GB 内存、吃满多核。2026-12-30 实测 **16 台**带 `heavy`（`ws01` 2 + `ws06` 2 + `ws07` 4 + `ws08` 2 + `ws09` 6；2026-12-24 记的是 14 台，`ws01` 两台当时没算进来），**全池 16 台里有 14 台还兼了 `rust`/`lane-1`/`spec`，纯 `heavy` 只剩 2 台**，这是最紧的一档。加 `heavy` 作业前先按 §1 的命令重数——这一档的构成变动最频繁（2026-12-13 这版记的是 19 台，并写「`ws09` 整组没有 `heavy`」；现状是 `ws09` 6 台全带 `heavy`，别信历史数字）。同机核数与单 job 配额见 `/etc/topems/pool.yaml` 的实测 `cores`（`runner-hardening.md` 的主机表是 2026-12-15 事故快照，不是现状）；按 `#2162` 的采样，`ws09` 是每 job 最少的一档（`ws09-01` 上 55 分钟只吃到 0.29 核 / 配额 4 核），`rust-test` 这种 35 分钟量级的活落上去会拖到 80 分钟以上——`rust`（§1）就是为此拆出来的子集。

### 3.3 `tail` 的 2 条

`ci-fast`（main 唯一必过 check）、`quality-gate`（收敛判定）。

`ci-fast` 不干活、只汇总：它必须**最后跑、且不能被别的 job 堵住**。所以单独给 `tail` 标签。⚠ 2026-12-30 实测是 **14 台**（`ws10-01…14` 全部带 `tail`）：12-28 计划的「收到 6 台（只留 `ws10-09…14`）」没有落到 runner 侧，`ws10-01…08` 仍叠着 `lane-2`+`tail`，一次 merge 的 `ci-fast` 与 PR 的 `lane-2` 依旧抢同一批机器。这 14 台**不是独占槽位**——它们全都带 `io`，收尾 job 会和 `io` 作业抢机器；`tail` 的需求只有 2 条并发，14 槽的余量很大，队列问题更可能来自同槽被 `lane-2`/`io` 长作业占住，先查占用再谈扩槽；旧版「`win-10` / `win-11` 只带 `tail`、不参与 `io` / `heavy` 竞争」的形态已经不存在。`ci-fast` 排队变长时先查这一条，再考虑给 `tail` 留独占实例。

**吞吐事实**（2026-12-09 16:43 观测）：单条 `Rust Smoke` 跑过 14 分钟以上，一次 run 的扇出远大于当时可用的并发槽。所以「全是 queued」是容量现实，不是池故障——判故障看 `busy` 与作业是否长期停在 0 步骤，别拿队列长度当指标。

### 3.4 `db` 的 4 条

`db-tests`（`Gate · DB integration tests`，180min）、`migration-test`（`Migration Up-Down-Up Test`，45min）、`hrm-setup-smoke`（`Gate · HRM setup API smoke`，45min）、`runtime-sql-contract-gate`（`Gate · runtime SQL contract`，60min）。四者都要真实 PostgreSQL + 建库/迁库，单条能吃到几十分钟到 3 小时。

**`runtime-sql-contract-gate` 2026-12-31 从 `lane-1` 迁来**：它原本钉 `lane-1` 的理由是「要 `services.postgres` 的 pgvector 容器」，同日改宿主 PG18 后这个前提消失（宿主 PG18 自带 vector，8/8 台实测）；而 `lane-1` 只有 4 条 lane、全在 `ws09` 一台，本作业又是 `heavy-verdict` 里**唯一**钉 `lane-1` 的 PR 侧消费者，于是两次成为全仓串行点：12-30 夜 ws09 关机 ⇒ `lane-1` 0/4 ⇒ 本作业排队 12h+ ⇒ `heavy-verdict` 不产出 ⇒ 所有 PR 405「Heavy Verdict is expected」；12-31 批量放行后 20 条 heavy run 每条占一个 `lane-1` 槽，排队超过一天。迁到 `db` 后槽位 4→8 且跨 `ws03`+`ws04` 两台宿主，`heavy-verdict` 的 needs 里不再有 `lane-1` 作业。

**为什么单开一池**（2026-12-27 实测）：这三个作业原先挂 `io`，与 `frontend-gate`（50min）、`frontend-coverage` 等 PR 侧作业抢同一批 22 台机器。中午 11:5x 的现场是 43 个 pending job 里 `io` 占 29，其中 db 系列并发达 8——一条 180min 的 `db-tests` 压上去，前端作业就被顶到十几分钟起步。当时的计划是拆走后 `db` 与 `io` **零重叠**（7 条纯 io lane 摘 `io` 只留 `db`）。⚠ 2026-12-30 实测：这个摘除**没有落到 runner 侧**，8 台 `db` lane 仍全部带 `io`（`db ⊂ io`），所以「DB 长跑堵不到前端」这条隔离目前只是名义上的——db 与前端仍在抢同一批槽。

**代价与边界**：
- `io` 在 2026-12-27 从 22 降到 15（当时口径），2026-12-30 实测已回到 30（`ws10-01…08` 补 `io`）；中午那波 29 个 io pending 里 8 个是 db 系列，扣掉后仍在余量内。
- `db` 实测 8 台（`ws03-01/05/06/08` + `ws04-05/06/08/09`），`db-tests` 并发上限 8（历史实测峰值 8）；8 台本来就全部带 `io`，要真隔离必须先按 RL-9 方向先改清单再摘 `io`，不能在文档里假定已隔离。
- 拆池动作包含「摘 `io`」，属 `check-runner-labels.py` 的 RL-9（摘 required 池标签）方向；按 §1 契约必须**先改 `runner-inventory.json` 与 `ci-heavy.yml`、再动 runner 侧**，否则 PR 门禁会报 7 台 ERROR。

## 4. 轻作业组：lane-1 / lane-2

这两组的成员全部是「checkout + 跑仓库内脚本」的静态门禁，PR 事件走托管、push 事件走池。「lane-1 长、lane-2 短」的划分仍然成立，但**它们的槽位重要性已经下降**——重活被 `io` / `heavy` 接走了。

### 4.1 `lane-1` 的 6 条

固定上池：`core-menu-tenant-gate`、`seed-quality`。
PR 走托管、push 上池：`environment-check`、`frontend-audit`、`nightly-failure-notify`、`schema-defense-gate`。

`runtime-sql-contract-gate` 2026-12-31 已迁出到 `db`（见 §3.4）：它曾是本组唯一的 PR 侧长作业，钉在 4 条全在 `ws09` 的 lane 上，直接把合并串行化。

判据：单次实测 ≥ 4 分钟，或要连库 / 重建基线。放在同一组是为了让这些长作业**互相**串行，而不是同时压在同一台上互相拖死；代价是它们排队等彼此，这是 deliberate 的取舍。

### 4.2 `lane-2` 的 15 条

固定上池：`gate-selftest`、`openapi-spec-gate` / `openapi-ast-gate`。
PR 走托管、push 上池：`api-audit-gate`、`cargo-deny`、`changelog-gate`、`code-quality`、`connection-governance`、`error-silent-gate`、`gate-static-lite`、`i18n-quality-gate`、`menu-health-gate`、`permission-matrix-gate`、`prod-ledger-gate`、`rust-audit`、`shellcheck`。

判据与 lane-1 方向相反：这些作业要么本身 30 秒到几分钟、要么必须 `pnpm install` 之后才能跑。钉 lane-2 是为了别让它们抢 lane-1 的槽。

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
  group: ci-${{ github.event_name == 'pull_request' && format('pr-{0}-{1}', github.event.pull_request.head.repo.full_name, github.event.pull_request.head.ref) || github.ref }}-${{ github.event_name }}
  cancel-in-progress: false
```

PR 侧按 `head.ref` 分组（#1295），push 侧按 `github.ref` 分组。**`cancel-in-progress` 一律 false**（K39）：同分支新 push 不取消旧 run，因为旧 run 可能已经跑了 10~20 分钟的重活，掐掉就是白烧槽位。过期排队交给 `scripts/ci/sweep-stale-runs.py`（每 15 分钟一次，只清「已被更新 sha 取代」的 queued / pending，不碰 in_progress）。

替代做法是给独占槽上的长作业加 `timeout-minutes`：一条作业挂死就等于一个槽停摆（2026-12-08 那次 `setup-node` 下载卡 50 分钟就是这么堵住的）。

当前已设超时的作业：

| 作业 | timeout | 依据 |
|---|---|---|
| `rust-coverage` | 110 | llvm-cov 全量插桩，最贵 |
| `rust-test` | 150 | job 级。含 `#[sqlx::test]`，冷编常态 50 分钟。2026-12-25 `#2205` 评审定：**job 上限必须大于「pre-build + build 步 90 + 收尾」**，否则抬 build 步会在 build 第 87 分钟撞 job 上限。按撞满 step 上限的 job 时间线算：ws09-02 pre-build 33m + 90 = 123、ws09-03 pre-build 31m + 90 = 121，均 > 旧上限 120；新预算 33 + 90 + init schema 7 + 用例 4 + 诊断 4 ≈ 138，取 150。`Build tests with nextest` 单步上限 90 记在 `ci-heavy.yml` 该步注释里 |
| `rust-smoke` / `cargo-check` / `db-tests` / `runtime-sql-contract-gate` | 45 | 实测 836s / 394s / — / — |
| `mes-online-check` | 55 | 实测 820s |
| `openapi-spec-gate` | 75 | warm 实测 1222s；2026-12-21 冷编单步 build 3289s 撑满 55m 被 cancel（K81 处置三），故按冷编上限提到 75 |
| `openapi-ast-gate` | 35 | 实测 829s |
| `rust-lint` | 75 | 2026-12-22 由 45 提到 75：对齐 `openapi-spec-gate` 的冷编实测 54:52；45 在宿主 IO 被抢占时被 cancel（run 50908800914 是 25m11s 正常收尾，属 IO 抢占而非预算不足，但冷编余量不给就必然复现） |
| `cargo-test` / `rust-audit` / `migration-test` / `hrm-setup-smoke` / `frontend-gate` | 30 | 实测 262s 及其余无实测 |
| `frontend-typecheck` / `frontend-coverage` | 25 | 无实测；2027-01-01 起 coverage 承接原 `frontend-test` 的 component 分片 |
| `cargo-deny` / `security-scan` / `gate-selftest` / `error-silent-gate` / `gate-static-lite` / `quality-gate` | 20 | — |
| `ci-fast` / `lighthouse` | 15 | — |
| `frontend-build` / `schema-defense-gate` / `prod-ledger-gate` | 10 | — |
| `changes` | 10 | 1 秒级判定，但要跑得比任何池 job 都早 |
| `slow-db-startup-test` / `ci-converge` | 5 | 纯锚点 |

取值原则是实测值的 2.5~3 倍：兜住偶发慢机，又不至于让真挂死拖满一小时。**还有 14 个自托管作业没设超时**（`api-audit-gate`、`changelog-gate`、`code-quality`、`connection-governance`、`core-menu-tenant-gate`、`environment-check`、`frontend-audit`、`i18n-quality-gate`、`menu-health-gate`、`nightly-failure-notify`、`permission-matrix-gate`、`seed-quality`、`shellcheck`、`web-form-value-gates`）。它们是分钟级脚本门禁，暂不为害；但新增长作业必须同时给 timeout，否则一条挂死会静默吃掉一个槽。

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

## 5.6 2026-12-16 复查：成批 `cancelled` / `lost communication` 不是并发超额

现象（`#1837` 的三轮 CI，run `49694503778` / `49703944834`）：`Frontend Gate`、`Frontend Tests (unit)`、
`Rust Lint`、`Frontend Coverage`、`Rust Smoke`、`DB integration` 成批红，注解统一是
`The self-hosted runner lost communication with the server`，其余记 `cancelled`；
`Migration Up-Down-Up` 死在 `Fetch base branch` 的 `exit 128`。

- **落地实例是分散的**：`topems-ws10-12/13/14/16`、`topems-ws03-01/02/03`、`topems-win-04/05`——
  跨 WS10、WS03、WS04 三个宿主，不是某一台机器或某个实例被并发压垮。
- **链路实测（air，同一出口，2026-12-16 11:5x）**：

  | 目标 | 结果 |
  |---|---|
  | `223.5.5.5`（国内基线） | 15/15，0% 丢包，20 ms |
  | `github.com`（git / 网页） | 20 发 18 收，**丢包 10%**，276 ms |
  | `pipelines.actions.githubusercontent.com`（runner 心跳端） | **0% 丢包**，77–123 ms，TLS 正常 |
  | `api.github.com` | 握手 10/10 成功，0.4–1.7 s |

- **读法**：runner 的 `Runner.Listener` 心跳打的是 `pipelines.actions...`，这条链路是干净的，
  所以「lost communication」**不能**归给心跳端丢包。丢的是 `github.com`（git 端点），
  它解释的是另一类红——`Fetch base branch` 的 128、checkout 阶段的 `upload-pack` 失败，
  以及宿主 `192.168.110.61:8898` 代理（`docs/ci/lan-mirror.md`）存在的理由。
- **推论（当日 12:50 前的判断）**：剩下最可能的是宿主侧抢占——WS10 一台宿主 12 个实例共用一个 WSL2 VM、
  一份 `$HOME` 和一块盘跑 Rust 编译，GitHub 那条提示本身就把 "starves it for CPU/Memory" 列在前面；
  K65 已在本上记过同一宿主「rlib 长度 0 / 文件系统写坏」。
- **合并口径**：这类抖动会让汇总锚点 `Quality Gate` 判红，但只要 required check `ci-fast` 是 SUCCESS，
  PR 仍然可以合——看 required check，不看 `Quality Gate`。

## 5.7 2026-12-16 定论：WS10 的出口网卡是 100 Mbps，broker 长轮询被打断后 Listener 直接退出

登上 WS10（`wsl -d Ubuntu`，用户 `tykj`）读到的现场，替换掉 §5.6 的「推论」：

**断连怎么发生**（`/opt/gh/runner-1/_diag/Runner_20261216-020537-utc.log` 结尾）：

```
System.IO.IOException: Unable to read data from the transport connection: Operation canceled.
 ---> System.Net.Sockets.SocketException (125): Operation canceled
[ERR  BrokerServer] Back off 12.511 seconds before next retry. 4 attempt left.
[INFO JobDispatcher] Ensure WorkerDispatcher for job … run to finish, cancel any running job.
[INFO Listener] Runner execution been cancelled.
```

即 broker 消息长轮询的 TCP 读被打断 → 重试 4 次耗尽 → `Runner.Listener` 自己退出，正在跑的 job
（这一条是 `Gate L · cargo check`，已跑 45 分钟）记 `Canceled`，GitHub 侧显示 `lost communication`。
2026-12-16 当天共 8 次（01:58 / 02:52 / 02:59 / 03:25 / 03:53 / 03:55 / 04:06 / 04:39 UTC），
落在不同实例上，不是整机事件。16 个 `actions.runner.paulwy-TOPEMS.topems-ws10-NN.service` 都是
`Restart=always`，进程会自动拉起，代价只是那一条 job。

**为什么这条链路会断**：

- WS10 默认路由走 `以太网 5`：**100 Mbps**，`192.168.110.38`，网关 `192.168.110.1`，16 个 runner 共用。
- 另一块 `以太网 7` 是 10 Gbps，但只有 `192.168.100.106/24`、**没有网关**，是点到点直连段，不能当出口。
- 网卡本身干净：所有接口 `ReceivedDiscardedPackets / ReceivedPacketErrors / Sent…` 全 0。

实测丢包（同一时段，三轮采样）：

| 测量点 | `pipelines.actions…` | `github.com` |
|---|---|---|
| air（.95，同网关） | 0% | 10% |
| WS10 宿主 | 5% / 15% | 30% / 10% |
| WS10 的 WSL | 10% / 10% | 15% |

**处置**：停掉 `ws10-11…16` 六个空闲实例（`systemctl stop actions.runner.paulwy-TOPEMS.topems-ws10-11..16`，
恢复用 `start`），停后复测丢包不变——说明**不是本机实例把它们自己压满**，减少实例只能缩小一次抖动
的波及面，治不了根。真正要动的是这台宿主的出口（换线/换口/走稳定代理），属于需要空窗的变更。

**排查入口**（下次同类问题照这个顺序）：

1. `systemctl list-units "actions.runner*" --state=running` 看实例在不在。
2. `grep -h "Runner execution been cancelled" /opt/gh/runner-*/_diag/Runner_*.log | sort | uniq -c` 看断连时刻分布。
3. 读某一实例 `_diag/Runner_*.log` 结尾确认是 `Operation canceled` 还是别的异常。
4. 宿主 `ping` + WSL `ping` 同一目标对比，判断丢包在宿主之外还是 WSL NAT 之内。

## 5.8 2026-12-22 K82：`ci-fast` 按 `pr-infra-report.sh` 归类，把「没跑过的红」与「代码红」分开

**症状**（#2014 / K82）：自托管 job 在「job 消息下发」阶段被服务端取消——**一个已结算步骤都没有**
（`steps=[]`），或只结算到 `Set up job`，GitHub 仍记 `conclusion=failure`，日志 zip 里连该 job 的
目录都没有。它和「门禁跑了并判不通过」在 `needs` 里长得一模一样：`failure`。于是 `ci-fast` 把整轮
打成红，required check 变红，PR 卡死。

**实测**（2026-12-22，同一 fingerprint）：

| job | runner | steps | 墙钟 | 结论 |
|---|---|---|---|---|
| `Gate ST · 门禁自证`（`157402003004`，#2023） | `topems-ws03-03` | **0** | 604s | failure |
| `Frontend Gate (lint + design tokens)`（`157445261428`，#2043） | `topems-ws03-02` | **0** | 610s | failure |
| `Gate · HRM setup API smoke`（`157457403955`，#2043） | `topems-ws03-03` | **0** | 604s | failure |
| `Gate · DB integration tests`（`157442827699`，#2042） | `topems-ws03-04` | **0** | 604s | failure |
| `OpenAPI Contract Gate（W6-C · spec）`（`157442827828`，#2042） | `topems-ws03-03` | **0** | 603s | failure |
| `Gate ST`（`157351525305`，#2022） | `topems-ws07-02` | 拿不到 | **719s** | failure |

根因见 K82 台账与 `#2014`：AAD 取 token 从 0.7s 抖到 4.5~31.3s，`acknowledge` 的 POST 被 cancel，
worker 从没 spawn。**墙钟不是判据**（上表 603~719s 都有），`steps` 才是。

**处置拆两条轨**（与 `#2058` 台账口径一致）：

- **轨一 · 判 infra**：只认结构证据，且判据**只有一个源头**——`scripts/pr-infra-report.sh`
  （`VERDICT=infra|code|cascade|unknown|none`）。规则：`failure` 且（已结算步骤为空 **或** 只剩 `Set up job`）
  → `infra`；注解/日志命中基础设施特征串 → `infra`；步骤读不到 → `unknown`（**无证据，不判 infra**）；
  汇总 job（`ci-fast` / `Quality Gate` / `Heavy Verdict`）→ `cascade`（下游有红、这一层无结论）；
  其余 → `code`。只剩汇总失败时 `VERDICT=cascade`，动作同样是「重跑下游」，不是查 diff。
- **轨二 · 必须 rerun**：判 infra 只说明「这是基础设施故障」，**不产生该门禁的结论**。命中后
  `ci-fast` 会在日志、annotation（`title=infra-red`）和 Step Summary 里写明「未取得门禁结论」，
  并要求 `gh run rerun --failed`；rerun 绿了才算跑过。

`ci.yml` 的 `ci-fast` 汇总步骤因此拆成两段职责：

1. 内联 python 只做 K60 的结论汇总（`failure` / `cancelled` / 未知结论），返回 0=全绿、1=硬红、
   2=有 failure 待归类。**不判 infra**，不再有第二套「零 step / 墙钟」判据。
2. shell 段在 rc=2 时调 `bash scripts/pr-infra-report.sh "$PR" --repo "$GITHUB_REPOSITORY" --json`，
   取 `verdict`：`infra` 且仓库变量 `CI_FAST_INFRA_ALLOW_GREEN`（默认 `true`）未被关掉 → 放行并打标；
   其余（`code` / `unknown` / 归类读不到 / 非 PR 事件）→ 红。

**放行的边界与代价**（必须有人知道）：

- 放行时该门禁**没有跑过**，`ci-fast` 的绿不等于门禁通过；`::warning title=infra-red::` 和
  Step Summary 都留了痕，`job outputs` 里也写了 `infra_red=1`。
- 想临时收紧：把仓库变量 `CI_FAST_INFRA_ALLOW_GREEN` 置 `false`，`ci-fast` 立刻回到「有红一律红」。
- 归类是对**整个 PR 已完成的 check**做（`pr-infra-report.sh` 的既有口径）：只要有一个 `code`，
  就一律判红——比按 need 逐条放行更保守。

- **自动合并会拦**（#2066）：`scripts/pr-merge.sh` 在 `ci-fast` 全绿之后会再按 check-run id 读一次
  注解，命中 `title=infra-red` 就把 CI 状态判成 `infra-red`（未判定）并拒绝合并，逼出
  `gh run rerun --failed`；注解读不到按 `error` 处理（fail-closed）。要立刻合仍须 `--admin`
  双锁 + 台账，与其它非绿态同一条通路。

**实现约束**：

- 权限：`ci-fast` 需要 job 级 `permissions: {contents: read, actions: read, checks: read,
  pull-requests: read}`；缺权限时脚本落到 `unknown`，本步骤随之按红（fail-closed）。
- **不新增** `scripts/ci/*.py`：`gate-selftest-coverage.py --check` 会把 `ci.yml` 引用的
  `scripts/*` 计入自证覆盖率分母；判据继续放在已被引用的 `scripts/pr-infra-report.sh` 里，
  覆盖率基线不受影响（当前 72/72）。
- 只看 PR 事件：push 场景没有 PR 号，归类跳过、按红处理。

## 5.9 sccache 上限口径与分级降级（2026-12-28 定稿 80G）

**单一权威：80G。** workflow 三处 `SCCACHE_CACHE_SIZE`（`ci.yml`、`ci-heavy.yml`、`openapi-aggregated.yml`）与宿主侧 `/etc/topems/sccache-guard.env` 的 `SCCACHE_GUARD_SIZE` 必须相等。2026-12-28 实况：8 台宿主 39 个 sccache 入口全部 `80G`（同批带 `# topems-no-jobserver`），`Max cache size` 已切 6 台，WS04/WS08 因 server 一直在收活、待其自然重启后收敛；巡检脚本 `runner-fleet-check.py` 的 `SCCACHE_CAP_MB` / `SCCACHE_CAP_BY_HOST` 同步改 80G，否则读数仍按 50G 算，会把 80G 上限的 52-57G 实测报成 ~65% 的「假健康」。

**只升不降**：80G 是 owner 2026-12-28 的拍板——8 台缓存所在盘余量最小的一台抬到 80G 后仍留约 95G，且抬限后命中集从 44~51G 涨到 51~57G。任何降值都必须 owner 单独拍板，并在同一个 PR 里同步 `ops/runner/systemd-manifest.tsv` 的 `sccache-guard.sh` 期望 sha。

> 历史：2026-12-27 的 #2314 把本节写成 50G；#2345 抬到 80G 在先、#2314 合并在后，属过期文本，已由本节取代。

**告警口径**：≥95% 只记 note（sccache 顶到上限是 LRU 稳态，命中率不受影响）；>105% 才判异常。

**分级降级（针对性政策，按宿主根盘水位）**：

| 宿主 WSL 根盘使用率 | 该宿主 `SCCACHE_GUARD_SIZE` | 动作 |
|---|---|---|
| < 60% | 80G | 默认 |
| 60%-79% | 60G | 改 env + 等 timer 重写 wrapper，不重启 unit |
| ≥ 80% | 40G | 改 env，并评估是否把缓存目录迁到更空的盘 |
| ≥ 90% | 20G 或停 server | 先降上限；仍涨则人停 server（`sccache --stop-server`），不动 unit |

- 降级只降该宿主，不改 workflow、不改池级声明——作业侧始终 80G，宿主侧按水位收紧，二者不等时巡检以「宿主上限」为准算百分比（`SCCACHE_CAP_BY_HOST` 需按例外登记）。
- 例外必须写在这张表下面一行（宿主 + 上限 + 原因 + 复核日期），并在 `runner-fleet-check.py` 的 `SCCACHE_CAP_BY_HOST` 落地，避免「口径写在文档、代码里还是旧值」的老坑。
- **禁止**为了「看起来正常」手动删缓存或反复 `--stop-server`：一次停 server 会打断同宿主正在编译的所有 lane（`sccache-guard.sh` 就是为了吞掉 job 侧的 `--stop-server` 才存在）。

## 6. 仍然守 hosted 的作业，以及理由

| workflow | 作业 | 留 hosted 的理由 |
|---|---|---|
| `ci.yml` | `ci-converge` | 无 checkout 的 echo 锚点，职责是「无论如何都要拿到终态」 |
| `ci.yml` | Desktop Build（3 个 OS 矩阵） | Tauri 要 macOS/Windows 产物，Linux 侧还要 `libwebkit2gtk` 等系统库 |
| `ai-tests.yml` | ai-unit / ai-e2e / ai-performance / summary | `services:` 拉 postgres/redis、`sudo apt-get` 装 postgresql-client 与 k6、`playwright install --with-deps` |
| `e2e.yml`、`e2e-web.yml` | 5 条 UI/E2E 作业 | Playwright 浏览器依赖 + 长跑，且 PR 高频触发 |
| `docker-build.yml` | 构建与推送镜像 | 需要 docker-in-docker，WSL2 池不具备 |
| `deploy-k8s.yml` | 部署 | 发布链路，凭证与集群访问需要隔离 |
| `storybook-docs.yml` | Pages 部署 | 依赖 GitHub Pages 的 environment/token |
| `main-guard.yml` | main 红灯开 Issue | **它监控的就是这个池的红灯**，自身不能依赖该池可用 |
| `cache-cleanup.yml` | 缓存清理 | 整条 job 依赖 `gh` CLI，池上可用性未验证 |
| `fmt-autofix.yml` | 格式化回写 | 持 `contents: write` 往别人分支推提交，一次性托管机器更干净 |
| `openapi-aggregated.yml` | 聚合 spec 生成 | `cargo run openapi-gen`（build 级，timeout 240 分钟），会长期占住一个池槽 |

### `ci.yml` 的 46 个 job 怎么分布

| 去向 | 数量 |
|---|---|
| `ubuntu-latest` | 1（`ci-converge`） |
| `${{ matrix.os }}`（3 个实例） | 1（`desktop-build`） |
| 池 `io` | 12 |
| 池 `heavy` | 7 |
| 池 `lane-1` | 7（固定 3 + PR 托管 4） |
| 池 `lane-2` | 15（固定 2 + PR 托管 13） |
| 池 `tail` | 2（`ci-fast` / `quality-gate`，PR 托管） |
| 池通用（`changes`） | 1（PR 托管） |
| **合计** | **46** |

其中 **20 个 job 在 PR 事件上走 `ubuntu-latest`**（lane-1 4 + lane-2 13 + tail 2 + changes 1），push 事件回池；其余 24 个自托管 job 两种事件都走池。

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

**改 `ci-heavy.yml` 的三条配套规则**（2026-12-27 收窄后新增，改前先看）：

1. 改任一作业的 `if` **必须同步改 `heavy-verdict` 的同名 `want` 行**：`want` 行重算「这条作业本该
   跑吗」，与 `if` 不一致时，跳过的作业会被判成「该跑没跑」（假红），或真没跑也没人发现。
   口径由 `$RUST_OR_POLICY` / `$RUST_OR_GATE` / `$MIG_OR_GATE` / `$RUST_DOCS_GATE` 四个变量表达。
2. `gate_scripts` 的路径过滤器在 `ci.yml` 与 `ci-heavy.yml` 各写一份，`changes` job 里的
   `scripts/ci/check-workflow-filter-parity.py --check` 逐条比对（只比条目集合）；改一处不改另一处
   会当场红，不要靠记忆同步。
3. **路由标签（`io` / `db` / `heavy` / `spec` …）不属于触发口径**：收窄或补门禁的 PR 不要顺手改
   `runs-on`。标签与台数的唯一来源是 `docs/ci/runner-inventory.json`，调整走单独 PR 并说明宿主机
   侧的 lane 台账依据（仓内无法验证）。

**「门 × 真实输入」速查**（收窄口径的依据表，改 `gate_scripts` / 新增门禁输入时照这张表核）：

| 作业 | 位置 | 真读的输入 | 不读（收窄前被 `ci` 白点亮） |
|---|---|---|---|
| `openapi-spec-gate` | ci-heavy | `docs/api/**`、Rust 路由注解（`svc/**`）、`scripts/ci/spec-*.mjs`、`scripts/ci/check-openapi-aggregated.cjs` | `ops/**`、`scripts/pr-*.sh`、`scripts/release/*`、`deploy/docker/**` |
| `openapi-ast-gate` | ci.yml | 同上（AST 侧） + `docs_contract` | 同上 |
| `runtime-sql-contract-gate` | ci-heavy | `svc/**/*.sql` 与内嵌 SQL、`scripts/dev/check-runtime-sql-contract.py`、`scripts/ci/init-test-db.sh` | 同上 |
| `migration-test` | ci-heavy | `database/migrations/**`、`database/migration_manifest.yaml`、`scripts/check-migrations*.mjs`、`scripts/check-migration-names.mjs`、`scripts/audit_permission_codes.py`、`scripts/migration/*.sh`、`scripts/ci/check-{migration-archive,manifest-yaml,directed-migrations}.*` | 同上 |
| `rust-audit` / `cargo-deny` | ci-heavy | `Cargo.lock`、`Cargo.toml`（workspace）、`deny.toml`、`rust-toolchain*`、`.cargo/**` | `scripts/ci/**` 的其余部分、前端、docs |
| `rust-smoke` / `cargo-check` / `rust-test` / `db-tests` | ci-heavy | Rust 源码与 `Cargo.*`，`rust_policy` 那一维不参与（改 `deny.toml` 不该点亮 75 分钟编译） | 前端、docs、`ops/**` |
| `hrm-setup-smoke` | ci-heavy | `scripts/hrm_setup_smoke.py` + HRM 侧路由 —— 脚本本身在 `hrm` 过滤器里（改它会触发本作业）；本作业 `if` 只认 `hrm` 维度，不走 `gate_scripts` | — |
| `mes-online-check` | ci-heavy | `scripts/mes_guard.sh` —— 命中 `ci`=`scripts/**`；本作业 `if` 只在 `schedule` / `workflow_dispatch` 跑，PR 路径上不存在误跑成本，故本批不收 | — |

维护方式：新增一条门禁脚本时，先在上面这张表里找到它属于哪一行；表里没有的输入就是「不该点亮」的。

`gate_scripts` 收的是**「各门自己实跑的东西」**，现在共 5 类：`scripts/ci/**`（整目录）、
`scripts/check-*.mjs`、`scripts/audit_permission_codes.py`、`scripts/migration/**`、
`scripts/dev/check-runtime-sql-contract.py`，外加 `.github/workflows/**` 与 `.github/actions/**`。
其中几条是被 2026-12-28 的评审阻断补进来的：runtime SQL 门实跑
`scripts/dev/check-runtime-sql-contract.py`、migration 门实跑 `scripts/check-migrations.mjs`、
`scripts/check-migration-names.mjs`、`scripts/audit_permission_codes.py`、`scripts/migration/*.sh`
——收窄前靠 `ci`= `scripts/**` 兜底覆盖，收窄后不收 = 「把 checker 改弱」可以静默合入。

这条口径不再靠人记：`scripts/ci/check-workflow-filter-parity.py --check` 除了比对两份
`gate_scripts` 是否逐条一致，还会**从每个引用 `gate_scripts` 的作业里取它实跑的 `scripts/*` 路径**，
逐条对照过滤器，漏一条就 FAIL；同时要求 `scripts/ci/**` 必须是整目录条目（不许拆成名单，
否则以后新增脚本又回到漏枚举）。新增门禁脚本时只要把路径写进某个门作业的 `steps`，这条判据就会
替你把「过滤器没收」这件事拦在 pre-push / CI。

**数字自查**（改完 `ci.yml` 跑一遍，输出必须与 §3/§4/§6 的清单逐行对上）：

```bash
python3 - <<'PY'
import collections, json, re, yaml
jobs = yaml.safe_load(open('.github/workflows/ci.yml'))['jobs']
c = collections.Counter()
for n, j in jobs.items():
    ro = j.get('runs-on')
    s = ','.join(map(str, ro)) if isinstance(ro, list) else str(ro)
    if 'matrix.os' in s:
        c['matrix.os'] += 1; continue
    if 'self-hosted' not in s:
        c['ubuntu-latest'] += 1; continue
    if isinstance(ro, list):
        tags, split = [str(t) for t in ro], '固定'
    else:                      # PR 分流的表达式：解析 fromJSON 里的标签数组
        tags = json.loads(re.search(r"fromJSON\('(\[.*?\])'\)", s).group(1))
        split = 'PR托管'
    label = next((t for t in ('tail','heavy','io','lane-1','lane-2') if t in tags), '通用')
    c[f'{label:<8}{split}'] += 1
print('总 job =', len(jobs))
for k, v in sorted(c.items()):
    print(f'{v:>3}  {k}')
PY
```

期望输出：`heavy 固定 7`、`io 固定 12`、`lane-1 固定 3 / PR托管 4`、`lane-2 固定 2 / PR托管 13`、`tail PR托管 2`、`通用 PR托管 1`、`matrix.os 1`、`ubuntu-latest 1`，合计 46。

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
| 2026-12-12 | K56：PR 事件按重量重新分层——`io` / `heavy` 与 5 条固定 lane 作业 PR 也走池，托管只留 `changes`、17 条分钟级静态门禁、`tail`、`ci-converge`；`cancel-in-progress` 一律 false，过期排队交 `sweep-stale-runs.py` | `ci.yml` 顶部 K56 注释块 |
| 2026-12-13 | K62：`pnpm store` 按 `_work` 实例隔离，9 个 `pnpm install` + 7 个带 `cache: 'pnpm'` 的 `setup-node` 成对带 `npm_config_store_dir`；与 `dest` 隔离是两层，缺一层不生效 | #1597 / `known-gate-defects.md` K62 |
| 2026-12-13 | 池 29 台，新增 `win-10` / `win-11` 两个专用 `tail` 实例（WS04），`tail` 组扩到 9 台；标签体系确认为 `io` / `heavy` / `tail` + `lane-1` / `lane-2`，本文按 46 个 job 重写 §1 / §3 / §4 / §5 / §6 | 本 PR |
| 2026-12-16 | 复查：成批 `cancelled` / `lost communication` 非并发、也非心跳端丢包（`pipelines.actions` 实测 0%）；`github.com` 10% 丢包只解释 git 类红；剩余嫌疑落在同宿主 12 实例抢 CPU/盘 | 本节 §5.6 |
| 2026-12-16 | 定论：WS10 出口是 100 Mbps 的 `以太网 5`（10G 那块无网关不可用），broker 长轮询 `Operation canceled` → 重试耗尽 → Listener 退出、job 记 Canceled；停 6 个空闲实例后丢包不变，问题在宿主出口而非实例数 | 本节 §5.7 |
| 2026-12-20 | #1838 同步 main 后只保留 3 处仍高于 main 的阈值（`mes-online-check` 40→55、`runtime-sql-contract-gate` 45→60、`migration-test` 30→45）。其余 10 个 job main 已更宽（`db-tests` 120、`rust-smoke` 75、`cargo-check` 75、`cargo-test` 60、`openapi-gate` 70、`rust-lint` 45、`hrm-setup-smoke` 45、`lighthouse` 25、`ci-fast` 20、`frontend-build` 15），整包合入会反向收窄、重新制造「跑满阈值被 cancel」 | #1838（维护者代做） |
| 2026-12-22 | K82：`rust-lint` 45→75（预算表同步改），依据 `openapi-spec-gate` 冷编 54:52；同时给 `rust-lint` 加 preflight/failure 两段宿主快照（loadavg / Runner.Worker / sccache / df / iostat），并把 `pgrep -c … \|\| echo 0` 的「打两行」写法统一为 `ps -eo args \| grep -c '[R]unner.Worker'`，另计「并发 job 工作区数」 | #2023 |
| 2026-12-22 | K82：`ci-fast` 汇总步骤拆两段——内联 python 只判 K60 结论，rc=2 时由 `scripts/pr-infra-report.sh` 归类（infra / cascade / code / unknown，判据唯一源头），`infra` 且 `CI_FAST_INFRA_ALLOW_GREEN` 未关时放行并打 `infra-red` 标记、写 `infra_red=1`，其余一律红；不带墙钟带、不带 job 白名单。`ci-fast` 权限补到 `contents/actions/checks/pull-requests: read` | 本文 §5.8 / #2043 / K82 台账 |
| 2026-12-24 | §1 池子快照按 API 重数并对齐 46 台（8 个宿主，`win-*` 命名已并入 `ws04-*`），补 `rust` 档（5 台：`ws01-01` + `ws06-01/02` + `ws08-01/02`，其中 4 台与 `heavy` 重叠）与按宿主的标签矩阵；同步 §2/§3.1/§3.2/§3.3 台数（`io` 31、`heavy` 14、`tail` 14、`lane-*` 各 10），并写明重数需要 repo admin、非 admin token 403 | 本 PR |
| 2026-12-27 | 拆出 `db` 池：7 条纯 io lane（`ws03-05/06/08`、`ws04-05/06/08/09`）摘 `io` 换 `db`，`ci-heavy.yml` 的 `db-tests`/`migration-test`/`hrm-setup-smoke` 改 `runs-on: …, db`；`io` 31→24。`SCCACHE_GUARD_SIZE` 与 `SCCACHE_CACHE_SIZE` 统一到 50G（**已被 #2345 的 80G 取代，以 §5.9 为准**），并加 §5.9 分级降级政策 | #2314 |
| 2026-12-24 | 台数再对齐 47 台 / `rust` 6 台（`topems-ws01-02` 已上线并带 `rust`），并把台数与标签的**唯一来源**改为 `docs/ci/runner-inventory.json` + `check-runner-labels.py`（PR 门禁）+ 每日 API 对账（`runner-inventory-drift.yml`）。本文台数降级为「人读快照」，冲突时以 JSON 为准 | #2191 / 本 PR |
| 2026-12-28 | 本文台数跟着基线改到 **49 台 / `lane-2` 10**：`ws06-03`/`04` 此前已进 `runner-inventory.json`（同批基线 PR），但本文 §1 还停在 47 台 / `lane-2` 8 / 天花板 47，属「JSON 改了、人读快照没改」的过期，本次一并改齐（§4.2 池行、按宿主表 WS06 2→4、并发天花板句） | 本 PR |
| 2026-12-30 | 按池 API 实测把 §1 台数改齐**与 `runner-inventory.json` 一致**：`io` 22→30（`ws10-01…08` 增量补 `io`）、`tail` 6→14、`db` 7→8（且 8 台全部兼带 `io`）、`rust` 6→9、`heavy` 14→16，并记入「12-27 摘 `io`、12-28 收 `tail`」两项只在文档里、没有落到 runner 侧的事实 | 本 PR |
| 2026-12-31 | `runtime-sql-contract-gate` 从 `lane-1` 迁到 `db`：lane-1 只有 4 条 lane 且全在 `ws09`，本作业是 `heavy-verdict` 里唯一钉 lane-1 的 PR 侧消费者，12-30 夜 ws09 关机即让全仓 PR 405「Heavy Verdict is expected」、12-31 批量放行后排队超一天；改宿主 PG18 后不再需要 docker/pgvector（宿主自带 vector），迁 `db` 得 8 槽 + 跨两台宿主。§1/§3.4/§4.1 同步 | 本 PR |
| 2026-12-28 | `tail` 14→6（只留 `ws10-09…14`），解除 `lane-2 ⊂ tail`；供给表与按宿主表按 12-28 实测改齐（`io` 15 / `db` 7 / `heavy` 16 / `tail` 6 / `lane-1` 4（`ws09-01…04`）/ `lane-2` 8（`ws10-01…08`）/ `rust` 6 / `spec` 6），旧值 `heavy 14`、`lane-* 各 10`、`spec 5`、WS01 只带 `rust` 一并更正 | #2354 |
| 2026-12-30 | `Detect Changes` 与 `Heavy Verdict · 长跑汇总` 从 `ubuntu-latest` 迁回通用池（全事件 `[self-hosted, Linux, X64, topems-ci]`，后者超时 5→10 分钟兜 lane 调度）。依据：PR #2372（run 52543785610）run 创建于 14:41Z，第一个作业 `Detect Changes` 的 createdAt 是 16:06:43Z（**85 分钟无任何作业被物化**），长跑汇总 17:44Z 才算出结论；同期 16 条 heavy lane 14 条空转、排队作业 0 个——瓶颈在托管侧而非池子。`heavy-verdict` 同时把宿主 `jq` 换成 gh 内建 `--jq`，避免迁移后「缺 jq」把必过 check 判红 | 本 PR |
| 2026-12-30 | `rust-test` 在 CI 上给 test profile 关优化、关调试信息（`CARGO_PROFILE_TEST_OPT_LEVEL=0` / `CARGO_PROFILE_TEST_DEBUG=0`，job 级 env，不动仓库 profile）。依据 job 162635599027（ws08-01）：`Build tests with nextest` 55m12s 里 **44.5 分钟只有一行** `Compiling topems-server`（`svc/server` 自身仅 8.7k 行，耗时在把 29 个业务模块 + 依赖链进单个测试二进制），其余 208 个 crate 合计≈5 分钟——按包拆分片最大收益 4 分钟，故改压这一条的体积；若仍 >25 分钟，下一步是宿主侧装 lld 后 `-fuse-ld=lld`（ops 改动，另 PR） | 本 PR |

## 10. 2026-12-29 owner 拍板：sccache 判据换成命中率（阈值 95%，连续 3 轮）

- 背景：§5.9 只看目录大小；80G 顶满属稳态淘汰，无法回答「该不该扩」。
- 实测（2026-12-29 09:2x，8 台 server 在跑）：WS01 96.77%、WS03 97.79%、WS04 99.55%、WS06 92.86%、WS07 92.16%、WS08 98.12%、WS09 94.16%、WS10 100.00%，目录 31–80G。
- 规则：命中率 <95% 连续 3 轮 → 该台上限 80G→120G（只升不降；降值须 owner 单独拍板）。阈值数字的唯一来源是脚本常量 `SCCACHE_HIT_MIN`（`ops/runner/runner-fleet-check.py`），本文只记口径，不再维护第二份数字。
- 清单回填分两种情形，别混：①改 `sccache-guard.sh` 的**脚本默认值** → 受管脚本，必须同 PR 回填 `systemd-manifest.tsv` 第 74 行期望 sha，分发后 `systemd-drift.sh --local` 复验 `drift=0`；②只改某台宿主 `/etc/topems/sccache-guard.env` 的 env 覆盖值 → 属宿主侧口径，**不进清单**（清单里没有 `/etc/topems/*.env` 行，硬回填只会把第 74 行改漂）。
- 迁移缓存目录**不做**：`sccache-guard.service` 注释已写明「迁移等于把 30–80G 热缓存作废、给所有 Rust job 换成冷编译」；且 WS01/03/06/08 根盘余 790–893G，扩容成本近乎零。
- 采样实现：`ops/runner/runner-fleet-check.py` 新增 `SCH|` 行，只读；先 `pgrep -c -u tykj sccache` 判 server 在跑，不在跑就记「未取到」且不拉起新 server（`show-stats` 会顺带起 server）。解析侧要求 `SCH|` 至少 4 列，列不足单独告警。
- 「连续 3 轮」计数落 `/var/tmp/.fleet-sccache-hit.json`（带 `updated_at`）；本轮采不到（server 未跑/解析失败）一律清零该台计数 —— 掉线两轮、第三轮回到 92% 不应被判成「连续 3 轮」。

## 11. 2026-12-29 owner 拍板：lane-1 不扩容，触发线 p95 > 180s 连续 3 轮

- 事实（按 `runs-on` 逐 job 解析 `ci.yml` 33 job + `ci-heavy.yml` 17 job）：PR 事件定向 lane-1 仅 3 条（`Gate · seed-quality`、`Gate · core-menu`、`Gate · runtime SQL contract`），合入 main 后再加 4 条；lane-2 在 PR 时仅 2 条固定（`Gate ST`、`OpenAPI AST`），其余十余条走 hosted。
- 实测排队（#11389 / #11391，push）：lane-1 28–35s、lane-2 32–39s、tail 64–91s；单 job 最长 528–538s（OpenAPI Contract Gate）。
- 规则：不扩台，4 台对 3–7 条 job 有一到两波余量。触发线 = lane-1/lane-2 **p95 等待 >180s 连续 3 轮**（判据待下一片实现：巡检脚本尚无排队时长采样，当前只能按 `gh api .../jobs` 的 created→started 人工算，落地前不视作已生效门禁）；触发后优先给同宿主 `ws09-05/06` 加 `lane-1`（不动 io 宿主），并同一个 PR 同步 `/etc/topems/lane-inventory.tsv` 与控制面 reconcile 期望状态。

## 12. 2026-12-29 owner 拍板：停用 `topems-pool-health`

- 事实：`/etc/cron.d/topems-pool-health`（每 10 分钟 root）调用 `/usr/local/bin/topems-pool-health.sh`；该脚本不在 `systemd-manifest.tsv` 管理范围；自愈动作含 docker volume prune（>88%）、全量 prune（>92%）、sccache 目录裁剪（实测 WS07 33G→29G）与 sccache server 停止/拉起，与「磁盘 ≥90% 只告警」「sccache 超水位只告警、不删缓存」口径冲突；restart 调用不带 `RUNNER_RESTART_OK=1`，被 systemctl 闸门拒绝后 stdout/stderr 丢 `/dev/null`（自愈静默失效）。
- 处置：cron 全行注释、脚本移 `/root/archive/usr-local-bin-20261229/`（不删除），cron 文件头保留原因、替代能力与还原命令。
- 能力替代：unit 起停 → `runner-health.timer`（5 分钟，仅重启 inactive 单元，走闸门）；sccache server → 首个编译自动拉起（`SCCACHE_IDLE_TIMEOUT=0`、wrapper 过滤 `--stop-server`）；`_work` 属主 → `topems-runner-chown.timer`；僵尸 worker 与磁盘 → 巡检只读告警。
- 遗留（另 PR 收口）：`/etc/topems/pool.yaml` 的 `health_script:` 仍指向该脚本，`/etc/topems/README` 第 67 行仍写 cron 调度，均属过期文档。

## 13. 2027-01-02：补「GitHub 侧 offline 但本机 listener 存活」的僵尸会话自愈

- 事实：WS03 `topems-ws03-07` 出现「listener 进程活着（存活 21h、累计 CPU 仅 15min、`_diag` 无 error）、GitHub 侧判 offline 8h、07:57 一次 stop/start 后立即恢复」的形态；两套宿主自愈都覆盖不到：`runner-lane-guard.sh`（30s 一轮）只看 `enabled/active`，`topems-runner-watchdog.sh`（5min 一轮）只看「active 但无 listener 进程」。
- 判据落点：GitHub 侧状态必须靠 runners API 取，而 7 台宿主**既无 `gh` 也无 `/etc/topems/gh-token`**（WS03 实测只有 `curl`/`jq`），令牌只在控制面 ⇒ 检测放控制面（`lane-reconcile.sh` v8，WS04 主控 / WS09 冷备，5 分钟窗口），动作放宿主（`ssh admin@<ip>` → `wsl.exe -d <distro> -u root`），**不向宿主扩散任何凭据、不新增 unit**。
- 防误杀（对齐 §「不要拿 `status=offline` 判断可用性」）：连续 offline ≥600s 且 20s 二次采样仍 offline；宿主侧自证 `active` + 本 lane `listener≥1` + 该单元 cgroup 内 `Runner.Worker=0` + 单元运行时长 ≥300s（避开 start→stop→start 重启回环，回环单元 uptime 只有十几秒）；单 lane 2h 内最多重启 3 次，超出只告警；`STANDBY=1` 沿用 900s 接管门槛；宿主不可达只告警不动手。
- 观测：状态落 `/home/tykj/.local/state/topems-zombie.tsv`（name/first_offline/restarts/last_restart/last_alert），告警走既有 `ci-alert` issue 通道（1h 节流）。
