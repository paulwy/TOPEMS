import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import CrmRfmPage from '@/components/crm/CrmRfmPage';

vi.mock('@/components/templates/StatsPageTemplate', () => {
  const renderCell = (column: any, row: Record<string, unknown>) => {
    const value = column.field ? row[column.field] : undefined;

    if (React.isValidElement(value)) {
      return (
        <span data-testid={`cell-${column.id}`}>{value.props.label ?? value.props.children}</span>
      );
    }

    return (
      <span data-testid={`cell-${column.id}`}>
        {value === null || value === undefined ? '' : String(value)}
      </span>
    );
  };

  const StatsPageTemplateMock = (props: any) => (
    <div data-testid='stats-page'>
      <span data-testid='stat-cards'>{props.statCards?.length ?? 0}</span>
      <span data-testid='charts'>{props.charts?.length ?? 0}</span>
      <span data-testid='tables'>{props.tables?.length ?? 0}</span>
      {props.tables?.map((table: any) => (
        <div
          key={table.id}
          data-testid={`table-${table.id}`}
        >
          {table.data.map((row: Record<string, unknown>, rowIndex: number) => (
            <div
              key={rowIndex}
              data-testid={`row-${table.id}-${rowIndex}`}
            >
              {table.columns.map((column: any) => (
                <span key={column.id}>{renderCell(column, row)}</span>
              ))}
            </div>
          ))}
        </div>
      ))}
    </div>
  );

  return {
    default: StatsPageTemplateMock,
    StatsPageTemplate: StatsPageTemplateMock,
  };
});

vi.mock('@/api/crm', () => ({
  rfmApi: { getSegments: vi.fn(), analyze: vi.fn() },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn((options: { queryKey?: unknown[] }) => {
    const queryKey = Array.isArray(options?.queryKey) ? options.queryKey : [];
    const base = {
      isLoading: false,
      isFetching: false,
      refetch: vi.fn(),
    };

    if (queryKey[queryKey.length - 1] === 'segments') {
      return {
        ...base,
        data: [
          {
            segment: 'champion',
            label: '重要价值客户',
            customer_count: 2,
            avg_monetary: 0,
            avg_frequency: 0,
            avg_recency_days: 9999,
            avg_rfm_score: 13.5,
          },
        ],
      };
    }

    if (queryKey.includes('records')) {
      return {
        ...base,
        data: [
          {
            customer_id: 'customer-1',
            customer_name: '客户 A',
            recency_days: 9999,
            frequency: 0,
            monetary: 0,
            r_score: 1,
            f_score: 1,
            m_score: 1,
            rfm_score: 1,
            segment: 'loyal',
          },
        ],
      };
    }

    return { ...base, data: undefined };
  }),
  useQueryClient: vi.fn(() => ({ invalidateQueries: vi.fn() })),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: {
    CRM: Object.assign(() => ['crm'], {
      RFM: ['crm', 'rfm'],
    }),
  },
}));

vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('@/utils/logger', () => ({ apiLogger: { error: vi.fn(), info: vi.fn() } }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k, exists: () => true } }));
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

describe('CrmRfmPage', () => {
  it('渲染 StatsPageTemplate', () => {
    render(<CrmRfmPage />);
    expect(document.querySelector('[data-testid="stats-page"]')).toBeTruthy();
  });

  it('空数据时仍提供 4 个统计卡', () => {
    render(<CrmRfmPage />);
    expect(document.querySelector('[data-testid="stat-cards"]')?.textContent).toBe('4');
  });

  it('分群统计和客户明细均渲染中文标签而不是 [object Object]', () => {
    render(<CrmRfmPage />);

    const segmentTable = screen.getByTestId('table-segment-stats');
    const customerTable = screen.getByTestId('table-customer-rfm');

    expect(segmentTable.textContent).toContain('重要价值客户');
    expect(customerTable.textContent).toContain('忠诚客户');
    expect(segmentTable.textContent).not.toContain('[object Object]');
    expect(customerTable.textContent).not.toContain('[object Object]');
  });
});
