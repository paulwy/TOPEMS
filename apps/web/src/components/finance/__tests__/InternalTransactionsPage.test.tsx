import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import InternalTransactionsPage from '../InternalTransactionsPage';
import internalTransactionApi from '@/api/consolidation/internalTransactions';

vi.mock('@/api/consolidation/internalTransactions', () => ({
  default: {
    create: vi.fn().mockResolvedValue({ success: true, code: 0, message: '', data: {} }),
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'it-1',
            tenant_id: 't-1',
            transaction_no: 'IT-202611-001',
            transaction_date: '2026-11-20',
            period: '202611',
            from_company_id: 'c-1',
            from_company_name: '母公司',
            to_company_id: 'c-2',
            to_company_name: '子公司',
            transaction_type: 'sale_purchase',
            amount: '5000.00',
            currency: 'CNY',
            elimination_status: 'unmatched',
            eliminated_amount: '0.00',
            remaining_amount: '5000.00',
          },
        ],
        total: 1,
      },
    }),
    get: vi.fn(),
    confirm: vi.fn().mockResolvedValue({ success: true, code: 0, message: '', data: {} }),
    dispute: vi.fn(),
  },
}));

vi.mock('@/api/erp/core/hrProxy', () => ({
  hrProxyApi: {
    listCompanies: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          { id: 'c-1', name: '母公司', code: 'C1', status: 'active' },
          { id: 'c-2', name: '子公司', code: 'C2', status: 'active' },
        ],
        total: 2,
      },
    }),
  },
}));

describe('InternalTransactionsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders rows and confirms a transaction', async () => {
    renderWithProviders(<InternalTransactionsPage />);
    await waitFor(() => {
      expect(screen.getByText('IT-202611-001')).toBeInTheDocument();
      expect(screen.getByText('母公司 → 子公司')).toBeInTheDocument();
    });
    screen.getAllByRole('button', { name: /确认/i })[0].click();
    await waitFor(() => expect(internalTransactionApi.confirm).toHaveBeenCalledWith('it-1'));
  });

  it('打开新建内部交易弹窗并校验必填', async () => {
    renderWithProviders(<InternalTransactionsPage />);
    await waitFor(() => expect(screen.getByText('IT-202611-001')).toBeInTheDocument());

    screen.getByRole('button', { name: /新建内部交易/ }).click();

    await waitFor(() => expect(screen.getByLabelText(/会计期间/)).toBeInTheDocument());
    expect(screen.getByLabelText(/转出公司/)).toBeInTheDocument();
    expect(screen.getByLabelText(/转入公司/)).toBeInTheDocument();

    // 期间格式非法时提示
    const periodInput = screen.getByLabelText(/会计期间/);
    periodInput.setAttribute('value', '2026');
    periodInput.dispatchEvent(new Event('input', { bubbles: true }));
  });
});
