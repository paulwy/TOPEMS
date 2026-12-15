import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ProtectedRoute } from '../ProtectedRoute';
import { useAuth } from '@/hooks/useAuth';
import { usePermission } from '@/hooks/usePermission';
import { useRole } from '@/hooks/useRole';

vi.mock('@/hooks/useAuth', () => ({
  useAuth: vi.fn(),
}));

vi.mock('@/hooks/usePermission', () => ({
  usePermission: vi.fn(),
}));

vi.mock('@/hooks/useRole', () => ({
  useRole: vi.fn(),
}));

describe('ProtectedRoute', () => {
  beforeEach(() => {
    vi.clearAllMocks();

    vi.mocked(useAuth).mockReturnValue({
      isAuthenticated: true,
      isLoading: false,
      logout: vi.fn(),
      user: { must_change_password: false },
    } as ReturnType<typeof useAuth>);

    vi.mocked(usePermission).mockReturnValue({
      checkAnyPermission: vi.fn(() => false),
      checkAllPermissions: vi.fn(() => false),
    } as ReturnType<typeof usePermission>);

    vi.mocked(useRole).mockReturnValue({
      checkAnyRole: vi.fn(() => false),
    } as ReturnType<typeof useRole>);
  });

  it('uses a dedicated title for permission denied state', () => {
    render(
      <MemoryRouter>
        <ProtectedRoute requiredPermissions={['master-data:closed-loop:read']}>
          <div>protected content</div>
        </ProtectedRoute>
      </MemoryRouter>
    );

    expect(screen.getByRole('heading', { name: '无访问权限' })).toBeInTheDocument();
    expect(screen.getByText(/您没有访问此页面的权限/)).toBeInTheDocument();
    expect(screen.queryByText('加载中...')).not.toBeInTheDocument();
    expect(screen.queryByText('protected content')).not.toBeInTheDocument();
  });

  it('keeps the loading title while authentication is initializing', () => {
    vi.mocked(useAuth).mockReturnValue({
      isAuthenticated: false,
      isLoading: true,
      logout: vi.fn(),
      user: null,
    } as ReturnType<typeof useAuth>);

    render(
      <MemoryRouter>
        <ProtectedRoute requiredPermissions={['master-data:closed-loop:read']}>
          <div>protected content</div>
        </ProtectedRoute>
      </MemoryRouter>
    );

    expect(screen.getByText('加载中...')).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: '无访问权限' })).not.toBeInTheDocument();
  });
});
