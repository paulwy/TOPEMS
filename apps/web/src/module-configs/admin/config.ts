import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

interface DictionaryManagementPageProps {}
interface AuditLogPageProps {
  entityType?: string;
  entityId?: string;
}
export interface PermissionAuditPageProps {}

// ---- 第一部分：路径常量（唯一真相源） ----
// 组件中应引用 ADMIN_PATHS.xxx，而非硬编码字符串
export const ADMIN_PATHS = {
  root: '/admin',
  dashboard: '/admin/dashboard',
  tenant: '/admin/tenant',
  tenantDetail: '/admin/tenant-detail',
  tenantSettings: '/admin/tenant-settings',
  tenantBilling: '/admin/tenant-billing',
  account: '/admin/account',
  dictionary: '/admin/dictionary',
  system: '/admin/system',
  systemSettings: '/admin/system-settings',
  plugin: '/admin/plugin',
  database: '/admin/database',
  migration: '/admin/migration',
  configDebug: '/admin/config-debug',
  auditLog: '/admin/audit-log',
  loginLogs: '/admin/login-logs',
  businessTools: '/admin/business-tools',
  rateLimit: '/admin/rate-limit',
  monitor: '/admin/monitor',
  performance: '/admin/performance',
  permissionAudit: '/admin/permission-audit',
  monitoringAlert: '/admin/monitoring-alert',
  featureFlag: '/admin/feature-flag',
  menu: '/admin/menu',
} as const;

// ---- 第二部分：路由配置（供路由系统使用） ----
const adminDashboardRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/admin/DashboardPage'), 'DashboardPage'),
  module: 'admin',
  code: 'admin-dashboard',
  get title() {
    return i18n.t('admin.nav.admin-dashboard');
  },
  titleKey: 'admin.nav.admin-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['admin:dashboard:read'],
  action: 'read',
};

const tenantManagementRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.tenant,
  element: lazyWithRetry(
    () => import('@/components/admin/TenantManagementPage'),
    'TenantManagementPage'
  ),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-tenant');
  },
  titleKey: 'admin.nav.admin-tenant',
  code: 'admin-tenant',
  requiredPermissions: ['admin:tenant:read', 'admin:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const tenantDetailRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.tenantDetail,
  element: lazyWithRetry(() => import('@/components/admin/TenantDetailPage'), 'TenantDetailPage'),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-tenant-detail');
  },
  titleKey: 'admin.nav.admin-tenant-detail',
  code: 'admin-tenant-detail',
  requiredPermissions: ['admin:tenant:read', 'admin:dashboard:read'],
  action: 'read',
  template: 'detail',
  group: 'setting',
};

const accountManagementRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.account,
  // BUG-QA26-003：/admin/account 是「账号管理」，原先误挂会计科目页
  // （components/admin/AccountManagementPage 实际实现为会计科目 CRUD），
  // 改为 IAM 的用户管理页，与导航名称和 admin:account 权限语义一致。
  element: lazyWithRetry(() => import('@/components/iam/UserManagementPage'), 'UserManagementPage'),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-account');
  },
  titleKey: 'admin.nav.admin-account',
  code: 'admin-account',
  requiredPermissions: ['admin:account:read', 'admin:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const adminUserListRoute: RouteConfigV2 = accountManagementRoute as RouteConfigV2;

const auditLogRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.auditLog,
  element: lazyWithRetry(() => import('@/components/admin/AuditLogPage'), 'AuditLogPage'),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-audit-log');
  },
  titleKey: 'admin.nav.admin-audit-log',
  code: 'admin-audit-log',
  requiredPermissions: ['admin:audit:read', 'admin:dashboard:read', 'admin:iam:delete'],
  action: 'read',
  template: 'list',
  group: 'analytics',
};

const loginLogRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.loginLogs,
  element: lazyWithRetry(() => import('@/components/admin/LoginLogPage'), 'LoginLogPage'),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-login-logs');
  },
  titleKey: 'admin.nav.admin-login-logs',
  code: 'admin-login-logs',
  // 后端整棵 /login-log/* 路由树由 system:audit 保护
  requiredPermissions: ['system:audit', 'admin:audit:read'],
  action: 'read',
  template: 'list',
  group: 'analytics',
};

const businessToolPermissionRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.businessTools,
  element: lazyWithRetry(
    () => import('@/components/admin/BusinessToolPermissionPage'),
    'BusinessToolPermissionPage'
  ),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-business-tools');
  },
  titleKey: 'admin.nav.admin-business-tools',
  code: 'admin-business-tools',
  // 后端读门 system:permission:read，写门 system:permission:write；
  // 保留策略子组另用 system:audit-log:read|write
  requiredPermissions: ['system:permission:read'],
  action: 'read',
  template: 'settings',
  group: 'setting',
};

const monitorRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.monitor,
  element: lazyWithRetry(() => import('@/components/admin/MonitorPage'), 'MonitorPage'),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-monitor');
  },
  titleKey: 'admin.nav.admin-monitor',
  code: 'admin-monitor',
  requiredPermissions: ['admin:monitor:read', 'admin:dashboard:read'],
  action: 'read',
  template: 'stats',
  group: 'analytics',
};

const permissionAuditRoute: RouteConfigV2 = {
  path: ADMIN_PATHS.permissionAudit,
  element: lazyWithRetry(
    () => import('@/components/admin/PermissionAuditPage'),
    'PermissionAuditPage'
  ),
  module: 'admin',
  get title() {
    return i18n.t('admin.nav.admin-permission-audit');
  },
  titleKey: 'admin.nav.admin-permission-audit',
  code: 'admin-permission-audit',
  requiredPermissions: ['admin:audit:read', 'admin:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'analytics',
};

const adminRoutes: RouteConfigV2[] = [
  // ========== 概览 ==========
  adminDashboardRoute,

  // ========== 租户管理 ==========
  tenantManagementRoute,
  tenantDetailRoute,
  {
    path: ADMIN_PATHS.tenantSettings,
    element: lazyWithRetry(
      () => import('@/components/admin/TenantSettingsPage'),
      'TenantSettingsPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-tenant-settings');
    },
    titleKey: 'admin.nav.admin-tenant-settings',
    code: 'admin-tenant-settings',
    requiredPermissions: ['admin:tenant:write'],
    action: 'write',
    template: 'form',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.tenantBilling,
    element: lazyWithRetry(
      () => import('@/components/admin/TenantBillingPage'),
      'TenantBillingPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-tenant-billing');
    },
    titleKey: 'admin.nav.admin-tenant-billing',
    code: 'admin-tenant-billing',
    requiredPermissions: ['admin:tenant:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'master',
  },

  // ========== 账号管理 ==========
  adminUserListRoute,

  // ========== 系统配置 ==========
  {
    path: ADMIN_PATHS.dictionary,
    element: lazyWithRetry(
      () => import('@/components/admin/DictionaryManagementPage'),
      'DictionaryManagementPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-dictionary');
    },
    titleKey: 'admin.nav.admin-dictionary',
    code: 'admin-dictionary',
    requiredPermissions: ['admin:dictionary:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'tree',
    group: 'setting',
  } as RouteConfigV2,
  {
    path: ADMIN_PATHS.system,
    element: lazyWithRetry(
      () => import('@/components/admin/SystemManagementPage'),
      'SystemManagementPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-system');
    },
    titleKey: 'admin.nav.admin-system',
    code: 'admin-system',
    requiredPermissions: ['admin:system:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'settings',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.systemSettings,
    element: lazyWithRetry(
      () => import('@/components/admin/SystemSettingsPage'),
      'SystemSettingsPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-system-settings');
    },
    titleKey: 'admin.nav.admin-system-settings',
    code: 'admin-system-settings',
    requiredPermissions: ['admin:system:write'],
    action: 'write',
    template: 'settings',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.plugin,
    // 审计 P2 PARTIAL(admin L106) 核销：后端已迁移至 svc/plugin-registry:8096（跨服务），前端经统一网关代理
    element: lazyWithRetry(
      () => import('@/components/admin/PluginManagementPage'),
      'PluginManagementPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-plugin');
    },
    titleKey: 'admin.nav.admin-plugin',
    code: 'admin-plugin',
    requiredPermissions: [
      'admin:plugin:read',
      'admin:dashboard:read',
      'admin:iam:dashboard:approve',
    ],
    action: 'read',
    template: 'list',
    group: 'setting',
  },

  // ========== 运维工具 ==========
  {
    path: ADMIN_PATHS.database,
    element: lazyWithRetry(
      () => import('@/components/admin/DatabaseStructurePage'),
      'DatabaseStructurePage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-database');
    },
    titleKey: 'admin.nav.admin-database',
    code: 'admin-database',
    requiredPermissions: ['admin:database:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'master',
  },
  {
    path: ADMIN_PATHS.migration,
    element: lazyWithRetry(
      () => import('@/components/admin/MigrationAdminPage'),
      'MigrationAdminPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-migration');
    },
    titleKey: 'admin.nav.admin-migration',
    code: 'admin-migration',
    requiredPermissions: ['admin:migration:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.configDebug,
    element: lazyWithRetry(() => import('@/components/admin/ConfigDebugPage'), 'ConfigDebugPage'),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-config-debug');
    },
    titleKey: 'admin.nav.admin-config-debug',
    code: 'admin-config-debug',
    requiredPermissions: ['admin:debug:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'settings',
    group: 'setting',
  },

  // ========== 监控审计 ==========
  auditLogRoute,
  loginLogRoute,
  businessToolPermissionRoute,
  {
    path: ADMIN_PATHS.rateLimit,
    element: lazyWithRetry(
      () => import('@/components/admin/RateLimitConfigPage'),
      'RateLimitConfigPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-rate-limit');
    },
    titleKey: 'admin.nav.admin-rate-limit',
    code: 'admin-rate-limit',
    requiredPermissions: ['admin:system:write'],
    action: 'write',
    template: 'settings',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.featureFlag,
    element: lazyWithRetry(() => import('@/components/system/FeatureFlagPage'), 'FeatureFlagPage'),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-feature-flag');
    },
    titleKey: 'admin.nav.admin-feature-flag',
    code: 'admin-feature-flag',
    requiredPermissions: ['system:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'settings',
    group: 'setting',
  },
  {
    path: ADMIN_PATHS.menu,
    element: lazyWithRetry(
      () => import('@/components/system/MenuManagementPage'),
      'MenuManagementPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-menu');
    },
    titleKey: 'admin.nav.admin-menu',
    code: 'admin-menu',
    requiredPermissions: ['system:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'settings',
    group: 'setting',
  },
  monitorRoute,
  {
    path: ADMIN_PATHS.performance,
    element: lazyWithRetry(
      () => import('@/components/admin/PerformanceMonitorPage'),
      'PerformanceMonitorPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-performance');
    },
    titleKey: 'admin.nav.admin-performance',
    code: 'admin-performance',
    requiredPermissions: ['admin:monitor:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'stats',
    group: 'analytics',
  },
  permissionAuditRoute,
  {
    path: ADMIN_PATHS.monitoringAlert,
    // 审计 P2 PARTIAL(admin L107) 核销：页面调用 svc/monitor:8095（跨服务），非 unified-core，已核实端点存在
    element: lazyWithRetry(
      () => import('@/components/admin/MonitoringAlertPage'),
      'MonitoringAlertPage'
    ),
    module: 'admin',
    get title() {
      return i18n.t('admin.nav.admin-monitoring-alert');
    },
    titleKey: 'admin.nav.admin-monitoring-alert',
    code: 'admin-monitoring-alert',
    requiredPermissions: ['admin:monitor:read', 'admin:dashboard:read'],
    action: 'read',
    template: 'stats',
    group: 'analytics',
  },
];

