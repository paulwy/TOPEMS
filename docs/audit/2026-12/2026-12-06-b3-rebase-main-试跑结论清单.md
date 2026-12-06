# 2026-12-06 b3 → origin/main rebase 试跑结论清单

> 用途：在隔离临时 worktree 试跑 `git rebase origin/main`，逐块解冲突，验证 109 个未拾取提交能否落到 main 基线、冲突是否可解、工作量与卡点分布。
> **全程未推远端、未合入 main、未动生产。** 试跑产物分支 `rebase-test/b3-vs-main` 仅本地保留。

## 1. 试跑基本信息

| 项 | 值 |
|---|---|
| 试跑 worktree | `/Users/xingzhai/TOPEMS/.worktrees/_rebase-test` |
| 试跑分支 | `rebase-test/b3-vs-main`（基于 b3 HEAD `545b7d947`） |
| rebase 目标基线 | `origin/main` = `f4504a674`（批次 3a system-root 白名单剔除 #110） |
| merge-base | `e67c8baa7c8b95e219ec74c19059090ce9cb3f9a` |
| b3 链提交数 | 154（origin/main..b3 HEAD） |
| replay 命令数 | 114 |
| 落定提交 | **108**（等价拾取 / 空提交成批 drop，其中 docs 登记批 52 条） |
| 相对 main 改动 | 56 文件，+9624 / −153 |
| 工作区状态 | 干净；源码 / 生成目录无标准冲突标记残留 |

### 1.1 改动文件归类（相对 origin/main）

- 后端 `svc/finance/src/services/finance`：18 文件（account / aging / approval_configs / aux_accounts / collection / company / payable / payment / payment_record / periods / prepayment / receivable / reconciliation / refund / report / voucher / voucher_generation / voucher_template）
- 后端 `svc/finance/src/modules`：mod.rs、scopes.rs；`svc/finance/src/event_handlers`：1
- `lib/shared-event/src/event`：event_types.rs、mod.rs
- 前端 `apps/web/src/components/finance`：6 + voucher/consolidation 子组件若干；i18n zh/en finance.json 各 +1 键；config/permissions.ts
- 后端 `svc/scm`：3；`svc/unified-core`：1；`svc/portal`：1
- `database`：migrations 5、rollback 2、checksums.txt、rls_policy_expected.json
- 文档：audit 3、onboarding 1、architecture 1、README 1

## 2. 冲突分布与处置规律

冲突集中在 **前 14 条** replay；第 15 条起全部自动通过。已解批次的稳定规律：

1. **main 超集 / 回填终态块 → 取 ours（rebase 视角 HEAD = main 基线）**。b3 早期提交的初版（简版页面、旧译文、旧编号迁移、早期登记）已被 main 后续多轮演进覆盖：detail 抽屉、对账报表、NULL/Number 兜底、重编号、进度回填。
2. **生成类两件套 + 校验件 → 一律取 ours，归并后重跑工具回填**：`openapi.json`、`openapi.d.ts`、`checksums.txt`、`migration_manifest.yaml`、allowlist/gaps JSON。
3. **i18n 同键不同译文 → 取 main 规范版**。试跑核验：en finance.json 无键丢失；zh 仅 b3 正向 +1 键（`finance.finance_ledger_page.k10`）。
4. **E/F 并行线归属**（预演已拍板）：E 两个 shell、F 三个 scm rs 取 main 基线；等价改动已入 main，b3 冗余丢弃。

## 3. 卡点清单（正式归并时必须人工处理）

### 3.1 A 类：真并集块（1 处，试跑已解出，归并时按同法处理）

**文件**：`svc/finance/src/modules/mod.rs`（import 类型清单，约 72 行）

- HEAD(main)：`MasterDataAction, MasterDataDomain, PaymentMadePayload, PaymentReceivedPayload,`
- theirs(b3)：`FinancePrepaymentRefundedPayload, PaymentMadePayload, PaymentReceivedPayload,`
- 两侧类型都必须保留（main 主数据事件用 MasterData*；b3 退款事件用 RefundedPayload）。
- **合并结果**：
  ```
  MasterDataAction, MasterDataDomain, FinancePrepaymentRefundedPayload, PaymentMadePayload, PaymentReceivedPayload,
  ```
- 已核验：`FinancePrepaymentRefundedPayload` 定义于 `lib/shared-event/src/event/event_types.rs:880`，导出于 `event/mod.rs:44`；main 版 mod.rs 247/248/8092/8093 行仍在用 MasterDataDomain/MasterDataAction；6138/6149 行退款事件构造与发布臂已在无冲突区并入。

### 3.2 B 类：回退型丢失（3 处，main 已有登记被 b3 旧版覆盖，需反向补回 main 侧）

> 这类**不能**按"取 ours 超集"处理——rebase 自动三方合并把 main 后补的 refund 登记回退掉了。归并时必须把 main 这几行 / 整文件补回。退款路由前缀 `/refunds` 在 HEAD 仍在位（5828/5889/5929/5973/6018/6068/6174 与 11172 等行），丢失的只是登记层。

