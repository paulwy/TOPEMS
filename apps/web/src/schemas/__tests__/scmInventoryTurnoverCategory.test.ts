/**
 * 库存周转分析 schema 守卫（第 16 批）
 *
 * 该页原有一个「分类」筛选项，值是「原材料/零部件/成品/包装材料」四个中文译名，
 * 但 scm.wms_inventory_snapshots.category 没有任何写入路径（WMS 同步只写数量与金额），
 * 筛选恒 0 命中。本批把伪枚举连同展示列一起去掉，锁住不再回来。
 */
import { describe, expect, it } from 'vitest';
import { inventoryTurnoverSchema } from '../scm/inventoryTurnover';

describe('scm 库存周转分析', () => {
  it('不再暴露基于空列的 category 筛选', () => {
    const filters = (inventoryTurnoverSchema.list?.filters ?? []) as Array<{
      id?: string;
      options?: Array<{ value: unknown }>;
    }>;
    expect(filters.find((f) => f.id === 'category')).toBeUndefined();
    for (const f of filters) {
      for (const o of f.options ?? []) {
        expect(String(o.value)).not.toMatch(/[\u4e00-\u9fa5]/);
      }
    }
  });

  it('category 字段不再出现在列表列与详情分组', () => {
    const fieldNames = inventoryTurnoverSchema.fields.map((f) => f.name);
    expect(fieldNames).not.toContain('category');
    expect((inventoryTurnoverSchema.list?.columns ?? []) as string[]).not.toContain('category');
  });
});
