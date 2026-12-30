import type { ReactNode } from 'react';
import styles from './PermissionGate.module.css';
import React from 'react';
import { usePermission } from '../hooks/usePermission';
import { Loader2 } from 'lucide-react';
import i18n from '@/i18n';

interface ModuleGateProps {
  children: ReactNode;
  module: string;
  action?: 'read' | 'write' | 'update' | 'delete' | 'admin';
  /**
   * 路由声明的精确权限码。存在时优先按这些权限判定，避免资源级权限
   * （如 bi:dashboard:admin）与模块级动作（bi:admin）不一致时误杀页面。
   */
  permissions?: string[];
  requireAllPermissions?: boolean;
  fallback?: ReactNode;
  showDisabled?: boolean;
  loading?: boolean;
}

export const ModuleGate: React.FC<ModuleGateProps> = ({
  children,
  module,
  action = 'read',
  permissions,
  requireAllPermissions = false,
  fallback = null,
  showDisabled = false,
  loading = false,
}) => {
  const {
    canAccessModule,
    canWriteModule,
    canDeleteModule,
    canAdminModule,
    checkAnyPermission,
    checkAllPermissions,
  } = usePermission();

  if (loading) {
    return (
      <div className={styles.il1}>
        <Loader2
          data-testid='loader'
          sx={{
            width: 16,
            height: 16,
            color: 'text.disabled',
            animation: 'spin var(--motion-spin) linear infinite',
          }}
        />
      </div>
    );
  }

  const checkAction = () => {
    if (permissions && permissions.length > 0) {
      return requireAllPermissions
        ? checkAllPermissions(permissions)
        : checkAnyPermission(permissions);
    }

    switch (action) {
      case 'read':
        return canAccessModule(module);
      case 'write':
      case 'update':
        return canWriteModule(module);
      case 'delete':
        return canDeleteModule(module);
      case 'admin':
        return canAdminModule(module);
      default:
        return false;
    }
  };

  const hasPermission = checkAction();

  if (hasPermission) {
    return <>{children}</>;
  }

  if (showDisabled) {
    return (
      <div
        className={styles.il2}
        title={`${i18n.t('components.permission_gate.k0')}${module}${i18n.t('components.permission_gate.k1')}${action}${i18n.t('components.permission_gate.k2')}`}
      >
        {children}
      </div>
    );
  }

  return <>{fallback}</>;
};
