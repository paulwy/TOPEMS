# BUG-032 借款模块立项

- 状态：已立项，待排期开发
- 级别：P1
- 关联：GitHub Issue #346；`docs/modules/business/finance-expense-loan-gap.md` §4
- 日期：2026-12-07

## 1. 立项结论

借款模块从费用报销批次中独立立项，不进入 BUG-033 的发布范围。一期只做“员工借款申请 → 审批 → 放款 → 部分/全额还款 → 结清”的本金与状态闭环，不做借款预算、利息、银行直连、多币种。

## 2. 一期范围

1. 借款申请：借款人、部门、金额、用途、预计还款日、备注。
2. 审批：提交、审批通过、驳回、撤回。
3. 放款：登记放款日期、放款金额、付款凭证号。
4. 还款：支持多次部分还款，登记日期、金额、方式、凭证号；累计还款达到借款金额后自动结清。
5. 页面：借款申请列表/详情、我的借款、还款登记。
6. 权限：`finance:loan:read/create/update/delete/approve/disburse/repay`，审批与放款分离。
7. 报表口径：借款余额 = 放款金额 − 已还金额；列表展示 status、outstanding_amount。

## 3. 不在本期范围

- 借款预算、额度占用、超预算拦截。
- 利息、手续费、罚息、展期。
- 银行代发、银企直连、多币种。
- 与工资代扣、报销冲抵的自动核销。
- 放款/还款自动生成总账凭证（一期只保留凭证号字段，凭证联动单独评估）。

## 4. 数据模型

### 4.1 `finance.loan_requests`

| 字段 | 类型 | 说明 |
|---|---|---|
| id | UUID | 主键 |
| tenant_id | UUID | 租户，FORCE RLS |
| loan_no | TEXT | 单号，租户内唯一 |
| employee_id | UUID | 借款人 |
| employee_name | TEXT | 冗余姓名 |
| department | TEXT | 冗余部门 |
| amount | NUMERIC(18,2) | 借款金额，>0 |
| repaid_amount | NUMERIC(18,2) | 已还金额，默认 0 |
| purpose | TEXT | 用途 |
| expected_repayment_date | DATE | 预计还款日 |
| status | TEXT | draft/pending/approved/disbursed/repaying/closed/rejected/cancelled |
| applied_at / approved_at / disbursed_at / closed_at | TIMESTAMPTZ | 节点时间 |
| approved_by / disbursed_by | TEXT | 操作人 |
| reject_reason | TEXT | 驳回原因 |
| voucher_no | TEXT | 放款凭证号，可空 |
| created_at / updated_at / deleted_at | TIMESTAMPTZ | 审计 |

约束：`amount > 0`；`repaid_amount >= 0 AND repaid_amount <= amount`；`(tenant_id, loan_no)` 唯一；`status` 枚举检查。

### 4.2 `finance.loan_repayments`

| 字段 | 类型 | 说明 |
|---|---|---|
| id | UUID | 主键 |
| tenant_id | UUID | 租户，FORCE RLS |
| loan_id | UUID | 关联借款单，ON DELETE RESTRICT |
| repayment_date | DATE | 还款日期 |
| amount | NUMERIC(18,2) | 还款金额，>0 |
| method | TEXT | cash/bank/payroll/other |
| voucher_no | TEXT | 凭证号，可空 |
| note | TEXT | 备注 |
| created_by | TEXT | 登记人 |
| created_at / updated_at / deleted_at | TIMESTAMPTZ | 审计 |

约束：单笔还款不得超过未还余额；累计还款由服务层在事务内重算并回写主单。

## 5. 状态机

```text
draft → pending → approved → disbursed → repaying → closed
   │       │          │
   └→ cancelled      └→ rejected
```

- `draft`：可编辑、可提交、可删除。
- `pending`：只可审批通过/驳回/撤回；金额与借款人锁定。
- `approved`：可放款；放款金额必须等于借款金额。
- `disbursed`：可登记还款；首笔还款后进入 `repaying`。
- `repaying`：继续部分还款；余额为 0 自动 `closed`。
- `closed/rejected/cancelled`：终态，不可再改金额或还款。

## 6. API

