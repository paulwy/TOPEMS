import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 GIS_PATHS.xxx，而非硬编码字符串

export const GIS_PATHS = {
  root: '/gis',
  dashboard: '/gis/dashboard',
  map: '/gis/map',
  tracking: '/gis/tracking',
  fence: '/gis/fence',
  devices: '/gis/devices',
  geodata: '/gis/geodata',
  baseMaps: '/gis/base-maps',
  spatial: '/gis/spatial',
  locations: '/gis/locations',
  sync: '/gis/sync',
} as const;
export interface DashboardPageProps {}

const dashboardRoute: RouteConfigV2 = {
  path: GIS_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/gis/DashboardPage'), 'DashboardPage'),
  module: 'gis',
  get title() {
    return i18n.t('gis.nav.gis-dashboard');
  },
  titleKey: 'gis.nav.gis-dashboard',
  code: 'gis-dashboard',
  requiredPermissions: ['gis:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const gisMapRoute: RouteConfigV2 = {
  path: GIS_PATHS.map,
  element: lazyWithRetry(() => import('@/components/gis/index'), 'GisMapPage'),
  module: 'gis',
  get title() {
    return i18n.t('gis.nav.gis-map');
  },
  titleKey: 'gis.nav.gis-map',
  code: 'gis-map',
  requiredPermissions: ['gis:map:read', 'gis:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'process',
};

const gisTrackingRoute: RouteConfigV2 = {
  path: GIS_PATHS.tracking,
  element: lazyWithRetry(() => import('@/components/gis/GisTrackingPage'), 'GisTrackingPage'),
  module: 'gis',
  get title() {
    return i18n.t('gis.nav.gis-tracking');
  },
  titleKey: 'gis.nav.gis-tracking',
  code: 'gis-tracking',
  requiredPermissions: ['gis:tracking:read', 'gis:dashboard:read'],
  action: 'read',
  template: 'stats',
  group: 'process',
};

const gisFenceRoute: RouteConfigV2 = {
  path: GIS_PATHS.fence,
  element: lazyWithRetry(() => import('@/components/gis/GisFencePage'), 'GisFencePage'),
  module: 'gis',
  get title() {
    return i18n.t('gis.nav.gis-fence');
  },
  titleKey: 'gis.nav.gis-fence',
  code: 'gis-fence',
  requiredPermissions: ['gis:fence:read', 'gis:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

// ---- 路由配置（供路由系统使用） ----
export const gisModuleConfig: RouteModuleConfig = {
  code: 'gis',
  get name() {
    return i18n.t('shared.config.gis_name');
  },
  nameKey: 'shared.config.gis_name',
  icon: 'Map',
  path: GIS_PATHS.root,
  source: 'plugin',
  suite: 'platform',
  status: 'online',
  order: 12,
  get description() {
    return i18n.t('gis.nav.module_name_desc');
  },
  permission: 'gis:dashboard:read',
  routes: [
    dashboardRoute,
    gisMapRoute,
    gisTrackingRoute,
    gisFenceRoute,
    {
      path: GIS_PATHS.devices,
      element: lazyWithRetry(() => import('@/components/gis/DevicePage'), 'DevicePage'),
      module: 'gis',
      code: 'gis-devices',
      get title() {
        return i18n.t('gis.nav.gis-devices');
      },
      titleKey: 'gis.nav.gis-devices',
      template: 'list',
      group: 'master',
      requiredPermissions: ['gis:dashboard:read'],
      action: 'read',
    } as unknown as RouteConfigV2,
    {
      path: GIS_PATHS.geodata,
      element: lazyWithRetry(() => import('@/components/gis/GeoDataPage'), 'GeoDataPage'),
      module: 'gis',
      code: 'gis-geodata',
      get title() {
        return i18n.t('gis.nav.gis-geodata');
      },
      titleKey: 'gis.nav.gis-geodata',
      template: 'list',
      group: 'master',
      requiredPermissions: ['gis:geodata:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: GIS_PATHS.baseMaps,
      element: lazyWithRetry(() => import('@/components/gis/BaseMapPage'), 'BaseMapPage'),
      module: 'gis',
      code: 'gis-base-maps',
      get title() {
        return i18n.t('gis.nav.gis-base-maps');
      },
      titleKey: 'gis.nav.gis-base-maps',
      template: 'list',
      group: 'master',
      requiredPermissions: ['gis:map:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: GIS_PATHS.locations,
      element: lazyWithRetry(() => import('@/components/gis/GisLocationPage'), 'GisLocationPage'),
      module: 'gis',
      code: 'gis-locations',
      get title() {
        return i18n.t('gis.nav.gis-locations');
      },
      titleKey: 'gis.nav.gis-locations',
      template: 'list',
      group: 'master',
      requiredPermissions: ['gis:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: GIS_PATHS.spatial,
      element: lazyWithRetry(
        () => import('@/components/gis/SpatialAnalysisPage'),
        'SpatialAnalysisPage'
      ),
      module: 'gis',
      code: 'gis-spatial-analysis',
      get title() {
        return i18n.t('gis.nav.gis-spatial-analysis');
      },
      titleKey: 'gis.nav.gis-spatial-analysis',
      template: 'stats',
      group: 'process',
      requiredPermissions: ['gis:geodata:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: GIS_PATHS.sync,
      element: lazyWithRetry(() => import('@/components/gis/GisSyncPage'), 'GisSyncPage'),
      module: 'gis',
      code: 'gis-sync',
      get title() {
        return i18n.t('gis.nav.gis-sync');
      },
      titleKey: 'gis.nav.gis-sync',
      template: 'settings',
      group: 'process',
      requiredPermissions: ['gis:geodata:read'],
      action: 'write',
    } as RouteConfigV2,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const gisNavConfig: ModuleNavConfig = {
  code: 'gis',
  get name() {
    return i18n.t('gis.nav.module_name');
  },
  nameKey: 'gis.nav.module_name',
  icon: 'Map',
  path: GIS_PATHS.root,
  permission: 'gis:dashboard:read',
  source: 'plugin',
  suite: 'platform',
  status: 'online',
  order: 12,
  get description() {
    return i18n.t('gis.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'gis-dashboard',
      get label() {
        return i18n.t('gis.nav.gis-dashboard');
      },
      labelKey: 'gis.nav.gis-dashboard',
      icon: 'LayoutDashboard',
      path: GIS_PATHS.dashboard,
      permission: 'gis:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('gis.nav.gis-dashboard_desc');
      },
    },
    {
      code: 'gis-map',
      get label() {
        return i18n.t('gis.nav.gis-map');
      },
      labelKey: 'gis.nav.gis-map',
      icon: 'MapPin',
      path: GIS_PATHS.map,
      permission: 'gis:map:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('gis.nav.gis-map_desc');
      },
    },
    {
      code: 'gis-tracking',
      get label() {
        return i18n.t('gis.nav.gis-tracking');
      },
      labelKey: 'gis.nav.gis-tracking',
      icon: 'Navigation',
      path: GIS_PATHS.tracking,
      permission: 'gis:tracking:read',
      order: 2,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('gis.nav.gis-tracking_desc');
      },
    },
    {
      code: 'gis-fence',
      get label() {
        return i18n.t('gis.nav.gis-fence');
      },
      labelKey: 'gis.nav.gis-fence',
      icon: 'MapPin',
      path: GIS_PATHS.fence,
      permission: 'gis:fence:read',
      order: 3,
      group: 'process',
      get description() {
        return i18n.t('gis.nav.gis-fence_desc');
      },
    },
    {
      code: 'gis-devices',
      get label() {
        return i18n.t('gis.nav.gis-devices');
      },
      labelKey: 'gis.nav.gis-devices',
      icon: 'MapPin',
      path: GIS_PATHS.devices,
      permission: 'gis:dashboard:read',
      order: 5,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('gis.nav.gis-devices_desc');
      },
    },
    {
      code: 'gis-geodata',
      get label() {
        return i18n.t('gis.nav.gis-geodata');
      },
      labelKey: 'gis.nav.gis-geodata',
      icon: 'Database',
      path: GIS_PATHS.geodata,
      permission: 'gis:geodata:read',
      order: 4,
      group: 'master',
      get description() {
        return i18n.t('gis.nav.gis-geodata_desc');
      },
    },
    {
      code: 'gis-base-maps',
      get label() {
        return i18n.t('gis.nav.gis-base-maps');
      },
      labelKey: 'gis.nav.gis-base-maps',
      icon: 'Layers',
      path: GIS_PATHS.baseMaps,
      permission: 'gis:map:read',
      order: 6,
      group: 'master',
      get description() {
        return i18n.t('gis.nav.gis-base-maps_desc');
      },
    },
    {
      code: 'gis-locations',
      get label() {
        return i18n.t('gis.nav.gis-locations');
      },
      labelKey: 'gis.nav.gis-locations',
      icon: 'MapPin',
      path: GIS_PATHS.locations,
      permission: 'gis:read',
      order: 8,
      group: 'master',
      get description() {
        return i18n.t('gis.nav.gis-locations_desc');
      },
    },
    {
      code: 'gis-spatial-analysis',
      get label() {
        return i18n.t('gis.nav.gis-spatial-analysis');
      },
      labelKey: 'gis.nav.gis-spatial-analysis',
      icon: 'Box',
      path: GIS_PATHS.spatial,
      permission: 'gis:geodata:read',
      order: 7,
      group: 'process',
      get description() {
        return i18n.t('gis.nav.gis-spatial-analysis_desc');
      },
    },
    {
      code: 'gis-sync',
      get label() {
        return i18n.t('gis.nav.gis-sync');
      },
      labelKey: 'gis.nav.gis-sync',
      icon: 'CloudUpload',
      path: GIS_PATHS.sync,
      permission: 'gis:geodata:read',
      order: 8,
      group: 'process',
      get description() {
        return i18n.t('gis.nav.gis-sync_desc');
      },
    },
  ],
};
