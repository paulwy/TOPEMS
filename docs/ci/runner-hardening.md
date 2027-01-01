# 自托管 runner 加固与故障处置（#1255）

自托管 runner 是 e2e / DB 集成 / pg 服务型 job 的唯一通道，宿主级共享资源出问题会让整条验证链停摆。本文件记录这几类缺陷的现状、修法与验收，改动前先读这里。

## 一、pg service 不能钉死宿主机端口

**症状**：workflow 里 `services.postgres.ports: ['5432:5432']` 把容器端口钉到宿主机 5432。WS04 一台宿主上跑多个 runner，两个带 pg service 的 job 并发落到不同 runner 时，第二个容器启动即 `port is already allocated`，job 死在 `Set up job` / 服务启动阶段，日志看起来像业务失败。

**修法**：只写容器侧端口 `- 5432`，让 Docker 随机分配宿主机端口；job 内所有 DSN 用表达式取映射端口：

```yaml
    services:
      postgres:
        image: postgres:18
        ports:
          - "5432"        # 不写宿主机端口，随机映射；必须带引号，裸 5432 是整数，GitHub 会判 workflow 无效
    env:
      DATABASE_URL: postgres://user:pw@localhost:${{ job.services.postgres.ports['5432'] }}/db
```

同一 job 里的 `pg_isready -p`、`PGPORT`、内联 `psql` URL 同样换成该表达式。注意四点：

- **`job` 上下文不能用在 job 级 `env`**。写 `jobs.<id>.env.DATABASE_URL: …${{ job.services.postgres.ports['5432'] }}…` 会让整份 workflow 被判 "workflow file issue"，push 触发的 run 0 秒失败、一个 job 都不创建。正确做法是在该 job 第一个 step 里写进 `$GITHUB_ENV`，后续 step 自动继承：

```yaml
    steps:
      - name: Resolve postgres DSN（宿主随机端口）
        run: echo "DATABASE_URL=postgres://user:pw@localhost:${{ job.services.postgres.ports['5432'] }}/db" >> "$GITHUB_ENV"
```

- `services.ports` 的条目必须是字符串，`- 5432`（裸整数）同样判无效，要写 `- "5432"`。

- workflow 级 `env.DATABASE_URL` 只给没有 pg service 的 job 兜底，带服务的 job 必须在 step 首步写 `$GITHUB_ENV` 覆盖，否则会连到 5432 上别人的库。
- step 里 `DATABASE_URL: ${{ env.DATABASE_URL }}` 这种转发会读到 job 级覆盖值，可以保留，但不要指望它自动带随机端口。
- 带 pg service 的 job 清单（改动时全查一遍）：`ci.yml` 的 mes-online-check / db-tests / runtime-sql-contract-gate / cargo-test / rust-test / rust-coverage / migration-test / hrm-setup-smoke，`ai-tests.yml` 三个 AI job，`e2e.yml` 三个 e2e job，`e2e-web.yml` 的 web-e2e。

根因是「宿主机端口是共享资源」，随机映射是唯一不依赖调度巧合的解法；固定但不重复的端口只解决单次 run 内的冲突，多 PR 并发仍会撞。

### 健康检查预算要按「宿主最忙的时刻」算，不是按空机

**症状**：`Migration Up-Down-Up Test` 在 `Set up job` 阶段就红，日志结尾是

```
##[group]Service container postgres failed.
... 2026-12-17 16:34:07 UTC [1] LOG:  database system is ready to accept connections
##[error]Failed to initialize container pgvector/pgvector:pg18
```

自相矛盾：库明明起来了，GitHub 却说容器初始化失败。

**根因**：容器是被 **healthcheck 判死**的，不是真起不来。`pgvector/pgvector:pg18` 首启要跑
`initdb` + 建 `vector` 扩展。这一次的时间线（同一份日志）：

| 时刻 | 事件 |
| --- | --- |
| 16:33:1x | 容器创建，`initdb` 开始，此后 `pg_isready` 一路失败 |
| 16:34:06 | `database system was shut down`（initdb 结束，entrypoint 重启实例） |
| 16:34:08 | `ready to accept connections` —— 就在这时被判 `unhealthy` 并关停 |

也就是 initdb 一路占掉了约 50 秒，而当时配的是 `--health-interval 10s --health-retries 5`，
预算正好 50 秒：**判据在变成 healthy 的那一刻到期**。空机上 initdb 只要十几秒，这个预算
是照空机定的；一台 24 核跑 16 条 lane、十几个容器同时在 initdb 抢盘时就必然踩线。

**修法**：把预算按最忙时刻给足。`--health-retries 5`（50s）/ `10`（100s）统一收到 **18**（180s），
四个带 service 的 workflow（`ci.yml` / `e2e.yml` / `e2e-web.yml` / `ai-tests.yml`）24 处一起改：

```yaml
        options: >-
          --health-cmd "pg_isready -U topems_test -d topems_test"
          --health-interval 10s
          --health-timeout 5s
          --health-retries 18
```

只放宽 retries、不动 interval：interval 短才能尽早就绪（成功即进下一步，不浪费这 3 分钟），
retries 大才是「允许慢」，两者职责不同。**别用 `--health-start-period` 替代**——它对
`pg_isready` 这种「进程在、但还没 accept」的中间态不敏感，救不了 initdb 慢的场景。

## 二、Listener 退出必须能自愈

**症状**：runner 集体 `offline`，`_diag/Runner_*.log` 为 `System.Net.Sockets.SocketException (125): Operation canceled` → `Back off ... 4 attempt left` → `Result: exit-code`。手工 `systemctl restart` 后立即 `Listening for Jobs`，说明是 Listener 侧断连未自愈，不是网络整体不可达。

**修法**：systemd 单元除 `Restart=always` / `RestartSec=15` 外，必须有 `[Unit]` 段的 start limit 放行，否则连续失败后 systemd 会放弃：

```ini
# /etc/systemd/system/actions.runner.paulwy-TOPEMS.topems-win-0N.service.d/10-restart-limit.conf
[Unit]
StartLimitIntervalSec=0
StartLimitBurst=0
```

改完 `systemctl daemon-reload`；`systemctl show -p StartLimitIntervalUSec <unit>` 应为 `0`。已在 WS04 的 `topems-win-01..05` 落地（2026-12-10）。

## 三、pnpm 安装目录必须按 runner 隔离

**症状**：job 内 `pnpm` 一会儿可用、一会儿 `…/setup-pnpm/node_modules/.bin/pnpm: No such file or directory`。同一次 run 里 `pnpm install` 成功、几十秒后脚本里再调 `pnpm` 就找不到二进制，看起来像"代码坏了"，实际是工具链目录被并发清掉。

**根因**：WS04 上 `topems-win-0N` 多个 runner 共用同一个 `$HOME=/home/tykj`，而 `pnpm/action-setup@v4` 默认把 pnpm 装到 `~/setup-pnpm`。两个 runner 同时跑到"Install pnpm"时互相覆盖／清空同名目录，先启动的那个 job 的 PATH 指向已被替换掉的路径。

**修法**：给每个 runner 独立 dest，路径里带 runner 名：

```yaml
      - name: Install pnpm
        uses: pnpm/action-setup@v4
        with:
          dest: ~/setup-pnpm-${{ runner.name }}
```

同 runner 上的 job 由 runner 自身串行，因此按 runner 名隔离即可消除竞争，不必给每个 job 一个目录（那会让每次都是冷安装）。`ci.yml` / `ai-tests.yml` / `e2e.yml` / `e2e-web.yml` 共 16 处已全部改完；新增 workflow 或新 job 复制这一段时别退回默认 dest。

### busy 但看不到 job：先确认宿主是否真在干活

`gh api repos/paulwy/TOPEMS/actions/runners` 报 `busy=true`，而 `actions/runs` 的 jobs 里找不到挂在该 runner 上的 `in_progress` 任务时，**不要直接 restart**。两种成因要分开：

- **假象**：job 之间的几秒空档、或 API 采样时刻错位。宿主上能看到 `rustc` / `clippy-driver` / `node` 在跑，`docker ps` 有 pg 容器。此时重启会直接杀掉正在跑的 job。
- **真幽灵**：job 执行中 runner 被重启/被杀，GitHub 没收到完成回调，名额挂到该 job `timeout-minutes` 到点才释放。宿主上 `pgrep -fc actions-runner-N/bin` 只剩 Listener、没有 Worker 进程。

判定顺序（在 WS04 的 WSL 里）：

```bash
uptime                                  # load average 高 → 真在编译
ps -eo pcpu,pmem,etimes,comm --sort=-pcpu | head -8
docker ps -q | wc -l                    # 有 pg service job 时 >0
pgrep -fc actions-runner-3/bin          # 只有 2（Listener×2）说明没在干活
```

确认是「真幽灵」才 `sudo -n systemctl restart <unit>`；一次只重启一个，重启后等 60s 再看 `busy`。`runner-health-guard.sh` 对此只做信息展示（`busy=N`），不做自动处置。

## 四、巡检与远程重启

```bash
GH_TOKEN=$(gh auth token -u paulwy) bash scripts/ci/runner-health-guard.sh
GH_TOKEN=$(gh auth token -u paulwy) RUNNER_SSH_HOST=ws04 \
  bash scripts/ci/runner-health-guard.sh --restart
```

- 退出码：`0` 全部 online、`1` 存在 offline、`2` 环境不满足（缺 gh/jq 或读不到列表）。
- `--restart` 只重启当前 offline 的单元，通过 SSH 进 WSL 执行 `sudo -n systemctl restart`；`sudo` 必须免密，否则脚本只报错不阻塞。
- 建议 10 分钟一次的定时巡检；脚本本身不常驻，避免与 systemd 自愈互相打架。

### push 之后没有 run：先看队列，再手动派发

2026-12-18 实测：往 `ops/wsl-fleet-audit` 推了 `90a051ffb`，push 成功、PR head 也更新了，
但该 sha 上 **一条 workflow run 都没有**（`gh api "repos/.../actions/runs?head_sha=<sha>"` → `total_count=0`），
PR 页面显示 `no checks reported`。原因是当时队列里压着几十条 run：GitHub 在队列打满时
会丢新事件，而这种失败只体现在 Actions 页面的一条提示里，本地什么都看不到。

判据与补救：

```bash
# 1) 先确认是不是真的没起跑（不要用 `gh pr checks`，它只报 "no checks reported"）
gh api "repos/$REPO/actions/runs?head_sha=$(git rev-parse HEAD)" --jq '.total_count'

# 2) 没起跑就手动派发，run 会挂到该分支的当前 sha 上，PR 的 required check 随之补齐
gh workflow run ci.yml --repo $REPO --ref <branch>
```

**不要用空提交去"重新触发"**：队列满的时候空提交同样可能被丢，还会在分支上留一条无意义提交。
`gh pr checks` 的 `no checks reported` 与"检查全绿"在分支保护眼里完全不是一回事——前者是 required check 缺失，PR 永久 BLOCKED。

## 五、工具缓存属主：一条 lane 写脏，全池一起躺平

**症状**：作业在装工具时直接死在第一步：

```
EACCES: permission denied, mkdir '/home/tykj/actions-runner-4/_work-4/_tool/sccache'
```

日志里没有业务堆栈，换个 job 又好了，看起来像偶发抖动。

**根因**：`_work-N/_tool` 在这些宿主上不是普通目录，而是**指向共享缓存 `/home/tykj/toolcache` 的符号链接**。缓存里只要有一个 root 属主的目录，之后所有 lane 走到同一条路径都会 `EACCES`，因为它们抢的是同一个 inode —— 这是「一处写脏、全池躺平」的放大面。2026-12-12 04:54 那次，WS04 的缓存里有 10114 个 root 属主条目（Python 3.11.9 那套整个是 root 解包的），10 个符号链接本身属主也是 root。

**修法**：宿主侧装 `tool-perm-guard.timer`，每 3 分钟把「属主不是 tykj」的条目改成 `tykj:tykj`。两个必须记住的细节，第一个版本就是死在这上面空转了三轮：

- **`find` 要带 `-H`**。`_work-N/_tool` 是符号链接，默认不跟进，扫到的永远是链接自己而不是里面坏掉的目录。
- **`chown` 要带 `-h`**。不带 `-h` 改的是链接目标，链接本身属主还是 root，下一轮继续命中。

同理不要为了省事对整条 lane 做 `chown -R`：`_work` 里有几十 G 构建产物，全量递归每 3 分钟跑一次会把 IO 打满。正确做法是只 `chown` 命中的条目，实测单次 0.3～2.5 秒。

**判定**（在任何一台宿主上）：

```bash
find -H /home/tykj/toolcache -not -user tykj | wc -l     # 必须为 0
find -H /home/tykj/toolcache -not -user tykj -printf '%u:%g %m %p\n'   # 非 0 时看是谁、什么模式
```

**部署面**：WS04（`actions-runner-1..5`）与 WS09（`runner-1..6` + `actions-runner-8/9`）是共享缓存形态，必须装。WS10 的 `_tool` 是真实目录、`/home/tykj/toolcache` 不存在，坏也只坏一条 lane，守卫在那里只是兜底。

脚本与两个 systemd 单元在 `ops/runner/`，部署即「拷到 `/usr/local/bin` 与 `/etc/systemd/system`、`daemon-reload`、`enable --now`」，四台（air 源 / WS04 / WS09 / WS10）必须跑同一份字节，改版后按 `sha256sum` 对齐。

## 六、`undefined` 目录：环境变量缺失时工具往仓库里写缓存