| # | 文件 | 丢失内容 | main 原文 / 处置 |
|---|---|---|---|
| B1 | `svc/finance/src/modules/scopes.rs` | `/refunds` scope 映射 + 2 条测试断言（main 200 行 → HEAD 197 行） | 映射插在 `/sales-collections` 与 `/receivables` 之间：`    ("/refunds", "refund"),`；断言：`        assert_eq!(pick("/refunds"), Some("refund"));`、`        assert_eq!(pick("/refunds/{refund_id}/approve"), Some("refund"));` |
| B2 | `apps/web/src/config/permissions.ts` | 4 条权限码（main 1358–1361 行） | 在 `finance:reconciliation:write` 与 `finance:report:create` 之间补：`'finance:refund:create',` / `'finance:refund:delete',` / `'finance:refund:read',` / `'finance:refund:update',` |
| B3 | `database/migrations/20261205100000_finance_refund_scope_permissions.sql` | 整文件缺失（refund scope/权限 DB 种子迁移） | 从 `origin/main` 整文件取回；内含 4 条 `finance:refund:*` 字典码 + finance_manager/tenant_admin 授权 |

权限码集合双向比对结论：main 有 HEAD 无的**仅**这 4 条 refund 码；HEAD 无 main 反向多带的权限码。

### 3.3 C 类：旧编号迁移残留（4 条 forward + 2 条 rollback，应删；main 终态编号 HEAD 已在位）

main 终态重编号版本在 HEAD 均已在位，旧编号属重复残留，归并前删除即可：

| 应删（b3 旧编号） | main 终态（保留） |
|---|---|
| `20261204210000_menu_seed_finance_prepayment.sql` | `20261204380000_menu_seed_finance_prepayment.sql` |
| `20261204220000_finance_prepayment_applications.sql` + `.rollback.sql` | `20261204390000_finance_prepayment_applications.sql` |
| `20261204230000_finance_refund_records.sql` + `.rollback.sql` | `20261204420000_finance_refund_records.sql` |
| `20261205000000_menu_seed_finance_refund.sql` | `20261204430000_menu_seed_finance_refund.sql` |

> 注意：`20261204210000` 编号另有 `20261204210000_hrm_scope_write_permissions.sql`，属 main 终态，**保留**；删除时只挑菜单种子那条。
> `retired/` 目录两侧文件名集合一致，非残留。

### 3.4 D 类：生成类 / 校验件归并后重跑回填

- `database/checksums.txt`：删掉 C 类旧编号条目后，重跑 `validate.sh --check` 回填。
- `openapi.json` / `openapi.d.ts`：重跑 `gen-types.mjs --authoritative`。
- `migration_manifest.yaml`、openapi allowlist/gaps：重跑 openapi 注解扫描回填。

## 4. 归并前门禁（试跑 worktree 缺依赖，本轮未跑）

试跑 worktree 为独立检出，`apps/web/node_modules`、root typescript、`svc/finance/target` 均未就位，全量编译 / 测试留到正式归并（装全依赖的主 worktree）执行：

1. 后端 `cargo check`：finance + shared-event（重点复核 3.1 并集 import 无未用 / 重复项）。
2. 前端 `tsc --noEmit`：`cd apps/web && node ../../node_modules/typescript/lib/tsc.js --noEmit`。
3. i18n 严格校验：`apps/web` 下 `node ../../scripts/ci/check-i18n.cjs --mode=quality --strict`。
4. 隔离 drill 库 `topems_b1_drill_fv`：迁移两遍幂等 + 回滚 + DB 用例（`TEST_DATABASE_URL=$(cat /tmp/drill_dsn.txt)`，`--test-threads=1`）。
5. 前端 vitest：装全依赖后补跑。

## 5. 核验过的非问题项

- `lib/shared-event/src/event/mod.rs` 的 −28 行是导出清单换行重排，非真删除：抽样 GisDataImported / HrmEmployeeCreated / WmsInventoryItemReceived / SrmSupplierRegistered / SettlementRejected 全部仍在；payload 计数 main 113 → HEAD 114（+RefundedPayload），无回退丢失。
- 前端 nav.ts / paths.ts 无 refund 注册（main 侧同样没有，属既有现状，非本次回退）。
- `database/rls_policy_expected.json` 在改动清单内，归并时随 RLS 期望表一并复核。

## 6. 未推进项与外部前置

- 是否真正把 finance 批归并到 main 仍属决策动作，**未获拍板前不动 main**；试跑分支不推远端。
- 六类后端漂移未拍板不擅改：#131 付款日期 TIMESTAMPTZ↔NaiveDate、#139 对账 enum 双轨、#138 模板新旧列共存、#142 mapping_config TEXT↔Value、#140 期初余额表名错配、#143 u8_import 漂移。
- 外部前置（本地不可推进）：生产只读 DSN、后端实例恢复、前端整包发布、迁移上库终态、CRM 收款链路全切、六类漂移拍板。
- 既有容忍项（不修）：i18n 唯一失败 `scm:scm.contract_link.k19` empty_in_en；菜单 orphan_DB 20 项；迁移 WARN ordering/idem/missing down/multi-resp。

## 7. 线上复核对照读数（发布后复跑用）

- 凭证：旧包 2 条、金额卡显 `-`；新包应出 ¥128,100.00。
- 总账：旧包四卡合计 26（漏成本类 5001 生产成本、5101 制造费用）；新包六卡合计应 28。
