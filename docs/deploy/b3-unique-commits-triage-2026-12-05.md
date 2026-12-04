# B3 独有提交判定表（2026-12-05）

对象：`rebase/b3-2026-12-04`（HEAD `e102a4289`）相对 `origin/main`（`ce4e790007`）的 14 条独有 patch。
用途：逐条判定"落 main"还是"弃（main 已有等价实现）"，判定完成后由守望按存量清单放行删除。

## 判定口径

- **落**：main 里没有等价功能，必须另起短分支 + PR 合并。
- **弃**：main 已有等价实现（含换版本号、换文件、换实现风格），分支侧不落；分支删除即随之丢弃，不产生信息损失。
- 等价判据按**功能**而非逐字节：查端点路由字符串、函数名、迁移 DDL、菜单码、operationId 集合。

## 总表

| # | 源提交 | 内容 | main 实测 | 判定 |
| --- | --- | --- | --- | --- |
| 1 | `de4d85b5d` | F-R2 退款台账（迁移 + `refund.rs` 七法 + 七端点 + 前端 api） | main 无 `finance_refund_records`、无 7 个 refund operationId | **落 → PR #15** |
| 2 | `e31a615a7` | F-L1 预收两事件 + finance 订阅分派 + 成功后发布 | main 无 `FinancePrepaymentReceived/Applied` | **落 → PR #15** |
| 3 | `e102a4289` | tracker v2.56 / 清单回填 | 随 #1#2 一并进 PR #15 | **落 → PR #15** |
| 4 | `841b559fa` | F-U2：新域 `/collections` 补 confirm/export + CRM 收款链路切新域 | main **无** `path = "/collections/export"`、无 `/collections/{id}/confirm`；`sales_invoice.rs` 里仍只有旧域 `/api/finance/sales-collections/*`；前端 `crmFinance.ts` 仍有 6 处 `sales-collections`，`receivablePayable.ts` 无 `confirmCollection`/`exportCollectionRecords` | **落（缺，待第二 PR）** |
| 5 | `5c0c99d62` | B1 前端收口：预收 API/页面/路由菜单/i18n + 菜单补丁迁移 | main 已有 `apps/web/src/api/finance/prepayment.ts`、`FinancePrepaymentPage.tsx`；菜单迁移 `20261204210000` 在 main 为 `20261204380000`，**逐字节相同**；`config.ts` main 反而多 64 行 | 弃（main 更全） |
| 6 | `67a6dae42` | F-P1 预收单查 `GET /prepayments/{id}` | main `svc/finance/src/modules/mod.rs`、`openapi.rs`、`prepayment.rs` 均已有 `get_prepayment` | 弃（已等价） |
| 7 | `104b92bba` | F-P2 预收冲抵明细表 `erp_prepayment_applications` | main 有同表迁移 `20261204390000_finance_prepayment_applications.sql`；与分支 `20261204220000` 版 DDL **仅回滚文件名一行不同** | 弃（换号已落地） |
| 8 | `1771fe18e` | openapi 重生成（finance 分摊/预收五条 + scm 两条） | 分支与 main 的 operationId 差集**只有 7 条 refund**（属 #1）；其余端点 main 均有或更多 | 弃（PR #15 合并后即等价） |
| 9 | `b4fa569ee` | openapi 漂移清零（scm 注解 + 假缺口登记 + AST allowlist） | 8 文件中 7 个与 main 逐字节相同（含 `scripts/ci/check-openapi-aggregated.cjs`、`route-annotation-allowlist.json`）；剩 `openapi.json` 差异同上 | 弃（已等价） |
| 10 | `151869619` | 复核改判"分支已全在 main，归档不 rebase" | 两文件 main 均存且 main 版多 8 行（更新版） | 弃（文档已更新） |
| 11 | `83862f0a5` | 回函更新（TC 无 sudo、双仓备份） | 同上 | 弃 |
| 12 | `d7eff7312` | 21:10 复核追加 | 同上 | 弃 |
| 13 | `9cd7c5d12` | tracker v2.54 | 文档；PR #15 带 v2.56，已覆盖 | 弃 |
| 14 | `97014d52c` | tracker v2.55 | 同上 | 弃 |

## 结论

- **必须落 main 的只有 2 组功能**：F-R2 + F-L1（已在 PR #15）、F-U2（待第二 PR）。
- 其余 9 条为"换号/换文件/换实现"的等价物，或文档已被 main 更新版覆盖。
- **重要**：`git cherry` 的 patch-id 永远对不上这 9 条（源于 rebase 重排），所以守望"独有计数归零"这个闸门在等价情形下**永远不会归零**。必须换成存量清单机制：`scripts/ops/b3-unique-allowlist.txt` 列 14 条 sha + 判定依据 + 验据（如"main 存在 `20261204390000_finance_prepayment_applications.sql`"），脚本只对"不在清单里"的 patch 报 ALERT；清单本身进 PR 受 CODEOWNERS 复审，删除前作废。

## 追加观测（2026-12-05 00:30）

判定完成后重新抓取 mini 分支，HEAD 已由 `e102a4289` 推进到 `7ed8f3513`，多出 2 条：

| # | 源提交 | 内容 | 判定 |
| --- | --- | --- | --- |
| 15 | `6889ca49c` | F-L2 预收 ↔ 2203 只读对账查询（`reconcile_prepayments` + 1 handler + 1 operation + 前端封装 + 单测 +2） | **落 → PR #20**（堆在 #17 上） |
| 16 | `7ed8f3513` | 清单回填 / tracker v2.57（纯文档） | 随 #15 一并进 PR #20 |

即独有 patch 总数为 16，其中 3 条待合并已进 PR（#15），5 条待合并分别在 #17（1 条）+ #20（2 条），8 条为本表判定的等价物。存量清单需在 #15/#17/#20 合并后一并追加这 6 条 sha。

## 复核命令（可随时重跑）

```bash
git fetch origin main
# 独有 patch
git cherry -v origin/main refs/remotes/zh/b3-2026-12-04 | grep '^+'
# 端点面差集
comm -13 <(git show origin/main:docs/api/openapi.json | grep -o '"operationId": *"[^"]*"' | sort -u) \
         <(git show refs/remotes/zh/b3-2026-12-04:docs/api/openapi.json | grep -o '"operationId": *"[^"]*"' | sort -u)
# F-U2 新域路由
git grep -n 'path = "/collections' origin/main -- svc/finance/src | head
```
