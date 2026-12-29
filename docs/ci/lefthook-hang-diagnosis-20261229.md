# lefthook 挂死定性记录（2026-12-29）

> 现场机器：air（macOS，Apple Silicon）｜ lefthook 2.2.2 ｜ sccache 0.18.0 → 0.21.0（同日本机升级）
> 关联记录：[docs/developer/lefthook-guide.md](../developer/lefthook-guide.md) 的「本机提交排障」一节（2026-12-15 那次卡 24 分钟）
> 本文只做定性与修法比较，不含已落地的改动；两种修法都还没实施。
> **2026-12-30 更新**：方案 B 已落地为 [scripts/dev/hooks.sh](../../scripts/dev/hooks.sh)（PR #2539，已并入 main `b0f863a815`），实测数据见本文「B 的实测」一节；A 不单独实施，收编为 124 之后的处置条款。
> **2026-12-30 追加**：补「版本回归 2.1.10 与 2.2.2 对照」（结论：不归因版本）与 sccache 客户端/服务端版本错配这一独立故障模式；文末两张表可用 [scripts/dev/lefthook-regress.sh](../../scripts/dev/lefthook-regress.sh) 复跑。

## 结论

1. **卡住的是 runner 的 IO 层，不是门禁。** 两个 `lefthook run pre-commit` 进程存活 6 小时以上，子进程为空（不是 `<defunct>` 堆积，而是根本没在跑脚本），日志文件 `mtime` 停在最后一轮输出。
2. **可以排除「在读 stdin / 等人交互」。** 两个进程的 `fd 0` 都指向 `/dev/null`；`fd 1 / 2` 指向同一个普通文件 `/private/tmp/fin-commit2.log`。既有记录里的「stdout 管道没人消费」这一条本次不成立——写的是普通文件，不存在读端退出问题。
3. **可以排除「门禁算得慢」。** 同一批次改动的手动等价门禁（`cargo fmt -p`、`nextest -p topems-finance`、`check-annotation-gate-consistency.py --strict`、`gen-status-dead-column-report.py --check`）全绿，单项墙钟都在秒级到十几秒。
4. **可疑变量：runner 是经由 agent 沙箱的 exec 垫片启动的。** `lsof` 显示两个进程的 `txt` 段指向 `/private/tmp/.sboxcache_501/audit_AgentInfraService_*/.sandbox_exec/opt/homebrew/Cellar/lefthook/2.2.2/bin/lefthook`，而不是 `/opt/homebrew/Cellar/...` 本体；进程里还各挂着 `.sandboxlib`、`audit_*.shm` 与 3–4 条 `PIPE` 和 1 个 `KQUEUE`。父等待子、子等待管道，构成典型死等。

## 现场证据

| 项 | 观测值 |
|---|---|
| 进程 | `57419 lefthook run pre-commit`（父）→ `57584 lefthook run pre-commit`（子，无后代） |
| 存活时长 | 6h07m36s / 6h07m35s（同一轮 `git commit` 的重试留下的孤儿） |
| cwd | `/Users/air/TOPEMS` |
| stdin | `0u /dev/null` |
| stdout/stderr | `1w`、`2w` → `/private/tmp/fin-commit2.log` |
| 其他 fd | `3/4/11 PIPE`、`6u KQUEUE`、`5w/8w` 指向 `~/Library/Application` 下某文件 |
| 可执行体 | `/private/tmp/.sboxcache_501/.../.sandbox_exec/opt/homebrew/Cellar/lefthook/2.2.2/bin/lefthook` |
| 采样栈 | `sample <pid>` 返回 255（本机无权限采自建进程栈），故只能靠 fd 形态定性 |

### 5 秒判据（下次直接照这个查，不用再翻现场）

```bash
pgrep -fl "lefthook run"                          # ① 有进程吗
ls -l /tmp/hook.log                               # ② 日志 mtime 是否 >2min 不动
lsof -p <pid> | awk '$4=="txt" && /lefthook/{print $9}'   # ③ 是不是 .sandbox_exec 镜像
pgrep -P <pid> | head                             # ④ 子进程空 / 全 defunct
```

③ 命中 `.sandbox_exec` 就按本文第 4 条走；只有 ①②④ 命中而 ③ 干净，则回到 2026-12-15 的「管道无人消费」结论。

