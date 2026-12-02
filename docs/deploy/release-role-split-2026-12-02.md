# 发布流程重排（v2）：xingzhai 出包 / air 退出发布链路

> 制定时间：2026-12-02
> 修订原因：三条前提变化——① 不启用 CI 出包；② xingzhai 同时是开发机；③ 要避免冲突与磁盘浪费。
> 与 v1 的差别：v1 假设 xingzhai 是纯运行机，因此让 air 出包以保住"生产机纯度"。前提②成立后这条论据消失，且 air 磁盘已 91%、xingzhai 常开机且内存更大——**构建者改为 xingzhai**。

## 1. 角色重新划分

| 角色 | 机器 | 职责 | 关键约束 |
|---|---|---|---|
| 集成线 + 构建 + 运行 | xingzhai | 持有 main 线、推送 origin、出包、安装、重启、探针、记录 | 出包**只在分离工作树 + 固定 commit** 进行，绝不在脏工作树里 |
| 开发 + 抽验 | air | 特性分支开发、门禁自查；不参与常规发布 | 不产出发布包；必要时用同一 commit 抽样复核行为 |

**唯一真源不变**：任何时刻，线上二进制必须能反查到 `origin/main` 上的一个 commit 和一套钉版工具链。变的只是"谁来编"。

## 2. 为什么不选 air 出包（三条前提下的算术）

| 约束 | 对 air 出包的影响 |
|---|---|
| 不启用 CI | air 成为唯一构建点 → 笔记本合盖/不在场即无法发布，且它的 target 会被并发清理波及（12-02 已发生一次，白跑 30 分钟） |
| xingzhai 也开发 | 生产机已有源码与工具链，"把编译器挡在运行机之外"这个理由不再成立，air 出包失去主要论据 |
| 省磁盘 | air 只剩 42G（91%），要出包得再养一份 target（10–12G）；而 xingzhai 出包可与开发共用同一份 target，**零增量磁盘** |

换句话说：前提②把 v1 的核心收益拿掉了，前提③又正好命中 air 的短板。**构建者放 xingzhai 是这三条约束下的最优，不是妥协。**

## 3. 隔离手段：从"机器隔离"降级为"工作树隔离"

这是本方案最需要盯住的地方。生产与构建同机后，靠三件事挡住互相污染：

1. **分离工作树**：发布构建固定在 `/Users/xingzhai/topems-release`（`git worktree add --detach <sha>`），与开发树 `/Users/xingzhai/topems` 物理分开。开发树爱怎么脏怎么脏，构建树永远等于某个已推送 commit。
2. **共用 target**：`CARGO_TARGET_DIR=/Users/xingzhai/topems/target`，开发构建与发布构建共用一份依赖缓存 → 磁盘零增量（满足约束③）。代价是切换 commit 时工作区 crate 会重编，依赖不重编，实测多花几分钟。
3. **串行锁 + 资源限流**：构建期用 `flock` 互斥，`cargo build -j 6`（10 核留 4 核给服务），发布窗口优先选低峰。构建期间跑一次 `/health` 对照，若探针异常立即中止。

**明说代价**：构建期间 CPU 与磁盘 IO 会挤压线上服务，这是"开发+运行同机"的固有成本，挡不干净，只能限流与错峰。

## 4. 产物契约（同 v1，仅去掉跨机传输）

```
/Users/xingzhai/topems/releases/topems-server-<commit>-<ts>.tar.gz
├── topems-server
├── VERSION        # commit / arch / built / toolchain / profile
└── README.txt
+ .sha256
```

`VERSION` 必须含 toolchain 行，因为 xingzhai 上同时存在 Homebrew `cargo 1.95` 与 rustup `1.98-nightly`——**PATH 上 Homebrew 排在前面**，不显式指定就会静默用错版本。这是本次必须写死的一条。

## 5. 构建脚本改造（在 xingzhai 上）

| # | 动作 | 验收 |
|---|---|---|
| A1 | 脚本内**绝对路径**调用 `/Users/xingzhai/.cargo/bin/cargo`，并在构建前断言 `cargo --version` 含 `nightly-2026-07-01` 对应版本 | 人为把 PATH 指向 Homebrew 时仍取到钉版；版本不符 `exit 2` |
| A2 | 构建前断言 release 工作树 `git rev-parse HEAD == <待发布 sha>` 且 `git status --porcelain` 为空 | 脏树直接拒绝 |
| A3 | 构建前断言该 sha 存在于 `origin/main`（`git merge-base --is-ancestor <sha> origin/main`） | 未推送提交无法出包 |
| A4 | 共用 `CARGO_TARGET_DIR`，不新建第二份 target | 构建后 `du -sh target` 无台阶式增长 |
| A5 | 磁盘水位门禁：`< 20G` 拒绝构建并告警 | 低水位被拦 |
| A6 | 保留最近 2 个包，更早自动清理 | `releases/` 稳定在 ~500MB |
| A7 | `VERSION` 写 toolchain + profile | 拆包可见 |

