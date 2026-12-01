import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import ScmOverviewPage from '@/components/scm/ScmOverviewPage';

const summaryFixture = {
  inventory: {
    total_skus: 7,
    total_quantity: 7250,
    total_value: 302200,
    low_stock_count: 1,
    zero_stock_count: 1,
    by_category: [
      { key: '成品', skus: 1, quantity: 40, value: 104000, value_pct: 34.4 },
      { key: '零部件', skus: 3, quantity: 210, value: 101400, value_pct: 33.6 },
    ],
    by_warehouse: [
      { key: '原材料仓库', skus: 5, quantity: 2210, value: 186200, value_pct: 61.6 },
      { key: '成品仓库', skus: 2, quantity: 5040, value: 116000, value_pct: 38.4 },
    ],
  },
  suppliers: {
    total: 198,
    active: 198,
    with_material_relations: 3,
    avg_lead_time_days: 0,
  },
  delivery: { total: 2, pending_approval: 2, overdue: 1, due_next_7_days: 2 },
  evaluation: { total: 2, draft: 2, avg_score: 0 },
  purchase: { orders_30d: 31, pending_30d: 16, value_30d: 0 },
};

const overviewFixture = {
  purchase: {
    total_orders: 31,
    pending_orders: 16,
    approved_orders: 12,
    rejected_orders: 1,
    completed_orders: 2,
    total_amount: 0,
  },
  suppliers: { active_count: 198 },
  inventory: { total_skus: 7, total_value: 0, low_stock_count: 1 },
};

vi.mock('@/components/templates', () => ({
  DashboardTemplate: (props: any) => (
    <div data-testid='dashboard-template'>
      <span data-testid='stat-count'>{props.stats?.length ?? 0}</span>
      <span data-testid='chart-count'>{props.charts?.length ?? 0}</span>
      <span data-testid='inventory-value'>
        {props.stats?.find((s: any) => s.id === 'inventory-value')?.value}
      </span>
      <span data-testid='delivery-overdue'>
        {props.stats?.find((s: any) => s.id === 'delivery-overdue')?.value}
      </span>
      <span data-testid='chart-titles'>
        {props.charts?.map((c: any) => c.title).join('|')}
      </span>
      <span data-testid='category-value'>
        {JSON.stringify(props.charts?.[0]?.data)}
      </span>
      <span data-testid='recent-count'>{props.recentItems?.length ?? 0}</span>
      <span data-testid='quick-count'>{props.quickActions?.length ?? 0}</span>
    </div>
  ),
}));

vi.mock('@/components/charts', () => ({
  LazyChart: () => <div data-testid='lazy-chart' />,
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: {
    AD_HOC: new Proxy({}, { get: (_t, key) => [String(key)] }),
  },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: (opts: any) => {
    const key = JSON.stringify(opts?.queryKey ?? []);
    if (key.includes('supply-summary')) {
      return { data: summaryFixture, isLoading: false, refetch: vi.fn() };
    }
    if (key.includes('mrp')) {
      return { data: 0, isLoading: false, refetch: vi.fn() };
    }
    if (key.includes('recent-po')) {
      return { data: [], isLoading: false, refetch: vi.fn() };
    }
    return { data: overviewFixture, isLoading: false, refetch: vi.fn() };
  },
}));

vi.mock('@/api/scm', () => ({
  dashboardSummaryApi: { supplySummary: vi.fn() },
  supplyChainDashboardApi: { overview: vi.fn() },
  mrpPlanApi: { list: vi.fn() },
  purchaseOrderApi: { list: vi.fn() },
}));

vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));
vi.mock('@/module-configs/scm/config', () => ({ SCM_PATHS: { root: '/scm' } }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k, exists: () => true } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

vi.mock('@mui/material', async (importOriginal) => {
  const actual: any = await importOriginal();
  return {
    ...actual,
    useTheme: () => ({
      palette: {
        primary: { main: '#0055aa', dark: '#003366' },
        secondary: { main: '#aa5500', 700: '#774400' },
        success: { main: '#2e7d32', 700: '#1b5e20' },
        warning: { main: '#ed6c02' },
        error: { main: '#d32f2f' },
        info: { main: '#0288d1', 700: '#01579b' },
        teal: { 700: '#00695c' },
      },
    }),
  };
});

describe('ScmOverviewPage（采购总览）', () => {
  it('渲染 DashboardTemplate', () => {
    render(<ScmOverviewPage />);
    expect(screen.getByTestId('dashboard-template')).toBeTruthy();
  });

  it('渲染 6 张统计卡与 3 张图', () => {
    render(<ScmOverviewPage />);
    expect(screen.getByTestId('stat-count').textContent).toBe('6');
    expect(screen.getByTestId('chart-count').textContent).toBe('3');
  });

  it('库存总值取 supply-summary 的真实金额，不再显示 0', () => {
    render(<ScmOverviewPage />);
    expect(screen.getByTestId('inventory-value').textContent).toBe('302,200.00');
  });

  it('逾期送货预约取 supply-summary 的 delivery.overdue', () => {
    render(<ScmOverviewPage />);
    expect(screen.getByTestId('delivery-overdue').textContent).toBe('1');
  });

  it('库存结构图使用按分类/按仓库的真实分布', () => {
    render(<ScmOverviewPage />);
    const titles = screen.getByTestId('chart-titles').textContent ?? '';
    expect(titles).toContain('scm.scm_overview_page.inventory_by_category');
    expect(titles).toContain('scm.scm_overview_page.inventory_by_warehouse');
    const data = screen.getByTestId('category-value').textContent ?? '';
    expect(data).toContain('成品');
    expect(data).toContain('104000');
  });
});
