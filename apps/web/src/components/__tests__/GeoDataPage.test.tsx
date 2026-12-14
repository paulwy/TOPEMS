import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import GeoDataPage from '../gis/GeoDataPage';

// 空间数据页：列表渲染、新建提交载荷、删除二次确认。
vi.mock('@/api/gis/geodata', () => ({
  geoDataApi: {
    list: vi.fn(),
    get: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    remove: vi.fn(),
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

const { geoDataApi } = await import('@/api/gis/geodata');

const ROWS = [
  {
    id: 'gd-1',
    tenant_id: 't-1',
    name: '厂区边界',
    data_type: 'vector',
    format: 'geojson',
    feature_count: 12,
    metadata: { source: 'cad' },
    status: 'active',
    created_at: '2026-01-02T03:04:05Z',
    updated_at: '2026-01-02T03:04:05Z',
  },
];

describe('GeoDataPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(geoDataApi.list).mockResolvedValue(ROWS as never);
    vi.mocked(geoDataApi.create).mockResolvedValue({ success: true, data: ROWS[0] } as never);
    vi.mocked(geoDataApi.remove).mockResolvedValue({ success: true, data: null } as never);
  });

  it('渲染空间数据列表', async () => {
    render(<GeoDataPage />);
    expect(await screen.findByText('厂区边界')).toBeTruthy();
    expect(screen.getByText('geojson')).toBeTruthy();
    expect(screen.getByText('12')).toBeTruthy();
    expect(geoDataApi.list).toHaveBeenCalled();
  });

  it('新建空间数据提交后端对齐的载荷', async () => {
    render(<GeoDataPage />);
    fireEvent.click(await screen.findByRole('button', { name: '新建数据' }));
    fireEvent.change(screen.getByLabelText(/名称/), { target: { value: '新数据集' } });
    fireEvent.change(screen.getByLabelText('GeoJSON'), {
      target: { value: '{"type":"FeatureCollection","features":[]}' },
    });
    fireEvent.click(screen.getByRole('button', { name: '保存' }));
    await waitFor(() => {
      expect(geoDataApi.create).toHaveBeenCalledWith({
        name: '新数据集',
        data_type: 'vector',
        format: 'geojson',
        geojson_data: { type: 'FeatureCollection', features: [] },
        metadata: undefined,
      });
    });
  });

  it('删除需二次确认', async () => {
    render(<GeoDataPage />);
    await screen.findByText('厂区边界');
    fireEvent.click(screen.getByRole('button', { name: '删除' }));
    expect(await screen.findByText('删除空间数据')).toBeTruthy();
    const buttons = screen.getAllByRole('button', { name: '删除' });
    fireEvent.click(buttons[buttons.length - 1]);
    await waitFor(() => expect(geoDataApi.remove).toHaveBeenCalledWith('gd-1'));
  });
});
