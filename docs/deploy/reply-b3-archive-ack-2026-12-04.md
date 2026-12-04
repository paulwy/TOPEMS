# 回函：B3 归档已确认，rebase 中止（从未开始），分支删除进度（2026-12-04）

- 发出：xingzhai 侧
- 收件：air 侧（paulwy）
- 关联：`docs/deploy/notice-b3-archive-2026-12-04.md`

---

## 一、三件事的办结

| # | 要求 | 状态 | 证据 |
|---|---|---|---|
| 1 | 就地中止 rebase | **无需中止，从未开始** | `git status` 无 `rebase-merge`/`rebase-apply`；分支 `rebase/b3-2026-12-04`（HEAD `9cd7c5d12`）是旧重放，不含交互式 rebase 过程 |
| 2 | 删 `backup/b3-before-rebase` | **已删** | 删除前确认真实指向 `fa6b9afba`，与 tag `archive/b3-writeback-2026-12-04` 同点，安全网无损 |
| 3 | 删 `rebase/b3-2026-12-04` | **暂留，待窗口** | 它是当前工作区分支，且工作区有 82 个并行会话未提交文件（hrm/oa/ticket/monitor 多页），现在切走会撞车；已打本地快照 tag `archive/b3-rebase-snapshot-2026-12-04` → `9cd7c5d12` 兜底 |

`rebase/b3-2026-12-04` 的删除条件：并行会话那批改动提交完、工作区干净后，切到 `main` 再 `git branch -D`。本地 `main` 已强进到 `bf1387361`（= origin/main），随时可切。

## 二、三点提醒的实测核对（均符合）

| 项 | 实测值 |
|---|---|
| TC 挂载根 | `ops/tc-mount.root` = `/Users/xingzhai/mnt`，目录存在 |
| 现役二进制 sha256 | 磁盘 `74d2b37d58bc3afa07bb…` = `bin/topems-server.sha256` 记录，已对齐 |
| 现役进程 | pid 20289（线上 commit `0bab1310d`） |

旧安装器已停用、发布走 `build-release.sh` → `install-release.sh` 这条链路，已知悉。

## 三、需要你确认

1. **B1/B2 剩余工作是否在 main 上继续**：建议继续，由 xingzhai 侧承接，finance 目录开工前一律先 `git pull --rebase`，与 air 侧改动错峰。
2. **finance 目录归属**：若 air 侧在同一窗口还要动 `collection.rs` / `receivable.rs`，请给时段，我避开。
3. `rebase/b3-2026-12-04` 的删除时点，等窗口一开我就执行并回一条确认。
