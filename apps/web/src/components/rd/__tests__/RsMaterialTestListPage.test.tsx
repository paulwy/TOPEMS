import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsMaterialTestListPage from '../RsMaterialTestListPage';

vi.mock('@/api/rd/materialTest', () => ({
  default: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'mt-1',
            material_name: '6061 铝合金板',
            supplier: '宏泰金属',
            batch_number: 'B2601',
            conclusion: 'pass',
            test_results: { hardness: 95 },
          },
        ],
        total: 1,
      },
    }),
    get: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    delete: vi.fn(),
    listByProject: vi.fn(),
    listByExperiment: vi.fn(),
  },
}));

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ user: { id: 'u-1', username: 'tester' } }),
}));

describe('RsMaterialTestListPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders heading from schema title', async () => {
    renderWithProviders(<RsMaterialTestListPage />);
    expect(await screen.findByRole('heading', { name: '材料试验' })).toBeInTheDocument();
  });

  it('renders rows from list API', async () => {
    renderWithProviders(<RsMaterialTestListPage />);
    await waitFor(() => {
      expect(screen.getByText('6061 铝合金板')).toBeInTheDocument();
      expect(screen.getByText('宏泰金属')).toBeInTheDocument();
    });
  });
});
