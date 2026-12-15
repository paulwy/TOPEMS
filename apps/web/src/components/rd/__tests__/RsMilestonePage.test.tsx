import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, waitFor } from '@/__tests__/test-utils';

import RsMilestonePage from '../RsMilestonePage';

const crudPageMock = vi.hoisted(() => vi.fn(() => null));
const listBuildsMock = vi.hoisted(() => vi.fn());
const createBuildMock = vi.hoisted(() => vi.fn());

vi.mock('@/components/templates/CrudPage', () => ({
  CrudPage: (props: unknown) => crudPageMock(props),
}));

vi.mock('@/api/rd', () => ({
  rdApi: {
    listBuilds: listBuildsMock,
    createBuild: createBuildMock,
  },
}));

describe('RsMilestonePage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders the construction notice and keeps the page read-only', async () => {
    renderWithProviders(<RsMilestonePage />);

    await waitFor(() => {
      expect(crudPageMock).toHaveBeenCalled();
    });

    const props = crudPageMock.mock.calls.at(-1)?.[0] as {
      readOnly: boolean;
      headerContent: React.ReactElement;
      schema: { actions: string[] };
    };

    expect(props.headerContent.props['data-testid']).toBe('rd-milestone-construction-notice');
    expect(props.readOnly).toBe(true);
    expect(props.schema.actions).toEqual(['detail']);
  });

  it('does not derive milestones from builds and rejects write operations', async () => {
    renderWithProviders(<RsMilestonePage />);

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
    expect(listBuildsMock).not.toHaveBeenCalled();

    await expect(props.apiAdapter.create({})).rejects.toThrow();
    await expect(props.apiAdapter.update('milestone-1', {})).rejects.toThrow();
    await expect(props.apiAdapter.delete('milestone-1')).rejects.toThrow();
    expect(createBuildMock).not.toHaveBeenCalled();
  });
});
