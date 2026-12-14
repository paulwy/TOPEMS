import { describe, it, expect, beforeEach } from 'vitest';
import { readStoredAuthContext } from '../authSessionPermissions';

describe('readStoredAuthContext', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('无会话时返回空用户与空权限', () => {
    expect(readStoredAuthContext()).toEqual({ user: null, permissions: [] });
  });

  it('原样保留三段码、邮件叶子码与通配码', () => {
    localStorage.setItem('user', JSON.stringify({ id: 'u1' }));
    localStorage.setItem('permissions', JSON.stringify(['im:read', 'im:mail:read', '*']));

    const { user, permissions } = readStoredAuthContext();
    expect(user).toEqual({ id: 'u1' });
    expect(permissions).toEqual(expect.arrayContaining(['im:read', 'im:mail:read', '*']));
  });

  it('动作层级继承：仅有 im:write 时展开出 im:read', () => {
    localStorage.setItem('permissions', JSON.stringify(['im:write']));

    const { permissions } = readStoredAuthContext();
    expect(permissions).toContain('im:write');
    expect(permissions).toContain('im:read');
  });

  it('user/permissions 为坏 JSON 时不抛错并回退空值', () => {
    localStorage.setItem('user', '{not-json');
    localStorage.setItem('permissions', '[');

    const ctx = readStoredAuthContext();
    expect(ctx.user).toBeNull();
    expect(ctx.permissions).toEqual([]);
  });
});
