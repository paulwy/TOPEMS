# 前端 DTO 与后端写入值集比对（2026-11-30）

共绑定 7 对：一致 5 / **不一致 0** / 后端无权威值集 2。

DB 的 `CHECK` 拦不住这类漂移——前端声明一套值、后端写另一套，两边都自洽，只是页面上的判断分支永远不命中。

绑定规则宁缺毋滥：字段同名不足以定表（`status` 在几十张表里都有），要求文件在 `api/<schema>/` 下、interface 内命中列数唯一最多且 ≥2，或该列在 schema 内唯一归属一张表。`api/admin/` 这类聚合目录直接排除。

## 不一致

无。

## 一致

| 列 | 值集 | 来源 |
| --- | --- | --- |
| `wms.outbound_orders.packing_status` | completed, in_progress, pending | `apps/web/src/api/wms/types.ts` |
| `wms.outbound_orders.picking_status` | completed, in_progress, pending | `apps/web/src/api/wms/types.ts` |
| `wms.outbound_orders.shipping_status` | completed, in_progress, pending | `apps/web/src/api/wms/types.ts` |
| `wms.stock_take_items.adjustment_status` | completed, pending | `apps/web/src/api/wms/types.ts` |
| `wms.stock_takes.adjustment_status` | completed, pending | `apps/web/src/api/wms/types.ts` |

## 后端无权威值集（不判，待 evidence 覆盖）

| 列 | 前端声明 | 来源 |
| --- | --- | --- |
| `mobile.offline_operations.sync_status` | failed, idle, success, syncing | `apps/web/src/api/mobile/index.ts` |
| `wms.stock_take_items.status` | completed, pending | `apps/web/src/api/wms/types.ts` |

## 口径

`diff` 才是缺陷：要么前端类型跟着后端改，要么后端补值。`unverified` 不是通过，是后端这一列还没有权威值集，等 evidence 补上后自动进入比对。

## 复跑

```bash
python3 scripts/audit-status-fe-be-parity.py --write
python3 scripts/audit-status-fe-be-parity.py --gate
```