## 6. 安装与回滚（同 v1 的 B 包，不变）

`install-release.sh`：校验 sha256 → 备份 `bin/topems-server.prev` → 替换 → `launchctl kickstart -k gui/$(id -u)/com.topems.server` → 三项探针（BFF `/health`、nginx `/health`、`audit_menu_consistency.py`）→ 追加 `releases/RELEASES.md`。

回滚一条命令：`cp bin/topems-server.prev bin/topems-server && launchctl kickstart -k ...`，< 60s。

## 7. 冲突治理（两机都开发时的真问题）

| 冲突类型 | 规则 |
|---|---|
| 分支分叉 | **xingzhai 独占 main 线并负责推送**；air 的特性分支必须先 rebase 到 `origin/main` 再开 PR，不得反向强推 |
| worktree 被回收 | 剔除 reaper 对 `topems-release` 的清理资格（保留目录加白名单），或把 reaper 判据从"24h 无改动"改为"无进程且非 release 目录" |
| target 被清理 | **禁止 `rm -rf target`**；磁盘清理只允许动 `~/.cargo/registry/cache`、旧 release 包、空闲 worktree |
| 构建互斥 | `flock target/.release.lock`，发布构建与开发构建串行 |
| 同一 commit 两处编 | 禁止；air 若需抽验，必须显式声明为"抽验"并使用临时 target，事后删除 |

## 8. 磁盘预算（约束③的落地）

| 项 | 现状 | 目标 |
|---|---|---|
| xingzhai `target/` | ~10–12G（单份，共用） | 维持单份，做水位监控 |
| xingzhai `releases/` | 现存旧包堆积 | 保留 2 个，其余自动清 |
| air `target/` | 自有开发用，不再叠加发布用 | **省下 10–12G** |
| air `~/topems-release/` | 已在 12-02 清空 | **退出发布链路，目录不再维护**（省 0.5–1.5G） |

净效果：air 释放 10–13G（它正是最紧张的那台），xingzhai 磁盘零增量。

## 9. 执行顺序

```
① A1–A7（xingzhai，改脚本，不执行构建）
② 零变更重发：用当前运行的 commit 走一遍新通道
   （验证校验/备份/替换/重启/探针/记录/回滚，风险≈0）
③ 下次真实发布走新通道
④ air 侧：删除 ~/topems-release 与发布相关脚本引用，避免两处都能出包
```

前置闸门：生产仓工作区干净、无并发 clippy/构建、HEAD 已推送至 `origin/main`、24h 内有数据库备份。

## 10. 遗留风险

- **构建与运行同机**：发布窗口内的性能抖动无法完全消除，只能限流错峰。若将来线上 SLA 收紧，这是第一个该被拆开的耦合。
- **工具链双份共存**：Homebrew 与 rustup 并存是本次 282MB/211MB 差异的根源，A1 只能"绕开"，治本要卸载 Homebrew 版 cargo 或在其外层加 wrapper 拒绝。
- **可复现性仍是软保证**：未做 `--locked --offline` 与 `SOURCE_DATE_EPOCH`，同一 commit 两次构建不保证字节一致，只保证 VERSION 可追溯。

## 11. 执行结果（2026-12-02 11:39 首次走通）

**状态：工作包 A/B 全部闭环，首次正式发布已完成。**

| 项 | 结果 |
|---|---|
| 出包机 | xingzhai（`/Users/xingzhai/topems-build` 构建树 + 共用 `target`） |
| 目标 commit | `3b4c5e538`（`origin/main`） |
| 构建耗时 | 15m48s（`-j 6`，thin LTO） |
| 产物 | `releases/topems-server-3b4c5e538-20261202-113343.tar.gz`，79M |
| sha256 | `94d784eabbcb655d0ced1fe154004fbe6bc64b2628a249a83e7b02e293c1b039` |
| 安装后二进制 | 226.8M（打包阶段 `strip -x`），PID 58867 @ 11:39:11 |
| 探针 | 8099/health 200、api/v1/health 200、https/localhost/health 200、menu-gate exit 0 |
| 留痕 | `releases/RELEASES.md` 首条已写入，回滚锚点 `bin/topems-server.prev`（10:44 版） |
| air 侧 | `~/topems-release` 已删除，彻底退出发布链路 |

### 11.1 阻断构建的真实根因（与 zeroize 版本无关）

首次构建反复在 `zeroize` → `serde` → `tracing` 报 `E0463 can't find crate for *_derive`。
把 verbose 实参拉出来才看清：报错原文是 **`mis-aligned LINKEDIT string pool`**，即 proc-macro
的 `.dylib` 本身是非法 Mach-O，`--extern` 自然加载不到。

根因链：

