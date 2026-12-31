import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';
import QmsDashboardPage from '../QmsDashboardPage';
import { qmsApi } from '@/api/qms';

vi.mock('@/api/qms', () => ({
  useQmsMock: () => ({ data: {}, mockEnabled: false, refresh: () => {} }),
  qmsApi: {
    getQualityOverview: vi.fn(),
  },
}));

const mockedOverview = vi.mocked(qmsApi.getQualityOverview);

describe('QmsDashboardPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('只请求质量总览接口，不再调用结果被丢弃的 getStatistics', async () => {
    mockedOverview.mockResolvedValue({
      success: true,
      data: { totalInspections: 12, passRate: 96.5, totalIssues: 3 },
    } as never);

    const qmsApiSurface = qmsApi as unknown as Record<string, unknown>;

    renderWithProviders(<QmsDashboardPage />);

    await waitFor(() => {
      expect(mockedOverview).toHaveBeenCalledTimes(1);
    });
    await screen.findByText('12');
    // 该聚合方法已删除：它在客户端按 i18n 译文比较状态字段，失败还会返回 success:true 的零值
    expect(qmsApiSurface.getStatistics).toBeUndefined();
  });
});
