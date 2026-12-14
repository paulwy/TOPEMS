import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, waitFor } from '@/__tests__/test-utils';

import HrmPayrollDetailPage from '../HrmPayrollDetailPage';
import { payrollDetailApi } from '@/api/hrm';

vi.mock('@/api/hrm', async () => {
  const actual = await vi.importActual<typeof import('@/api/hrm')>('@/api/hrm');
  return {
    ...actual,
    payrollDetailApi: {
      list: vi.fn().mockResolvedValue({
        success: true,
        code: 0,
        message: '',
        data: {
          items: [
            {
              id: 'd-1',
              payroll_item_id: 'p-1',
              item_type: 'bonus',
              category: 'bonus',
              description: '季度奖金',
              amount: 1200,
              created_at: '2026-11-02T03:04:05Z',
            },
          ],
          total: 1,
        },
      }),
      create: vi.fn(),
    },
  };
});

describe('HrmPayrollDetailPage', () => {
  beforeEach(() => vi.clearAllMocks());

  it('按真实明细接口拉列表（可不带工资条目过滤）', async () => {
    renderWithProviders(<HrmPayrollDetailPage />);
    await waitFor(() => expect(payrollDetailApi.list).toHaveBeenCalledTimes(1));
    const firstCall = (payrollDetailApi.list as unknown as { mock: { calls: unknown[][] } }).mock
      .calls[0][0] as Record<string, unknown>;
    expect(firstCall?.payroll_item_id).toBeUndefined();
  });
});
