import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 ERP_PATHS.xxx，而非硬编码字符串

export const ERP_PATHS = {
  root: '/erp',
  dashboard: '/erp/dashboard',
  voucherManagement: '/erp/voucher-management',
  customerManagement: '/erp/customer-management',
  supplierManagement: '/erp/supplier-management',
  inventoryManagement: '/erp/inventory-management',
  materialManagement: '/erp/material-management',
  purchaseOrder: '/erp/purchase-order',
  salesOrder: '/erp/sales-orders',
  financialReport: '/erp/financial-report',
  dictManagement: '/erp/dict-management',
  databaseManagement: '/erp/database-management',
  auditLog: '/erp/audit-log',
  officeSupplies: '/erp/office-supplies',
  vehicleManagement: '/erp/vehicle-management',
  receivablePayable: '/erp/receivable-payable',
  assetManagement: '/erp/asset-management',
  budgetManagement: '/erp/budget-management',
  bankAccount: '/erp/bank-account',
  accountingManagement: '/erp/accounting-management',
  meetingRoom: '/erp/meeting-room',
  announcement: '/erp/announcement',
  vehicleRequest: '/erp/vehicle-request',
  financialAnalysis: '/erp/financial-analysis',
  salesOrders: '/erp/sales-orders',
  inventory: '/erp/inventory',
} as const;
export interface DashboardPageProps {}

interface VoucherPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

export interface CustomerManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface SupplierManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface InventoryManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MaterialManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface PurchaseOrderPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface FinancialReportPageProps {}

interface DictManagementPageProps {}

interface DatabaseManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

export interface AuditLogPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface OfficeSuppliesPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface VehiclePageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface ReceivablePayablePageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface AssetManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface BudgetManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface BankAccountPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface AccountingManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MeetingRoomPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface AnnouncementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface VehicleRequestPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface FinancialAnalysisPageProps {}

const dashboardRoute: RouteConfigV2<DashboardPageProps> = {
  path: ERP_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/erp/DashboardPage'), 'DashboardPage'),
  module: 'erp',
  code: 'erp-dashboard',
  get title() {
    return i18n.t('erp.nav.erp-dashboard');
  },
  titleKey: 'erp.nav.erp-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const voucherRoute: RouteConfigV2<VoucherPageProps> = {
  path: ERP_PATHS.voucherManagement,
  // 批 21：凭证收敛至 finance 域权威页（原 erp/VoucherPage 为 finance 版子集，已删除）。
  // ERP 入口路径与权限要求保持不变，落点切到 FinanceVoucherPage，用户入口不丢。
  element: lazyWithRetry(
    () => import('@/components/finance/FinanceVoucherPage'),
    'FinanceVoucherPage'
  ),
  module: 'erp',
  code: 'erp-general-ledger',
  get title() {
    return i18n.t('erp.nav.erp-general-ledger');
  },
  titleKey: 'erp.nav.erp-general-ledger',
  template: 'list',
  group: 'business',
  // 批 21：落点已切至 finance 权威页，后端 /finance/vouchers 实际鉴权码为 finance:voucher:read，
  // 故可见性改为 finance 码（避免"菜单可见但接口 403"）。菜单路径 /erp/voucher-management 保持不变。
  // 批 22：移除 finance:dashboard:read —— 本页仅一处 navigate(FINANCE_PATHS.dashboard) 跳转，
  // 不消费 dashboard 数据，多余要求会挡住仅有 voucher:read 的角色（如 erp_manager）。
  requiredPermissions: ['finance:voucher:read'],
  action: 'read',
  tier: 'basic',
};

