import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import MrpPlanPage from '../MrpPlanPage';

const navigateMock = vi.fn();

// --- mock @/api/scm：T45 运算工作台直接用 mrpSuggestions.compute/importForecasts ---
vi.mock('@/api/scm', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/scm')>();
  return {
    ...actual,
    scmApi: {
      ...actual.scmApi,
      mrpSuggestions: {
        compute: vi.fn().mockResolvedValue({
          success: true,
          code: 0,
          message: '',
          data: {
            plan_id: 'M1',
            total_items: 1,
            total_suggestions: 1,
            purchase_suggestions: 1,
            production_suggestions: 0,
            message: '计算完成',
          },
        }),
        importForecasts: vi.fn().mockResolvedValue({ success: true, data: {} }),
      },
    },
  };
});

vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-router-dom')>();
  return { ...actual, useNavigate: () => navigateMock };
});

// --- mock i18n（页面直接 import '@/i18n' 调 i18n.t）---
vi.mock('@/i18n', () => {
  const keys: Record<string, string> = {
    'scm.mrp_plan_page.k0': '计算成功',
    'scm.mrp_plan_page.k1': '计算失败',
    'scm.mrp_plan_page.k10': 'MRP 运算',
    'scm.mrp_plan_page.k11': '运算参数',
    'scm.mrp_plan_page.k16': '执行运算',
    'scm.mrp_plan_page.k17': '录入预测',
    'scm.mrp_plan_page.k27': '查看建议',
    'scm.mrp_plan_page.k5': '需求条目',
    'scm.mrp_plan_page.k6': '采购建议',
    'scm.mrp_plan_page.k7': '采购数量',
    'scm.mrp_plan_page.k22': '计划编号',
    'scm.mrp_plan_page.l1': 'MRP 计算完成',
  };
  return { default: { t: (k: string) => keys[k] ?? k } };
});

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (k: string) =>
      ({
        'scm.mrp_plan_page.k10': 'MRP 运算',
        'scm.mrp_plan_page.k11': '运算参数',
        'scm.mrp_plan_page.k16': '执行运算',
        'scm.mrp_plan_page.k17': '录入预测',
        'scm.mrp_plan_page.k27': '查看建议',
        'scm.mrp_plan_page.k5': '需求条目',
        'scm.mrp_plan_page.k6': '采购建议',
        'scm.mrp_plan_page.k7': '采购数量',
        'scm.mrp_plan_page.k22': '计划编号',
      })[k] ?? k,
  }),
}));

// --- mock store（页面调 useNotificationStore().addNotification）---
vi.mock('@/store', () => ({
  useNotificationStore: () => ({
    addNotification: vi.fn(),
    notify: vi.fn(),
    success: vi.fn(),
    error: vi.fn(),
  }),
}));

describe('MrpPlanPage（T45 运算工作台）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('渲染运算参数、执行按钮与建议入口，不再渲染假计划列表', async () => {
    renderWithProviders(<MrpPlanPage />);

    expect(screen.getByText('MRP 运算')).toBeInTheDocument();
    expect(screen.getByText('执行运算')).toBeInTheDocument();
    expect(screen.getByText('查看建议')).toBeInTheDocument();
    expect(screen.getByText('录入预测')).toBeInTheDocument();
    expect(screen.queryByText('MP-001')).not.toBeInTheDocument();
  });

  it('点击执行运算 → 调用 compute → 展示统计结果', async () => {
    const { scmApi } = await import('@/api/scm');
    renderWithProviders(<MrpPlanPage />);

    fireEvent.click(screen.getByText('执行运算'));

    await waitFor(() => {
      expect(scmApi.mrpSuggestions.compute).toHaveBeenCalledWith({
        forecast_days: 30,
        safety_stock_factor: 1.2,
        include_sales_orders: true,
        include_forecast: true,
      });
    });
    await waitFor(() => {
      expect(screen.getByText('计算完成')).toBeInTheDocument();
    });
    expect(screen.getByText('采购建议')).toBeInTheDocument();
    expect(screen.getByText('M1')).toBeInTheDocument();
  });

  it('查看建议按钮跳转 mrpSuggestion 列表', async () => {
    renderWithProviders(<MrpPlanPage />);

    fireEvent.click(screen.getByText('查看建议'));

    await waitFor(() => {
      expect(navigateMock).toHaveBeenCalledWith('/scm/mrp-suggestion');
    });
  });
});
