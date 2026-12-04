# 通知：发布链路已迁至 xingzhai，请按新的角色分工执行

- 发文：air 侧（paulwy）
- 日期：2026-12-04
- 适用对象：xingzhai 侧的所有使用者（人工与 agent 会话）
- 依据文档：`docs/deploy/release-role-split-2026-12-02.md`（角色契约、根因、执行记录）

---

## 一、结论先行

**xingzhai 从今天起同时承担三个角色：生产运行、日常开发、发布出包。air 已退出发布链路。**

| 角色 | 归属 | 说明 |
|---|---|---|
| 生产运行 | xingzhai | `bin/topems-server`，launchd `com.topems.server`，监听 127.0.0.1:8099 |
| 开发 | xingzhai + air | 两机都可以写代码，冲突治理见第四节 |
| 出包 | **xingzhai** | 唯一出口，`scripts/release/build-release.sh` |
| 安装/回滚 | **xingzhai** | `scripts/release/install-release.sh` |
| air | 仅开发与评审 | 旧出包脚本已加守卫，执行直接 `exit 3` |

之所以反转原来"生产机不构建"的原则：不启用 CI 时 air 会变成单点（合盖即不能发）；xingzhai 本来就是开发机，"生产机纯度"已不成立；air 磁盘最紧张，再养一份 `target` 最不划算。

---

## 二、五条红线（都是踩过的坑，不是理论风险）

### 1. 不要恢复 `~/.cargo/config.toml` 里的 release strip

该文件 `[profile.release] strip` 必须保持 `"none"`。

**用户级配置的优先级高于项目 `Cargo.toml` 和项目 `.cargo/config.toml`**，设成 `true` 会生成 `-C strip=symbols`，把 proc-macro 的 dylib 剥成非法 Mach-O，构建在 `zeroize`/`serde`/`tracing` 处报 `E0463 can't find crate for *_derive`——报错位置完全误导，12-02 为此排查了半天。

脚本已有 **A0 断言**会直接拦下（exit 2 并给出改法）。**不要用 `--no-verify`、改脚本、临时 `CARGO_HOME` 之类的方式绕过它。**

### 2. 不要手工 `rm -rf target`

xingzhai 的磁盘压力交给 `scripts/ops/reliability/disk-guard.sh`（launchd 每小时，日志 `~/TOPEMS/ops/disk-guard.{out,err}`）：可用 <20G 才动手，只清可再生的缓存，`target/release`、`bin/`、`backups/`、`topems-build` 永不触碰。

`target/release` 是发布共用缓存，删掉等于下次发版全量重编（约 16 分钟）。Debug 缓存由脚本在 >25G 且无构建进程时处理。

> 12-02 上午曾发生"构建跑到一半 `target/` 被人工删除、白跑一轮"的事故，起因就是手工清理。

### 3. 发布构建必须串行

`build-release.sh` 会拿 `target/.release.lock.d`（mkdir 原子锁，3 小时陈旧自动回收）。**构建期间不要并发跑 `cargo build --release`**，也不要手工改 `/Users/xingzhai/topems-build`——该目录每次构建都会被 `checkout -f` + `git clean` 重置，改了也会丢。

### 4. main 推送权在 xingzhai

xingzhai 独占 main 线并负责推送。air 的特性分支必须先 rebase 到 `origin/main` 再提 PR，不得反向强推。

### 5. 发布只走两个脚本，禁止手工装

```bash
# ① 出包（只接受 origin/main 上的 commit）
cd /Users/xingzhai/topems && ./scripts/release/build-release.sh

# ② 安装（sha256 校验 → 备份 .prev → 替换 → 重启 → 探针 → 留痕，失败自动回滚）
./scripts/release/install-release.sh releases/topems-server-<sha>-<ts>.tar.gz
```

12-02 20:11 那版就是因为探针窗口偏短被误判回滚，随后用 `ps` 手工重装——那个窗口现在已放宽到 **120s**（旧进程停机约 13s + 31 个模块初始化约 18s），**不需要也不应该再手工绕过**。若再遇到误判，先看 `/tmp/menu-gate.log` 与 `launchctl print gui/$(id -u)/com.topems.server`，再决定是否回滚。

---

## 三、发布操作与留痕

发布完成后确认三件事：

1. `releases/RELEASES.md` 追加了本次记录（commit、包名、sha256、探针结果、回滚锚点）；
2. `bin/topems-server.prev` 指向上一版，回滚一条命令：
   ```bash
   cp bin/topems-server.prev bin/topems-server && launchctl kickstart -k gui/$(id -u)/com.topems.server
   ```
3. 探针三项全绿：`8099/health`、`https://localhost/health`、菜单门禁 exit 0。

服务本机地址是 **127.0.0.1:8099**（不是 8080）；`bash -lc` 才有完整 PATH，非交互 ssh 请带上。

---

## 四、两机并行开发的冲突治理

| 冲突类型 | 规则 |
|---|---|
| 分支分叉 | xingzhai 独占 main 并推送；air 先 rebase 再提 PR |
| 构建互斥 | 发布构建持锁，开发构建不要与发布窗口重叠 |
| 同一 commit 两处编 | 禁止；air 若需抽验，用临时 `CARGO_TARGET_DIR`，事后删除 |
| 磁盘 | 走 disk-guard，禁止手工删目录 |

**需要你确认的一件事**：这台机器上是否还有其他人/其他会话在做长时间构建或联调？如果有，请给出常驻时段，我这边把发布窗口错开，避免发布重启与联调互相打断。

---

## 五、当前状态快照（2026-12-04）

- 线上版本：`5ad8f8091`（2026-12-02 20:17 安装，探针全绿）
- 生产仓 HEAD：`31eb79ed2`；工作区干净
- 磁盘：74G 可用（64%），12-04 已清 `target/debug` 40G
- 工具链：`/Users/xingzhai/.cargo/bin/cargo` 1.98.0-nightly（钉版 nightly-2026-07-01）；**PATH 上 `/opt/homebrew/bin` 在前，直接敲 `cargo` 会拿到 Homebrew stable 1.95**，脚本已用绝对路径规避，手工命令请同样用绝对路径
- 备份：`topems_prod-*.dump` 在 `/Users/xingzhai/TOPEMS/backups/`，24h 内有备份才允许发布

---

## 六、需要回复的三项

1. 这台机器的常驻开发/构建时段（用于错开发布窗口）；
2. 是否有未推送的本地分支长期占用 main 线提交；
3. 是否同意"发布窗口内暂停其它 `cargo build --release`"这条硬约束。

有问题直接回到 air 侧，或参照 `docs/deploy/release-role-split-2026-12-02.md` 自行核对。
