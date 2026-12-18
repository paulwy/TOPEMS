import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import WmsStocktakePage from '../wms/WmsStocktakePage';
import { stockTakeApi } from '@/api/wms/stocktake';
import { warehouseApi } from '@/api/wms/warehouse';

// 第208批：盘点页按后端真实契约渲染与提交。
// 后端 `list_stock_takes` 返回 { stock_takes, total, page, page_size }，
// 状态值域 planned/in_progress/completed/cancelled，创建必填 stock_take_number + warehouse_id。
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'zh-CN' } }),
}));

vi.mock('@/utils/i18n', () => ({
  localizedName: (zh: string) => zh,
}));

const mockListPage = vi.hoisted(() => vi.fn());
const mockInvalidate = vi.hoisted(() => vi.fn());

vi.mock('@/components/ui', () => {
  const StatTileMock = (p: { label: string; value: unknown }) => (
    <div data-testid='stat-tile'>
      {p.label}:{String(p.value)}
    </div>
  );
  const TabsMock = (p: {
    tabs: { id: string; label: string; badge?: number }[];
    activeTab: string;
    onChange: (id: string) => void;
  }) => (
    <div>
      {p.tabs.map((tab) => (
        <button
          key={tab.id}
          data-active={p.activeTab === tab.id}
          onClick={() => p.onChange(tab.id)}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
  const ListPageTemplateMock = (p: {
    children?: React.ReactNode;
    toolbar?: React.ReactNode;
    footer?: React.ReactNode;
  }) => {
    mockListPage(p);
    return (
      <div data-testid='list-page-template'>
        {p.toolbar}
        {p.children}
        {p.footer}
      </div>
    );
  };
  const ModalMock = (p: {
    open?: boolean;
    children?: React.ReactNode;
    footer?: React.ReactNode;
  }) =>
    p.open ? (
      <div data-testid='modal'>
        {p.children}
        {p.footer}
      </div>
    ) : null;
  const DrawerMock = (p: { open?: boolean; children?: React.ReactNode }) =>
    p.open ? <div data-testid='drawer'>{p.children}</div> : null;
  const InputMock = (p: {
    id?: string;
    value?: string;
    onChange?: (e: { target: { value: string } }) => void;
    placeholder?: string;
  }) => (
    <input
      data-testid={p.id ? `input-${p.id}` : 'search-input'}
      value={p.value}
      placeholder={p.placeholder}
      onChange={p.onChange as () => void}
    />
  );
  const SelectMock = (p: {
    id?: string;
    value?: string;
    onChange?: (e: { target: { value: string } }) => void;
    options?: { value: string; label: string }[];
    placeholder?: string;
  }) => (
    <select
      data-testid={p.id ? `select-${p.id}` : 'warehouse-filter'}
      value={p.value}
      onChange={p.onChange as () => void}
    >
      {p.placeholder ? <option value=''>{p.placeholder}</option> : null}
      {(p.options ?? []).map((o) => (
        <option
          key={o.value}
          value={o.value}
        >
          {o.label}
        </option>
      ))}
    </select>
  );
  const ButtonMock = (p: { children?: React.ReactNode; onClick?: () => void }) => (
    <button onClick={p.onClick}>{p.children}</button>
  );
  const BadgeMock = (p: { children?: React.ReactNode }) => <span>{p.children}</span>;
  const CardMock = (p: { children?: React.ReactNode; title?: React.ReactNode }) => (
    <div>
      {p.title}
      {p.children}
    </div>
  );
  const PaginationMock = () => <div data-testid='pagination' />;
  const ToastContainerMock = (p: { toasts?: { id: string; message: string }[] }) => (
    <div data-testid='toast-container'>
      {(p.toasts ?? []).map((x) => (
        <div key={x.id}>{x.message}</div>
      ))}
    </div>
  );
  return {
    Badge: BadgeMock,
    Button: ButtonMock,
    Card: CardMock,
    Drawer: DrawerMock,
    Input: InputMock,
    ListPageTemplate: ListPageTemplateMock,
    Modal: ModalMock,
    Pagination: PaginationMock,
    Select: SelectMock,
    StatTile: StatTileMock,
    Tabs: TabsMock,
    ToastContainer: ToastContainerMock,
  };
});

vi.mock('@/module-configs/wms/config', () => ({ WMS_PATHS: { root: '/wms' } }));

const mockRows = vi.hoisted(() => [
  {
    id: 'st-1',
    stock_take_number: 'ST-20261219-0900',
    warehouse_id: 'wh-1',
    warehouse_name: '原料仓',
    location_code: 'A-01',
    status: 'planned',
    total_items: 100,
    counted_items: 0,
    discrepancy_items: 0,
    planned_date: '2026-12-19T01:00:00Z',
    created_at: '2026-12-19T00:00:00Z',
  },
  {
    id: 'st-2',
    stock_take_number: 'ST-20261218-0900',
    warehouse_id: 'wh-2',
    warehouse_name: '成品仓',
    location_code: 'B-02',
    status: 'completed',
    total_items: 50,
    counted_items: 50,
    discrepancy_items: 3,
    actual_date: '2026-12-18T09:00:00Z',
    created_at: '2026-12-18T00:00:00Z',
  },
]);

vi.mock('@/api/wms/stocktake', () => ({
  stockTakeApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      data: { stock_takes: mockRows, total: 2, page: 1, page_size: 20 },
    }),
    create: vi.fn().mockResolvedValue({ success: true }),
    update: vi.fn().mockResolvedValue({ success: true }),
    delete: vi.fn().mockResolvedValue({ success: true }),
    start: vi.fn().mockResolvedValue({ success: true }),
    complete: vi.fn().mockResolvedValue({ success: true }),
    cancel: vi.fn().mockResolvedValue({ success: true }),
    adjust: vi.fn().mockResolvedValue({ success: true }),
    count: vi.fn().mockResolvedValue({ success: true, data: { message: '盘点计数完成' } }),
    listItems: vi.fn().mockResolvedValue({
      success: true,
      data: { items: [], total: 0, completed_count: 0, discrepancy_count: 0 },
    }),
  },
}));

vi.mock('@/api/wms/warehouse', () => ({
  warehouseApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      data: { items: [{ id: 'wh-1', code: 'WH01', name: '原料仓' }], total: 1 },
    }),
  },
}));

