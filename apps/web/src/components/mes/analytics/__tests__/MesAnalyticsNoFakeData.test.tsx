import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import React from 'react';
import { renderWithProviders } from '@/__tests__/test-utils';

const apiMocks = vi.hoisted(() => ({
  getDeliveryAnalytics: vi.fn(),
  getEquipmentMtbf: vi.fn(),
  getEnergyCost: vi.fn(),
  getCapacityUtilization: vi.fn(),
}));

const templateState = vi.hoisted(() => ({
  stats: null as null | Record<string, unknown>,
  dashboard: null as null | Record<string, unknown>,
}));

vi.mock('@/api/mes/analytics', () => ({
  mesAnalyticsApi: apiMocks,
}));

vi.mock('@/components/templates/StatsPageTemplate', () => ({
  StatsPageTemplate: (props: Record<string, unknown>) => {
    templateState.stats = props;
    return <div data-testid='stats-template'>{String(props.title)}</div>;
  },
}));

vi.mock('@/components/templates/DashboardTemplate', () => ({
  DashboardTemplate: (props: Record<string, unknown>) => {
    templateState.dashboard = props;
    return (
      <div data-testid='dashboard-template'>
        {String(props.title)}
        {props.children as React.ReactNode}
      </div>
    );
  },
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
    language: 'zh',
    on: () => {},
    off: () => {},
    use: () => ({ init: () => {} }),
    init: () => {},
    changeLanguage: () => {},
  },
  SUPPORTED_LANGUAGES: [{ code: 'zh', name: '中文' }],
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'zh', changeLanguage: vi.fn() },
  }),
  initReactI18next: { type: '3rdParty', init: () => {} },
  Trans: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
}));

vi.mock('recharts', async () => {
  const React = await import('react');
  const passthrough =
    (name: string) =>
    ({ children, ...rest }: Record<string, unknown>) =>
      React.createElement('div', { 'data-testid': name, ...rest }, children);
  return {
    ResponsiveContainer: passthrough('ResponsiveContainer'),
    ScatterChart: passthrough('ScatterChart'),
    Scatter: passthrough('Scatter'),
    XAxis: passthrough('XAxis'),
    YAxis: passthrough('YAxis'),
    ZAxis: passthrough('ZAxis'),
    CartesianGrid: passthrough('CartesianGrid'),
    Tooltip: passthrough('Tooltip'),
  };
});

