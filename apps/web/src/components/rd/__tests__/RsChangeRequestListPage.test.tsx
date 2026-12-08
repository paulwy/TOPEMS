import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsChangeRequestListPage from '../RsChangeRequestListPage';

vi.mock('@/api/rd/changeRequest', () => ({
  default: {
    listChangeRequests: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'cr-1',
            tenant_id: 't-1',
            title: '取消第二道喷涂工序',
            description: '成本优化',
            change_type: 'process',
            priority: 'high',
            status: 'submitted',
            impact_score: 6,
            scope_docs: 2,
            scope_phases: 1,
          },
        ],
        total: 1,
      },
    }),
    getChangeRequest: vi.fn(),
    createChangeRequest: vi.fn(),
    updateChangeRequest: vi.fn(),
    deleteChangeRequest: vi.fn(),
    transitionChangeRequest: vi.fn(),
    createChangeOrder: vi.fn(),
  },
}));

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ user: { id: 'u-1', username: 'tester' } }),
}));

describe('RsChangeRequestListPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders heading from schema title', async () => {
    renderWithProviders(<RsChangeRequestListPage />);
    expect(await screen.findByRole('heading', { name: '变更请求' })).toBeInTheDocument();
  });

  it('renders rows from list API', async () => {
    renderWithProviders(<RsChangeRequestListPage />);
    await waitFor(() => {
      expect(screen.getByText('取消第二道喷涂工序')).toBeInTheDocument();
    });
  });
});
