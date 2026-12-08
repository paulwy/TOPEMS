import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import SpatialAnalysisPage from '../gis/SpatialAnalysisPage';

// 空间分析页：三种模式各自提交后端对齐的请求体，结果区渲染 execution_time_ms。
vi.mock('@/api/gis/spatial', () => ({
  spatialApi: {
    buffer: vi.fn(),
    intersect: vi.fn(),
    union: vi.fn(),
  },
}));

const mockAddNotification = vi.hoisted(() => vi.fn());

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: (s: unknown) => unknown) => {
    const state = {
      notifications: [],
      addNotification: mockAddNotification,
      removeNotification: vi.fn(),
      clearNotifications: vi.fn(),
    };
    return selector ? selector(state) : state;
  },
  useAuthStore: vi.fn(() => ({
    user: { id: '1', username: 'testuser', email: 'test@example.com', isActive: true },
    token: 'test-token',
    permissions: [],
    roles: [],
    isAuthenticated: vi.fn(() => true),
    hasPermission: vi.fn(() => true),
    hasAnyPermission: vi.fn(() => true),
    hasAllPermissions: vi.fn(() => true),
    hasRole: vi.fn(() => true),
    hasAnyRole: vi.fn(() => true),
    isSuperuser: vi.fn(() => true),
    getDisplayName: vi.fn(() => 'Test User'),
    getAvatarUrl: vi.fn(() => ''),
  })),
  useThemeStore: vi.fn(() => ({ theme: 'light', setTheme: vi.fn() })),
  useUIStore: vi.fn(() => ({
    sidebarOpen: true,
    sidebarCollapsed: false,
    toggleSidebar: vi.fn(),
  })),
}));

const { spatialApi } = await import('@/api/gis/spatial');

describe('SpatialAnalysisPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const ok = {
      success: true,
      data: { result: { type: 'Polygon', coordinates: [] }, execution_time_ms: 7 },
    };
    vi.mocked(spatialApi.buffer).mockResolvedValue(ok as never);
    vi.mocked(spatialApi.intersect).mockResolvedValue(ok as never);
    vi.mocked(spatialApi.union).mockResolvedValue(ok as never);
  });

  it('缓冲区分析提交 geometry + distance + unit', async () => {
    render(<SpatialAnalysisPage />);
    fireEvent.change(screen.getByLabelText('缓冲距离'), { target: { value: '500' } });
    fireEvent.click(screen.getByRole('button', { name: '执行分析' }));
    await waitFor(() => {
      expect(spatialApi.buffer).toHaveBeenCalledWith({
        geometry: { type: 'Point', coordinates: [114.5, 38.0] },
        distance: 500,
        unit: 'meters',
      });
    });
    expect(await screen.findByText(/耗时 7ms/)).toBeTruthy();
  });

  it('交集分析提交两条几何', async () => {
    render(<SpatialAnalysisPage />);
    fireEvent.click(screen.getByRole('tab', { name: '交集' }));
    fireEvent.click(screen.getByRole('button', { name: '执行分析' }));
    await waitFor(() => {
      expect(spatialApi.intersect).toHaveBeenCalledWith({
        geometry1: { type: 'Point', coordinates: [114.5, 38.0] },
        geometry2: { type: 'Point', coordinates: [114.5, 38.0] },
      });
    });
  });

  it('并集分析把单个几何包成数组', async () => {
    render(<SpatialAnalysisPage />);
    fireEvent.click(screen.getByRole('tab', { name: '并集' }));
    fireEvent.change(screen.getByLabelText(/几何 1/), {
      target: {
        value: '[{"type":"Point","coordinates":[1,2]},{"type":"Point","coordinates":[3,4]}]',
      },
    });
    fireEvent.click(screen.getByRole('button', { name: '执行分析' }));
    await waitFor(() => {
      expect(spatialApi.union).toHaveBeenCalledWith({
        geometries: [
          { type: 'Point', coordinates: [1, 2] },
          { type: 'Point', coordinates: [3, 4] },
        ],
      });
    });
  });
});
