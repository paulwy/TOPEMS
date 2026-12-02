import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 MOBILE_PATHS.xxx，而非硬编码字符串

export const MOBILE_PATHS = {
  root: '/mobile',
  home: '/mobile/home',
  workbench: '/mobile/workbench',
  attendance: '/mobile/attendance',
  tasks: '/mobile/tasks',
  approvals: '/mobile/approvals',
  inventory: '/mobile/inventory',
  quality: '/mobile/quality',
  production: '/mobile/production',
  scan: '/mobile/scan',
  scanPage: '/mobile/scan-page',
  notifications: '/mobile/notifications',
  profile: '/mobile/profile',
  settings: '/mobile/settings',
  settingsApp: '/mobile/settings-app',
  offlineSync: '/mobile/offline-sync',
} as const;
interface MobileHomePageProps {}

interface MobileWorkbenchPageProps {}

interface MobileAttendancePageProps {
  mode?: 'create' | 'edit' | 'view';
  initialValues?: Record<string, unknown>;
}

interface MobileTaskListPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MobileApprovalPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MobileInventoryPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MobileQualityPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MobileProductionPageProps {
  mode?: 'create' | 'edit' | 'view';
  initialValues?: Record<string, unknown>;
}

interface MobileScanPageProps {
  mode?: 'create' | 'edit' | 'view';
  initialValues?: Record<string, unknown>;
}

interface MobileNotificationPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MobileProfilePageProps {
  id?: string;
  entityType?: string;
}

interface MobileSettingsPageProps {}

const mobileHomeRoute: RouteConfigV2<MobileHomePageProps> = {
  path: MOBILE_PATHS.home,
  element: lazyWithRetry(() => import('@/components/mobile/MobileHomePage'), 'MobileHomePage'),
  module: 'mobile',
  code: 'mobile-home',
  get title() {
    return i18n.t('mobile.nav.mobile-home');
  },
  titleKey: 'mobile.nav.mobile-home',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['mobile:home:read'],
  action: 'read',
};

const mobileWorkbenchRoute: RouteConfigV2<MobileWorkbenchPageProps> = {
  path: MOBILE_PATHS.workbench,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileWorkbenchPage'),
    'MobileWorkbenchPage'
  ),
  module: 'mobile',
  code: 'mobile-workbench',
  get title() {
    return i18n.t('mobile.nav.mobile-workbench');
  },
  titleKey: 'mobile.nav.mobile-workbench',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['mobile:home:read'],
  action: 'read',
};

const mobileAttendanceRoute: RouteConfigV2<MobileAttendancePageProps> = {
  path: MOBILE_PATHS.attendance,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileAttendancePage'),
    'MobileAttendancePage'
  ),
  module: 'mobile',
  code: 'mobile-attendance',
  get title() {
    return i18n.t('mobile.nav.mobile-attendance');
  },
  titleKey: 'mobile.nav.mobile-attendance',
  template: 'form',
  group: 'process',
  requiredPermissions: ['mobile:attendance:read', 'mobile:home:read'],
  action: 'read',
};

const mobileTaskListRoute: RouteConfigV2<MobileTaskListPageProps> = {
  path: MOBILE_PATHS.tasks,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileTaskListPage'),
    'MobileTaskListPage'
  ),
  module: 'mobile',
  code: 'mobile-tasks',
  get title() {
    return i18n.t('mobile.nav.mobile-tasks');
  },
  titleKey: 'mobile.nav.mobile-tasks',
  template: 'list',
  group: 'process',
  requiredPermissions: ['mobile:task:read', 'mobile:home:read'],
  action: 'read',
};

const mobileApprovalRoute: RouteConfigV2<MobileApprovalPageProps> = {
  path: MOBILE_PATHS.approvals,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileApprovalPage'),
    'MobileApprovalPage'
  ),
  module: 'mobile',
  code: 'mobile-approvals',
  get title() {
    return i18n.t('mobile.nav.mobile-approvals');
  },
  titleKey: 'mobile.nav.mobile-approvals',
  template: 'list',
  group: 'process',
  requiredPermissions: ['mobile:approval:read', 'mobile:home:read'],
  action: 'read',
};

const mobileInventoryRoute: RouteConfigV2<MobileInventoryPageProps> = {
  path: MOBILE_PATHS.inventory,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileInventoryPage'),
    'MobileInventoryPage'
  ),
  module: 'mobile',
  code: 'mobile-inventory',
  get title() {
    return i18n.t('mobile.nav.mobile-inventory');
  },
  titleKey: 'mobile.nav.mobile-inventory',
  template: 'list',
  group: 'process',
  requiredPermissions: ['mobile:inventory:read', 'mobile:home:read'],
  action: 'read',
};

const mobileQualityRoute: RouteConfigV2<MobileQualityPageProps> = {
  path: MOBILE_PATHS.quality,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileQualityPage'),
    'MobileQualityPage'
  ),
  module: 'mobile',
  code: 'mobile-quality',
  get title() {
    return i18n.t('mobile.nav.mobile-quality');
  },
  titleKey: 'mobile.nav.mobile-quality',
  template: 'list',
  group: 'process',
  requiredPermissions: ['mobile:quality:read', 'mobile:home:read'],
  action: 'read',
};