**症状**：仓库里冒出 `undefined/` 目录（WS09 的 runner-5 8.8 MB、runner-3 7.7 MB），内容是 Chrome/lighthouse 的缓存。

**根因**：runner 进程里 `LOCALAPPDATA` / `USERPROFILE` 为空或字面量 `undefined` 时，Chrome 把「未知路径」当成相对路径，落进了 workspace。

**修法**：把三个变量显式指到 `${{ runner.temp }}`，并清掉残留目录（PR #1511 已合入）。**坑在于位置**：`runner` 上下文只能用在 step 级，写进 job 级 `env` 会让整份 workflow 被判无效 —— push 触发的 run 0 秒失败、一个 job 都不创建；PR 上表现为**一直拿不到任何检查**（连 `ci-fast` 都没有），日志里没有任何报错可供检索。

```yaml
    steps:
      - name: Run lighthouse
        env:
          LOCALAPPDATA: ${{ runner.temp }}\LocalAppData   # step 级，合法
          USERPROFILE: ${{ runner.temp }}
        run: ...
```

同一类坑的另一半已写在 §一：`job` 上下文（`job.services.*`）同样不能出现在 job 级 `env`，要写进首个 step 的 `$GITHUB_ENV`。

**排查信号**：「PR 上一条检查都没有」时不要先怀疑队列，先看

```bash
gh run list --branch <branch> --limit 5      # 找 0 秒结束、conclusion=failure 的那条
gh run view <run_id> --log-failed | head -40
```

## 七、WSL 宿主：会话回收会连坐整机 runner

**症状**：某台宿主上的 runner 隔十来分钟「集体」掉一次，且时间点规律——

- 同一个 job 失败在两种完全不同的位置：pnpm 作业 15–30 秒就死（`ERR_PNPM_READ_FROM_STORE Unexpected end of JSON input`），Rust 长作业跑到 14–16 分钟才死（`##[error]The runner has received a shutdown signal`）；
- `journalctl -u actions.runner.*` 里 8 个单元的 `Shutting down runner listener` / `Sending SIGINT` / `Exiting...` 全落在**同一秒**（不是逐个重启）；
- 4 分 41 秒后集体 `√ Connected to GitHub`——正好是单元 `TimeoutStopSec=5min` 走完 stop 的时间；
- 失败作业的 `runner_name` 全是同一台宿主，同网段的其它宿主全绿。

**根因**：跑 WSL 的宿主上，Windows 侧的计划任务用 `wsl.exe -u root` 开临时会话做保活/探活（`wsl -u root -e /bin/echo alive`、`wsl -u root -- bash -c "sleep 600"`）。这类会话一关，WSL 会把该宿主上的用户进程一并回收，而 runner 服务正跑在同一个用户（`tykj`）下——于是 8 个 Listener 同时收到 SIGTERM，systemd 按 `Restart=always` 拉回来，表现成「周期性整机重启」。

被连坐时 pnpm 正在写 store 索引，索引 JSON 被截断 → 之后每次安装都 `Unexpected end of JSON input`；这不是缓存坏了，是**被砍断的写**。`prune` 只是把截断的索引清走（1.5G → 44M 属正常），根因不修仍会复发。

**判别**（三条，先分清是「心跳式收割」还是业务失败）：

```bash
journalctl --since '<起点>' --no-pager | grep -c 'Shutting down runner listener'   # 8 的倍数且同秒 → 收割
journalctl -u <unit> --since '…' --until '…' | head -20                            # 看是不是 systemd[1] 在 stop
loginctl show-user <runner 用户> | grep Linger                                      # no 表示会话一断就回收
```

Windows 侧查周期性任务：

```powershell
Get-ScheduledTask | Where-Object { $_.Triggers.Repetition.Interval } |
  ForEach-Object { "$($_.TaskName) :: $($_.Triggers.Repetition.Interval)" }
Get-ScheduledTask | ForEach-Object { $i = $_ | Get-ScheduledTaskInfo; if ($i.LastRunTime) { "$($i.LastRunTime) $($_.TaskName)" } } |
  Sort-Object -Descending | Select-Object -First 10                                # 与停机时刻对齐
```

**修法**（`C:\Users\<运维账号>\` 下，改完重启一次保活任务即可生效）：

1. 保活会话必须**与 runner 同用户、且长驻**，不要用 root、不要设超时：

```bat
@echo off
"C:\Program Files\WSL\wsl.exe" -d Ubuntu -u tykj -- bash -c "exec tail -f /dev/null"
```

2. 探活脚本里的 `wsl.exe` 同样去掉 `-u root`，改成 runner 用户：

```powershell
$r = & "C:\Program Files\WSL\wsl.exe" -d Ubuntu -u tykj -e /bin/echo alive 2>$null
```

3. `sudo loginctl enable-linger <runner 用户>`，避免会话抖动带崩用户会话；
4. 清掉调试期残留的一次性计划任务（`wslcmd`、`wslfix7`、`ZzCleanIT*` 之类）——每一次 `wsl.exe` 调用都是一次收割风险；
5. 修完再 `pnpm store prune` 一次，让被截断的索引出局。

两份宿主机文件的现行版本在 `ops/runner/wsl-keepalive.cmd` 与 `ops/runner/wsl-watchdog.ps1`，部署即「拷到宿主、计划任务指向它」，改完按 `sha256sum` 与仓库对齐。

**排查信号**：同一 PR 的红灯在「十几秒」和「十几分钟」两个量级上跳，且 `runner_name` 集中在单台宿主时，先按本节查会话回收，不要先怀疑代码或 GitHub 缓存。

**进入方式**（该宿主 SSH 账号是过滤令牌，`System32\wsl.exe` 一律「拒绝访问」，只能用 Store 版）：

```bash
ssh -J topems-prod ws10 'cmd /c C:\WSL\wsh.bat' < script.sh   # wsh.bat: "C:\Program Files\WSL\wsl.exe" -d Ubuntu -- bash -s
```

**实测**：修前 `04:38:55 / 04:53:56 / 05:08:55 / 05:23:56 / 05:38:55` 每 15 分钟一次；修后连续 21 分钟 `Shutting down runner listener` 计数为 0，8 个 `Listening for Jobs` 未再重连，同分支的 `Rust Lint`、`Gate L`、`Migration Up-Down-Up`、`Security Scan`、`Frontend Gate` 由必红转绿。

### 保活的判据是「age>5min 的常驻会话」，不是 unit 活着（2026-12-27 ws04）

K61 修的是「用 root 开临时会话把 runner 连坐」；ws04 这次是**另一个方向**：宿主上根本没有
常驻客户端会话，只剩 distro 内部的 `wsl-keepalive.service`（`ExecStart=/bin/bash -c "sleep 999999"`，
`Restart=always`，`enabled`），加上 `wsl-keepalive-ensure.timer` 每分钟把它拉回来。
这套链挡不住回收——`sleep` 是 distro **内部**的进程，不占 WSL 客户端会话；回收时它和 9 个
runner 一起被带走，下一个 `wsl.exe` 进来时它又活了。**看起来一切 active，实际每 1–7 分钟死一次。**

两个容易误判的点：

- **从 Windows 侧完全看不出来**：WSL 共用一个 utility VM，回收 distro 不重启 VM，所以
  `wsl -l -v` 一直 `Running`、`uptime -s` 一直是几天前。只有进 distro 读 `journalctl` 才看得到关机序列
  （`session closed for user …` → `System is powering down.` → `Stopped target multi-user.target` →
  `Stopping actions.runner.…` → `Sending SIGKILL to runner listener`）。
- **看 `who` 也没用**：探活脚本自己那条 ssh 就是一条新会话，`who` 恒非空。ws04 修前在
  10 分钟里被回收 8 次，而任何一次 `ssh … wsl.exe … echo` 探活都会返回「有会话」。

判据换成「distro 内存在 age > 300s 的 `tail -f /dev/null`」（同网段对照：ws10 挂了 173222s、uptime 2 天、0 次回收）：

```bash
ops/runner/wsl-session-hold.sh --check --host ws04
ops/runner/wsl-session-hold.sh --check --audit ws01,ws03:Ubuntu-26.04,ws04,ws06,ws07:Ubuntu-26.04,ws08,ws09,ws10
```

`--audit` 任一宿主缺常驻会话即退出 1（全池都「探不动」时退出 69，与「缺会话」分开）并逐条列出。
已挂成巡检单元 `com.topems.wsl-session-hold-audit`（xingzhai，1800s，包装脚本 `scripts/ci/patrol-wsl-hold.sh`，
RED/ERROR 落 `~/Library/Logs/topems/patrol/wsl-hold-last-{red,error}.log`，只在状态变化时弹通知；
口径（宿主池、产物目录）由 plist 的 `EnvironmentVariables` 注入，脚本内只留同值兜底），避免「新机器漏装」再靠 flapping 发现。
产物写在仓库外：巡检每 30 分钟追加日志，落在克隆目录里会让宿主仓库常驻未跟踪文件，
`git status` 脏会干扰发布与体检脚本；`patrol-migration-drift` 那条属历史形态，暂不动。
退出码约定：`0` 有常驻会话 / `1` 缺常驻会话（`--audit` 任一缺即 1）/ `64` 参数错误 /
`69` 宿主不可达或 distro/用户不存在——直接可当巡检查询用，不需要再解析输出文本。
混合情形单独说一句：**一台缺会话 + 一台不可达**退出 `1`（不是 69），「不可达」只体现在逐行输出里；
`69` 只在「全池都探不动」时出现，对应包装脚本 `patrol-wsl-hold.sh` 的 ERROR 态。
2026-12-27 实测：ws04/ws10 退出 0，ws03 退出 1——ws03 的发行版叫 `Ubuntu-26.04`，默认 `Ubuntu` 探不到，
所以 spec 支持 `host[:distro[:user]]`。

**跨机托管是标准形态**：通用脚本 `ops/runner/wsl-session-hold.sh`（密钥认证，loop 里断线 15s 重连）
+ `ops/runner/wsl-session-hold@.service`（Linux 对端）/ `ops/runner/com.topems.wsl-session-hold.plist`
（macOS 对端）。它和 `ops/runner/wsl-keepalive.cmd` 是两种等效形态：`.cmd` 靠宿主自己的登录态计划任务
挂会话，跨机托管靠对端 launchd/systemd，宿主重启、无人登录也能立刻挂回去——ws07 由 ws04 保活
（`ops/runner/ws07-keepalive.sh`，口令认证的一次性实现）本来就是这种形态，本脚本是它的通用化版本
（**该一次性实现已于 2026-12-28 15:55 在 ws04 侧退役**：ws07 已能免登录自锚，跨机保活只会制造第二条锚点，见 §七收尾小节）。
**两种形态任选其一，不要两台对端互保**；保活端必须放在稳定的对端，放在被保活的那台自己身上等于没装。

已经试错过的死路（别再走）：

1. **Windows 计划任务以 `SYSTEM` 跑 `wsl.exe … tail -f /dev/null`**：注册后立刻 `LastTaskResult=0xFFFFFFFF`，
   任务显示 `Ready` 但从未挂住会话（WSL 不能在 Session 0 起 distro）。
2. **指望 `wsl-keepalive.service` + `wsl-keepalive-ensure.timer`**：见本节开头，与回收同生共死。
3. **`sshpass` 口令认证**：ws07 那份依赖 `/etc/topems/ssh-pw` 且用 `PreferredAuthentications=password`，
   密钥没铺到的宿主直接 `Permission denied`；新部署一律走密钥。

**与 `runner-health.sh` 的边界**：回收到来时单元是被 systemd 正常 stop 的（`Deactivated successfully`），
`runner-health.sh` 只对 `is-active` 为假的单元动手，按设计不会介入——这条链路只能靠保活预防。

### 宿主侧副本会静默漂移：仓库里是对的，机器上跑的是旧版

2026-12-14 又撞了一次同一类故障，但这次不是文档写错：**仓库里的 `wsl-watchdog.ps1` 早就改成 `-u tykj`，ws03 上跑的却是一份手写旧版**，正文写死

```powershell
$ps = & $wsl -d Ubuntu-26.04 -u root -- ps -eo user,args
```

于是每 10 分钟一次 root 会话 → 每次退出收割一次 distro。当天 22:46 一次收割直接带走 ws03 上正在跑的 `Rust Lint`、`Gate ST` 两条作业（日志只有 `The runner has received a shutdown signal`）；ws07 更彻底，仓库里根本没有保活任务，只剩两个 `topems-wsl-boot*` 用 `-u root --exec /bin/true` 探活，`Migration Up-Down-Up`、`DB integration tests` 的红都落在这类时刻。**判据不是看仓库文件，是看宿主上实际跑的那份**：

```powershell
Get-ScheduledTask | ForEach-Object { $n = $_.TaskName; $_.Actions |
  ForEach-Object { $c = "$($_.Execute) $($_.Arguments)"; if ($c -match 'wsl' -and $c -match '-u\s+root') { "$n :: $c" } } }
```

一次问全用 `ops/runner/wsl-fleet-audit.ps1`：审计计划任务、宿主脚本正文、保活/看门狗任务、distro 内的保活会话，退 `1` 表示有问题。

审计脚本现在是 6 项，判据都在实测里踩过：

| # | 检查 | 踩过的形态 |
| --- | --- | --- |
| 1 | 计划任务里没有 `wsl.exe -u root`（已 Disabled 的放行） | ws03/ws07 的 `topems-wsl-boot*` 引导任务 |
| 2 | 宿主脚本正文（剥掉 `#`、`rem`、`<# #>` 注释后）没有 `-u root` | ws07 `C:\Temp\wsl-preflight.ps1` 用 `wsl -u root -e bash -c` 查 systemctl/pgrep |
| 3 | 保活任务存在、状态正常、**distro 参数与实际 distro 一致**、**不以 SYSTEM 运行** | 见下两小节 |
| 4 | 看门狗任务存在 | ws07 原本完全没有 |
| 5 | distro 内有 runner 用户的 `tail -f /dev/null` | 保活任务"在跑"但没有会话 = 没起作用 |
| 6 | Windows 侧没有 `Runner.Listener` 进程/服务 | 见「Windows 监听器接走 Linux 作业」 |

