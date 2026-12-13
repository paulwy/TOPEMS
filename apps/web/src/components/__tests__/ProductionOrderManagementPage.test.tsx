import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import { BrowserRouter } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import ProductionOrderManagementPage from '../mes/ProductionOrderManagementPage';
import { mesApi } from '@/api/mes';
import { useNotificationStore, useAuthStore } from '@/store';
import i18n from '@/i18n';

const mesMocks = vi.hoisted(() => ({
  ordersList: vi.fn(),
}));

const queryClient = new QueryClient();

vi.mock('@/api/mes', () => ({
  mesApi: {
    productionOrders: {
      list: vi
        .fn()
        .mockResolvedValue({ success: true, data: { data: [], pagination: { total: 0 } } }),
      create: vi.fn(),
      update: vi.fn(),
      delete: vi.fn(),
      get: vi.fn(),
    },
    orders: {
      list: mesMocks.ordersList,
      create: vi.fn(),
      update: vi.fn(),
      delete: vi.fn(),
      release: vi.fn(),
      start: vi.fn(),
      complete: vi.fn(),
      cancel: vi.fn(),
    },
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: vi.fn(() => ({
    notifications: [],
    addNotification: vi.fn(),
    removeNotification: vi.fn(),
    clearNotifications: vi.fn(),
  })),
  useAuthStore: vi.fn(() => ({
    user: { id: '1', username: 'testuser', email: 'test@example.com', isActive: true },
    token: 'test-token',
    permissions: [],
    roles: [],
    setUser: vi.fn(),
    setToken: vi.fn(),
    setPermissions: vi.fn(),
    setRoles: vi.fn(),
    clearAuth: vi.fn(),
    updateUser: vi.fn(),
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
  useThemeStore: vi.fn(() => ({
    theme: 'light',
    setTheme: vi.fn(),
  })),
  useUIStore: vi.fn(() => ({
    sidebarOpen: true,
    sidebarCollapsed: false,
    toggleSidebar: vi.fn(),
    setSidebarOpen: vi.fn(),
    toggleSidebarCollapsed: vi.fn(),
    setSidebarCollapsed: vi.fn(),
  })),
  useWorkflowStore: vi.fn(() => ({
    currentTaskId: null,
    taskStatus: 'pending',
    setCurrentTaskId: vi.fn(),
    setTaskStatus: vi.fn(),
    completeTask: vi.fn(),
  })),
  useModuleLoadingStore: vi.fn(() => ({
    modules: {},
    loading: false,
    progress: 0,
    loadModule: vi.fn(),
    setModuleState: vi.fn(),
    reset: vi.fn(),
  })),
  useShortcutsStore: vi.fn(() => ({
    shortcuts: [],
    addShortcut: vi.fn(),
    removeShortcut: vi.fn(),
    updateShortcut: vi.fn(),
  })),
  useNotificationSettingsStore: vi.fn(() => ({
    settings: {},
    updateSettings: vi.fn(),
  })),
  useBIStore: vi.fn(() => ({
    summary: null,
    development: null,
    quality: null,
    production: null,
    laboratory: null,
    loading: false,
    error: null,
    fetchData: vi.fn(),
    clearData: vi.fn(),
  })),
  useAuth: vi.fn(() => ({
    user: { id: '1', username: 'testuser', email: 'test@example.com', isActive: true },
    token: 'test-token',
    permissions: [],
    roles: [],
  })),
  useTheme: vi.fn(() => ({ theme: 'light' })),
  useSidebarOpen: vi.fn(() => true),
  useSidebarCollapsed: vi.fn(() => false),
  useToggleSidebar: vi.fn(),
  useSetSidebarOpen: vi.fn(),
  useToggleSidebarCollapsed: vi.fn(),
  useSetSidebarCollapsed: vi.fn(),
}));

describe('ProductionOrderManagementPage', () => {
  beforeEach(() => {
    mesMocks.ordersList.mockReset();
  });

  it('renders dedicated status summary labels instead of stale page keys', async () => {
    mesMocks.ordersList.mockResolvedValue({
      success: true,
      data: {
        orders: [
          { id: '1', order_no: 'MO-1', status: 'pending' },
          { id: '2', order_no: 'MO-2', status: 'released' },
          { id: '3', order_no: 'MO-3', status: 'in_progress' },
          { id: '4', order_no: 'MO-4', status: 'completed' },
        ],
        total: 4,
      },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <ProductionOrderManagementPage />
        </BrowserRouter>
      </QueryClientProvider>
    );

    const expectStatCard = async (label: string, value: string) => {
      const labelNodes = await screen.findAllByText(label);
      const labelNode = labelNodes.find((node) => node.parentElement?.textContent?.includes(value));
      expect(labelNode).toBeTruthy();
    };

    await expectStatCard(i18n.t('mes.production_order_management_page.stat_pending'), '1');
    await expectStatCard(i18n.t('mes.production_order_management_page.stat_released'), '1');
    await expectStatCard(i18n.t('mes.production_order_management_page.stat_in_progress'), '1');
    await expectStatCard(i18n.t('mes.production_order_management_page.stat_completed'), '1');
    await expectStatCard(i18n.t('mes.production_order_management_page.stat_total'), '4');
    expect(
      screen.queryByText(i18n.t('pages.production_order_management_page.k0'))
    ).not.toBeInTheDocument();
  });

  it('should render without crashing', () => {
    const { container } = render(
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <ProductionOrderManagementPage />
        </BrowserRouter>
      </QueryClientProvider>
    );
    expect(container).toBeDefined();
  });

  it('should have production order API methods defined', () => {
    expect(mesApi.productionOrders.list).toBeDefined();
    expect(mesApi.productionOrders.create).toBeDefined();
    expect(mesApi.productionOrders.get).toBeDefined();
    expect(mesApi.productionOrders.update).toBeDefined();
  });
});
