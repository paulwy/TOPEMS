import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

interface WmsDashboardPageProps {}
interface WarehouseManagementPageProps {
  warehouseId?: string;
}
interface LocationPageProps {
  warehouseId?: string;
}
interface InboundPageProps {
  status?: string;
}
interface StockInFormProps {
  orderId?: string;
  warehouseId?: string;
  items?: Array<Record<string, unknown>>;
}
interface WmsInboundDetailPageProps {
  id?: string;
}
interface OutboundPageProps {
  status?: string;
}
interface WmsOutboundDetailPageProps {
  id?: string;
}
interface InventoryPageProps {
  warehouseId?: string;
  sku?: string;
}
interface SupplierManagementPageProps {}
interface SupplierDetailPageProps {
  id?: string;
}
interface WmsStockTakeDetailPageProps {
  id?: string;
}

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 WMS_PATHS.xxx，而非硬编码字符串
export const WMS_PATHS = {
  root: '/wms',
  dashboard: '/wms/dashboard',
  warehouseManagement: '/wms/warehouse-management',
  locationManagement: '/wms/location-management',
  batchManagement: '/wms/batch-management',
  serialNumber: '/wms/serial-number',
  inbound: '/wms/inbound',
  inboundOrder: '/wms/inbound-order',
  outbound: '/wms/outbound',
  outboundOrder: '/wms/outbound-order',
  transfer: '/wms/transfer',
  stockTake: '/wms/stock-take',
  replenishment: '/wms/replenishment',
  inventory: '/wms/inventory',
  inventoryReport: '/wms/inventory-report',
  supplierManagement: '/wms/supplier-management',
  supplierDetail: '/wms/supplier-detail/:id',
  area: '/wms/area',
  settingLocationRule: '/wms/setting/location-rule',
  settingFifoPolicy: '/wms/setting/fifo-policy',
  settingInventoryCycle: '/wms/setting/inventory-cycle',
  settingInventoryThreshold: '/wms/setting/inventory-threshold',
  WmsInventoryTurnover: '/wms/analytics/inventory-turnover',
  WmsAgePareto: '/wms/analytics/age-pareto',
  WmsFlowTrend: '/wms/analytics/flow-trend',
  WmsAbcAnalysis: '/wms/analytics/abc-analysis',
  WmsLocationUtil: '/wms/analytics/location-utilization',
  WmsOrderFulfillment: '/wms/analytics/order-fulfillment',
  WmsInboundDetail: '/wms/inbound-orders/:id',
  WmsOutboundDetail: '/wms/outbound-orders/:id',
  WmsStockTakeDetail: '/wms/stock-takes/:id',
  WmsTransferDetail: '/wms/transfer-orders/:id',
  WmsWavePickDetail: '/wms/wave-picks/:id',
  WmsMovementDetail: '/wms/inventory-movements/:id',
  stocktake: '/wms/stocktake',
} as const;

// ---- 路由配置（供路由系统使用） ----
const wmsDashboardRoute: RouteConfigV2<WmsDashboardPageProps> = {
  path: WMS_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/wms/DashboardPage'), 'DashboardPage'),
  module: 'wms',
  code: 'wms-dashboard',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['wms:dashboard:read'],
  action: 'read',
};

const warehouseManagementRoute: RouteConfigV2<WarehouseManagementPageProps> = {
  path: WMS_PATHS.warehouseManagement,
  element: lazyWithRetry(
    () => import('@/components/wms/WarehouseManagementPage'),
    'WarehouseManagementPage'
  ),
  module: 'wms',
  code: 'wms-warehouses',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'list',
  group: 'master',
  requiredPermissions: ['wms:warehouse:read'],
  action: 'read',
};

const locationManagementRoute: RouteConfigV2<LocationPageProps> = {
  path: WMS_PATHS.locationManagement,
  element: lazyWithRetry(() => import('@/components/wms/LocationPage'), 'LocationPage'),
  module: 'wms',
  code: 'wms-locations',
  get title() {
    return i18n.t('wms.nav.wms-locations');
  },
  titleKey: 'wms.nav.wms-locations',
  template: 'tree',
  group: 'master',
  requiredPermissions: ['wms:location:read'],
  action: 'read',
};

