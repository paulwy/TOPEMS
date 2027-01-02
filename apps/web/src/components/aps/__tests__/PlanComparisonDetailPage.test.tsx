import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { fireEvent, within } from '@testing-library/react';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import PlanComparisonDetailPage from '../PlanComparisonDetailPage';

vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return { ...actual, useParams: () => ({ id: 'PP001' }) };
});

const planApi = vi.hoisted(() => ({
  get: vi.fn(),
  getExecutionComparison: vi.fn(),
}));

vi.mock('@/api/mes/aps', () => ({
  productionPlanApi: planApi,
}));

const messages: Record<string, string> = {
  'aps.plan_comparison_detail_page.title': '计划执行对比',
  'aps.plan_comparison_detail_page.back': '返回生产计划列表',
  'aps.plan_comparison_detail_page.stat.planned': '计划总量',
  'aps.plan_comparison_detail_page.stat.actual': '实际产出',
  'aps.plan_comparison_detail_page.stat.approved': '已审核产出',
  'aps.plan_comparison_detail_page.stat.adherence': '达成率',
  'aps.plan_comparison_detail_page.granularity.day': '按日',
  'aps.plan_comparison_detail_page.granularity.week': '按周',
  'aps.plan_comparison_detail_page.granularity.month': '按月',
  'aps.plan_comparison_detail_page.section.chart': '计划 vs 实际产量对比',
  'aps.plan_comparison_detail_page.section.detail': '分桶明细',
  'aps.plan_comparison_detail_page.section.basic': '基本信息',
  'aps.plan_comparison_detail_page.chart.planned': '计划量',
  'aps.plan_comparison_detail_page.chart.actual': '实际量',
  'aps.plan_comparison_detail_page.col.label': '时间桶',
  'aps.plan_comparison_detail_page.col.planned': '计划量',
  'aps.plan_comparison_detail_page.col.actual': '实际量',
  'aps.plan_comparison_detail_page.col.approved': '已审核',
  'aps.plan_comparison_detail_page.col.cumulative': '累计实际',
  'aps.plan_comparison_detail_page.col.report_count': '报工数',
  'aps.plan_comparison_detail_page.field.plan_no': '计划编号',
  'aps.plan_comparison_detail_page.field.plan_name': '计划名称',
  'aps.plan_comparison_detail_page.field.plan_type': '计划类型',
  'aps.plan_comparison_detail_page.field.product': '产品名称',
  'aps.plan_comparison_detail_page.field.target': '目标产量',
  'aps.plan_comparison_detail_page.field.range': '计划区间',
  'aps.plan_comparison_detail_page.scope.all_products':
    '计划未绑定产品：实际产出按窗口内全部报工统计',
  'aps.plan_comparison_detail_page.empty.no_plan': '未找到生产计划',
  'aps.plan_comparison_detail_page.empty.no_window': '计划未设置起止日期，无法计算执行对比',
  'aps.plan_comparison_detail_page.empty.no_data': '该计划窗口内没有报工记录',
  'aps.plan_comparison_detail_page.error.load': '加载计划执行对比失败',
};

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => messages[key] ?? key,
    i18n: { language: 'zh' },
  }),
}));

// recharts 已全局 mock。覆盖 DetailPageTemplate 以渲染 title/infoCard/sections。
vi.mock('@/components/templates', () => ({
  DetailPageTemplate: ({
    title,
    subtitle,
    headerContent,
    infoCard,
    sections,
  }: {
    title?: string;
    subtitle?: string;
    headerContent?: React.ReactNode;
    infoCard?: { stats?: Array<{ label: string; value: string }> };
    sections?: Array<{ id: string; title: string; content: React.ReactNode }>;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle ? <div>{subtitle}</div> : null}
      {headerContent}
      {infoCard?.stats?.map((s, i) => (
        <div
          key={i}
          data-testid={`info-stat-${i}`}
        >
          <span>{s.label}</span>
          <span>{s.value}</span>
        </div>
      ))}
      {sections?.map((s) => (
        <section
          key={s.id}
          data-testid={`section-${s.id}`}
        >
          <h3>{s.title}</h3>
          <div>{s.content}</div>
        </section>
      ))}
    </div>
  ),
}));

