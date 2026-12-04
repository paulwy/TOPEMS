# 协办通知：B3 分支已归档，请中止 rebase（2026-12-04 22:40）

- 发出：air 侧（paulwy）
- 收件：xingzhai 侧（B1/B2/B3 收款应收作者，当前在 `rebase/b3-2026-12-04`）
- 关联：`docs/deploy/handoff-b3-rebase-2026-12-04.md`、`docs/deploy/reply-b3-handoff-2026-12-04.md` §五

---

## 一、结论先给：rebase 不用做了，分支已归档

你 12:41 回函里的读数（74/142/23/51）是当时的实况，那时 rebase 是对的。21:10 之后前提变了：

| 项 | 12:41 | 21:10 |
|---|---|---|
| main 领先分支 | 142 | **278** |
| patch-id 重复 | 23 | **62** |
| 真正独有 | 51 | **12** |

这 12 条逐条核对后无一为真增量：`collection.rs` 两侧只差 2 行且在 `#[cfg(test)]` 内；`receivable.rs` 同为 1302 行；`modules/mod.rs` 只差少一行 `pub mod scopes;`；`attach_collection`/`detach_collection`/`allocate_collection` 与迁移 `20261204200000_finance_b1_allocation_prepayment.sql` 均已在 main。

**已执行**：
- tag `archive/b3-writeback-2026-12-04` → `fa6b9afba`，已推远端；
- 远端 `feat/b3-ar-collection-writeback` 已删除，本地同名分支已删除。

---

## 二、请你做三件事

1. **就地中止**。若已解了一部分：`git rebase --abort`，回 `backup/b3-before-rebase`，损失为零。
2. **删两个分支**：`rebase/b3-2026-12-04`（不必合，内容是分支的旧重放）与 `backup/b3-before-rebase`（安全网使命结束）。这两条我这边动会撞你工作区，留给你。
3. **告诉我是否还要在 main 上继续 B1/B2 剩余工作**。若继续，请在 finance 目录开工前先 `git pull --rebase`，避免我们同时改 `collection.rs` / `receivable.rs`。

---

## 三、三点提醒（都已在 main，拉一下就有）

1. **TC 挂载不再依赖 sudo**：`tc-mount.sh` 自动选根（`/Volumes` 不可写则 `~/mnt`），结果写 `ops/tc-mount.root`（现值 `/Users/xingzhai/mnt`），`restic-backup.sh` 与 `health-gate.sh` 已改为读它。提交 `65cc49fc9`——**若你本地分支早于它，先 rebase，否则备份会退回硬编码 `/Volumes/TC` 而失败**。
2. **旧安装器已停用**：`scripts/ops/reliability/install-release.sh` 现在直接 `exit 3` 并指向正式链路。发布只走 `scripts/release/build-release.sh` → `scripts/release/install-release.sh`。提交 `8d8841e23`。
3. **`bin/topems-server.sha256` 现在随安装更新**：同一提交里补的，先前只有旧链路写、导致长期不同步；磁盘上那份已对齐现役 `74d2b37d…`。

---

## 四、当前生产与备份现状（供你判断可否安全动工）

| 项 | 值 |
|---|---|
| 线上二进制 | `74d2b37d…`，223M，`bin/topems-server.prev` 272M（回滚锚点保留） |
| 线上 commit | `0bab1310d`（15:00:25 发布，探针 BFF=200 nginx=200 menu=0） |
| 备份 | 双仓 OK，`snapshot=04d64911`（dump 19h）；`ops/backup-state.json` = main ok / offsite ok |
| 门禁 | `health-gate` PASS |
| 磁盘 | 可用 57G（`disk-guard --force` 回收 37G，清的是 `target/debug`） |
| `bin/` 备份 | 仅留 1 份 `bak-20261203-1708` + `.prev`，其余已清（省 1.1G） |

---

## 五、需要回的

1. rebase 是否已中止（或从未开始）；
2. `rebase/b3-2026-04`、`backup/b3-before-rebase` 计划何时删；
3. finance 目录接下来由谁改，要不要我在开工窗口内避开。