| 方法 | 路径 | 权限 | 说明 |
|---|---|---|---|
| GET | `/api/finance/loans` | `finance:loan:read` | 分页列表，支持员工/状态/日期 |
| POST | `/api/finance/loans` | `finance:loan:create` | 新建草稿 |
| GET | `/api/finance/loans/{id}` | `finance:loan:read` | 详情含还款记录 |
| PUT | `/api/finance/loans/{id}` | `finance:loan:update` | 仅 draft 可改 |
| DELETE | `/api/finance/loans/{id}` | `finance:loan:delete` | 仅 draft 软删除 |
| POST | `/api/finance/loans/{id}/submit` | `finance:loan:update` | draft → pending |
| POST | `/api/finance/loans/{id}/approve` | `finance:loan:approve` | pending → approved |
| POST | `/api/finance/loans/{id}/reject` | `finance:loan:approve` | pending → rejected，带原因 |
| POST | `/api/finance/loans/{id}/cancel` | `finance:loan:update` | draft/pending → cancelled |
| POST | `/api/finance/loans/{id}/disburse` | `finance:loan:disburse` | approved → disbursed，登记日期/凭证号 |
| POST | `/api/finance/loans/{id}/repayments` | `finance:loan:repay` | 登记还款并回写余额 |

统一返回 `ApiResponse`；状态冲突返回 409 `LOAN_STATUS_CONFLICT`，金额越界返回 422 `LOAN_AMOUNT_INVALID`。

## 7. 页面

- `/finance/loans`：列表（单号、借款人、部门、金额、已还、余额、状态、预计还款日）+ 新建/编辑/详情。
- 详情抽屉：基本信息、审批轨迹、还款记录、放款/还款动作。
- `/finance/my-loans`：当前员工的借款与待还余额；复用列表组件，按 `employee_id` 过滤。
- 状态动作按权限和状态显隐；还款弹窗校验未还余额。

## 8. 验收标准

1. 新建 1000 元借款 → 提交 → 审批通过 → 放款，状态 `disbursed`，余额 1000。
2. 还款 300 → 状态 `repaying`，余额 700；再还 700 → `closed`，余额 0。
3. 还款 800 超过余额 700 返回 422，主单与还款表均不落库。
4. 终态单据不可编辑金额、不可重复放款、不可再登记还款。
5. 驳回必须带原因，驳回后不可放款。
6. 列表/详情金额、余额、日期与数据库一致；RLS 下跨租户不可见。
7. 权限：无 `finance:loan:approve` 调审批返回 403；无 `finance:loan:repay` 调还款返回 403。
8. 回归：费用报销、付款、应收应付列表与动作不受影响。

## 9. 排期

| 阶段 | 内容 | 工作量 |
|---|---|---|
| M1 | 迁移、表、RLS、权限码、菜单 | 1–2 人日 |
| M2 | 借款 CRUD、状态机、还款服务与单测 | 3–4 人日 |
| M3 | 列表/详情/我的借款页面与 i18n | 2–3 人日 |
| M4 | QA 闭环、权限负向、回归与文档 | 2–3 人日 |

合计 8–12 人日，建议独立分支 `feat/finance-loan-module`，不并入 BUG-033 发布。

## 10. 待产品确认

1. 审批链：单级财务审批即可，还是需要部门负责人 + 财务两级？默认单级 `finance:loan:approve`。
2. 放款与凭证：一期只登记凭证号，还是必须生成付款单/总账凭证？默认只登记，凭证联动另立项。
3. 同一员工是否允许并存多笔未结清借款？默认允许，按单管理余额。

## 11. 一期实施记录（2026-12-07）

- 迁移：`database/migrations/20261207110000_finance_loan_module.sql`、`20261207120000_finance_loan_menu_icon.sql`；回滚脚本同名置于 `database/rollback/`。
- 后端：`svc/finance/src/modules/loans.rs`，路由与 OpenAPI 已注册；端点与第 6 节一致。
- 前端：`FinanceLoanPage.tsx`、`schemas/finance/loan.ts`、`api/finance/loan.ts`，路由 `/finance/loans`，侧边栏“借款管理”。
- 验收证据：API 全链路 `LN-202612-87E52641`（1200.50 → 200.50 + 1000 → closed）；UI 全链路 `LN-202612-EF42F501`（500 → 200 + 300 → closed），详情抽屉逐笔展示两笔还款的日期/金额/方式/凭证号/备注；驳回/撤回/超还 422 均通过。详见 `docs/testing/qa-playbook/records/QA-2026-12-A.md` 12.12。
- 菜单图标：`20261207120000` 在 RLS 下为空更新，`20261207130000` 以系统上下文修正，生产回读 `finance-loans` 的 `icon=Wallet`。
- 写门收敛：`/loans` 已映射到 `loan` 子域，`finance:loan:*` 细码先于模块回退门生效；`disburse` / `repay` 已纳入子域写动作集，仅持放款或还款权限的角色不再被前置 403。
