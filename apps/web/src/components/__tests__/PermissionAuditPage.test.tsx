import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import PermissionAuditPage from '../admin/PermissionAuditPage';
import { permissionAuditApi } from '@/api/admin/permissionAudit';

// PermissionAuditPage：4 useQuery（按 queryKey[1] 区分）+ tabs（permissionChanges/accessControl）
// + 2 个 ListPageTemplate（templates 路径）+ stats 卡（headerContent）+ refresh/export 动作——按真实行为断言
vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
    exists: () => true,
  },
}));

const storeMock = vi.hoisted(() => ({ addNotification: vi.fn() }));

// 本页 useNotificationStore 为 selector 式调用（(state) => state.addNotification）
vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: typeof storeMock) => unknown) => selector(storeMock),
}));

const loggerErrorMock = vi.hoisted(() => vi.fn());

vi.mock('@/utils/logger', async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return {
    ...actual,
    apiLogger: { error: loggerErrorMock },
  };
});

// useDebounce 直通（避免 300ms 定时器）
vi.mock('@topems/shared-hooks', () => ({
  useDebounce: (value: string) => value,
}));

const refetchMocks = {
  changes: vi.fn(),
  logs: vi.fn(),
  changeStats: vi.fn(),
  accessStats: vi.fn(),
};

const accessStatsData = vi.hoisted(() => ({
  current: { total: 50, success: 48, denied: 2 },
}));

// 部分 mock：4 useQuery 按 queryKey[1] 标识区分
vi.mock('@tanstack/react-query', async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return {
    ...actual,
    useQuery: (opts: { queryKey: string[]; queryFn: () => unknown }) => {
      const key = String(opts.queryKey[1] ?? '');
      if (key.includes('permission_changes_base')) {
        return {
          data: {
            items: [
              {
                id: 'pc-1',
                source: 'permission_audit_logs',
                action: 'role_assignment',
                username: '张工',
                details: { old_value: 'viewer', new_value: 'admin' },
                ip_address: '10.0.0.9',
                created_at: '2026-10-25T00:00:00Z',
              },
            ],
            total: 1,
          },
          refetch: refetchMocks.changes,
          isError: false,
          isLoading: false,
        };
      }
      if (key.includes('access_logs_base')) {
        return {
          data: {
            items: [
              {
                id: 'al-1',
                source: 'audit_logs',
                action: 'order.update',
                username: '李工',
                entity_type: 'order',
                entity_id: '8f14e45f-ceea-467f-a8e0-1d0b2d6d7c11',
                ip_address: '10.0.0.1',
                success: true,
                created_at: '2026-10-25T00:00:00Z',
              },
            ],
            total: 1,
          },
          refetch: refetchMocks.logs,
          isError: false,
          isLoading: false,
        };
      }
      if (key.includes('permission_change_stats')) {
        return {
          data: {
            total_changes: 10,
            today_changes: 2,
            role_changes: 1,
            permission_changes: 1,
          },
          refetch: refetchMocks.changeStats,
        };
      }
      return { data: accessStatsData.current, refetch: refetchMocks.accessStats };
    },
  };
});

const mockListPage = vi.hoisted(() => vi.fn());

vi.mock('@/components/templates', () => {
  const MockListPage = (props: Record<string, unknown>) => {
    mockListPage(props);
    return <div data-testid='list-page-template'>list-page-template</div>;
  };
  return { ListPageTemplate: MockListPage };
});

vi.mock('@/api/admin/permissionAudit', () => ({
  permissionAuditApi: {
    listPermissionChanges: vi
      .fn()
      .mockResolvedValue({ success: true, data: { items: [], total: 0 } }),
    listAccessLogs: vi.fn().mockResolvedValue({ success: true, data: { items: [], total: 0 } }),
    getPermissionChangeStats: vi.fn().mockResolvedValue({ success: true, data: null }),
    getAccessControlStats: vi.fn().mockResolvedValue({ success: true, data: null }),
    exportPermissionChanges: vi.fn().mockResolvedValue(new Blob()),
    exportAccessLogs: vi.fn().mockResolvedValue(new Blob()),
  },
}));

