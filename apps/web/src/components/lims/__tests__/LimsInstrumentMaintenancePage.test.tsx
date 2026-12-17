import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import LimsInstrumentMaintenancePage from '../LimsInstrumentMaintenancePage';

const { listMaintenance } = vi.hoisted(() => ({
  listMaintenance: vi.fn(),
}));

vi.mock('@/api/lims', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/lims')>();
  return {
    ...actual,
    limsApi: {
      ...actual.limsApi,
      getInstrument: vi.fn(),
      listMaintenance,
      createMaintenance: vi.fn(),
      updateMaintenance: vi.fn(),
      deleteMaintenance: vi.fn(),
    },
  };
});

vi.mock('@/components/templates/CrudPage', () => {
  const MockCrudPage = ({
    apiAdapter,
  }: {
    apiAdapter: { list: () => Promise<{ data: unknown[] }> };
  }) => {
    const [count, setCount] = React.useState(0);
    React.useEffect(() => {
      let active = true;
      apiAdapter.list().then((result) => {
        if (active) setCount(result.data.length);
      });
      return () => {
        active = false;
      };
    }, [apiAdapter]);
    return <div data-testid='maintenance-crud'>records:{count}</div>;
  };

  return { default: MockCrudPage };
});

describe('LimsInstrumentMaintenancePage standalone route', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listMaintenance.mockResolvedValue({
      success: true,
      data: { items: [], total: 0 },
    });
  });

  it('loads the maintenance list when no instrument id is present', async () => {
    renderWithProviders(<LimsInstrumentMaintenancePage />);

    await waitFor(() => {
      expect(screen.getByTestId('maintenance-crud')).toHaveTextContent('records:0');
    });
    expect(listMaintenance).toHaveBeenCalledWith({});
  });
});