const inboundRoute: RouteConfigV2<InboundPageProps> = {
  path: WMS_PATHS.inbound,
  element: lazyWithRetry(() => import('@/components/wms/InboundPage'), 'InboundPage'),
  module: 'wms',
  code: 'wms-inbound',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'list',
  group: 'process',
  requiredPermissions: ['wms:inbound:read'],
  action: 'read',
};

const stockInFormRoute: RouteConfigV2<StockInFormProps> =
  inboundRoute as RouteConfigV2<StockInFormProps>;

const wmsInboundDetailRoute: RouteConfigV2<WmsInboundDetailPageProps> = {
  path: WMS_PATHS.WmsInboundDetail,
  element: lazyWithRetry(
    () => import('@/components/wms/WmsInboundDetailPage'),
    'WmsInboundDetailPage'
  ),
  module: 'wms',
  code: 'wms-inbound-detail',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['wms:inbound:read'],
  action: 'read',
};

const outboundRoute: RouteConfigV2<OutboundPageProps> = {
  path: WMS_PATHS.outbound,
  element: lazyWithRetry(() => import('@/components/wms/OutboundPage'), 'OutboundPage'),
  module: 'wms',
  code: 'wms-outbound',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'list',
  group: 'process',
  requiredPermissions: ['wms:outbound:read'],
  action: 'read',
};

const wmsOutboundDetailRoute: RouteConfigV2<WmsOutboundDetailPageProps> = {
  path: WMS_PATHS.WmsOutboundDetail,
  element: lazyWithRetry(
    () => import('@/components/wms/WmsOutboundDetailPage'),
    'WmsOutboundDetailPage'
  ),
  module: 'wms',
  code: 'wms-outbound-detail',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['wms:outbound:read'],
  action: 'read',
};

const inventoryRoute: RouteConfigV2<InventoryPageProps> = {
  path: WMS_PATHS.inventory,
  element: lazyWithRetry(() => import('@/components/wms/InventoryPage'), 'InventoryPage'),
  module: 'wms',
  code: 'wms-items',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'list',
  group: 'analytics',
  requiredPermissions: ['wms:inventory:read'],
  action: 'read',
};

const supplierManagementRoute: RouteConfigV2<SupplierManagementPageProps> = {
  path: WMS_PATHS.supplierManagement,
  element: lazyWithRetry(
    () => import('@/components/wms/SupplierManagementPage'),
    'SupplierManagementPage'
  ),
  module: 'wms',
  code: 'wms-supplier-management',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'list',
  group: 'master',
  requiredPermissions: ['wms:supplier:read'],
  action: 'read',
};

const supplierDetailRoute: RouteConfigV2<SupplierDetailPageProps> = {
  path: WMS_PATHS.supplierDetail,
  element: lazyWithRetry(() => import('@/components/wms/SupplierDetailPage'), 'SupplierDetailPage'),
  module: 'wms',
  code: 'wms-supplier-detail',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'detail',
  group: 'master',
  requiredPermissions: ['wms:supplier:read'],
  action: 'read',
};

const wmsStockTakeDetailRoute: RouteConfigV2<WmsStockTakeDetailPageProps> = {
  path: WMS_PATHS.WmsStockTakeDetail,
  element: lazyWithRetry(
    () => import('@/components/wms/WmsStockTakeDetailPage'),
    'WmsStockTakeDetailPage'
  ),
  module: 'wms',
  code: 'wms-stocktake-detail',
  get title() {
    return i18n.t('wms.nav.wms-dashboard');
  },
  titleKey: 'wms.nav.wms-dashboard',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['wms:stocktake:read'],
  action: 'read',
};

const wmsStocktakeRoute: RouteConfigV2<Record<string, never>> = {
  path: WMS_PATHS.stocktake,
  element: lazyWithRetry(() => import('@/components/wms/WmsStocktakePage'), 'WmsStocktakePage'),
  module: 'wms',
  code: 'wms-stocktake',
  get title() {
    return i18n.t('wms.nav.wms-stocktake');
  },
  titleKey: 'wms.nav.wms-stocktake',
  template: 'list',
  group: 'business',
  requiredPermissions: ['wms:stocktake:read'],
  action: 'read',
};

