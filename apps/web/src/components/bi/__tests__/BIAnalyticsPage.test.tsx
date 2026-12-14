import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import BIAnalyticsPage from '../BIAnalyticsPage';

const fetchAnalyticsOverview = vi.fn();
const fetchModuleData = vi.fn();

vi.mock('@/api/bi', () => ({
  fetchAnalyticsOverview: (...args: unknown[]) => fetchAnalyticsOverview(...args),
  fetchModuleData: (...args: unknown[]) => fetchModuleData(...args),
}));

const templateState = vi.hoisted(() => ({
  stats: null as null | Array<{ id: string; value: unknown }>,
}));

vi.mock('@/components/templates', () => ({
  DashboardTemplate: (props: {
    stats?: Array<{ id: string; value: unknown }>;
    children?: React.ReactNode;
  }) => {
    templateState.stats = props.stats ?? null;
    return (
      <div data-testid='dashboard-template'>
        {props.children}
        <ul data-testid='stat-values'>
          {(props.stats ?? []).map((stat) => (
            <li
              key={stat.id}
              data-testid={`stat-${stat.id}`}
            >
              {String(stat.value)}
            </li>
          ))}
        </ul>
      </div>
    );
  },
}));

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

describe('BIAnalyticsPage 501 未接入降级', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    templateState.stats = null;
    fetchModuleData.mockResolvedValue({ success: false, data: null });
  });

  it('overview 返回 501 时显示未接入提示、统计占位为 -，且不重试/不显示通用失败', async () => {
    fetchAnalyticsOverview.mockRejectedValue({
      response: { status: 501, data: { message: 'not implemented' } },
    });

    renderWithProviders(<BIAnalyticsPage />);

    await waitFor(() =>
      expect(screen.getByTestId('bi-analytics-not-configured')).toBeInTheDocument()
    );

    expect(screen.queryByTestId('bi-analytics-error')).not.toBeInTheDocument();

    for (const id of ['total-projects', 'total-samples', 'pass-rate', 'active-risks']) {
      expect(screen.getByTestId(`stat-${id}`)).toHaveTextContent('-');
    }

    // queryFn 已捕获 501 并成功返回，React Query 不会重试；只请求一次。
    expect(fetchAnalyticsOverview).toHaveBeenCalledTimes(1);
  });

  it('overview 返回 500 等真实故障时仍展示通用错误，且不误报为未接入', async () => {
    fetchAnalyticsOverview.mockRejectedValue({
      response: { status: 500, data: { message: 'server error' } },
    });

    renderWithProviders(<BIAnalyticsPage />);

    await waitFor(() => expect(screen.getByTestId('bi-analytics-error')).toBeInTheDocument());

    expect(screen.queryByTestId('bi-analytics-not-configured')).not.toBeInTheDocument();
  });

  it('overview 成功时渲染后端真实指标，不使用占位符', async () => {
    fetchAnalyticsOverview.mockResolvedValue({
      success: true,
      data: {
        total_projects: 7,
        total_samples: 3,
        pass_rate: 99.5,
        active_risks: 2,
        chartData: [],
      },
    });

    renderWithProviders(<BIAnalyticsPage />);

    await waitFor(() => expect(screen.getByTestId('stat-total-projects')).toHaveTextContent('7'));

    expect(screen.getByTestId('stat-total-samples')).toHaveTextContent('3');
    expect(screen.getByTestId('stat-pass-rate')).toHaveTextContent('99.5');
    expect(screen.getByTestId('stat-active-risks')).toHaveTextContent('2');
    expect(screen.queryByTestId('bi-analytics-not-configured')).not.toBeInTheDocument();
    expect(screen.queryByTestId('bi-analytics-error')).not.toBeInTheDocument();
  });
});