**别用 `ps` 的 CPU 时间当判据（2026-12-30 实测）**：本机上 `ps -o time` 对已跑 70 分钟、完成上千次编译的 sccache 服务端也报 `0:00.00`，长跑 `cargo` / `lefthook` 一律显示 0。所以「TIME 为 0 ⇒ 卡死」在这台机器上会系统性误判——2026-12-30 就有一个存活 14 分钟的 `cargo check`（`/private/tmp/mesutil`）被这条错误判据当成挂死，实际它的 `target/debug/deps` 在 60 秒内有新写入，只是冷编慢。判死活只看两件事：**子进程树是否为空** + **产物目录/日志的 mtime 是否还在动**。

## 候选修法 A：调用层纪律（不改仓库，今天就能用）

**做法**：在 agent / CI 壳 / 任何会把输出重定向到文件的调用里，不直接跑 `git commit` / `git push`：

1. 首选——跳过钩子、改用手动等价门禁，并在 commit message 里写明已跑过哪几条：
   ```bash
   LEFTHOOK=0 git commit -m "<msg>（等价门禁：fmt / nextest -p <crate> / Gate AG）"
   ```
2. 必须真跑钩子时——让输出始终有人消费，别落到文件：
   ```bash
   git commit -m "<msg>" 2>&1 | tee /tmp/hook.log
   ```
   注意 `tee` 自己也会被上游读端影响，所以只在交互终端里可信；脚本包装里仍可能卡。
3. 需要硬超时——macOS 没有 `timeout`，用 perl alarm 兜：
   ```bash
   perl -e 'alarm 900; exec @ARGV' git commit -m "<msg>"
   ```

**代价**：绕过钩子要靠人守纪律，容易出现「本地跳了、CI 拦了」。适用条件里必须写清「手动补跑哪几条」，否则等于 `--no-verify` 无证据。

## 候选修法 B：仓库层封装 `scripts/dev/hooks.sh`（小 PR，全队生效）

**做法**：不做语义改动，只加一层可超时的入口：

```bash
bash scripts/dev/hooks.sh pre-push      # 内部：alarm 900 包住 lefthook run pre-push
```

脚本职责固定三条：

1. 外部硬超时（perl alarm 或 `gtimeout`，二选一按可用性探测），超时退出码 124；
2. 超时后 `kill -9` 残留 runner（父子两个 pid 都清），避免像今天这样留 6 小时的孤儿；
3. 退出前固定打印最后 30 行日志，让「卡在哪条 Gate」可见。

**为什么不改 `lefthook.yml` 加键**：本机 lefthook 2.2.2 的二进制字符串里能确认的只有 `timeout`（仓库已在用，见 `lefthook.yml` 里 `3600s` / `1800s` 两处）和 `output`（语义未在本机验证）；`skip_output` 已不在字符串表里。用未验证的配置键去修挂死，等于拿全队的钩子当试验场。封装脚本不碰钩子语义，失败时可随时退回原命令。

**代价**：多一层入口需要文档指路（`docs/developer/lefthook-guide.md` 加两行）；超时值 900s 是从「pre-commit 基线 5.9s、pre-push 串行 cargo 门禁分钟级」推的，是否够要跑一次全量 pre-push 实测再定。

### B 的实测（2026-12-30，air 本机）

| 用例 | 命令 | 结果 |
|---|---|---|
| 正常路径 | `HOOKS_TIMEOUT=120 bash scripts/dev/hooks.sh pre-commit` | rc=0，全绿，日志落 `/tmp/hooks-pre-commit-*.log` |
| 单命令 + 实参透传 | `... pre-push --command push-url-credentials origin git@github.com:paulwy/TOPEMS.git` | rc=0，钩子 0.34s 通过（实参确实进了 `{1}`/`{2}`） |
| 实参透传反证 | 同上但 URL 换成 `https://x-access-token:gho_fake@...` | rc=1，`push-url-credentials` 报「不要在 URL 里写 user:token@」（说明参数没被吞） |
| 超时路径 | `HOOKS_TIMEOUT=1 bash scripts/dev/hooks.sh pre-commit` | rc=124，打出「判为未验证（不是通过）」+ 日志尾部 |
| 孤儿清理 | 上一条执行后 `pgrep -f "lefthook run"` | 0 条残留 |
| 静态检查 | `shellcheck --severity=style scripts/dev/hooks.sh` | 0 告警 |

## 建议取舍

