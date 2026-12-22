# K81 W6-C 单 job 串行三段，sccache 冷时必撞 70 分钟上限 — MITIGATED（2026-12-21 登记）

- **状态**：MITIGATED
- **登记日期**：2026-12-21
- **现象**：`OpenAPI Contract Gate（W6-C）` 在 `Rust Tests` / `Cargo Test` 类 PR 上反复以 `The job has exceeded the maximum execution time of 70m0s` 被 cancel。2026-12-21 凌晨一轮 `Rust Tests` 卡在 `topems-ws09-06` 55 分钟，同日 `Rust Tests`(job `156649635014`) 再落该机并超时。最近一次完整跑通的是 run `50756254540` / job `156627428984`（`topems-ws07-02`），**总 44:07**：

  ```
     7.0s  Set up job
   616.0s  Run actions/checkout@v5                ← ws07-02 磁盘病态
     3.0s  Run ./.github/actions/setup-rust
    33.0s  Build AST route extractor
   613.0s  Extract route graph once                ← 固定成本
  1328.0s  Run OpenAPI legacy registry gate        ← 内部 cargo run 现编 openapi-gen
   ~20s    其余 9 个门 + 收尾
  ```

- **根因**：三段重活串在一个 job 里，彼此没有依赖却只能顺序执行：

  1. **`spec-legacy-check.mjs` 的 `cargo run -q -p topems-server --bin openapi-gen`**（1328s）：编 29 个 svc 的 `topems-server` crate。脚本注释里 2026-12-04 的事故（mtime 判新鲜不可靠导致 6 条假红）让默认路径改回 `cargo run`，于是每次 CI 都重新走一遍 cargo 元数据解析 + 增量链接。
  2. **route-graph 抽取 613s**：全仓 AST 解析，已经是「三条门禁共用一次抽取」优化后的固定成本。
  3. **checkout 616s**：`ws07-02` 单实例异常。同 run 内 `Gate L`(ws08-01) 4.0s、`Cargo Test`(ws04-07) 4.0s、`Rust Lint`(ws10-09) 2.0s、`HRM smoke`(ws07-03) 25.0s——同为 ws07 宿主的 03 实例只要 25s，说明不是全网问题，是 ws07-02 自身（workspace 残留 / 磁盘 / GitHub 链路）。

  sccache（`SCCACHE_DIR=$HOME/.cache/sccache`，全机共享、`SCCACHE_CACHE_SIZE=50G`）被 LRU 淘汰或该 crate 首次编时，1328s 会进一步拉长，于是 44 分钟轻松变 70+。

- **判定法**：看 `gh api repos/paulwy/TOPEMS/actions/jobs/<job_id>` 的 `steps[]` 时间差。若 `Run OpenAPI legacy registry gate` 单项 > 1000s 且 `Extract route graph once` > 500s，就是本条；若只有 checkout 一项 > 60s，是 ws07-02 那台机器的问题（子项 3）。

- **处置**（本 PR）：把单 job 拆成两支并行，`if:` 条件、`needs: changes`、runner 标签完全不变，**job id 从 `openapi-gate` 改为 `openapi-spec-gate` / `openapi-ast-gate`**，`ci-converge` 的 `needs` 同步：
  - **spec 支**（`timeout-minutes: 75`，原 55，见处置三）：checkout → setup-rust → **`cargo build -p topems-server --bin openapi-gen`（独立 step）** → `spec-floor` → `spec-legacy`（`env: OPENAPI_GEN_BIN: target/debug/openapi-gen`）→ `spec-doc-placeholder` → `spec-operation-id` → `aggregated-ratchet`。它只依赖源码注解与 `docs/api/openapi.json`，不需要 route-graph 产物。预算按冷缓存上限留量：warm 实测构建 1181s，sccache 被 LRU 淘汰或首编时该段会拉长，45m / 55m 都会与本条 70m cancel 同形（55m 已于 2026-12-21 实测爆掉，见处置三）。
  - **AST 支**（`timeout-minutes: 35`）：checkout → setup-rust → `cargo build --release route-graph` → 抽取一次 → `coverage` / `route-annotation-paths` / `annotation-gate-consistency`（三者的 `--live-csv` 共用同一份 `$RUNNER_TEMP/route-graph.csv`）。

  为什么显式传 `OPENAPI_GEN_BIN` 不违反 2026-12-04 的结论：那次事故的前提是「二进制由**别的 worktree / 别的分支**构建留下」，mtime 无法证明同源。现在二进制由**同一个 job 的上一步**在**同一个 workspace** 里构建，源码即当前 checkout 的树，不存在跨树陈旧。脚本自身的注释也写明「正确性由调用方负责」，这里调用方就是刚构建它的那一步。

  `cache-prefix` 两支拆分：spec 支 `openapi-w6c-spec-2026-12-21`、AST 支 `openapi-w6c-ast-2026-12-21`。actions/cache 的 key 含 prefix + Cargo.lock hash；同 prefix 并发恢复是读操作安全，但收尾保存时两支抢同一 key 后存的一支会报 `cache already exists`（失败但无害），拆后缀消掉这个噪音。