describe('PermissionAuditPage（4 useQuery + tabs + 2 ListPageTemplate + stats）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    accessStatsData.current = { total: 50, success: 48, denied: 2 };
    // jsdom 无 createObjectURL
    window.URL.createObjectURL = vi.fn(() => 'blob:mock');
    window.URL.revokeObjectURL = vi.fn();
  });

  it('默认 permissionChanges tab：ListPageTemplate（title/columns/data/pagination/actions 2）', () => {
    render(<PermissionAuditPage />);

    expect(screen.getAllByTestId('list-page-template').length).toBeGreaterThan(0);
    const props = mockListPage.mock.calls.at(-1)[0];
    expect(props.title).toBe('admin.permission_audit_page.title');
    expect(props.data).toHaveLength(1);
    expect(props.pagination).toEqual(expect.objectContaining({ page: 1, pageSize: 20, total: 1 }));
    expect(props.actions).toHaveLength(2);
    expect(props.searchable).toBe(true);
  });

  it('权限变更列按后端真实字段渲染（action/operator/old_value/new_value）', () => {
    render(<PermissionAuditPage />);
    const props = mockListPage.mock.calls.at(-1)[0];

    const row = {
      id: 'pc-1',
      action: 'role_assignment',
      username: '张工',
      details: { old_value: 'viewer', new_value: 'admin' },
      ip_address: '10.0.0.9',
      created_at: '2026-10-25T00:00:00Z',
    };

    const actionCol = props.columns.find((c: { id: string }) => c.id === 'action');
    expect(actionCol.render(row)).not.toBeNull();
    const oldCol = props.columns.find((c: { id: string }) => c.id === 'old_value');
    expect(oldCol.render(row).props.children).toBe('viewer');
    const newCol = props.columns.find((c: { id: string }) => c.id === 'new_value');
    expect(newCol.render(row).props.children).toBe('admin');
    const operatorCol = props.columns.find((c: { id: string }) => c.id === 'operator');
    expect(operatorCol.render(row)).not.toBeNull();
  });

  it('headerContent 渲染 tabs + stats 卡（点击可切换 accessControl）', () => {
    render(<PermissionAuditPage />);
    const props = mockListPage.mock.calls.at(-1)[0];

    // headerContent 为 JSX（stats 卡 + tabs 按钮）
    const { getByText } = render(<>{props.headerContent}</>);
    expect(getByText('admin.permission_audit_page.permission_change_stats')).toBeInTheDocument();

    // 点击 access tab → 页面 activeTab 切换 → 第二 ListPageTemplate（key=accessControl）
    fireEvent.click(getByText('admin.permission_audit_page.access_control_tab'));
    const accessProps = mockListPage.mock.calls.at(-1)[0];
    const resourceCol = accessProps.columns.find((c: { id: string }) => c.id === 'entity_type');
    expect(resourceCol.render({ entity_type: 'order' }).props.children).toBe('order');
    const successCol = accessProps.columns.find((c: { id: string }) => c.id === 'success');
    expect(successCol.render({ success: false })).not.toBeNull();
  });

  it('访问统计兼容 audit_logs 实际字段，缺失指标显示占位符而不是空 h4', () => {
    accessStatsData.current = {
      total_logs: 19835,
      today_total: 267,
      allowed: 16978,
      denied: 2857,
      success_rate: 0.8559616838921099,
      trend: [],
    };

    render(<PermissionAuditPage />);
    const props = mockListPage.mock.calls.at(-1)[0];
    const { container } = render(<>{props.headerContent}</>);

    const values = Array.from(container.querySelectorAll('h4')).map((node) =>
      (node.textContent || '').replace(/,/g, '')
    );
    expect(values).toEqual(expect.arrayContaining(['19835', '267', '-', '2857']));
    expect(container.querySelector('h4:empty')).toBeNull();
  });

  it('refresh 动作（permissionChanges tab）触发 changes + changeStats refetch', () => {
    render(<PermissionAuditPage />);
    const props = mockListPage.mock.calls.at(-1)[0];

    props.actions[0].onClick();
    expect(refetchMocks.changes).toHaveBeenCalled();
    expect(refetchMocks.changeStats).toHaveBeenCalled();
    // access 相关不触发（enabled=false + 分支不包含）
    expect(refetchMocks.logs).not.toHaveBeenCalled();
  });

  it('export 动作（permissionChanges tab）调 exportPermissionChanges + addNotification', async () => {
    render(<PermissionAuditPage />);
    const props = mockListPage.mock.calls.at(-1)[0];

    await props.actions[1].onClick();
    expect(permissionAuditApi.exportPermissionChanges).toHaveBeenCalledWith({ format: 'csv' });
    expect(storeMock.addNotification).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'success' })
    );
  });
});
