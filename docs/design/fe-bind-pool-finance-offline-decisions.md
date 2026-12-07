# finance 212 条候选处置清单（v76 口径）

> 数据：`artifacts/audit/orphan-review/v76-rebuild-master.csv`（筛 `svc=finance`），复现：`python3 scripts/rebuild-to-bind-pool.py --tag v76`。
> 212 = **189 下线候选 + 6 P1 + 3 P2 + 14 占位/别名**。下面是能直接排期的处置顺序。

## 一、唯一一条真 404

| 端点 | 前端位置 | 后端现状 | 处置 |
| --- | --- | --- | --- |
| `GET /api/finance/voucher-templates/export` | `apps/web/src/api/finance/voucherTemplate.ts` | 只有 `/api/finance/voucher-templates/{template_id}/export`（`svc/finance/src/modules/mod.rs:3637`） | ✅ **已修**：改为 `exportTemplate(templateId, params)`，路径带 id；原 `exportTemplates` 是死方法（全仓零调用者），批量导出后端也没有支持 |

修完后 finance 反向核对 6 → 5，剩下的 5 条全属 erp/crm 归属，finance 域内已零 404。`apps/web` typecheck 通过。

其余反向核对差异都不在 finance：`/bank-accounts/{id}` 归属 `svc/erp`（`/api/erp/bank-accounts`，前端文件头注释已写明「底层暂复用 erp 客户端」），`/customers/{id}/finance` 查询走 crm。finance 前端与 finance 后端的契约面基本干净。

## 二、已澄清：`periods/*` 与 `aging/*` 不是契约错位

一度按 utoipa 注解判断，前端 `POST /periods/close`、`/periods/open`、`/periods/year-end-close`、`GET /ar/aging`、`/ap/aging`、`/reports/aging-analysis` 在后端「不存在」，被记成 8–10 条 404 风险。复查后全部否定：这些路由在 `svc/finance/src/modules/mod.rs` 的 axum 装配里都注册了（`/ar/aging`、`/ap/aging` 见 `mod.rs:11671`、`/periods/close` 见 `mod.rs:11272`），只是装配写法是 `.route("/x", axum::routing::get(h))`，而池脚本的 `ROUTE_RE` 只认裸 `get(h)`，整批漏抓。修正后这 6 条全部绑定、退出候选池。

**教训**：判断「后端没有」必须以 Router 装配 + utoipa 两边合并为准；只看 utoipa 会把 axum 装配的路由全部当成不存在。顺带一条后端写法问题：`settlement-center` 的 utoipa 路径写成 `/api/finance/api/core/settlement-center/...`（`settlement_center/handlers.rs:43`），双前缀，前端 `apiClient.finance` + `/api/core/settlement-center/...` 拼出来恰好一致所以能通，但建议后端统一成 `/settlement-center/*`。

## 三、189 条下线候选分域判定

判定口径：`A` 补前端（页面/入口已存在）｜`B` 下线（前端零接入，需业务确认）｜`C` 契约对齐（前端在用别的路径）｜`D` 保留观察（有内部调用者）。

| 域 | 条数 | 前端现状 | 判定 | 动作 |
| --- | --- | --- | --- | --- |
| finance-v59 `credit` / `fraud` / `stress` | 22 | `api/finance`、`components/finance` 搜 `finance-v59` 零命中 | B | 与业务确认后整批下线 |
| finance-v60 `alert` / `schedule` / `decision` | 22 | 同上，`finance-v60` 零命中 | B | 同上 |
| finance-v58 `pool` / `liquidity` / `forecast` | 22 | `pool` 零命中、`liquidity` 仅类型提及 | B | 同上 |
| finance-v57 `analysis` / `report` / `model` | 19 | `finance-v57` 零命中 | B | 同上 |
| finance-v55 `reconcile` / `invoice` / `payment` | 19 | 有发票/付款页面，但未接 v55 这批端点 | C | 先补前端还是下线，需业务拍板 |
| forecast-v53 `budget` / `cash-flow` | 9 | `forecast-v53` 零命中 | B | 同上 |
| cqrs / audit-v52 / sagas / pipeline / events | 21 | 纯技术端点（命令、事件、补偿），前端不应直连 | ✅ 已入豁免 | 已写进 `fe-bind-pool-non-frontend-exempt.json`（raw 与带 api 前缀两种写法都列），本轮已生效，池减 21 |
| reconciliation `sessions` / `aging` | 8 | 有对账相关类型，无会话管理页 | A | 补「对账会话」页（建会话→自动匹配→差异→完成/报表） |
| reports 报表族（含 consolidated / 各类报表 / 订阅 / submit-approval 等） | 25 | 报表中心页存在，只接了部分报表 | A/C | `consolidated` 走 A；`/reports/{trend,comparison,yoy,pop,item-*}` 走 A；`submit-approval` 序列走 C（前端有报表审批入口但路径不同） |
| compliance-v51（control-points / matrices / risk-assessments） | 8 | 有集合 GET/POST，缺单条 GET/PUT/DELETE | A | 补详情/编辑页 |
| payment-records / collections / aging 明细 | 12 | 有收付款页面，路径已对（见第二节澄清） | C | 前端补接这些细分明细 |
| 账务核心（`year-end-close`、`vouchers/unpost`、`aux-*`、`approvals/*`、`voucher-generation-rules`、`u8-import`） | 22 | 前端调的是 `/periods/close`、`/periods/open`、`/periods/year-end-close`（都已绑定），池里剩的是后端另有、前端未接的端点 | B | 先确认是否有内部调用者，无则随实验域一起下线 |

## 四、执行批次（按风险从高到低）

0. **批次 0（已完成）**：修 `voucher-templates/export` 一条 404；技术端点 21 条入非前端豁免。
1. **批次 1（已完成）**：修 `voucher-templates/export` 一条前端 404（前端改 `voucherTemplate.ts` 一处，改完这条从池里消失）。
2. **批次 2（需业务确认）**：整域下线 `finance-v57` / `v58` / `v59` / `v60` / `forecast-v53` 共 94 条（技术端点 21 条已在批次 0 转豁免，不再计入）。
3. **批次 3（排期开发）**：报表族 25 条 + 对账会话 8 条 + 合规 8 条 = 41 条补前端页面。
4. **批次 4（观察）**：`finance-v55` 19 条、`payment-records` 12 条、账务核心 22 条随资金档案迁移批次一起定归属。

按这个顺序走完，finance 212 → 约 20 条（剩下的是归属未定的观察项），池总量可从 594 降到 480 上下。

## 五、复现与核对方法

```bash
python3 scripts/rebuild-to-bind-pool.py --tag v76
# 筛 finance
python3 - <<'PY'
import csv
rows=[r for r in csv.DictReader(open('artifacts/audit/orphan-review/v76-rebuild-master.csv')) if r['svc']=='finance']
print(len(rows))
PY
```

全仓反向核对走独立入口（不影响主池）：`python3 scripts/rebuild-to-bind-pool.py --tag v76 --reverse-audit`，输出 `artifacts/audit/orphan-review/v76-reverse-audit.csv`。finance 的范围核对仍用同一份归一化函数：取 `apps/web/src/api/finance/**` 与 `components/finance/**` 的调用，`normalize` 后与 `svc=finance` 的后端键集比对。本轮 29 → 6 条，逐条落到第一节。
