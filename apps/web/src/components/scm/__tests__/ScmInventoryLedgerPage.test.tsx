import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

import ScmInventoryLedgerPage from '@/components/scm/ScmInventoryLedgerPage';

const { overviewFixture, stockFixture, movementFixture } = vi.hoisted(() => ({
  overviewFixture: {
    sku_count: 7,
    total_quantity: 7250,
    total_value: 302200,
    zero_stock_count: 1,
    below_min_count: 0,
    below_min_value: 0,
    month_movement_count: 10,
    month_inbound_quantity: 42,
    month_outbound_quantity: 817,
    unlinked_count: 3,
    variance_count: 6,
  },
  stockFixture: [
    {
      item_code: 'RM-1001',
      item_name: '冷轧钢板 SPCC 1.2mm',
      warehouse_name: '原材料仓库',
      quantity: 1200,
      available_quantity: 1200,
      min_quantity: 0,
      total_value: 54000,
      unit: '张',
      snapshot_date: '2026-11-30',
      flow_net: -100,
      variance: 1300,
      below_min: false,
    },
  ],
  movementFixture: {
    items: [
      {
        movement_no: 'MV-INB-PO-INB-T57-002',
        movement_type: 'purchase_in',
        quantity: 20,
        unit: '张',
        item_code: null,
        item_name: '冷轧钢板',
        reference_type: 'inbound_order',
        total_value: 0,
        movement_at: '2026-11-30 14:41',
      },
    ],
    total: 1,
    page: 1,
    page_size: 50,
  },
}));

vi.mock('@/api/scm', () => ({
  scmApi: {
    inventoryLedger: {
      overview: vi.fn().mockResolvedValue({ success: true, data: overviewFixture }),
      stock: vi.fn().mockResolvedValue({
        success: true,
        data: { items: stockFixture, total: stockFixture.length },
      }),
      movements: vi.fn().mockResolvedValue({ success: true, data: movementFixture }),
    },
  },
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { PURCHASE_ORDERS: ['scm', 'purchase-orders'] } },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: ({ queryKey }: any) => {
    const key = String(queryKey?.[2] ?? '');
    if (key === 'inventory-overview') {
      return { data: overviewFixture, isLoading: false };
    }
    if (key === 'inventory-stock') {
      return { data: stockFixture, isLoading: false };
    }
    return { data: movementFixture, isLoading: false };
  },
}));

vi.mock('@/i18n', () => ({ default: { t: (key: string) => key } }));

describe('ScmInventoryLedgerPage', () => {
  it('渲染标题与四张概况卡', () => {
    render(
      <MemoryRouter>
        <ScmInventoryLedgerPage />
      </MemoryRouter>
    );
    expect(screen.getByText('scm.inventory_ledger.k0')).toBeTruthy();
    expect(screen.getByText('7')).toBeTruthy();
    expect(screen.getByText('302,200.00')).toBeTruthy();
  });

  it('库存快照表展示物料、仓库与流水净额', () => {
    render(
      <MemoryRouter>
        <ScmInventoryLedgerPage />
      </MemoryRouter>
    );
    expect(screen.getByText('RM-1001')).toBeTruthy();
    expect(screen.getByText('冷轧钢板 SPCC 1.2mm')).toBeTruthy();
    expect(screen.getByText('原材料仓库')).toBeTruthy();
    expect(screen.getByText('-100')).toBeTruthy();
  });

  it('页签切换到库存流水后展示流水号与类型', async () => {
    render(
      <MemoryRouter>
        <ScmInventoryLedgerPage />
      </MemoryRouter>
    );
    const tab = screen.getByText('scm.inventory_ledger.k30');
    tab.click();
    expect(await screen.findByText('MV-INB-PO-INB-T57-002')).toBeTruthy();
    expect(screen.getByText('purchase_in')).toBeTruthy();
  });
});
