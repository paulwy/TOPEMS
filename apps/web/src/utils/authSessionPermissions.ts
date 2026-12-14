import { getInheritedPermissions } from '@/config/permissions';
import { authLogger } from '@/utils/logger';

export interface StoredAuthUser {
  is_superuser?: boolean;
  isSuperuser?: boolean;
}

export interface StoredAuthContext {
  user: StoredAuthUser | null;
  permissions: string[];
}

/**
 * 从 localStorage 读取当前会话的用户与权限码，并做动作层级继承展开
 * （如仅有 `im:write` 时也视为具备 `im:read`），与路由守卫
 * `usePermission → hasPermissionWithInheritance` 保持同一口径。
 *
 * 权限真相源是后端登录/刷新下发的 codes；前端只做无状态的动作继承。
 * 不读取 `permission_cache`：那是 `usePermission` 的派生缓存，跨标签/跨会话
 * 可能陈旧或属于上一个用户，不能作为授权判定来源。
 */
export const readStoredAuthContext = (): StoredAuthContext => {
  let user: StoredAuthUser | null = null;
  let rawPermissions: string[] = [];

  try {
    const userStr = localStorage.getItem('user');
    const permissionsStr = localStorage.getItem('permissions');
    if (userStr) {
      user = JSON.parse(userStr) as StoredAuthUser;
    }
    if (permissionsStr) {
      rawPermissions = JSON.parse(permissionsStr) as string[];
    }
  } catch (e: unknown) {
    authLogger.error('Failed to parse auth data from localStorage:', e);
  }

  return { user, permissions: getInheritedPermissions(rawPermissions) };
};
