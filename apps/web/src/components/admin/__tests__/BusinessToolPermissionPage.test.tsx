import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import { vi } from 'vitest';
import BusinessToolPermissionPage from '@/components/admin/BusinessToolPermissionPage';

const { businessToolsApiMock } = vi.hoisted(() => ({
  businessToolsApiMock: {
    getPermission: vi.fn(),
    listTenantPermissions: vi.fn(),
    updatePermission: vi.fn(),
    bulkCreate: vi.fn(),
    importPermissions: vi.fn(),
    getRetentionPolicy: vi.fn(),
    updateRetentionPolicy: vi.fn(),
  },
}));

vi.mock('@/api/admin/businessTools', () => ({ businessToolsApi: businessToolsApiMock }));

const POLICY = {
  retention_days: 90,
  archive_enabled: true,
  archive_path: '/var/audit',
  batch_size: 500,
  cleanup_interval_hours: 24,
};

beforeEach(() => {
  businessToolsApiMock.getPermission.mockReset().mockResolvedValue({
    tenant_id: 't-1',
    user_id: 'u-1',
    role: 'admin',
    active: true,
    tool_permissions: [
      { tool: 'crm.create_lead', max_permission: 'write', allowed_operations: ['create'] },
    ],
  });
  businessToolsApiMock.updatePermission.mockReset().mockResolvedValue({
    tenant_id: 't-1',
    user_id: 'u-1',
    role: 'admin',
    active: true,
    tool_permissions: [],
  });
  businessToolsApiMock.getRetentionPolicy.mockReset().mockResolvedValue(POLICY);
  businessToolsApiMock.updateRetentionPolicy.mockReset().mockResolvedValue(POLICY);
  businessToolsApiMock.bulkCreate.mockReset().mockResolvedValue({});
  businessToolsApiMock.importPermissions.mockReset().mockResolvedValue({});
});

describe('BusinessToolPermissionPage', () => {
  it('loads a tenant/user permission via GET', async () => {
    render(<BusinessToolPermissionPage />);

    fireEvent.change(screen.getByLabelText('租户 ID'), { target: { value: 't-1' } });
    fireEvent.change(screen.getByLabelText('用户 ID'), { target: { value: 'u-1' } });
    fireEvent.click(screen.getByRole('button', { name: '加载' }));

    await waitFor(() =>
      expect(businessToolsApiMock.getPermission).toHaveBeenCalledWith('t-1', 'u-1')
    );
    expect(await screen.findByDisplayValue('crm.create_lead')).toBeInTheDocument();
  });

  it('saves the permission with tool overrides via PUT', async () => {
    render(<BusinessToolPermissionPage />);

    fireEvent.change(screen.getByLabelText('租户 ID'), { target: { value: 't-1' } });
    fireEvent.change(screen.getByLabelText('用户 ID'), { target: { value: 'u-1' } });
    fireEvent.click(screen.getByRole('button', { name: '加载' }));
    await screen.findByDisplayValue('crm.create_lead');

    // 单条权限的保存按钮在前，保留策略的保存按钮在后
    fireEvent.click(screen.getAllByRole('button', { name: '保存' })[0]);

    await waitFor(() =>
      expect(businessToolsApiMock.updatePermission).toHaveBeenCalledWith(
        't-1',
        'u-1',
        expect.objectContaining({
          tenant_id: 't-1',
          user_id: 'u-1',
          role: 'admin',
          active: true,
          tool_permissions: [
            { tool: 'crm.create_lead', max_permission: 'write', allowed_operations: ['create'] },
          ],
        })
      )
    );
  });

  it('shows the retention policy and saves positive integers', async () => {
    render(<BusinessToolPermissionPage />);

    expect(await screen.findByDisplayValue('90')).toBeInTheDocument();
    expect(screen.getByDisplayValue('/var/audit')).toBeInTheDocument();

    // 单条权限的保存按钮在前，保留策略的保存按钮在后
    const saveButtons = screen.getAllByRole('button', { name: '保存' });
    fireEvent.click(saveButtons[saveButtons.length - 1]);

    await waitFor(() =>
      expect(businessToolsApiMock.updateRetentionPolicy).toHaveBeenCalledWith({
        retention_days: 90,
        archive_enabled: true,
        archive_path: '/var/audit',
        batch_size: 500,
        cleanup_interval_hours: 24,
      })
    );
  });
});