const mobileProductionRoute: RouteConfigV2<MobileProductionPageProps> = {
  path: MOBILE_PATHS.production,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileProductionPage'),
    'MobileProductionPage'
  ),
  module: 'mobile',
  code: 'mobile-production',
  get title() {
    return i18n.t('mobile.nav.mobile-production');
  },
  titleKey: 'mobile.nav.mobile-production',
  template: 'form',
  group: 'process',
  requiredPermissions: ['mobile:production:read', 'mobile:home:read'],
  action: 'read',
};

const mobileScanRoute: RouteConfigV2<MobileScanPageProps> = {
  path: MOBILE_PATHS.scan,
  element: lazyWithRetry(() => import('@/components/mobile/MobileScanPage'), 'MobileScanPage'),
  module: 'mobile',
  code: 'mobile-scan',
  get title() {
    return i18n.t('mobile.nav.mobile-scan');
  },
  titleKey: 'mobile.nav.mobile-scan',
  template: 'form',
  group: 'process',
  requiredPermissions: ['mobile:scan:read', 'mobile:home:read'],
  action: 'read',
};

// 扫码按钮统一跳 /mobile/scan-page（历史常量），该路径此前未注册 → 点击落 404
const mobileScanPageRoute: RouteConfigV2<MobileScanPageProps> = {
  path: MOBILE_PATHS.scanPage,
  element: lazyWithRetry(() => import('@/components/mobile/MobileScanPage'), 'MobileScanPage'),
  module: 'mobile',
  code: 'mobile-scan-page',
  title: i18n.t('mobile.nav.mobile-scan'),
  titleKey: 'mobile.nav.mobile-scan',
  template: 'form',
  group: 'process',
  requiredPermissions: ['mobile:scan:read', 'mobile:home:read'],
  action: 'read',
};

const mobileNotificationRoute: RouteConfigV2<MobileNotificationPageProps> = {
  path: MOBILE_PATHS.notifications,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileNotificationPage'),
    'MobileNotificationPage'
  ),
  module: 'mobile',
  code: 'mobile-notifications',
  get title() {
    return i18n.t('mobile.nav.mobile-notifications');
  },
  titleKey: 'mobile.nav.mobile-notifications',
  template: 'list',
  group: 'process',
  requiredPermissions: ['mobile:notification:read', 'mobile:home:read'],
  action: 'read',
};

const mobileProfileRoute: RouteConfigV2<MobileProfilePageProps> = {
  path: MOBILE_PATHS.profile,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileProfilePage'),
    'MobileProfilePage'
  ),
  module: 'mobile',
  code: 'mobile-profile',
  get title() {
    return i18n.t('mobile.nav.mobile-profile');
  },
  titleKey: 'mobile.nav.mobile-profile',
  template: 'detail',
  group: 'setting',
  requiredPermissions: ['mobile:home:read'],
  action: 'read',
};

const mobileSettingsRoute: RouteConfigV2<MobileSettingsPageProps> = {
  path: MOBILE_PATHS.settings,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileSettingsPage'),
    'MobileSettingsPage'
  ),
  module: 'mobile',
  code: 'mobile-settings',
  get title() {
    return i18n.t('mobile.nav.mobile-settings');
  },
  titleKey: 'mobile.nav.mobile-settings',
  template: 'settings',
  group: 'setting',
  requiredPermissions: ['mobile:home:admin'],
  action: 'admin',
};

// 个人中心「应用设置」入口指向 /mobile/settings-app，此前未注册 → 点击落 404
const mobileSettingsAppRoute: RouteConfigV2<MobileSettingsPageProps> = {
  path: MOBILE_PATHS.settingsApp,
  element: lazyWithRetry(
    () => import('@/components/mobile/MobileSettingsPage'),
    'MobileSettingsPage'
  ),
  module: 'mobile',
  code: 'mobile-settings-app',
  title: i18n.t('mobile.nav.mobile-settings'),
  titleKey: 'mobile.nav.mobile-settings',
  template: 'settings',
  group: 'setting',
  requiredPermissions: ['mobile:home:admin'],
  action: 'admin',
};

