# 发布角色再调整（v3）：air 出包 / xingzhai 只安装 + 开发

> 生效时间：2026-12-08 06:20
> 取代：`docs/deploy/release-role-split-2026-12-02.md`（v2，xingzhai 出包）与
> `docs/deploy/notice-xingzhai-role-split-2026-12-04.md`
> 触发：2026-12-08 06:05 发布 `2ca3c6f0c` 前后做的两台机器核查（`docs/audit/2026-12/20261208-release-env-audit.md`）

## 1. 结论先行

**xingzhai 降级为「生产运行 + 安装 + 开发」，不再出包。出包回到 air。**

| 角色 | 归属 | 说明 |
|---|---|---|
| 生产运行 | xingzhai | `bin/topems-server`，launchd `com.topems.server`，127.0.0.1:8099 |
| 出包 | **air** | 本地 `cargo build --release -p topems-server`，打包 + sha256 + scp |
| 安装/回滚 | xingzhai | `scripts/release/install-release.sh`（唯一入口） |
| 开发 | xingzhai + air | 两机都可写代码；xingzhai 的开发边界见第 4 节 |

## 2. 为什么推翻 v2

v2 的三条论据在 12-08 的现场都不成立或已被改写：

| v2 论据 | 12-08 现场 |
|---|---|
| 「xingzhai 出包可共用 target，零增量磁盘」 | `~/topems/target` 已 8.7G，且 12-07 之后所有实际发布的包都不是它出的 |
| 「xingzhai 出包避免 air 单点」 | `~/topems-build` 这个 v2 的构建工作树**根本不存在**，`build-release.sh` 从未真正跑起来；实际每次都回到 air 构建 |
| 「air 磁盘紧张（91%）」 | air 已回到 160G+ 可用，磁盘不再是约束 |
| — | xingzhai 是同机多会话（核查时另一个 agent 会话正在对 8099 探针），在那里全量构建会直接挤压线上服务 CPU/IO |

一句话：v2 规定的出包链路没有落地，而 air 出包每次都能成，规则应当向事实收口，而不是继续让文档与现场相反。

## 3. 已落地的改动（2026-12-08）

1. **`build-release.sh` 加守卫**：顶部 `set -euo pipefail` 之后直接 `exit 3`，提示「出包请在 air 侧构建后 scp 安装」。确需本机构建时显式置 `TOPEMS_ALLOW_LOCAL_BUILD=1`。实测 `--check` 也被拦（符合预期）。
2. **`install-release.sh` 加包来源校验**（软校验，不阻断）：读包内 `VERSION` 的 `commit=`，在本机仓库里查该 commit 是否存在、是否是 `origin/main` 的祖先；不存在/不在主干时打 `警告`，正常时打「包来源校验通过」。目的不是拦截，而是把「这包是哪来的」写进发布日志。
3. **目录清理**：`releases/` 6.3G → 1.5G（保留最近 3 个包 `2ca3c6f0c` / `693e93def` / `0ae45a0a8` 及解包目录；删除其余 12 个包、`build-*.log`、旧的裸 `topems-server` 文件）；`bin/` 的 `.bak` 从 5 份减到 2 份。
4. **重号迁移归档**：`database/migrations/20261208080000_finance_ar_ap_table_comments.sql`（与仓库 `20261208070000` 内容相同）移到 `~/topems/.archive-20261208/`，不再被迁移扫描误认成新文件。
5. **脏台账处理**：`ops/release-ledger.jsonl` 设为 `skip-worktree`，本机追加记录不再让工作区变脏，`git pull` 不会被它挡住；文件内容仍保留、health-gate 仍能读到最新指纹。
6. 生产发布 `2ca3c6f0c` 本身（06:05），探针 BFF=200 / nginx=200 / menu=0，回滚锚点 `693e93def`。

## 4. xingzhai 还能做开发吗：能，边界如下

**能，而且应当继续做** —— 它本来就是开发机之一，降级只针对「出包」这一项职责。写代码、跑测试、跑门禁、开分支、建 worktree 都不受影响。

不允许的四件事（都是为了「线上二进制可追溯」）：

1. 不把 `target/release/topems-server` 直接 `cp` 到 `bin/topems-server`；
2. 不手工改 `bin/`（替换、改权限、改签名都算），安装只走 `install-release.sh`；
3. 不 `rm -rf target`（开发缓存，`disk-guard` 会按门限处理，手工删会白跑一轮构建）；
4. 不在发布窗口内并发跑全量 `cargo build --release`（`build-prod-mac.sh` 与 `build-release.sh` 共用 target，锁已由脚本持）。

建议的开发姿势：`~/topems` 继续作为开发树（它当前停在 `chore/ci-push-subset-20261207`，分支状态不影响生产）；要基于主干开发就另开 worktree：

```bash
git -C ~/topems fetch origin
git -C ~/topems worktree add ~/ws/topems-main origin/main
```

## 5. 发布流程（v3 标准动作）

```bash
# air 侧
cargo build --release -p topems-server
# 打包：/tmp/relN/topems-server-<commit>-<ts>/ {topems-server, VERSION}
shasum -a 256 topems-server-<commit>-<ts>.tar.gz > ....sha256
scp 两个文件 → topems-prod:~/topems/releases/

# xingzhai 侧（唯一安装入口）
./scripts/release/install-release.sh ~/topems/releases/topems-server-<commit>-<ts>.tar.gz
```

## 6. 遗留与待办

- xingzhai 的 `~/topems` 仍停在 `chore/ci-push-subset-20261207`（`8928c60fa`）。不影响生产，但若在那棵树上开发会基于旧代码——按第 4 节开 worktree 即可。
- `~/topems` 还有一批未跟踪的历史 csv/md 与 `.stash-archive/`，属他人工作产物，未处理。
- 一个约 2 天 19 小时的孤儿 `(topems-server)` 进程，不占端口，下次重启自然消失。
