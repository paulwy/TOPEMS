import { useAuth } from './useAuth';
import { useCallback, useMemo, useEffect, useState, useRef } from 'react';
import {
  getInheritedPermissions,
  hasPermissionWithInheritance,
  getPermissionsByGroup,
  type ModuleCode,
} from '@/config/permissions';
import { logger } from '@/utils/logger';

const PERMISSION_CACHE_KEY = 'permission_cache';
const CACHE_TTL = 5 * 60 * 1000;

const MODULE_PERMISSION_NAMESPACES: Record<string, string[]> = {
  master: ['master', 'master-data'],
  'master-data': ['master-data', 'master'],
};

const hasModuleScopedPermission = (userPermissions: string[], module: string): boolean => {
  const namespaces = MODULE_PERMISSION_NAMESPACES[module] ?? [module];
  return userPermissions.some((permission) =>
    namespaces.some(
      (namespace) => permission === namespace || permission.startsWith(`${namespace}:`)
    )
  );
};

/**
 * P3 权限码兼容层（2026-11-06）：
 * 历史前端引用存在 `*:*:view` 与后端校验 / DB 授权实码 `*:*:read` 不一致的情况
 * （如 crm:dashboard:view、finance:account:view），按原码检查会恒假，导致菜单/按钮被误隐藏。
 * 这里对 `:view` 做等价 action 回退（先原码、后 `:read`），原引用保持不变，
 * 待后端权限表与 DB 授权收敛后再统一（登记于整改计划 P3）。
 */
/**
 * 租户域 IAM 别名（2026-12-30）：
 * 后端 IAM 端点对租户管理员放行的是 tenant:iam:*（routes/iam.rs:9-14），
 * 但菜单/导航/路由声明仍是平台码 iam:user:read、iam:role:read、iam:dashboard:read。
 * 这里做「平台码 → 租户域码」单向等价：租户管理员凭 tenant:iam:* 命中入口，
 * 平台侧行为不变（原码优先，命中任一并列即真，不反向放大权限）。
 * 菜单可见性由后端 /menus 按同一口径裁剪（迁移 20261230092258 改 permissions 数组），
 * 两端口径必须同源，改这里时同步核对 svc/unified-core/src/modules/menu/handlers.rs。
 */
const TENANT_IAM_ALIASES: Record<string, string[]> = {
  'iam:dashboard:read': ['tenant:iam:user:read', 'tenant:iam:role:read'],
  'iam:user:read': ['tenant:iam:user:read'],
  'iam:role:read': ['tenant:iam:role:read'],
};

const resolvePermissionAliases = (permission: string): string[] => {
  const codes = [permission];
  const parts = permission.split(':');
  if (parts.length === 3 && parts[2] === 'view') {
    codes.push(`${parts[0]}:${parts[1]}:read`);
  }
  for (const alias of TENANT_IAM_ALIASES[permission] ?? []) {
    if (!codes.includes(alias)) codes.push(alias);
  }
  return codes;
};

interface PermissionCache {
  permissions: string[];
  inheritedPermissions: string[];
  timestamp: number;
}

const getCachedPermissions = (): PermissionCache | null => {
  try {
    const cached = localStorage.getItem(PERMISSION_CACHE_KEY);
    if (cached) {
      const cache: PermissionCache = JSON.parse(cached);
      if (Date.now() - cache.timestamp < CACHE_TTL) {
        return cache;
      }
    }
  } catch (e) {
    logger.error('Failed to read permission cache:', e);
  }
  return null;
};

const setCachedPermissions = (permissions: string[], inheritedPermissions: string[]): void => {
  try {
    const cache: PermissionCache = {
      permissions,
      inheritedPermissions,
      timestamp: Date.now(),
    };
    localStorage.setItem(PERMISSION_CACHE_KEY, JSON.stringify(cache));
  } catch (e) {
    logger.error('Failed to write permission cache:', e);
  }
};