const wmsRoutes: RouteConfigV2[] = [
  wmsDashboardRoute,
  warehouseManagementRoute,
  locationManagementRoute,
  {
    path: WMS_PATHS.batchManagement,
    element: lazyWithRetry(
      () => import('@/components/wms/BatchManagementPage'),
      'BatchManagementPage'
    ),
    module: 'wms',
    code: 'wms-batches',
    get title() {
      return i18n.t('wms.nav.wms-batches');
    },
    titleKey: 'wms.nav.wms-batches',
    template: 'list',
    group: 'master',
    requiredPermissions: ['wms:batch:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.serialNumber,
    element: lazyWithRetry(() => import('@/components/wms/SerialNumberPage'), 'SerialNumberPage'),
    module: 'wms',
    code: 'wms-serial-number',
    get title() {
      return i18n.t('wms.nav.wms-serial-number');
    },
    titleKey: 'wms.nav.wms-serial-number',
    template: 'list',
    group: 'master',
    requiredPermissions: ['wms:serial_number:read'],
    action: 'read',
  },
  stockInFormRoute,
  {
    path: WMS_PATHS.inboundOrder,
    element: lazyWithRetry(() => import('@/components/wms/InboundOrderPage'), 'InboundOrderPage'),
    module: 'wms',
    code: 'wms-inbound-order',
    get title() {
      return i18n.t('wms.nav.wms-inbound-order');
    },
    titleKey: 'wms.nav.wms-inbound-order',
    template: 'list',
    group: 'process',
    requiredPermissions: ['wms:inbound:read'],
    action: 'read',
  },
  outboundRoute,
  {
    path: WMS_PATHS.outboundOrder,
    element: lazyWithRetry(() => import('@/components/wms/OutboundOrderPage'), 'OutboundOrderPage'),
    module: 'wms',
    code: 'wms-outbound-order',
    get title() {
      return i18n.t('wms.nav.wms-outbound-order');
    },
    titleKey: 'wms.nav.wms-outbound-order',
    template: 'list',
    group: 'process',
    requiredPermissions: ['wms:outbound:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.transfer,
    element: lazyWithRetry(() => import('@/components/wms/TransferPage'), 'TransferPage'),
    module: 'wms',
    code: 'wms-transfer',
    get title() {
      return i18n.t('wms.nav.wms-transfer');
    },
    titleKey: 'wms.nav.wms-transfer',
    template: 'list',
    group: 'process',
    requiredPermissions: ['wms:transfer:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.stockTake,
    element: lazyWithRetry(() => import('@/components/wms/StockTakePage'), 'StockTakePage'),
    module: 'wms',
    code: 'wms-inventory-check',
    get title() {
      return i18n.t('wms.nav.wms-inventory-check');
    },
    titleKey: 'wms.nav.wms-inventory-check',
    template: 'list',
    group: 'process',
    requiredPermissions: ['wms:inventory_check:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.replenishment,
    element: lazyWithRetry(() => import('@/components/wms/ReplenishmentPage'), 'ReplenishmentPage'),
    module: 'wms',
    code: 'wms-replenishment',
    get title() {
      return i18n.t('wms.nav.wms-replenishment');
    },
    titleKey: 'wms.nav.wms-replenishment',
    template: 'list',
    group: 'process',
    requiredPermissions: ['wms:replenishment:read'],
    action: 'read',
  },
  inventoryRoute,
  {
    path: WMS_PATHS.inventoryReport,
    element: lazyWithRetry(
      () => import('@/components/wms/InventoryReportPage'),
      'InventoryReportPage'
    ),
    module: 'wms',
    code: 'wms-inventory-report',
    get title() {
      return i18n.t('wms.nav.wms-inventory-report');
    },
    titleKey: 'wms.nav.wms-inventory-report',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:report:read'],
    action: 'read',
  },
  supplierManagementRoute,
  supplierDetailRoute,
  {
    path: WMS_PATHS.area,
    element: lazyWithRetry(() => import('@/components/wms/WmsAreaPage'), 'WmsAreaPage'),
    module: 'wms',
    code: 'wms-area',
    get title() {
      return i18n.t('wms.nav.wms-area');
    },
    titleKey: 'wms.nav.wms-area',
    template: 'tree',
    group: 'master',
    requiredPermissions: ['wms:area:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.settingLocationRule,
    element: lazyWithRetry(
      () => import('@/components/wms/setting/LocationRulePage'),
      'LocationRulePage'
    ),
    module: 'wms',
    code: 'wms-location-rule',
    get title() {
      return i18n.t('wms.nav.wms-location-rule');
    },
    titleKey: 'wms.nav.wms-location-rule',
    template: 'settings',
    group: 'setting',
    requiredPermissions: ['wms:location_rule:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.settingFifoPolicy,
    element: lazyWithRetry(
      () => import('@/components/wms/setting/FifoPolicyPage'),
      'FifoPolicyPage'
    ),
    module: 'wms',
    code: 'wms-fifo-policy',
    get title() {
      return i18n.t('wms.nav.wms-fifo-policy');
    },
    titleKey: 'wms.nav.wms-fifo-policy',
    template: 'settings',
    group: 'setting',
    requiredPermissions: ['wms:fifo_policy:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.settingInventoryCycle,
    element: lazyWithRetry(
      () => import('@/components/wms/setting/InventoryCyclePage'),
      'InventoryCyclePage'
    ),
    module: 'wms',
    code: 'wms-inventory-cycle',
    get title() {
      return i18n.t('wms.nav.wms-inventory-cycle');
    },
    titleKey: 'wms.nav.wms-inventory-cycle',
    template: 'settings',
    group: 'setting',
    requiredPermissions: ['wms:inventory_cycle:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.settingInventoryThreshold,
    element: lazyWithRetry(
      () => import('@/components/wms/setting/InventoryThresholdPage'),
      'InventoryThresholdPage'
    ),
    module: 'wms',
    code: 'wms-inventory-threshold',
    get title() {
      return i18n.t('wms.nav.wms-inventory-threshold');
    },
    titleKey: 'wms.nav.wms-inventory-threshold',
    template: 'settings',
    group: 'setting',
    requiredPermissions: ['wms:inventory_threshold:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsInventoryTurnover,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsInventoryTurnoverPage'),
      'WmsInventoryTurnoverPage'
    ),
    module: 'wms',
    code: 'wms-analytics-turnover',
    get title() {
      return i18n.t('wms.nav.wms-analytics-turnover');
    },
    titleKey: 'wms.nav.wms-analytics-turnover',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:turnover:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsAgePareto,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsAgeParetoPage'),
      'WmsAgeParetoPage'
    ),
    module: 'wms',
    code: 'wms-analytics-pareto',
    get title() {
      return i18n.t('wms.nav.wms-analytics-pareto');
    },
    titleKey: 'wms.nav.wms-analytics-pareto',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:pareto:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsFlowTrend,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsFlowTrendPage'),
      'WmsFlowTrendPage'
    ),
    module: 'wms',
    code: 'wms-analytics-flow',
    get title() {
      return i18n.t('wms.nav.wms-analytics-flow');
    },
    titleKey: 'wms.nav.wms-analytics-flow',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:flow:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsAbcAnalysis,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsAbcAnalysisPage'),
      'WmsAbcAnalysisPage'
    ),
    module: 'wms',
    code: 'wms-analytics-abc',
    get title() {
      return i18n.t('wms.nav.wms-analytics-abc');
    },
    titleKey: 'wms.nav.wms-analytics-abc',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:abc:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsLocationUtil,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsLocationUtilizationPage'),
      'WmsLocationUtilizationPage'
    ),
    module: 'wms',
    code: 'wms-analytics-locutil',
    get title() {
      return i18n.t('wms.nav.wms-analytics-locutil');
    },
    titleKey: 'wms.nav.wms-analytics-locutil',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:locutil:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsOrderFulfillment,
    element: lazyWithRetry(
      () => import('@/components/wms/analytics/WmsOrderFulfillmentPage'),
      'WmsOrderFulfillmentPage'
    ),
    module: 'wms',
    code: 'wms-analytics-fulfillment',
    get title() {
      return i18n.t('wms.nav.wms-analytics-fulfillment');
    },
    titleKey: 'wms.nav.wms-analytics-fulfillment',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['wms:fulfillment:read'],
    action: 'read',
  },
  wmsStocktakeRoute,
  wmsInboundDetailRoute,
  wmsOutboundDetailRoute,
  wmsStockTakeDetailRoute,
  {
    path: WMS_PATHS.WmsTransferDetail,
    element: lazyWithRetry(
      () => import('@/components/wms/WmsTransferDetailPage'),
      'WmsTransferDetailPage'
    ),
    module: 'wms',
    code: 'wms-transfer-detail',
    get title() {
      return i18n.t('wms.nav.wms-transfer-detail');
    },
    titleKey: 'wms.nav.wms-transfer-detail',
    template: 'detail',
    group: 'business',
    requiredPermissions: ['wms:transfer:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsWavePickDetail,
    element: lazyWithRetry(
      () => import('@/components/wms/WmsWavePickDetailPage'),
      'WmsWavePickDetailPage'
    ),
    module: 'wms',
    code: 'wms-wavepick-detail',
    get title() {
      return i18n.t('wms.nav.wms-wavepick-detail');
    },
    titleKey: 'wms.nav.wms-wavepick-detail',
    template: 'detail',
    group: 'business',
    requiredPermissions: ['wms:wavepick:read'],
    action: 'read',
  },
  {
    path: WMS_PATHS.WmsMovementDetail,
    element: lazyWithRetry(
      () => import('@/components/wms/WmsInventoryMovementDetailPage'),
      'WmsInventoryMovementDetailPage'
    ),
    module: 'wms',
    code: 'wms-movement-detail',
    get title() {
      return i18n.t('wms.nav.wms-movement-detail');
    },
    titleKey: 'wms.nav.wms-movement-detail',
    template: 'detail',
    group: 'business',
    requiredPermissions: ['wms:movement:read'],
    action: 'read',
  },
];

export const wmsModuleConfig: RouteModuleConfig = {
  code: 'wms',
  get name() {
    return i18n.t('wms.nav.module_name');
  },
  nameKey: 'wms.nav.module_name',
  icon: 'Warehouse',
  path: WMS_PATHS.root,
  source: 'core',
  suite: 'supply',
  status: 'online',
  order: 12,
  get description() {
    return i18n.t('wms.nav.wms-dashboard_desc');
  },
  permission: 'wms:module:read',
  routes: wmsRoutes,
};

// ---- 导航配置（供导航注册表使用） ----
export const wmsNavConfig: ModuleNavConfig = {
  code: 'wms',
  get name() {
    return i18n.t('wms.nav.module_name');
  },
  nameKey: 'wms.nav.module_name',
  icon: 'Warehouse',
  path: WMS_PATHS.root,
  permission: 'wms:module:read',
  source: 'core',
  suite: 'supply',
  status: 'online',
  order: 12,
  get description() {
    return i18n.t('wms.nav.wms-dashboard_desc');
  },
  navItems: [
    {
      code: 'wms-dashboard',
      get label() {
        return i18n.t('wms.nav.wms-dashboard');
      },
      labelKey: 'wms.nav.wms-dashboard',
      icon: 'LayoutDashboard',
      path: WMS_PATHS.dashboard,
      permission: 'wms:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('wms.nav.wms-dashboard_desc');
      },
    },
    {
      code: 'wms-warehouses',
      get label() {
        return i18n.t('wms.nav.wms-warehouses');
      },
      labelKey: 'wms.nav.wms-warehouses',
      icon: 'Warehouse',
      path: WMS_PATHS.warehouseManagement,
      permission: 'wms:warehouse:read',
      order: 1,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('wms.nav.wms-dashboard_desc');
      },
    },
    {
      code: 'wms-locations',
      get label() {
        return i18n.t('wms.nav.wms-locations');
      },
      labelKey: 'wms.nav.wms-locations',
      icon: 'MapPin',
      path: WMS_PATHS.locationManagement,
      permission: 'wms:location:read',
      order: 2,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-warehouses_desc');
      },
    },
    {
      code: 'wms-batches',
      get label() {
        return i18n.t('wms.nav.wms-batches');
      },
      labelKey: 'wms.nav.wms-batches',
      icon: 'Layers',
      path: WMS_PATHS.batchManagement,
      permission: 'wms:batch:read',
      order: 3,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-locations_desc');
      },
    },
    {
      code: 'wms-serial-number',
      get label() {
        return i18n.t('wms.nav.wms-serial-number');
      },
      labelKey: 'wms.nav.wms-serial-number',
      icon: 'Hash',
      path: WMS_PATHS.serialNumber,
      permission: 'wms:serial_number:read',
      order: 4,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-batches_desc');
      },
    },
    {
      code: 'wms-supplier-management',
      get label() {
        return i18n.t('wms.nav.wms-supplier-management');
      },
      labelKey: 'wms.nav.wms-supplier-management',
      icon: 'Building2',
      path: WMS_PATHS.supplierManagement,
      permission: 'wms:supplier:read',
      order: 5,
      group: 'master',
      // P3 批4：供应商主数据域唯一归属 srm（srm.suppliers 主数据源）。
      // wms 无独立供应商后端（batches 仅存 supplier_id/name 快照，经 data_sync 消费），
      // 供应商主数据入口侧边栏隐藏（路由/权限保留可直达）。
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-serial-number_desc');
      },
    },
    {
      code: 'wms-inbound',
      get label() {
        return i18n.t('wms.nav.wms-inbound');
      },
      labelKey: 'wms.nav.wms-inbound',
      icon: 'ArrowDownToLine',
      path: WMS_PATHS.inbound,
      permission: 'wms:inbound:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('wms.nav.wms-supplier-management_desc');
      },
    },
    {
      code: 'wms-inbound-order',
      get label() {
        return i18n.t('wms.nav.wms-inbound-order');
      },
      labelKey: 'wms.nav.wms-inbound-order',
      icon: 'FileText',
      path: WMS_PATHS.inboundOrder,
      permission: 'wms:inbound:read',
      order: 2,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-inbound_desc');
      },
    },
    {
      code: 'wms-outbound',
      get label() {
        return i18n.t('wms.nav.wms-outbound');
      },
      labelKey: 'wms.nav.wms-outbound',
      icon: 'ArrowUpFromLine',
      path: WMS_PATHS.outbound,
      permission: 'wms:outbound:read',
      order: 3,
      group: 'process',
      get description() {
        return i18n.t('wms.nav.wms-inbound-order_desc');
      },
    },
    {
      code: 'wms-outbound-order',
      get label() {
        return i18n.t('wms.nav.wms-outbound-order');
      },
      labelKey: 'wms.nav.wms-outbound-order',
      icon: 'FileText',
      path: WMS_PATHS.outboundOrder,
      permission: 'wms:outbound:read',
      order: 4,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-outbound_desc');
      },
    },
    {
      code: 'wms-transfer',
      get label() {
        return i18n.t('wms.nav.wms-transfer');
      },
      labelKey: 'wms.nav.wms-transfer',
      icon: 'ArrowRightLeft',
      path: WMS_PATHS.transfer,
      permission: 'wms:transfer:read',
      order: 5,
      group: 'process',
      get description() {
        return i18n.t('wms.nav.wms-outbound-order_desc');
      },
    },
    {
      code: 'wms-inventory-check',
      get label() {
        return i18n.t('wms.nav.wms-inventory-check');
      },
      labelKey: 'wms.nav.wms-inventory-check',
      icon: 'ClipboardCheck',
      path: WMS_PATHS.stockTake,
      permission: 'wms:inventory_check:read',
      order: 6,
      group: 'process',
      get description() {
        return i18n.t('wms.nav.wms-transfer_desc');
      },
    },
    {
      code: 'wms-replenishment',
      get label() {
        return i18n.t('wms.nav.wms-replenishment');
      },
      labelKey: 'wms.nav.wms-replenishment',
      icon: 'RefreshCw',
      path: WMS_PATHS.replenishment,
      permission: 'wms:replenishment:read',
      order: 7,
      group: 'process',
      get description() {
        return i18n.t('wms.nav.wms-inventory-check_desc');
      },
    },
    {
      code: 'wms-items',
      get label() {
        return i18n.t('wms.nav.wms-items');
      },
      labelKey: 'wms.nav.wms-items',
      icon: 'Package',
      path: WMS_PATHS.inventory,
      permission: 'wms:inventory:read',
      order: 1,
      group: 'analytics',
      get description() {
        return i18n.t('wms.nav.wms-replenishment_desc');
      },
    },
    {
      code: 'wms-inventory-report',
      get label() {
        return i18n.t('wms.nav.wms-inventory-report');
      },
      labelKey: 'wms.nav.wms-inventory-report',
      icon: 'BarChart3',
      path: WMS_PATHS.inventoryReport,
      permission: 'wms:report:read',
      order: 2,
      group: 'analytics',
      showInSidebar: false,
      showInTabs: true,
      get description() {
        return i18n.t('wms.nav.wms-items_desc');
      },
    },
    {
      code: 'wms-analytics-turnover',
      get label() {
        return i18n.t('wms.nav.wms-analytics-turnover');
      },
      labelKey: 'wms.nav.wms-analytics-turnover',
      icon: 'TrendingUp',
      path: WMS_PATHS.WmsInventoryTurnover,
      permission: 'wms:turnover:read',
      order: 10,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-inventory-report_desc');
      },
    },
    {
      code: 'wms-analytics-pareto',
      get label() {
        return i18n.t('wms.nav.wms-analytics-pareto');
      },
      labelKey: 'wms.nav.wms-analytics-pareto',
      icon: 'BarChart2',
      path: WMS_PATHS.WmsAgePareto,
      permission: 'wms:pareto:read',
      order: 11,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-turnover_desc');
      },
    },
    {
      code: 'wms-analytics-flow',
      get label() {
        return i18n.t('wms.nav.wms-analytics-flow');
      },
      labelKey: 'wms.nav.wms-analytics-flow',
      icon: 'AreaChart',
      path: WMS_PATHS.WmsFlowTrend,
      permission: 'wms:flow:read',
      order: 12,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-pareto_desc');
      },
    },
    {
      code: 'wms-analytics-abc',
      get label() {
        return i18n.t('wms.nav.wms-analytics-abc');
      },
      labelKey: 'wms.nav.wms-analytics-abc',
      icon: 'PieChart',
      path: WMS_PATHS.WmsAbcAnalysis,
      permission: 'wms:abc:read',
      order: 13,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-flow_desc');
      },
    },
    {
      code: 'wms-analytics-locutil',
      get label() {
        return i18n.t('wms.nav.wms-analytics-locutil');
      },
      labelKey: 'wms.nav.wms-analytics-locutil',
      icon: 'MapPin',
      path: WMS_PATHS.WmsLocationUtil,
      permission: 'wms:locutil:read',
      order: 14,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-abc_desc');
      },
    },
    {
      code: 'wms-analytics-fulfillment',
      get label() {
        return i18n.t('wms.nav.wms-analytics-fulfillment');
      },
      labelKey: 'wms.nav.wms-analytics-fulfillment',
      icon: 'Gauge',
      path: WMS_PATHS.WmsOrderFulfillment,
      permission: 'wms:fulfillment:read',
      order: 15,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-locutil_desc');
      },
    },
    {
      code: 'wms-area',
      get label() {
        return i18n.t('wms.nav.wms-area');
      },
      labelKey: 'wms.nav.wms-area',
      icon: 'Map',
      path: WMS_PATHS.area,
      permission: 'wms:area:read',
      order: 6,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-analytics-fulfillment_desc');
      },
    },
    {
      code: 'wms-location-rule',
      get label() {
        return i18n.t('wms.nav.wms-location-rule');
      },
      labelKey: 'wms.nav.wms-location-rule',
      icon: 'MapPin',
      path: WMS_PATHS.settingLocationRule,
      permission: 'wms:location_rule:read',
      order: 1,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-area_desc');
      },
    },
    {
      code: 'wms-fifo-policy',
      get label() {
        return i18n.t('wms.nav.wms-fifo-policy');
      },
      labelKey: 'wms.nav.wms-fifo-policy',
      icon: 'ArrowRightLeft',
      path: WMS_PATHS.settingFifoPolicy,
      permission: 'wms:fifo_policy:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-location-rule_desc');
      },
    },
    {
      code: 'wms-inventory-cycle',
      get label() {
        return i18n.t('wms.nav.wms-inventory-cycle');
      },
      labelKey: 'wms.nav.wms-inventory-cycle',
      icon: 'ClipboardCheck',
      path: WMS_PATHS.settingInventoryCycle,
      permission: 'wms:inventory_cycle:read',
      order: 3,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-fifo-policy_desc');
      },
    },
    {
      code: 'wms-inventory-threshold',
      get label() {
        return i18n.t('wms.nav.wms-inventory-threshold');
      },
      labelKey: 'wms.nav.wms-inventory-threshold',
      icon: 'AlertTriangle',
      path: WMS_PATHS.settingInventoryThreshold,
      permission: 'wms:inventory_threshold:read',
      order: 4,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('wms.nav.wms-inventory-cycle_desc');
      },
    },
  ],
};
