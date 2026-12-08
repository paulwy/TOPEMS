import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import ErpCompanySettingsPage from '../ErpCompanySettingsPage';

vi.mock('@/api/erp/companySettings', () => ({
  default: {
    listCompanySettings: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: [
        {
          key: 'finance.vat_rate',
          value: '13',
          description: '增值税率',
          category: 'finance',
          source: 'company',
        },
        {
          key: 'erp.currency',
          value: 'CNY',
          description: '本币',
          category: 'erp',
          source: 'platform',
        },
      ],
    }),
    getCompanySetting: vi.fn(),
    updateCompanySetting: vi.fn(),
    batchUpdateCompanySettings: vi.fn(),
    deleteCompanySetting: vi.fn(),
  },
}));

describe('ErpCompanySettingsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders rows, source chips and toolbar', async () => {
    renderWithProviders(<ErpCompanySettingsPage />);
    await waitFor(() => {
      expect(screen.getByText('finance.vat_rate')).toBeInTheDocument();
      expect(screen.getByText('erp.currency')).toBeInTheDocument();
      // company 行可写：保存按钮存在；platform 行只读：只有 ——
      expect(screen.getAllByRole('button', { name: /保存/ }).length).toBeGreaterThan(0);
      expect(screen.getByText('本司')).toBeInTheDocument();
      expect(screen.getByText('平台默认')).toBeInTheDocument();
    });
  });
});
