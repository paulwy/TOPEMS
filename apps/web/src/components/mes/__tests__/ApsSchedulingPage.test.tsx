import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, screen, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';

import ApsSchedulingPage from '@/components/mes/ApsSchedulingPage';
import { renderWithProviders } from '@/__tests__/test-utils';

const apsApi = vi.hoisted(() => ({
  schedule: vi.fn(),
  getOptimizationReport: vi.fn(),
  getBottleneckAnalysis: vi.fn(),
}));

const testMocks = vi.hoisted(() => {
  const messages = {
    'pages.aps_scheduling_page.strategy.forward': '前向排程（最早开始）',
    'pages.aps_scheduling_page.strategy.backward': '后向排程（按期交付）',
    'pages.aps_scheduling_page.strategy.bidirectional': '双向排程（最优平衡）',
    'pages.aps_scheduling_page.strategy.bottleneck_driven': '瓶颈驱动（产能优先）',
    'pages.aps_scheduling_page.strategy.forward_desc':
      '从最早可开工时间开始，按工艺顺序正向推算各工序的计划开始与完成时间。',
    'pages.aps_scheduling_page.strategy.backward_desc':
      '从订单交期倒推各工序的最晚开始与完成时间，优先保障按期交付。',
    'pages.aps_scheduling_page.strategy.bidirectional_desc':
      '结合正向推算与交期倒排约束，平衡产能、物料齐套和交付时间，生成折中排程方案。',
    'pages.aps_scheduling_page.strategy.bottleneck_desc':
      '优先安排瓶颈资源和关键工序，再围绕瓶颈前后工序展开排程。',
    'pages.aps_scheduling_page.empty.schedule_title': '尚未生成排程结果',
    'pages.aps_scheduling_page.empty.schedule_description':
      '请选择排程策略后，点击“执行智能排程”生成结果。',
  };

  return {
    messages,
    translate: (key: string) => messages[key] ?? key,
  };
});

vi.mock('@/api/mes', () => ({
  apsOptimizationApi: apsApi,
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({
    addNotification: vi.fn(),
  }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: {
    AD_HOC: {
      APS_OPTIMIZATION_REPORT_BASE: 'aps-optimization-report',
      APS_BOTTLENECK_ANALYSIS_BASE: 'aps-bottleneck-analysis',
    },
  },
  queryClient: {
    invalidateQueries: vi.fn(),
  },
}));

vi.mock('@/components/templates/StatsPageTemplate', () => ({
  StatsPageTemplate: ({
    customToolbar,
    children,
  }: {
    customToolbar?: React.ReactNode;
    children?: React.ReactNode;
  }) => (
    <div data-testid='stats-template'>
      {customToolbar}
      {children}
    </div>
  ),
}));

vi.mock('@/i18n', () => ({
  default: {
    t: testMocks.translate,
    language: 'zh',
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: testMocks.translate,
    i18n: { language: 'zh' },
  }),
}));

describe('ApsSchedulingPage strategy copy', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apsApi.getOptimizationReport.mockResolvedValue({ data: null });
    apsApi.getBottleneckAnalysis.mockResolvedValue({ data: null });
  });

  it('uses independent strategy descriptions and a real empty state', async () => {
    renderWithProviders(<ApsSchedulingPage />);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      '从最早可开工时间开始，按工艺顺序正向推算各工序的计划开始与完成时间。'
    );
    expect(alert.textContent).not.toMatch(/排程失败|开发中/);

    expect(screen.getByText('尚未生成排程结果')).toBeInTheDocument();
    expect(screen.getByText('请选择排程策略后，点击“执行智能排程”生成结果。')).toBeInTheDocument();
  });

  it.each([
    ['后向排程（按期交付）', '从订单交期倒推各工序的最晚开始与完成时间，优先保障按期交付。'],
    [
      '双向排程（最优平衡）',
      '结合正向推算与交期倒排约束，平衡产能、物料齐套和交付时间，生成折中排程方案。',
    ],
    ['瓶颈驱动（产能优先）', '优先安排瓶颈资源和关键工序，再围绕瓶颈前后工序展开排程。'],
  ])('switches to the %s description', async (optionLabel, expectedDescription) => {
    renderWithProviders(<ApsSchedulingPage />);

    fireEvent.mouseDown(screen.getByRole('combobox'));
    fireEvent.click(await screen.findByRole('option', { name: optionLabel }));

    await waitFor(() => {
      expect(screen.getByRole('alert')).toHaveTextContent(expectedDescription);
    });
    expect(screen.getByRole('alert').textContent).not.toMatch(/排程失败|开发中/);
  });
});
