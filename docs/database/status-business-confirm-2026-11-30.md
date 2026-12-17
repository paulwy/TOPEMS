# 状态值域确认单（2026-11-30）

**0 列待确认 —— 已清零。**

进过本单的 4 列已全部有归宿：2 列归「内部字段」不落约束，2 列判定为死列或整表归档。

范围里另外 30 列自始没有页面、也没有逻辑读，按「内部字段」处理，从未进本单；还有 22 列在冻结候选里定过值集，不重复问。业务侧不再需要回答任何问题。

---

## 已清零

这份单子已经没有待确认项，上面的数字与范围账本对得上。

　　**内部字段（32 列：无写入点、无前端字段，等有写入路径再定）**：`hrm.employees.marital_status`、`wms.inbound_orders.inspection_status`；其余 30 列自始按内部字段处理，见 `docs/database/status-confirm-scope-2026-11-30.json`。

　　**死列/归档（表级或列级处理）**：`lims.samples.status`、`plugin_finance.accounting_subjects.status`

## 复跑

```bash
python3 scripts/gen-status-business-confirm.py --write
python3 scripts/gen-status-business-confirm.py --check
```
