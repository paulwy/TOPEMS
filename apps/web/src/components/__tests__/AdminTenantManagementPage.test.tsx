import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import { BrowserRouter } from 'react-router-dom';
import TenantManagementPage from '../admin/TenantManagementPage';
import { tenantApi } from '@/api/tenant';
import { useNotificationStore, useAuthStore } from '@/store';

vi.hoisted(() => {
  const storage = {
    getItem: vi.fn(() => null),
    setItem: vi.fn(),
    removeItem: vi.fn(),
    clear: vi.fn(),
    key: vi.fn(() => null),
    length: 0,
  };

  Object.defineProperty(globalThis, 'localStorage', {
    value: storage,
    configurable: true,
  });
});

vi.mock('@/api/tenant', () => ({
  tenantApi: {
    listTenants: vi.fn().mockResolvedValue({
      success: true,
      data: {
        items: [
          {
            id: 't-1',
            name: '示范租户',
            code: 'demo',
            slug: 'demo',
            tenant_type: 'standard',
            plan: 'basic',
            license_type: 'standard',
            status: 'active',
            quota_users: 10,
            created_at: '2026-01-01T00:00:00Z',
          },
        ],
        total: 1,
        page: 1,
        pageSize: 10,
      },
    }),
    createTenant: vi.fn(),
    updateTenant: vi.fn(),
    deleteTenant: vi.fn(),
    suspendTenant: vi.fn(),
    activateTenant: vi.fn(),
    onboardTenant: vi
      .fn()
      .mockResolvedValue({ success: true, data: { tenant: {}, admin_user_id: 'u-1' } }),
    listTenantModules: vi.fn().mockResolvedValue({
      success: true,
      data: [
        {
          id: 'm-1',
          tenant_id: 't-1',
          module_code: 'mes',
          module_name: '制造执行',
          tier: 'basic',
          is_active: true,
          activated_at: '2026-01-01T00:00:00Z',
        },
        {
          id: 'm-2',
          tenant_id: 't-1',
          module_code: 'wms',
          module_name: '仓储管理',
          tier: 'basic',
          is_active: false,
          activated_at: '2026-01-01T00:00:00Z',
        },
      ],
    }),
    activateTenantModule: vi.fn().mockResolvedValue({ success: true, data: {} }),
    deactivateTenantModule: vi.fn().mockResolvedValue({ success: true, data: {} }),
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

describe('AdminTenantManagementPage', () => {
  it('should render without crashing', () => {
    const { container } = render(
      <BrowserRouter>
        <TenantManagementPage />
      </BrowserRouter>
    );
    expect(container).toBeDefined();
  });

  it('onboards a tenant with admin credentials via /tenant/onboard', async () => {
    render(
      <BrowserRouter>
        <TenantManagementPage />
      </BrowserRouter>
    );
    fireEvent.click(await screen.findByText('开通租户'));
    await screen.findByText('开通租户（含管理员）');

    fireEvent.change(screen.getByLabelText(/租户名称/), { target: { value: '新租户' } });
    fireEvent.change(screen.getByLabelText(/租户编码/), { target: { value: 'newco' } });
    fireEvent.change(screen.getByLabelText(/管理员用户名/), { target: { value: 'admin2' } });
    fireEvent.change(screen.getByLabelText(/管理员邮箱/), { target: { value: 'a@b.com' } });
    fireEvent.change(screen.getByLabelText(/管理员初始密码/), { target: { value: 'P@ssw0rd!' } });

    fireEvent.click(screen.getByRole('button', { name: '开通' }));

    await waitFor(() => {
      expect(tenantApi.onboardTenant).toHaveBeenCalledWith(
        expect.objectContaining({
          name: '新租户',
          code: 'newco',
          admin_username: 'admin2',
          admin_email: 'a@b.com',
          admin_password: 'P@ssw0rd!',
        })
      );
    });
  });

  it('lists tenant modules and toggles activation', async () => {
    render(
      <BrowserRouter>
        <TenantManagementPage />
      </BrowserRouter>
    );
    await waitFor(() => expect(screen.getByText('示范租户')).toBeInTheDocument());

    fireEvent.click(screen.getByText('模块'));
    await waitFor(() => expect(tenantApi.listTenantModules).toHaveBeenCalledWith('t-1'));
    await screen.findByText('制造执行');

    fireEvent.click(screen.getAllByText('停用')[0]);
    await waitFor(() =>
      expect(tenantApi.deactivateTenantModule).toHaveBeenCalledWith('t-1', 'mes')
    );
  });

  it('should have tenant management API methods', async () => {
    render(
      <BrowserRouter>
        <TenantManagementPage />
      </BrowserRouter>
    );
    expect(tenantApi.listTenants).toBeDefined();
    expect(tenantApi.createTenant).toBeDefined();
    expect(tenantApi.updateTenant).toBeDefined();
    expect(tenantApi.deleteTenant).toBeDefined();
    expect(tenantApi.suspendTenant).toBeDefined();
    expect(tenantApi.activateTenant).toBeDefined();
  });
});