#### 保活任务的两个静默失败（2026-12-18 补齐）

`ops/runner/wsl-keepalive.cmd` 的 distro 走环境变量、默认 `Ubuntu`：

- **distro 名不对**：ws03/ws07 的 distro 是 `Ubuntu-26.04`，任务里没传 `RUNNER_WSL_DISTRO`，
  `wsl.exe -d Ubuntu` 直接失败 → 任务秒退成 `Ready`、`Last Result = -1`。
  看着"任务在"，实际一次都没起来，保活在纸面上。修法：
  `/tr "cmd /c set RUNNER_WSL_DISTRO=Ubuntu-26.04 && set RUNNER_WSL_USER=tykj && C:\Temp\wsl-keepalive.cmd"`。
- **以 SYSTEM 运行**：`/ru SYSTEM` 建的保活任务起不来 WSL（SYSTEM 账户没有 WSL 会话上下文），
  同样秒退成 `Ready`。必须用登录用户：`/ru admin /rp <口令> /sc onlogon /rl HIGHEST`。

判据一句话：**`schtasks /query /tn <任务> /fo list /v` 里 `Last Result` 为 `267009`（正在运行）**；
退出码 `0` 为正常退出，`-1` / `0xFFFFFFFF` / 非 0 就是没起来。保活是长驻任务，`Ready`（已退出）本身也属异常。
审计脚本 `wsl-fleet-audit.ps1` 第 3 项已用 `Get-ScheduledTaskInfo` 的 `LastTaskResult` 一并判定，不只看 State。

#### Windows 监听器接走 Linux 作业

job `152334057493`（2026-12-15）的 `OpenAPI Contract Gate（W6-C）`，
`runs-on: [self-hosted, Linux, X64, topems-ci, lane-2]`，实际落在名为 `topems-win-02` 的 Windows 监听器上，
`Run route annotation path gate` 卡住 45 分钟被取消 → PR 上呈现为"门禁随机红、换分支不消失"。
Windows 上没有 `python3`/`cargo` 的语义，任何 Linux 步骤都会挂到 timeout。
作业只应在 WSL 内跑，Windows 侧留任何 `Runner.Listener.exe` 都是隐患（审计第 6 项就查这个）。
2026-12-18 复核：ws03/ws07/ws09/ws10 的 Windows 侧均无监听器进程/服务，该 runner 已不在池内。

#### 下发运维脚本时的小坑：UTF-8 双 BOM

用 `base64` 拼装下发 `.ps1` 时，若源文件本身带 BOM、又用 `utf-8-sig` 写回，会得到 **两个 BOM**。
Windows PowerShell 5.1 解析这种文件时在 `param(...)` 段连报 4 条 `InvalidLeftHandSide`（L14–L17），
看起来像语法写错了，实际是 BOM 重复。下发后先校验：

```powershell
[System.Management.Automation.Language.Parser]::ParseFile('C:\Temp\x.ps1',[ref]$null,[ref]$e); $e.Count
```

另外 `certutil -decode` 在输出文件已存在时会**静默跳过**（不报错），必须带 `-f`，
否则你以为传了新版本，实际解析的还是旧的（这一条今天骗过一次哈希比对）。


```bash
# 经 prod 中转下发到宿主（Windows 侧）
scp ops/runner/wsl-fleet-audit.ps1 topems-prod:/tmp/
ssh topems-prod 'bash /tmp/ws07win.sh "$(cat /tmp/wsl-fleet-audit.ps1)"'
```

**修法**：把仓库版正文原样落盘（`wsl-watchdog.ps1` + `wsl-keepalive.cmd`），旧路径留一行 shim 指向仓库版，避免下次又各写各的；root 探活任务能改就改 `-u tykj`，改不动（无提权）就 `/disable` —— 保活任务本身就是 `-u tykj` 长驻，不需要额外的 root 探活。ws07 实测：置两个 `root` 引导任务为 Disabled、注册 `-u tykj` 保活与 10 分钟看门狗后，`journalctl | grep -c 'Shutting down runner listener'` 由周期性 8 连退到 0（uptime 6h56m 未再重启）。

#### 无客户端 → `/init` 软关机：keepalive 必须落「会话 0 + S4U + 每分钟自愈」（2026-12-28 定稿）

2026-12-28 上午 ws10 出现 14 条 lane 在同一秒集体掉线，journal 里连续出现
`systemd-logind: The system will power off now!`，而 `uptime -s` 仍是当天 09:34:46 ——
**kernel 没重启，是 distro 被 `/init` 软重启**。判据是「最后一条 `will power off` 时间」+ `uptime -s` 不变。
触发条件是这一台没有任何 Windows 侧 `wsl.exe` 客户端：windows 侧任务一旦退成 `Ready`，20 秒级后就会被关机。

三条候选路径都实测过：

| 做法 | 结果 |
| --- | --- |
| distro 内 `systemctl mask poweroff.target` | **无效**。mask 成功（`LoadState=masked`、链接指向 `/dev/null`），10:55–10:58 仍连发三次 `will power off`；`/init` 的 `PowerOffWithFlags` 不看 mask |
| distro 内 systemd 单元经 interop 反向拉 `wsl.exe`（即 `wsl-keepalive-ensure.*` 那套思路） | **无效**。单元确实起来了（`Main PID` 是 `wsl.exe`，distro 内有 `tail -f /dev/null`），掐掉 Windows 侧客户端后照样掉到 0/14；interop 起的进程不算客户端会话 |
| 任务主体改 **S4U**（`TASK_LOGON=2`）+ Boot/Logon 触发器各带 `Repetition=PT1M` | **采用**。锚点落 `SessionId=0`，与谁登录无关 |

`TASK_LOGON` 枚举必须记准，写错会得到 `0x80070057` / `0x80041318`，很容易误判成「宿主不支持 S4U」：

```
1=PASSWORD   2=S4U   3=INTERACTIVE_TOKEN   4=GROUP(需 GroupId)
5=SERVICE_ACCOUNT(只认 SYSTEM/LOCAL SERVICE/NETWORK SERVICE)   6=INTERACTIVE_TOKEN_OR_PASSWORD
```

注册只走 COM（`ScheduledTasks` 模块经 ssh 写任务稳定 `0x80004005`）：
`(New-Object -ComObject Schedule.Service).Connect()` → `GetFolder('\')` →
`RegisterTaskDefinition($name,$def,6,$user,$null,2)`（第三参数 6 = CREATE_OR_UPDATE）。
仓库脚本：`ops/runner/wsl-keepalive-s4u.ps1`（注册/改主体）、`ops/runner/wsl-keepalive-verify.ps1`（体检）。
动作固定走 `C:\Temp\wsl-keepalive.cmd`，发行版名经 `RUNNER_WSL_DISTRO` 传入：

```
cmd.exe /c set "RUNNER_WSL_DISTRO=Ubuntu-26.04" && C:\Temp\wsl-keepalive.cmd
```

全池落地状态（2026-12-28 15:30 复核，`total=49 online=49`；8 台 keepalive 任务已全为 S4U，无例外）：

