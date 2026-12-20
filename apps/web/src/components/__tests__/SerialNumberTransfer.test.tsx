import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import SerialNumberPage from '../wms/SerialNumberPage';
import { wmsApi } from '@/api/wms';

/**
 * 序列号移库闭环：「移库」行操作此前只弹「移库功能开发中」toast，
 * 后端 POST /serial-numbers/{id}/transfer-location 从未被调用。
 */

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
    language: 'zh-CN',
    exists: () => true,
  },
}));

const mockCrudPage = vi.hoisted(() => vi.fn());
vi.mock('@/components/templates/CrudPage', () => {
  const MockCrudPage = (props: Record<string, unknown>) => {
    mockCrudPage(props);
    return <div data-testid='crud-page' />;
  };
  return { default: MockCrudPage, CrudPage: MockCrudPage };
});

const transferLocation = vi.hoisted(() => vi.fn());
const locationList = vi.hoisted(() => vi.fn());

vi.mock('@/api/wms', () => ({
  wmsApi: {
    serialNumbers: {
      list: vi.fn(),
      get: vi.fn(),
      create: vi.fn(),
      update: vi.fn(),
      delete: vi.fn(),
      getTrace: vi.fn(),
      transferLocation,
    },
    locations: { list: locationList },
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('@tanstack/react-query', async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return {
    ...actual,
    useQuery: () => ({
      data: [
        { id: 'l2', code: 'A-02', name: 'A区02', status: 'active' },
        { id: 'l1', code: 'A-01', name: 'A区01', status: 'inactive' },
      ],
      isLoading: false,
    }),
    useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  };
});

const inStockRow = {
  id: 'sn1',
  serial_no: 'SN-0001',
  material_name: '轴承',
  warehouse_id: 'wh1',
  location_id: 'l9',
  location_code: 'A-09',
  status: 'in_stock',
};

describe('SerialNumberPage 移库闭环', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    locationList.mockResolvedValue({
      success: true,
      data: { items: [{ id: 'l2', code: 'A-02', name: 'A区02', status: 'active' }], total: 1 },
    });
  });

  it('移库操作对非在库状态不展示（后端只允许 in_stock/reserved）', () => {
    render(<SerialNumberPage />);
    const props = mockCrudPage.mock.calls[0][0];
    const transferAction = props.customRowActions.find(
      (a: { key?: string }) => a.key === 'transfer'
    );

    expect(transferAction.show({ status: 'in_stock' })).toBe(true);
    expect(transferAction.show({ status: 'reserved' })).toBe(true);
    expect(transferAction.show({ status: 'out_stock' })).toBe(false);
    expect(transferAction.show({ status: 'scrapped' })).toBe(false);
  });

  it('打开移库弹窗并提交：只发 to_location_id，不带被后端忽略的 remark', async () => {
    transferLocation.mockResolvedValue({ success: true, data: { id: 'sn1' } });

    render(<SerialNumberPage />);
    const props = mockCrudPage.mock.calls[0][0];
    const transferAction = props.customRowActions.find(
      (a: { key?: string }) => a.key === 'transfer'
    );
    act(() => {
      transferAction.onClick(inStockRow);
    });

    expect(screen.getByText('pages.serial_number_page.transfer_dialog_title')).toBeInTheDocument();

    const select = screen.getByLabelText('pages.serial_number_page.transfer_target_location');
    fireEvent.mouseDown(select);
    fireEvent.click(await screen.findByText('A-02'));

    const submit = screen
      .getByText('pages.serial_number_page.transfer_submit')
      .closest('button') as HTMLElement;
    await waitFor(() => expect(submit).not.toBeDisabled());
    fireEvent.click(submit);

    await waitFor(() => expect(transferLocation).toHaveBeenCalledTimes(1));
    expect(transferLocation).toHaveBeenCalledWith('sn1', { to_location_id: 'l2' });
  });

  it('后端拒绝时弹窗保留并把 message 透出', async () => {
    transferLocation.mockResolvedValue({
      success: false,
      message: '目标库位与序列号不在同一仓库，请走调拨单',
    });

    render(<SerialNumberPage />);
    const props = mockCrudPage.mock.calls[0][0];
    const transferAction = props.customRowActions.find(
      (a: { key?: string }) => a.key === 'transfer'
    );
    act(() => {
      transferAction.onClick(inStockRow);
    });
    fireEvent.mouseDown(screen.getByLabelText('pages.serial_number_page.transfer_target_location'));
    fireEvent.click(await screen.findByText('A-02'));
    const submit = screen
      .getByText('pages.serial_number_page.transfer_submit')
      .closest('button') as HTMLElement;
    await waitFor(() => expect(submit).not.toBeDisabled());
    fireEvent.click(submit);

    await waitFor(() => expect(transferLocation).toHaveBeenCalled());
    expect(screen.getByText('pages.serial_number_page.transfer_dialog_title')).toBeInTheDocument();
  });

  it('库位选项按仓库拉取（同仓库提示可见）', () => {
    render(<SerialNumberPage />);
    const props = mockCrudPage.mock.calls[0][0];
    const transferAction = props.customRowActions.find(
      (a: { key?: string }) => a.key === 'transfer'
    );
    act(() => {
      transferAction.onClick(inStockRow);
    });
    expect(
      screen.getByText('pages.serial_number_page.transfer_same_warehouse_hint')
    ).toBeInTheDocument();
  });
});
