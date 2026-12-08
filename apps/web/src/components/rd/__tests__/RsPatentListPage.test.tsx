import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsPatentListPage from '../RsPatentListPage';

vi.mock('@/api/rd/patent', () => ({
  default: {
    listPatents: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'pt-1',
            name: '多轴伺服同步控制方法',
            patent_number: 'CN2026A0001',
            status: 'granted',
            type: 'invention',
            assignee: '示例科技',
            investors: [],
          },
        ],
        total: 1,
      },
    }),
    getPatent: vi.fn(),
    createPatent: vi.fn(),
    updatePatent: vi.fn(),
    deletePatent: vi.fn(),
  },
}));

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ user: { id: 'u-1', username: 'tester' } }),
}));

describe('RsPatentListPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders heading from schema title', async () => {
    renderWithProviders(<RsPatentListPage />);
    expect(await screen.findByRole('heading', { name: '专利管理' })).toBeInTheDocument();
  });

  it('renders rows from list API', async () => {
    renderWithProviders(<RsPatentListPage />);
    await waitFor(() => {
      expect(screen.getByText('多轴伺服同步控制方法')).toBeInTheDocument();
      expect(screen.getByText('CN2026A0001')).toBeInTheDocument();
    });
  });
});
