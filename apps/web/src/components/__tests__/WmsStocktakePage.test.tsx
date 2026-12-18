import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, act, waitFor } from '@testing-library/react';
import WmsStocktakePage, { mapStockTake } from '../wms/WmsStocktakePage';
import { stockTakeApi } from '@/api/wms/stocktake';

// WmsStocktakePage：redesign 组件库形态（38 hooks）——useQuery（服务端分页，读取
// 后端真实契约 { stock_takes, total, page, page_size }）+ 3 mutations（delete 调
// DELETE /stock-takes/{id}；create/update 调 stockTakeApi）
// + ListPageTemplate（header/toolbar/footer 4 StatTile）+ Tabs + Modal（新建/编辑、删除确认）+ Drawer
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'zh-CN' },
  }),
}));

vi.mock('@/utils/i18n', () => ({
  localizedName: (zh: string, _en?: string) => zh,
}));

const mockListPage = vi.hoisted(() => vi.fn());
const mockInvalidate = vi.hoisted(() => vi.fn());

// redesign 组件库：ListPageTemplate 记录 props；StatTile label:value；Tabs 可点击；
// Modal open 渲染 children+footer；Drawer open 渲染；ToastContainer 渲染 toasts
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
          {typeof tab.badge === 'number' ? `(${tab.badge})` : ''}
        </button>
      ))}
    </div>
  );
  const ListPageTemplateMock = (p: { children?: React.ReactNode }) => {
    mockListPage(p);
    return <div data-testid='list-page-template'>{p.children}</div>;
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
    value?: string;
    onChange?: (e: { target: { value: string } }) => void;
    placeholder?: string;
  }) => (
    <input
      data-testid='search-input'
      value={p.value}
      placeholder={p.placeholder}
      onChange={p.onChange as () => void}
    />
  );
  const SelectMock = (p: {
    value?: string;
    onChange?: (e: { target: { value: string } }) => void;
    options?: { value: string; label: string }[];
  }) => (
    <select
      data-testid='level-select'
      value={p.value}
      onChange={p.onChange as () => void}
    >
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
  const TagMock = (p: { children?: React.ReactNode }) => <span>{p.children}</span>;
  const CardMock = (p: { children?: React.ReactNode }) => <div>{p.children}</div>;
  const PaginationMock = (p: { current?: number; total?: number }) => (
    <div data-testid='pagination'>
      pagination {p.current}/{p.total}
    </div>
  );
  const ToastContainerMock = (p: { toasts?: { id: string; message: string }[] }) => (
    <div data-testid='toast-container'>
      {(p.toasts ?? []).map((t) => (
        <div key={t.id}>{t.message}</div>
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
    Tag: TagMock,
    ToastContainer: ToastContainerMock,
  };
});

vi.mock('@/module-configs/wms/config', () => ({
  WMS_PATHS: { root: '/wms' },
}));

// 页面行形态（由 mapStockTake 从后端响应派生，见下方映射用例）
const mockOrders = vi.hoisted(() => [
  {
    id: 'st-1',
    order_no: 'PD20261001',
    title: '原料仓',
    warehouse: '原料仓',
    type: 'full',
    status: 'in_progress',
    total_items: 100,
    counted_items: 80,
    discrepancy_items: 2,
    creator: 'A 区',
    start_date: '2026-10-01',
    created_at: '2026-10-01T08:00:00Z',
    remark: '月度全盘',
  },
  {
    id: 'st-2',
    order_no: 'PD20261002',
    title: '成品仓',
    warehouse: '成品仓',
    type: 'cycle',
    status: 'completed',
    total_items: 100,
    counted_items: 100,
    discrepancy_items: 0,
    creator: 'B 区',
    start_date: '2026-10-06',
    created_at: '2026-10-05T08:00:00Z',
    remark: '',
  },
]);

vi.mock('@/api/wms/stocktake', () => ({
  stockTakeApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      data: { stock_takes: mockOrders, total: 2, page: 1, page_size: 10 },
    }),
    create: vi.fn().mockResolvedValue({ success: true }),
    update: vi.fn().mockResolvedValue({ success: true }),
    delete: vi.fn().mockResolvedValue({ success: true }),
  },
}));

vi.mock('@/api/wms/warehouse', () => ({
  warehouseApi: {
    list: vi
      .fn()
      .mockResolvedValue({ success: true, data: { items: [{ id: 'w-1', name: '原料仓' }] } }),
  },
}));

