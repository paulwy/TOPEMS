import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook } from '@testing-library/react';

import usePermission from '../usePermission';

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({
    user: { id: 'u1', is_superuser: false, permissions: [] },
    permissions: mockPermissions,
    hasPermission: (code: string) => mockPermissions.includes(code),
    hasAnyPermission: (codes: string[]) => codes.some((c) => mockPermissions.includes(c)),
    hasAllPermissions: (codes: string[]) => codes.every((c) => mockPermissions.includes(c)),
  }),
}));

let mockPermissions: string[] = [];

vi.mock('@/config/permissions', () => ({
  getInheritedPermissions: (perms: string[]) => perms,
  hasPermissionWithInheritance: (perms: string[], code: string) => perms.includes(code),
  getPermissionsByGroup: () => [],
}));

describe('usePermission 权限码兼容层（P3）', () => {
  beforeEach(() => {
    mockPermissions = [];
    localStorage.clear();
  });

  it('拥有 :read 权限时，:view 引用可通过等价回退命中', () => {
    mockPermissions = ['crm:dashboard:read', 'finance:account:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('crm:dashboard:read')).toBe(true);
    // 历史前端引用写法：:view 不存在于权限表，回退到 :read 判定
    expect(result.current.checkPermission('crm:dashboard:view')).toBe(true);
    expect(result.current.checkPermission('finance:account:view')).toBe(true);
  });

  it('没有对应 :read 权限时仍拒绝，不会放宽', () => {
    mockPermissions = ['crm:dashboard:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('mes:dashboard:view')).toBe(false);
    expect(result.current.checkPermission('crm:work_order:view')).toBe(false);
  });

  it('非 :view 的权限码行为不变', () => {
    mockPermissions = ['crm:dashboard:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('crm:dashboard:write')).toBe(false);
    expect(result.current.checkPermission('crm:dashboard:read')).toBe(true);
    expect(result.current.checkPermission('crm')).toBe(false);
  });

  it('checkAnyPermission / checkAllPermissions 同样支持 :view 回退', () => {
    mockPermissions = ['ai:dashboard:read', 'bi:dashboard:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkAnyPermission(['ai:dashboard:view', 'erp:dashboard:view'])).toBe(
      true
    );
    expect(result.current.checkAllPermissions(['ai:dashboard:view', 'bi:dashboard:view'])).toBe(
      true
    );
    // all 中任一项无权限 → false
    expect(result.current.checkAllPermissions(['ai:dashboard:view', 'qms:dashboard:view'])).toBe(
      false
    );
  });

  it('仅有细粒度 OA 权限时可进入 OA 模块（BUG-015）', () => {
    mockPermissions = ['oa:announcement:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.canAccessModule('oa')).toBe(true);
    expect(result.current.canAccessModule('crm')).toBe(false);
    expect(result.current.canAccessModule('oa2')).toBe(false);
  });

  it('仅有 master-data 细粒度权限时可进入 Master 模块（BUG-011）', () => {
    mockPermissions = ['master-data:governance:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.canAccessModule('master')).toBe(true);
    expect(result.current.canAccessModule('oa')).toBe(false);
  });

  it('无任何权限时不放行', () => {
    mockPermissions = [];
    const { result } = renderHook(() => usePermission());
    expect(result.current.checkPermission('crm:dashboard:view')).toBe(false);
  });

  it('租户管理员凭 tenant:iam:* 命中 IAM 平台码入口（2026-12-30 别名）', () => {
    mockPermissions = ['tenant:iam:user:read', 'tenant:iam:role:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('iam:user:read')).toBe(true);
    expect(result.current.checkPermission('iam:role:read')).toBe(true);
    // 模块入口按 iam:dashboard:read 声明，任一租户域码即可进入
    expect(result.current.checkPermission('iam:dashboard:read')).toBe(true);
    expect(result.current.checkAnyPermission(['iam:user:read', 'iam:dashboard:read'])).toBe(true);
    // 平台专属 IAM 码不在别名表内，仍然拒绝
    expect(result.current.checkPermission('iam:permission:read')).toBe(false);
    expect(result.current.checkPermission('iam:resource_acl:read')).toBe(false);
    expect(result.current.checkPermission('iam:structure:read')).toBe(false);
  });

  it('只有租户角色码时，用户管理入口不应被连带放行', () => {
    mockPermissions = ['tenant:iam:role:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('iam:role:read')).toBe(true);
    expect(result.current.checkPermission('iam:dashboard:read')).toBe(true);
    expect(result.current.checkPermission('iam:user:read')).toBe(false);
  });

  it('平台管理员代码行为不变（无租户码也命中原码）', () => {
    mockPermissions = ['iam:user:read', 'iam:role:read', 'iam:dashboard:read'];
    const { result } = renderHook(() => usePermission());

    expect(result.current.checkPermission('iam:user:read')).toBe(true);
    expect(result.current.checkPermission('tenant:iam:user:read')).toBe(false);
  });
});
