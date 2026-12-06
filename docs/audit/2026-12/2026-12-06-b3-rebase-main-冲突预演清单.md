# b3 → main 归并冲突预演清单（2026-12-06，只读预演 · 未 rebase · 未合入 · 未提交）

> 依据：`docs/onboarding/system-onboarding-and-gap-tracker.md` v3.13；`2026-12-06-b1-finance-归并发布前检查清单.md`。
> 预演方式：`git merge-tree --write-tree origin/main HEAD` 三路合并，在对象库内计算，**未改工作区、未改 index、未动分支指针、未推送**。
> 基线：merge-base `e67c8baa7`；b3（`rebase/b3-2026-12-04`）ahead 149、main ahead 301；patch-id 判定 **109 个提交未拾取、40 个已被 main 等价拾取**（rebase 后等价提交成空提交，按需 drop）。
> 结论：三路合并视角下 **26 个文件冲突、65 个冲突块**。

## 一、冲突总览（按消解方式分类）

| 类别 | 文件数 | 冲突块 | 消解方式 |
|---|---|---|---|
| A. 生成 / 登记类 | 6 | 20 | 归并源码后重跑工具回填，不手解逻辑 |
| B. 后端 finance 业务代码 | 7 | 17 | 人工解冲突，保编译与事务/事件逻辑完整 |
| C. 前端 finance 业务代码 | 4 | 8 | 人工解冲突，解后核对 zh/en 成对 |
| D. 文档 | 3 | 10 | 人工合并，取双方并集 |
| E. ops 脚本并行线 | 2 | 6 | 归属确认后取版 |
| F. scm 并行线 | 3 | 3 | 归属确认后取版 |
| G. SQL 勾稽脚本 | 1 | 1 | 人工解，保 Q1~Q8 口径 |
| **合计** | **26** | **65** | — |

## 二、A 类 · 生成 / 登记类（20 块，工具回填）

| 文件 | 块 | 回填工具 / 动作 |
|---|---|---|
| `packages/shared-types/src/generated/openapi.d.ts` | 7 | `gen-types.mjs --authoritative` 重生成 |
| `docs/api/route-graph-known-gaps.json` | 8 | openapi 注解 / 路由图谱扫描工具重扫 |
| `database/checksums.txt` | 2 | 迁移 `validate.sh --checksums` 重算登记 |
| `docs/api/openapi.json` | 1 | openapi operation 注入后重生成 |
| `database/migration_manifest.yaml` | 1 | 迁移 manifest 重登记 |
| `docs/api/route-annotation-allowlist.json` | 1 | openapi 注解扫描重扫 |

> 注：`route-*` 两个 JSON 由 scm 注解提交（`b4fa569ee`）引入，产物仍属生成类，归并后随注解门禁重扫消解。

## 三、B 类 · 后端 finance 业务代码（17 块，人工解）

| 文件 | 块 | 说明 |
|---|---|---|
| `svc/finance/src/event_handlers/mod.rs` | 5 | L1/R 事件联动分派（预收收讫/冲抵/退款），保幂等键、缺 tenant/缺科目 fail-closed 分支 |
| `svc/finance/src/services/finance/refund.rs` | 4 | **add/add**（base 无此文件），退款状态机七法 + 执行扣预收余额快照 |
| `svc/finance/src/services/finance/collection.rs` | 2 | 收款分摊/核销/确认挂接链路，保快照条件更新与并发守卫 |
| `svc/finance/src/modules/mod.rs` | 2 | 事件发布侧 `tokio::spawn` + 重试队列挂载 |
| `lib/shared-event/src/event/event_types.rs` | 2 | 三个事件变体与 payload struct |
| `lib/shared-event/src/event/mod.rs` | 1 | 事件类型/payload 导出清单 |
| `svc/finance/src/services/finance/prepayment.rs` | 1 | 预收台账 + 对账 reconcile 服务 |

## 四、C 类 · 前端 finance 业务代码（8 块，人工解）

| 文件 | 块 | 说明 |
|---|---|---|
| `apps/web/src/module-configs/finance/config.ts` | 3 | 路由/菜单注册（退款路由、权限码） |
| `apps/web/src/i18n/locales/en/finance.json` | 3 | 英文键归并；**解后必须核对 zh/en 成对**（zh/finance.json 未列入冲突，需双向 diff 防漏键） |
| `apps/web/src/schemas/finance/prepayment.ts` | 1 | **add/add**（base 无此文件），预收 schema 字段/动作 |
| `apps/web/src/api/finance/index.ts` | 1 | financeApi 聚合导出 |

## 五、D 类 · 文档（10 块，取并集）

| 文件 | 块 | 说明 |
|---|---|---|
| `docs/audit/2026-12/2026-12-04-b1-finance-f卡验收清单.md` | 6 | **add/add**（base 无此文件），#30 段与 v3.00~3.12 回填，取双方段落并集 |
| `docs/onboarding/system-onboarding-and-gap-tracker.md` | 3 | tracker v2.44~v3.13 日志，取双方时间线并集 |
| `docs/deploy/handoff-b3-rebase-2026-12-04.md` | 1 | 历史归档说明（提交信息：分支内容已全在 main，归档不 rebase），核对后取版 |

