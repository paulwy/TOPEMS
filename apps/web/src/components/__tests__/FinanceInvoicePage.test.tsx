import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import FinanceInvoicePage from '../finance/FinanceInvoicePage';

vi.unmock('@/schema-dsl/crudPageAdapter');

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => {
      const crudTranslations: Record<string, string> = {
        'schema:crud_page_adapter.k0': '加载列表失败',
        'schema:crud_page_adapter.k1': '创建失败',
        'schema:crud_page_adapter.k2': '更新失败',
        'schema:crud_page_adapter.k3': '删除失败',
        'schema:crud_page_adapter.k4': '记录不存在',
      };
      return crudTranslations[key] ?? key;
    },
    exists: () => true,
  },
}));

const mockCrudPage = vi.hoisted(() => vi.fn());

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: (props: Record<string, unknown>) => {
    mockCrudPage(props);
    return <div data-testid='crud-page'>crud-page</div>;
  },
}));

vi.mock('@/schemas/finance', () => ({
  invoiceSchema: { name: 'invoiceSchema' },
}));

const mocks = vi.hoisted(() => ({
  getSalesInvoices: vi.fn(),
  createSalesInvoice: vi.fn(),
  updateSalesInvoice: vi.fn(),
  deleteSalesInvoice: vi.fn(),
  getCustomer: vi.fn(),
}));

vi.mock('@/api/finance', () => ({
  crmFinanceApi: {
    getSalesInvoices: mocks.getSalesInvoices,
    createSalesInvoice: mocks.createSalesInvoice,
    updateSalesInvoice: mocks.updateSalesInvoice,
    deleteSalesInvoice: mocks.deleteSalesInvoice,
  },
}));

vi.mock('@/api/crm', () => ({
  customerApi: { get: mocks.getCustomer },
}));

describe('FinanceInvoicePage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.getSalesInvoices.mockResolvedValue({
      items: [{ id: 'inv-1', invoice_number: 'INV-001' }],
      total: 1,
      page: 1,
      page_size: 10,
    });
    mocks.createSalesInvoice.mockResolvedValue({ id: 'inv-2', invoice_number: 'INV-002' });
    mocks.updateSalesInvoice.mockResolvedValue({ id: 'inv-1', status: 'paid' });
    mocks.deleteSalesInvoice.mockResolvedValue(undefined);
    mocks.getCustomer.mockResolvedValue({ success: true, data: { name: '测试客户' } });
  });

  it('renders invoice management through CrudPage with finance breadcrumbs', () => {
    render(<FinanceInvoicePage />);

    expect(screen.getByTestId('crud-page')).toBeInTheDocument();
    expect(mockCrudPage).toHaveBeenCalledWith(
      expect.objectContaining({
        schema: { name: 'invoiceSchema' },
        breadcrumbs: [
          { label: 'finance.finance_invoice_page.k1' },
          { label: 'finance.finance_invoice_page.k0' },
        ],
      })
    );
  });

  it('maps list params pageSize to page_size and calls sales-invoice list API', async () => {
    render(<FinanceInvoicePage />);
    const props = mockCrudPage.mock.calls[0][0];

    const result = await props.apiAdapter.list({ page: 1, pageSize: 10, search: 'INV' });

    expect(mocks.getSalesInvoices).toHaveBeenCalledWith({ page: 1, page_size: 10, search: 'INV' });
    expect(result).toEqual({
      data: [{ id: 'inv-1', invoice_number: 'INV-001' }],
      total: 1,
    });
  });

  it('creates via /sales-invoices payload with customer name and totalAmount', async () => {
    render(<FinanceInvoicePage />);
    const props = mockCrudPage.mock.calls[0][0];

    await expect(
      props.apiAdapter.create({
        invoice_number: 'INV-002',
        customer_id: 'cust-1',
        amount: 100,
        tax_amount: 13,
        invoice_date: '2026-12-07',
      })
    ).resolves.toEqual({ id: 'inv-2', invoice_number: 'INV-002' });

    expect(mocks.getCustomer).toHaveBeenCalledWith('cust-1');
    expect(mocks.createSalesInvoice).toHaveBeenCalledWith({
      invoice_number: 'INV-002',
      customer_id: 'cust-1',
      customer_name: '测试客户',
      invoice_date: '2026-12-07',
      due_date: undefined,
      amount: 100,
      tax_amount: 13,
      totalAmount: 113,
      invoice_type: 'vat_general',
    });
  });

  it('delegates update and delete to sales invoice methods', async () => {
    render(<FinanceInvoicePage />);
    const props = mockCrudPage.mock.calls[0][0];

    await expect(props.apiAdapter.update('inv-1', { amount: 150 })).resolves.toEqual({
      id: 'inv-1',
      status: 'paid',
    });
    await expect(props.apiAdapter.delete('inv-1')).resolves.toBeUndefined();

    expect(mocks.updateSalesInvoice).toHaveBeenCalledWith('inv-1', {
      customer_name: undefined,
      due_date: undefined,
      amount: 150,
      tax_amount: 0,
      invoice_type: undefined,
    });
    expect(mocks.deleteSalesInvoice).toHaveBeenCalledWith('inv-1');
  });

  it('throws translated errors when sales invoice API operations fail', async () => {
    mocks.getSalesInvoices.mockRejectedValueOnce(new Error('加载列表失败'));
    mocks.createSalesInvoice.mockRejectedValueOnce(new Error('创建失败'));
    mocks.updateSalesInvoice.mockRejectedValueOnce(new Error('更新失败'));
    mocks.deleteSalesInvoice.mockRejectedValueOnce(new Error('删除失败'));

    render(<FinanceInvoicePage />);
    const props = mockCrudPage.mock.calls[0][0];

    await expect(props.apiAdapter.list({})).rejects.toThrow('加载列表失败');
    await expect(props.apiAdapter.create({})).rejects.toThrow('创建失败');
    await expect(props.apiAdapter.update('inv-1', {})).rejects.toThrow('更新失败');
    await expect(props.apiAdapter.delete('inv-1')).rejects.toThrow('删除失败');
  });
});
