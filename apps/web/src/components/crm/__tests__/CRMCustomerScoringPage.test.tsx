import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import CRMCustomerScoringPage from '@/components/crm/CRMCustomerScoringPage';

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ schema, breadcrumbs, headerContent }: any) => (
    <div data-testid='crud-page'>
      <div data-testid='schema-name'>{schema?.name}</div>
      <div data-testid='breadcrumbs'>{breadcrumbs?.length}</div>
      {typeof headerContent === 'function' ? headerContent([], 0) : headerContent}
    </div>
  ),
}));

vi.mock('@/schemas/crm', () => ({
  customerScoringSchema: { name: 'customerScoring' },
}));

vi.mock('@/api/crm', () => ({
  crmApi: {
    customerScoring: { list: vi.fn(), create: vi.fn(), update: vi.fn(), delete: vi.fn() },
    customers: { list: vi.fn() },
  },
  crmAnalyticsApi: { getScoring: vi.fn() },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn((options: { queryKey?: unknown[] }) => {
    const queryKey = options?.queryKey ?? [];
    const base = { isLoading: false, isFetching: false, refetch: vi.fn() };

    if (queryKey[0] === 'crm-analytics-scoring') {
      return {
        ...base,
        data: {
          data: {
            distribution: [],
            rfm: [
              { name: 'champion', value: 2 },
              { name: 'hibernating', value: 1 },
              { name: 'potential', value: 1 },
              { name: 'lost', value: 1 },
            ],
          },
        },
      };
    }

    return { ...base, data: undefined };
  }),
  useMutation: vi.fn(() => ({ mutate: vi.fn(), mutateAsync: vi.fn(), isPending: false })),
  useQueryClient: vi.fn(() => ({ invalidateQueries: vi.fn() })),
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('@/utils/logger', () => ({
  apiLogger: { error: vi.fn(), info: vi.fn(), warn: vi.fn() },
}));

vi.mock('@/module-configs/crm/config', () => ({
  CRM_PATHS: { root: '/crm' },
}));

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key, exists: () => true },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const labels: Record<string, string> = {
        champion: '重要价值客户',
        loyal: '忠诚客户',
        potential: '潜力客户',
        new: '新客户',
        at_risk: '流失风险客户',
        cannot_lost: '不可流失客户',
        hibernating: '休眠客户',
        lost: '流失客户',
      };

      if (key.startsWith('crm.rfm.segment_labels.')) {
        return labels[key.split('.').pop() ?? ''] ?? key;
      }

      return key;
    },
  }),
}));

describe('CRMCustomerScoringPage', () => {
  it('渲染 CrudPage 并传入 customerScoring schema', () => {
    render(<CRMCustomerScoringPage />);
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe(
      'customerScoring'
    );
  });

  it('渲染 3 个面包屑', () => {
    render(<CRMCustomerScoringPage />);
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('3');
  });

  it('RFM 分布卡片显示中文分群名而不是英文编码', () => {
    render(<CRMCustomerScoringPage />);

    const text = screen.getByTestId('crud-page').textContent ?? '';
    expect(text).toContain('重要价值客户');
    expect(text).toContain('休眠客户');
    expect(text).toContain('潜力客户');
    expect(text).toContain('流失客户');
    expect(text).not.toMatch(/champion|hibernating|potential|lost/);
  });
});
