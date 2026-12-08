import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, waitFor } from '@/__tests__/test-utils';

import CopilotFaqAdminPage from '../CopilotFaqAdminPage';
import adminFaqApi from '@/api/ai/adminFaq';

vi.mock('@/api/ai/adminFaq', () => ({
  default: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: [
        {
          id: 'f-1',
          tenant_id: 't-1',
          module: 'finance',
          question: '报销多久到账？',
          answer: '一般 3 个工作日。',
          keywords: ['报销', '到账'],
          category: 'finance',
          status: 'active',
          created_at: '2026-11-02T03:04:05Z',
        },
      ],
    }),
    create: vi.fn(),
    update: vi.fn(),
    remove: vi.fn().mockResolvedValue(undefined),
  },
}));

describe('CopilotFaqAdminPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('loads admin faq list through the real api adapter', async () => {
    renderWithProviders(<CopilotFaqAdminPage />);
    await waitFor(() => expect(adminFaqApi.list).toHaveBeenCalledTimes(1));
    // 页面必须走管理端接口，而不是占位 readOps2
    expect(adminFaqApi.list).toHaveBeenCalledWith({
      module: undefined,
      q: undefined,
    });
  });
});
