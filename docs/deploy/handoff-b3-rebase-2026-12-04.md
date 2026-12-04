# 交接单：feat/b3-ar-collection-writeback 的 rebase 由其作者执行

- 出单人：air 侧（paulwy）
- 日期：2026-12-04
- 接收：xingzhai 侧、熟悉 B1/B2/B3 收款应收逻辑的作者
- 结论：**不要整支 squash 合入**，请以 `origin/main` 为基做 rebase，丢弃重复提交、保留独有增量。
- **口径唯一性**：本单与 `reply-2026-12-04.md` §3（已更正）为唯一口径；此前任何 "69 个提交 squash 合入" 的表述一律作废。

**main 冻结（自本单起生效）**

- 冻结范围：`main` 分支的推送与合并，只允许本次 rebase 的作者执行。
- air 侧承诺：不再向 main 提交/推送，不再对该分支做合并或发布动作，不再触碰 `svc/finance`。
- 冻结解除条件：rebase 推送完成 + 正式链路发布一次成功 + `RELEASES.md` 留痕。
- 冻结期间唯一的例外写入：docs / RELEASES.md 的留痕提交，需作者本人执行。

---

## 0. 一句话背景

air 侧尝试用 squash 把该分支一次并入 main，实测发现两侧**各自实现了不同的能力**，任何一侧整体覆盖都会静默丢功能。
因此改由原作者 rebase：你清楚哪段是最终口径，机械合并做不到。

---

## 1. 现状事实（2026-12-04 实测）

| 项 | 数值 |
|---|---|
| 分支 | `origin/feat/b3-ar-collection-writeback` |
| 领先 main | 69 个提交 |
| 落后 main | 139 个提交 |
| 差异规模 | 52 文件，`+6976 / -822` |
| patch-id 判定重复 | **22 个**（内容与 main 上同名提交等价，应丢弃） |
| 真正独有 | **47 个** |
| 试合并冲突 | **24 个文件**（详见第 4 节） |

---

## 2. 为什么不能整支覆盖（关键证据）

### main 有、分支没有

- `batch_write_off` 批量核销接口（`svc/finance/src/services/finance/collection.rs`）
- 核销前 `SELECT ... FOR UPDATE` 锁读收款记录，同事务防并发重复核销
- `only_own_schema_query!` 版本化查询（多 schema 隔离）
- 上述在 `git diff origin/feat/... origin/main -- collection.rs` 中清晰可见，若采用分支版本会**整段回退**

### 分支有、main 没有

- `POST /collections/{id}/attach`、`POST /collections/{id}/detach`（挂接与核销两步分离）
- 认领/核销链路的同客户强校验与候选同客户过滤（`ec427f8cc`）
- B1 分摊/预收/冲抵：迁移 `36828f4eb`（核销明细表 + 预收台账 + 收款累计/剩余列 + `partial` 中间态）+ 服务层 `bd9397741` + 路由契约 `bead64779`
- 收款核销支持部分金额录入、待认领行开放选应收挂接（`ca8c9e2c7`）

### 因此

`collection.rs` 在试合并里产生 **14 处冲突**、`receivable.rs` **10 处**，且 `B-3 P1` 两侧同名不同内容——说明同一段核销逻辑被写了两遍，只能由人判断保留哪一版的口径。

---

## 3. 建议的 rebase 步骤

```bash
cd /Users/xingzhai/topems
git fetch origin
git checkout -b backup/b3-before-rebase origin/feat/b3-ar-collection-writeback   # 先留退路
```

1. **列出要丢的重复提交**（patch-id 等价，rebase 时 `drop`）：

```bash
git cherry -v origin/main origin/feat/b3-ar-collection-writeback | grep '^-'
```

   其中与 finance 相关的重复项（已确认内容等价于 main）：

   - `a49c24502 fix(finance): C5 账龄查询改按收款进度态过滤并补软删`
   - `47869047 feat(finance) B-3 P2 发票建账/收款匹配挂接/应收闭环`
   - `a8de65b73 feat(finance) B-3 P3 后端契约收口`
   - `6ee364f07 chore(finance): 消除测试 helper 中 unit struct default 构造告警`
   - `9b6d25ad4 fix(finance): 科目出参 account_type/is_enabled 适配`
   - `f457ab969 docs(web): 收款 schema 注释前缀对齐`
   - `3e6aa99c7 chore(ci): vocab 基线补登 finance 收款 confirmed / 应收 paid`

2. **以 main 为基重放，交互式丢弃上一步列出的 22 条**：

```bash
git rebase -i --onto origin/main $(git merge-base origin/main origin/feat/b3-ar-collection-writeback)
```

   建议按主题分批（迁移 → 服务层 → 路由/契约 → 前端 → docs），每批 rebase 完跑一次 `cargo check -p topems-finance`，
   避免 47 个提交一次性冲突到底。

3. **冲突处理口径（硬性）**

   | 类型 | 口径 |
   |---|---|
   | 核销写入路径 | 以 main 的锁读 + 条件更新为准**不改**，分支的新行为叠加在其上 |
   | `batch_write_off` | 保留 main 实现；分支若有批量语义差异，**另行补丁**，不要整段替换 |
   | B-3 P1/P2/P3 重复实现 | 一律丢分支版，用 main 版 |
   | attach/detach、同客户校验、B1 分摊/预收/冲抵 | 分支独有，**必须保留**，移植到 main 现有结构上 |
   | 生成物（`openapi.json`、`openapi.d.ts`、`status-vocabulary-baseline.json`、`module-service-map.yaml`） | **不手工解冲突**，解完源码后按仓库脚本重新生成 |
   | 文档/tracker | 以 main 为主，追加分支新增结论段落 |
   | 迁移 | `36828f4eb` 必留；与 main 的 `20261203170000_doc_checkouts_relocate_collaborator_owner.sql` 按时间戳顺序排，更新 `migration_manifest.yaml` 并跑 DDL 漂移门禁 |