- **实测**（run `50798821822` / PR #1991，head `51cd9fa463`，2026-12-21 12:18Z；job `156767597363` spec / `156767597409` AST）：

  | 支 | runner | checkout | 重活 | 门 | 总计 | 预算 | 余量 |
  |---|---|---|---|---|---|---|---|
  | spec | ws09-05 | **10.0s** | `Build openapi-gen` **1181s** | 5 门共 2s | **20:22** | 55m | 34.6m |
  | AST | ws03-02 | 209.0s | 构建 20s + 抽取 ~600s | 3 门 | **13:49** | 35m | 21.2m |

  两支 **completed/success**。并行墙钟 = max(20:22, 13:49) = **20:22**，对比原单 job 的 **44:07**，省 **23:45（54%）**。

  三个副产物信息：
  - `Build openapi-gen` 从 1328s 降到 **1181s**：去掉 `cargo run` 的元数据解析开销，换来 2.5 分钟。
  - `OPENAPI_GEN_BIN` 生效的直接证据：`spec-legacy` 从 1328s 变 **1.0s**，5 个 spec 门合计 2 秒。
  - **checkout 慢不是 ws07-02 独有**：这次 AST 支落在 ws03-02，checkout **209s**（同 run 内 ws09-05 只要 10.0s）。所以子项 3 的范围应从「ws07-02 单实例」扩到「部分 runner 的 checkout 明显偏慢」，但仍不是全网问题。

- **处置二（2026-12-21，K80-T4 收口）**：`openapi-spec-gate` / `openapi-ast-gate` 两支的 `if:` 首段由
  `!(github.event_name == 'push' && github.ref_type == 'branch')`
  改为
  `(github.event_name != 'push' || github.ref_type != 'branch' || github.ref == 'refs/heads/main')`。

  等价改写（De Morgan）：原式在**任何** branch-push（含 main）上一律 false，所以 main 合入后这两支永远 skipped；改后只排除「非 main 的 branch push」，main push 纳入执行，PR / tag push / workflow_dispatch 行为不变。选这个写法而不是直接删掉首段，是为了保住「feature 分支 push 不跑 W6-C」——那是当初设这道守卫的唯一目的（分支 push 上跑 20 分钟纯浪费）。

  代价按用户口径：main 每次 push 多约 **20 分钟**（并行墙钟 = max(spec 20:22, AST 13:49)）。收益是 main 上也能拦住 openapi 契约回归，不再依赖 PR 阶段的那一次。

  同文件内另有 25 处同款 `!(event_name == 'push' && ref_type == 'branch')` 守卫（`rust-smoke` / `cargo-test` / `frontend-test` / `code-quality` 等），**本次一律不改**——它们不在 T4 范围内，且各自的重活成本与收益需要单独评估。

