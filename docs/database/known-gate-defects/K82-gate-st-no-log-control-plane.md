# K82 Gate ST「无日志红」：job 消息下发被服务端取消（renewjob 100s 超时）— OPEN（2026-12-22 登记）

- **状态**：OPEN
- **登记日期**：2026-12-22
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

- **判定法**（三条同时成立才是本条，缺一条按别的条目查）：

  1. `gh api repos/paulwy/TOPEMS/actions/jobs/<job_id> --jq '{conclusion, started_at, completed_at}'` 显示 `failure`，但 `gh run view <run_id> --json jobs` 里该 job 的 `steps` 为空、或全是 `skipped`；
  2. `gh api repos/paulwy/TOPEMS/actions/runs/<run_id>/attempts/<n>/logs` 下载的 zip 里**找不到**该 job 的目录（对照：同 attempt 的其它 job 都在）；
  3. 到该 job 的 `runner_name` 对应宿主上查 diag：`grep -a "renewjob timed out\|kill running worker\|exit code 137" /opt/gh/runner-<n>/_diag/Runner_*.log`，时间与第 1 条对得上。

  lane 与 runner 目录的对应：ws07 的 `/opt/gh/runner-1..4` = `topems-ws07-01..04`（`grep agentName /opt/gh/runner-<n>/.runner` 可复核）。

- **处置**（本轮只做判定与记录，未改任何门禁）：

  1. **见到「无日志红」直接 `gh run rerun --failed`**，不要按内容失败去查 diff，也不要加 `timeout-minutes`——job 根本没进入执行，超时参数不参与。
  2. 出网侧做阈值观测（不改 workflow）。2026-12-19~22 三天日志按 lane 统计 `renewjob timed out`：**r1=6 / r2=19 / r3=1 / r4=3**，`ws07-02` 明显最高，值得单列盯：

     ```bash
     # 在宿主 WSL 里按 lane 数次数（runner-2 就是 ws07-02）
     for i in 1 2 3 4; do
       printf 'runner-%s %s\n' "$i" "$(cat /opt/gh/runner-$i/_diag/Runner_*.log | grep -ac 'renewjob timed out')"
     done
     ```
  3. 若同机反复出现（例如一周内 ≥3 次），下一步才是查 `192.168.130.0/24` → `run-actions-*.actions.githubusercontent.com` 的链路质量（NAT 会话数 / 出口抖动）；它与 §13.7 的 codeload 上游抖动属同一类「出口不稳」，但端点不同，不要混为一谈。

- **边界**：本条**不**覆盖——

  - checkout 慢（同机 2026-12-21 实测 616s）与 W6-C 预算，见 K81；
  - WSL 会话回收把整机 runner 带走（那类日志里有 `The runner has received a shutdown signal`，见 §七）；
  - 真正的内容性判红（有 step 日志、`Run gate selftests` 自己非 0）——那不是本条；
  - `Gate ST` 只在 `lane-2`、`timeout-minutes: 20`（`ci.yml` `gate-selftest`），本条不主张调整该值。

- **关联**：PR #2022（催出本条）、run `50969435086` / job `157351525305`（attempt 1 无日志红）、job `157357736549`（attempt 2 同机 8m54s 绿）、`docs/ci/runner-hardening.md` §十四、ws07（`192.168.130.9` → WSL `/opt/gh/runner-2`）、K81（同机 checkout 慢，根因不同）。
