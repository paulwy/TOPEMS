import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

import PurchaseOrderPage from '@/components/erp/PurchaseOrderPage';

vi.mock('@/components/ui', () => {
  const Stub = () => null;
  return {
    Badge: Stub,
    Button: Stub,
    Card: Stub,
    Drawer: Stub,
    Input: Stub,
    ListPageTemplate: Stub,
    Modal: Stub,
    Pagination: Stub,
    Select: Stub,
    StatTile: Stub,
    Tabs: Stub,
    ToastContainer: Stub,
  };
});

vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn(() => ({ data: [], isLoading: false, error: null, refetch: vi.fn() })),
  useMutation: vi.fn(() => ({ mutate: vi.fn(), isPending: false })),
  useQueryClient: vi.fn(() => ({ invalidateQueries: vi.fn() })),
}));

vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

vi.mock('@/api/erp', () => ({
  erpApi: {
    purchaseOrders: {
      list: vi.fn(async () => ({ success: true, data: { orders: [] } })),
      create: vi.fn(),
      update: vi.fn(),
      approve: vi.fn(),
      cancel: vi.fn(),
      delete: vi.fn(),
    },
    suppliers: {
      listBrief: vi.fn(async () => ({ success: true, data: { suppliers: [] } })),
    },
  },
}));

describe('PurchaseOrderPage', () => {
  it('空数据下可安全渲染', () => {
    expect(() =>
      render(
        <MemoryRouter>
          <PurchaseOrderPage />
        </MemoryRouter>
      )
    ).not.toThrow();
  });
});