- **处置三（2026-12-22，spec 支预算 55 → 75）**：PR #1996（只改 `.gitignore` + 本文件）触发的 W6-C 实测，把「冷缓存」从推断变成了事实：

  | 支 | job | runner | checkout | 长杆步骤 | 门 | 总计 | 预算 |
  |---|---|---|---|---|---|---|---|
  | spec | `156816430557` | ws04-03 | **12.0s** | `Build openapi-gen` **3289s（54:52）** | 5 门全部 `skipped` | **cancelled 55:25** | 55m |
  | AST | `156816430291` | ws07-03 | 73.0s | 抽取 8:43 + 构建 24s | 3 门 6s | 10:58 success | 35m |

  run `50813164487`（head `341dba1d`）。spec 支 checkout 12s、`setup-rust` 2s，时间全部落在 build 一步——与机器无关，是 sccache 未命中时 `topems-server`（29 个 svc）冷编本身超过 55 分钟。旁证：该 PR 只改 `.gitignore` 与 md，把 W6-C 拉起来的其实是 `changes.outputs.docs_contract=true`，**不是 `ci`**——同一 run 的 `Detect Changes`（job `156816254313`）日志原文是 `rust=false, docs=true, docs_contract=true, ci=false`。`docs_contract` 的 6 条 `!` 否定当时一条都没生效（`.gitignore` 也被判为命中），触发面本身是坏的，见下方「处置四」。

  处置：`openapi-spec-gate.timeout-minutes` 55 → **75**，`docs/ci/runner-policy.md` 预算表同步。**`ci-fast` 是服务端唯一 required check**，所以 #1996 才能在 spec 支还在跑时（13:46:28Z）就合入——W6-C 不是 required，红或被 cancel 都不阻塞合并。这是**两层保护并存、取并集**：
  - classic branch protection（`GET /branches/main/protection`）：`required_status_checks.contexts = ["ci-fast"]`、`enforce_admins.enabled = true`；
  - ruleset `main-protect`（`28758341`）：rules 为 `deletion` / `non_fast_forward` / `pull_request`，管审批人数 / dismiss stale / last-push 审批 / 禁止删除与非快进，**不含** `required_status_checks`。

  **坑（2026-12-22 踩过，勿重犯）**：非 admin token 读 `GET /branches/main/protection` 返回的是 **404 而不是 403**，很容易据此断言「没有 classic 保护、服务端没有 required check」。本文件初稿就是这么写错的，后由 paulwy 用 admin 身份回读纠正（`contexts=["ci-fast"]`、`enforce_admins=true`）。判这条一律以 admin 身份回读为准；`ci-fast` 同时也是 `scripts/pr-merge.sh` 的本地约定。

  这条同时修正「处置二」的耗时口径：main push 多约 **20 分钟**只在 warm 下成立；冷缓存时是 55 分钟量级，main push 也会因此变红。

- **处置三的验证（75m 首战，2026-12-22 main push 三轮）**：预算提到 75 后当天就吃到一次冷编，三轮结果：

  | main 提交 | spec 支 | AST 支 | 预算 | spec 余量 |
  |---|---|---|---|---|
  | `ad8f5302a3`（#2009 自身，run `50891131801`） | success **22:01**（job `157087748637`，ws07-03，warm） | success 15:10（job `157087748299`，ws10-05） | 75m | 52:59 |
  | `57ff8bd8c7`（#2011，run `50898061212`） | success **54:40**（job `157116886985`，ws07-01，**冷编**） | success 15:16（job `157116887838`，ws07-04） | 75m | **20:20** |
  | `f78d1deaa8`（#2017，run `50907906987`） | success **46:04**（job `157152847844`，ws10-02） | success 10:40（job `157152848131`，**ws09-06**） | 75m | 28:56 |

  `#2011` 那轮是决定性样本：spec 支 54:40 完成，**距旧 55m 上限只剩 20 秒**——不提预算，这一轮就会在收尾前被 cancel、main 当即变红。所以本次调预算不是预防性动作，当天就生效了一次。两条结论：① 冷编落在 35–60 分钟区间，75m 能兜住；② 「后续判据 2」的下一道线（单步 > 60min 或再次 75m cancel）**尚未触发**，此刻不需要动预热 job / 固定 warm 机。

  `#2017` 那轮补一条旁证：spec 46:04 是「半冷」形态（比 warm 的 22 分钟长一倍、比最冷 54:40 短），说明冷编时长在宿主之间是连续分布的，不是「命中 / 未命中」两档——所以 75m 的余量按最坏一档留，不能按中位数推。

  顺带记一条与预算无关但同期观测到的事实：`#2011` 那轮 spec 支落在 **ws07-01**、AST 支落在 ws07-04，同宿主两支并行仍各自 success；而 `#1996` 的冷编失败在 ws04-03，说明冷编时长与宿主无关，取决于该宿主 sccache 是否命中。另：`#2017` 那轮 AST 落在 **ws09-06**（即「边界」里记为反复卡死的那台）只用了 10:40 且 success，与该边界条目「ws09 是单机并发过载、不是死锁」的判断一致——过载缓解后该机能正常出结论。

