import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import ScmPurchaseContractPage from '@/components/scm/ScmPurchaseContractPage';

const { summaryFixture } = vi.hoisted(() => ({
  summaryFixture: {
    contract_total: 1,
    contract_active: 1,
    contract_amount: 100000,
    ordered_amount: 3,
    execution_rate: 0,
    order_total: 68,
    order_unlinked: 65,
    order_unlinked_amount: 65,
  },
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ schema, breadcrumbs, headerContent }: any) => (
    <div data-testid='crud-page'>
      <div data-testid='schema-name'>{schema?.name}</div>
      <div data-testid='breadcrumbs'>{breadcrumbs?.length}</div>
      {headerContent}
    </div>
  ),
}));

vi.mock('@/schema-dsl/crudPageAdapter', () => ({
  createCrudPageAdapter: vi.fn(() => ({})),
}));

vi.mock('@/schemas/scm', () => ({
  purchaseContractWizardSchema: { name: 'purchaseContractWizard' },
}));

vi.mock('@/api/scm', () => ({
  scmApi: {
    purchaseContracts: {
      get: vi.fn().mockResolvedValue({ success: true, data: { items: [] } }),
    },
    contractExecution: {
      summary: vi.fn().mockResolvedValue({ success: true, data: summaryFixture }),
      execution: vi.fn().mockResolvedValue({ success: true, data: null }),
    },
  },
}));

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { PURCHASE_CONTRACTS: ['scm', 'purchase-contracts'] } },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: () => ({ data: summaryFixture, isPending: false, isLoading: false }),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  useMutation: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('@/i18n', () => ({ default: { t: (key: string) => key } }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));
vi.mock('react-router-dom', () => ({
  useSearchParams: () => [new URLSearchParams(), vi.fn()],
}));

describe('ScmPurchaseContractPage', () => {
  it('渲染 CrudPage 并传入正确的 schema', () => {
    render(<ScmPurchaseContractPage />);
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe(
      'purchaseContractWizard'
    );
  });

  it('渲染 2 个面包屑', () => {
    render(<ScmPurchaseContractPage />);
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('2');
  });

  // T56：合同执行总览
  it('页头渲染合同执行总览卡，合同额按千分位展示', () => {
    render(<ScmPurchaseContractPage />);
    expect(screen.getByText('scm.purchase_contract.k87')).toBeTruthy();
    expect(screen.getByText('100,000.00')).toBeTruthy();
  });

  it('未挂合同的订单数单独暴露，不与已下单额混淆', () => {
    render(<ScmPurchaseContractPage />);
    const unlinked = screen.getByText('scm.purchase_contract.k90');
    expect(unlinked.parentElement?.textContent).toContain('65');
  });
});