const statics = {
  list: { data: { rows: mockRows, total: 2 }, isLoading: false, error: null, refetch: vi.fn() },
  stats: {
    data: { all: 2, planned: 1, inProgress: 0, completed: 1 },
    isLoading: false,
    error: null,
    refetch: vi.fn(),
  },
  warehouses: {
    data: [{ id: 'wh-1', code: 'WH01', name: '原料仓' }],
    isLoading: false,
    error: null,
  },
  items: { data: { items: [], total: 0 }, isLoading: false, error: null, refetch: vi.fn() },
};

vi.mock('@tanstack/react-query', () => ({
  useQuery: (opts: {
    queryKey: unknown[];
    queryFn?: () => Promise<unknown>;
    enabled?: boolean;
  }) => {
    const kind = String(opts.queryKey[2]);
    if (opts.queryFn && kind !== 'items') {
      // 真实执行 queryFn，用于断言下推参数
      void opts.queryFn().catch(() => {});
    }
    if (kind === 'list') return statics.list;
    if (kind === 'stats') return statics.stats;
    if (kind === 'warehouses') return statics.warehouses;
    return statics.items;
  },
  useMutation: (opts: {
    mutationFn: (arg: unknown) => Promise<unknown>;
    onSuccess?: (r: unknown, vars: unknown) => void;
    onError?: (e: unknown) => void;
  }) => ({
    mutate: (arg: unknown) => {
      opts
        .mutationFn(arg)
        .then((r) => opts.onSuccess?.(r, arg))
        .catch((e) => opts.onError?.(e));
    },
    isPending: false,
  }),
  useQueryClient: () => ({ invalidateQueries: mockInvalidate }),
}));

const lastProps = () => mockListPage.mock.calls.at(-1)[0];
const columnOf = (key: string) => lastProps().columns.find((c: { key: string }) => c.key === key);

