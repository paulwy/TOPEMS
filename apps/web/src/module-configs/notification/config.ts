import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

export const NOTIFICATION_PATHS = {
  root: '/notification',
  dashboard: '/notification/dashboard',
  list: '/notification/list',
  archive: '/notification/archive',
  detail: '/notification/:id',
  center: '/notification/center',
  templates: '/notification/templates',
  statistics: '/notification/statistics',
  settings: '/notification/settings',
} as const;
// ---- 第一部分：路径常量（唯一真相源） ----

interface NotificationDashboardPageProps {}

interface NotificationListPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface NotificationArchivePageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface NotificationDetailPageProps {
  id?: string;
  entityType?: string;
}

interface NotificationCenterPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface NotificationStatsPageProps {}

const notificationDashboardRoute: RouteConfigV2<NotificationDashboardPageProps> = {
  path: NOTIFICATION_PATHS.dashboard,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationDashboardPage'),
    'NotificationDashboardPage'
  ),
  module: 'notification',
  code: 'notification-dashboard',
  get title() {
    return i18n.t('notification.nav.notification-dashboard');
  },
  titleKey: 'notification.nav.notification-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

const notificationListRoute: RouteConfigV2<NotificationListPageProps> = {
  path: NOTIFICATION_PATHS.list,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationListPage'),
    'NotificationListPage'
  ),
  module: 'notification',
  code: 'notification-list',
  get title() {
    return i18n.t('notification.nav.notification-list');
  },
  titleKey: 'notification.nav.notification-list',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

const notificationArchiveRoute: RouteConfigV2<NotificationArchivePageProps> = {
  path: NOTIFICATION_PATHS.archive,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationArchivePage'),
    'NotificationArchivePage'
  ),
  module: 'notification',
  code: 'notification-archive',
  get title() {
    return i18n.t('notification.nav.notification-archive');
  },
  titleKey: 'notification.nav.notification-archive',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

const notificationDetailRoute: RouteConfigV2<NotificationDetailPageProps> = {
  path: NOTIFICATION_PATHS.detail,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationDetailPage'),
    'NotificationDetailPage'
  ),
  module: 'notification',
  code: 'notification-detail',
  get title() {
    return i18n.t('notification.nav.notification-detail');
  },
  titleKey: 'notification.nav.notification-detail',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

/**
 * 消息模板页（2026-11-27 修复路由碰撞）。
 *
 * 此前只摘了菜单入口，路由也没注册，导致 `/notification/templates` 被
 * `/notification/:id` 动态段当作通知 id="templates" 吞掉，进而
 * GET /api/communication/notification/notifications/templates → 后端按 UUID 解析失败返回 400。
 * 静态路径必须排在动态段之前注册；后端 /notification-templates 早已实现（200），页面可直接用。
 * 侧栏入口继续保持关闭（属配置类能力，避免主菜单膨胀）。
 */
const notificationTemplatesRoute: RouteConfigV2 = {
  path: NOTIFICATION_PATHS.templates,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationTemplatesPage'),
    'NotificationTemplatesPage'
  ),
  module: 'notification',
  code: 'notification-templates',
  title: i18n.t('notification.nav.notification-templates'),
  titleKey: 'notification.nav.notification-templates',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

/**
 * 通知设置页（2026-12-04 补路由）。
 *
 * DB 菜单 notification-settings 一直存在，但路由未注册，点击落 NotFoundPage。
 * 页面已存在且接 preferenceApi（GET/PUT /notification/preferences），
 * 静态路径需排在 `/notification/:id` 之前。
 */
const notificationSettingsRoute: RouteConfigV2 = {
  path: NOTIFICATION_PATHS.settings,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationSettingsPage'),
    'NotificationSettingsPage'
  ),
  module: 'notification',
  code: 'notification-settings',
  get title() {
    return i18n.t('notification.nav.notification-settings');
  },
  titleKey: 'notification.nav.notification-settings',
  template: 'settings',
  group: 'setting',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

const notificationCenterRoute: RouteConfigV2<NotificationCenterPageProps> = {
  path: NOTIFICATION_PATHS.center,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationCenter'),
    'NotificationCenter'
  ),
  module: 'notification',
  code: 'notification-center',
  get title() {
    return i18n.t('notification.nav.notification-center');
  },
  titleKey: 'notification.nav.notification-center',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

