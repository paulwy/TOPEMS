import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

import ErpSalesOrderRedesignPage from '@/components/erp/ErpSalesOrderRedesignPage';

const listMock = vi.fn();
const statsMock = vi.fn();
const deleteMock = vi.fn();

const sampleOrder = {
  id: 'so-1',
  order_no: 'SO-2026-001',
  customer_id: 'cust-1',
  customer_name: '示例客户',
  order_date: '2026-12-01T00:00:00Z',
  delivery_date: '2026-12-20T00:00:00Z',
  total_amount: 12800,
  tax_amount: 0,
  discount_amount: 0,
  payable_amount: 12800,
  status: 'approved',
  remark: '测试订单',
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-01T00:00:00Z',
};

vi.mock('@/components/templates', () => {
  const ListPage = (props: any) => (
    <div data-testid='list-page'>
      <span data-testid='title'>{props.header?.title}</span>
      <div data-testid='toolbar'>{props.toolbar}</div>
      <div data-testid='rows'>
        {(props.data ?? []).map((row: any) => (
          <div
            key={row.id}
            data-testid={`row-${row.id}`}
          >
            {(props.columns ?? []).map((col: any) => (
              <span key={col.key}>
                {typeof col.render === 'function' ? col.render(row) : String(row[col.key] ?? '')}
              </span>
            ))}
          </div>
        ))}
      </div>
      <div data-testid='children'>{props.children}</div>
      <div data-testid='empty'>{props.emptyTitle}</div>
    </div>
  );
  return { ListPageTemplate: ListPage, StatsPageTemplate: () => <div /> };
});

vi.mock('@/api/erp/core/salesOrder', () => ({
  salesOrderApi: {
    list: (...args: unknown[]) => listMock(...args),
    stats: () => statsMock(),
    delete: (id: string) => deleteMock(id),
    create: vi.fn(),
    update: vi.fn(),
    approve: vi.fn(),
    ship: vi.fn(),
    complete: vi.fn(),
    cancel: vi.fn(),
  },
}));

vi.mock('@/api/erp/core/customer', () => ({
  customerApi: { list: vi.fn().mockResolvedValue({ success: true, data: { customers: [] } }) },
}));

vi.mock('@tanstack/react-query', async () => {
  const actual =
    await vi.importActual<typeof import('@tanstack/react-query')>('@tanstack/react-query');
  return {
    ...actual,
    useQuery: (options: any) => {
      const key: unknown[] = options.queryKey ?? [];
      if (key.includes('stats')) {
        return {
          data: {
            total: 3,
            by_status: [
              { status: 'pending', count: 1 },
              { status: 'approved', count: 1 },
              { status: 'shipped', count: 1 },
              { status: 'completed', count: 0 },
            ],
            by_customer: [],
            pending_total_amount: 0,
            shipped_total_amount: 0,
            completed_total_amount: 0,
          },
          isLoading: false,
          refetch: vi.fn(),
        };
      }
      if (key.includes('sales-order-options')) {
        return { data: [], isLoading: false, refetch: vi.fn() };
      }
      return {
        data: { orders: [sampleOrder], total: 1 },
        isLoading: false,
        error: null,
        refetch: vi.fn(),
      };
    },
    // 模拟 react-query 语义：成功走 onSuccess、失败走 onError（不产生未处理拒绝）
    useMutation: (options: any) => {
      const run = async (vars: unknown) => {
        try {
          const data = await options.mutationFn(vars);
          options.onSuccess?.(data, vars);
          return data;
        } catch (e) {
          options.onError?.(e, vars);
          throw e;
        }
      };
      return {
        mutate: (vars: unknown) => {
          void run(vars).catch(() => undefined);
        },
        mutateAsync: run,
        isPending: false,
      };
    },
    useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  };
});

vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

describe('ErpSalesOrderRedesignPage', () => {
  beforeEach(() => {
    listMock.mockReset();
    statsMock.mockReset();
    deleteMock.mockReset();
    listMock.mockResolvedValue({
      success: true,
      data: { orders: [sampleOrder], total: 1, page: 1, page_size: 10 },
    });
    statsMock.mockResolvedValue({ success: true, data: { total: 3, by_status: [] } });
    deleteMock.mockResolvedValue({ success: true, data: 'ok' });
  });

  it('列表使用后端真实字段（order_no/customer_name/status）', () => {
    render(
      <MemoryRouter>
        <ErpSalesOrderRedesignPage />
      </MemoryRouter>
    );

    expect(screen.getByText('SO-2026-001')).toBeTruthy();
    expect(screen.getByText('示例客户')).toBeTruthy();
    // 状态标签走后端白名单值域（approved → 已审批），不再出现虚构的 confirmed/delivered
    expect(screen.getByText('erp.erp_sales_order_redesign.status.approved')).toBeTruthy();
    expect(screen.queryByText('erp.erp_sales_order_redesign.status.confirmed')).toBeNull();
  });

  it('删除走真实 API', async () => {
    render(
      <MemoryRouter>
        <ErpSalesOrderRedesignPage />
      </MemoryRouter>
    );

    fireEvent.click(screen.getAllByText('erp.erp_sales_order_redesign.action.delete')[0]);
    fireEvent.click(screen.getByText('erp.erp_sales_order_redesign.delete.confirm'));

    await waitFor(() => {
      expect(deleteMock).toHaveBeenCalledWith('so-1');
    });
  });

  it('后端 success:false 时视为失败（不当作删除成功）', async () => {
    deleteMock.mockResolvedValue({ success: false, message: '销售订单不存在' });
    render(
      <MemoryRouter>
        <ErpSalesOrderRedesignPage />
      </MemoryRouter>
    );

    fireEvent.click(screen.getAllByText('erp.erp_sales_order_redesign.action.delete')[0]);
    fireEvent.click(screen.getByText('erp.erp_sales_order_redesign.delete.confirm'));

    await waitFor(() => {
      expect(deleteMock).toHaveBeenCalled();
    });
    expect(screen.getByText('销售订单不存在')).toBeTruthy();
  });
});