describe('WmsStocktakePage（第208批：真实契约 + 状态动作闭环）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockListPage.mockClear();
    mockInvalidate.mockClear();
    statics.items.data = { items: [], total: 0 };
  });

  const runningRow = {
    ...mockRows[0],
    id: 'st-9',
    status: 'in_progress',
    total_items: 2,
  };
  const runningItems = {
    items: [
      {
        id: 'item-1',
        stock_take_id: 'st-9',
        material_code: 'MAT-01',
        material_name: '螺母',
        system_quantity: 10,
        counted_quantity: null,
        unit: '个',
        status: 'pending',
      },
      {
        id: 'item-2',
        stock_take_id: 'st-9',
        material_code: 'MAT-02',
        material_name: '垫片',
        system_quantity: 5,
        counted_quantity: 5,
        unit: '个',
        status: 'completed',
      },
    ],
    total: 2,
    completed_count: 1,
    discrepancy_count: 0,
  };

  const openDetail = async (row: Record<string, unknown>) => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');
    const actions = render(<>{columnOf('actions').render(row as never)}</>);
    fireEvent.click(within(actions.container).getByText('wms.stocktake_page.action_detail'));
    return screen.findByTestId('drawer');
  };

  it('列表按后端 stock_takes 形状渲染（单号/仓库/项数/状态）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = lastProps();
    expect(props.data).toHaveLength(2);
    expect(props.rowKey).toBe('id');

    const noCol = columnOf('stock_take_number');
    const { getByText } = render(<>{noCol.render(mockRows[0])}</>);
    expect(getByText('ST-20261219-0900')).toBeInTheDocument();

    const whCol = columnOf('warehouse_name');
    expect(whCol.render(mockRows[0])).toBe('原料仓');

    const statusCol = columnOf('status');
    expect(statusCol.render({ status: 'completed' })).not.toBeNull();
    expect(statusCol.render({ status: 'cancelled' })).not.toBeNull();
  });

  it('列表参数下推到服务端（page/page_size），切 tab 后带 status', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    await waitFor(() => {
      expect(stockTakeApi.list).toHaveBeenCalledWith(
        expect.objectContaining({ page: 1, page_size: 20 })
      );
    });

    fireEvent.click(screen.getByText('wms.stocktake_page.status_completed'));
    await waitFor(() => {
      expect(stockTakeApi.list).toHaveBeenCalledWith(
        expect.objectContaining({ page: 1, page_size: 20, status: 'completed' })
      );
    });
  });

  it('统计走服务端 COUNT（4 次 page_size=1 的 list）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    await waitFor(() => {
      const statsCalls = vi
        .mocked(stockTakeApi.list)
        .mock.calls.filter((c) => (c[0] as { page_size?: number })?.page_size === 1);
      // 断言「四个统计桶各自打到服务端」而非渲染次数：重渲染会重复触发 queryFn。
      const buckets = new Set(statsCalls.map((c) => JSON.stringify(c[0])));
      expect(buckets.size).toBe(4);
    });
  });

  it('新建提交真实字段（stock_take_number + warehouse_id），不再送 order_no/status', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    fireEvent.click(screen.getByText('wms.stocktake_page.action_new'));
    fireEvent.change(screen.getByTestId('select-stocktake-warehouse'), {
      target: { value: 'wh-1' },
    });
    fireEvent.click(screen.getByText('wms.stocktake_page.button_create'));

    await waitFor(() => {
      expect(stockTakeApi.create).toHaveBeenCalledTimes(1);
    });
    const body = vi.mocked(stockTakeApi.create).mock.calls[0][0];
    expect(body.warehouse_id).toBe('wh-1');
    expect(body.stock_take_number).toMatch(/^ST-\d{8}-\d{4}$/);
    expect(body).not.toHaveProperty('order_no');
    expect(body).not.toHaveProperty('status');
    expect(mockInvalidate).toHaveBeenCalled();
  });

  it('开始盘点调用 POST /start 并刷新', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const actions = render(<>{columnOf('actions').render(mockRows[0])}</>);
    fireEvent.click(actions.getByText('wms.stocktake_page.action_start'));
    fireEvent.click(screen.getByText('wms.stocktake_page.confirm'));

    await waitFor(() => {
      expect(stockTakeApi.start).toHaveBeenCalledWith('st-1');
      expect(mockInvalidate).toHaveBeenCalled();
    });
    await waitFor(() => {
      expect(screen.getByText('wms.stocktake_page.toast_start_success')).toBeInTheDocument();
    });
  });

  it('业务失败（success:false）不刷新、不报成功', async () => {
    vi.mocked(stockTakeApi.start).mockResolvedValueOnce({
      success: false,
      message: '盘点单当前状态不允许开始',
    } as never);

    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const actions = render(<>{columnOf('actions').render(mockRows[0])}</>);
    fireEvent.click(actions.getByText('wms.stocktake_page.action_start'));
    fireEvent.click(screen.getByText('wms.stocktake_page.confirm'));

    await waitFor(() => {
      expect(screen.getByTestId('toast-container').textContent).toContain(
        'wms.stocktake_page.toast_action_error'
      );
    });
    expect(mockInvalidate).not.toHaveBeenCalled();
  });

  it('删除仅对 planned/cancelled 可见，确认后调用 DELETE', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const plannedActions = render(<>{columnOf('actions').render(mockRows[0])}</>);
    fireEvent.click(within(plannedActions.container).getByText('wms.stocktake_page.action_delete'));
    fireEvent.click(screen.getByText('wms.stocktake_page.button_confirm_delete'));

    await waitFor(() => {
      expect(stockTakeApi.delete).toHaveBeenCalledWith('st-1');
    });

    const completedActions = render(<>{columnOf('actions').render(mockRows[1])}</>);
    expect(
      within(completedActions.container).queryByText('wms.stocktake_page.action_delete')
    ).toBeNull();
  });

  it('进行中盘点可录入实盘数量，只提交改动行并刷新', async () => {
    statics.items.data = runningItems;
    const drawer = await openDetail(runningRow);

    const input = within(drawer).getByTestId('input-count-item-1');
    fireEvent.change(input, { target: { value: '8' } });
    fireEvent.click(within(drawer).getByText('wms.stocktake_page.count_save'));

    await waitFor(() => {
      expect(stockTakeApi.count).toHaveBeenCalledWith('st-9', [
        { item_id: 'item-1', counted_quantity: 8 },
      ]);
      expect(mockInvalidate).toHaveBeenCalled();
    });
    await waitFor(() => {
      expect(screen.getByTestId('toast-container').textContent).toContain(
        'wms.stocktake_page.count_saved'
      );
    });
  });

  it('计划中盘点不渲染实盘输入，提示先开始盘点', async () => {
    statics.items.data = runningItems;
    const drawer = await openDetail(mockRows[0]);

    expect(within(drawer).queryByTestId('input-count-item-1')).toBeNull();
    expect(within(drawer).getByText('wms.stocktake_page.count_hint_planned')).toBeInTheDocument();
    expect(stockTakeApi.count).not.toHaveBeenCalled();
  });

  it('录入业务失败不报成功、不刷新', async () => {
    statics.items.data = runningItems;
    vi.mocked(stockTakeApi.count).mockResolvedValueOnce({
      success: false,
      message: '盘点单当前状态为 completed，只有进行中的盘点单可以录入实盘数量',
    } as never);
    const drawer = await openDetail(runningRow);

    fireEvent.change(within(drawer).getByTestId('input-count-item-1'), {
      target: { value: '3' },
    });
    fireEvent.click(within(drawer).getByText('wms.stocktake_page.count_save'));

    await waitFor(() => {
      expect(screen.getByTestId('toast-container').textContent).toContain(
        'wms.stocktake_page.toast_action_error'
      );
    });
    expect(mockInvalidate).not.toHaveBeenCalled();
  });

  it('仓库下拉来自真实仓库接口', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    expect(warehouseApi.list).toHaveBeenCalled();
    const filter = screen.getByTestId('warehouse-filter');
    expect(filter.textContent).toContain('WH01 · 原料仓');
  });
});