const notificationStatsRoute: RouteConfigV2<NotificationStatsPageProps> = {
  path: NOTIFICATION_PATHS.statistics,
  element: lazyWithRetry(
    () => import('@/components/notification/NotificationStatsPage'),
    'NotificationStatsPage'
  ),
  module: 'notification',
  code: 'notification-statistics',
  get title() {
    return i18n.t('notification.nav.notification-statistics');
  },
  titleKey: 'notification.nav.notification-statistics',
  template: 'stats',
  group: 'analytics',
  requiredPermissions: ['notification:dashboard:read'],
  action: 'read',
};

// 未启用：notification-settings。
// （notification-templates 已于 2026-11-27 恢复路由，见 notificationTemplatesRoute）
// 这两页的数据源（模板 CRUD、通道/偏好/订阅/Webhook 等）在后端没有实现，
// 页面会以空表或错误态呈现，先摘掉入口止血，缺口清单见
// docs/developer/frontend/notification-contract-gap-20261126.md。

// ---- 第二部分：路由配置 ----
export const notificationModuleConfig: RouteModuleConfig = {
  code: 'notification',
  get name() {
    return i18n.t('shared.config.notification_name');
  },
  nameKey: 'shared.config.notification_name',
  icon: 'Bell',
  path: NOTIFICATION_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 3,
  get description() {
    return i18n.t('notification.nav.module_name_desc');
  },
  permission: 'notification:dashboard:read',
  routes: [
    notificationDashboardRoute,
    notificationListRoute,
    notificationArchiveRoute,
    // 静态段先于 /notification/:id，避免 "templates" 被当作通知 id
    notificationTemplatesRoute,
    notificationSettingsRoute,
    notificationDetailRoute,
    notificationCenterRoute,
    notificationStatsRoute,
  ],
};

// ---- 第三部分：导航配置 ----
export const notificationNavConfig: ModuleNavConfig = {
  code: 'notification',
  get name() {
    return i18n.t('notification.nav.module_name');
  },
  nameKey: 'notification.nav.module_name',
  icon: 'Bell',
  path: NOTIFICATION_PATHS.root,
  permission: 'notification:dashboard:read',
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 3,
  get description() {
    return i18n.t('notification.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'notification-dashboard',
      get label() {
        return i18n.t('notification.nav.notification-dashboard');
      },
      labelKey: 'notification.nav.notification-dashboard',
      icon: 'LayoutDashboard',
      path: NOTIFICATION_PATHS.dashboard,
      permission: 'notification:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('notification.nav.notification-dashboard_desc');
      },
    },
    {
      code: 'notification-list',
      get label() {
        return i18n.t('notification.nav.notification-list');
      },
      labelKey: 'notification.nav.notification-list',
      icon: 'ScrollText',
      path: NOTIFICATION_PATHS.list,
      permission: 'notification:dashboard:read',
      order: 1,
      group: 'setting',
      showInTabs: true,
      get description() {
        return i18n.t('notification.nav.notification-list_desc');
      },
    },
    {
      code: 'notification-archive',
      get label() {
        return i18n.t('notification.nav.notification-archive');
      },
      labelKey: 'notification.nav.notification-archive',
      icon: 'Archive',
      path: NOTIFICATION_PATHS.archive,
      permission: 'notification:dashboard:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('notification.nav.notification-archive_desc');
      },
    },
    {
      code: 'notification-center',
      get label() {
        return i18n.t('notification.nav.notification-center');
      },
      labelKey: 'notification.nav.notification-center',
      icon: 'Bell',
      path: NOTIFICATION_PATHS.center,
      permission: 'notification:dashboard:read',
      order: 3,
      group: 'setting',
      get description() {
        return i18n.t('notification.nav.notification-center_desc');
      },
    },
    {
      code: 'notification-statistics',
      get label() {
        return i18n.t('notification.nav.notification-statistics');
      },
      labelKey: 'notification.nav.notification-statistics',
      icon: 'BarChart3',
      path: NOTIFICATION_PATHS.statistics,
      permission: 'notification:dashboard:read',
      order: 1,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('notification.nav.notification-statistics_desc');
      },
    },
    {
      code: 'notification-templates',
      get label() {
        return i18n.t('notification.nav.notification-templates');
      },
      labelKey: 'notification.nav.notification-templates',
      icon: 'FileText',
      path: NOTIFICATION_PATHS.templates,
      permission: 'notification:dashboard:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('notification.nav.notification-templates_desc');
      },
    },
    {
      code: 'notification-settings',
      get label() {
        return i18n.t('notification.nav.notification-settings');
      },
      labelKey: 'notification.nav.notification-settings',
      icon: 'Settings',
      path: NOTIFICATION_PATHS.settings,
      permission: 'notification:dashboard:read',
      order: 4,
      group: 'setting',
      showInTabs: true,
      get description() {
        return i18n.t('notification.nav.notification-settings_desc');
      },
    },
  ],
};