// ---- 路由配置（供路由系统使用） ----
export const mobileModuleConfig: RouteModuleConfig = {
  code: 'mobile',
  get name() {
    return i18n.t('shared.config.mobile_name');
  },
  nameKey: 'shared.config.mobile_name',
  icon: 'Smartphone',
  path: MOBILE_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('mobile.nav.module_name_desc');
  },
  permission: 'mobile:home:read',
  routes: [
    mobileHomeRoute,
    mobileWorkbenchRoute,
    mobileAttendanceRoute,
    mobileTaskListRoute,
    mobileApprovalRoute,
    mobileInventoryRoute,
    mobileQualityRoute,
    mobileProductionRoute,
    mobileScanRoute,
    mobileScanPageRoute,
    mobileNotificationRoute,
    mobileProfileRoute,
    mobileSettingsRoute,
    mobileSettingsAppRoute,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const mobileNavConfig: ModuleNavConfig = {
  code: 'mobile',
  get name() {
    return i18n.t('mobile.nav.module_name');
  },
  nameKey: 'mobile.nav.module_name',
  icon: 'Smartphone',
  path: MOBILE_PATHS.root,
  permission: 'mobile:home:read',
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('mobile.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'mobile-home',
      get label() {
        return i18n.t('mobile.nav.mobile-home');
      },
      labelKey: 'mobile.nav.mobile-home',
      icon: 'Home',
      path: MOBILE_PATHS.home,
      permission: 'mobile:home:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-home_desc');
      },
    },
    {
      code: 'mobile-workbench',
      get label() {
        return i18n.t('mobile.nav.mobile-workbench');
      },
      labelKey: 'mobile.nav.mobile-workbench',
      icon: 'LayoutDashboard',
      path: MOBILE_PATHS.workbench,
      permission: 'mobile:home:read',
      order: 1,
      group: 'overview',
      get description() {
        return i18n.t('mobile.nav.mobile-workbench_desc');
      },
    },
    {
      code: 'mobile-attendance',
      get label() {
        return i18n.t('mobile.nav.mobile-attendance');
      },
      labelKey: 'mobile.nav.mobile-attendance',
      icon: 'Clock',
      path: MOBILE_PATHS.attendance,
      permission: 'mobile:attendance:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-attendance_desc');
      },
    },
    {
      code: 'mobile-tasks',
      get label() {
        return i18n.t('mobile.nav.mobile-tasks');
      },
      labelKey: 'mobile.nav.mobile-tasks',
      icon: 'CheckSquare',
      path: MOBILE_PATHS.tasks,
      permission: 'mobile:task:read',
      order: 2,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('mobile.nav.mobile-tasks_desc');
      },
    },
    {
      code: 'mobile-approvals',
      get label() {
        return i18n.t('mobile.nav.mobile-approvals');
      },
      labelKey: 'mobile.nav.mobile-approvals',
      icon: 'FileCheck',
      path: MOBILE_PATHS.approvals,
      permission: 'mobile:approval:read',
      order: 3,
      group: 'process',
      get description() {
        return i18n.t('mobile.nav.mobile-approvals_desc');
      },
    },
    {
      code: 'mobile-inventory',
      get label() {
        return i18n.t('mobile.nav.mobile-inventory');
      },
      labelKey: 'mobile.nav.mobile-inventory',
      icon: 'Package',
      path: MOBILE_PATHS.inventory,
      permission: 'mobile:inventory:read',
      order: 4,
      group: 'process',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-inventory_desc');
      },
    },
    {
      code: 'mobile-quality',
      get label() {
        return i18n.t('mobile.nav.mobile-quality');
      },
      labelKey: 'mobile.nav.mobile-quality',
      icon: 'ClipboardCheck',
      path: MOBILE_PATHS.quality,
      permission: 'mobile:quality:read',
      order: 5,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-quality_desc');
      },
    },
    {
      code: 'mobile-production',
      get label() {
        return i18n.t('mobile.nav.mobile-production');
      },
      labelKey: 'mobile.nav.mobile-production',
      icon: 'Factory',
      path: MOBILE_PATHS.production,
      permission: 'mobile:production:read',
      order: 6,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-production_desc');
      },
    },
    {
      code: 'mobile-scan',
      get label() {
        return i18n.t('mobile.nav.mobile-scan');
      },
      labelKey: 'mobile.nav.mobile-scan',
      icon: 'Scan',
      path: MOBILE_PATHS.scan,
      permission: 'mobile:scan:read',
      order: 7,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('mobile.nav.mobile-scan_desc');
      },
    },
    {
      code: 'mobile-notifications',
      get label() {
        return i18n.t('mobile.nav.mobile-notifications');
      },
      labelKey: 'mobile.nav.mobile-notifications',
      icon: 'Bell',
      path: MOBILE_PATHS.notifications,
      permission: 'mobile:notification:read',
      order: 8,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-notifications_desc');
      },
    },
    {
      code: 'mobile-profile',
      get label() {
        return i18n.t('mobile.nav.mobile-profile');
      },
      labelKey: 'mobile.nav.mobile-profile',
      icon: 'User',
      path: MOBILE_PATHS.profile,
      permission: 'mobile:home:read',
      order: 1,
      group: 'setting',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-profile_desc');
      },
    },
    {
      code: 'mobile-settings',
      get label() {
        return i18n.t('mobile.nav.mobile-settings');
      },
      labelKey: 'mobile.nav.mobile-settings',
      icon: 'Settings',
      path: MOBILE_PATHS.settings,
      permission: 'mobile:home:admin',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('mobile.nav.mobile-settings_desc');
      },
    },
  ],
};
