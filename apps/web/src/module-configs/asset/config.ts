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
export const ASSET_PATHS = {
  root: '/asset',
  dashboard: '/asset/dashboard',
  list: '/asset/list',
  categories: '/asset/categories',
  depreciation: '/asset/depreciation',
  /** 调拨单台账（默认入口：看单、审批、驳回、撤回） */
  transfers: '/asset/transfers',
  /** 新建调拨单表单 */
  transferNew: '/asset/transfers/new',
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
    } satisfies RouteConfigV2,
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
    } satisfies RouteConfigV2,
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
    } satisfies RouteConfigV2,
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
    } satisfies RouteConfigV2,
    {
      // 台账是调拨模块的默认入口：只看「有哪些调拨单、批没批」，
      // 新建表单单独一页（子路径），避免进模块就落在输入框上。
      path: ASSET_PATHS.transfers,
      element: lazyWithRetry(
        () => import('@/components/asset/AssetTransferLedgerPage'),
        'AssetTransferLedgerPage'
      ),
      module: 'asset',
      code: 'asset-transfers',
      get title() {
        return i18n.t('asset.nav.asset-transfers');
      },
      titleKey: 'asset.nav.asset-transfers',
      template: 'list',
      group: 'process',
      requiredPermissions: ['asset:transfer:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: ASSET_PATHS.transferNew,
      element: lazyWithRetry(() => import('@/components/asset/TransferPage'), 'TransferPage'),
      module: 'asset',
      code: 'asset-transfers-new',
      get title() {
        return i18n.t('asset.nav.asset-transfer-new');
      },
      titleKey: 'asset.nav.asset-transfer-new',
      template: 'form',
      group: 'process',
      parentPath: ASSET_PATHS.transfers,
      // 权限码只登记了 asset:transfer:read：不为一个新页面发明未登记的码，
      // 真正的写权限由后端 check_permission(ModulePermission::AssetWrite) 把关。
      requiredPermissions: ['asset:transfer:read'],
      action: 'read',
    } satisfies RouteConfigV2,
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