export const adminModuleConfig: RouteModuleConfig = {
  code: 'admin',
  get name() {
    return i18n.t('shared.config.admin_name');
  },
  nameKey: 'shared.config.admin_name',
  icon: 'Settings',
  path: ADMIN_PATHS.root,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 2,
  get description() {
    return i18n.t('admin.nav.module_name_desc');
  },
  permission: 'admin:dashboard:read',
  routes: adminRoutes,
};

// ---- 第三部分：导航配置（供导航注册表使用） ----
export const adminNavConfig: ModuleNavConfig = {
  code: 'admin',
  get name() {
    return i18n.t('admin.nav.module_name');
  },
  nameKey: 'admin.nav.module_name',
  icon: 'Settings',
  path: ADMIN_PATHS.root,
  permission: 'admin:dashboard:read',
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 2,
  get description() {
    return i18n.t('admin.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'admin-dashboard',
      get label() {
        return i18n.t('admin.nav.admin-dashboard');
      },
      labelKey: 'admin.nav.admin-dashboard',
      icon: 'LayoutDashboard',
      path: ADMIN_PATHS.dashboard,
      permission: 'admin:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('admin.nav.admin-dashboard_desc');
      },
    },
    {
      code: 'admin-tenant',
      get label() {
        return i18n.t('admin.nav.admin-tenant');
      },
      labelKey: 'admin.nav.admin-tenant',
      icon: 'Building2',
      path: ADMIN_PATHS.tenant,
      permission: 'admin:tenant:read',
      order: 1,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('admin.nav.admin-tenant_desc');
      },
    },
    {
      code: 'admin-tenant-billing',
      get label() {
        return i18n.t('admin.nav.admin-tenant-billing');
      },
      labelKey: 'admin.nav.admin-tenant-billing',
      icon: 'Wallet',
      path: ADMIN_PATHS.tenantBilling,
      permission: 'admin:tenant:read',
      order: 2,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-tenant-billing_desc');
      },
    },
    {
      code: 'admin-account',
      get label() {
        return i18n.t('admin.nav.admin-account');
      },
      labelKey: 'admin.nav.admin-account',
      icon: 'UserCircle',
      path: ADMIN_PATHS.account,
      permission: 'admin:account:read',
      order: 13,
      group: 'master',
      get description() {
        return i18n.t('admin.nav.admin-account_desc');
      },
    },
    {
      code: 'admin-dictionary',
      get label() {
        return i18n.t('admin.nav.admin-dictionary');
      },
      labelKey: 'admin.nav.admin-dictionary',
      icon: 'BookOpen',
      path: ADMIN_PATHS.dictionary,
      permission: 'admin:dictionary:read',
      order: 20,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-dictionary_desc');
      },
    },
    {
      code: 'admin-system',
      get label() {
        return i18n.t('admin.nav.admin-system');
      },
      labelKey: 'admin.nav.admin-system',
      icon: 'Server',
      path: ADMIN_PATHS.system,
      permission: 'admin:system:read',
      order: 21,
      group: 'setting',
      showInTabs: true,
      get description() {
        return i18n.t('admin.nav.admin-system_desc');
      },
    },
    {
      code: 'admin-system-settings',
      get label() {
        return i18n.t('admin.nav.admin-system-settings');
      },
      labelKey: 'admin.nav.admin-system-settings',
      icon: 'Settings2',
      path: ADMIN_PATHS.systemSettings,
      permission: 'admin:system:write',
      order: 22,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-system-settings_desc');
      },
    },
    {
      code: 'admin-plugin',
      get label() {
        return i18n.t('admin.nav.admin-plugin');
      },
      labelKey: 'admin.nav.admin-plugin',
      icon: 'Puzzle',
      path: ADMIN_PATHS.plugin,
      permission: 'admin:plugin:read',
      order: 23,
      group: 'setting',
      get description() {
        return i18n.t('admin.nav.admin-plugin_desc');
      },
    },
    {
      code: 'admin-database',
      get label() {
        return i18n.t('admin.nav.admin-database');
      },
      labelKey: 'admin.nav.admin-database',
      icon: 'Database',
      path: ADMIN_PATHS.database,
      permission: 'admin:database:read',
      order: 24,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-database_desc');
      },
    },
    {
      code: 'admin-migration',
      get label() {
        return i18n.t('admin.nav.admin-migration');
      },
      labelKey: 'admin.nav.admin-migration',
      icon: 'RefreshCw',
      path: ADMIN_PATHS.migration,
      permission: 'admin:migration:read',
      order: 25,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-migration_desc');
      },
    },
    {
      code: 'admin-config-debug',
      get label() {
        return i18n.t('admin.nav.admin-config-debug');
      },
      labelKey: 'admin.nav.admin-config-debug',
      icon: 'Bug',
      path: ADMIN_PATHS.configDebug,
      permission: 'admin:debug:read',
      order: 26,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-config-debug_desc');
      },
    },
    {
      code: 'admin-audit-log',
      get label() {
        return i18n.t('admin.nav.admin-audit-log');
      },
      labelKey: 'admin.nav.admin-audit-log',
      icon: 'ScrollText',
      path: ADMIN_PATHS.auditLog,
      permission: 'admin:audit:read',
      order: 30,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('admin.nav.admin-audit-log_desc');
      },
    },
    {
      code: 'admin-login-logs',
      get label() {
        return i18n.t('admin.nav.admin-login-logs');
      },
      labelKey: 'admin.nav.admin-login-logs',
      icon: 'UserCheck',
      path: ADMIN_PATHS.loginLogs,
      permission: 'system:audit',
      order: 32,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('admin.nav.admin-login-logs_desc');
      },
    },
    {
      code: 'admin-business-tools',
      get label() {
        return i18n.t('admin.nav.admin-business-tools');
      },
      labelKey: 'admin.nav.admin-business-tools',
      icon: 'Shield',
      path: ADMIN_PATHS.businessTools,
      permission: 'system:permission:read',
      order: 29,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-business-tools_desc');
      },
    },
    {
      code: 'admin-rate-limit',
      get label() {
        return i18n.t('admin.nav.admin-rate-limit');
      },
      labelKey: 'admin.nav.admin-rate-limit',
      icon: 'ShieldCheck',
      path: ADMIN_PATHS.rateLimit,
      permission: 'admin:system:write',
      order: 27,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-rate-limit_desc');
      },
    },
    {
      code: 'admin-feature-flag',
      get label() {
        return i18n.t('admin.nav.admin-feature-flag');
      },
      labelKey: 'admin.nav.admin-feature-flag',
      icon: 'ToggleLeft',
      path: ADMIN_PATHS.featureFlag,
      permission: 'system:read',
      order: 24,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-feature-flag_desc');
      },
    },
    {
      code: 'admin-menu',
      get label() {
        return i18n.t('admin.nav.admin-menu');
      },
      labelKey: 'admin.nav.admin-menu',
      icon: 'Menu',
      path: ADMIN_PATHS.menu,
      permission: 'system:read',
      order: 25,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-menu_desc');
      },
    },
    {
      code: 'admin-monitor',
      get label() {
        return i18n.t('admin.nav.admin-monitor');
      },
      labelKey: 'admin.nav.admin-monitor',
      icon: 'Activity',
      path: ADMIN_PATHS.monitor,
      permission: 'admin:monitor:read',
      order: 31,
      group: 'analytics',
      get description() {
        return i18n.t('admin.nav.admin-monitor_desc');
      },
    },
    {
      code: 'admin-performance',
      get label() {
        return i18n.t('admin.nav.admin-performance');
      },
      labelKey: 'admin.nav.admin-performance',
      icon: 'Gauge',
      path: ADMIN_PATHS.performance,
      permission: 'admin:monitor:read',
      order: 32,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-performance_desc');
      },
    },
    {
      code: 'admin-permission-audit',
      get label() {
        return i18n.t('admin.nav.admin-permission-audit');
      },
      labelKey: 'admin.nav.admin-permission-audit',
      icon: 'Shield',
      path: ADMIN_PATHS.permissionAudit,
      permission: 'admin:audit:read',
      order: 33,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-permission-audit_desc');
      },
    },
    {
      code: 'admin-monitoring-alert',
      get label() {
        return i18n.t('admin.nav.admin-monitoring-alert');
      },
      labelKey: 'admin.nav.admin-monitoring-alert',
      icon: 'AlertTriangle',
      path: ADMIN_PATHS.monitoringAlert,
      permission: 'admin:monitor:read',
      order: 34,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('admin.nav.admin-monitoring-alert_desc');
      },
    },
  ],
};
