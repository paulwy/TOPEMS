import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import ProtectedRouteWrapper from '../ProtectedRouteWrapper';
import type { RouteConfig } from '../../routes';

const mockModuleGate = vi.fn(({ children }: { children: React.ReactNode }) => (
  <div data-testid='module-gate'>{children}</div>
));

vi.mock('../PermissionGate', () => ({
  ModuleGate: (props: unknown) => mockModuleGate(props),
}));

vi.mock('../auth/ProtectedRoute', () => ({
  ProtectedRoute: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));

vi.mock('../../layouts/GlobalLayoutV3', () => ({
  GlobalLayoutV3: ({ children }: { children: React.ReactNode }) => (
    <div data-testid='global-layout'>{children}</div>
  ),
}));

describe('ProtectedRouteWrapper', () => {
  it('把路由 requiredPermissions 传给 ModuleGate', () => {
    const route = {
      path: '/bi/permission',
      module: 'bi',
      action: 'admin',
      requiredPermissions: ['bi:dashboard:admin'],
    } as unknown as RouteConfig;

    render(
      <ProtectedRouteWrapper route={route}>
        <div>BI 权限页</div>
      </ProtectedRouteWrapper>
    );

    expect(mockModuleGate).toHaveBeenCalledTimes(1);
    expect(mockModuleGate.mock.calls[0][0]).toMatchObject({
      module: 'bi',
      action: 'admin',
      permissions: ['bi:dashboard:admin'],
    });
    expect(screen.getByTestId('global-layout')).toBeInTheDocument();
    expect(screen.getByText('BI 权限页')).toBeInTheDocument();
  });
});