export const usePermission = () => {
  const { hasPermission, hasAnyPermission, hasAllPermissions, permissions, user } = useAuth();
  const [cachedInheritedPermissions, setCachedInheritedPermissions] = useState<string[]>([]);
  const cacheRef = useRef<PermissionCache | null>(null);
  const prevPermissionsRef = useRef<string[]>([]);

  useEffect(() => {
    const prevPermissions = prevPermissionsRef.current;
    const permissionsChanged =
      prevPermissions.length !== permissions.length ||
      !prevPermissions.every((p, i) => p === permissions[i]);

    if (!permissionsChanged) return;

    prevPermissionsRef.current = permissions;

    const cached = getCachedPermissions();
    if (cached && cached.permissions.length === permissions.length) {
      const cachedPermissionsChanged =
        cached.permissions.length !== permissions.length ||
        !cached.permissions.every((p, i) => p === permissions[i]);

      if (!cachedPermissionsChanged) {
        cacheRef.current = cached;
        setCachedInheritedPermissions(cached.inheritedPermissions);
        return;
      }
    }

    const inherited = getInheritedPermissions(permissions);
    setCachedInheritedPermissions(inherited);
    setCachedPermissions(permissions, inherited);
    cacheRef.current = { permissions, inheritedPermissions: inherited, timestamp: Date.now() };
  }, [permissions]);

  useEffect(() => {
    const handleStorageChange = (e: StorageEvent) => {
      if (e.key === PERMISSION_CACHE_KEY) {
        const cached = getCachedPermissions();
        if (cached) {
          cacheRef.current = cached;
          setCachedInheritedPermissions(cached.inheritedPermissions);
        }
      }
    };

    window.addEventListener('storage', handleStorageChange);
    return () => window.removeEventListener('storage', handleStorageChange);
  }, []);

  const checkPermission = useCallback(
    (permission: string, useInheritance = true): boolean => {
      if (user?.is_superuser) return true;
      return resolvePermissionAliases(permission).some((code) =>
        useInheritance ? hasPermissionWithInheritance(permissions, code) : hasPermission(code)
      );
    },
    [hasPermission, permissions, user?.is_superuser]
  );

  const checkAnyPermission = useCallback(
    (permissionList: string[], useInheritance = true): boolean => {
      if (user?.is_superuser) return true;
      return permissionList.some((perm) =>
        resolvePermissionAliases(perm).some((code) =>
          useInheritance
            ? hasPermissionWithInheritance(permissions, code)
            : hasAnyPermission([code])
        )
      );
    },
    [hasAnyPermission, permissions, user?.is_superuser]
  );

  const checkAllPermissions = useCallback(
    (permissionList: string[], useInheritance = true): boolean => {
      if (user?.is_superuser) return true;
      return permissionList.every((perm) =>
        resolvePermissionAliases(perm).some((code) =>
          useInheritance
            ? hasPermissionWithInheritance(permissions, code)
            : hasAllPermissions([code])
        )
      );
    },
    [hasAllPermissions, permissions, user?.is_superuser]
  );

  const getModulePermissions = useCallback(
    (module: string) => {
      return {
        read: checkPermission(`${module}:read`),
        write: checkPermission(`${module}:write`),
        delete: checkPermission(`${module}:delete`),
        approve: checkPermission(`${module}:approve`),
        admin: checkPermission(`${module}:admin`),
      };
    },
    [checkPermission]
  );

  const canAccessModule = useCallback(
    (module: string): boolean => {
      if (user?.is_superuser) return true;
      if (checkPermission(`${module}:read`)) return true;
      // 细粒度权限（oa:announcement:read、master-data:governance:read）没有模块级
      // `${module}:read` 时，仍应视为可进入该模块；否则 ModuleGate 会整块返回 null，
      // 表现为路由整页白屏。master 模块权限命名空间为 master-data。
      return hasModuleScopedPermission([...permissions, ...cachedInheritedPermissions], module);
    },
    [checkPermission, user?.is_superuser, permissions, cachedInheritedPermissions]
  );

  const canWriteModule = useCallback(
    (module: string): boolean => {
      if (user?.is_superuser) return true;
      return (
        checkPermission(`${module}:write`) ||
        checkPermission(`${module}:create`) ||
        checkPermission(`${module}:update`)
      );
    },
    [checkPermission, user?.is_superuser]
  );

  const canDeleteModule = useCallback(
    (module: string): boolean => {
      if (user?.is_superuser) return true;
      return checkPermission(`${module}:delete`);
    },
    [checkPermission, user?.is_superuser]
  );

  const canAdminModule = useCallback(
    (module: string): boolean => {
      if (user?.is_superuser) return true;
      return checkPermission(`${module}:admin`);
    },
    [checkPermission, user?.is_superuser]
  );

  const getInherited = useCallback((): string[] => {
    return cachedInheritedPermissions;
  }, [cachedInheritedPermissions]);

  const getPermissionsByGroupHook = useCallback(
    (groupId: string) => {
      const groupPermissions = getPermissionsByGroup(groupId);
      return groupPermissions.map((perm) => ({
        ...perm,
        hasAccess: checkPermission(perm.code),
      }));
    },
    [checkPermission]
  );

  const hasAnyModulePermission = useCallback(
    (modules: ModuleCode[], action?: string): boolean => {
      if (user?.is_superuser) return true;
      return modules.some((module) => {
        const perm = action ? `${module}:${action}` : `${module}:read`;
        return checkPermission(perm);
      });
    },
    [checkPermission, user?.is_superuser]
  );

  const refreshCache = useCallback(() => {
    const inherited = getInheritedPermissions(permissions);
    setCachedInheritedPermissions(inherited);
    setCachedPermissions(permissions, inherited);
    cacheRef.current = { permissions, inheritedPermissions: inherited, timestamp: Date.now() };
  }, [permissions]);

  const clearCache = useCallback(() => {
    localStorage.removeItem(PERMISSION_CACHE_KEY);
    cacheRef.current = null;
  }, []);

  const isSuperuser = useMemo(() => user?.is_superuser || false, [user?.is_superuser]);

  const effectivePermissions = useMemo(() => {
    if (user?.is_superuser) {
      return ['all'];
    }
    return cachedInheritedPermissions.length > 0 ? cachedInheritedPermissions : permissions;
  }, [user?.is_superuser, cachedInheritedPermissions, permissions]);

  return useMemo(
    () => ({
      permissions,
      effectivePermissions,
      isSuperuser,
      checkPermission,
      checkAnyPermission,
      checkAllPermissions,
      getModulePermissions,
      canAccessModule,
      canWriteModule,
      canDeleteModule,
      canAdminModule,
      getInherited,
      getPermissionsByGroup: getPermissionsByGroupHook,
      hasAnyModulePermission,
      refreshCache,
      clearCache,
    }),
    [
      permissions,
      effectivePermissions,
      isSuperuser,
      checkPermission,
      checkAnyPermission,
      checkAllPermissions,
      getModulePermissions,
      canAccessModule,
      canWriteModule,
      canDeleteModule,
      canAdminModule,
      getInherited,
      getPermissionsByGroupHook,
      hasAnyModulePermission,
      refreshCache,
      clearCache,
    ]
  );
};

export default usePermission;
