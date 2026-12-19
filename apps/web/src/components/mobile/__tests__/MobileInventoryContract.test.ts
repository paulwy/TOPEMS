import { describe, expect, it } from 'vitest';
import { getInventoryLocationLabel, getInventoryStatusLabel } from '../inventoryDisplay';

const t = (key: string) => key;

describe('移动库存真实响应契约', () => {
  it('将 WMS 质量状态 qualified 映射为专用文案', () => {
    expect(getInventoryStatusLabel('qualified', t)).toBe('mobile.mobile_inventory_page.qualified');
    expect(getInventoryStatusLabel('unqualified', t)).toBe(
      'mobile.mobile_inventory_page.unqualified'
    );
    expect(getInventoryStatusLabel('pending_quality', t)).toBe(
      'mobile.mobile_inventory_page.pending_quality'
    );
    expect(getInventoryStatusLabel('pending', t)).toBe(
      'mobile.mobile_inventory_page.pending_quality'
    );
  });

  it('未知状态做可读化兜底，不直接暴露原始枚举', () => {
    expect(getInventoryStatusLabel('quality_hold', t)).toBe('Quality hold');
    expect(getInventoryStatusLabel('', t)).toBe('mobile.mobile_inventory_page.status_unknown');
  });

  it('库位名称、编码和旧字段按优先级展示', () => {
    expect(
      getInventoryLocationLabel(
        {
          location_name: 'A-01-02',
          location_code: 'B-00',
          location: '旧库位',
          location_id: 'loc-1',
        },
        t
      )
    ).toBe('A-01-02');

    expect(
      getInventoryLocationLabel(
        { location_code: 'B-00', location: '旧库位', location_id: 'loc-1' },
        t
      )
    ).toBe('B-00');

    expect(getInventoryLocationLabel({ location: '旧库位', location_id: 'loc-1' }, t)).toBe(
      '旧库位'
    );
  });

  it('location_id 为空时展示未分配库位，存在 ID 但无名称时不渲染空白', () => {
    expect(getInventoryLocationLabel({ location_id: null }, t)).toBe(
      'pages.mobile_inventory_page.unassigned_location'
    );
    expect(getInventoryLocationLabel({ location_id: undefined }, t)).toBe(
      'pages.mobile_inventory_page.unassigned_location'
    );
    expect(getInventoryLocationLabel({ location_id: 'loc-1' }, t)).toBe('loc-1');
  });
});
