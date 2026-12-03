import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';
import { render, screen } from '@testing-library/react';

import ScmPurchaseOrderPage from '@/components/scm/ScmPurchaseOrderPage';

const { overviewFixture } = vi.hoisted(() => ({
  overviewFixture: {
    transferable_count: 3,
    transferable_amount: 24940,
    transferred_count: 1,
    awaiting_receipt_count: 1,
    failed_count: 0,
    pending_count: 3,
    draft_count: 65,
    order_total: 71,
    recent: [],
  },
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ schema, breadcrumbs, headerContent, initialSearch }: any) => (
    <div data-testid='crud-page'>
      <div data-testid='schema-name'>{schema?.name}</div>
      <div data-testid='breadcrumbs'>{breadcrumbs?.length}</div>
      <div data-testid='initial-search'>{initialSearch ?? ''}</div>
      {headerContent}
    </div>
  ),
}));

vi.mock('@/api/scm/allocationBatch', () => ({
  allocationBatchApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: [] }),
    detail: vi.fn().mockResolvedValue({ success: true, data: null }),
    verify: vi.fn().mockResolvedValue({ success: true, data: null }),
  },
}));

vi.mock('@/schema-dsl/crudPageAdapter', () => ({
  createCrudPageAdapter: vi.fn(() => ({})),
}));

vi.mock('@/schemas/scm', () => ({
  purchaseOrderSchema: { name: 'purchaseOrder' },
}));

vi.mock('@/schemas/scm/purchaseOrder', () => ({
  registerPurchaseOrderItemsHandler: vi.fn(),
}));

vi.mock('@/api/scm', () => ({
  scmApi: {
    purchaseOrders: {
      inboundOverview: vi.fn().mockResolvedValue({ success: true, data: overviewFixture }),
      toInbound: vi.fn().mockResolvedValue({ success: true, data: {} }),
    },
    // T58：页面挂载了收货弹窗，即便未打开也会用到这几个方法
    inboundReceipts: {
      summary: vi.fn().mockResolvedValue({ success: true, data: null }),
      list: vi.fn().mockResolvedValue({
        success: true,
        data: { items: [], total: 0, page: 1, page_size: 100 },
      }),
      receive: vi.fn().mockResolvedValue({ success: true, data: {} }),
    },
  },
}));

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { PURCHASE_ORDERS: ['scm', 'purchase-orders'] } },
}));

const { integrityFixture } = vi.hoisted(() => ({
  integrityFixture: {
    summary: { shellOrders: 0, mismatchOrders: 0, checkedOrders: 0, emptyDrafts: 0 },
  },
}));

vi.mock('@tanstack/react-query', () => ({
  // 页头有两个查询：转单概况与订单体检，按 queryKey 区分，否则体检读到转单字段会崩
  useQuery: ({ queryKey }: { queryKey?: unknown[] }) => {
    const key = Array.isArray(queryKey) ? queryKey.join(':') : '';
    const data = key.includes('integrity-overview') ? integrityFixture : overviewFixture;
    return { data, isPending: false, isLoading: false };
  },
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/i18n', () => ({ default: { t: (key: string) => key } }));

describe('ScmPurchaseOrderPage', () => {
  it('渲染 CrudPage 并传入正确的 schema', () => {
    render(
      <MemoryRouter>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe(
      'purchaseOrder'
    );
  });

  // T101：从画像/工作台带单号跳进来，首屏就该筛到那一笔
  it('URL 带 keyword 时把单号作为首屏搜索词传给列表', () => {
    render(
      <MemoryRouter initialEntries={['/scm/purchase-orders?keyword=PO-20261201-001']}>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="initial-search"]')?.textContent).toBe(
      'PO-20261201-001'
    );
  });

  it('URL 带 supplier 时按供应商名首屏筛选', () => {
    render(
      <MemoryRouter initialEntries={['/scm/purchase-orders?supplier=优质原材料供应商']}>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="initial-search"]')?.textContent).toBe(
      '优质原材料供应商'
    );
  });

  it('渲染 2 个面包屑', () => {
    render(
      <MemoryRouter>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('2');
  });

  // T57：转单概况
  it('页头渲染转单概况卡，可转单数与可转金额同口径', () => {
    render(
      <MemoryRouter>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    const ready = screen.getByText('scm.purchase_order.k90').parentElement?.textContent;
    expect(ready).toContain('3');
    expect(ready).toContain('24,940.00');
  });

  it('已转入库、在途、失败三态各自独立计数', () => {
    render(
      <MemoryRouter>
        <ScmPurchaseOrderPage />
      </MemoryRouter>
    );
    expect(screen.getByText('scm.purchase_order.k91').parentElement?.textContent).toContain('1');
    expect(screen.getByText('scm.purchase_order.k94').parentElement?.textContent).toContain('0');
  });
});
