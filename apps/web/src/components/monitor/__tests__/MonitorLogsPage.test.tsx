import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen } from '@/__tests__/test-utils';

import MonitorLogsPage from '../MonitorLogsPage';
import { accessLogsApi } from '@/api/audit/accessLogs';

// 页面数据源为真实访问审计接口（/api/core/audit/access-logs + /stats）；
// CrudPage mock 场景下只需保证 stats 与 list 有可解析响应即可渲染标题。
vi.mock('@/api/audit/accessLogs', () => ({
  accessLogsApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      data: { items: [], total: 0, page: 1, page_size: 20 },
    }),
    stats: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      data: {
        total_logs: 0,
        today_total: 0,
        login_count: 0,
        allowed: 0,
        denied: 0,
        success_rate: 0,
      },
    }),
    exportCsv: vi.fn().mockResolvedValue(new Blob()),
  },
}));

describe('MonitorLogsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders page heading（系统日志 = 访问审计日志）', async () => {
    renderWithProviders(<MonitorLogsPage />);

    expect(await screen.findByRole('heading', { name: '系统日志' })).toBeInTheDocument();
    expect(accessLogsApi.stats).toHaveBeenCalled();
  });
});