| 宿主 | IP | 发行版 | keepalive 任务 | logon / 触发器 / 重复 | 会话 0 客户端 |
| --- | --- | --- | --- | --- | --- |
| ws01 | .10 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-S4U` | 2 / 2 / PT1M×2 | 1 |
| ws03 | .8 | `Ubuntu-26.04` | `TOPEMS-WSL-KeepAlive-S4U` | 2 / 2 / PT1M×2 | 1 |
| ws04 | .6 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-S4U` | 2 / 2 / PT1M×2 | 7 |
| ws06 | .5 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-S4U` | 2 / 2 / PT1M×2 | 1 |
| ws07 | .9 | `Ubuntu-26.04` | `TOPEMS-WSL-KeepAlive-S4U`（2026-12-28 15:28 注册；legacy `TOPEMS-WSL-KeepAlive` 与 `-Watchdog` 均已 Disabled） | 2 / 2 / PT1M×2 | 1 |
| ws08 | .11 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-S4U` | 2 / 2 / PT1M×2 | 1 |
| ws09 | .3 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-User`（同参数） | 2 / 2 / PT1M×2 | 2 |
| ws10 | .4 | `Ubuntu` | `TOPEMS-WSL-KeepAlive-User`（同参数） | 2 / 3 / PT1M×3 | 2 |

三点必须同时核：① 任务主体 `LogonType=2`；② `Repetition` 非空；③ `Get-CimInstance Win32_Process` 里有
`wsl.exe` 的 `SessionId=0`。另外每台 `vmmem` 只应有 1 个 —— 新增客户端若拉起第二台 VM，说明发行版实例被分裂了。

#### 2026-12-28 15:28 收口：ws07 已换成 S4U，全池 8/8 无例外

**原来卡在哪**：`RegisterTaskDefinition` 的 `0x80070005` 不是"策略/加固代理"，而是**调用者令牌里没有 `SeTcbPrivilege`**——
S4U（`LogonType=2`）注册要求这条权限，而管理员令牌默认不含（提权上下文里 `whoami /priv` 整张表都没有它，SYSTEM 才有）。

**两条走不通的绕路（都实测过，别再试）**：

- 借 `SYSTEM` 主体任务当载体（宿主上确有 `\RunnerMonitor-Collect`，`UserId=S-1-5-18`）：
  提权上下文里 `schtasks /change /tr` 回 **rc=0 但动作不变**（`query /xml` 读回还是原 `collect.ps1`），
  是"成功码 + 零变更"的静默无操作；过滤令牌执行同一命令直接 `拒绝访问`（rc=5）。
- 注册一个新的 `SYSTEM` 任务：与"新建任务"同一道闸。

**实际做法**：在 ws07 控制台过一次 UAC 跑 `C:\Temp\ws07-s4u-register.cmd`（`.cmd` 自拉提权、`.ps1` 走 Task Scheduler COM 对象模型，
主路径不写 XML；回退路径用 UTF-16 XML —— `schtasks /xml` 用 UTF-8 声明会报 `(1,40) 无法切换编码`）。
结果 `C:\Temp\ws07-s4u-result.txt`：`A REGISTER OK / logon=2 runlevel=1 triggers=2 rep=PT1M,PT1M / RESULT=PASS`。

**注册后核对**（`Get-ScheduledTask`，与语言无关）：`LogonType=S4U`、`UserId=admin`、`RunLevel=Highest`、
`BootTrigger`+`LogonTrigger` 各 `Repetition.Interval=PT1M`、`MultipleInstances=IgnoreNew`、`ExecutionTimeLimit=PT0S`。

**功能验证（不靠口令）**：`taskkill /f /im wsl.exe` 先清空客户端（`wsl.exe` 计数归 0），只 `schtasks /run /tn TOPEMS-WSL-KeepAlive-S4U`，
25 秒内 2 个 `wsl.exe` 回来、**`SessionId=0`**、`vmmem=1`、任务 `Running` 并常驻 —— 说明锚点确实由 S4U 拉起，与登录状态无关。

**善后**：旧的密码登录任务 `TOPEMS-WSL-KeepAlive`（`LogonType=Password`、把 admin 口令存在 LSA）已 `/disable`，留作回滚。

#### 2026-12-28 15:55 收尾：ws07 收敛为「单锚点、单来源」

S4U 注册后该机一度仍是 **2 个会话 0 锚点**，两条锚点来源分别是计划任务派生、以及 ssh 会话派生的残留。
逐条溯源后各自处置，最终只剩 S4U 任务一个来源：

- **跨机保活退役**：第二来源是 ws04 上的 `ws07-keepalive.service`（`/usr/local/bin/ws07-keepalive.sh`，`Restart=always`，
  靠 ssh + 口令登录在 ws07 上挂 `wsl ... tail -f /dev/null`）——就是上文「ws07 由 ws04 保活」那套一次性实现。
  ws07 自己已能免登录自锚，它只会制造第二条锚点，故在 ws04 侧 `systemctl disable --now ws07-keepalive.service`
  （`inactive`/`disabled`，`multi-user.target.wants` 软链已移除；unit 与脚本留档，回滚一条 `enable --now`）。
  ws04 本机的 `wsl-keepalive.service` 与它无关，未动。
- **看门狗卡死**：`TOPEMS-WSL-KeepAlive-Watchdog`（Interactive、`PT2M`）自 **09:45:05 之后日志不再增长**。
  真因不是它被禁，而是它在 09:45 走进了 `C:\Temp\wsl-keepalive.cmd` 的一次性钩子分支（`powershell -File C:\Temp\ps1\ws07_set_wd2m.ps1`），
  自身探活 `wsl.exe -d Ubuntu-26.04 -u tykj -e /bin/echo alive` 随即无限阻塞，实例一直 `Running`，
  `IgnoreNew` 就把之后每次触发全挡掉 —— **「日志停摆」有时是实例卡在子进程里，不是任务被停**。
  `schtasks /end` 对它无效（仍报「无法终止运行中的任务或其子进程」），处置是 `Stop-Process` 清掉漏出的探针子进程后
  `schtasks /change /disable`。S4U 已覆盖它原本的职能（探活 + 补锚），该任务不再需要，留 Disabled 作回滚。
- **收尾后现场**（15:56—16:05 复核）：`wsl.exe` 计数 **1**、`SessionId=0`、父进程是 `cmd.exe /c set "RUNNER_WSL_DISTRO=Ubuntu-26.04" && C:\Temp\wsl-keepalive.cmd`
  （即计划任务派生，`Schedule` 服务链），`vmmem=1`，`TOPEMS-WSL-KeepAlive-S4U` 可 `/run` 拉起并常驻，池内 `total=49 online=49`。

**一条已知限制（别再据此判「任务坏了」）**：锚点被清空后，`Repetition.Interval=PT1M` 在本机实测**并不保证每分钟重挂**——
15:59:59 起过一次（被 `IgnoreNew` 挡掉记 `last=`），之后 5 分钟未再触发，`schtasks /query` 里 `Repetition` 只有 `Interval`、没有 `Duration`。
锚点缺位时最可靠的兜底是下一次 boot/logon 触发（`StartWhenAvailable=True` 会补跑）。
这也是把防关机主责改判给 `vmIdleTimeout=-1` 的直接理由：锚点只是「lane 起停加速器」，它短暂缺位不影响 VM 存活与 lane 在线。
若要它真正常驻自愈，正确做法是给 `Repetition` 显式补 `Duration`（或加一条日级 `TimeTrigger` 携带重复），属宿主侧改动、需再走一次控制台 UAC，尚未做。

**钩子时序（留给下次）**：`C:\Temp\wsl-keepalive.cmd` 是"先跑钩子、再判锚点"。锚点在跑时任务秒退（Ready），
此时 `/run` 能触发钩子；锚点不在时 `wsl ... tail -f /dev/null` 常驻（Running），`IgnoreNew` 下 `/run` 无效、`/end` 报
「无法终止运行中的任务或其子进程」。要在这种宿主上反复拿提权执行，先 `taskkill /f /im wsl.exe` 再 `/run`，用完复原现场。


**`wsl-keepalive-ensure.service/.timer` 一并作废**：它 `ExecStart` 里 `systemctl start wsl-keepalive.service`，
而池内从来没有这个 unit，属于悬空设计；上面第二条实测也证明即使补上该 unit 也不成立。已从仓库与
`systemd-manifest.tsv` 摘除，不要再部署。

#### 2026-12-28 二次收口：防关机主责是 `vmIdleTimeout`，锚点降级为「加速器」

**结论反转（对本文前半段的重要修正）**：`/init` 的软关机不是「无客户端即无条件触发」，而是走 WSL 的空闲判定；
`.wslconfig` 里 `vmIdleTimeout` 生效时**不会**关。

实测证据（ws07，`vmIdleTimeout=2147483647`，VM 自 12-25 起未重启）：

- `wsl.exe --terminate Ubuntu-26.04` → `rc=0`，但发行版**没关**：`uptime_s` 263004→263067 连续递增、
  4 条 lane 仍 active、`tasklist` 里 `wsl.exe` 已归零（客户端被杀、实例还在）；
- 只有 `wsl.exe --shutdown` 才真正停 VM，之后由提权任务重新拉起（`uptime -s` 变 12:55:22，4 条 lane 3 分钟内回齐）。

**所以：**

1. 防关机主责 = `vmIdleTimeout=-1`；锚点计划任务降为「lane 起停更快 + 发行版常驻」的**加速器/兜底**，不再是唯一防线；
2. 改这条参数**必须重启 VM 才生效**（`wsl --shutdown` 后由锚点任务拉起）。改完不重启就测「有没有用」，
   会得出「设了也没用」的错误结论——本文早前那句「实测不能阻止」就是这个坑；
3. 复核**别用 `findstr`**（会把注释行一起匹配，误判成「没设」），用
   `powershell -c "(Select-String -Path C:\Users\admin\.wslconfig -Pattern '^\s*vmIdleTimeout').Line"`。

全池口径（2026-12-28 统一为 `-1`，8/8）：

| 宿主 | vmIdleTimeout |
| --- | --- |
| ws01 / ws03 / ws06 / ws08 / ws09 / ws10 | `-1` |
| ws04 / ws07 | 原 `2147483647` → 已改 `-1` |

ws04 / ws07 改前备份在各自 `C:\Windows\Temp\scdist3\wslconfig-<host>-20261228.bak`；
写回用 UTF-8 **无 BOM**（`.wslconfig` 带 BOM 会解析失败）。`2147483647 → -1` 语义等价，无需重启 VM 即对齐。

**顺带修正 lane 总数口径**：池内实数 **49** 条，不是 47——ws01=2 / ws03=8 / ws04=9 / ws06=4 / ws07=4 / ws08=2 / ws09=6 / ws10=14，
`GET /repos/paulwy/TOPEMS/actions/runners` 复核 `total=49 online=49`。

#### lane 重启限：`5 次/600s` 撑不住一次整机抖动，改成 `50 次/600s`

同一次软关机把 14 条 lane 同时打挂后，部分单元进入 `start-limit-hit` 并永久停在 `failed`
（日志 `Start request repeated too quickly.` / `Failed with result 'start-limit-hit'.`），表现成「某几条 lane 突然消失」。
根因是 drop-in 冲突：`override.conf` 写 `StartLimitIntervalSec=0`（不限次），但 `restart.conf` 写
`StartLimitIntervalSec=600 / StartLimitBurst=5`，按文件名字典序 `o` 先于 `r`，**`restart.conf` 生效**。

落法：每条 lane 的 drop-in 目录加 `zzz-restart-limit.conf`（字典序在 `restart.conf` 之后，last-wins），
内容 `StartLimitIntervalSec=600` + `StartLimitBurst=50`，再 `systemctl daemon-reload`。
保留 50 次而不是 0：崩溃环仍能被 systemd 拦住留痕。脚本 `ops/runner/lane-restart-limit.sh`（只改当前宿主，
支持 `--dry-run`，退出码按「无 failed」判）。8 台落地后 47 个单元全部 `active`、
`systemctl --failed` 为 0；ws01 本来 `burst=0`（它没有 `restart.conf`），跳过未动。


## 八、sccache 的两个自建宿主坑：拉不到 tarball、服务端环境漂移

自建宿主没有 GitHub 出口，而 **sccache 有两处依赖运行时环境**，两处都会把 Rust 作业压成 `exit code 101`，且换台机器就绿，极易误判成代码或工具链问题。

**坑 A｜`mozilla-actions/sccache-action` 每次都去 releases 拉 tarball。** 宿主上 `/usr/local/bin/sccache` 明明已经 0.21.0，action 仍从 `github.com/mozilla/sccache/releases` 下载，在无出口网段上重试 26 分钟后以

```
try to setup sccache version: v0.21.0
socket hang up
connect ETIMEDOUT 140.82.113.4:443
##[error]connect ETIMEDOUT 140.82.113.4:443
```

收场（job 151560964116 实证）。**修法**：`setup-rust` 里把 action 限定在 `runner.environment != 'self-hosted'`，自建宿主改走「存在性 + 版本校验」，缺了就红在一行明确的提示上，而不是红在 26 分钟后的网络超时。

**坑 B｜sccache 服务端是常驻进程，`SCCACHE_DIR` 固定在启动它的那个 job 的环境里。** 早先某个 job 用 `/opt/gh/sccache`（root 属主）拉起服务端后，同机后续所有 job 都连这个旧服务端，编译 C/汇编依赖时：

```
cargo:warning=sccache: error: failed to create directory `/opt/gh/sccache/preprocessor`: Permission denied (os error 13)
exit status: 254  →  cargo exit 101
```

换台机器立刻绿（job 151582428746 落在 `topems-ws07-02`）。**修法两层**：

1. 宿主侧一次性：`sccache --stop-server` 让服务端按当前环境重建，`chown` 掉历史遗留目录；
2. `setup-rust` 加「服务端守卫」：读 `/proc/<pid>/environ` 里现役服务端的 `SCCACHE_DIR`，与本次 job 想要的不一致才 `--stop-server`。**只在漂移时重启**，避免打断同机并发 lane 正在进行的编译。

**判据**（两条同时出现即可定性，不必翻全量日志）：

```bash
gh api repos/paulwy/TOPEMS/actions/jobs/<job>/logs | grep -E "sccache-action|preprocessor|exit code 101"
```

- 有 `ETIMEDOUT 140.82.113.4:443` 且时间戳离 job 结束约 26 分钟 → 坑 A；
- 有 `failed to create directory .*preprocessor.* Permission denied` → 坑 B。

**排查顺手要看的**：`pgrep -u $(id -u) -x sccache` 拿到 PID 后，`tr '\0' '\n' < /proc/<pid>/environ | grep SCCACHE_DIR` 看现役服务端到底在用哪个目录 —— 这一条比任何日志都直接。

**坑 C｜`sccache-guard.sh` 的覆盖盲区：`_tool` 副本还在用原始二进制。** guard 的职责是给宿主上每个 sccache 入口包一层（钉 `SCCACHE_DIR` + 吞 `--stop-server`），漏掉一个入口就等于没做。2026-12-24 实测三个漏点：

| 漏点 | 后果 | 实测样本 |
| --- | --- | --- |
| glob 只写 `/opt/gh/runner-*/_work-*`，漏掉 `_work`（无序号） | WS03 四个 lane 的 `_tool/sccache` 保持 23242944B 原始二进制 | WS03 4/4 未包裹 |
| glob 只扫 `/opt/gh`，漏掉 `/home/<user>/actions-runner-*` | WS04/WS06/WS08 的 `_tool` 副本未包裹 | WS06 `_tool` = 23242944B |
| 「已归位」判据只看 `SCCACHE_DIR=…` 一行 | 宿主机手写的旧 wrapper（374B，还带 `SCCACHE_CACHE_SIZE=20G`）被当成已完成，`--stop-server` 永远没人挡 | WS04 五个 lane 全中 |

现役 glob 用 `_work*`（同时匹配 `_work` 与 `_work-1`）+ 两个根，判据改成三条同时成立：「目录对」「上限对（`SCCACHE_CACHE_SIZE=$CACHE_SIZE`）」「已含 `--stop-server`」。另外加了自调用保护：`_tool` 里的入口若已是脚本而旁边没有 `sccache.real`，不再 `mv`（否则新 wrapper exec 旧 wrapper、旧 wrapper 再 exec 自己，死循环）。

**坑 C 的临床表现不是报错，是「静默挂住」**：job 159201369344（`Rust Tests`，`topems-ws06-01`，2026-12-24T05:04Z）在 `Build tests with nextest` 里 05:21–05:31 正常逐个编译 svc crate，编到 `topems-server` 之后 **42 分钟零输出**，最后撞 step 级 `timeout-minutes: 60`，报 `The action 'Build tests with nextest' has timed out after 60 minutes.`，收尾时残留 8 对 rustc+sccache 孤儿进程。同一时间该宿主只有 2 条 lane、内存 58G 富余、无 OOM、盘速 963MB/s —— 不是资源不足，是共用 server 被别的入口停掉后，在编请求挂在已失效的连接上。**看到「超时」先查 guard 覆盖，别急着加预算。**

**缓存目录口径**：不搞一次性迁移。默认 `/opt/gh/sccache`；哪台宿主的热缓存本来就在 `~/.cache/sccache`（WS03/WS04/WS06/WS08，31–51G），就在 `/etc/topems/sccache-guard.env` 里写 `SCCACHE_GUARD_DIR=/home/tykj/.cache/sccache` 沿用，靠 `sccache-guard.service` 的 `EnvironmentFile=-/etc/topems/sccache-guard.env` 生效。迁移目录等于把 50G 热缓存作废、给所有 Rust job 换成冷编译，收益为零。

**坑 C 补记（2026-12-25，判据只看目录仍不够）**：`--check` 报「未归位入口 0/N」不等于口径已落地。宿主上早就有 `SCCACHE_CACHE_SIZE=50G`（WS07/WS09/WS10，目录实测 33–51G）、`20G`（WS04 的 374B 旧 wrapper）的 wrapper，目录与 `--stop-server` 两项都满足，于是被判「已归位」永不重写；改 `/etc/topems/sccache-guard.env` 的 `SCCACHE_GUARD_SIZE=30G` 之后上限纹丝不动。判据补第三项断言（`SCCACHE_CACHE_SIZE=$CACHE_SIZE`）后 8 台一次性收敛到 `export SCCACHE_CACHE_SIZE=30G`。**上限和目录一样是口径，必须一起断言**；`--check` 的「未归位入口」也要按三项算，否则会给出假绿。

**上限口径（2026-12-28，owner 拍板「只升不降」）**：`SCCACHE_GUARD_SIZE` 默认值由 50G 抬到 **80G**，任何宿主都不许因此变小；单机仍可在 `/etc/topems/sccache-guard.env` 覆盖，降值需 owner 单独拍板。抬之前逐台量过缓存目录所在盘余量（WS03 803G、WS06 855G、WS08 847G、WS01 866G、WS10 664G、WS09 164G、WS07 125G），80G 在最小的一台（WS07，`/opt/gh`）仍留约 95G，故不按机型分档、统一 80G。上限是口径，改它必须同一个 PR 回填 `systemd-manifest.tsv` 里 `sccache-guard.sh` 的期望 sha，改脚本不改清单会让 timer 重写 8 台的壳、drift 全红。**已经在跑的 server 继续用旧上限**，等它空闲退出、客户端按需自举时才读到 80G —— 不为让新值立刻生效去杀 server（会打断在编编译）。

**部署面（2026-12-25 收口）**：8 台宿主（WS01/WS03/WS04/WS06/WS07/WS08/WS09/WS10，47 条 lane）全部 `wrapper` 含 `SCCACHE_DIR` + `SCCACHE_CACHE_SIZE=30G` + 过滤 `--stop-server`、`sccache-guard.timer=active`、`_tool` 副本 100% 已包裹。WS01 原先「在覆盖外」是因为 `wsl.exe` 需要交互桌面会话，2026-12-25 改用 SSH 私钥通路（`ssh -i` 进宿主再走 WSL）后已覆盖，`_tool` 1/1。缓存目录仍按宿主现状二分（`~/.cache/sccache`：WS01/WS03/WS04/WS06/WS08；`/opt/gh/sccache`：WS07/WS09/WS10），不迁移、靠 sccache 自身 LRU 从旧水位收缩到 30G。

**坑 D｜guard 自己每分钟重写 wrapper，把 `exec sccache` 打成 `Text file busy`。** 这是 v4（只补盲区）自带的回归，2026-12-24 当晚被新加的 `Diagnose on failure` 步骤当场抓到：

```
error: could not compile `topems-hrm` (test "payroll_calculate_db_tests")
Caused by: could not execute process `sccache .../rustc ...` (never executed)
Caused by: Text file busy (os error 26)
```

- 现场：job `159528595936`（`Rust Tests`，`topems-ws07-02`，2026-12-24T15:15Z）。这次**不是超时**，是硬失败；同一份诊断里 `sccache server = 没有在跑的 sccache server`，而 `stat /usr/local/bin/sccache` 的 mtime 是「刚刚」——每分钟变一次。
- 根因：v4 的 `mk_wrapper` 对 `/usr/local/bin/sccache` 这一段是**无条件**调用（`_tool` 副本那段有幂等判据，这段漏了），而落盘用的是 `> "$1"` 原地截断重写。timer 每 60 秒跑一次，于是每分钟都有一小段「文件正在被写」的窗口，cargo 恰好在这一瞬 `exec sccache` 就吃到 `ETXTBSY`。宿主机上最稳的入口，被 guard 自己变成了最脆的一环。
- 修法（v5）：① 给 `/usr/local/bin` 段补上同一套幂等判据（目录对**且**含 `--stop-server` 才跳过）；② 落盘改「同目录临时文件 + `chmod +x` + `mv -f`」，rename 是原子替换，`exec` 要么看到旧 inode、要么看到新 inode，不存在半写窗口；③ 脚本自己读 `/etc/topems/sccache-guard.env`，避免「人手工 `bash sccache-guard.sh`」与 timer 口径不一致把 wrapper 在 `/opt` 与 `~/.cache` 之间来回翻。
- 判别口诀：**`stat -c %y /usr/local/bin/sccache` 每分钟都在变 = 坑 D**；正常应长期不变。验收要看「跨一个 timer 周期 mtime 完全不变」，而不是「看文件内容对不对」。
- 与坑 C 的关系：坑 C 是「有入口没包住，`--stop-server` 保留真语义」→ 表现为静默挂住/60 分钟超时；坑 D 是「包得过头，每分钟重写」→ 表现为瞬时 `ETXTBSY` 硬失败。两者都指向同一句：**`sccache` 的宿主侧入口既不能漏，也不能抖动。**

**坑 E｜长跑作业的真实瓶颈是 per-lane `CPUQuota`，不是核数。** 2026-12-24 逐台实测（`systemctl show 'actions.runner.*.service' -p CPUQuotaPerSecUSec`）：

| 宿主 | `/proc/cpuinfo` 核数 | runner unit 实测 CPUQuota |
| --- | --- | --- |
| WS09 | 24 | `4s`（=400%，4 核） |
| WS07 | 24 | `5s` / `6.5s` |
| WS10 | 24 | `1.5s` / `3s` |

也就是说 lane 看到的是 24 核，实际被 cgroup 掐到 1.5–6.5 核。同一份 Diagnose 里 `nproc` 也比 `/proc/cpuinfo` 小（WSL 内的 quota 感知），别把它当机型差异。

后果：`Rust Tests` 的 `Build tests with nextest` 在 4 核 lane 上要把整仓 29 个 crate 的**测试目标**从头编一遍，45 分钟才编完 lib、测试目标编不完，撞 60 分钟 step 上限（job `159606542446` / `topems-ws09-03`，同轮 sccache `cache errors 0`、`cache timeouts 0`——不再是坑 C/D）。同一宿主上 Rust Lint 也要 30+ 分钟（ws10-13 那次 75 分钟直接被 job 上限 kill）。

对应两条处置，口径都是「别加预算」：

1. **ci-only 的 PR 不再编整仓测试目标**：`rust-test` 的 `if` 从 `rust=='true' || ci=='true'` 收窄成 `rust=='true'`。本 PR 只动 `ops/`、`.github/workflows/`、`docs/`，`rust-affected.mjs` 对「无 Rust 变更」回落 `--workspace`，等于为了验证一个 workflow 文件去编 29 个 crate。编译正确性本来就由 `Gate L`（`cargo check --all-targets -D warnings`）和 `Rust Lint` 在 ci 改动时兜住。`Heavy Verdict` 的核心集合也按改动类别分档，避免把「按设计跳过」判红。
2. **真 rust PR 若仍撞 60 分钟，先看 CPUQuota 再谈预算**：抬 `CPUQuotaPerSecUSec` 是「给多少算力」，改 `timeout-minutes` 是「允许慢多久」，前者才是根因。这一步属于 runner 变更，需 owner 明确指令后按 lane 角色分配（heavy lane 抬到 10–12 核、普通 lane 3–4 核）再做。


**坑 F｜server 没人认领：谁先起谁当服务端，全机算力记在它那条 lane 的配额里。** 2026-12-31→2026-01-01 实测，症状被报成「WS09 上有四个 worker 进程长时间挂起但未消耗算力」。

- 现场（2027-01-01 04:2x，`nproc=20`）：六条 lane 上有 25 个 `sccache.real` 客户端在等，但整机只有 4 个 `rustc`，**全部挂在 `topems-ws09-04.service` 的 cgroup 里**；20 秒窗口里 `ws09-04` 走掉 80.1 秒 CPU（=4.00 核，正好顶满 `CPUQuota=400%`），其余五条各 0.004–0.005 核（等于空转）。也就是说这台 20 核机器当时只向编译交付约 4 核，同期 GitHub 侧堆积 52 条排队、最久 220 分钟。
- 归属来源：`127.0.0.1:4226` 的监听者 `pid 3057614` 在 `ws09-04` 的 cgroup，已存活 25 分钟；`02:15` 起的三条 `cargo test`、`cargo clippy`、`cargo test --doc` 都在等它取缓存。客户端内核栈清一色 `wait_woken → sk_wait_data → tcp_recvmsg → __sys_recvfrom`，等待 p50 118 秒、最长 174 秒；而 `runuser -u tykj -- sccache --show-stats` 只要 30 毫秒返回 —— **服务端没死，只是被配额掐得处理不过来**。
- 根因在 guard 的判据：`ensure_server()` 原先只判「4226 有没有人听」，端口在听就 `return 0`。于是**任何一条 lane 的 job 抢先自举出来的 server 都会让 guard 永久不再接管**。对照 WS04（同一份脚本、同一 sha）——开机时 guard 先起、当时没有 job，server 常驻 `sccache-guard.service` 已连续 38 小时，四条 lane 各有 1–2 个 `rustc` 分散跑。**同一份代码两种结果，差别只在「谁先起」这一瞬间。**
- 修法（本 PR）：① `ensure_server()` 端口在听时读 `/proc/<pid>/cgroup`，不在 `sccache-guard.service` 下就终止并改由本单元持有（`KillMode=process` 保证 oneshot 退出后 server 仍存活，这条 2026-12-29 就已修好）；② 接管限频 2 分钟一次，防「杀→某条 lane 又抢→再杀」的抖动（每次换任都清零缓存统计、打断在编编译）；③ 归位判据补第 6 条 `SCCACHE_ERROR_LOG`，把 server 错误日志钉到 `/var/log/sccache/server.log`（该宿主此前既无 `SCCACHE_ERROR_LOG`、`/var/log/sccache*` 又停在 12-25，换任原因彻底丢失）；④ `sccache-guard.service` 加 `CPUQuota=1600%`——脱离 lane 配额后 server 需要自己的上限，否则单条 lane 的 fan-out 能吃满 20 核、把 runner 自身调度挤掉。
- **不动的部分**：`6×400%` 对 20 核是 120% 超订，实测各路「被限流周期占比」25%–65%（18 小时累计），说明每条 lane 是频繁撞自己那 4 核天花板，配额本身并不宽裕 —— 现在收配额只会把「20 核只用 4 核」变成更少。按 2026-12-29 拍板（扩容要基于实测排队与负载），等 ①②④ 落地、`server_throttled≈0` 之后再按实测决定，不在本项里动任何 `CPUQuota`。
- 观测配套：巡检新增 `SDC`（监听 pid/归属 cgroup/存活时长）、`THRW`（每 lane `Δnr_throttled`/`Δthrottled_usec`）、`QDUPA`（CPUQuota 双份定义体检）；并且**等待型告警前先排除「server 在别处代执行」**——这类 lane 是真在编译，不是卡在网络/DB/锁。判据口诀：某条 lane 常驻贴配额 + 其余 lane 恒 0.00 核 = 查 server 归属，不要按「重启 runner」处理。
- 仍未取到：server 为何约每 19 分钟换一任。已排除 OOM（`memory.events` 全 0）、runner 重启（六条 lane `NRestarts=0`）；本 PR 上线后才第一次有错误日志可查，属「有了证据再定」的未决项。

**坑 F 续｜接管的第一版输给了抢绑竞态：一对「重试 + 客户端降级」把换任从打挂 job 降成变慢。** 2026-01-01 05:18 首次在 WS09 实战接管，暴露两个真问题。

- 竞态：`kill -TERM` 之后端口一空，**客户端会立刻自己 fork 一个 server 去绑 4226**（它检测到连接被对端关闭就走「自己起一个」这条路）。第一版只 `start-server` 一次，实测 05:18:25 与 05:23:51 两轮接管全部吃到 `sccache: error: Address in use (os error 98)`：杀完抢到端口的是 lane（先 `ws09-05`、后 `ws09-01`），于是下一轮再杀 —— 维持 2 分钟一次的「杀-抢-杀」，每次换任都清零缓存统计、退一批在飞编译，**比寄生更糟**。修法：`start-server` 改成 20 次 × 0.5s 的短间隔重试（覆盖客户端那几次抢绑，通常 1~3 次内落到本单元），并把拉起结果按归属记日志（`server 已由本单元拉起` / `拉起后端口仍被 <cgroup> 持有`）。
- 在飞编译：server 被 TERM 时，正在等响应的客户端默认是**硬失败**（cargo 报错 → job 红）。sccache 0.21 有 `SCCACHE_IGNORE_SERVER_IO_ERROR`（已在 `sccache.real` 里确认该符号存在），打开后客户端遇到 server IO 错误改为本地编译 —— 只是这一轮不命中缓存。修法：wrapper 增 `export SCCACHE_IGNORE_SERVER_IO_ERROR=1`，并把该串补进 `is_wrapped` 判据（判据不升级等于没改，同 12-27/12-28/12-29/ERROR_LOG 四次教训）。
- 口径：这两条只改「换任的代价」，不改拓扑本身 —— server 仍然必须由 `sccache-guard.service` 持有，归属断言与 2 分钟限频都不动。
- 现场止损记录（2026-01-01 05:18–05:23）：接管前 WS09 的 server 在 `ws09-05`（存活 1704s、20 个 established 连接）；第一版接管后连试两次都被 lane 抢回，为避免持续抖动先停 `sccache-guard.timer`，等本续修上线后再恢复 —— 恢复前的 WS09 仍是「server 寄生、行为等同旧版」，不是「已修好」。


**坑 G｜排队先算「每条 run 占几个槽」，别先怀疑 CPU 配额或任务失败。** 2027-01-01 10:2x 报「heavy 任务是否存在问题」，现场取证给出的判据链如下，结论是 `ci-heavy.yml` 的作业依赖图，不是物理资源：

- 池侧：heavy 20 台**全 online 且 20/20 busy**，全池 49 台 0 空闲；heavy 侧 3 个槽位（除 `rust-static` 类编译 lane）都没进当轮 ≥20% 限流名单（名单头四名是 `ws03-08 100%`、`ws01-02 55%`、`ws10-13 38%`、`ws10-11 38%`），heavy 配额 WS01 1200% / WS06 800% / WS07 650% / WS09 400% / WS03 300–500% / WS04 220% / WS10 150% —— **算力不是瓶颈**。
- 队列侧：39 个 queued heavy job 分布在 23 条 `CI Heavy` run，最久等 59 分钟；同期单 job 实测只有 7–30 分钟（`Rust Lint` 12–18、`Gate L` 7–23、`Cargo Test V251` 18–30、`Rust Smoke` 18）。
- 结果侧：近 24 小时 35 条 heavy run —— **`failure=0`**、success 4、cancelled 9、仍 queued 19。**没有任何编译/断言失败**，所以「减少失败重跑」这条优化方向对 heavy 无效。
- 真正的根因：`rust-smoke` / `rust-lint` / `cargo-check` / `cargo-test` 四条只 `needs: changes`、彼此不依赖 → **一条 run 峰值同时占 4 个 heavy 槽**，20÷4 ≈ 5 条 run 并发。19 条仍 queued 就是「23 条 run 抢 5 个并发位」的必然结果。典型样本 run `53069921051`：4 个 heavy 作业并发（Lint 12min、Gate L 23min、Cargo Test 18min、Smoke 18min，另 2 条 skip）。
- 处置（本 PR）：四条合并成 `rust-static` + `rust-unit` 两条，**每 run 槽位 4→2**、20 槽可并发 10 条 run；槽·分总量不变（≈80），只是把峰值并发腰斩。口径与代价写进 `runner-policy.md` §3.2。
- **顺带证伪一条**：「9 条 cancelled 的 heavy 是被误杀、该给 heavy 豁免 sweep」不成立。抽看被取消的 run，job 都只跑了约 2 分钟（`53075371948` 四个 heavy job 各 2 分钟），且同分支都有更新 sha 的 run——是 `Sweep Stale Runs` 规则 A 在正确清扫「已被新 push 取代」的旧 run；这类取消每清一条就腾出 2 个槽 × 约 40 分钟，**取消本身对容量有利**，豁免 sweep 只会让队列更深。要改也只该改判据（「所有 job 都还没 `started_at` 才允许取消」），不该整类豁免；本轮不动。
- 口诀：**heavy 排队变长时，先按 run 数 × 每 run 槽位算「需要多少槽」，再算 20 ÷ 该值 = 实际并发 run 数**；如果它远小于排队 run 数，问题在依赖图（能不能并），不在池子（要不要加机器）。加槽是 P1，改依赖图是 P0——后者不花一台机器的钱。


## 九、验收

- 同一宿主并发 2 个以上 pg service job，连续 3 轮无 `port is already allocated`；
- 两个 runner 并发跑前端 job，全程无 `setup-pnpm… No such file or directory`；
- runner 被 kill 后 30 秒内回到 `online`；连续 24 小时无 `SocketException (125)` 导致的长时 offline；
- `runner-health-guard.sh` 在全部 offline 场景返回 `1`、在缺 token 场景返回 `2`（可用 `GH_TOKEN=invalid` 自测）；
- `find -H /home/tykj/toolcache -not -user tykj | wc -l` 在 WS04/WS09 长期为 0，且手工造一个 root 属主目录后 3 分钟内被改回 `tykj:tykj`；
- Rust 作业的自建宿主 lane 里，`sccache --show-stats` 的 SCCACHE_DIR 与 `$HOME/.cache/sccache` 一致；同一宿主连续 3 个 Rust job 无 `preprocessor ... Permission denied` 与 `sccache-action ... ETIMEDOUT`；
- 仓库工作区不再出现 `undefined/` 目录，workflow 里不存在 job 级 `env` 引用 `runner` / `job` 上下文（`grep -n 'env:' -A5 .github/workflows/*.yml` 抽查即可，误写会让整条 workflow 0 秒失效）；
- 跑 WSL 的宿主连续 24 小时 `grep -c 'Shutting down runner listener'` 为 0，且 Windows 侧计划任务的重复周期里没有 `-u root` 的临时 `wsl.exe` 会话。

## 十、仍不做

- 不引入独立 PG 服务器或共享数据库实例（改变 job 隔离语义，另案）；
- 不改分支保护 / required checks（当前 contexts 为空是有意为之，避免基础设施抖动卡合并）；
- 不做 runner 自动扩缩容。

## 十、宿主网段迁移（2026-12-17）

2026-12-17 起 runner 机群从 `192.168.110.0/24` 迁到 `192.168.130.0/24`（网关 `192.168.130.1`）。Mac mini（`192.168.110.61`）与 NAS（`192.168.110.41`）仍在 110 网段，由 `192.168.110.1` 跨网段路由，130 地址可直接 SSH。旧 110 地址（WS01 `.150`、WS03 `.60`、WS04 `.127`、WS06 `.46`、WS07 `.59`、WS08 `.119`、WS09 `.153`、WS10 `.38`）已全部失效。

| 别名 | 新地址 | SSH 用户 | 备注 |
| --- | --- | --- | --- |
| `ws01` | `192.168.130.10` | admin | |
| `ws03` | `192.168.130.8` | admin | |
| `ws04` | `192.168.130.6` | admin | 另有第二网卡 `192.168.100.104`（无网关，Mac 不可达） |
| `ws06` | `192.168.130.5` | admin | |
| `ws07` | `192.168.130.9` | admin | |
| `ws08` | `192.168.130.11` | admin | |
| `ws09` | `192.168.130.3` | admin | 送修后接回 |
| `ws10` | `192.168.130.4` | admin | 两把部署密钥均授权：`id_ed25519_topems`（topems-deploy，config 默认）、`ws09_for_mac`（mac-to-ws09）备用；`pc` 为日常开发账号，不走 SSH 运维 |

运维脚本与文档一律用 `~/.ssh/config` 里的主机别名（如 `RUNNER_SSH_HOST=ws04`），不要写死 IP；别名的 `HostName` 已更新，旧 IP 以注释保留在配置中。2026-12-11/14 的历史方案文档（`Runner优化方案-*.md`、`WS04-compact-runbook-*.md`）里的 110 地址只代表当时拓扑，不再作为现行连接信息。

### 10.1 密钥归属：日常运维从 ws04 起，air 只留备用

2026-12-20 从 ws04 的 WSL（用户 `tykj`）逐台实测，8 台全通：

```
ssh -i ~/.ssh/id_ed25519_topems -o StrictHostKeyChecking=no admin@<ip> hostname
192.168.130.10→WS01  130.8→WS03  130.6→WS04  130.5→WS06
192.168.130.9 →WS07  130.11→WS08 130.3→WS09  130.4→WS10
```

- ws04（WSL `tykj`）持有 `~/.ssh/id_ed25519_topems`、`~/.ssh/id_ws_pool`、`~/.ssh/id_topems_pool`，已足以覆盖全机群；`ops/runner/lane-reconcile.sh:119` 用的就是 `id_ws_pool`。**机群运维的入口是 ws04，不是开发机。**
- ws04 的 WSL **没有 `id_ed25519` 默认身份**，`~/.ssh/config` 里也只有 `ws10` 一条带 `IdentityFile`：不带 `-i` 直接 `ssh admin@<ip>` 会 `Permission denied`。新写的脚本和手工命令都要显式 `-i`。
- 迁网段后 130 段的宿主键没补进 `known_hosts`（`ws10` 别名已设 `StrictHostKeyChecking no`，其余没有）：不关主机键校验会整片失败。第一次批量探测就栽在这两条上——报的是 `FAIL`，实际是主机键校验 + 缺 `-i`，不是授权问题，排查时先分清。
- air（开发机）的 `~/Documents/ws09_for_mac`（mac-to-ws09）退为**备用**通道，不再作为日常入口。从 air 临时运维走跳板：

  ```
  ssh ws04 'wsl.exe -d Ubuntu -e bash -lc "ssh -i ~/.ssh/id_ed25519_topems admin@<ip> <cmd>"'
  ```

- 屏幕共享与本条无关：macOS 屏幕共享走系统账号 + Bonjour，Windows 侧是 RDP，都不经过 SSH 私钥；air 上也没有任何端口转发/跳板配置（`~/.ssh/config` 无 `LocalForward`/`ProxyJump`）能把屏幕共享挂到 SSH 上。

## 十一、多 lane 复用一台机：rustc 内存超订会伪装成 SIGSEGV / ICE

**形态**：`Gate L · cargo check --workspace --all-targets` 在自建宿主上突然红成一片，
日志里同时出现：

```
error: rustc interrupted by SIGSEGV, printing backtrace
   4: std[...]::alloc::rust_oom::{closure#0}
error: internal compiler error: .../rustc_hir_analysis/src/collect/generics_of.rs:217:14:
       generics_of: unexpected node kind Crate(...)
```

单条 job 里 20 次 SIGSEGV（job `152334057263`，2026-12-15T08:25Z）。同一时刻同机的
前端 job 报 `The operation was canceled`——看起来是两件事，其实是同一件事。

**判据**：不要读代码，先算账。

> 下表是 **2026-12-15 事故现场快照**，不是现状：8 台宿主 `nproc` 实测均为 20 核，lane 数是
> ws03 8 / ws10 14（2026-12-25 复核）。现状的核数与 lane 数以 `/etc/topems/pool.yaml` 的
> 实测 `cores` 与 `topems-pool ls` 为准，本文表格只用于解释当时的事故序列。

| 宿主 | 核 | 内存 | lane | 每 lane 可支配 | cargo 默认并行 |
| --- | --- | --- | --- | --- | --- |
| ws10（2026-12-15 快照） | 24 | 82G | 16 | 1.5 核 / 5G | **24 rustc** |
| ws03 / ws07（同快照） | 24 | 48G | 4 | 6 核 / 12G | **24 rustc** |

cargo 只认 `nproc`，不认同机还有几条 lane。ws10 上就是 16 × 24 = 384 个 rustc 抢 24 个核；
大 crate（`topems_erp`，单 crate 5 万+ item）一个 rustc 峰值 2–3G，抢不到就由分配器
`rust_oom` 直接 abort，而 abort 的信号在 rustc 里统一打成 `SIGSEGV`。
ICE 里那条 `generics_of: unexpected node kind Crate(...)` 是同一根因的次生现象
（编译单元在内存里被截断/复用），不是 rustc 自身的 bug，换台机器立刻复现不了。

**修法**（`.github/actions/setup-rust`，仅 self-hosted，机器与 lane 数自动探测）：

```
lanes       = /opt/gh/runner-*、$HOME/actions-runner-*、$HOME/runner-* 里存在 .runner 的目录数；都未命中时按 `pgrep -fc 'bin/Runner.Listener run'` 兜底（缺省 1）
cores_per   = ceil(nproc / lanes)
ram_jobs    = floor((MemTotal / lanes) / 3G)     # 每 rustc 预留 3G
CARGO_BUILD_JOBS      = clamp(min(cores_per, ram_jobs), 1, nproc)
NEXTEST_TEST_THREADS  = RUST_TEST_THREADS = CARGO_BUILD_JOBS * 2
CARGO_INCREMENTAL     = 0                        # 增量目录同时吃内存与磁盘，CI 里没收益
```

实测折算（2026-12-18 在宿主上真跑该脚本）：ws10 → `-j1`（每 lane 只有 5G，`-j2` 就可能 6G+），
ws03/ws07 → `-j3`（47G / 4 lane = 11G，11 / 3 = 3），
GitHub 托管 runner 不受影响（`runner.environment != 'self-hosted'` 直接跳过）。
workflow 若显式设了 `CARGO_BUILD_JOBS`，本步骤不覆盖。

**2026-12-28 实测校正（别把这条公式当成内存判据）**：
- 每 rustc 按 3G 预留偏小。ws06-01 / ws08-01 在 `-j5` 下 cgroup 峰值分别 17.5G / 22G，折合每 rustc 约 3.5~4.4G（lane 里还有 nextest 线程与链接阶段）；2 lane / 56G 的机器上公式算出 8，实际 `-j8` 会撞 OOM。
- 公式只用于给 `-j` 取上限，**不能用来判断内存是否真不够**。判断要看 `memory.stat` 的构成：`anon` 是工作集、`file` 是页缓存。12-28 实测 ws06-01 `high=21G` 而 `anon=8.5G`、`file=7.4G`；ws08-01 `high=22G` 而 `anon=9.8G`、`file=11.8G` —— 贴合上限的绝大多数是页缓存，`MemoryHigh` 触发时先砍缓存，表现为重复读盘变慢，而不是工作集被饿死。
- `MemoryHigh` 的**实际生效值**要读 `/sys/fs/cgroup/system.slice/<unit>/memory.{high,max}`：同一 unit 上多个 dropin 都会写内存口径，systemd 按文件名字典序 last-wins，WS06 实际生效的是 `zzz-topems-res.conf`（17.5G/24G），不是 `resource-guard.conf`（12G/16G）。只看 dropin 文件会报错口径。

**为什么不是「加内存」**：48G 加到 96G 只把爆点推后一倍，lane 数一涨又会撞上；
且这个池子的机器是复用的办公机，加内存不是可执行项。按 lane 折算并行度是一次性、
可移植的修法，与机器的核数/内存/lane 数解耦。

**排查入口**（怀疑再次内存打爆时）：

```bash
pgrep -af 'bin/Runner.Listener run' | wc -l      # 本机 lane 数
free -g; nproc
grep -c SIGSEGV "$JOB_LOG"                        # >0 且同机多 job 同时红 → 先算账
journalctl -k | grep -i 'oom\|killed process'     # 内核 OOM killer 记录（可能为空）
```

## 十二、告警通道与冷备（2026-12-20）

看门狗、控制面、告警这三样以前**只活在机器上，仓库里没有副本**——正是 §七「宿主侧副本会静默漂移」那类问题。
本轮把它们入库（`ops/runner/{runner-watchdog,lane-reconcile,alert-test}.sh`）并顺手修掉三处真故障。

### 链路

```
8 台 /usr/local/sbin/topems-runner-watchdog.sh   (systemd timer, 5min, root)
      └─ 日志 /var/log/topems-runner-watchdog.log （0644，跨机可读）
            └─ ws04 /home/tykj/.local/bin/topems-lane-reconcile.sh (timer, 5min, User=tykj, 有 gh + token)
                  ├─ GitHub Issue（标签 ci-alert）：一事故一张单，1 小时最多追加一条评论
                  └─ 可选：飞书群机器人（WEBHOOK）
```

**为什么凭据只在 ws04**：7 台宿主只写日志，不落任何 token。Issue 通道自带通知、时间线与可审计性，
比往 8 台扩散 PAT 安全得多。飞书是**可选**第二路，留空完全不影响告警送达。

### 本轮修掉的三处

1. **ws01 的看门狗根本起不来**：`systemd` oneshot 在 ws01 上没有 `HOME`，脚本 `set -u` 下走到
   `"$HOME"/actions-runner-*` 直接 `HOME: unbound variable` → `status=1/FAILURE`，那台机器等于**无监控**。
   修法：脚本改 `${HOME:-/root}`，8 台 unit 统一补 `Environment=HOME=/root`。
2. **ws01 不在汇聚名单里**：`collect_host_alerts` 的循环是 `ws04 ws03 ws06 ws07 ws08 ws09 ws10`，
   8 台里唯独 ws01 不被收集。已补。
3. **ws06/ws08 走 `sshpass -p 123456`**：明文密码写在脚本里。池私钥本来就能连这两台（本轮所有下发都是 key），
   已改成 `$KEY`，密码不再出现在任何脚本里。

附带：日志 `chmod 0644`（否则跨机 `tail` 会因属主 root 读不到，被误报成「不可达」）；
「无日志或不可达」改成「无告警行（日志为空或不可达）」——0 字节通常只是这台机器没告警，不是失联。

### 飞书 webhook 怎么开

```bash
topems-alert-test.sh                       # 看当前通道状态
topems-alert-test.sh https://open.feishu.cn/open-apis/bot/v2/hook/<id>
```

第二条会**先发一条真实测试消息**（群里有反应才算成功），再把 URL 写进
`/etc/topems-runner-watchdog.conf` 与 `/home/tykj/.config/topems-lane-reconcile.conf` 两处。
没有 URL 就不填，Issue 通道照常工作。

### ws09 冷备

ws09 已装 `gh` + `topems-lane-reconcile.sh`（`STANDBY=1`：同一缺口持续 15 分钟才动手），timer 每 5 分钟跑。
**token 槽故意留空**：`/home/tykj/.config/topems-gh-token.env`（0600）。

留空是为了防**脑裂**——两个控制面同时补建 lane 会重复注册。缺 token 时脚本只输出
`gh api 失败，本轮跳过`，不影响 ws04 主控。

接管（ws04 不可用时）：

```bash
# 1) 在 ws09 上填 token（repo 范围即可：开 issue + 生成 runner 注册 token 都用它）
printf 'GH_TOKEN=%s\n' '<pat>' | sudo tee /home/tykj/.config/topems-gh-token.env
sudo chown tykj:tykj /home/tykj/.config/topems-gh-token.env && sudo chmod 600 $_
# 2) 立刻跑一轮，确认拿到 online/need
sudo systemctl start topems-lane-reconcile.service
tail -5 /home/tykj/.local/state/topems-lane-reconcile.log
```

ws09 无 token 也能做的：读公开 API（仓库是 public，实测 0.73s）、本地全量镜像服务、
codeload 缓存、看门狗——即「看」不需要凭据，「动手」才需要。
## 十三、运行日志留存与本地归档（2026-12-20）

起因：排障时抓一条一小时前的 job 日志，拿到 `BlobNotFound`，据此怀疑「日志只留 47 分钟」。查完发现**结论是错的**，
但真正的坑在别处（抓取姿势 + 无本地副本），这一节把两件事都定死。

### 13.1 先证伪：留存不是 47 分钟

三个坑要按顺序绕开，否则取证本身就是错的：

1. **`HEAD` 打日志接口恒 401**。`/actions/jobs/<id>/logs` 是靠 `302` 跳到签名 blob 的，
   `HEAD` 不带跳转体，一律 401——用 HEAD 探活会得出「日志全没了」的假结论。必须
   `curl -sL`（GET + 跟随重定向）。
2. **`run` 级 zip 和 `job` 级日志是两个端点**，`runs/<id>/logs` 200 不代表 `jobs/<id>/logs` 也可用，
   反之亦然。两个都要测。
3. `gh api` 返回的 `logs_url` 字段并不总是存在，拼 URL 时用
   `https://api.github.com/repos/<repo>/actions/jobs/<job_id>/logs` 最稳。

实测（2026-12-20，仓库 `paulwy/TOPEMS`）：

| 样本 | 结果 |
| --- | --- |
| 最近 24h 已完成 run，199 个，逐个 GET run zip | 200 × 199，0 失败 |
| 按龄分层（<1h / 1–6h / 6–24h） | 21 / 50 / 128，全 200 |
| 1–3d、3–7d、7–14d、14–30d、30–60d、60–90d，每窗 6 个 | 36 个全 200 |
| 90d+（2026-09-21 的 run `35669436477`） | **404 BlobNotFound** |
| 刚结束 6–7 分钟的 run（run zip + job log） | 200（不是「还在打包」） |

结论：**保留期就是 GitHub 默认的 90 天**，不存在「47 分钟就没了」。那次 `BlobNotFound` 是单次抓取
（大概率用了 HEAD，或那一个 job 的 blob 当时异常），**不是留存策略问题**——所以对策不是去调留存
（public 仓库上限就是 90 天，且 `repos/<repo>/actions/permissions` 这类接口用普通 token 直接 403），
而是**别把排障的唯一副本放在 GitHub 上**。

### 13.2 落地：失败 run 的日志落本地

```bash
topems-log-archive.sh              # 常规轮：最近 7 天 failure/cancelled/timed_out/startup_failure，缺什么补什么
topems-log-archive.sh --run <id>   # 按需：任意一个 run（成功也拉），排障时手动补
```

- 脚本 `ops/runner/log-archive.sh` → 宿主 `/home/tykj/.local/bin/topems-log-archive.sh`
- 定时 `topems-log-archive.timer`（`OnBootSec=5min`，`OnUnitActiveSec=15min`，`User=tykj`，`Environment=HOME=/home/tykj`）
- 产物 `/home/tykj/gh-log-archive/YYYY-MM/<run_id>-<conclusion>.zip`（run zip 内含每个 job 的 `.txt`）
- 状态 `/home/tykj/.local/state/log-archive.tsv`（`run_id \t conclusion \t 文件 \t 字节`），已归档的不重复下载
- 日志 `/home/tykj/.local/state/log-archive.log`
- 保留 **60 天**（`find -mtime +60 -delete`），比 GitHub 短是有意的：本地的价值是「出事那几天随时能翻」，
  不是长期仓库；60 天到期后 GitHub 那份仍在（仍在其 90 天窗口内）
- 磁盘守卫：可用空间 `< 5G` 时本轮直接跳过并记 `SKIP`，不参与把盘写满
- 只归档失败类 run：成功的 run 没有排障价值，全量归档一天就是几百 MB

首轮实测：最近 7 天 12 个失败/取消 run 全部落地，合计 **4.5 MB**（单个 12 KB – 1.0 MB），
`--run 50557780171` 按需拉取 8.6 KB，`unzip -l` 可见 `0_...txt`、`1_Quality Gate.txt`、`7_ci-fast.txt` 等逐 job 日志。

### 13.3 复核

```bash
systemctl is-active topems-log-archive.timer
tail -3 /home/tykj/.local/state/log-archive.log
du -sh /home/tykj/gh-log-archive; find /home/tykj/gh-log-archive -name '*.zip' | wc -l
topems-log-archive.sh --run <失败的 run_id>     # 想立刻拿某一次
```

取日志的正确姿势（排障时直接抄）：

```bash
TOK=$(gh auth token)
curl -sL -H "Authorization: Bearer $TOK" \
  "https://api.github.com/repos/paulwy/TOPEMS/actions/runs/<run_id>/logs" -o run.zip
curl -sL -H "Authorization: Bearer $TOK" \
  "https://api.github.com/repos/paulwy/TOPEMS/actions/jobs/<job_id>/logs" -o job.txt
```
### 13.4 踩坑：脚本下发时「脚本 + 负载同走 stdin」会吞字节

本轮把修好的脚本推 8 台时先用了这种写法：

```bash
cat a.sh b.sh | ssh host 'bash -s'   # 想让远端顺序落两个文件 —— 错
# 或者
ssh host 'bash -s' < script.sh < payload.sh   # 两次重定向，后一个覆盖前一个 —— 更错
```

后果：`bash -s` 先把 stdin 当脚本解析，脚本里的 `cat > /tmp/x.sh` 又去读同一根管道，
两边抢同一个流 → 一边拿到「两个文件连在一起」（ws04 的 watchdog 被写成 14920B 的合并体），
另一边拿到空文件（ws04 的 `lane-reconcile` 变成 0 字节）。`bash -n` 对空文件是**通过**的，
所以语法校验也拦不住。远端还报 `need + : syntax error`——那是合并体被当脚本来解析的副作用。

正确姿势，二选一：

1. **负载走 scp，stdin 只喂脚本**：`scp x.sh admin@host:C:/Temp/x.sh` 再 `ssh host 'bash -s' < install.sh`；
2. **stdin 直接就是文件内容**：`ssh host 'bash -c "cat > /tmp/x; sudo -n install -m0755 /tmp/x <目标>"' < x.sh`。

验收不能只看 `bash -n`，要**比对 md5 + 字节数**：本轮 8 台最终都是
`8270e05c4217478a9b2365edaf5652a6 / 3629B`，与仓库副本逐字节一致。

顺带一条：这类事故的发现成本远高于预防成本——ws04 被写坏后 3 分钟内就自查出来了（控制面跑一轮
`run online=42 need=42`，看门狗 `rc=0`），但这个窗口里 ws04 是**没有 lane 补建和看门狗**的。
所以下发脚本必须**先落新版到临时路径、校验、再原子替换**，并且下发后立刻跑一轮冒烟。
### 13.5 权限面：webhook 等同口令，别再放 /tmp

self-check 时发现两处「配好了但没管住」：

| 位置 | 原来的样子 | 现在 |
| --- | --- | --- |
| `/tmp/webhook_push.sh`、`/tmp/ws09_webhook.sh` | 明文 webhook，`0644`，**本机任何用户可读**（等于把群机器人发言权放出去） | 已删；下发脚本改成运行时传参，不再把 URL 写进临时文件 |
| ws04 `~/.config/topems-lane-reconcile.conf` | `0644 tykj:tykj`（同机任意用户可读） | `0600 tykj:tykj` |
| 8 台 `/etc/topems-runner-watchdog.conf` | 已 `0640 root:root` | 不变（root 运行，tykj 读不到） |

顺带澄清一处我自己说错的话：**main 上的 ShellCheck 是 `skipped`，不是 `failed`**（这道门只对 PR 跑）。
所以 #1947 合并**没有**把 main 弄红；真实风险是「下一个动 `ops/runner/*.sh` 的 PR 会被 SC1090 拦住」。
#1950 的作用就是这个，别把它当成救火。
### 13.6 五项收口（2026-12-20 下午）

| # | 做了什么 | 关键数字 / 依据 |
| --- | --- | --- |
| 1 | 归档节奏 **15min → 2min** | 我现在是「分钟级近似事件驱动」，不是真事件：真事件（`workflow_run completed`）要在自托管 lane 上跑，得给 ws04 加 host 级标签，还会跟 CI 抢 lane，收益不抵复杂度。2 分钟一轮的代价只是每轮 1 次列表 API（`new=0` 时 0 次下载），实测 09:38 / 09:40 两轮均 `failure_runs=9 new=0 fail=0` |
| 2 | 归档器加 `--run <id> --force`，并额外存 `--log-failed` 摘要 | 同一个 run：zip 115 KB、失败摘要 **48 KB**——排障先看 txt，需要细节再解 zip |
| 3 | 归档连续失败 **≥3 轮**发飞书 | `/home/tykj/.local/state/log-archive.failcount` 计数，成功即归零。此前 token 过期只会写 `FAIL` 日志，没人看得见 |
| 4 | 看门狗阈值**分档**：默认 `150/240`，heavy 宿主（ws10/ws09）`180/300` | 依据是今天真实数据：正常 job 跑过 **92 / 95 / 97 / 114 / 119 分钟**。旧的 `WARN 90 / KILL 120` 意味着**119 分钟那条差 1 分钟就被 KILL**——这是会误杀正常 gate 的 |
| 5 | webhook 走 systemd **EnvironmentFile** | `/etc/topems-webhook.env`（`0600 root:root`）+ 看门狗 unit drop-in `10-webhook.conf`；`/etc/topems-runner-watchdog.conf` 里的 `WEBHOOK=` 行已删（口令不再躺在会被备份/复制的配置文件里）。控制面侧对应 `~/.config/topems-webhook.env`（`0600 tykj`） |

验收（8 台一致，实测）：

```
env=600 envkey=1 dropin=yes conf_hook=0 envfiles=/etc/topems-webhook.env
watchdog md5=9179f446…（8 台同）
systemd-run --property=EnvironmentFile=… → have_webhook=yes（证明 systemd 上下文真读到了）
控制面合成 ALERT → #1951 建单，日志 0 条 webhook 失败
阈值分档：WS04/WS03 → 150/240，WS10/WS09 → 180/300
```

脚本版本：`runner-watchdog.sh` v3、`lane-reconcile.sh` v7、`log-archive.sh` v2、`webhook-rollout.sh` v2。

### 13.7 codeload 上游 IP「抖动」根治（2026-12-20 晚）

**现象**：`topems-codeload-upstream-refresh.timer`（15min）每轮都在两个 IP 之间来回切，并且每切一次就 `reload nginx`：

```
08:02  20.247.166.65 -> 57.155.223.241
08:18  57.155.223.241 -> 20.6.7.16
08:33  20.6.7.16 -> 20.247.166.65
09:03  20.247.166.65 -> 20.6.7.16
09:48  20.6.7.16 -> 20.247.166.65
```

**根因（实测，不是猜）**：阿里 DoH 对 `codeload.github.com` **基本只回 1 条 A 记录**，而且这条记录在几个 IP 之间轮换——连查 5 次得到 `20.247.166.65`（4 次）/ `20.205.243.165`（1 次）。v1 的判据是「当前 IP ≠ DoH 返回的第一条就换」，于是**每次 DNS 轮换都被当成上游变了**。四个候选 IP 其实全是活的（`robots.txt` 均 404，属正常）：

```
20.6.7.16        404  0.60 / 0.71 / 0.60 s
20.205.243.165   404  0.99 / 0.62 / 0.80 s
20.247.166.65    404  0.97 / 0.59 / 0.62 s
57.155.223.241   404  0.47 / 0.47 / 0.46 s   ← 最快，但不在多数 DoH 答案里
```

**v2 试错（写下来免得再走一遍）**：「粘性 + 延迟 30% 滞回 + 单次探活判死」。ws04 连跑两次换了两次（`20.247 -> 20.6.7 -> 20.205`），8 台各落一个 IP。原因很土：单次 `curl --resolve` 拿到 `000` 不等于上游死了，在这个「本来就直连 GitHub 不稳」的环境里，**拿延迟/单次探活当选主依据，等于把噪声当信号**。

**v4（已上线 8 台）**：只认「活着没」这一件事，其余全部去掉。

| 规则 | 作用 |
| --- | --- |
| 候选集 = `/var/lib/topems-codeload-upstream.ips`（持久化，最多 8 条）∪ 本次 3 次 DoH 结果 | DNS 只回 1 条也不会把已知可用 IP 丢掉；候选表顺序固定，8 台收敛到同一个 |
| 当前 IP 探活通过（两次尝试任一拿到 HTTP 码）→ 一律不动、失败计数清零 | **不看 DNS、不比延迟**，从机制上不可能抖 |
| 当前 IP 连续 3 轮（≈45min）不通 → 按候选表顺序换到第一个能探通的 | 真死能自愈，冷启动死 IP 也能脱身 |

验收（8 台）：

```
WS01/03/04/06/07/08/09/10  ip=20.247.166.65  md5=82b5791c…  连跑两次 changed=no
timer active，09:55 之后无新增切换日志
```

代价：上游真换 IP 时最多晚 45 分钟才发现（原先 15 分钟）。这个代价换「零抖动」是划算的——抖动一次就是一次 `reload nginx`，切换瞬间的 502 比晚 45 分钟严重得多。

### 13.8 全量体检：负载分布（2026-12-19 ~ 12-20，120 个 run / 878 个 job）

| 项 | 数字 |
| --- | --- |
| 真正执行的自托管 job | **88** |
| 真正执行的 GitHub 托管 job（`ubuntu-latest`） | **209**（占 70%） |
| `skipped`（`if` 条件不满足，从未分配 runner） | 581 —— **不是失败**，别被 API 里的空 `conclusion` 吓到 |
| 自托管 job 排队最久 | **14 min**（`Frontend Tests (shard-5)`，ws04）；p90 在个位数分钟 |
| 42 条 lane 的利用率 | 1133 lane-min / (42×2880) ≈ **0.9%** |

按宿主：

| 宿主 | job | 忙碌 min | 排队合计 min | lane |
| --- | --- | --- | --- | --- |
| ws10 | 40 | 459 | 38 | 14 |
| ws04 | 17 | 356 | 28 | 9 |
| ws09 | 13 | 96 | 4 | 6 |
| ws08 | 7 | 43 | 12 | 2 |
| ws07 | 4 | 58 | 7 | 4 |
| ws03 | 4 | 56 | 0 | 4 |
| ws06 | 2 | 40 | 0 | 2 |
| ws01 | 1 | 25 | 0 | 1 |

结论：**分工是按「lane 数 ∝ 机器能力」配的，实际接单比例也基本对得上**（ws10 40 job/14 lane、ws04 17/9、ws09 13/6，单 lane 接单 2–3 个；小机 1–1），没有单机压死或单机空转。真问题不是均衡，是**总量太小**：70% 的 job 还跑在 GitHub 托管机上，pool 整体利用率不到 1%。

### 13.9 归档器 v3：并发锁 / 每轮上限 / 空日志标记（2026-12-20 晚）

7 天切片上线后暴露三个操作面问题，都在 `log-archive.sh` 里修掉：

| # | 问题（实测证据） | 修法 |
| --- | --- | --- |
| 1 | **并发写同一个 run**：`Type=oneshot` 只防 systemd 自己重入，手动 `--run` / 手敲会与 timer 撞车。本轮实测同一 run 连续两条 OK（`49347993141`），`+failed.txt` 1.8MB 写了两遍 | 脚本内 `flock -n`（`~/.local/state/log-archive.lock`），拿不到锁就 `SKIP 已有实例在跑` 退出 |
| 2 | **首次回填无界**：7 天失败/取消 run ≈ **950 个**（单日实测 136~175），一轮干完远超 2 分钟 timer 周期，期间 timer 空转、排障看不到进度 | `MAX_NEW`（默认 60，可环境变量覆盖）限制每轮新下载数，打满就 `capped=1` 收尾，下一轮接着补 |
| 3 | **空日志留假文件**：`cancelled` 且无 job 日志的 run，GitHub 返回 **22 字节**空 zip，落盘后状态表记成「已归档」，等于永远不再重试也永远没内容（已发现 5 个） | 尺寸 <1KB 判为空日志：删 zip、落 `<id>-empty.txt` 说明、状态表记 0 字节、返回码 3 单独计数 `empty=` |

冒烟（隔离 ROOT/STATE，不碰线上数据）：

```
T1 flock：同时起两个 → 第二个 SKIP 已有实例在跑
T2 上限：MAX_NEW=2  → round done: failure_runs=4 new=2 empty=0 fail=0 capped=1
T3 空日志：--run 49347380932 --force → EMPTY ... (22B)，落 49347380932-empty.txt 41B，rc=3
```

`bash -n` + `shellcheck -S warning` 干净；`round done` 行新增 `empty=` / `capped=` 两个字段，便于看回填进度。
## 十二、自建宿主预装 protoc：别让 setup 阶段去连 GitHub

`.github/actions/setup-rust` 的 `Install protoc` 步骤会在 `protoc` 不在 PATH 时从 `ghfast.top` / GitHub release 下载 zip。自建 lane 的出口对这两处都不稳（2026-12-14 实测 `curl: (92) HTTP/2 stream ... INTERNAL_ERROR` 后直连 8 秒超时），于是这一步走降级分支。

**降级本身是设计**（K54 补：宿主缺 protoc 不该把整条 CI 前置拖红）。但降级之后仍然无条件跑 `protoc --version`，`bash -e` 下 127 直接把 job 判死——等于把降级撤销了。2026-12-14 的 `OpenAPI Contract Gate（W6-C）` 就是这样在 setup 阶段死的，跟 PR 改了什么完全无关，看上去像「这条红阴魂不散」。

现在两处都收口：

1. **脚本侧**：缺 protoc 时只写 `WARN` + `protoc_skipped=1` 继续，不再 127；
2. **宿主侧**：预装 protobuf-compiler，让下载分支根本不进。

```bash
# 在每台自建宿主（ws10 / ws04 / ws09 …）的 WSL/宿主里各跑一次
sudo apt-get update -qq && sudo apt-get install -y -qq protobuf-compiler
protoc --version   # 期望 libprotoc 3.21.x 或更高
```

判定：job 日志里出现 `WARN: 本 job 无 protoc` 就是宿主没装；出现 `protoc 源不可用，换下一个` 说明在联网下载，正常路径本不该走到这里。

## 十四、job「无日志红」：控制面 renewjob 超时，先重跑再查（2026-12-22）

**现象**：`Gate ST` 在 `topems-ws07-02` 上「跑了 12 分钟才红」，但 `steps` 为空、attempt 的日志 zip 里没有这个 job。看着像卡住，其实是**一个 step 都没跑**——job 在「消息下发」阶段被服务端撤销了。同机重跑 attempt 2 只用 8m54s 就绿。

**判据**（与 K82 同一口径，三条同时成立才算）：

```bash
# 1) job 判红但 steps 空 / 全 skipped
gh run view <run_id> --json jobs --jq '.jobs[] | select(.name|test("Gate ST")) | {conclusion, steps: [.steps[]|.conclusion]}'
# 2) 该 attempt 的日志 zip 里没有这个 job 的目录（其余 job 都在）
gh api repos/paulwy/TOPEMS/actions/runs/<run_id>/attempts/<n>/logs > a.zip && unzip -l a.zip | grep 'Gate ST' || echo "无该 job 日志"
# 3) 到 job 落的那台宿主 WSL 里看 diag：出现 renewjob 超时 + kill running worker + exit 137
grep -a 'renewjob timed out\|kill running worker\|exit code 137' /opt/gh/runner-<n>/_diag/Runner_*.log | tail
```

`/opt/gh/runner-<n>` 与 `topems-wsXX-0n` 的对应用 `grep agentName /opt/gh/runner-<n>/.runner` 核（ws07 是 runner-2 = `topems-ws07-02`）。

**处置**：这类红**直接 `gh run rerun --failed`**，不要查 diff、不要加 `timeout-minutes`（job 没进入执行，超时参数不参与）。同时按 lane 记数观察出口质量：

```bash
for i in 1 2 3 4; do printf 'runner-%s %s\n' "$i" "$(cat /opt/gh/runner-$i/_diag/Runner_*.log | grep -ac 'renewjob timed out')"; done
```

2026-12-19~22 三天基线：r1=6 / r2=19 / r3=1 / r4=3。r2 明显偏高，若一周内再现 ≥3 次，再查 `192.168.130.0/24` → `run-actions-*.actions.githubusercontent.com` 的链路质量（同 §13.7 的「出口不稳」家族，端点不同）。

**不要混判**：日志里有 `The runner has received a shutdown signal` 的是 §七 的 WSL 会话回收；有 step 日志且 `Run gate selftests` 自己非 0 的才是内容性失败。前者见 §七，后者不是本条。详见 K82。

#### 2026-12-28 17:5x 收尾：跨机保活彻底删除、ws03 看门狗停用

两件事都不是「故障修复」，是把已经空转的机制正式退场。

**① `ws07-keepalive` 删除（原「留档」改为删除）**

15:55 那次只做了 `disable --now`，unit 与脚本留档。此后观察：`NRestarts=0`、`ActiveEnterTimestamp` 空、
`/var/log/ws07-keepalive.log` 最后一串全是 `session dropped, retry in 15s`（15:20→15:53）——
**退役前它就已经一直失败**，不构成任何冗余。留着它只是把一个 `Restart=always` 的空转 unit 和一段
「sshpass + 明文口令跨机挂锚点」的代码继续摆在清单里。

故本次从仓库侧彻底删除：`ops/runner/ws07-keepalive.service`、`ops/runner/ws07-keepalive.sh`，
并删掉 `systemd-manifest.tsv` 对应两行（`ws07-keepalive.service` 与 `/usr/local/bin/ws07-keepalive.sh`，均为 `WS04`）。
回滚不再是 `enable --now`，而是 `git show` 取回两个文件 + 恢复清单行。

注意 `/etc/topems/ssh-pw` **不随本次删除**：`systemd-drift.sh` 仍用它做跨机 drift（`SSH_PW_FILE` + `sshpass -p`），
本次只是把该文件的使用者从 2 个降到 1 个。

**② ws03 `TOPEMS-WSL-KeepAlive-Watchdog` 停用**

取证：`Password` 主体、`HighestAvailable`、`TimeTrigger PT10M`、`rc=0`、日志每 10 分钟一行——
任务本身健康。但它的动作参数还是 `-KeepAliveTask TOPEMS-WSL-KeepAlive`，而那条 legacy 任务已在交棒时
`disable`，所以脚本里的「补锚」分支恒失败（`Start-ScheduledTask` 对 Disabled 任务抛错，被脚本自带 `catch {}` 吞掉，
日志里 `fixed=False` 连续成立），只剩下两个动作：`echo alive` 探活 + 多锚点剪枝（当前 `pruned=0`）。

停用的两条实质理由：

- 它是全池**最后一个持有口令凭据**（LSA 存 admin 口令）的计划任务；
- `icacls C:\Temp` 是 `Authenticated Users:(M)`，而任务每 10 分钟以 admin 执行 `C:\Temp\wsl-watchdog.ps1` ——
  runner 用户 `tykj` 能改写该文件即等于一条每 10 分钟生效的本地提权链，不需要任何漏洞。

另一个必须记一笔的事实：该机 `C:\Temp\wsl-watchdog.ps1` 是 **2300 字节**（12-25 改，含剪枝段），
仓库 `ops/runner/wsl-watchdog.ps1` 是 **1503 字节**（无剪枝段）——宿主上跑的是未受管理的本地分叉，
与 §七 记过的「仓库改了、ws03 跑旧版」正好反向重演。根因是**Windows 侧载荷完全不在清单里**：
`systemd-manifest.tsv` 只覆盖 Linux 路径，drift 检查碰不到 `C:\Temp` 下的 ps1/cmd。

**替代与补偿**：剪枝能力用日志换——`runner-health.sh` 的 anchor 断言从「`=0` 才 WARN」扩成
「`=0` 或 `>1` 都 WARN」，`>1` 记 `WARN anchor 多余 n=N`。仍是只记录不修，符合本池一贯口径。
要保留自动剪枝，只能把看门狗迁 S4U（一次控制台 UAC，因注册 S4U 需 `SeTcbPrivilege`），本机是否像 ws07 那样
被拒未知，列为后续可选项，不阻塞本次退场。
