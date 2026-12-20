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

### 原生绑定：`pnpm install` 成功 ≠ 装上了

**症状**：`pnpm install --frozen-lockfile` 打印 `Done in 7.9s`，紧接着 vitest 启动就 `Cannot find native binding`，提示里只有一句「npm 有 optional 依赖的 bug」+ `@rolldown/binding-linux-x64-gnu`，看不出是哪台机器的问题。2026-12-14 WS03（`topems-ws03-03`）上 `Frontend Tests (shard-2/5)` 就是这么红的，30~40 秒结束，看上去像测试失败。

**根因（两条，都在这台机器上打过）**：

1. **宿主 node 太旧**——`@rolldown/binding-*` 的 `engines` 是 `^20.19.0 || >=22.12.0`，pnpm 会**按 engines 静默跳过**这些 optionalDependencies。WS03 上 `node v22.11.0` 一个绑定都不装（`pnpm install` 只装 3 个包，`Done in 940ms`）；把宿主 node 升到 `v22.23.5` 后同一份 lockfile 立刻装上 `@rolldown+binding-linux-x64-gnu@1.1.5`。`ci.yml` 里 `setup-node` 带 `if: runner.environment == 'github-hosted'`，自建宿主不参与这一步，于是 CI 直接用宿主 node —— 宿主 node 就是 CI 的 node。
2. **`node_modules` 自认为装过**——`.modules.yaml` 记着「已装」而虚拟 store 里那条是残的时候，`pnpm install` 是 no-op，缺的绑定永远不补。

**修法**：装完立刻自证一次，缺了强制重链一次，再缺就带主机名报错——`scripts/ci/ensure-native-bindings.mjs`，已接在 `Frontend Tests` 与 `Frontend Coverage` 两个 job 的 `Install dependencies` 之后：

```bash
node scripts/ci/ensure-native-bindings.mjs   # 0=齐全或已自愈；1=重链后仍缺（附 host/platform）
```

自愈后仍缺时，脚本会打印处置命令（`rm -rf node_modules && pnpm install --frozen-lockfile`）。**别把它当测试失败排查**，看到 `[native-bindings] ✗` 就是宿主依赖树坏了，与改动无关。

### 宿主基线：一台机器一份，别靠记忆

上面这条根因的源头不在仓库里，而在**每台宿主各自的 node**。同一天里 WS03（node 22.11.0，太旧）和 WS07（**根本没装 node**）各踩一次，说明这类缺口必须能一次查全、一次补全：

```bash
ops/runner/host-baseline.sh --check     # 只读体检，有缺口退 1
ops/runner/host-baseline.sh --apply     # 补齐，可重复执行
```

覆盖四件事（都是 `--check` 直读现状，不看声明）：

| 项 | 判据 | 缺了的后果 |
|----|------|------------|
| node | `>= TOPEMS_NODE_MIN`（默认 22.12.0），建议对齐 `ci.yml` 的 `NODE_VERSION` | pnpm 按 `engines` 静默跳过 `@rolldown/binding-*`，或直接 `node: command not found` |
| git | `http.version=HTTP/1.1`、`postBuffer=524288000`、`lowSpeedLimit=0`、`lowSpeedTime=999999` | 弱链路上 checkout 报 `RPC failed; curl 92/56 … early EOF`，job 死在 `git checkout`，与代码无关 |
| cc / gcc | 至少 `cc` 或 `gcc` 之一在 PATH；`ld`、`pkg-config` 同步检查 | Rust job 编第一个 build script 就 `error: linker \`cc\` not found`，Rust Lint / Gate L / Rust Smoke 一起红，看上去像代码编不过 |
| protoc | 有则打印版本，无则给 apt 命令（不算硬缺口） | `setup-rust` 走降级分支，个别契约门禁会缺 protoc |

`--apply` 只做幂等动作：从镜像装 node 到 `/usr/local/lib/nodejs/node-v<ver>-linux-x64` 并把 `node/npm/npx/corepack` 软链到 `/usr/local/bin`（旧 node 备份为 `node.bak-old`），缺编译器时装 `build-essential pkg-config`，再写四条 git 配置；不动 systemd 单元、不重启 runner。

2026-12-14 实测（同一天里三台各缺一样，正好说明为什么要一条命令查全）：

| 宿主 | 开工前 | 处理后 |
|------|--------|--------|
| WS03 | node 22.11.0（pnpm 跳过原生绑定） | node 22.23.5，其余本就齐 |
| WS07 | **无 node**、**无 cc**、无 protoc | node 22.23.5 + `build-essential`(gcc 15.2.0) + `protobuf-compiler 3.21.12` |
| WS09 / WS10 | 整机不在网 | 恢复后跑 `--apply` 复核 |

