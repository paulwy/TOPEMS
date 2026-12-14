import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import BaseMapPage from '../gis/BaseMapPage';
import zhGis from '@/i18n/locales/zh/gis.json';
import enGis from '@/i18n/locales/en/gis.json';

// 底图定义页：列表、新建载荷、图层新增/删除（gis.maps + gis.map_layers）。
vi.mock('@/api/gis/baseMaps', () => ({
  baseMapApi: {
    list: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    remove: vi.fn(),
    listLayers: vi.fn(),
    addLayer: vi.fn(),
    removeLayer: vi.fn(),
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

const { baseMapApi } = await import('@/api/gis/baseMaps');

const MAPS = [
  {
    id: 'map-1',
    tenant_id: 't-1',
    name: '厂区底图',
    code: 'FACTORY_MAIN',
    description: '主底图',
    map_type: '2d',
    projection: 'EPSG:4326',
    zoom_level: 15,
    status: 'active',
    created_at: '2026-01-02T03:04:05Z',
    updated_at: '2026-01-02T03:04:05Z',
  },
];

const LAYERS = [
  {
    id: 'layer-1',
    tenant_id: 't-1',
    map_id: 'map-1',
    name: '管网点位',
    layer_type: 'vector',
    source_type: 'url',
    source_url: 'https://cdn.example.com/pipeline.geojson',
    visible: true,
    z_index: 3,
    created_at: '2026-01-02T03:04:05Z',
    updated_at: '2026-01-02T03:04:05Z',
  },
];

describe('BaseMapPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(baseMapApi.list).mockResolvedValue(MAPS as never);
    vi.mocked(baseMapApi.create).mockResolvedValue({ success: true, data: MAPS[0] } as never);
    vi.mocked(baseMapApi.listLayers).mockResolvedValue(LAYERS as never);
    vi.mocked(baseMapApi.addLayer).mockResolvedValue({ success: true, data: LAYERS[0] } as never);
    vi.mocked(baseMapApi.removeLayer).mockResolvedValue({ success: true, data: null } as never);
  });

  it('渲染底图列表', async () => {
    render(<BaseMapPage />);
    expect(await screen.findByText('厂区底图')).toBeTruthy();
    expect(screen.getByText('FACTORY_MAIN')).toBeTruthy();
    expect(baseMapApi.list).toHaveBeenCalled();
  });

  it('副标题使用业务文案且不暴露物理表名', () => {
    expect(zhGis['gis.base_map_page.subtitle']).toBe(
      '维护底图基础信息、投影、中心点、范围与图层配置'
    );
    expect(enGis['gis.base_map_page.subtitle']).toBe(
      'Manage base map settings, projections, center, bounds, and layers'
    );
    expect(zhGis['gis.base_map_page.subtitle']).not.toMatch(/gis\.(maps|map_layers)/);
    expect(enGis['gis.base_map_page.subtitle']).not.toMatch(/gis\.(maps|map_layers)/);
  });

  it('新建底图提交 POST /maps/create 载荷', async () => {
    render(<BaseMapPage />);
    fireEvent.click(await screen.findByRole('button', { name: '新建底图' }));
    const nameField = screen.getAllByLabelText(/名称/)[0];
    fireEvent.change(nameField, { target: { value: '二号底图' } });
    fireEvent.change(screen.getAllByLabelText(/编码/)[0], { target: { value: 'FACTORY_2' } });
    fireEvent.click(screen.getByRole('button', { name: '保存' }));
    await waitFor(() => {
      expect(baseMapApi.create).toHaveBeenCalledWith({
        name: '二号底图',
        code: 'FACTORY_2',
        description: undefined,
        map_type: '2d',
        projection: 'EPSG:4326',
        center: undefined,
        bounds: undefined,
        zoom_level: undefined,
      });
    });
  });

  it('图层弹窗加载并新增/删除图层', async () => {
    render(<BaseMapPage />);
    await screen.findByText('厂区底图');
    fireEvent.click(screen.getByRole('button', { name: '图层' }));
    expect(await screen.findByText('管网点位')).toBeTruthy();
    expect(baseMapApi.listLayers).toHaveBeenCalledWith('map-1');

    fireEvent.change(screen.getByLabelText('图层名称'), { target: { value: '热力层' } });
    fireEvent.click(screen.getByRole('button', { name: '添加图层' }));
    await waitFor(() => {
      expect(baseMapApi.addLayer).toHaveBeenCalledWith('map-1', {
        name: '热力层',
        layer_type: 'vector',
        source_type: 'url',
        source_url: undefined,
        opacity: undefined,
        z_index: undefined,
        visible: true,
      });
    });

    fireEvent.click(screen.getByRole('button', { name: '删除图层' }));
    const buttons = screen.getAllByRole('button', { name: '删除图层' });
    fireEvent.click(buttons[buttons.length - 1]);
    await waitFor(() => {
      expect(baseMapApi.removeLayer).toHaveBeenCalledWith('map-1', 'layer-1');
    });
  });
});
