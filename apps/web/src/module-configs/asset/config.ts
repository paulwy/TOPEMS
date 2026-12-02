import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

/** DashboardPage 路由 Props · 模板=dashboard */
interface DashboardPageProps {
  /** 仪表盘视图类型 */
  variant?: 'overview' | 'executive';
  /** 看板全局筛选条件 */
  filters?: Record<string, unknown>;
}

/** AssetListPage 路由 Props · 模板=list */
interface AssetListPageProps {
  /** 分页页码，默认 1 */
  page?: number;
  /** 分页大小，默认 20 */
  pageSize?: number;
  /** 列表筛选条件键值对 */
  filters?: Record<string, unknown>;
}

/** CategoryManagementPage 路由 Props · 模板=list */
interface CategoryManagementPageProps {
  /** 分页页码，默认 1 */
  page?: number;
  /** 分页大小，默认 20 */
  pageSize?: number;
  /** 列表筛选条件键值对 */
  filters?: Record<string, unknown>;
}

/** DepreciationPage 路由 Props · 模板=form */
interface DepreciationPageProps {
  /** 表单三态：新建 / 编辑 / 只读 */
  mode?: 'create' | 'edit' | 'view';
  /** 表单回填初始值 */
  initialValues?: Record<string, unknown>;
}

/** TransferPage 路由 Props · 模板=form */
interface TransferPageProps {
  /** 表单三态：新建 / 编辑 / 只读 */
  mode?: 'create' | 'edit' | 'view';
  /** 表单回填初始值 */
  initialValues?: Record<string, unknown>;
}
export const ASSET_PATHS = {
  root: '/asset',
  dashboard: '/asset/dashboard',
  list: '/asset/list',
  categories: '/asset/categories',
  depreciation: '/asset/depreciation',
  transfers: '/asset/transfers',
} as const;

export const assetModuleConfig: RouteModuleConfig = {
  code: 'asset',
  get name() {
    return i18n.t('shared.config.asset_name');
  },
  nameKey: 'shared.config.asset_name',
  icon: 'Package',
  path: ASSET_PATHS.root,
  source: 'plugin',
  suite: 'collaboration',
  status: 'online',
  order: 91,
  get description() {
    return i18n.t('asset.nav.module_name_desc');
  },
  permission: 'asset:list:read',
  routes: [
    {
      path: ASSET_PATHS.dashboard,
      element: lazyWithRetry(() => import('@/components/asset/DashboardPage'), 'DashboardPage'),
      module: 'asset',
      get title() {
        return i18n.t('asset.nav.asset-dashboard');
      },
      titleKey: 'asset.nav.asset-dashboard',
      code: 'asset-dashboard',
      requiredPermissions: ['asset:dashboard:read'],
      action: 'read',
      template: 'dashboard',
      group: 'overview',
    } satisfies RouteConfigV2<DashboardPageProps>,
    {
      path: ASSET_PATHS.list,
      element: lazyWithRetry(() => import('@/components/asset/AssetListPage'), 'AssetListPage'),
      module: 'asset',
      code: 'asset-list',
      get title() {
        return i18n.t('asset.nav.asset-list');
      },
      titleKey: 'asset.nav.asset-list',
      template: 'list',
      group: 'business',
      requiredPermissions: ['asset:list:read'],
      action: 'read',
    } satisfies RouteConfigV2<AssetListPageProps>,
    {
      path: ASSET_PATHS.categories,
      element: lazyWithRetry(
        () => import('@/components/asset/CategoryManagementPage'),
        'CategoryManagementPage'
      ),
      module: 'asset',
      code: 'asset-categories',
      get title() {
        return i18n.t('asset.nav.asset-categories');
      },
      titleKey: 'asset.nav.asset-categories',
      template: 'list',
      group: 'master',
      requiredPermissions: ['asset:category:read'],
      action: 'read',
    } satisfies RouteConfigV2<CategoryManagementPageProps>,
    {
      path: ASSET_PATHS.depreciation,
      element: lazyWithRetry(
        () => import('@/components/asset/DepreciationPage'),
        'DepreciationPage'
      ),
      module: 'asset',
      code: 'asset-depreciation',
      get title() {
        return i18n.t('asset.nav.asset-depreciation');
      },
      titleKey: 'asset.nav.asset-depreciation',
      template: 'form',
      group: 'analytics',
      requiredPermissions: ['asset:depreciation:read'],
      action: 'read',
    } satisfies RouteConfigV2<DepreciationPageProps>,
    {
      path: ASSET_PATHS.transfers,
      element: lazyWithRetry(() => import('@/components/asset/TransferPage'), 'TransferPage'),
      module: 'asset',
      code: 'asset-transfers',
      get title() {
        return i18n.t('asset.nav.asset-transfers');
      },
      titleKey: 'asset.nav.asset-transfers',
      template: 'form',
      group: 'process',
      requiredPermissions: ['asset:transfer:read'],
      action: 'read',
    } satisfies RouteConfigV2<TransferPageProps>,
  ],
};

export const assetNavConfig: ModuleNavConfig = {
  code: 'asset',
  get name() {
    return i18n.t('asset.nav.module_name');
  },
  nameKey: 'asset.nav.module_name',
  icon: 'Package',
  path: ASSET_PATHS.root,
  source: 'plugin' as const,
  suite: 'collaboration',
  order: 91,
  navItems: [
    {
      code: 'asset-dashboard',
      get label() {
        return i18n.t('asset.nav.asset-dashboard');
      },
      labelKey: 'asset.nav.asset-dashboard',
      icon: 'LayoutDashboard',
      path: ASSET_PATHS.dashboard,
      permission: 'asset:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('asset.nav.asset-dashboard_desc');
      },
    },
    {
      code: 'asset-list',
      get label() {
        return i18n.t('asset.nav.asset-list');
      },
      labelKey: 'asset.nav.asset-list',
      path: ASSET_PATHS.list,
      permission: 'asset:list:read',
      group: 'business',
      showInSidebar: true,
    },
    {
      code: 'asset-categories',
      get label() {
        return i18n.t('asset.nav.asset-categories');
      },
      labelKey: 'asset.nav.asset-categories',
      path: ASSET_PATHS.categories,
      permission: 'asset:category:read',
      group: 'master',
      showInSidebar: false,
    },
    {
      code: 'asset-depreciation',
      get label() {
        return i18n.t('asset.nav.asset-depreciation');
      },
      labelKey: 'asset.nav.asset-depreciation',
      path: ASSET_PATHS.depreciation,
      permission: 'asset:depreciation:read',
      group: 'analytics',
      showInSidebar: true,
    },
    {
      code: 'asset-transfers',
      get label() {
        return i18n.t('asset.nav.asset-transfers');
      },
      labelKey: 'asset.nav.asset-transfers',
      path: ASSET_PATHS.transfers,
      permission: 'asset:transfer:read',
      group: 'process',
      showInSidebar: true,
    },
  ],
};