两台 `--check` 现均全绿；`cc` 缺的后果在 #1773 那轮 `OpenAPI Contract Gate（W6-C）` 上直接可见（`exit code 101` + `linker cc not found`）。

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

| 宿主 | 核 | 内存 | lane | 每 lane 可支配 | cargo 默认并行 |
| --- | --- | --- | --- | --- | --- |
| ws10 | 24 | 82G | 16 | 1.5 核 / 5G | **24 rustc** |
| ws03 / ws07 | 24 | 48G | 4 | 6 核 / 12G | **24 rustc** |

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
## 十、健康兜底按单元名枚举，别写死 lane 数

ws10 从 8 条 lane 扩到 12 条（`ws10-09..12`）时，宿主上的 `/opt/gh/runner-health.sh` 还停在 `for i in 1..8`：多出来的 4 条死了没人救，现象是「某条 lane 长时间不出队」，日志里没有任何报错。仓库侧同一份脚本因此改为按 `systemctl list-units` 的前缀枚举（`ops/runner/runner-health.sh`），单元增删不用再改脚本。

同一条兜底的三条纪律：

1. **只救 `is-active` 为假的单元。** 对运行中的单元 `systemctl restart` 会 SIGTERM 掉正在跑的作业，GitHub 侧记成 `cancelled`；聚合门禁把「过半 cancelled」判红，一轮批量重启等于给整机所有 PR 同时记一笔假红。
2. **一轮最多救 1 条**（`RUNNER_HEALTH_MAX_PER_RUN`），其余留给下一轮（timer 5 分钟）。整机同时重启的代价见下条。
3. **单元数变化后先数一遍**：`systemctl list-units 'actions.runner.paulwy-TOPEMS.*' --no-legend | wc -l`。脚本匹配不到任何单元时会写一条 `WARN`，那通常意味着前缀写错，而不是「全健康」。

2026-12-14 的现场：`journalctl -u 'actions.runner.paulwy-TOPEMS.*'` 里 `06:09` 有 12 条 `Starting Runner listener` 同一分钟出现，跑在该批次上的 job 全部 `cancelled`（`The runner has received a shutdown signal`）。整机级重启不会写进 PR 的红，但会让队列看起来「怎么老是红」——排查顺序应是先看这条时间线，再去看 PR 自己的日志。

## 十一、补启动同样按目录枚举：`for i in 1..8` 会漏掉 9 条以后的 lane

§十 修的是「单元退出了没人 restart」。宿主上还有第二条兜底路径：`/etc/cron.d/topems-ws10-keepalive` 每分钟跑 `/opt/gh/keepalive.sh`，在**监听进程不在**时直接 `setsid nohup ./run.sh` 把 lane 拉起来（systemd 仍以为单元活着、进程被 OOM/kill 掉这种情形，就靠它）。它同样写死了 `for i in 1 2 3 4 5 6 7 8`，ws10 扩到 12 条之后 `runner-9..12` 掉进程没人补。

两条路径的分工要写清楚，否则会互相打架：

| 现象 | 谁管 | 动作 |
|------|------|------|
| 单元 `is-active` 为假 | `runner-health.sh`（timer 5min） | `systemctl restart`，一轮最多 1 条 |
| 单元 active 但 `Runner.Listener` 进程不在 | `runner-start-missing.sh`（cron 1min） | `setsid nohup ./run.sh`，只补缺的 |
| 单元 active、进程也在 | 都不动 | — |

脚本：`ops/runner/runner-start-missing.sh`（`RUNNER_ROOT` 默认 `/opt/gh`，按 `runner-*` 目录枚举）。宿主侧把 `/opt/gh/keepalive.sh` 改成一行 `exec /opt/gh/runner-start-missing.sh "$@"` 的兼容入口，原脚本留 `.bak-1to8`。

实测（2026-12-14，ws10）：装好后 `--dry-run` 输出 `0 条缺监听进程`，正式跑输出 `[ok] 全部 lane 都有监听进程，未做改动`——12 条全在跑时不产生任何副作用。

**判定顺序**：某条 lane「长时间不出队、日志没报错」时，先 `ls -d /opt/gh/runner-*` 与 `systemctl list-units 'actions.runner.paulwy-TOPEMS.*' --no-legend | wc -l` 比数量；两个数不一致，或者数量比 lane 少，就是这一节的坑。
