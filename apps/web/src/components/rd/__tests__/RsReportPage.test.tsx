import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsReportPage from '../RsReportPage';

const { mockRdGet } = vi.hoisted(() => ({
  mockRdGet: vi.fn(),
}));

vi.mock('@/api/client', () => ({
  apiClient: {
    rd: {
      get: (...args: unknown[]) => mockRdGet(...args),
    },
  },
}));

const summary = {
  total_projects: 24,
  active_projects: 12,
  completed_projects: 8,
  delayed_projects: 4,
};

const mockEndpoints = (phaseTotals: [number, number, number], trends: unknown[] = []) => {
  const [lab, pilot, scaleup] = phaseTotals;
  mockRdGet.mockImplementation(async (url: string) => {
    if (url === '/reports/projects/summary') {
      return { success: true, data: summary };
    }
    if (url === '/reports/projects/trends') {
      return { success: true, data: trends };
    }
    if (url === '/experiments/phase/lab') {
      return { success: true, data: { total: lab } };
    }
    if (url === '/experiments/phase/pilot') {
      return { success: true, data: { total: pilot } };
    }
    if (url === '/experiments/phase/scaleup') {
      return { success: true, data: { total: scaleup } };
    }
    if (url === '/formulas') {
      return { success: true, data: { items: [], total: 0 } };
    }
    return { success: false, data: undefined };
  });
};

const cellTexts = (testId: string) =>
  screen.getAllByTestId(testId).map((element) => element.textContent);

describe('RsReportPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders stat cards (project/experiment/formula stats)', async () => {
    mockEndpoints([0, 0, 0]);
    renderWithProviders(<RsReportPage />);

    await waitFor(() => {
      expect(screen.getByTestId('stat-card-project-stats')).toBeInTheDocument();
    });
    expect(screen.getByTestId('stat-card-experiment-stats')).toBeInTheDocument();
    expect(screen.getByTestId('stat-card-formula-stats')).toBeInTheDocument();
    expect(screen.getByText('项目统计')).toBeInTheDocument();
    expect(screen.getByText('试验统计')).toBeInTheDocument();
    expect(screen.getByText('配方统计')).toBeInTheDocument();
  });

  it('renders zero phase percentages instead of blank cells or NaN', async () => {
    mockEndpoints([0, 0, 0]);
    renderWithProviders(<RsReportPage />);

    await waitFor(() => {
      expect(screen.getAllByTestId('tcell-phase')).toHaveLength(3);
    });

    expect(cellTexts('tcell-phase')).toEqual(['小试阶段', '中试阶段', '放大试验']);
    expect(cellTexts('tcell-count')).toEqual(['0', '0', '0']);
    expect(cellTexts('tcell-percentage')).toEqual(['0.0%', '0.0%', '0.0%']);
    expect(screen.queryByText('NaN%')).not.toBeInTheDocument();
  });

  it('renders phase counts, percentages and monthly trend rows', async () => {
    mockEndpoints([3, 1, 0], [{ period: '2026-12', project_count: 2 }]);
    renderWithProviders(<RsReportPage />);

    await waitFor(() => {
      expect(screen.getAllByTestId('tcell-month')).toHaveLength(1);
    });

    expect(cellTexts('tcell-phase')).toEqual(['小试阶段', '中试阶段', '放大试验']);
    expect(cellTexts('tcell-count')).toEqual(['3', '1', '0']);
    expect(cellTexts('tcell-percentage')).toEqual(['75.0%', '25.0%', '0.0%']);
    expect(cellTexts('tcell-month')).toEqual(['2026-12']);
    expect(cellTexts('tcell-projects')).toEqual(['2']);
  });
});
