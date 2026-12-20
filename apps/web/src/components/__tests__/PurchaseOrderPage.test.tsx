import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

import PurchaseOrderPage from '../erp/PurchaseOrderPage';
import { erpApi } from '@/api/erp';

// PurchaseOrderPage 是手写 redesign 页面（ListPageTemplate + useQuery/useMutation）。
// 本批把「假创建 / 假审批 / 假收货」换成真实端点，测试锁定：真实字段、后端值域、真实提交参数。

const mockListPage = vi.hoisted(() => vi.fn());
const mockTabs = vi.hoisted(() => vi.fn());

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key, exists: () => false },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      opts ? `${key}:${JSON.stringify(opts)}` : key,
  }),
}));

vi.mock('@/components/ui', () => ({
  ListPageTemplate: (props: Record<string, unknown>) => {
    mockListPage(props);
    return (
      <div data-testid='list-page'>
        {props.toolbar as React.ReactNode}
        {props.children as React.ReactNode}
        {props.footer as React.ReactNode}
      </div>
    );
  },
  Tabs: (props: Record<string, unknown>) => {
    mockTabs(props);
    return <div data-testid='tabs' />;
  },
  Badge: ({ children }: { children?: React.ReactNode }) => (
    <span data-testid='badge'>{children}</span>
  ),
  Button: ({
    children,
    onClick,
    disabled,
  }: {
    children?: React.ReactNode;
    onClick?: () => void;
    disabled?: boolean;
  }) => (
    <button
      type='button'
      onClick={onClick}
      disabled={disabled}
    >
      {children}
    </button>
  ),
  Card: ({ children, title }: { children?: React.ReactNode; title?: React.ReactNode }) => (
    <div>
      {title}
      {children}
    </div>
  ),
  Drawer: ({ open, children }: { open?: boolean; children?: React.ReactNode }) =>
    open ? <div data-testid='drawer'>{children}</div> : null,
  Modal: ({
    open,
    children,
    footer,
  }: {
    open?: boolean;
    children?: React.ReactNode;
    footer?: React.ReactNode;
  }) =>
    open ? (
      <div data-testid='modal'>
        {children}
        {footer}
      </div>
    ) : null,
  Input: ({
    value,
    onChange,
    id,
    type,
    'aria-label': ariaLabel,
  }: {
    value?: string;
    onChange?: (e: React.ChangeEvent<HTMLInputElement>) => void;
    id?: string;
    type?: string;
    'aria-label'?: string;
  }) => (
    <input
      id={id}
      type={type}
      value={value ?? ''}
      onChange={onChange}
      aria-label={ariaLabel}
    />
  ),
  Select: ({
    value,
    onChange,
    options,
    id,
    'aria-label': ariaLabel,
  }: {
    value?: string;
    onChange?: (e: React.ChangeEvent<HTMLSelectElement>) => void;
    options?: Array<{ value: string; label: string }>;
    id?: string;
    'aria-label'?: string;
  }) => (
    <select
      id={id}
      value={value ?? ''}
      onChange={onChange}
      aria-label={ariaLabel}
    >
      <option value='' />
      {(options ?? []).map((o) => (
        <option
          key={o.value}
          value={o.value}
        >
          {o.label}
        </option>
      ))}
    </select>
  ),
  Pagination: () => <div data-testid='pagination' />,
  StatTile: ({ label, value }: { label?: string; value?: React.ReactNode }) => (
    <div data-testid={`stat-${label}`}>{String(value)}</div>
  ),
  ToastContainer: () => <div data-testid='toasts' />,
  Tag: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
  FileUpload: () => <div />,
}));

const listMock = vi.fn();
const createMock = vi.fn();
const updateMock = vi.fn();
const deleteMock = vi.fn();
const approveMock = vi.fn();
const cancelMock = vi.fn();

vi.mock('@/api/erp', () => ({
  erpApi: {
    purchaseOrders: {
      list: (...args: unknown[]) => listMock(...args),
      create: (...args: unknown[]) => createMock(...args),
      update: (...args: unknown[]) => updateMock(...args),
      delete: (...args: unknown[]) => deleteMock(...args),
      approve: (...args: unknown[]) => approveMock(...args),
      cancel: (...args: unknown[]) => cancelMock(...args),
    },
    suppliers: { list: vi.fn() },
    materials: { list: vi.fn() },
  },
}));

const apiOrder = {
  id: 'po-1',
  order_no: 'PO-20261218-abcd',
  supplier_id: 'sup-1',
  supplier_name: '供应商甲',
  order_date: '2026-12-01T00:00:00Z',
  delivery_date: '2026-12-20T00:00:00Z',
  total_amount: 10000,
  tax_amount: 1300,
  discount_amount: 0,
  payable_amount: 11300,
  status: 'pending',
  remark: '加急',
  created_at: '2026-12-01T09:30:00Z',
  updated_at: '2026-12-01T09:30:00Z',
};

const renderPage = () => {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <PurchaseOrderPage />
    </QueryClientProvider>
  );
};

