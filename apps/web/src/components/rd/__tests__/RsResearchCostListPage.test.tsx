import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsResearchCostListPage from '../RsResearchCostListPage';

vi.mock('@/api/rd/researchCost', () => ({
  default: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'rc-1',
            project_id: 'p-1',
            category: 'material',
            sub_category: '铝型材',
            amount: 12800,
            currency: 'CNY',
            cost_date: '2026-11-20T00:00:00Z',
            status: 'pending',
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
  },
}));

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ user: { id: 'u-1', username: 'tester' } }),
}));

describe('RsResearchCostListPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders heading from schema title', async () => {
    renderWithProviders(<RsResearchCostListPage />);
    expect(await screen.findByRole('heading', { name: '研发费用' })).toBeInTheDocument();
  });

  it('renders rows from list API', async () => {
    renderWithProviders(<RsResearchCostListPage />);
    await waitFor(() => {
      expect(screen.getByText('铝型材')).toBeInTheDocument();
      expect(screen.getByText('12800')).toBeInTheDocument();
    });
  });
});