4. **门禁（缺一不可）**

```bash
export PATH=/Users/xingzhai/.cargo/bin:$PATH   # 必须，否则拿到 Homebrew 的 stable cargo
cargo check --workspace                        # SQLX_OFFLINE 已在 .cargo/config.toml
(cd apps/web && npx tsc --noEmit)
bash scripts/validate.sh
cargo test -p topems-finance                   # 至少 B1/B2 相关单测
bash scripts/migrate.sh status                 # 迁移账本一致
python3 scripts/audit_menu_consistency.py      # 菜单门禁
```

5. **推送与发布**

   - rebase 完成后推送 main（发布机 main 推送权在 xingzhai），删除 `feat/b3-ar-collection-writeback`；
   - 发布走正式链路，**不要用 `build-prod-mac.sh deploy`（已停用，执行 exit 3）**：

```bash
cd /Users/xingzhai/topems
./scripts/release/build-release.sh
./scripts/release/install-release.sh releases/topems-server-<sha>-<ts>.tar.gz
```

---

## 3.5 24 处 hunk 的拍板归属

三栏表（`main 版 / 分支版 / 建议`）由作者填，air 侧只补客观证据（该 hunk 的调用方、线上是否依赖、有无测试覆盖），**不做业务判断**。

**默认口径，不需要逐条签字：**

| 情形 | 取值 |
|---|---|
| 纯新增 hunk（main 侧为空） | 取分支，直接落 |
| 两侧等价或仅格式/注释差异 | 取 main，避免噪音 |
| main 独占能力所在 hunk（`batch_write_off`、`FOR UPDATE` 锁读、`only_own_schema_query`） | 取 main；分支的语义差异另起补丁，不在此 hunk 内改 |
| 生成物文件 | 无论冲突内容，一律重新生成 |

**需要签字的情形：同一业务行为存在两种实现。**预计集中在 4–6 处：

1. `collection.rs` 核销主路径（main 锁读+条件更新 vs 分支 attach/detach 两步式）；
2. `receivable.rs` 进度态派生口径；
3. B-3 P1 两版差异（`d5e16a007` 与 main 版）；
4. `FinanceReceiptPage.tsx` 部分金额交互（是否允许跨应收分摊录入）。

签字人：paulwy（需求 owner）。作者给建议，air 只出证据，不替业务定调。

---


| hunk | 文件 | 处理要点 |
|---:|---|---|
| 14 | `svc/finance/src/services/finance/collection.rs` | main 的锁读/批量核销不动，移植 attach/detach/同客户校验 |
| 10 | `svc/finance/src/services/finance/receivable.rs` | 保留 main 进度态派生，叠加 B1 分摊/预收/冲抵 |
| 10 | `scripts/ci/status-vocabulary-baseline.json` | 重新生成，不手工合并 |
| 5 | `apps/web/src/components/finance/FinanceReceiptPage.tsx` | 部分金额 + 挂接 UI 取自分支，文案键对齐 main |
| 4 | `docs/database/status-vocabulary-candidates.md` | 文档，取并集 |
| 3 | `config/module-service-map.yaml` | 重新生成 |
| 2 | `svc/finance/src/modules/mod.rs` | 路由注册取并集 |
| 2 | `docs/onboarding/system-onboarding-and-gap-tracker.md` | 文档 |
| 2 | `docs/architecture/inventory.md` | 文档 |
| 2 | `apps/web/src/schemas/finance/receivablePayable.ts` | 前端 schema 以分支字段为准，保持 main 命名规范 |
| 2 | `apps/web/src/i18n/locales/{zh,en}/finance.json` | 键取并集，删孤儿 |
| 1 | `svc/finance/src/openapi.rs` | 端点登记取并集 |
| 1 | `README.md` / `docs/README.md` | 文档 |
| 1 | `packages/shared-types/src/generated/openapi.d.ts` | 重新生成 |
| 1 | `docs/api/openapi.json` | 重新生成 |
| 1 | `docs/audit/2026-12/20261203-挂账批次排期表.md` | 文档 |
| 1 | `docs/architecture/module-service-map.md` | 文档 |
| 1 | `database/migrations/20261203170000_doc_checkouts_relocate_collaborator_owner.sql` | 与 `36828f4eb` 排期，更新 manifest |
| 1 | `database/migration_manifest.yaml` | 同上 |
| 1 | `apps/web/src/components/finance/FinanceReceivablePayablePage.tsx` | 前端 |
| 1 | `apps/web/src/api/finance/receivablePayable.ts` | 前端 |
| 1 | `apps/web/src/api/erp/types.ts` | 类型取并集 |

---

## 5. 环境提醒（都踩过）

- 非交互 ssh 必须 `bash -lc` 才有完整 PATH；直接敲 `cargo` 会命中 `/opt/homebrew/bin/cargo`（stable 1.95），
  与仓库钉的 `nightly-2026-07-01` 不一致，产物 282M vs 211M。
- 发布构建与开发构建共用 `topems/target`；`build-release.sh` 已内置串行锁与 `cargo clean -p topems-server`。
- xingzhai 工作区当前有 22 个未提交改动（非 finance），rebase 前请先确认归属并处理，避免误带进提交。
- 磁盘：`disk-guard.sh` 每小时检查，低于 20G 才动手；不要手工 `rm -rf target`。

---

## 6. 需要回复

1. 预计完成时间；
2. 是否需要在 rebase 期间冻结 main（避免再次拉大 139 个提交的差距）；
3. 分支上 12 个纯 docs/tracker 提交是否随代码一并保留（建议保留，便于追溯决策）。