describe('PurchaseOrderPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listMock.mockImplementation(async (params?: { status?: string }) => ({
      success: true,
      data: {
        orders: params?.status && params.status !== 'pending' ? [] : [apiOrder],
        total: params?.status === 'approved' ? 4 : params?.status === 'cancelled' ? 2 : 1,
        page: 1,
        page_size: 10,
      },
    }));
    vi.mocked(erpApi.suppliers.list).mockResolvedValue({
      success: true,
      data: {
        suppliers: [{ id: 'sup-1', code: 'SUP001', name: '供应商甲' }],
        total: 1,
        page: 1,
        page_size: 200,
      },
    } as never);
    vi.mocked(erpApi.materials.list).mockResolvedValue({
      success: true,
      data: {
        items: [{ id: 'mat-1', code: 'M001', name: '钢板' }],
        total: 1,
        page: 1,
        page_size: 200,
      },
    } as never);
    createMock.mockResolvedValue({ success: true, data: apiOrder });
    updateMock.mockResolvedValue({ success: true, data: apiOrder });
    deleteMock.mockResolvedValue({ success: true, data: 'ok' });
    approveMock.mockResolvedValue({ success: true, data: apiOrder });
    cancelMock.mockResolvedValue({ success: true, data: apiOrder });
  });

  it('列表使用后端真实字段，值域只有 pending/approved/cancelled', async () => {
    renderPage();

    await waitFor(() => {
      const props = mockListPage.mock.calls.at(-1)?.[0];
      expect(props?.data).toHaveLength(1);
    });

    const props = mockListPage.mock.calls.at(-1)?.[0];
    const row = (props.data as Record<string, unknown>[])[0];
    expect(row).toMatchObject({
      id: 'po-1',
      order_no: 'PO-20261218-abcd',
      supplier_name: '供应商甲',
      payable_amount: 11300,
      status: 'pending',
    });
    // 前端不再伪造 priority / department / items_count / supplier_code
    expect(row).not.toHaveProperty('priority');
    expect(row).not.toHaveProperty('items_count');

    const tabProps = mockTabs.mock.calls.at(-1)?.[0];
    expect((tabProps.tabs as { id: string }[]).map((x) => x.id)).toEqual([
      'all',
      'pending',
      'approved',
      'cancelled',
    ]);
  });

  it('列表请求把状态/检索/分页下推后端', async () => {
    renderPage();

    await waitFor(() => expect(listMock).toHaveBeenCalled());
    expect(listMock).toHaveBeenCalledWith({
      page: 1,
      pageSize: 10,
      search: undefined,
      status: undefined,
    });
  });

  it('新建采购订单提交真实契约（supplier_id + items）', async () => {
    renderPage();

    fireEvent.click(screen.getByText('erp.purchase_order.button.create'));
    expect(await screen.findByTestId('modal')).toBeTruthy();

    fireEvent.change(document.getElementById('po-supplier')!, { target: { value: 'sup-1' } });
    fireEvent.click(screen.getByText('erp.purchase_order.form.add_line'));

    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_material'), {
      target: { value: 'mat-1' },
    });
    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_quantity'), {
      target: { value: '3' },
    });
    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_unit_price'), {
      target: { value: '100' },
    });

    fireEvent.click(screen.getByText('erp.purchase_order.modal.create'));

    await waitFor(() => expect(createMock).toHaveBeenCalled());
    const payload = createMock.mock.calls[0][0] as Record<string, unknown>;
    expect(payload.supplier_id).toBe('sup-1');
    expect(typeof payload.order_date).toBe('string');
    expect(payload.items).toEqual([
      { material_id: 'mat-1', material_name: '钢板', quantity: 3, unit_price: 100, amount: 300 },
    ]);
    // 后端不接收这些字段，前端不得提交
    expect(payload).not.toHaveProperty('order_number');
    expect(payload).not.toHaveProperty('currency');
    expect(payload).not.toHaveProperty('status');
  });

  it('审批动作走专用端点 approve(id)，不是本地 toast', async () => {
    renderPage();

    await waitFor(() => {
      const props = mockListPage.mock.calls.at(-1)?.[0];
      expect((props?.columns as { key: string }[]).some((c) => c.key === 'actions')).toBe(true);
    });

    const props = mockListPage.mock.calls.at(-1)?.[0];
    const tableProps = props.tableProps as { onRowClick: (row: typeof apiOrder) => void };
    tableProps.onRowClick(apiOrder);

    expect(await screen.findByTestId('drawer')).toBeTruthy();
    fireEvent.click(screen.getByText('erp.purchase_order.action.approve'));

    await waitFor(() => expect(approveMock).toHaveBeenCalledWith('po-1'));
  });

  it('后端 success:false 时创建视为失败（弹窗不关闭）', async () => {
    createMock.mockResolvedValue({ success: false, message: '供应商不存在' });
    renderPage();

    fireEvent.click(screen.getByText('erp.purchase_order.button.create'));
    await screen.findByTestId('modal');

    fireEvent.change(document.getElementById('po-supplier')!, { target: { value: 'sup-1' } });
    fireEvent.click(screen.getByText('erp.purchase_order.form.add_line'));
    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_material'), {
      target: { value: 'mat-1' },
    });
    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_quantity'), {
      target: { value: '1' },
    });
    fireEvent.change(screen.getByLabelText('erp.purchase_order.form.item_unit_price'), {
      target: { value: '10' },
    });
    fireEvent.click(screen.getByText('erp.purchase_order.modal.create'));

    await waitFor(() => expect(createMock).toHaveBeenCalled());
    expect(screen.getByTestId('modal')).toBeTruthy();
  });
});