// 全 mock react-query：useQuery 按 queryKey 分辨「仓库下拉」与「盘点单列表」；
// useMutation 执行 mutationFn+onSuccess
vi.mock('@tanstack/react-query', () => ({
  useQuery: (opts: { queryKey?: unknown[] }) => {
    const key = (opts.queryKey ?? []).join(',');
    if (key.includes('warehouses')) {
      return {
        data: [{ id: 'w-1', name: '原料仓' }],
        isLoading: false,
        error: null,
        refetch: vi.fn(),
      };
    }
    return {
      data: { orders: mockOrders, total: 2 },
      isLoading: false,
      error: null,
      refetch: vi.fn(),
    };
  },
  useMutation: (opts: {
    mutationFn: (arg: unknown) => Promise<unknown>;
    onSuccess?: (r: unknown) => void;
  }) => ({
    mutate: (arg: unknown) => {
      opts
        .mutationFn(arg)
        .then((r) => opts.onSuccess?.(r))
        .catch(() => {});
    },
    isPending: false,
  }),
  useQueryClient: () => ({ invalidateQueries: mockInvalidate }),
}));

describe('WmsStocktakePage（redesign 形态：ListPageTemplate + 4 StatTile + Tabs + 删除/新建闭环）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockListPage.mockClear();
    mockInvalidate.mockClear();
  });

  it('渲染 ListPageTemplate（header 3 层 breadcrumbs + data 2 行 + rowKey id）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    expect(props.header.title).toBe('wms.stocktake_page.title');
    expect(props.header.breadcrumbs).toHaveLength(3);
    expect(props.header.breadcrumbs[0].href).toBe('/dashboard');
    expect(props.data).toHaveLength(2);
    expect(props.rowKey).toBe('id');
    expect(props.loading).toBe(false);
  });

  it('mapStockTake 读后端真实键，缺字段不编造', () => {
    const row = mapStockTake({
      id: 'st-9',
      stock_take_number: 'PD20261009',
      stock_take_type: 'cycle',
      status: 'completed',
      warehouse_id: 'w-9',
      warehouse_name: '成品仓',
      total_items: 10,
      counted_items: 9,
      discrepancy_items: 1,
      planned_date: '2026-10-01',
      actual_date: '2026-10-02',
      created_at: '2026-10-01T08:00:00Z',
    } as Parameters<typeof mapStockTake>[0]);
    expect(row.order_no).toBe('PD20261009');
    expect(row.warehouse).toBe('成品仓');
    expect(row.type).toBe('cycle');
    expect(row.start_date).toBe('2026-10-02');

    // 后端未返回的字段不生成「ST2026…」假单号、也不用 now 顶 created_at
    const bare = mapStockTake({ id: 'st-x', status: 'draft' } as Parameters<
      typeof mapStockTake
    >[0]);
    expect(bare.order_no).toBe('-');
    expect(bare.created_at).toBe('');
  });

  it('footer 4 个 StatTile（total/in_progress/completed/discrepancy）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const { getByText } = render(<>{props.footer}</>);
    expect(getByText('wms.stocktake_page.stat_total:2')).toBeInTheDocument();
    expect(getByText('wms.stocktake_page.status_in_progress:1')).toBeInTheDocument();
    expect(getByText('wms.stocktake_page.status_completed:1')).toBeInTheDocument();
    expect(getByText('wms.stocktake_page.stat_discrepancy:2')).toBeInTheDocument();
  });

  it('列渲染（order_no/title/warehouse/type/status/actions）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    expect(props.columns.length).toBeGreaterThan(5);
    const orderNoCol = props.columns.find((c: { key: string }) => c.key === 'order_no');
    expect(orderNoCol.render({ order_no: 'PD20261001' })).not.toBeNull();
    const warehouseCol = props.columns.find((c: { key: string }) => c.key === 'warehouse');
    expect(warehouseCol.render({ warehouse: '原料仓' })).not.toBeNull();
    const statusCol = props.columns.find((c: { key: string }) => c.key === 'status');
    expect(statusCol.render({ status: 'completed' })).not.toBeNull();
    const actionCol = props.columns.find((c: { key: string }) => c.key === 'actions');
    // draft 行：详情 / 开始 / 编辑 / 删除
    const draftActions = actionCol.render({ id: 'st-1', status: 'draft' }).props.children;
    expect(draftActions.filter(Boolean)).toHaveLength(4);
    // completed 行：无「开始盘点」
    const doneActions = actionCol.render({ id: 'st-2', status: 'completed' }).props.children;
    expect(doneActions.filter(Boolean)).toHaveLength(3);
  });

  it('Tabs 渲染（all/draft/in_progress/completed + badges）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    expect(screen.getByText(/wms.stocktake_page.tab_all/)).toBeInTheDocument();
    expect(screen.getByText(/wms.stocktake_page.status_draft/)).toBeInTheDocument();
    expect(screen.getByText('wms.stocktake_page.status_in_progress(1)')).toBeInTheDocument();
    expect(screen.getByText('wms.stocktake_page.status_completed(1)')).toBeInTheDocument();
  });

  it('toolbar 渲染（refresh/new 按钮 + 真实仓库筛选）', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const { getByText } = render(<>{props.toolbar}</>);
    expect(getByText('wms.stocktake_page.action_refresh')).toBeInTheDocument();
    expect(getByText('wms.stocktake_page.action_new')).toBeInTheDocument();
  });

  it('删除确认闭环：确认后调用 DELETE /stock-takes/{id} + invalidate + toast', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const actionCol = props.columns.find((c: { key: string }) => c.key === 'actions');
    const actions = actionCol.render({ id: 'st-1', status: 'draft' });
    // 删除按钮（详情/开始/编辑/删除——delete 为第 4 个）
    const deleteBtn = actions.props.children.filter(Boolean)[3];
    act(() => deleteBtn.props.onClick());
    expect(screen.getAllByTestId('modal').length).toBeGreaterThan(0);
    fireEvent.click(screen.getByText('wms.stocktake_page.button_confirm_delete'));
    await waitFor(() => {
      expect(stockTakeApi.delete).toHaveBeenCalledWith('st-1');
      expect(mockInvalidate).toHaveBeenCalled();
    });
    await waitFor(() => {
      expect(screen.getByText('wms.stocktake_page.toast_delete_success')).toBeInTheDocument();
    });
  });

  it('详情 Drawer：点击 detail 渲染盘点单信息', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const actionCol = props.columns.find((c: { key: string }) => c.key === 'actions');
    const actions = actionCol.render({ id: 'st-1', status: 'in_progress' });
    act(() => actions.props.children.filter(Boolean)[0].props.onClick());
    expect(screen.getByTestId('drawer')).toBeInTheDocument();
  });

  it('新建 Modal：未选仓库时拦截并提示，选仓库后按真实请求体裁提交', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const { getByText } = render(<>{props.toolbar}</>);
    fireEvent.click(getByText('wms.stocktake_page.action_new'));
    expect(screen.getAllByTestId('modal').length).toBeGreaterThan(0);

    // 单号有默认值，仓库为空 → 拦截
    fireEvent.click(screen.getByText('wms.stocktake_page.button_create'));
    await waitFor(() => {
      expect(
        screen.getByText('wms.stocktake_page.validation_warehouse_required')
      ).toBeInTheDocument();
    });
    expect(stockTakeApi.create).not.toHaveBeenCalled();

    // 选中仓库：取「有仓库选项、且不是类型选择器」的那个 Select
    const warehouseSelect = screen
      .getAllByTestId('level-select')
      .find(
        (el) => el.querySelector('option[value="w-1"]') && !el.querySelector('option[value="full"]')
      );
    expect(warehouseSelect).toBeTruthy();
    fireEvent.change(warehouseSelect as HTMLSelectElement, { target: { value: 'w-1' } });
    fireEvent.click(screen.getByText('wms.stocktake_page.button_create'));

    await waitFor(() => {
      expect(stockTakeApi.create).toHaveBeenCalledTimes(1);
      expect(mockInvalidate).toHaveBeenCalled();
    });
    const payload = (stockTakeApi.create as unknown as { mock: { calls: unknown[][] } }).mock
      .calls[0][0] as Record<string, unknown>;
    expect(payload.stock_take_number).toMatch(/^PD\d+$/);
    expect(payload.stock_take_type).toBe('full');
    expect(payload.warehouse_id).toBe('w-1');
    expect(payload).not.toHaveProperty('order_no');
  });

  it('编辑 Modal：只提交 PUT 支持的 remarks，不改单号/仓库', async () => {
    render(<WmsStocktakePage />);
    await screen.findByTestId('list-page-template');

    const props = mockListPage.mock.calls.at(-1)[0];
    const actionCol = props.columns.find((c: { key: string }) => c.key === 'actions');
    const actions = actionCol.render({ id: 'st-1', status: 'in_progress', remark: '旧备注' });
    // in_progress 行：详情 / 编辑 / 删除 —— 编辑为第 2 个
    act(() => actions.props.children.filter(Boolean)[1].props.onClick());
    fireEvent.click(screen.getByText('wms.stocktake_page.button_save'));
    await waitFor(() => {
      expect(stockTakeApi.update).toHaveBeenCalledWith('st-1', { remarks: '旧备注' });
    });
  });
});
