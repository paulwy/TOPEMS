# K82 Gate ST「无日志红」：job 消息下发被服务端取消（renewjob 100s 超时）— OPEN（2026-12-22 登记）

- **状态**：OPEN
- **登记日期**：2026-12-22
- **口径修订**：2026-12-22 —— 「处置」改为**双轨**（轨一判 infra / 轨二必须 rerun）；「判定法」补上真实存在的
  `steps=1`（唯一一条 `Set up job`）形态。改动原因：原先只有「直接重跑」一句，没有可复用的判定口径，
  聚合层与守望各自长出了第二、第三套判据（`#2043` 的 `ci-fast` 内联版 vs `scripts/pr-infra-report.sh`）。
- **现象**：2026-12-22 `#2022`（head `10a300b1`，docs-only）的 `Gate ST · 门禁自证（6 条 --selftest + 覆盖率基线）` 在 `topems-ws07-02` 上「跑了 12 分钟才红」，但红得没有内容：

  - check-run `157351525305`：`started_at 04:10:32Z`、`completed_at 04:22:27Z`、`conclusion=failure`，`steps` 拿不到任何一条；
  - `GET /actions/runs/50969435086/attempts/1/logs` 的 zip 里**根本没有这个 job 的日志**（zip 里只有 `Detect Changes` / `ci-fast` / `Quality Gate` / `Gate · 静态检查合并组` / `Gate TS` / `RLS` / `API Contract` / `CI Converge` 8 个 job）；
  - 于是表面看像「卡在某一步」，实际上**一个 step 都没有执行**——它是被服务端在「job 消息下发」阶段取消的，worker 连 `Set up job` 都没跑到；
  - 同机 `04:23:09` 重跑（attempt 2，job `157357736549`）**8m54s 绿**，steps 正常（checkout → pnpm → deps → `Run gate selftests`）。

- **根因**：到 GitHub Actions 控制面的 HTTPS 请求卡死，触发 runner 侧「job 消息发不出去 → 服务端取消」。`topems-ws07-02` 的 listener 日志（`/opt/gh/runner-2/_diag/Runner_20261219-213925-utc.log`）原文按时间排：

  ```
  04:10:33  Job request 0 for plan …gate-selftest.__default job f7821ae4-… received.
  04:10:34  ERR JobDispatcher] Worker Dispatch failed with an exception for job request 2fc9e1d8-…
  04:10:34  System.NullReferenceException: Object reference not set to an instance of an object.
  04:10:34  WRITE LINE: Running job: Gate ST · 门禁自证（6 条 --selftest + 覆盖率基线）
  04:12:14  WARN POST … /397/renewjob timed out after 100 seconds.
  04:12:27  Successfully renew job f7821ae4-…, job is valid till 12/22/2026 04:22:26
  04:12:27  Process started with process id 4167848
  04:12:58  Job request message sending for job f7821ae4-… been cancelled, kill running worker.
  04:12:58  Finished process 4167848 with exit code 137, and elapsed time 00:00:30.6499899.
  04:22:27  （服务端：租约到期 → job failure）
  ```

  对应关系按「开始时刻 04:10:32↔04:10:33」「租约到期 04:22:26↔判失败 04:22:27」对齐；runner 侧 job guid `f7821ae4-3e3b-5277-8d9e-6dccfba5f991`，check-run id `157351525305`。

  即：`POST /renewjob` 先卡满 100 秒（runner 客户端超时），续约成功后只拿到 10 分钟租约；租约期内 job 消息没发出去就被服务端撤销，runner 于是 `trap` 到 cancel、对 worker 发 SIGKILL（`exit code 137`），job 判红。**没有任何 step 失败，所以也没有 step 日志。**

  本机侧同时排除（同一时刻实测）：

  | 项 | 实测 |
  | --- | --- |
  | 内存 | 总 48G / 当时用 3.1G，`dmesg` 无任何 `out of memory` / `killed process` |
  | WSL 生命周期 | `uptime` 4 天 14 小时，无 distro 重启（不是 §七 的会话回收） |
  | 同机其它 lane | `04:12:45` lane-4 起 `HRM setup API smoke`、`04:12:48` lane-1 起 `Frontend Gate`，均正常 |
  | 当前连通性 | DNS→`20.85.130.105`，5 次探测 connect≈0.3s、total 0.9–4.4s，无代理配置（runner `.env` 只有镜像源） |

- **判定法**（三条同时成立是**确诊**；线上快速判「这是不是 infra」用「处置 · 轨一」的最小集，第 2 / 3 条作补强证据；缺一条按别的条目查）：

  1. `gh api repos/paulwy/TOPEMS/actions/jobs/<job_id> --jq '{conclusion, started_at, completed_at}'` 显示 `failure`，但该 job 的已结算步骤为空（`steps` 条数为 0，或剔掉 `skipped` 后为 0）。

     **实测有两种形态，别只按一种判**：GitHub 会把 set-up 阶段本身记成一条 step，所以更常见的是 `steps=1` 且唯一一条是 `Set up job`（实测 job `157348070628`）——按「条数为 0」判会整类漏掉；另一种才是 `steps=0`（本条的 `157402003004`）。正确的读法是剔掉 `conclusion=skipped` 的条目再数。详见「处置 · 轨一」；
  2. `gh api repos/paulwy/TOPEMS/actions/runs/<run_id>/attempts/<n>/logs` 下载的 zip 里**找不到**该 job 的目录（对照：同 attempt 的其它 job 都在）；
  3. 到该 job 的 `runner_name` 对应宿主上查 diag：`grep -a "renewjob timed out\|kill running worker\|exit code 137" /opt/gh/runner-<n>/_diag/Runner_*.log`，时间与第 1 条对得上。

  lane 与 runner 目录的对应：ws07 的 `/opt/gh/runner-1..4` = `topems-ws07-01..04`（`grep agentName /opt/gh/runner-<n>/.runner` 可复核）。