describe('MES analytics no fabricated fallback data', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    templateState.stats = null;
    templateState.dashboard = null;
  });

  it('delivery page uses backend totals and trend without SLA/distribution mock', async () => {
    apiMocks.getDeliveryAnalytics.mockResolvedValue({
      data: {
        total_orders: 4,
        delayed_orders: 3,
        on_time_rate: 0,
        trend: [],
      },
    });

    const { default: Page } = await import('../MesDeliveryAnalyticsPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats).not.toBeNull());
    const props = templateState.stats as {
      statCards: Array<{ value: unknown; description?: string }>;
      charts: unknown[];
      tables?: unknown[];
    };

    expect(props.statCards.map((card) => card.value)).toEqual(['0.0', 4, 3]);
    expect(props.statCards[0].description).toBeUndefined();
    expect(props.charts).toEqual([]);
    expect(props.tables).toBeUndefined();
  });

  it('delivery trend maps only real trend rows', async () => {
    apiMocks.getDeliveryAnalytics.mockResolvedValue({
      data: {
        total_orders: 2,
        delayed_orders: 1,
        on_time_rate: 50,
        trend: [{ date: '2026-12-01', on_time_rate: 50 }],
      },
    });

    const { default: Page } = await import('../MesDeliveryAnalyticsPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats?.charts).toHaveLength(1));
    const charts = templateState.stats!.charts as Array<{ data: unknown[] }>;
    expect(charts[0].data).toEqual([{ name: '2026-12-01', value: 50 }]);
  });

  it('MTBF page uses backend average and omits unsupported trend', async () => {
    apiMocks.getEquipmentMtbf.mockResolvedValue({
      data: {
        avg_mtbf: 0,
        by_equipment_type: [],
        fault_reasons: [],
        scatter: [],
      },
    });

    const { default: Page } = await import('../MesEquipmentMtbfPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats).not.toBeNull());
    const props = templateState.stats as {
      statCards: Array<{ value: unknown }>;
      charts: unknown[];
      tables: Array<{ data: unknown[] }>;
    };

    expect(props.statCards.map((card) => card.value)).toEqual(['0.0', 0, 0]);
    expect(props.charts).toEqual([]);
    expect(props.tables[0].data).toEqual([]);
  });

  it('MTBF page renders real equipment and fault data', async () => {
    apiMocks.getEquipmentMtbf.mockResolvedValue({
      data: {
        avg_mtbf: 123.4,
        by_equipment_type: [{ equipment_type: 'CNC', mtbf_hours: 123.4, mttr_hours: 2.5 }],
        fault_reasons: [{ reason: '电气故障', frequency: 2 }],
        scatter: [{ label: 'CNC-01', oee: 88 }],
      },
    });

    const { default: Page } = await import('../MesEquipmentMtbfPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats?.charts).toHaveLength(2));
    const props = templateState.stats as {
      statCards: Array<{ value: unknown }>;
      tables: Array<{ data: Array<Record<string, unknown>> }>;
    };

    expect(props.statCards[0].value).toBe('123.4');
    expect(props.tables[0].data[0]).toMatchObject({ reason: '电气故障', frequency: 2 });
  });

  it('energy page normalizes negative zero and omits fake monthly stack', async () => {
    apiMocks.getEnergyCost.mockResolvedValue({
      data: {
        total_cost: -0,
        per_unit_trend: [],
        energy_mix: [],
        workshop_top_n: [],
      },
    });

    const { default: Page } = await import('../MesEnergyCostPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats).not.toBeNull());
    const props = templateState.stats as {
      statCards: Array<{ value: unknown }>;
      charts: unknown[];
    };

    expect(props.statCards[0].value).toBe('¥0.00');
    expect(props.charts).toEqual([]);
  });

  it('energy page renders real mix and workshop charts', async () => {
    apiMocks.getEnergyCost.mockResolvedValue({
      data: {
        total_cost: 1000,
        per_unit_trend: [{ date: '2026-12-01', kwh_per_unit: 12.5 }],
        energy_mix: [{ energy_type: '电力', cost: 1000, percentage: 100 }],
        workshop_top_n: [{ workshop: '一车间', cost: 800 }],
      },
    });

    const { default: Page } = await import('../MesEnergyCostPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.stats?.charts).toHaveLength(3));
    const props = templateState.stats as {
      statCards: Array<{ value: unknown; description?: string }>;
      charts: Array<{ data: unknown[] }>;
    };

    expect(props.statCards[0].value).toBe('¥1000.00');
    expect(props.statCards[1].value).toBe('¥1.0');
    expect(props.statCards[1].description).toContain('100.0%');
    expect(props.charts[0].data).toEqual([{ name: '2026-12-01', value: 12.5 }]);
  });

  it('capacity page shows empty heatmap and derives bottleneck table only from heatmap', async () => {
    apiMocks.getCapacityUtilization.mockResolvedValue({
      data: { heatmap: [], avg_utilization: 0, total_equipment: 0 },
    });

    const { default: Page } = await import('../MesCapacityUtilizationPage');
    renderWithProviders(<Page />);

    await waitFor(() => expect(templateState.dashboard).not.toBeNull());
    const props = templateState.dashboard as {
      table: { data: unknown[]; loading: boolean };
    };

    expect(props.table.loading).toBe(false);
    expect(props.table.data).toEqual([]);
    expect(screen.getByText('mes.index.k37')).toBeInTheDocument();
  });

  it('capacity page aggregates real heatmap rows', async () => {
    apiMocks.getCapacityUtilization.mockResolvedValue({
      data: {
        heatmap: [
          { equipment: 'CNC-01', shift: 'day', utilization: 60 },
          { equipment: 'CNC-01', shift: 'night', utilization: 80 },
        ],
      },
    });

    const { default: Page } = await import('../MesCapacityUtilizationPage');
    renderWithProviders(<Page />);

    await waitFor(() =>
      expect(
        (templateState.dashboard as { table: { data: Array<Record<string, unknown>> } }).table.data
      ).toHaveLength(1)
    );

    const table = (
      templateState.dashboard as {
        table: { data: Array<Record<string, unknown>> };
      }
    ).table;
    expect(table.data[0]).toMatchObject({ equipment: 'CNC-01', utilization: '70%' });
  });
});