1. `-C strip=symbols` 会**同时作用于 proc-macro 的 dylib**，剥完的 Mach-O 在 macOS 26 上不合法；
2. 该参数来自 **用户级 `~/.cargo/config.toml` 的 `[profile.release] strip = true`**；
3. **用户级 profile 的优先级高于项目 `Cargo.toml` 与项目 `.cargo/config.toml`** —— 所以只在仓库里把
   release 改成 `strip = "none"` 完全无效，实测实参依然带 `-C strip=symbols`；
4. air 之所以能编过，只是因为它没有 `~/.cargo/config.toml`。

> 仓库 2026-11-17 的注释记录过同一个坑，但当时只修了 `[profile.dev]`，且误以为"release 不受影响"。

### 11.2 最终修法（三处，缺一不可）

1. 用户级 `~/.cargo/config.toml`：`[profile.release] strip = "none"`（**决定性**，已带注释说明优先级）；
2. 项目 `Cargo.toml` 与 `.cargo/config.toml`：release `strip = "none"`（保证新机器开箱可用）；
3. `build-release.sh`：打包时对**最终二进制**单独 `strip -x`，体积从 282M 降到 226.8M，不影响可回溯。

另：`target/release/deps/*.dylib` 里的历史损坏产物必须显式删除，否则 cargo 认为新鲜、不会重编。

### 11.3 对角色契约的补充

- 发行链路的**正确性前提是"构建机的全局 cargo 配置受控"**，不只是仓库内配置。新机器接入前必须核对
  `~/.cargo/config.toml` 的 `[profile.*]`；已固化为脚本 **A0 前置断言**（`9552f5df0`）；
  负向用例已验：用户级 release strip 非 none 时 exit=2 并给出改法。
- 共用 `CARGO_TARGET_DIR` 在 strip 参数变更时会触发全量重编（本次 15m48s 即含全量），属预期成本。

### 11.4 磁盘收口（12-02 11:48）

| 项 | 处理 | 结果 |
|---|---|---|
| `target/debug` | 删除（49G，`incremental` 已为 0） | 17s 完成，未影响运行中服务 |
| `target/release` | 保留 | 4.6G，发布共用缓存 |
| 解包残留目录 | 随 `disk-guard --force` 清理 | 回收约 1G |
| 磁盘水位 | 143G used / 59G 可用（71%） | **96G used / 106G 可用（48%）** |
| `com.topems.disk-guard` | 发现脚本文件不存在、长期空跑失败 | 已补齐 `scripts/ops/reliability/disk-guard.sh`（`ff7ef7d06`），kickstart 验证 err 为空 |

disk-guard 的取舍：可用 <20G 才动手；只清 cargo 下载缓存（30 天未访问）、旧发布包（保留 2 个）、
解包残留、旧构建日志；`target/debug` 仅 >25G 且无 cargo 进程时才清；`target/release`、`bin/`、
`backups/`、`topems-build` 永不触碰。支持 `--dry-run`。

> 这同时解释了 12-02 上午那次"构建跑到一半 `target/` 被删"的事故：守护作业本身是坏的，
> 实际动手的是人工 `rm -rf`。以后磁盘压力由脚本按门限处理，不再靠人拍脑袋删目录。

### 11.5 air 侧能力收口（12-02）

air 上已无任何发布产物（`~/topems-release`、tar.gz 均不存在），保留与否逐项定：

| 对象 | 处置 | 理由 |
|---|---|---|
| `scripts/release/build-release.sh`（11-14 air 版） | **加拒绝守卫**（非发布机 exit 3，已实测） | 留痕即可，绝不能再出包，否则又会两处出包、commit 错位 |
| `docs/deploy/release-pipeline.md` | **顶部标废弃**，指向本文 | 防止有人照着"air 构建"的旧流程操作 |
| 本文（角色切分方案） | 保留 | 决策 + 根因 + 执行记录，下一个人接手的第一入口 |
| 安装/回滚脚本 | 不在 air 落地 | 只在 xingzhai，air 无 `install-release.sh` |
| `~/topems-release`、包 | 已删除 | 无残留 |

未提交说明：air 仓当前在特性分支 `fix/web-follow-light-contrast`（领先 46 / 落后 1083，且有大量他人未提交改动），
上述两处收口只落在工作区、未提交，避免污染他人分支；合入 main 时随下次同步带过去。

补充核对（reaper 的真实作用域）：

- air 的 `net.topmap.topems-worktree-reaper` 只处理 `git worktree list` 里的工作树（有进程或 24h 内有改动则保留，
  删除前先归档提交），**不碰普通目录**，所以 `~/topems-release` 不是它删的——那次确实是人工 `rm -rf`。
- xingzhai 侧**没有** reaper/clean 类作业，`target/` 与 `topems-build` 不会被自动清掉；磁盘压力现在由
  `disk-guard.sh` 按门限处理。
- 结论：§7 "剔除 reaper 对 topems-release 的清理资格" 这一条**已失效**（air 上已无该目录），不必再改 reaper 配置。
