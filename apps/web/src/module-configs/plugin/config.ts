import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 PLUGIN_PATHS.xxx，而非硬编码字符串

export const PLUGIN_PATHS = {
  root: '/plugin',
  dashboard: '/plugin/dashboard',
  marketplace: '/plugin/marketplace',
  upload: '/plugin/upload',
  detail: '/plugin/:id',
} as const;
export interface DashboardPageProps {}

interface PluginMarketplacePageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface PluginUploadPageProps {
  mode?: 'create' | 'edit' | 'view';
  initialValues?: Record<string, unknown>;
}

interface PluginDetailPageProps {
  id?: string;
  entityType?: string;
}

const dashboardRoute: RouteConfigV2<DashboardPageProps> = {
  path: PLUGIN_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/plugin/DashboardPage'), 'DashboardPage'),
  module: 'plugin',
  get title() {
    return i18n.t('plugin.nav.plugin-dashboard');
  },
  titleKey: 'plugin.nav.plugin-dashboard',
  code: 'plugin-dashboard',
  requiredPermissions: ['plugin:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const pluginMarketplaceRoute: RouteConfigV2<PluginMarketplacePageProps> = {
  path: PLUGIN_PATHS.marketplace,
  element: lazyWithRetry(
    () => import('@/components/plugin/PluginMarketplacePage'),
    'PluginMarketplacePage'
  ),
  module: 'plugin',
  get title() {
    return i18n.t('plugin.nav.plugin-marketplace');
  },
  titleKey: 'plugin.nav.plugin-marketplace',
  code: 'plugin-marketplace',
  // P4-D: 浏览市场无需权限
  requiredPermissions: [],
  action: 'read',
  template: 'list',
  group: 'setting',
};

const pluginUploadRoute: RouteConfigV2<PluginUploadPageProps> = {
  path: PLUGIN_PATHS.upload,
  element: lazyWithRetry(() => import('@/components/plugin/PluginUploadPage'), 'PluginUploadPage'),
  module: 'plugin',
  get title() {
    return i18n.t('plugin.nav.plugin-upload');
  },
  titleKey: 'plugin.nav.plugin-upload',
  code: 'plugin-upload',
  // 写操作保留 admin 权限
  requiredPermissions: ['admin:plugin:write'],
  action: 'write',
  template: 'form',
  group: 'setting',
};

const pluginDetailRoute: RouteConfigV2<PluginDetailPageProps> = {
  path: PLUGIN_PATHS.detail,
  element: lazyWithRetry(() => import('@/components/plugin/PluginDetailPage'), 'PluginDetailPage'),
  module: 'plugin',
  get title() {
    return i18n.t('plugin.nav.plugin-detail');
  },
  titleKey: 'plugin.nav.plugin-detail',
  code: 'plugin-detail',
  requiredPermissions: [],
  action: 'read',
  template: 'detail',
  group: 'business',
};

// ---- 路由配置（供路由系统使用） ----
export const pluginModuleConfig: RouteModuleConfig = {
  code: 'plugin',
  get name() {
    return i18n.t('shared.config.plugin_name');
  },
  nameKey: 'shared.config.plugin_name',
  icon: 'Puzzle',
  path: PLUGIN_PATHS.root,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 21,
  get description() {
    return i18n.t('plugin.nav.module_name_desc');
  },
  // P4-D: 权限降级 — 扩展市场对所有已登录用户可见
  // 仅管理操作（上传/发布）仍需 admin 权限
  permission: undefined,
  routes: [dashboardRoute, pluginMarketplaceRoute, pluginUploadRoute, pluginDetailRoute],
};

// ---- 导航配置（供导航注册表使用） ----
export const pluginNavConfig: ModuleNavConfig = {
  code: 'plugin',
  get name() {
    return i18n.t('plugin.nav.module_name');
  },
  nameKey: 'plugin.nav.module_name',
  icon: 'Puzzle',
  path: PLUGIN_PATHS.root,
  // P4-D: 扩展市场导航入口对所有已登录用户可见
  permission: undefined,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 21,
  get description() {
    return i18n.t('plugin.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'plugin-dashboard',
      get label() {
        return i18n.t('plugin.nav.plugin-dashboard');
      },
      labelKey: 'plugin.nav.plugin-dashboard',
      icon: 'LayoutDashboard',
      path: PLUGIN_PATHS.dashboard,
      permission: 'plugin:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('plugin.nav.plugin-dashboard_desc');
      },
    },
    {
      code: 'plugin-marketplace',
      get label() {
        return i18n.t('plugin.nav.plugin-marketplace');
      },
      labelKey: 'plugin.nav.plugin-marketplace',
      icon: 'ShoppingCart',
      path: PLUGIN_PATHS.marketplace,
      permission: 'plugin:marketplace:read',
      order: 1,
      group: 'setting',
      showInTabs: true,
      get description() {
        return i18n.t('plugin.nav.plugin-marketplace_desc');
      },
    },
    {
      code: 'plugin-upload',
      get label() {
        return i18n.t('plugin.nav.plugin-upload');
      },
      labelKey: 'plugin.nav.plugin-upload',
      icon: 'Upload',
      path: PLUGIN_PATHS.upload,
      // 上传/开发操作保留 admin 权限
      permission: 'admin:plugin:write',
      order: 2,
      group: 'setting',
      showInTabs: true,
      get description() {
        return i18n.t('plugin.nav.plugin-upload_desc');
      },
    },
  ],
};
