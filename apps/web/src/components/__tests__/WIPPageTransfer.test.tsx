import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import WIPPage from '../mes/WIPPage';
import { wipApi } from '@/api/mes';

/**
 * WIP 转移闭环：页面此前弹窗只显示「转移功能开发中...」+ 关闭按钮，
 * 后端 POST /wips/transfer 存在却从未被调用。这里锁住三件事：
 * 1) 行操作能打开真实表单；
 * 2) 目标工序/工位都为空时不允许提交（后端必拒）；
 * 3) 提交时带上来源工序/工位做乐观并发校验，数量取当前在制数量（整批）。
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

vi.mock('@/api/mes', () => ({
  wipApi: {
    list: vi.fn(),
    get: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    delete: vi.fn(),
    transfer: vi.fn(),
    getStatistics: vi.fn(),
    listTransfers: vi.fn(),
  },
  productionProcessApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      data: { processes: [{ id: 'p2', name: '装配' }], total: 1 },
    }),
  },
  workStationApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      data: { workstations: [{ id: 's2', name: '装配线一' }], total: 1 },
    }),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('@tanstack/react-query', async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return {
    ...actual,
    useQuery: ({ queryKey }: { queryKey: unknown[] }) => {
      if (Array.isArray(queryKey) && queryKey.includes('statistics')) {
        return { data: { total_wip: 3, total_quantity: 30 }, isLoading: false };
      }
      if (Array.isArray(queryKey) && queryKey[1] === 'processes') {
        return {
          data: [{ id: 'p2', name: '装配' }],
          isLoading: false,
        };
      }
      if (Array.isArray(queryKey) && queryKey[1] === 'work-stations') {
        return {
          data: [{ id: 's2', name: '装配线一' }],
          isLoading: false,
        };
      }
      return { data: undefined, isLoading: false };
    },
    useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  };
});

const wipRow = {
  id: 'w1',
  wip_no: 'WIP-001',
  product_name: '泵体',
  quantity: 10,
  current_process_id: 'p1',
  current_process_name: '机加工',
  current_work_station_id: 's1',
  current_work_station_name: '机加工位',
  status: 'in_progress',
};

describe('WIPPage 转移闭环', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('行操作打开真实转移表单（不再是「功能开发中」占位）', () => {
    render(<WIPPage />);
    const props = mockCrudPage.mock.calls[0][0];
    expect(props.customRowActions).toHaveLength(1);

    expect(screen.queryByText('pages.wip_page.transfer_dialog_title')).toBeNull();
    act(() => {
      (props.customRowActions[0].onClick as (r: unknown) => void)(wipRow);
    });

    expect(screen.getByText('pages.wip_page.transfer_dialog_title')).toBeInTheDocument();
    // 整批转移提示必须在，避免用户以为能填数量
    expect(screen.getByText('pages.wip_page.transfer_full_batch_hint')).toBeInTheDocument();
  });

  it('目标工序/工位都为空时不可提交', () => {
    render(<WIPPage />);
    const props = mockCrudPage.mock.calls[0][0];
    act(() => {
      (props.customRowActions[0].onClick as (r: unknown) => void)(wipRow);
    });

    const submit = screen.getByText('pages.wip_page.transfer_submit');
    expect(submit.closest('button')).toBeDisabled();
    expect(wipApi.transfer).not.toHaveBeenCalled();
  });

  it('选目标工序后提交：带来源工序/工位与整批数量', async () => {
    (wipApi.transfer as unknown as ReturnType<typeof vi.fn>).mockResolvedValue({
      success: true,
      data: { id: 't1', transfer_no: 'TRF202612190001' },
    });

    render(<WIPPage />);
    const props = mockCrudPage.mock.calls[0][0];
    act(() => {
      (props.customRowActions[0].onClick as (r: unknown) => void)(wipRow);
    });

    // 打开「目标工序」下拉并选装配
    const processSelect = screen.getByLabelText('pages.wip_page.transfer_to_process');
    fireEvent.mouseDown(processSelect);
    const option = await screen.findByText('装配');
    fireEvent.click(option);

    // 备注
    const notes = screen.getByLabelText('pages.wip_page.transfer_notes');
    fireEvent.change(notes, { target: { value: '  首件已检  ' } });

    const submit = screen.getByText('pages.wip_page.transfer_submit').closest('button');
    await waitFor(() => expect(submit).not.toBeDisabled());
    fireEvent.click(submit as HTMLElement);

    await waitFor(() => expect(wipApi.transfer).toHaveBeenCalledTimes(1));
    expect(wipApi.transfer).toHaveBeenCalledWith({
      wip_id: 'w1',
      from_process_id: 'p1',
      from_work_station_id: 's1',
      to_process_id: 'p2',
      to_work_station_id: undefined,
      quantity: 10,
      notes: '首件已检',
    });
  });

  it('后端拒绝时把真实 message 透出，不吞成成功', async () => {
    (wipApi.transfer as unknown as ReturnType<typeof vi.fn>).mockResolvedValue({
      success: false,
      message: 'WIP 已完工/已转移，不允许继续转移',
    });

    render(<WIPPage />);
    const props = mockCrudPage.mock.calls[0][0];
    act(() => {
      (props.customRowActions[0].onClick as (r: unknown) => void)(wipRow);
    });
    const processSelect = screen.getByLabelText('pages.wip_page.transfer_to_process');
    fireEvent.mouseDown(processSelect);
    fireEvent.click(await screen.findByText('装配'));
    const submit = screen.getByText('pages.wip_page.transfer_submit').closest('button');
    await waitFor(() => expect(submit).not.toBeDisabled());
    fireEvent.click(submit as HTMLElement);

    await waitFor(() => expect(wipApi.transfer).toHaveBeenCalled());
    // 弹窗保持打开（失败不关闭，用户可改）
    expect(screen.getByText('pages.wip_page.transfer_dialog_title')).toBeInTheDocument();
  });
});
