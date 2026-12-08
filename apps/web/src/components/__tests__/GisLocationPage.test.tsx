import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import GisLocationPage from '../gis/GisLocationPage';

// 地点库页：列表、关键字搜索、新建载荷、删除二次确认。
vi.mock('@/api/gis/locations', () => ({
  locationApi: {
    list: vi.fn(),
    search: vi.fn(),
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

const { locationApi } = await import('@/api/gis/locations');

const ROWS = [
  {
    id: 'loc-1',
    tenant_id: 't-1',
    name: '一号车间',
    code: 'WS-01',
    location_type: 'workshop',
    position: { type: 'Point', coordinates: [114.5, 38.0] },
    address: '厂区东侧',
    status: 'active',
    created_at: '2026-01-02T03:04:05Z',
    updated_at: '2026-01-02T03:04:05Z',
  },
];

describe('GisLocationPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(locationApi.list).mockResolvedValue(ROWS as never);
    vi.mocked(locationApi.search).mockResolvedValue(ROWS as never);
    vi.mocked(locationApi.create).mockResolvedValue({ success: true, data: ROWS[0] } as never);
    vi.mocked(locationApi.remove).mockResolvedValue({ success: true, data: null } as never);
  });

  it('渲染地点列表', async () => {
    render(<GisLocationPage />);
    expect(await screen.findByText('一号车间')).toBeTruthy();
    expect(screen.getByText('WS-01')).toBeTruthy();
    expect(locationApi.list).toHaveBeenCalled();
  });

  it('输入关键字后走 POST /locations/search', async () => {
    render(<GisLocationPage />);
    await screen.findByText('一号车间');
    fireEvent.change(screen.getByLabelText('按名称/编码搜索'), { target: { value: '车间' } });
    await waitFor(() => {
      expect(locationApi.search).toHaveBeenCalledWith({ query: '车间' });
    });
  });

  it('新建地点提交 POST /locations/create 载荷', async () => {
    render(<GisLocationPage />);
    fireEvent.click(await screen.findByRole('button', { name: '新建地点' }));
    const dialog = screen.getByRole('dialog');
    fireEvent.change(within(dialog).getAllByLabelText(/名称/)[0], {
      target: { value: '三号仓库' },
    });
    fireEvent.change(within(dialog).getByLabelText('地址'), { target: { value: '厂区北侧' } });
    fireEvent.click(screen.getByRole('button', { name: '保存' }));
    await waitFor(() => {
      expect(locationApi.create).toHaveBeenCalledWith({
        name: '三号仓库',
        code: undefined,
        location_type: 'building',
        position: { type: 'Point', coordinates: [114.5, 38.0] },
        address: '厂区北侧',
        description: undefined,
      });
    });
  });

  it('删除地点需二次确认', async () => {
    render(<GisLocationPage />);
    await screen.findByText('一号车间');
    fireEvent.click(screen.getByRole('button', { name: '删除' }));
    const buttons = screen.getAllByRole('button', { name: '删除' });
    fireEvent.click(buttons[buttons.length - 1]);
    await waitFor(() => expect(locationApi.remove).toHaveBeenCalledWith('loc-1'));
  });
});
