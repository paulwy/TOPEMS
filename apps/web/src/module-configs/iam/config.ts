import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 IAM_PATHS.xxx，而非硬编码字符串

export const IAM_PATHS = {
  root: '/iam',
  dashboard: '/iam/dashboard',
  user: '/iam/user',
  role: '/iam/role',
  permission: '/iam/permission',
  resourceAcl: '/iam/resource-acl',
  companyStructure: '/iam/company-structure',
} as const;
export interface DashboardPageProps {}

interface UserManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface RoleManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface PermissionManagementPageProps {}

interface ResourceAclPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface CompanyStructurePageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

const dashboardRoute: RouteConfigV2<DashboardPageProps> = {
  path: IAM_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/iam/DashboardPage'), 'DashboardPage'),
  module: 'iam',
  code: 'iam-dashboard',
  get title() {
    return i18n.t('iam.nav.iam-dashboard');
  },
  titleKey: 'iam.nav.iam-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['iam:dashboard:read'],
  action: 'read',
};

const userManagementRoute: RouteConfigV2<UserManagementPageProps> = {
  path: IAM_PATHS.user,
  element: lazyWithRetry(() => import('@/components/iam/UserManagementPage'), 'UserManagementPage'),
  module: 'iam',
  get title() {
    return i18n.t('iam.nav.iam-user');
  },
  titleKey: 'iam.nav.iam-user',
  code: 'iam-user',
  requiredPermissions: ['iam:user:read', 'iam:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const roleManagementRoute: RouteConfigV2<RoleManagementPageProps> = {
  path: IAM_PATHS.role,
  element: lazyWithRetry(() => import('@/components/iam/RoleManagementPage'), 'RoleManagementPage'),
  module: 'iam',
  get title() {
    return i18n.t('iam.nav.iam-role');
  },
  titleKey: 'iam.nav.iam-role',
  code: 'iam-role',
  requiredPermissions: ['iam:role:read', 'iam:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const permissionManagementRoute: RouteConfigV2<PermissionManagementPageProps> = {
  path: IAM_PATHS.permission,
  element: lazyWithRetry(
    () => import('@/components/iam/PermissionManagementPage'),
    'PermissionManagementPage'
  ),
  module: 'iam',
  get title() {
    return i18n.t('iam.nav.iam-permission');
  },
  titleKey: 'iam.nav.iam-permission',
  code: 'iam-permission',
  requiredPermissions: ['iam:permission:read', 'iam:dashboard:read'],
  action: 'read',
  template: 'tree',
  group: 'master',
};

const resourceAclRoute: RouteConfigV2<ResourceAclPageProps> = {
  path: IAM_PATHS.resourceAcl,
  element: lazyWithRetry(() => import('@/components/iam/ResourceAclPage'), 'ResourceAclPage'),
  module: 'iam',
  get title() {
    return i18n.t('iam.nav.iam-resource-acl');
  },
  titleKey: 'iam.nav.iam-resource-acl',
  code: 'iam-resource-acl',
  requiredPermissions: ['iam:resource_acl:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const companyStructureRoute: RouteConfigV2<CompanyStructurePageProps> = {
  path: IAM_PATHS.companyStructure,
  element: lazyWithRetry(
    () => import('@/components/iam/CompanyStructurePage'),
    'CompanyStructurePage'
  ),
  module: 'iam',
  get title() {
    return i18n.t('iam.nav.iam-company-structure');
  },
  titleKey: 'iam.nav.iam-company-structure',
  code: 'iam-company-structure',
  requiredPermissions: ['iam:structure:read', 'iam:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

// ---- 路由配置（供路由系统使用） ----
export const iamModuleConfig: RouteModuleConfig = {
  code: 'iam',
  get name() {
    return i18n.t('shared.config.iam_name');
  },
  nameKey: 'shared.config.iam_name',
  icon: 'Shield',
  path: IAM_PATHS.root,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 1,
  get description() {
    return i18n.t('iam.nav.iam-dashboard_desc');
  },
  permission: 'iam:dashboard:read',
  preloadNamespaces: ['admin'],
  routes: [
    dashboardRoute,
    userManagementRoute,
    roleManagementRoute,
    permissionManagementRoute,
    resourceAclRoute,
    companyStructureRoute,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const iamNavConfig: ModuleNavConfig = {
  code: 'iam',
  get name() {
    return i18n.t('iam.nav.module_name');
  },
  nameKey: 'iam.nav.module_name',
  icon: 'Shield',
  path: IAM_PATHS.root,
  permission: 'iam:dashboard:read',
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 1,
  get description() {
    return i18n.t('iam.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'iam-dashboard',
      get label() {
        return i18n.t('iam.nav.iam-dashboard');
      },
      labelKey: 'iam.nav.iam-dashboard',
      icon: 'LayoutDashboard',
      path: IAM_PATHS.dashboard,
      permission: 'iam:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('iam.nav.iam-dashboard_desc');
      },
    },
    {
      code: 'iam-user',
      get label() {
        return i18n.t('iam.nav.iam-user');
      },
      labelKey: 'iam.nav.iam-user',
      icon: 'Users',
      path: IAM_PATHS.user,
      permission: 'iam:user:read',
      order: 10,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('iam.nav.iam-user_desc');
      },
    },
    {
      code: 'iam-role',
      get label() {
        return i18n.t('iam.nav.iam-role');
      },
      labelKey: 'iam.nav.iam-role',
      icon: 'UserCheck',
      path: IAM_PATHS.role,
      permission: 'iam:role:read',
      order: 11,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('iam.nav.iam-role_desc');
      },
    },
    {
      code: 'iam-permission',
      get label() {
        return i18n.t('iam.nav.iam-permission');
      },
      labelKey: 'iam.nav.iam-permission',
      icon: 'Key',
      path: IAM_PATHS.permission,
      permission: 'iam:permission:read',
      order: 12,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('iam.nav.iam-permission_desc');
      },
    },
    {
      code: 'iam-resource-acl',
      get label() {
        return i18n.t('iam.nav.iam-resource-acl');
      },
      labelKey: 'iam.nav.iam-resource-acl',
      icon: 'ShieldCheck',
      path: IAM_PATHS.resourceAcl,
      permission: 'iam:resource_acl:read',
      order: 13,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('iam.nav.iam-resource-acl_desc');
      },
    },
    {
      code: 'iam-company-structure',
      get label() {
        return i18n.t('iam.nav.iam-company-structure');
      },
      labelKey: 'iam.nav.iam-company-structure',
      icon: 'Network',
      path: IAM_PATHS.companyStructure,
      permission: 'iam:structure:read',
      order: 15,
      group: 'master',
      get description() {
        return i18n.t('iam.nav.iam-company-structure_desc');
      },
    },
  ],
};
