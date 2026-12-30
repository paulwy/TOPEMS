-- ============================================================================
-- 20261224131421 — 库存唯一键补 warehouse_id，批次归一，改为部分唯一索引
-- ============================================================================
-- 背景（TOPEMS-仓储模块代码缺陷清单-20261224.md 1.1 / 1.2）：
--   1. `uq_inventory_org_material_batch (organization_id, material_code, batch_number)`
--      不含仓库。调拨收货（transfer_order.rs）把货 upsert 到目的仓时，必然命中
--      发货刚扣减过的**来源仓**那一行：`DO UPDATE` 只加数量、不改 warehouse_id，
--      于是「来源仓扣了又加回来、目的仓为 0」，单据仍然显示已收货。
--   2. `batch_number` 可空，唯一索引默认 NULLS DISTINCT，`ON CONFLICT` 对 NULL
--      永不命中 → 无批次物料的每次收货都插一行新库存，行数无限膨胀。
--   3. 索引不含 `deleted_at`：软删除的库存行仍占着唯一键，重建同料同批次只能改旧行。
--
-- 本迁移只动索引与重复行，不重建表：
--   1. 合并「同 org + 同仓 + 同物料 + 同归一化批次」的历史重复行（只可能出现在
--      batch_number IS NULL 的场景，因为旧索引对非空批次已经唯一）：
--      数量汇总到最早的一行，其余行软删除并清零。
--   2. 删旧索引，建 `uq_inventory_org_warehouse_material_batch`
--      (organization_id, warehouse_id, material_code, COALESCE(batch_number, ''))
--      WHERE deleted_at IS NULL —— 表达式索引让 NULL 批次与 '' 视为同一行，
--      部分索引让软删除行不再阻塞重建。
--   3. 应用侧 upsert 的冲突目标同步改成上述列 + `WHERE deleted_at IS NULL`
--      （inbound_order.rs 收货、transfer_order.rs 调拨收货）。
--
-- 幂等：聚合/软删都可重放（已无重复行时 HAVING COUNT(*) > 1 不返回）；
--   索引先 DROP IF EXISTS 再 CREATE IF NOT EXISTS。
-- 回滚：new→old 会因「同 org+物料+批次跨仓多行」无法恢复旧唯一索引，
--   故不提供 down 脚本；需要回退时按仓库删数据后手工重建旧索引。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '300s';

-- 1) 合并重复行：数量汇总到最早一行 -------------------------------------------
WITH dup AS (
    SELECT organization_id,
           warehouse_id,
           material_code,
           COALESCE(batch_number, '') AS batch_norm,
           SUM(quantity)              AS total_quantity,
           SUM(COALESCE(available_quantity, 0)) AS total_available
    FROM wms.inventory
    WHERE deleted_at IS NULL
    GROUP BY 1, 2, 3, 4
    HAVING COUNT(*) > 1
), keeper AS (
    SELECT DISTINCT ON (i.organization_id, i.warehouse_id, i.material_code, COALESCE(i.batch_number, ''))
           i.id,
           i.organization_id,
           i.warehouse_id,
           i.material_code,
           COALESCE(i.batch_number, '') AS batch_norm
    FROM wms.inventory i
    JOIN dup d
      ON d.organization_id = i.organization_id
     AND d.warehouse_id = i.warehouse_id
     AND d.material_code = i.material_code
     AND d.batch_norm = COALESCE(i.batch_number, '')
    WHERE i.deleted_at IS NULL
    ORDER BY i.organization_id, i.warehouse_id, i.material_code, COALESCE(i.batch_number, ''),
             i.created_at, i.id
)
UPDATE wms.inventory inv
SET quantity           = d.total_quantity,
    available_quantity = d.total_available,
    updated_at         = NOW()
FROM keeper k
JOIN dup d
  ON d.organization_id = k.organization_id
 AND d.warehouse_id = k.warehouse_id
 AND d.material_code = k.material_code
 AND d.batch_norm = k.batch_norm
WHERE inv.id = k.id;

-- 2) 重复行（非 keeper）软删除并清零 -----------------------------------------
UPDATE wms.inventory inv
SET deleted_at         = NOW(),
    quantity           = 0,
    available_quantity = 0,
    updated_at         = NOW()
WHERE inv.deleted_at IS NULL
  AND EXISTS (
      SELECT 1
      FROM wms.inventory other
      WHERE other.deleted_at IS NULL
        AND other.id <> inv.id
        AND other.organization_id = inv.organization_id
        AND other.warehouse_id = inv.warehouse_id
        AND other.material_code = inv.material_code
        AND COALESCE(other.batch_number, '') = COALESCE(inv.batch_number, '')
        AND (other.created_at, other.id) < (inv.created_at, inv.id)
  );

-- 3) 换索引 -------------------------------------------------------------------
DROP INDEX IF EXISTS wms.uq_inventory_org_material_batch;

CREATE UNIQUE INDEX IF NOT EXISTS uq_inventory_org_warehouse_material_batch
    ON wms.inventory (
        organization_id,
        warehouse_id,
        material_code,
        (COALESCE(batch_number, ''))
    )
    WHERE deleted_at IS NULL;

COMMENT ON INDEX wms.uq_inventory_org_warehouse_material_batch IS
    '库存按「组织 + 仓库 + 物料 + 归一化批次」唯一；软删除行不占用唯一键（缺陷清单 1.1/1.2）';