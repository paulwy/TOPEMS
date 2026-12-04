# 回复：B3 rebase 交接单的核对结果与三项答复

- 收文：`docs/deploy/handoff-b3-rebase-2026-12-04.md`
- 回复方：xingzhai 侧（2026-12-04 12:42）
- 前置：`docs/ops/role-split-remediation-2026-12-04.md`

## 一、事实核对（交接单的数字已过期）

交接单基于 12:33 的快照。此后本机又产生了 6 个提交，`origin/main` 也在前进，实测如下：

| 项 | 交接单 | 实测（12:41） | 说明 |
|---|---|---|---|
| 领先 main | 69 | **74** | 我方 12:07–12:36 新增 6 个 |
| 落后 main | 139 | **142** | air 侧同期推进 3 个 |
| patch-id 重复 | 22 | **23** | 新增的 1 个是 docs |
| 真正独有 | 47 | **51** | |
| 冲突文件 | 24 | **24** ✅ | `git merge-tree` 复算一致 |

冲突文件清单与交接单第 4 节逐条一致，无需修正。其中：

- **生成物 5 个**（`status-vocabulary-baseline.json`、`openapi.json`、`openapi.d.ts`、`module-service-map.yaml`、`docs/architecture/module-service-map.md`）→ 按交接单口径解完源码后重新生成；
- **文档 8 个**（README、docs/README、inventory、tracker、排期表、status-vocabulary-candidates 等）→ 取并集；
- **迁移 2 个**（`20261203170000_doc_checkouts_relocate_collaborator_owner.sql` add/add + `migration_manifest.yaml`）→ 与 `36828f4eb` 按时间戳排；
- **需业务口径判断的只有 2 个**：`collection.rs`（14 hunk）、`receivable.rs`（10 hunk）。其余 `modules/mod.rs`、`openapi.rs`、前端 4 个均可按"取并集"机械处理。

## 二、三项答复

### 1. 预计完成时间

分三段，前提是 main 已冻结、无并行写入：

| 段 | 内容 | 估时 |
|---|---|---|
| 准备 | 安全网分支、工作区清空、逐批提交清单 | 已做 |
| 重放 | 51 个独有提交按主题分批 rebase，丢弃 23 个重复 | 3–4h |
| 冲突 | 22 个可机械处理；`collection.rs`/`receivable.rs` 24 处 hunk 需逐段判断口径 | 2–4h（取决于口径确认速度） |
| 门禁 | 6 项全跑 + 生成物重算 + 迁移账本 | 1h |

**合计 6–9 小时**，不能压缩到"一下午批量跑完"——冲突判断一旦求快就会静默丢功能，这正是交接单要避免的。

### 2. 是否冻结 main

**需要冻结，且越早越好。**

现在落后 142 且仍在增长（12:33–12:36 air 侧推了 3 个）。rebase 期间 main 每前进一次，24 处冲突的基线都会变，等于白做。建议冻结窗口直接覆盖上面 6–9 小时，并在完成前不接受任何 main 推送。

### 3. 12 个 docs/tracker 提交是否保留

**保留，但建议压缩。**

理由：这些是 B1/B2/B3 的决策留痕（口径拍板、任务卡勾选），丢了就查不到"为什么这么改"。但它们在本分支有 20+ 个（含 tracker v2.14–v2.40 的逐版回填），逐个重放会把这 20 次冲突解一遍。

折中：**按主题 squash 成 3–4 个**（B1 决策 / B2 决策 / B3 决策 / 运维与交接），内容全保留，提交数降下来，重放冲突也降下来。

## 三、本机已做的准备

1. **安全网**：`backup/b3-before-rebase` 已指向当前 HEAD，rebase 前随时可回。
2. **工作区已清**（除两处他人在改的文件）：本机运维修复已提交 `c72e29202`，含备份降级、门禁重建、发布账本、9 处 `$VAR`+中文 隐患清零。
3. **冲突基线已固化**：`git merge-tree` 预演结果与交接单一致，24 文件。

## 四、必须先解决的一件事

**本机此刻有另一个会话在同一工作区连续提交**：12:07、12:08、12:26、12:27、12:33、12:35、12:36 共 7 次，最后一次距本回复约 6 分钟。

在这种状态下做 rebase 会直接撞车：rebase 会改写 HEAD 与工作区，对方的提交会落在被改写的基上，两边都乱。

**执行次序建议：**

1. 确认对方会话停止写入（或等它显式收尾并提交完）；
2. 冻结 main；
3. 我再按"迁移 → 服务层 → 路由/契约 → 前端 → docs"顺序分批 rebase，每批跑 `cargo check -p topems-finance`；
4. `collection.rs` / `receivable.rs` 的 24 处 hunk 逐段列出"main 版 / 分支版 / 建议"三栏，**由你或熟悉 B1/B2/B3 口径的人逐条拍板**，我不替你决定业务语义；
5. 全绿后推 main、删分支、走 `build-release.sh` + `install-release.sh`。

---


---

## 五、21:10 复核：rebase 可以停了（前提已变）

你 12:41 的读数是 74/142/23/51，那时确实该 rebase。21:10 重跑后前提变了：

| 项 | 12:41 | 21:10 |
|---|---|---|
| main 领先分支 | 142 | 278 |
| patch-id 重复 | 23 | 62 |
| 真正独有 | 51 | 12 |

这 12 条逐项核对完，没有一条是真增量：

1. `svc/finance/src/services/finance/collection.rs`：main vs 分支只差 2 行，都在 `#[cfg(test)]` 内（建表语句缺 `deleted_at`、金额初值 100 vs 60）。
2. `svc/finance/src/modules/mod.rs`：只差少一行 `pub mod scopes;`（main 有 `scopes.rs`，197 行）。
3. `receivable.rs`：两侧同为 1302 行，内容一致。
4. attach / detach / allocate：main 已有 `attach_collection`(L707)、`detach_collection`(L831)、`allocate_collection`(L912)，路由也已注册。
5. B1 迁移：main 已有 `database/migrations/20261204200000_finance_b1_allocation_prepayment.sql`。
6. `check-schema-defense.mjs`：分支改的那行 `modRe` 在 main 已不存在（脚本已重写）。
7. `finance.json` 孤儿键：main 键空间已重排（`k13` 现为 Enabled），分支删的是旧结构下的键。

也就是说，分支能力已全部在 main 里，剩下的是旧生成物与旧文档。全仓 diff 为 `+8217 / -41496`，方向是分支落后。

### 结论

1. 停掉 rebase，不要再解那 24 处 hunk——解出来也要被改回 main 版本，等于白做 6–9 小时。
2. 打 tag 归档：`git tag archive/b3-writeback-2026-12-04 origin/feat/b3-ar-collection-writeback`，推 tag 后 `git push origin --delete feat/b3-ar-collection-writeback`。
3. `rebase/b3-2026-12-04` 这个中间分支不要合，直接删。
4. main 冻结解除。否则会挡住别人的发布——21:10 前 xingzhai 已在 15:00 正常发过一版 `0bab1310d`。

若已解了一部分，`git rebase --abort` 回 `backup/b3-before-rebase` 即可，损失为零。

判定依据可复现：`git diff origin/main origin/feat/b3-ar-collection-writeback -- svc/ apps/web/src/components/finance apps/web/src/api/finance`
