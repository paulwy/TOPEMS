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

## 八、sccache 是宿主级单例：缓存目录不能落在 checkout 里

**症状**：同一台宿主上的 Rust 作业随机在 1 分钟级失败，换台机器就绿。日志里只有一句

```
warning: aws-lc-sys@0.45.0: sccache: error: failed to execute compile
##[error]Process completed with exit code 101.
```

看起来像 C 工具链问题（出错的总是一条 `.S` 汇编），其实是缓存目录不见了。

**根因**：sccache 在一台宿主机上**只有一个 server**，固定监听 `127.0.0.1:4226`，由第一个用它的 job
拉起来后一直复用。而 workflow 曾经写 `SCCACHE_DIR: ${{ github.workspace }}/.sccache` —— 这个目录在
checkout 里面，下一个 job 的 `git clean -ffdx` 一跑就没了；server 还活着，但它的缓存目录已经是空洞，
之后每次编译都回 `failed to execute compile`，直到有人把 server 杀掉。

**判别**（30 秒）：

```bash
ss -ltnp | grep 4226                 # 全机只有一个 sccache server，看它属于哪个 lane
head -3 /usr/local/bin/sccache       # 入口是否已经把 SCCACHE_DIR 钉到稳定目录
ps -eo pid,etime,args | grep '[s]ccache.real$'   # server 的启动者与存活时长
```

如果 `ss` 显示 server 只监听一个端口、且 `SCCACHE_DIR` 指向某个 `_work-N/TOPEMS/TOPEMS/.sccache`，
就是这个坑。

**修法**（两侧都要）：

1. **workflow 不再指定 `SCCACHE_DIR`**：留空即用 `~/.cache/sccache`，那是宿主上的稳定路径，
   跨 job、跨 lane 复用，也不在 checkout 里。`SCCACHE_CACHE_SIZE` 保留。
2. **宿主侧把入口归一**：`ops/runner/sccache-guard.sh` 把 `/usr/local/bin/sccache` 与各 lane 的
   `_tool/sccache/*/x64/sccache` 包一层，`SCCACHE_DIR` 钉到 `/opt/gh/sccache`；配
   `ops/runner/sccache-guard.{service,timer}` 每分钟跑一次，新自举出来的 lane 也会被纠正。
   装好后 `systemctl daemon-reload && systemctl enable --now sccache-guard.timer`。

**还有一半：别让单个 job 把共用 server 停掉**。`mozilla-actions/sccache-action` 的 post 步骤会调
`sccache --stop-server` 收尾。server 是宿主级的，这一停会把**同宿主其它 lane 正在编译**的任务一起打断，
日志表现为某条 lane 卡住几分钟后同样报 `failed to execute compile`（实测 server 存活时间只有几分钟、
pid 一直在变，就是被各 job 轮流停掉的）。所以 `sccache-guard.sh` 生成的 wrapper 会把 `--stop-server`
直接吞掉：共用 server 只允许人手工停。

**换完要杀一次旧 server**：现有 server 还绑在已经消失的目录上，`pkill -f 'sccache.real$'` 让它按新
目录重启（客户端会自动拉起，不需要手工 `--start-server`）。

**验收**：同一条 PR 重跑 `Rust Lint`，日志里 `Cache hits` 增长、不再出现 `failed to execute compile`；
`ss -ltnp | grep 4226` 的 server 启动时间早于最近若干 job，说明它跨 job 稳定复用。

## 九、验收

- 同一宿主并发 2 个以上 pg service job，连续 3 轮无 `port is already allocated`；
- 两个 runner 并发跑前端 job，全程无 `setup-pnpm… No such file or directory`；
- runner 被 kill 后 30 秒内回到 `online`；连续 24 小时无 `SocketException (125)` 导致的长时 offline；
- `runner-health-guard.sh` 在全部 offline 场景返回 `1`、在缺 token 场景返回 `2`（可用 `GH_TOKEN=invalid` 自测）；
- `find -H /home/tykj/toolcache -not -user tykj | wc -l` 在 WS04/WS09 长期为 0，且手工造一个 root 属主目录后 3 分钟内被改回 `tykj:tykj`；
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
| `ws10` | `192.168.130.4` | pc | 非 admin 用户，密钥 `~/Documents/ws09_for_mac` |

运维脚本与文档一律用 `~/.ssh/config` 里的主机别名（如 `RUNNER_SSH_HOST=ws04`），不要写死 IP；别名的 `HostName` 已更新，旧 IP 以注释保留在配置中。2026-12-11/14 的历史方案文档（`Runner优化方案-*.md`、`WS04-compact-runbook-*.md`）里的 110 地址只代表当时拓扑，不再作为现行连接信息。