- **处置四（2026-12-22，`docs_contract` 改白名单）**：处置三的旁证暴露出真正的浪费源不是预算，而是触发面——「只改文档也会白烧一支 lane-2」。

  `docs_contract` 原写法是「`docs/**` + `**/*.md` 全量，再减 6 条 `!` 例外」。实测（run `50813164487` / job `156816254313`）该写法在 `dorny/paths-filter@v4`（`predicate-quantifier: some`、`list-files: none`）下不成立：

  | 实测 | 结果 |
  |---|---|
  | 变更文件 | `.gitignore`、`docs/database/known-gate-defects/K81-openapi-gate-w6c-timeout.md` |
  | `Filter docs` | `true`，`Matching files` 只有那条 md |
  | `Filter docs_contract` | **`true`**，`Matching files` 把 `.gitignore` 也列了进去 |
  | `Filter ci` | `false` |

  没有否定列表的 `docs` filter 判定正常，带 6 条 `!` 的 `docs_contract` 判定异常 → 否定列表在这个版本下没按 YAML 写的语义生效。`docs_contract` 只被 W6-C 两支的 `if:` 消费（`ci.yml` 内除输出映射外无其它消费者），所以改成白名单是安全且更省的：

  - 改 `docs/api` 下的 **json / yaml / yml**（`openapi.json`、`openapi.yaml`、`spec-legacy-paths.json`、`doc-placeholders.json`、`annotation-gate-baseline.json`、`route-annotation-allowlist.json`、`route-graph-known-gaps.json`、`openapi-baseline-gaps.json`、`spec-undelivered.json`、`stub-routes.json`）→ 触发 W6-C 两支；`yml` 也收进白名单，避免 `.yml`/`.yaml` 混用导致静默漏检；
  - 改其它 docs（`docs/api` 下的 md 与派生的 `index.html`、数据库台账 md、架构文档、audit/archive/reports/changelog）→ 不再触发；契约产物若换位置或换扩展名，必须同批改白名单；
  - 改源码 → 仍由 `rust` filter 触发，不受影响。

  判据：以后再动这块，改完必须看 `Detect Changes` 日志里的 `Filter docs_contract = ?` 与 `Matching files` 两行，别只看 `docs=true` —— `docs` 与 `docs_contract` 是两个 filter，前者不等于后者。

- **后续判据**（#1991 合入后补登，供下一个调预算的人照做，勿凭记忆）：

  1. **并行收益的前提是 `lane-2` 有 ≥2 台空闲实例**。只有一台时两支只能串行排队，墙钟回到 20:22 + 13:49 ≈ **30min**——仍优于 44:07，但拿不到 54%。不要把 ~20min 当无条件基线；判断方法看两支 job 的 `runner_name` 是否同一台。
  2. **spec 支预算的现行值与下一道线**：现行 75m（处置三）。若 `Build openapi-gen` 单步再 > **60min**（3600s）、或整支再次被 75m cancel，说明冷编已超出「加预算能解决」的范围，处置方向改成拆独立预热 job / 固定 warm 机 / 复用构建产物，**不要继续往上加 `timeout-minutes`**。
  3. **两支 `cache-prefix` 含登记日期**（`openapi-w6c-spec-2026-12-21` / `openapi-w6c-ast-2026-12-21`）。换名 = 整片冷启（本表 1181s / 559s 已是首次成本），所以换 prefix 必须与预算调整同批做，并在本表补一行实测；只想改名而不想付冷启，就别动。
  4. **spec 支已无 `Setup Node.js`**：5 个 spec 门全部是 `node ...`，依赖自建 runner 自带 node（实测合计 2s）。若将来把任一支迁到 github-hosted，必须把该 step 与 `if: runner.environment == 'github-hosted'` 一起补回来，否则会在第一步门禁上因缺 node 失败。

- **边界**：本条**不**处置以下两项——
  - ws07-02 的 checkout 616s（2026-12-21 已打通全机 ssh 通道，待上机查磁盘/workspace 残留；本条只记录现象与判定法）；
  - `topems-ws09-0x` 的反复长耗时（2026-12-21 上机实测：ws09 单机 6 个 runner 并发跑 cargo 编译，load average 13.75/11.16/9.68，sccache `--show-stats` 命中率 73%（2835/3875）、进程正常，**不是死锁**，是单机并发过载；处置方向是压并发或给 Rust job 限流，不在本条内做）。

  main push 跳过一项已由上「处置二」收口，不再列为边界。
  本条也**不**改变任何门禁判据：`spec-floor` / `spec-legacy` / `spec-operation-id` / `annotation-gate-consistency` / `check-openapi-coverage` 的阈值、基线、豁免清单全部原样。

- **关联**：`.github/workflows/ci.yml`（`openapi-spec-gate` / `openapi-ast-gate` / `ci-converge.needs`）、`scripts/ci/spec-legacy-check.mjs`（`resolveGen()` 的 `OPENAPI_GEN_BIN` 分支）、K80-T4（main push 未跑，已由处置二收口）、run `50756254540` / job `156627428984`（44:07 实测）、run `50813164487`（冷编爆预算实测）、`docs/ci/runner-policy.md`（预算表）、`docs/ci/runner-hardening.md`（runner 侧体检）
