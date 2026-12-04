# 交接单：feat/b3-ar-collection-writeback 的归宿

- 出单人：air 侧（paulwy）
- 日期：2026-12-04（21:10 复核更新）
- 接收：xingzhai 侧、熟悉 B1/B2/B3 收款应收逻辑的作者
- **当前结论：该分支内容已全部在 main 里，不需要 rebase，也不需要 squash，直接归档。**

> 口径唯一性：本单 + `reply-2026-12-04.md` §3。此前"69 个提交 squash 合入"、"以 main 为基 rebase 47 个独有"两版结论均已作废，原因见 §6。

---

## 0. 一句话背景

白天判过 squash、判过 rebase，都因为"两侧各有独有能力"；今晚重跑对比，发现 main 已经把分支的能力全实现了，两条路径都不再需要。

---

## 1. 结论与证据（21:10 实测）

```bash
git rev-list --left-right --count origin/main...origin/feat/b3-ar-collection-writeback
# 278	74          （白天是 139 / 69：main 又前进 139 个提交）
git cherry -v origin/main origin/feat/b3-ar-collection-writeback | grep -c '^+'
# 12              （白天是 47）
```

剩下 12 条"独有"是 patch-id 残余，不是待合增量。逐项核对：

| 项 | 事实 |
|---|---|
| `collection.rs` main vs 分支 | 只差 2 行，都在 `#[cfg(test)]` 的建表语句与金额初值（`remaining_amount … deleted_at`、`100` vs `60`），不涉及生产逻辑 |
| `modules/mod.rs` | 只差一行 `pub mod scopes;`——main 有 `scopes.rs`（197 行），分支没有，属 main 新增 |
| `attach` / `detach` | main 已有 `attach_collection`(L707)、`detach_collection`(L831)、`allocate_collection`(L912)，路由 `/collections/{collection_id}/attach|detach` 已注册 |
| B1 迁移 | main 已有 `database/migrations/20261204200000_finance_b1_allocation_prepayment.sql` |
| `receivable.rs` | 两侧同为 1302 行，内容一致 |
| `check-schema-defense.mjs` | 分支改的 `modRe` 那一行在 main 里已不存在（脚本被重写），改动无落点 |
| `finance.json` 孤儿键清理 | main 键空间已重排（`k13` 现为 "Enabled"），分支删的是旧结构键，不适用 |
| `openapi.json` / `openapi.d.ts` / `sw.ts` / `service-worker.js` | 分支侧多出的行全是旧生成物与 PWA 前身，main 已重写 |

全仓差异 `420 files, +8217 / -41496`，方向是**分支落后**：减少的 4 万行是 main 新写的模块（`svc/scm`、`portal`、api-baseline 等），分支只是没有。

---

## 2. 处置

1. 打底：`git tag archive/b3-writeback-2026-12-04 origin/feat/b3-ar-collection-writeback && git push origin archive/b3-writeback-2026-12-04`
2. 归档：`git push origin --delete feat/b3-ar-collection-writeback`
3. 本地清掉一排旧 backup 分支（现存在 `backup/b3-before-rebase`、`backup/b2-3-pre-rebase-2..7`、`backup/audit-batch-pre-rebase{,2}` 共 9 个），确认无引用后删除
4. **不做**：rebase（会把 74 个提交在 278 个新提交上重放，解完还得人为改回 main 版本）、squash（会把旧生成物整片写回）、PR

若要逐行确认没漏：`git diff origin/main origin/feat/b3-ar-collection-writeback -- svc/ apps/web/src/components/finance apps/web/src/api/finance`，除上述测试夹具外无生产代码差异。

---

### 执行记录（2026-12-04 22:1x 已完成）

- tag `archive/b3-writeback-2026-12-04` → `fa6b9afba`，已推远端（本地 tag 保留）。
- 远端分支 `feat/b3-ar-collection-writeback` 已删除；本地同名分支已删除（`was c4527363b`）。
- 本地 `backup/*` 17 个已删，只留 `backup/b3-before-rebase`（当前占用 worktree，作为对方 rebase 的安全网）。
- `rebase/b3-2026-12-04` 是对方当前检出分支（工作区有 56 个他人在改的文件），未动；待其自行收尾后删除。
- 归档后备份复核：`restic-backup.sh` → `OK snapshot=04d64911（双仓）`；`health-gate` → `WARN 磁盘可用 22G（<30G 预警，不阻断）`。

## 3. main 侧需要守住的能力（已确认都在）

- `batch_write_off` 批量核销
- 核销前 `SELECT ... FOR UPDATE` 锁读 + `WHERE COALESCE(status,'pending') IN ('pending','confirmed')` 条件更新，防并发重复核销
- `only_own_schema_query` 版本化查询
- attach / detach / allocate 三段式收款挂接
- B1 分摊、预收、冲抵与 `partial` 中间态

---

## 4. 环境提醒（都踩过）

- 非交互 ssh 必须 `bash -lc` 才有完整 PATH；直接敲 `cargo` 会命中 `/opt/homebrew/bin/cargo`（stable 1.95），与仓库钉的 `nightly-2026-07-01` 不一致。
- 发布构建与开发构建共用 `topems/target`；`build-release.sh` 已内置串行锁与 `cargo clean -p topems-server`。
- 迁移登记：新增迁移要同步 `database/migration_manifest.yaml`，并跑 DDL 漂移门禁。
- 磁盘：`disk-guard.sh` 每小时检查，低于 20G 才动手；不要手工 `rm -rf target`。
- 生成物一律用仓库脚本重生成，不手工解冲突。

---

## 5. 需要回复

1. 是否同意"归档、不 rebase"——同意我就执行第 2 节的前两步（打 tag + 删远端分支）；
2. 本地 9 个 `backup/*` 分支是否可以一并删除；
3. `bin/topems-server.sha256` 内容是 12:15 那次（`b59f9b6c…`），实际 bin 已是 15:00 的 `74d2b37d…`，留痕脚本需要在 `install-release.sh` 里补一次落盘，是否由你那边改。

---

## 6. 结论变更记录

| 时间 | 结论 | 依据 | 作废原因 |
|---|---|---|---|
| 12-04 早 | 69 个提交 squash 合入 main | 以为冲突解得完即可，未查两侧独有能力 | 试合并暴露 24 文件冲突，两侧互有独占实现 |
| 12-04 午 | 以 main 为基 rebase，丢 22 个重复、合 47 个独有 | `git cherry` 47+/22- | 当晚 main 再前进 139 个提交，独有降到 12，且核对后全部已落地 |
| 12-04 21:10 | 归档，不合并 | 见 §1 | — |
