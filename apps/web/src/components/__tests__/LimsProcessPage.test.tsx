import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';
import LimsProcessPage from '../lims/LimsProcessPage';
import { limsApi } from '@/api/lims';

const emptyProcessPage = { success: true, data: { items: [], total: 0, page: 1, page_size: 20 } };

const stats = {
  total_samples: 7,
  pending_samples: 1,
  testing_samples: 2,
  completed_samples: 3,
  cancelled_samples: 1,
  total_tasks: 4,
  pending_tasks: 1,
  in_progress_tasks: 2,
  completed_tasks: 1,
  total_processes: 5,
  total_instruments: 6,
  normal_instruments: 4,
  calibration_instruments: 1,
  maintenance_instruments: 1,
  disabled_instruments: 0,
};

vi.mock('@/api/lims', () => ({
  limsApi: {
    processes: {
      list: vi.fn(),
    },
    getStatistics: vi.fn(),
    createProcess: vi.fn(),
    getProcess: vi.fn(),
    updateProcess: vi.fn(),
    deleteProcess: vi.fn(),
  },
}));

const mockedProcessList = vi.mocked(limsApi.processes.list);
const mockedGetStatistics = vi.mocked(limsApi.getStatistics);

describe('LimsProcessPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedProcessList.mockResolvedValue(emptyProcessPage as never);
    mockedGetStatistics.mockResolvedValue({ success: true, data: stats } as never);
  });

  it('不再依赖健康探测：统计接口照常请求，工序列表正常发起', async () => {
    // 旧实现用 fetch('/lims/health') 失败即整页挡板；jsdom 里 fetch 也不可达，
    // 断言统计仍被请求，证明渲染与探测结果解耦。
    renderWithProviders(<LimsProcessPage />);

    await waitFor(() => {
      expect(mockedGetStatistics).toHaveBeenCalledTimes(1);
    });
    expect(mockedProcessList).toHaveBeenCalled();
  });

  it('统计接口失败才展示服务不可用挡板，重试按钮重新拉取', async () => {
    mockedGetStatistics.mockRejectedValueOnce(new Error('network down'));

    renderWithProviders(<LimsProcessPage />);

    const retry = await screen.findByRole('button');
    mockedGetStatistics.mockResolvedValue({ success: true, data: stats } as never);
    fireEvent.click(retry);

    await waitFor(() => {
      expect(mockedGetStatistics).toHaveBeenCalledTimes(2);
    });
  });
});
