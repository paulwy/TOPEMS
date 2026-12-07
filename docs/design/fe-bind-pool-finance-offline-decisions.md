# finance 212 条候选处置清单（v76 口径）

> 数据：`artifacts/audit/orphan-review/v76-rebuild-master.csv`（筛 `svc=finance`），复现：`python3 scripts/rebuild-to-bind-pool.py --tag v76`。
> 本轮口径修正（⑯ nest 链解析 + ㉒ utoipa 中间属性／三次剥段）后，finance 的真实缺口首次完整可见：**212 = 189 下线候选 + 6 P1 + 3 P2 + 14 占位/别名**。下面是能直接排期的处置顺序。

## 一、先修：唯一一条已确认的前端 404

| 端点 | 前端位置 | 后端现状 | 处置 |
| --- | --- | --- | --- |
| `GET /api/finance/voucher-templates/export` | `apps/web/src/api/finance/voucherTemplate.ts` | 只有 `/api/finance/voucher-templates/{template_id}/export`（`svc/finance/src/modules/mod.rs:3637`） | **前端漏了 templateId**：改为 `` `/voucher-templates/${templateId}/export` ``，或后端补集合导出 |

其余反向核对差异都不在 finance：`/bank-accounts/{id}` 归属 `svc/erp`（`/api/erp/bank-accounts`，前端文件头注释已写明「底层暂复用 erp 客户端」），`/customers/{id}/finance` 查询走 crm。finance 前端与 finance 后端的契约面基本健康。

顺带一条后端写法问题：`settlement-center` 的 utoipa 路径写成 `/api/finance/api/core/settlement-center/...`（`svc/finance/src/modules/settlement_center/handlers.rs:43`），双前缀。前端 `apiClient.finance` + `/api/core/settlement-center/...` 拼出来恰好一致，所以能通；但这层写法已让静态比对长期对不上（本轮靠 normalize 三次剥段兼容）。建议后端统一改成 `/api/core/settlement-center/*` 或 `/settlement-center/*`，前端同步。

## 二、189 条下线候选分域判定

判定口径：`A` 补前端（页面/入口已存在）｜`B` 下线（前端零接入，需业务确认）｜`C` 契约对齐（前端在用别的路径）｜`D` 保留观察（有内部调用者）。

| 域 | 条数 | 前端现状 | 判定 | 动作 |
| --- | --- | --- | --- | --- |
| finance-v59 `credit` / `fraud` / `stress` | 22 | `api/finance`、`components/finance` 搜 `finance-v59` 零命中 | B | 与业务确认后整批下线 |
| finance-v60 `alert` / `schedule` / `decision` | 22 | 同上，`finance-v60` 零命中 | B | 同上 |
| finance-v58 `pool` / `liquidity` / `forecast` | 22 | `pool` 零命中、`liquidity` 仅类型提及 | B | 同上 |
| finance-v57 `analysis` / `report` / `model` | 19 | `finance-v57` 零命中 | B | 同上 |
| finance-v55 `reconcile` / `invoice` / `payment` | 19 | 有发票/付款页面，但未接 v55 这批端点 | C | 先补前端还是下线，需业务拍板 |
| forecast-v53 `budget` / `cash-flow` | 9 | `forecast-v53` 零命中 | B | 同上 |
| cqrs / audit-v52 / sagas / pipeline / events | 21 | 纯技术端点（命令、事件、补偿），前端不应直连 | D | 保留，但补进非前端豁免清单，避免每轮重复出现 |
| reconciliation `sessions` / `aging` | 8 | 有对账相关类型，无会话管理页 | A | 补「对账会话」页（建会话→自动匹配→差异→完成/报表） |
| reports 报表族（含 consolidated / 各类报表 / 订阅 / submit-approval 等） | 25 | 报表中心页存在，只接了部分报表 | A/C | `consolidated` 走 A；`/reports/{trend,comparison,yoy,pop,item-*}` 走 A；`submit-approval` 序列走 C（前端有报表审批入口但路径不同） |
| compliance-v51（control-points / matrices / risk-assessments） | 8 | 有集合 GET/POST，缺单条 GET/PUT/DELETE | A | 补详情/编辑页 |
| payment-records / collections / aging 明细 | 12 | 有收付款页面，路径不同（`/ar/aging` vs `/aging/receivable`） | C | 统一路径后前端零改动，或后端加别名 |
| 账务核心（`periods/close|open`、`year-end-close`、`vouchers/unpost`、`aux-*`、`approvals/*`、`voucher-generation-rules`、`u8-import`） | 22 | 前端在用不同形态的同一业务：`POST /periods/close`（body 带 period）vs 后端 `/periods/{year}/{month}/close`；`POST /periods/year-end-close` vs 后端 `/year-end-close` | C | **优先**：两种路径二选一（建议后端加 alias 或前端改路径），这类不修就是线上 404 |

## 三、执行批次（按风险从高到低）

1. **批次 1（今天可做）**：修 `voucher-templates/export` 一条前端 404；`periods/close`、`periods/open`、`year-end-close`、`aging/*` 这 8–10 条契约对齐（前端与后端各改一处，改完这 10 条从池里消失）。
2. **批次 2（需业务确认）**：整域下线 `finance-v57` / `v58` / `v59` / `v60` / `forecast-v53` 共 94 条，技术端点（cqrs/audit/sagas）22 条转非前端豁免。合计 116 条一次性移出池。
3. **批次 3（排期开发）**：报表族 25 条 + 对账会话 8 条 + 合规 8 条 = 41 条补前端页面。
4. **批次 4（观察）**：`finance-v55` 19 条、`payment-records` 12 条随资金档案迁移批次一起定归属。

按这个顺序走完，finance 212 → 约 20 条（剩下的是归属未定的观察项），池总量可从 611 降到 500 上下。

## 四、复现与核对方法

```bash
python3 scripts/rebuild-to-bind-pool.py --tag v76
# 筛 finance
python3 - <<'PY'
import csv
rows=[r for r in csv.DictReader(open('artifacts/audit/orphan-review/v76-rebuild-master.csv')) if r['svc']=='finance']
print(len(rows))
PY
```

反向核对（前端调了、后端没有）用同一份归一化函数：取 `apps/web/src/api/finance/**` 与 `components/finance/**` 的调用，`normalize` 后与 `svc=finance` 的后端键集比对。本轮 29 → 6 条，逐条落到上面第一节。
