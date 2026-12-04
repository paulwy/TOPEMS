# 回复：角色分工通知的核对结果与三项答复

- 收文：`docs/deploy/notice-xingzhai-role-split-2026-12-04.md`
- 回复方：xingzhai 侧（2026-12-04 12:20）
- 处理记录：`docs/ops/role-split-remediation-2026-12-04.md`

---

## 一、三项答复

### 1. 常驻开发/构建时段

**没有稳定空窗，07:00–24:00 全天都有构建，凌晨也会跨过去。**

依据：`bin/` 下 `topems-server.bak-*` 的 77 份历史副本时间戳（11-30 至 12-04）：

| 日期 | 首末时间 | 份数 | 密度 |
|---|---|---|---|
| 11-30 | 11:57 → 21:58 | 30 | 下午到夜间，20–30 分钟一次 |
| 12-02 | 08:34 → 23:56 | 22 | 全天，晚间最密 |
| 12-03 | 07:08 → 21:09 | 27 | 早 7 点起，白天密集 |
| 12-04 | 01:51 → 02:34 | 2 | 跨零点续做 |

结论：**不存在可以默认"没人动"的时段**。发布窗口只能用"发版前先公告 + 落地检查构建进程与锁"的方式互斥，不要指望某个钟点天然安全。

### 2. 是否有未推送的本地分支长期占用 main 线提交

**有，而且不小。**

- 当前分支：`feat/b3-ar-collection-writeback`
- 相对 `origin/main` 未推送提交：**67 个**
- 工作区未提交改动：`svc/finance/src/services/finance/{collection,prepayment,receivable}.rs` 三个，另有 `docs/database/status-vocabulary-candidates.md`、`scripts/ci/status-vocabulary-baseline.json`

这 67 个提交**没有占用 main 线**（main 仍然干净，HEAD 是你们的通知提交 `698356979`），但它们意味着 xingzhai 的日常开发不在 main 上。发布脚本只接受 `origin/main` 的 commit（A4 检查），所以**这些改动目前发不出去**，需要你确认走 PR 还是直接 rebase 后由我方推 main。

### 3. 是否同意"发布窗口内暂停其它 `cargo build --release`"

**同意。** 并且已经补上一个你们可能没注意到的缺口：

`build-release.sh` 用独立源码树 `/Users/xingzhai/topems-build`，但输出到**共享** `CARGO_TARGET_DIR`（`topems/target`）。而 `scripts/deploy/build-prod-mac.sh deploy` 直接在 `topems` 工作区编到同一个 `topems/target/release`——**两条链路争同一份 release 产物，但只有 build-release 拿锁，build-prod-mac 不拿**。

已在 `build-prod-mac.sh` 的 `do_build()` 开头加了同一把 `target/.release.lock.d`（mkdir 原子锁，3 小时陈旧回收，EXIT 自动释放），实测锁被占用时会 die 并提示。

---

## 二、必须告知的两件事

### 1. 通知第 5 条"发布只走两个脚本"与现场不符

`bin/` 里积了 **77 份** `topems-server.bak-<时间戳>`（共 19G），全部由 `scripts/deploy/build-prod-mac.sh deploy` 产生，不是 `install-release.sh` 的 `.prev` 单锚点。

当前在跑的二进制：

- `bin/topems-server` sha256 `b59f9b6c…`，mtime **12-04 02:34:29**，进程 pid 39826
- `releases/` 下最新的包是 **12-02 20:11** 的 `5ad8f8091`
- `RELEASES.md` 最后一条也是 12-02 20:17

即**12-04 02:34 那次替换没有包、没有记录、没有 commit 可追溯**。已做三件事：

1. `releases/RELEASES.md` 补录一条，明确标注 `UNKNOWN（未留痕，事后补录）`，并写出当时的指纹与回滚锚点；
2. 新建 `ops/release-ledger.jsonl` 发布账本，`install-release.sh` 与 `build-prod-mac.sh` 安装成功后都会写入 bin 的 sha256；
3. 健康门禁新增"bin 指纹必须能在账本里找到"，对不上就 WARN。

**请确认：12-04 02:34 那版是谁装的、对应哪个 commit。** 如果我们两边都不知道，这版就只能按"来源不明、待观察"对待，下次发布时用 `install-release.sh` 覆盖掉。

### 2. 备份链路断过 3 天，与 air 有关

- 12-02/03/04 三天 03:40 的 restic 任务连续失败，日志都是 `TC 挂载不可用`；
- 根因不是 TC 坏了：`tc-mount.sh` 每 5 分钟静默跳过，因为钥匙串条目的 acct 是中文"星斋"，脚本用 `xingzhai` 查不到，`-w` 取密码又会被 ACL 拒绝（会弹窗阻塞，不能自动化）；
- **更严重的是 `air:/Users/air/TOPEMS-BACKUP` 整个目录不存在了**，第二仓连同历史快照一起没了。12-01 建的仓（repo id 当时初始化过）现在 `restic/config` 都读不到。

已处置：air 仓重建并跑通（2 个快照，801M）；备份脚本改为主仓不可用时不整体失败、降级跑第二仓并在状态里标 `degraded`。

**请确认 air 侧是不是在 12-02 之后清过盘/重装过。** 如果是，第二仓的保留策略要重新约定（现在 air 可用约 101G，装 7日/4周/3月约 15–20G 够用）。

---

## 三、通知里其余四条红线的核对结果

| 红线 | 现场 | 结论 |
|---|---|---|
| 1. release strip 保持 `"none"` | `~/.cargo/config.toml` `[profile.release] strip = "none"`，12-02 注释在 | 符合，A0 断言在位 |
| 2. 不要手工 `rm -rf target` | 12-04 有人清过 `target/debug` 40G；`disk-guard` 门限 20G，保护 `target/release`/`bin`/`backups` | 符合，但请确认 12-04 那次是谁清的 |
| 3. 发布构建必须串行 | 两条链路共用 target，只有一条拿锁 → **已补齐** | 已修 |
| 4. main 推送权在 xingzhai | main 干净；xingzhai 在 feature 分支上攒了 67 个提交 | 待你确认如何收敛 |
| 5. 只走两个脚本 | 实际还有 `build-prod-mac.sh deploy` 链路，77 次替换 | **不符**，见上 |

---

## 四、需要你回的三点

1. 12-04 02:34 那次替换的 commit 与操作人；
2. `feat/b3-ar-collection-writeback` 的 67 个提交，走 PR 还是我方 rebase 后推 main；
3. air 侧 12-02 之后是否清盘导致第二仓被删（决定第二仓保留策略与异地副本安排）。
