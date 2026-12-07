# 两台机器发布环境核查（2026-12-08 06:10）

发布 `2ca3c6f0c` 前后对「本机构建端」与「xingzhai 安装端」做了一次只读核查，结论如下。核查只读，未改动机器状态；唯一写入是这次发布本身及其台账。

## 一、本机（MacBook Air，构建端）

- 仓库 `/Users/air/TOPEMS`，分支 `main-20261207`，构建基线 `2ca3c6f0c`；工作区只有 `.shots/` 未跟踪，无脏改动。
- 工具链 `cargo/rustc 1.98.0-nightly`，`--release` 产物 330MB，arm64。
- 构建耗时 7m40s，1 个既有 linker warning，与历史一致。
- 本次发布的 /tmp 临时目录 `rel13`，包 87MB，sha256 `4ee3617…`。

## 二、xingzhai（生产机，安装端）

- 服务 `com.topems.server`，端口 8099 监听 `127.0.0.1`，当前二进制 `bin/topems-server`（06:05 替换，sha256 `d2d184ae…`）。
- 回滚锚点 `bin/topems-server.prev` = `693e93def`（mtime 05:39，`cp -p` 保留原时间戳）。
- `install-release.sh` 六步齐全，且**已有发布互斥锁** `scripts/release/release-lock.sh`：拿不到锁直接 `exit 3`，不会排队、不会互相覆盖；本次日志首行 `lock acquired: … (pid 21426)`。
- DSN 断言走 Keychain 分支，取到 `topems_prod`；探针 BFF=200 / nginx=200 / menu=0。
- 留痕三处都已写：`RELEASES.md`、`ops/release-ledger.jsonl`（commit `2ca3c6f0c`）、`bin/topems-server.sha256`；`deploy-registry.tsv` 已手工补一条。

## 三、发现的隐患（按优先级）

**1. 生产仓库不在主干上，且落后很远（高）**

`~/topems` 的 HEAD 是 `chore/ci-push-subset-20261207`（`8928c60fa`，#565，12-07），相对 `origin/main` 落后 14 个 commit。生产机上曾有 `target/` 与 `releases/build-*.log`，说明在那里本地构建过。若继续在 xingzhai 上构建，产出的二进制对应旧代码，而 `VERSION` 里的 `commit=` 会写出旧 commit —— 排查时无法区分。

处置：要么把 `~/topems` 切回 `main` 并 ff，要么约定「只在构建端出包，生产机只安装」。后者已经实际执行，建议固化为唯一路径。

**2. 生产仓库有一份重号迁移（中）**

未跟踪文件 `database/migrations/20261208080000_finance_ar_ap_table_comments.sql`，内容与仓库已应用的 `20261208070000_finance_ar_ap_table_comments.sql` 完全一致，只是编号不同。它是当时 `apply-pending.sh` 判 pending 0 后手工 `psql -f` 用的版本。若哪天被纳入仓库或扫进账本，会重复执行 COMMENT（幂等无害），但会打乱迁移编号顺序、让账本出现两条同义记录。

处置：确认无用后删除该本地文件；仓库侧编号 `20261208070000` 为准。

**3. `ops/release-ledger.jsonl` 工作区是脏的（低）**

+1 行是 05:39 那次部署的正常追加，但没有提交。脏工作区会让后续 `git pull --ff-only` 失败。若不在生产机构建，影响很小；如果需要 pull，先提交或还原这一行。

**4. 发布目录与备份堆积（低，需定期清）**

`releases/` 下 44 个 `topems-server*` 条目（包 + 解包目录）共 5.9G，`bin/` 下 6 个 `.bak` 二进制共 2.1G；根盘 228G 用 13G、剩 74G，短期不紧张。`releases/` 里还残留一个裸 `topems-server` 目录和多个 `build-*.log`，且存在非本线 commit 的包（`c4d44ab8b` / `fe8da2ded` / `f383c98ae`），说明历史上确实有多条手工构建/发布线。

处置：保留最近 3~4 个包即可，`.bak` 只留最近两个；清理前先确认 `.prev` 与 ledger 指向的版本不要删。

**5. 一个孤儿进程（低）**

`ps` 里有一个 `(topems-server)` 进程，etime 约 2 天 19 小时，不占 8099 端口，属残留（lsof 看不到监听）。不处理也不影响服务；下次重启/重启机器后会消失。

**6. 生产机上有另一个 Agent 会话在跑（需协调，非配置问题）**

核查时观察到 `MCP_VM_CONVERSATION_ID=38458636709387522` 的会话正在对 8099 做 health 检查，同机并行会话存在。互斥锁能挡住并发安装，但台账、文档可能被两边各写一份 —— 发布前确认没有另一条线在发，是最省事的办法。

## 四、结论

安装侧配置是健康的：互斥锁、sha 校验、arm64 校验、`.prev` 备份、adhoc 重签、DSN `_prod` 断言、120s 探针窗口、三处留痕都在，且有自动回滚。真正的风险不在「脚本少了一步」，而在**生产机本身也是一台可构建的仓库工作台**：分支旧、重号迁移、脏台账、多条历史构建线。把 xingzhai 降级为「只安装」是成本最低的收敛。