## 六、E / F / G 类 · 并行线与脚本（10 块，归属已勘查拍板）

| 文件 | 块 | 归属与消解拍板（2026-12-06 勘查） |
|---|---|---|
| `scripts/ops/tc-mount.sh` | 5 | **E · 取 main 版**。b3 `8a2a76ab1` 自动选根（/Volumes 不可写退 ~/mnt、写 tc-mount.root）逻辑 main 已含；main 另加 SMB 死挂载检测 + `.fallback` 备用点（`bd53d554a`/`f6e7ddbb5`），版本更新 |
| `scripts/ops/reliability/health-gate.sh` | 1 | **E · 取 main 版**。b3 `8a2a76ab1` 与 main `65cc49fc9` **patch-id 完全一致**（`709cb5db…`），等价入 main；main 已含 tc-mount.root 读取 + 绝对 GB 阈值（20G FAIL / 30G WARN），b3 侧改动冗余 |
| `svc/scm/src/modules/contract_completeness.rs` | 1 | **F · 取 main 版**。b3 `b4fa569ee` 补的 `scm_purchase_contracts_completeness_audit` 注解 main `33005e938` 已等价收录；main 另有 cast/fmt 门禁收口（`cfb09b67c`/`a24d93d8a`）与业务演进 |
| `svc/scm/src/modules/contract_link_audit.rs` | 1 | **F · 取 main 版**。b3 注解 `scm_purchase_orders_contract_link_audit` main 已含；业务/门禁演进在 main |
| `svc/scm/src/modules/po_requisition_source_audit.rs` | 1 | **F · 取 main 版**。b3 注解 `scm_purchase_orders_requisition_source_audit` main 已含；业务/门禁演进在 main |
| `scripts/ops/b1-allocation-reconcile-check-2026-12-04.sql` | 1 | **G · 人工解**，finance 勾稽脚本 Q1~Q8，保口径不并错 |

> **拍板结论**：E/F 均不属 finance 批。归并时 E 两个 shell + F 三个 rs 一律以 main 为基线，丢弃 b3 侧冗余改动；b3 `8a2a76ab1`、`b4fa569ee` 的等价内容已在 main，rebase 后成空提交按需 drop。
> **JSON / 产物回填**：`route-annotation-allowlist.json`、`route-graph-known-gaps.json`（同出 `b4fa569ee`）两侧各自迭代——main 批次 3a 剔假缺口、b3 登记线上实测；属生成登记类，归并后重跑 openapi 注解/路由图谱扫描工具回填，不手解。`openapi.json`、`check-openapi-aggregated.cjs`、`svc/scm/modules/openapi.rs` 同出该提交，随 openapi 重生成/门禁重扫消解。

## 七、建议消解顺序

1. **先隔离工作区**（✅ 已完成 v3.15）：52 项 hrm/ops 并行线残留已封存到本地分支 `wip/hrm-ops-parallel-2026-12-06`（`5bc7861a7`，50 项入库 + 2 项本机挂载状态保留未跟踪）；b3 工作区 modified 计数 0，可安全 rebase。
2. **解后端业务代码（B）**：保事件分派、幂等键、并发快照、fail-closed 分支完整。
3. **解前端业务代码（C）**：解后跑 zh/en 键双向 diff，防漏键/空键。
4. **合并文档（D）**：取双方时间线与段落并集。
5. **回填生成类（A）**：源码冲突解完后，依次重跑 openapi 注入/`gen-types`、迁移 `validate.sh`（checksums + manifest）、注解扫描工具，让产物回填，不手改生成文件。
6. **并行线取版（E/F/G）**：E 两个 shell + F 三个 rs **取 main 版**（等价改动已在 main，b3 冗余丢弃）；allowlist/gaps JSON 随注解扫描重扫回填；G SQL 勾稽脚本人工保口径。
7. **门禁回归**：后端 `cargo check`/clippy/fmt；前端 typecheck/eslint/unit/nav/menu gate；i18n strict；迁移 validate Errors=0/Checksum=0/drift=0；openapi json/d.ts 双向差 0。

## 八、风险与边界

- **视角差异**：本清单为 merge（main→b3）三路合并视角；实际 `git rebase origin/main` 逐 109 提交 replay，冲突会更碎、逐个提交触发，不能按本清单一次解完。
- **add/add 三处**：`refund.rs`、`prepayment.ts`、f卡清单在 merge-base 中均不存在，属双方独立新建；归并时需比对 b3 版与 main 版内容，按语义合并，非简单取一版。
- **等价提交**：40 个 patch-id 等价提交 rebase 后成为空提交，按需 drop，不重复落盘。已复核 E `8a2a76ab1`≡main `65cc49fc9`（health-gate patch-id 一致）；F scm 三条 operation_id 注解 main `33005e938` 已收录。
- **未决事项**：本预演不改任何源码/迁移/配置；E/F 归属已拍板取 main，G SQL 口径人工核对；归并动作本身（rebase/merge 到 main）仍待拍板后执行。
