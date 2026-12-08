/**
 * ERP 库存 schema 守卫（第 19 批）
 *
 * 原「仓库」筛选是 W001/W002/W003 三个写死的码，后端 list_inventory 根本没有
 * warehouse 参数，生产 erp.inventory 的 warehouse_id 也全为 NULL——筛了等于没筛。
 * 本批移除，等库存行真正关联 wms.warehouses 后再以 dynamicOptions 接回。
 */
import { describe, expect, it } from 'vitest';
import { inventorySchema } from '../erp/inventory';

describe('erp 库存 schema', () => {
  it('不再暴露后端不支持的 warehouse 筛选', () => {
    const filters = (inventorySchema.list?.filters ?? []) as Array<{ id?: string }>;
    expect(filters.find((f) => f.id === 'warehouse')).toBeUndefined();
  });

  it('warehouse_id 仍是表单里的动态下拉（外键），没有被误删', () => {
    const field = inventorySchema.fields.find((f) => f.name === 'warehouse_id');
    expect(field).toBeDefined();
    expect(inventorySchema.dynamicOptions?.some((d) => d.field === 'warehouse_id')).toBe(true);
  });
});
