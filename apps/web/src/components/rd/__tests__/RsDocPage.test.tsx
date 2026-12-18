import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, waitFor } from '@/__tests__/test-utils';

import RsDocPage from '../RsDocPage';

const crudPageMock = vi.hoisted(() => vi.fn(() => null));
const getStatisticsMock = vi.hoisted(() => vi.fn());

vi.mock('@/components/templates/CrudPage', () => ({
  CrudPage: (props: unknown) => crudPageMock(props),
}));

vi.mock('@/api/rd', () => ({
  rdApi: {
    getStatistics: getStatisticsMock,
  },
}));

describe('RsDocPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders the construction notice and keeps the page read-only', async () => {
    renderWithProviders(<RsDocPage />);

    await waitFor(() => {
      expect(crudPageMock).toHaveBeenCalled();
    });

    const props = crudPageMock.mock.calls.at(-1)?.[0] as {
      readOnly: boolean;
      headerContent: React.ReactElement;
      schema: { actions: string[] };
      customRowActions: Array<{ key: string }>;
    };
    expect(props.headerContent.props['data-testid']).toBe('rd-doc-construction-notice');
    expect(props.readOnly).toBe(true);
    expect(props.schema.actions).toEqual(['detail']);
    expect(props.customRowActions.every((action) => action.key !== 'version')).toBe(true);
  });

  it('does not derive documents from statistics and rejects write operations', async () => {
    getStatisticsMock.mockResolvedValue({
      success: true,
      data: {
        total_projects: 2,
        total_experiments: 1,
        total_formulas: 1,
        total_tasks: 1,
      },
    });

    renderWithProviders(<RsDocPage />);

    await waitFor(() => {
      expect(crudPageMock).toHaveBeenCalled();
    });

    const props = crudPageMock.mock.calls.at(-1)?.[0] as {
      apiAdapter: {
        list: (params?: unknown) => Promise<{ data: unknown[]; total: number }>;
        create: (data: unknown) => Promise<unknown>;
        update: (id: string, data: unknown) => Promise<unknown>;
        delete: (id: string) => Promise<void>;
      };
    };

    await expect(props.apiAdapter.list({ page: 1, pageSize: 10 })).resolves.toEqual({
      data: [],
      total: 0,
    });
    expect(getStatisticsMock).not.toHaveBeenCalled();

    await expect(props.apiAdapter.create({})).rejects.toThrow();
    await expect(props.apiAdapter.update('doc-1', {})).rejects.toThrow();
    await expect(props.apiAdapter.delete('doc-1')).rejects.toThrow();
  });
});