const customerManagementRoute: RouteConfigV2<CustomerManagementPageProps> = {
  path: ERP_PATHS.customerManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/CustomerManagementPage'),
    'CustomerManagementPage'
  ),
  module: 'erp',
  code: 'erp-customer-management',
  get title() {
    return i18n.t('erp.nav.erp-customer-management');
  },
  titleKey: 'erp.nav.erp-customer-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:customer:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const supplierManagementRoute: RouteConfigV2<SupplierManagementPageProps> = {
  path: ERP_PATHS.supplierManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/SupplierManagementPage'),
    'SupplierManagementPage'
  ),
  module: 'erp',
  code: 'erp-supplier-management',
  get title() {
    return i18n.t('erp.nav.erp-supplier-management');
  },
  titleKey: 'erp.nav.erp-supplier-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:supplier:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const inventoryManagementRoute: RouteConfigV2<InventoryManagementPageProps> = {
  path: ERP_PATHS.inventoryManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/InventoryManagementPage'),
    'InventoryManagementPage'
  ),
  module: 'erp',
  code: 'erp-inventory-management',
  get title() {
    return i18n.t('erp.nav.erp-inventory-management');
  },
  titleKey: 'erp.nav.erp-inventory-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:inventory:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const materialManagementRoute: RouteConfigV2<MaterialManagementPageProps> = {
  path: ERP_PATHS.materialManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/MaterialManagementPage'),
    'MaterialManagementPage'
  ),
  module: 'erp',
  code: 'erp-material-management',
  get title() {
    return i18n.t('erp.nav.erp-material-management');
  },
  titleKey: 'erp.nav.erp-material-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:material:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const purchaseOrderRoute: RouteConfigV2<PurchaseOrderPageProps> = {
  path: ERP_PATHS.purchaseOrder,
  element: lazyWithRetry(() => import('@/components/erp/PurchaseOrderPage'), 'PurchaseOrderPage'),
  module: 'erp',
  code: 'erp-purchase-order',
  get title() {
    return i18n.t('erp.nav.erp-purchase-order');
  },
  titleKey: 'erp.nav.erp-purchase-order',
  template: 'list',
  group: 'process',
  requiredPermissions: ['erp:purchase_order:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const financialReportRoute: RouteConfigV2<FinancialReportPageProps> = {
  path: ERP_PATHS.financialReport,
  element: lazyWithRetry(
    () => import('@/components/erp/FinancialReportPage'),
    'FinancialReportPage'
  ),
  module: 'erp',
  code: 'erp-financial-statements',
  get title() {
    return i18n.t('erp.nav.erp-financial-statements');
  },
  titleKey: 'erp.nav.erp-financial-statements',
  template: 'stats',
  group: 'analytics',
  requiredPermissions: ['erp:financial_statement:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const dictManagementRoute: RouteConfigV2<DictManagementPageProps> = {
  path: ERP_PATHS.dictManagement,
  element: lazyWithRetry(() => import('@/components/erp/DictManagementPage'), 'DictManagementPage'),
  module: 'erp',
  code: 'erp-dictionaries',
  get title() {
    return i18n.t('erp.nav.erp-dictionaries');
  },
  titleKey: 'erp.nav.erp-dictionaries',
  template: 'tree',
  group: 'setting',
  requiredPermissions: ['erp:dictionary:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const databaseManagementRoute: RouteConfigV2<DatabaseManagementPageProps> = {
  path: ERP_PATHS.databaseManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/DatabaseManagementPage'),
    'DatabaseManagementPage'
  ),
  module: 'erp',
  code: 'erp-database-management',
  get title() {
    return i18n.t('erp.nav.erp-database-management');
  },
  titleKey: 'erp.nav.erp-database-management',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['erp:database:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const auditLogRoute: RouteConfigV2<AuditLogPageProps> = {
  path: ERP_PATHS.auditLog,
  element: lazyWithRetry(() => import('@/components/erp/AuditLogPage'), 'AuditLogPage'),
  module: 'erp',
  code: 'erp-audit-log',
  get title() {
    return i18n.t('erp.nav.erp-audit-log');
  },
  titleKey: 'erp.nav.erp-audit-log',
  template: 'list',
  group: 'setting',
  requiredPermissions: ['erp:audit:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const officeSuppliesRoute: RouteConfigV2<OfficeSuppliesPageProps> = {
  path: ERP_PATHS.officeSupplies,
  element: lazyWithRetry(() => import('@/components/erp/OfficeSuppliesPage'), 'OfficeSuppliesPage'),
  module: 'erp',
  code: 'erp-office-supplies',
  get title() {
    return i18n.t('erp.nav.erp-office-supplies');
  },
  titleKey: 'erp.nav.erp-office-supplies',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:office_supply:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const vehicleRoute: RouteConfigV2<VehiclePageProps> = {
  path: ERP_PATHS.vehicleManagement,
  element: lazyWithRetry(() => import('@/components/erp/VehiclePage'), 'VehiclePage'),
  module: 'erp',
  code: 'erp-vehicle-management',
  get title() {
    return i18n.t('erp.nav.erp-vehicle-management');
  },
  titleKey: 'erp.nav.erp-vehicle-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:vehicle:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const receivablePayableRoute: RouteConfigV2<ReceivablePayablePageProps> = {
  path: ERP_PATHS.receivablePayable,
  element: lazyWithRetry(
    () => import('@/components/erp/ReceivablePayablePage'),
    'ReceivablePayablePage'
  ),
  module: 'erp',
  code: 'erp-receivable-payable',
  get title() {
    return i18n.t('erp.nav.erp-receivable-payable');
  },
  titleKey: 'erp.nav.erp-receivable-payable',
  template: 'list',
  group: 'business',
  requiredPermissions: ['erp:receivable_payable:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const assetManagementRoute: RouteConfigV2<AssetManagementPageProps> = {
  path: ERP_PATHS.assetManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/AssetManagementPage'),
    'AssetManagementPage'
  ),
  module: 'erp',
  code: 'erp-asset-management',
  get title() {
    return i18n.t('erp.nav.erp-asset-management');
  },
  titleKey: 'erp.nav.erp-asset-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:asset:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const budgetManagementRoute: RouteConfigV2<BudgetManagementPageProps> = {
  path: ERP_PATHS.budgetManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/BudgetManagementPage'),
    'BudgetManagementPage'
  ),
  module: 'erp',
  code: 'erp-budget-management',
  get title() {
    return i18n.t('erp.nav.erp-budget-management');
  },
  titleKey: 'erp.nav.erp-budget-management',
  template: 'list',
  group: 'business',
  requiredPermissions: ['erp:budget:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const bankAccountRoute: RouteConfigV2<BankAccountPageProps> = {
  path: ERP_PATHS.bankAccount,
  element: lazyWithRetry(() => import('@/components/erp/BankAccountPage'), 'BankAccountPage'),
  module: 'erp',
  code: 'erp-bank-account',
  get title() {
    return i18n.t('erp.nav.erp-bank-account');
  },
  titleKey: 'erp.nav.erp-bank-account',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:bank_account:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const accountingManagementRoute: RouteConfigV2<AccountingManagementPageProps> = {
  path: ERP_PATHS.accountingManagement,
  element: lazyWithRetry(
    () => import('@/components/erp/AccountingManagementPage'),
    'AccountingManagementPage'
  ),
  module: 'erp',
  code: 'erp-accounting-management',
  get title() {
    return i18n.t('erp.nav.erp-accounting-management');
  },
  titleKey: 'erp.nav.erp-accounting-management',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:accounting_subject:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const meetingRoomRoute: RouteConfigV2<MeetingRoomPageProps> = {
  path: ERP_PATHS.meetingRoom,
  element: lazyWithRetry(() => import('@/components/erp/MeetingRoomPage'), 'MeetingRoomPage'),
  module: 'erp',
  code: 'erp-meeting-room',
  get title() {
    return i18n.t('erp.nav.erp-meeting-room');
  },
  titleKey: 'erp.nav.erp-meeting-room',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:meeting_room:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const announcementRoute: RouteConfigV2<AnnouncementPageProps> = {
  path: ERP_PATHS.announcement,
  element: lazyWithRetry(() => import('@/components/erp/AnnouncementPage'), 'AnnouncementPage'),
  module: 'erp',
  code: 'erp-announcement',
  get title() {
    return i18n.t('erp.nav.erp-announcement');
  },
  titleKey: 'erp.nav.erp-announcement',
  template: 'list',
  group: 'master',
  requiredPermissions: ['erp:announcement:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const vehicleRequestRoute: RouteConfigV2<VehicleRequestPageProps> = {
  path: ERP_PATHS.vehicleRequest,
  element: lazyWithRetry(() => import('@/components/erp/VehicleRequestPage'), 'VehicleRequestPage'),
  module: 'erp',
  code: 'erp-vehicle-request',
  get title() {
    return i18n.t('erp.nav.erp-vehicle-request');
  },
  titleKey: 'erp.nav.erp-vehicle-request',
  template: 'list',
  group: 'business',
  requiredPermissions: ['erp:vehicle_request:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const financialAnalysisRoute: RouteConfigV2<FinancialAnalysisPageProps> = {
  path: ERP_PATHS.financialAnalysis,
  element: lazyWithRetry(
    () => import('@/components/erp/FinancialAnalysisPage'),
    'FinancialAnalysisPage'
  ),
  module: 'erp',
  code: 'erp-financial-analysis',
  get title() {
    return i18n.t('erp.nav.erp-financial-analysis');
  },
  titleKey: 'erp.nav.erp-financial-analysis',
  template: 'stats',
  group: 'analytics',
  requiredPermissions: ['erp:financial_analysis:read', 'erp:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const erpSalesOrdersRoute: RouteConfigV2<Record<string, never>> = {
  path: ERP_PATHS.salesOrders,
  element: lazyWithRetry(
    () => import('@/components/erp/ErpSalesOrderRedesignPage'),
    'ErpSalesOrderRedesignPage'
  ),
  module: 'erp',
  code: 'erp-sales-orders',
  get title() {
    return i18n.t('erp.nav.erp-sales-orders');
  },
  titleKey: 'erp.nav.erp-sales-orders',
  template: 'list',
  group: 'business',
  requiredPermissions: ['erp:sales:read'],
  action: 'read',
};

const erpInventoryRoute: RouteConfigV2<Record<string, never>> = {
  path: ERP_PATHS.inventory,
  element: lazyWithRetry(
    () => import('@/components/erp/ErpInventoryRedesignPage'),
    'ErpInventoryRedesignPage'
  ),
  module: 'erp',
  code: 'erp-inventory',
  get title() {
    return i18n.t('erp.nav.erp-inventory');
  },
  titleKey: 'erp.nav.erp-inventory',
  template: 'list',
  group: 'business',
  requiredPermissions: ['erp:inventory:read'],
  action: 'read',
};

// ---- 路由配置（供路由系统使用） ----
// P34-4: ERP 默认所有路由为 basic 层级；advanced 模块（consolidation/mdm_v49/...）
// 在前端未提供独立页面，故不在此配置。
export const erpModuleConfig: RouteModuleConfig = {
  code: 'erp',
  get name() {
    return i18n.t('shared.config.erp_name');
  },
  nameKey: 'shared.config.erp_name',
  icon: 'Grid3X3',
  path: ERP_PATHS.root,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 11,
  get description() {
    return i18n.t('erp.nav.module_name_desc');
  },
  permission: 'erp:dashboard:read',
  tier: 'basic',
  routes: [
    dashboardRoute,
    voucherRoute,
    customerManagementRoute,
    supplierManagementRoute,
    inventoryManagementRoute,
    materialManagementRoute,
    purchaseOrderRoute,
    financialReportRoute,
    dictManagementRoute,
    databaseManagementRoute,
    auditLogRoute,
    officeSuppliesRoute,
    vehicleRoute,
    receivablePayableRoute,
    assetManagementRoute,
    budgetManagementRoute,
    bankAccountRoute,
    accountingManagementRoute,
    meetingRoomRoute,
    announcementRoute,
    vehicleRequestRoute,
    financialAnalysisRoute,
    erpSalesOrdersRoute,
    erpInventoryRoute,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const erpNavConfig: ModuleNavConfig = {
  code: 'erp',
  get name() {
    return i18n.t('erp.nav.module_name');
  },
  nameKey: 'erp.nav.module_name',
  icon: 'Grid3X3',
  path: ERP_PATHS.root,
  permission: 'erp:dashboard:read',
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 11,
  get description() {
    return i18n.t('erp.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'erp-dashboard',
      get label() {
        return i18n.t('erp.nav.erp-dashboard');
      },
      labelKey: 'erp.nav.erp-dashboard',
      icon: 'LayoutDashboard',
      path: ERP_PATHS.dashboard,
      permission: 'erp:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('erp.nav.erp-dashboard_desc');
      },
    },
    {
      code: 'erp-general-ledger',
      get label() {
        return i18n.t('erp.nav.erp-general-ledger');
      },
      labelKey: 'erp.nav.erp-general-ledger',
      icon: 'Wallet',
      path: ERP_PATHS.voucherManagement,
      // 批 22：与 voucherRoute 的 requiredPermissions 对齐（凭证归 finance 域权威），
      // 否则菜单按 erp 码可见、路由按 finance 码鉴权 → 出现"可见但进不去"。
      permission: 'finance:voucher:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      // P3 批4：财务域唯一归属 finance（finance 后端完整：vouchers/ledger/receivable/payable/budget/accounting-subjects 等）。
      // erp-general-ledger 页面（VoucherPage）实为调用 finance voucherApi，erp 后端无总账/凭证模块。
      showInSidebar: false,
      get description() {
        return i18n.t('erp.nav.erp-general-ledger_desc');
      },
    },
    {
      code: 'erp-customer-management',
      get label() {
        return i18n.t('erp.nav.erp-customer-management');
      },
      labelKey: 'erp.nav.erp-customer-management',
      icon: 'Users',
      path: ERP_PATHS.customerManagement,
      permission: 'erp:customer:read',
      order: 2,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-customer-management_desc');
      },
      showInSidebar: false, // P3 跨模块归属：客户唯一归属 CRM(crm-customers)，erp 保留路由只读引用
    },
    {
      code: 'erp-supplier-management',
      get label() {
        return i18n.t('erp.nav.erp-supplier-management');
      },
      labelKey: 'erp.nav.erp-supplier-management',
      icon: 'Building2',
      path: ERP_PATHS.supplierManagement,
      permission: 'erp:supplier:read',
      order: 3,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-supplier-management_desc');
      },
      crossModuleRef: true, // overlaps with SCM(scm-suppliers), SRM(srm-supplier) -- supplier domain
      showInSidebar: false, // P3 跨模块归属：供应商唯一归属 SRM(srm-supplier)，erp 保留路由只读引用
    },
    {
      code: 'erp-inventory-management',
      get label() {
        return i18n.t('erp.nav.erp-inventory-management');
      },
      labelKey: 'erp.nav.erp-inventory-management',
      icon: 'Package',
      path: ERP_PATHS.inventoryManagement,
      permission: 'erp:inventory:read',
      order: 4,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-inventory-management_desc');
      },
      crossModuleRef: true, // overlaps with WMS(wms-items) -- inventory domain
      showInSidebar: false, // P3 跨模块归属：库存唯一归属 WMS(wms-items)，erp 保留路由只读引用
    },
    {
      code: 'erp-material-management',
      get label() {
        return i18n.t('erp.nav.erp-material-management');
      },
      labelKey: 'erp.nav.erp-material-management',
      icon: 'Layers',
      path: ERP_PATHS.materialManagement,
      permission: 'erp:material:read',
      order: 5,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-material-management_desc');
      },
      showInSidebar: false, // P3 跨模块归属：物料唯一归属 PDM(pdm-material)，erp 保留路由只读引用
    },
    {
      code: 'erp-purchase-order',
      get label() {
        return i18n.t('erp.nav.erp-purchase-order');
      },
      labelKey: 'erp.nav.erp-purchase-order',
      icon: 'ShoppingCart',
      path: ERP_PATHS.purchaseOrder,
      permission: 'erp:purchase_order:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('erp.nav.erp-purchase-order_desc');
      },
      crossModuleRef: true, // overlaps with SCM(scm-purchase-orders), SRM(srm-order) -- purchase order domain
      showInSidebar: false, // P3 跨模块归属：采购订单唯一归属 SCM(scm-purchase-orders)，erp 保留路由只读引用
    },
    {
      code: 'erp-sales-orders',
      get label() {
        return i18n.t('erp.nav.erp-sales-orders');
      },
      labelKey: 'erp.nav.erp-sales-orders',
      icon: 'FileText',
      path: ERP_PATHS.salesOrders,
      permission: 'erp:sales_order:read',
      order: 2,
      group: 'process',
      get description() {
        return i18n.t('erp.nav.erp-sales-orders_desc');
      },
      crossModuleRef: true, // overlaps with CRM(crm-sales-funnel) -- sales domain
      showInSidebar: false, // P3 跨模块归属：销售订单归属 CRM 销售域，erp 保留路由只读引用
    },
    {
      code: 'erp-financial-statements',
      get label() {
        return i18n.t('erp.nav.erp-financial-statements');
      },
      labelKey: 'erp.nav.erp-financial-statements',
      icon: 'FileSpreadsheet',
      path: ERP_PATHS.financialReport,
      permission: 'erp:financial_statement:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('erp.nav.erp-financial-statements_desc');
      },
      showInSidebar: false, // P3 跨模块归属：财务报表归属 FINANCE(finance-reports)，erp 保留路由只读引用
    },
    {
      code: 'erp-dictionaries',
      get label() {
        return i18n.t('erp.nav.erp-dictionaries');
      },
      labelKey: 'erp.nav.erp-dictionaries',
      icon: 'BookOpen',
      path: ERP_PATHS.dictManagement,
      permission: 'erp:dictionary:read',
      order: 1,
      group: 'setting',
      get description() {
        return i18n.t('erp.nav.erp-dictionaries_desc');
      },
    },
    {
      code: 'erp-database-management',
      get label() {
        return i18n.t('erp.nav.erp-database-management');
      },
      labelKey: 'erp.nav.erp-database-management',
      icon: 'Database',
      path: ERP_PATHS.databaseManagement,
      permission: 'erp:database:read',
      order: 2,
      group: 'setting',
      get description() {
        return i18n.t('erp.nav.erp-database-management_desc');
      },
    },
    {
      code: 'erp-audit-log',
      get label() {
        return i18n.t('erp.nav.erp-audit-log');
      },
      labelKey: 'erp.nav.erp-audit-log',
      icon: 'FileCheck',
      path: ERP_PATHS.auditLog,
      permission: 'erp:audit:read',
      order: 3,
      group: 'setting',
      get description() {
        return i18n.t('erp.nav.erp-audit-log_desc');
      },
    },
    {
      code: 'erp-office-supplies',
      get label() {
        return i18n.t('erp.nav.erp-office-supplies');
      },
      labelKey: 'erp.nav.erp-office-supplies',
      icon: 'Package',
      path: ERP_PATHS.officeSupplies,
      permission: 'erp:office_supply:read',
      order: 6,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-office-supplies_desc');
      },
    },
    {
      code: 'erp-vehicle-management',
      get label() {
        return i18n.t('erp.nav.erp-vehicle-management');
      },
      labelKey: 'erp.nav.erp-vehicle-management',
      icon: 'Car',
      path: ERP_PATHS.vehicleManagement,
      permission: 'erp:vehicle:read',
      order: 7,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-vehicle-management_desc');
      },
      showInSidebar: false, // P3 跨模块归属：车辆唯一归属 TMS(tms-vehicles)，erp 保留路由只读引用
    },
    {
      code: 'erp-receivable-payable',
      get label() {
        return i18n.t('erp.nav.erp-receivable-payable');
      },
      labelKey: 'erp.nav.erp-receivable-payable',
      icon: 'CreditCard',
      path: ERP_PATHS.receivablePayable,
      permission: 'erp:receivable_payable:read',
      order: 8,
      group: 'business',
      // P3 批4：财务域唯一归属 finance（erp-receivable-payable 页面实为调用 finance receivableApi/payableApi）。
      showInSidebar: false,
      get description() {
        return i18n.t('erp.nav.erp-receivable-payable_desc');
      },
    },
    {
      code: 'erp-asset-management',
      get label() {
        return i18n.t('erp.nav.erp-asset-management');
      },
      labelKey: 'erp.nav.erp-asset-management',
      icon: 'Landmark',
      path: ERP_PATHS.assetManagement,
      permission: 'erp:asset:read',
      order: 9,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-asset-management_desc');
      },
      showInSidebar: false, // P3 跨模块归属：资产唯一归属 ASSET(asset-list)，erp 保留路由只读引用
    },
    {
      code: 'erp-budget-management',
      get label() {
        return i18n.t('erp.nav.erp-budget-management');
      },
      labelKey: 'erp.nav.erp-budget-management',
      icon: 'Target',
      path: ERP_PATHS.budgetManagement,
      permission: 'erp:budget:read',
      order: 10,
      group: 'business',
      // P3 批4：财务域唯一归属 finance（erp-budget-management 页面实为调用 finance budgetApi/expenseApi）。
      showInSidebar: false,
      get description() {
        return i18n.t('erp.nav.erp-budget-management_desc');
      },
    },
    {
      code: 'erp-bank-account',
      get label() {
        return i18n.t('erp.nav.erp-bank-account');
      },
      labelKey: 'erp.nav.erp-bank-account',
      icon: 'Building',
      path: ERP_PATHS.bankAccount,
      permission: 'erp:bank_account:read',
      order: 11,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-bank-account_desc');
      },
    },
    {
      code: 'erp-accounting-management',
      get label() {
        return i18n.t('erp.nav.erp-accounting-management');
      },
      labelKey: 'erp.nav.erp-accounting-management',
      icon: 'FileSpreadsheet',
      path: ERP_PATHS.accountingManagement,
      permission: 'erp:accounting_subject:read',
      order: 12,
      group: 'master',
      // P3 批4：财务域唯一归属 finance（erp-accounting-management 页面实为调用 finance accountingSubjectApi/openingBalanceApi，erp api 仅为再导出）。
      showInSidebar: false,
      get description() {
        return i18n.t('erp.nav.erp-accounting-management_desc');
      },
    },
    {
      code: 'erp-meeting-room',
      get label() {
        return i18n.t('erp.nav.erp-meeting-room');
      },
      labelKey: 'erp.nav.erp-meeting-room',
      icon: 'Calendar',
      path: ERP_PATHS.meetingRoom,
      permission: 'erp:meeting_room:read',
      order: 13,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-meeting-room_desc');
      },
    },
    {
      code: 'erp-announcement',
      get label() {
        return i18n.t('erp.nav.erp-announcement');
      },
      labelKey: 'erp.nav.erp-announcement',
      icon: 'Bell',
      path: ERP_PATHS.announcement,
      permission: 'erp:announcement:read',
      order: 14,
      group: 'master',
      get description() {
        return i18n.t('erp.nav.erp-announcement_desc');
      },
    },
    {
      code: 'erp-vehicle-request',
      get label() {
        return i18n.t('erp.nav.erp-vehicle-request');
      },
      labelKey: 'erp.nav.erp-vehicle-request',
      icon: 'ClipboardCheck',
      path: ERP_PATHS.vehicleRequest,
      permission: 'erp:vehicle_request:read',
      order: 15,
      group: 'business',
      get description() {
        return i18n.t('erp.nav.erp-vehicle-request_desc');
      },
    },
    {
      code: 'erp-financial-analysis',
      get label() {
        return i18n.t('erp.nav.erp-financial-analysis');
      },
      labelKey: 'erp.nav.erp-financial-analysis',
      icon: 'BarChart3',
      path: ERP_PATHS.financialAnalysis,
      permission: 'erp:financial_analysis:read',
      order: 2,
      group: 'analytics',
      // P3 批4：财务域唯一归属 finance（erp-financial-analysis 页面实为调用 finance financeReportApi）。
      showInSidebar: false,
      get description() {
        return i18n.t('erp.nav.erp-financial-analysis_desc');
      },
    },
  ],
};
