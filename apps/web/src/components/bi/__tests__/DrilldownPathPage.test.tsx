import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import DrilldownPathPage from '../DrilldownPathPage';

const drillDown = vi.fn();
const rollUp = vi.fn();

vi.mock('@/api/bi/drilldown', () => ({
  default: {
    listPaths: vi.fn().mockResolvedValue({
      success: true,
      message: '',
      data: {
        items: [
          {
            id: 'p-1',
            name: '销售区域下钻',
            description: '按大区→省份→城市',
            datasource_id: 'ds-1',
            levels: ['region', 'province', 'city'],
            measures: ['amount'],
            owner_id: 'u-1',
            created_at: '2026-01-01T00:00:00Z',
            updated_at: '2026-01-01T00:00:00Z',
          },
          {
            id: 'p-2',
            name: '单层路径',
            description: null,
            datasource_id: 'ds-1',
            levels: ['only'],
            measures: [],
            owner_id: 'u-1',
            created_at: '2026-01-01T00:00:00Z',
            updated_at: '2026-01-01T00:00:00Z',
          },
        ],
      },
    }),
    drillDown: (...args: unknown[]) => drillDown(...args),
    rollUp: (...args: unknown[]) => rollUp(...args),
  },
}));

describe('DrilldownPathPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    drillDown.mockResolvedValue({
      success: true,
      message: '',
      data: {
        path_id: 'p-1',
        path_name: '销售区域下钻',
        from_level: 0,
        to_level: 1,
        drill_dimension: 'province',
        drill_value: null,
        levels: ['region', 'province', 'city'],
        data: [],
        drilled_at: '2026-01-02T00:00:00Z',
      },
    });
  });

  it('renders paths, levels and disables drill for single-level path', async () => {
    renderWithProviders(<DrilldownPathPage />);
    await waitFor(() => {
      expect(screen.getByText('销售区域下钻')).toBeInTheDocument();
      expect(screen.getByText('region → province → city')).toBeInTheDocument();
      expect(screen.getByText('p-1')).toBeInTheDocument();
    });
    // 只有 1 层，next_level 必然越界 → 按钮禁用
    const drillButtons = screen.getAllByRole('button', { name: '下钻' });
    expect(drillButtons).toHaveLength(2);
    expect(drillButtons[1]).toBeDisabled();
  });

  it('drills down with level guard and filters', async () => {
    renderWithProviders(<DrilldownPathPage />);
    await waitFor(() => expect(screen.getByText('销售区域下钻')).toBeInTheDocument());

    fireEvent.click(screen.getAllByRole('button', { name: '下钻' })[0]);

    const filters = await screen.findByLabelText('过滤条件（JSON，可空）');
    fireEvent.change(filters, { target: { value: '{"region":"east"}' } });

    fireEvent.click(screen.getByRole('button', { name: '确定下钻' }));

    await waitFor(() => {
      expect(drillDown).toHaveBeenCalledWith({
        path_id: 'p-1',
        current_level: 0,
        drill_dimension: 'province',
        drill_value: undefined,
        filters: { region: 'east' },
      });
    });
    await waitFor(() => expect(screen.getByText(/结果：第/)).toBeInTheDocument());
  });

  it('blocks invalid filters JSON without hitting the endpoint', async () => {
    renderWithProviders(<DrilldownPathPage />);
    await waitFor(() => expect(screen.getByText('销售区域下钻')).toBeInTheDocument());

    fireEvent.click(screen.getAllByRole('button', { name: '下钻' })[0]);
    fireEvent.change(await screen.findByLabelText('过滤条件（JSON，可空）'), {
      target: { value: '{bad json' },
    });
    fireEvent.click(screen.getByRole('button', { name: '确定下钻' }));

    await waitFor(() =>
      expect(screen.getByText('过滤条件必须是合法的 JSON 对象')).toBeInTheDocument()
    );
    expect(drillDown).not.toHaveBeenCalled();
  });

  it('blocks drill down when already at the deepest level', async () => {
    renderWithProviders(<DrilldownPathPage />);
    await waitFor(() => expect(screen.getByText('销售区域下钻')).toBeInTheDocument());

    fireEvent.click(screen.getAllByRole('button', { name: '下钻' })[0]);
    const levelInput = await screen.findByLabelText('当前层级');
    fireEvent.change(levelInput, { target: { value: '2' } });
    fireEvent.click(screen.getByRole('button', { name: '确定下钻' }));

    await waitFor(() =>
      expect(screen.getByText('该层级已到最深层，无法继续下钻')).toBeInTheDocument()
    );
    expect(drillDown).not.toHaveBeenCalled();
  });
});