- **处置（2026-12-22 修订为双轨：先判 infra，再必须 rerun）**：

  > 为什么改口径：原文只写「直接重跑」，没规定「谁、按什么判」，于是聚合层与守望各自长出了自己的判据
  > （`ci-fast` 内联一套、`scripts/pr-infra-report.sh` 一套），同一个 K82 出现多套说法。现在钉成两轨：
  > **判定只认结构证据，动作只认 rerun**；任何形态的「判 infra」都**不等于**「这个门禁跑过」。

  **轨一 · 判 infra（这条还是代码红）**：只认「job 没进入执行」的结构证据，**不认墙钟时长**。

  | 证据 | 读法 | 判定 |
  | --- | --- | --- |
  | 已结算步骤为空 | `gh api repos/paulwy/TOPEMS/actions/jobs/<job_id> --jq '[.steps[]? \| select(.conclusion != null and .conclusion != "skipped") \| .name] \| join("\|")'` → `""` | 未进入执行 → infra |
  | 同上，只有 `Set up job` | 同上 → `Set up job` | 同样未进入执行 → infra |
  | 同上读到 `?`（401 / token 缺 `actions: read`） | **读不到 ≠ 读到 0 步** | 不许判 infra，记「无证据」 |
  | attempt 日志 zip 里没有该 job 目录 | 见「判定法」第 2 条 | 补强证据 |
  | 宿主 diag 有 `renewjob timed out` / `kill running worker` / `exit code 137` | 见「判定法」第 3 条 | 补强证据（定到 lane） |
  | 墙钟 540–720s / 604s / 719s | — | **不是判据**，只登记备查 |

  聚合层（`ci-fast` / `Quality Gate`）的失败一律记 `cascade`：它是汇总结果，本身不产生代码结论。现成实现是
  `scripts/pr-infra-report.sh`（`VERDICT=infra\|code\|unknown\|none`，读它的头注释）；**要改判据先改这个脚本**，
  不要再在 workflow 里内联第二套——否则又是「同一个 K82 两套判据」。

  **轨二 · 必须 rerun（判完之后唯一的动作）**：

  1. 命中轨一 → `gh run rerun --failed`。不要按内容失败去查 diff，也不要加 `timeout-minutes`——job 根本没进入执行，超时参数不参与。
  2. **rerun 绿了才算「跑过」**。判 infra 只表示「这是基础设施故障，不是代码结论」，它不产生该门禁的结论：
     - 单条 job：以 rerun 后该 job 自身的 conclusion 为准；
     - 聚合 job（`ci-fast` / `Quality Gate`）：**不得因为 infra 判定就把聚合 job 判绿**。要合必须 rerun 到该门禁真实跑过——
       「聚合层变绿即可合并」等于把「没跑过」记成「跑过」，与 AGENTS.md「`SKIP` 不算红，但也不等于跑过」冲突。
  3. 出网侧做阈值观测（不改 workflow）。2026-12-19~22 三天日志按 lane 统计 `renewjob timed out`：**r1=6 / r2=19 / r3=1 / r4=3**，`ws07-02` 明显最高，值得单列盯：

     ```bash
     # 在宿主 WSL 里按 lane 数次数（runner-2 就是 ws07-02）
     for i in 1 2 3 4; do
       printf 'runner-%s %s\n' "$i" "$(cat /opt/gh/runner-$i/_diag/Runner_*.log | grep -ac 'renewjob timed out')"
     done
     ```
  4. 若同机反复出现（例如一周内 ≥3 次），下一步才是查 `192.168.130.0/24` → `run-actions-*.actions.githubusercontent.com` 的链路质量（NAT 会话数 / 出口抖动）；它与 §13.7 的 codeload 上游抖动属同一类「出口不稳」，但端点不同，不要混为一谈。

- **边界**：本条**不**覆盖——

  - checkout 慢（同机 2026-12-21 实测 616s）与 W6-C 预算，见 K81；
  - WSL 会话回收把整机 runner 带走（那类日志里有 `The runner has received a shutdown signal`，见 §七）；
  - 真正的内容性判红（有 step 日志、`Run gate selftests` 自己非 0）——那不是本条；
  - `Gate ST` 只在 `lane-2`、`timeout-minutes: 20`（`ci.yml` `gate-selftest`），本条不主张调整该值；
  - **墙钟时长不是判据**：604s / 610s / 719s 只是观测（本条登记案例就是 719s），拿「落在 540–720s 带里」当判据会把
    更慢的同类掉线（同批观测里还有 1013s 的）判回红，也会把「配错了秒退的 job」误判成 infra；
  - **`steps` / 日志 / diag 读不到不是命中**：读不到只能记「无证据」，不能当「0 步」。缺 `actions: read`、
    401、API 抖动都会走到这条路。

- **关联**：PR #2022（催出本条）、run `50969435086` / job `157351525305`（attempt 1 无日志红）、job `157357736549`（attempt 2 同机 8m54s 绿）、`docs/ci/runner-hardening.md` §十四、ws07（`192.168.130.9` → WSL `/opt/gh/runner-2`）、K81（同机 checkout 慢，根因不同）、`scripts/pr-infra-report.sh`（聚合层 `infra/cascade/code/unknown` 判据的现成实现，改判据改这里）、PR #2043（`ci-fast` 内联版豁免，口径需按本条收口：判定用轨一、且不得判绿）。