- **先 A，后 B**：A 是纪律层，今天就能止住「提交卡 6 小时」；B 要把超时值沉到脚本里，值得单开 PR + 一次实测（正常路径墙钟、超时路径退出码 124、孤儿进程是否被清干净）。
- **2026-12-30 拍板**：以 B 为主，A 收编为「124 之后按等价门禁清单手动补跑」这一条处置条款，不再并行维持两套入口——避免出现「有人在用 A、有人在用 B」的口径分裂。
- **顺带要排除的第三个变量**：本机 lefthook 已从 `docs/developer/lefthook-guide.md` 记的 2.1.10 升到 2.2.2（2026-12-29 观测）。本次挂死是否与 2.2.2 的 runner 调度改动有关，靠 A/B 都定不了——要做的话得钉回 2.1.x 复跑同一场景，属于独立验证项，别和 A/B 混在一个 PR 里。
- 现场那两个孤儿进程（`57419`、`57584`）在 2026-12-30 复查时已自行退出，`pgrep -f "lefthook run"` 为空，无需再清。

## 与 sccache 的关系（别混成一条）

同一天这机器上还有 `sccache 0.18.0` 在并发重编译时自杀（`server looks like it shut down unexpectedly`，严重时 `E0463 can't find crate for std`、`clippy-driver -vV` 被拒）。两件事**没有因果**：一个是 runner 的进程/管道死等，一个是编译缓存服务端崩。唯一共同点是都只在「并发 + 重定向 + 壳层包装」的本机环境里复现，容易在复盘时被误当成一条。

补充一条 2026-12-30 查清的**独立故障模式**（仍然不是本挂死的因果，但会让 agent 会话里的编译看起来像挂死）：

- 现象：`/opt/homebrew/bin/sccache --version` 在 agent 会话里报 `0.18.0`，而磁盘上该路径（经 Homebrew 软链）已经是指向 `0.21.0` 的文件；同一时刻 `/opt/homebrew/Cellar/sccache/0.21.0/bin/sccache --version` 报 `0.21.0`。判为**会话级 exec 镜像按路径返回了旧 inode**（`lsof` 的 `txt` 段可看到镜像路径），只影响 agent 会话，不影响用户真实终端。
- 后果：旧版客户端打新版服务端会直接失败——实样为 `sccache: error: failed to get stats from server` / `caused by: Mismatch of client/server versions?`。用它当 `rustc-wrapper` 时，编译请求会卡在服务端协商阶段，表现为 `cargo` 长时间无输出。
- 口径：**别用 `which sccache` 或裸 `sccache` 判断版本**，一律用 keg 绝对路径；服务端与客户端要同一个 keg。查服务端是不是新版看 `lsof -p <server> | awk '$4=="txt" && /sccache/'` 的 inode，与 `stat -f "%i %z"` 比对 keg 文件。
- 恢复：`/opt/homebrew/Cellar/sccache/<ver>/bin/sccache --stop-server` 再让下一次编译拉起；服务端健康时 `--show-stats` 秒回（本次实测 1572 请求 / 1012 次编译、`Cache errors 0`）。

## 版本回归：2.1.10 与 2.2.2 对照（2026-12-30）

目标是排除「2026-12-29 的挂死是不是 2.2.2 引入的」。做法是把 2.1.10 的官方 macOS arm64 二进制下到 `/tmp` 独立目录，与 Homebrew 的 2.2.2 跑同一批用例，**不改仓库任何配置**。

| 用例 | 2.1.10 | 2.2.2 |
|---|---|---|
| 最小仓库（3 条 parallel 命令，各 sleep 1s），stdout→普通文件、stdin=/dev/null，各 8 轮 | 8/8 rc=0，墙钟 2.1s，日志 2028B | 8/8 rc=0，墙钟 2.1s，日志 681B |
| 真实仓库 `pre-commit`（暂存 1 个探针文件），同样重定向，各 3 轮 | 3/3 rc=0，6.6–8.6s | 3/3 rc=0，8.2–8.6s |
| 第 2 行用例的日志体积 | 8940B | 7592B |

结论三条：

1. **2.2.2 不是充分原因。** 在两版都「输出重定向到普通文件、stdin 关掉、parallel 开」的完全相同 IO 形态下，两版 22 轮零挂死。2026-12-29 的挂死因此不能归因于版本升级，仍指向第 4 条（`.sandbox_exec` 垫片）。
2. **两版可见差异只有输出排版**（日志体积 ~15% 少），没有调度语义差异可观测。
3. 该结论只覆盖「同一台机器、同样的命令集、重定向形态」。要在别的机器或 CI runner 上复现，仍需现场取证，不能拿这张表当普适结论。

顺带说明：验证期间在 `/tmp/mesutil` 抓到一个**看起来像挂死、实际不是**的活体（`lefthook run pre-push` 存活 13 分钟）：它的子进程链完整（`sh -c` → `cargo check` → `sccache` → `rustc`），且 `target/debug/deps` 有新写入，属于冷编慢 + 与另一条 release 构建争抢。这类样本正好用来校准 5 秒判据：**子进程非空就不是本文这种挂死**。

