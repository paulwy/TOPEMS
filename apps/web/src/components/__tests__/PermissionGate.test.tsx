import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ModuleGate } from '../PermissionGate';

const checkAnyPermission = vi.fn();
const checkAllPermissions = vi.fn();
const canAccessModule = vi.fn();
const canWriteModule = vi.fn();
const canDeleteModule = vi.fn();
const canAdminModule = vi.fn();

vi.mock('@/hooks/usePermission', () => ({
  usePermission: () => ({
    checkAnyPermission,
    checkAllPermissions,
    canAccessModule,
    canWriteModule,
    canDeleteModule,
    canAdminModule,
  }),
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
  },
}));

describe('ModuleGate', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('优先使用路由声明的资源级权限，避免模块 admin 码误杀', () => {
    checkAnyPermission.mockReturnValue(true);
    canAdminModule.mockReturnValue(false);

    render(
      <ModuleGate
        module='bi'
        action='admin'
        permissions={['bi:dashboard:admin']}
      >
        权限管理页
      </ModuleGate>
    );

    expect(screen.getByText('权限管理页')).toBeInTheDocument();
    expect(checkAnyPermission).toHaveBeenCalledWith(['bi:dashboard:admin']);
    expect(canAdminModule).not.toHaveBeenCalled();
  });

  it('requireAllPermissions 时使用全部权限校验', () => {
    checkAllPermissions.mockReturnValue(true);
    canAdminModule.mockReturnValue(false);

    render(
      <ModuleGate
        module='bi'
        action='admin'
        permissions={['bi:dashboard:admin', 'bi:dashboard:read']}
        requireAllPermissions
      >
        权限管理页
      </ModuleGate>
    );

    expect(screen.getByText('权限管理页')).toBeInTheDocument();
    expect(checkAllPermissions).toHaveBeenCalledWith(['bi:dashboard:admin', 'bi:dashboard:read']);
    expect(checkAnyPermission).not.toHaveBeenCalled();
  });

  it('未传精确权限时保持模块动作校验', () => {
    canAdminModule.mockReturnValue(true);

    render(
      <ModuleGate
        module='bi'
        action='admin'
      >
        权限管理页
      </ModuleGate>
    );

    expect(screen.getByText('权限管理页')).toBeInTheDocument();
    expect(canAdminModule).toHaveBeenCalledWith('bi');
  });

  it('精确权限不足时渲染 fallback', () => {
    checkAnyPermission.mockReturnValue(false);

    render(
      <ModuleGate
        module='bi'
        action='admin'
        permissions={['bi:dashboard:admin']}
        fallback={<div>无权限提示</div>}
      >
        权限管理页
      </ModuleGate>
    );

    expect(screen.getByText('无权限提示')).toBeInTheDocument();
    expect(screen.queryByText('权限管理页')).not.toBeInTheDocument();
  });
});