const comparison = (overrides: Record<string, unknown> = {}) => ({
  plan_id: 'PP001',
  plan_no: 'PP-2026-001',
  plan_name: '月度生产计划A',
  granularity: 'week',
  scope: 'product',
  product_id: 'prod-1',
  start_date: '2026-11-01',
  end_date: '2026-11-30',
  target_quantity: 7500,
  total_actual: 7320,
  total_approved: 6900,
  adherence_rate: 97.6,
  reports_included: 42,
  periods: [
    {
      period_start: '2026-11-01',
      period_end: '2026-11-02',
      label: '2026-11-01~11-02',
      planned_quantity: 500,
      actual_quantity: 480,
      approved_quantity: 450,
      cumulative_planned: 500,
      cumulative_actual: 480,
      report_count: 3,
    },
    {
      period_start: '2026-11-03',
      period_end: '2026-11-09',
      label: '2026-11-03~11-09',
      planned_quantity: 1750,
      actual_quantity: 1800,
      approved_quantity: 1700,
      cumulative_planned: 2250,
      cumulative_actual: 2280,
      report_count: 11,
    },
  ],
  warnings: [],
  ...overrides,
});

describe('PlanComparisonDetailPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    planApi.get.mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        id: 'PP001',
        plan_no: 'PP-2026-001',
        plan_name: '月度生产计划A',
        plan_type: 'monthly',
        product_name: '轴承座',
        target_quantity: 7500,
        start_date: '2026-11-01',
        end_date: '2026-11-30',
        status: 'approved',
      },
    });
    planApi.getExecutionComparison.mockResolvedValue({
      success: true,
      data: comparison(),
    });
  });

  it('用真实执行对比数据渲染图表、信息卡与明细', async () => {
    renderWithProviders(<PlanComparisonDetailPage />);

    await waitFor(() => {
      expect(screen.getByText('计划 vs 实际产量对比')).toBeInTheDocument();
      expect(screen.getByText('基本信息')).toBeInTheDocument();
    });

    expect(planApi.getExecutionComparison).toHaveBeenCalledWith('PP001', 'week');

    // 信息卡读后端 total_actual / total_approved / adherence_rate，不再用 mock 六周数据
    await waitFor(() => {
      expect(screen.getByTestId('info-stat-0')).toHaveTextContent('7,500');
      expect(screen.getByTestId('info-stat-1')).toHaveTextContent('7,320');
      expect(screen.getByTestId('info-stat-2')).toHaveTextContent('6,900');
      expect(screen.getByTestId('info-stat-3')).toHaveTextContent('97.6%');
    });

    const detail = screen.getByTestId('section-detail');
    expect(within(detail).getByText('2026-11-03~11-09')).toBeInTheDocument();
    expect(within(detail).getByText('1,750')).toBeInTheDocument();
    expect(within(detail).getByText('1,800')).toBeInTheDocument();

    const basic = screen.getByTestId('section-basic');
    expect(within(basic).getByText('PP-2026-001')).toBeInTheDocument();
    expect(within(basic).getByText('轴承座')).toBeInTheDocument();
  });

  it('切换粒度后按新粒度重新请求', async () => {
    renderWithProviders(<PlanComparisonDetailPage />);

    await waitFor(() => expect(planApi.getExecutionComparison).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole('button', { name: '按日' }));

    await waitFor(() => {
      expect(planApi.getExecutionComparison).toHaveBeenCalledWith('PP001', 'day');
    });
  });

  it('计划未绑定产品时展示口径提示与告警', async () => {
    planApi.getExecutionComparison.mockResolvedValue({
      success: true,
      data: comparison({
        scope: 'all_products',
        product_id: null,
        warnings: ['计划未绑定产品，实际产出按窗口内全部报工统计，可能混入其他产品'],
      }),
    });

    renderWithProviders(<PlanComparisonDetailPage />);

    await waitFor(() => {
      expect(
        screen.getAllByText('计划未绑定产品：实际产出按窗口内全部报工统计').length
      ).toBeGreaterThan(0);
    });
    expect(
      screen.getByText(/· 计划未绑定产品，实际产出按窗口内全部报工统计，可能混入其他产品/)
    ).toBeInTheDocument();
  });

  it('执行对比接口失败时给出错误而不是画假曲线', async () => {
    planApi.getExecutionComparison.mockResolvedValue({
      success: false,
      message: '生产计划未设置起止日期，无法计算执行对比',
    });

    renderWithProviders(<PlanComparisonDetailPage />);

    await waitFor(() => {
      expect(screen.getByText('生产计划未设置起止日期，无法计算执行对比')).toBeInTheDocument();
    });
    expect(screen.queryByText('2026-11-03~11-09')).not.toBeInTheDocument();
  });
});
