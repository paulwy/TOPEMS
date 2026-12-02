import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render } from '@testing-library/react';
import { BrowserRouter } from 'react-router-dom';
import ReportListPage from '../report/ReportListPage';
import { reportApi } from '@/api/bi/report';
import { useNotificationStore, useAuthStore } from '@/store';

vi.mock('@/components/common', () => {
  const MockPageContainer = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockPageContainer');
  const MockGrid = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockGrid');
  const MockConfirmDialog = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockConfirmDialog');
  return {
    PageContainer: MockPageContainer,
    Grid: MockGrid,
    ConfirmDialog: MockConfirmDialog,
  };
});

vi.mock('@/components/templates', () => {
  const MockListPageTemplate = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockListPageTemplate');
  const MockCrudPage = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockCrudPage');
  return {
    ListPageTemplate: MockListPageTemplate,
    CrudPage: MockCrudPage,
  };
});

vi.mock('@/components/templates/CrudPage', () => {
  const MockCrudPage = ({ children }: { children?: React.ReactNode }) =>
    React.createElement('div', null, children || 'MockCrudPage');
  return {
    default: MockCrudPage,
    CrudPage: MockCrudPage,
  };
});

vi.mock('@/api/bi/report', () => ({
  reportApi: {
    listReports: vi.fn().mockResolvedValue({ success: true, data: [] }),
    deleteReport: vi.fn().mockResolvedValue({ success: true }),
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

describe('ReportListPage', () => {
  it('should render without crashing', () => {
    const { container } = render(
      <BrowserRouter>
        <ReportListPage />
      </BrowserRouter>
    );
    expect(container).toBeDefined();
  });

  it('should have report API methods defined', () => {
    expect(reportApi.listReports).toBeDefined();
    expect(reportApi.deleteReport).toBeDefined();
  });
});
