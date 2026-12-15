import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import SpatialAnalysisPage from '../SpatialAnalysisPage';
import zhGis from '@/i18n/locales/zh/gis.json';
import enGis from '@/i18n/locales/en/gis.json';

const mockAddNotification = vi.hoisted(() => vi.fn());

vi.mock('@/api/gis/spatial', () => ({
  spatialApi: {
    buffer: vi.fn(),
    intersect: vi.fn(),
    union: vi.fn(),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: (state: unknown) => unknown) => {
    const state = {
      notifications: [],
      addNotification: mockAddNotification,
      removeNotification: vi.fn(),
      clearNotifications: vi.fn(),
    };
    return selector ? selector(state) : state;
  },
}));

const { spatialApi } = await import('@/api/gis/spatial');

describe('SpatialAnalysisPage unit input', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(spatialApi.buffer).mockResolvedValue({
      success: true,
      data: { result: { type: 'Polygon' }, execution_time_ms: 1 },
    } as never);
  });

  it('使用本地化单位提示和常用单位名称', () => {
    expect(zhGis['gis.spatial_page.unit_hint']).toContain('米');
    expect(zhGis['gis.spatial_page.unit_hint']).toContain('千米');
    expect(zhGis['gis.spatial_page.unit_hint']).toContain('度');
    expect(enGis['gis.spatial_page.unit_hint']).toContain('meters');
    expect(enGis['gis.spatial_page.unit_hint']).toContain('kilometers');
    expect(enGis['gis.spatial_page.unit_hint']).toContain('degrees');
    expect(zhGis['gis.spatial_page.unit_meters']).toBe('米');
    expect(enGis['gis.spatial_page.unit_kilometers']).toBe('Kilometers');
  });

  it('提交手动输入的单位编码', async () => {
    render(<SpatialAnalysisPage />);

    const unitInput = await screen.findByLabelText('距离单位');
    expect(unitInput).toHaveValue('米');

    fireEvent.change(unitInput, { target: { value: 'kilometers' } });
    fireEvent.click(screen.getByRole('button', { name: '执行分析' }));

    await waitFor(() => {
      expect(spatialApi.buffer).toHaveBeenCalledWith(
        expect.objectContaining({
          distance: 1000,
          unit: 'kilometers',
        })
      );
    });
  });
});
