# WMS 出库明细状态：组合口径

`wms.outbound_order_items` 表里**没有** `status` 列。明细只有三组数量列
（`requested_quantity` / `picked_quantity` / `packed_quantity` / `shipped_quantity`）
和两个历史状态列 `picking_status` / `packing_status`。

`picking_status` / `packing_status` 目前**全仓没有任何写入点**（拣货、打包、发货
都只改数量列），列值恒为 `NULL` 或建表默认值，不能直接当明细状态用。所以明细
状态是在读侧按数量列 + 单据头状态组合出来的。

## 计算位置

唯一计算点是 `svc/wms/src/modules/outbound_order.rs::list_outbound_order_items`
的 `SELECT ... CASE ... END AS status`。任何需要明细状态的地方（前端列表、导出、
后续接口）都应复用这一个口径，不要各自再拼一套。

## 判定顺序（自上而下，命中即停）

| 序 | 条件 | `status` |
|---|---|---|
| 1 | `shipped_quantity > 0` 且 `shipped_quantity >= requested_quantity` | `shipped` |
| 2 | `shipped_quantity > 0` | `partially_shipped` |
| 3 | 单据头 `status = 'cancelled'` | `cancelled` |
| 4 | `packed_quantity > 0` 且 `packed_quantity >= requested_quantity` | `packed` |
| 5 | `picked_quantity > 0` 且 `picked_quantity >= requested_quantity` | `picked` |
| 6 | `picked_quantity > 0` | `picking` |
| 7 | 单据头 `status = 'completed'` | `completed` |
| 8 | 单据头 `status = 'packing'` | `packing` |
| 9 | 单据头 `status = 'shipping'` | `packed` |
| 10 | 其余 | `pending` |

## 几个刻意的取舍

- **发货事实优先于取消。** 单据在部分发货后被取消时，已发的行仍显示
  `partially_shipped` / `shipped`，不显示 `cancelled`。否则「库存已经出库、
  明细却显示已取消」会把账实不符藏起来，对账时找不到差异来源。
- **数量列优先于单据头状态。** 单据头走到 `packing` 但某行一件没拣时，该行
  仍是 `pending`，而不是跟着头显示 `packing` —— 明细上的状态要能回答「这一行
  做到哪一步了」。
- **`picking` 一词在这里是「已拣一部分」**，与单据头的 `picking`（整个单据在
  拣货中）同名不同义。前端若要给明细状态配文案，建议按
  `pending / picking / picked / packing / packed / partially_shipped / shipped /
  cancelled / completed` 单独建一份字典，不要直接复用单据头的状态字典。
- **不做 `requested_quantity = 0` 的特判。** 判定先要求对应数量 `> 0`，所以
  `requested_quantity` 为 0 或 `NULL` 的行只会落到 `pending` / 头状态分支，
  不会因为 `0 >= 0` 被误判成 `shipped`。

## 当前数据来源的现状（重要）

明细上真正有写入点的只有 `shipped_quantity`（`/ship` 里 `+= 上一批发货量`）。
`picked_quantity` / `packed_quantity` 目前**没有任何写入点**：

- 行级拣货只写 `wms.wave_pick_items`，而 `wave_pick_items` 只有
  `outbound_order_id`（订单级）+ `material_code`，没有 `outbound_item_id`，
  无法安全回写到具体明细行（同一订单同物料多行时会串行/重复计）。
- 打包（`/pack`）只改单据头状态，没有明细级打包动作。

所以现在实际能命中的分支是 1、2、3、7–10；分支 4–6（`packed` / `picked` /
`picking`）是**已就位但暂无数据来源**。要让它们生效，得先补两件：
`wave_pick_items` 增加 `outbound_item_id` 挂接 + 拣货/打包回写数量列。
在那之前，明细状态等价于「已发量 + 单据头状态」，不要指望它体现拣货进度。

## 若要改成真实的明细状态列

需要：新增 `status` 列 + 在 `/pick`、`/pack`、`/ship`、`/cancel` 里跟着写，
并处理历史数据回填口径（历史行只能按数量列反推，与本文档同一套规则）。
在数量列才是唯一事实来源之前，不建议引入这列——两套事实源迟早会不一致。