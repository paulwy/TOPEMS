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
GH_TOKEN=$(gh auth token -u paulwy) RUNNER_SSH_HOST=admin@192.168.110.127 \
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

## 七、验收

- 同一宿主并发 2 个以上 pg service job，连续 3 轮无 `port is already allocated`；
- 两个 runner 并发跑前端 job，全程无 `setup-pnpm… No such file or directory`；
- runner 被 kill 后 30 秒内回到 `online`；连续 24 小时无 `SocketException (125)` 导致的长时 offline；
- `runner-health-guard.sh` 在全部 offline 场景返回 `1`、在缺 token 场景返回 `2`（可用 `GH_TOKEN=invalid` 自测）；
- `find -H /home/tykj/toolcache -not -user tykj | wc -l` 在 WS04/WS09 长期为 0，且手工造一个 root 属主目录后 3 分钟内被改回 `tykj:tykj`；
- 仓库工作区不再出现 `undefined/` 目录，workflow 里不存在 job 级 `env` 引用 `runner` / `job` 上下文（`grep -n 'env:' -A5 .github/workflows/*.yml` 抽查即可，误写会让整条 workflow 0 秒失效）。

## 八、仍不做

- 不引入独立 PG 服务器或共享数据库实例（改变 job 隔离语义，另案）；
- 不改分支保护 / required checks（当前 contexts 为空是有意为之，避免基础设施抖动卡合并）；
- 不做 runner 自动扩缩容。
