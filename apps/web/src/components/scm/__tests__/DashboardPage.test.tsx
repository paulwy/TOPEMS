import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import DashboardPage from '@/components/scm/DashboardPage';

const kpiFixture = {
  purchase: {
    month_orders: 3,
    month_amount: 3,
    total_orders: 68,
    draft_orders: 65,
    pending_orders: 3,
    completed_orders: 0,
    completion_rate: 0,
  },
  quality: { inspected: 1, passed: 1, failed: 0, pending: 4, pass_rate: 100 },
  delivery: {
    total: 2,
    delivered: 0,
    on_time: 0,
    late: 0,
    on_time_rate: 0,
    pending_approval: 2,
    overdue: 2,
  },
  inventory: {
    turnover_rate: 0.87,
    turnover_days: 103.5,
    total_value: 302200,
    total_skus: 7,
    low_stock: 0,
    zero_stock: 1,
    outbound_value_90d: 262840,
  },
  supplier: { total: 198, active: 198 },
};

vi.mock('@/components/templates', () => ({
  DashboardTemplate: (props: any) => (
    <div data-testid='dashboard-template'>
      <span data-testid='stat-count'>{props.stats?.length ?? 0}</span>
      <span data-testid='chart-count'>{props.charts?.length ?? 0}</span>
      <span data-testid='turnover'>
        {props.stats?.find((s: any) => s.id === 'turnover')?.value}
      </span>
      <span data-testid='turnover-days'>
        {props.stats?.find((s: any) => s.id === 'turnoverDays')?.value}
      </span>
      <span data-testid='quality'>{props.stats?.find((s: any) => s.id === 'quality')?.value}</span>
      <span data-testid='month-amount'>
        {props.stats?.find((s: any) => s.id === 'monthAmount')?.value}
      </span>
      <span data-testid='supplier-subtitle'>
        {props.stats?.find((s: any) => s.id === 'suppliers')?.subtitle}
      </span>
      {(props.quickActions ?? []).map((qa: any) => (
        <button
          key={qa.id}
          data-testid={`qa-${qa.id}`}
          onClick={qa.onClick}
        >
          {qa.label}
        </button>
      ))}
    </div>
  ),
}));

vi.mock('@/api/scm', () => {
  const makeApi = (): any =>
    new Proxy(function () {}, {
      get: (_t, key) => (key === 'then' ? undefined : makeApi()),
      apply: () => Promise.resolve({ success: true, data: null }),
    });
  return {
    scmApi: makeApi(),
    scmAnalyticsApi: makeApi(),
    supplyChainDashboardApi: { generateReplenishmentSnapshots: vi.fn() },
  };
});

const mockInvalidate = vi.fn();
vi.mock('@tanstack/react-query', () => ({
  useQueryClient: () => ({ invalidateQueries: mockInvalidate }),
  useMutation: (opts: any) => ({
    mutate: (vars?: unknown) => {
      Promise.resolve(opts?.mutationFn?.(vars)).then(
        (data: unknown) => opts?.onSuccess?.(data),
        (err: unknown) => opts?.onError?.(err)
      );
    },
    isPending: false,
  }),
  useQuery: (opts: any) => {
    const key = JSON.stringify(opts?.queryKey ?? []);
    if (key.includes('kpi')) {
      return { data: kpiFixture, isPending: false, isLoading: false, refetch: vi.fn() };
    }
    return { data: undefined, isPending: false, isLoading: false, refetch: vi.fn() };
  },
  QueryCache: vi.fn(),
  MutationCache: vi.fn(),
  QueryClient: vi.fn(),
}));

vi.mock('@/components/charts', () => ({ LazyChart: () => <div data-testid='lazy-chart' /> }));
vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));
vi.mock('@/module-configs/scm/config', () => ({ SCM_PATHS: { suppliers: '/scm/suppliers' } }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k, exists: () => true } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

describe('ScmDashboardPage（供应链概览）', () => {
  it('渲染 DashboardTemplate 与 12 张统计卡、3 张图', () => {
    render(<DashboardPage />);
    expect(screen.getByTestId('dashboard-template')).toBeTruthy();
    expect(screen.getByTestId('stat-count').textContent).toBe('12');
    expect(screen.getByTestId('chart-count').textContent).toBe('3');
  });

  it('库存周转率与周转天数取 kpi-summary 的真实口径，不再恒为 0', () => {
    render(<DashboardPage />);
    expect(screen.getByTestId('turnover').textContent).toBe('0.87');
    expect(screen.getByTestId('turnover-days').textContent).toContain('104');
    expect(screen.getByTestId('turnover-days').textContent).toContain('scm.dashboard_page.k39');
  });

  it('质检合格率取已检批次的合格比，本月采购额取当月金额', () => {
    render(<DashboardPage />);
    expect(screen.getByTestId('quality').textContent).toBe('100%');
    expect(screen.getByTestId('month-amount').textContent).toBe('¥3.00');
  });

  it('供应商卡副标题带总数口径', () => {
    render(<DashboardPage />);
    expect(screen.getByTestId('supplier-subtitle').textContent).toContain('198');
  });

  it('生成补货建议快照走 dashboard 接口并刷新概览查询', async () => {
    const { supplyChainDashboardApi } = await import('@/api/scm');
    (
      supplyChainDashboardApi.generateReplenishmentSnapshots as unknown as JSR.Mock
    ).mockResolvedValue({ success: true, code: 0, message: '', data: { generated: 4 } });
    render(<DashboardPage />);
    screen.getByTestId('qa-replenishment-snapshot').click();
    await vi.waitFor(() =>
      expect(supplyChainDashboardApi.generateReplenishmentSnapshots).toHaveBeenCalledTimes(1)
    );
    await vi.waitFor(() => expect(mockInvalidate).toHaveBeenCalled());
  });
});
