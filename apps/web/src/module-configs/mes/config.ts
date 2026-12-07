import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 MES_PATHS.xxx，而非硬编码字符串
export const MES_PATHS = {
  root: '/mes',
  dashboard: '/mes/dashboard',
  productionOrders: '/mes/production-orders',
  productionOrderDetail: '/mes/production-orders/:id',
  equipment: '/mes/equipment',
  equipmentDetail: '/mes/equipment/:id',
  workStations: '/mes/workstations',
  teams: '/mes/teams',
  materialRequirement: '/mes/material-requirement',
  processRoutes: '/mes/process-routes',
  processFlow: '/mes/process-flow',
  productionProcess: '/mes/production-process',
  productionSchedule: '/mes/production-schedule',
  wip: '/mes/wip',
  qualityInspection: '/mes/quality-inspection',
  traceability: '/mes/traceability',
  productionKanban: '/mes/production-kanban',
  productionRecord: '/mes/production-record',
  workReport: '/mes/work-report',
  equipmentOee: '/mes/equipment-oee',
  materialBom: '/mes/material-bom',
  materialIssue: '/mes/material-issue',
  materialReturn: '/mes/material-return',
  productionDashboard: '/mes/production-dashboard',
  apsScheduling: '/mes/aps-scheduling',
  productionCost: '/mes/production-cost',
  energyManagement: '/mes/energy-management',
  anomalyDetection: '/mes/anomaly-detection',
  workOrder: '/mes/work-order',
  quality: '/mes/quality',
  analyticsOee: '/mes/analytics/oee',
  analyticsDelivery: '/mes/analytics/delivery',
  analyticsQualityPareto: '/mes/analytics/quality-pareto',
  analyticsMtbf: '/mes/analytics/mtbf',
  analyticsEnergy: '/mes/analytics/energy',
  analyticsCapacity: '/mes/analytics/capacity',
  settingQualityTemplate: '/mes/setting/quality-template',
  settingBomVersionPolicy: '/mes/setting/bom-version-policy',
  settingApsConfig: '/mes/setting/aps-config',
  settingEquipmentThreshold: '/mes/setting/equipment-threshold',
  masterData: '/mes/master-data',
  capacity: '/mes/capacity',
} as const;
// ---- 路由配置（供路由系统使用） ----
export const mesModuleConfig: RouteModuleConfig = {
  code: 'mes',
  get name() {
    return i18n.t('shared.config.mes_name');
  },
  nameKey: 'shared.config.mes_name',
  icon: 'Factory',
  path: MES_PATHS.root,
  source: 'core',
  suite: 'manufacturing',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('mes.nav.mes-dashboard_desc');
  },
  permission: 'mes:module:read',
  routes: [
    {
      path: MES_PATHS.dashboard,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionDashboardPage'),
        'ProductionDashboardPage'
      ),
      module: 'mes',
      code: 'mes-dashboard',
      get title() {
        return i18n.t('mes.nav.mes-dashboard');
      },
      titleKey: 'mes.nav.mes-dashboard',
      template: 'dashboard',
      group: 'overview',
      requiredPermissions: ['mes:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionOrders,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionOrderManagementPage'),
        'ProductionOrderManagementPage'
      ),
      module: 'mes',
      code: 'mes-production-orders',
      get title() {
        return i18n.t('mes.nav.mes-production-orders');
      },
      titleKey: 'mes.nav.mes-production-orders',
      template: 'list',
      group: 'business',
      requiredPermissions: ['mes:production_order:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionOrderDetail,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionOrderDetailPage'),
        'ProductionOrderDetailPage'
      ),
      module: 'mes',
      code: 'mes-production-order-detail',
      get title() {
        return i18n.t('mes.nav.mes-production-order-detail');
      },
      titleKey: 'mes.nav.mes-production-order-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['mes:production_order:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.equipment,
      element: lazyWithRetry(
        () => import('@/components/mes/EquipmentManagementPage'),
        'EquipmentManagementPage'
      ),
      module: 'mes',
      code: 'mes-equipment',
      get title() {
        return i18n.t('mes.nav.mes-equipment');
      },
      titleKey: 'mes.nav.mes-equipment',
      template: 'list',
      group: 'master',
      requiredPermissions: ['mes:equipment:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.equipmentDetail,
      element: lazyWithRetry(
        () => import('@/components/mes/EquipmentDetailPage'),
        'EquipmentDetailPage'
      ),
      module: 'mes',
      code: 'mes-equipment-detail',
      get title() {
        return i18n.t('mes.nav.mes-equipment-detail');
      },
      titleKey: 'mes.nav.mes-equipment-detail',
      template: 'detail',
      group: 'master',
      requiredPermissions: ['mes:equipment:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.workStations,
      element: lazyWithRetry(() => import('@/components/mes/WorkStationPage'), 'WorkStationPage'),
      module: 'mes',
      code: 'mes-work-stations',
      get title() {
        return i18n.t('mes.nav.mes-work-stations');
      },
      titleKey: 'mes.nav.mes-work-stations',
      template: 'list',
      group: 'master',
      requiredPermissions: ['mes:work_station:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.teams,
      element: lazyWithRetry(
        () => import('@/components/mes/TeamManagementPage'),
        'TeamManagementPage'
      ),
      module: 'mes',
      code: 'mes-teams',
      get title() {
        return i18n.t('mes.nav.mes-teams');
      },
      titleKey: 'mes.nav.mes-teams',
      template: 'list',
      group: 'master',
      requiredPermissions: ['mes:team:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.materialRequirement,
      element: lazyWithRetry(
        () => import('@/components/mes/MaterialRequirementPage'),
        'MaterialRequirementPage'
      ),
      module: 'mes',
      code: 'mes-material-requirement',
      get title() {
        return i18n.t('mes.nav.mes-material-requirement');
      },
      titleKey: 'mes.nav.mes-material-requirement',
      template: 'list',
      group: 'business',
      requiredPermissions: ['mes:material:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.processRoutes,
      element: lazyWithRetry(() => import('@/components/mes/ProcessRoutePage'), 'ProcessRoutePage'),
      module: 'mes',
      code: 'mes-process-routes',
      get title() {
        return i18n.t('mes.nav.mes-process-routes');
      },
      titleKey: 'mes.nav.mes-process-routes',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:process_route:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.processFlow,
      element: lazyWithRetry(() => import('@/components/mes/ProcessFlowPage'), 'ProcessFlowPage'),
      module: 'mes',
      code: 'mes-process-flow',
      get title() {
        return i18n.t('mes.nav.mes-process-flow');
      },
      titleKey: 'mes.nav.mes-process-flow',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:process_flow:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionProcess,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionProcessPage'),
        'ProductionProcessPage'
      ),
      module: 'mes',
      code: 'mes-production-process',
      get title() {
        return i18n.t('mes.nav.mes-production-process');
      },
      titleKey: 'mes.nav.mes-production-process',
      template: 'detail',
      group: 'process',
      requiredPermissions: ['mes:production_process:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionSchedule,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionSchedulePage'),
        'ProductionSchedulePage'
      ),
      module: 'mes',
      code: 'mes-production-schedule',
      get title() {
        return i18n.t('mes.nav.mes-production-schedule');
      },
      titleKey: 'mes.nav.mes-production-schedule',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:production_schedule:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.wip,
      element: lazyWithRetry(
        () =>
          import('@/components/mes/WIPPage') as unknown as Promise<{
            default: React.ComponentType;
          }>,
        'WIPPage'
      ),
      module: 'mes',
      code: 'mes-wip',
      get title() {
        return i18n.t('mes.nav.mes-wip');
      },
      titleKey: 'mes.nav.mes-wip',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:wip:read'],
      action: 'read',
    } as unknown as RouteConfigV2,
    {
      path: MES_PATHS.qualityInspection,
      element: lazyWithRetry(
        () => import('@/components/mes/QualityInspectionPage'),
        'QualityInspectionPage'
      ),
      module: 'mes',
      code: 'mes-quality-inspection',
      get title() {
        return i18n.t('mes.nav.mes-quality-inspection');
      },
      titleKey: 'mes.nav.mes-quality-inspection',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:quality:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.traceability,
      element: lazyWithRetry(
        () => import('@/components/mes/QualityTraceabilityPage'),
        'QualityTraceabilityPage'
      ),
      module: 'mes',
      code: 'mes-traceability',
      get title() {
        return i18n.t('mes.nav.mes-traceability');
      },
      titleKey: 'mes.nav.mes-traceability',
      template: 'detail',
      group: 'process',
      requiredPermissions: ['mes:traceability:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionKanban,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionKanbanPage'),
        'ProductionKanbanPage'
      ),
      module: 'mes',
      code: 'mes-production-kanban',
      get title() {
        return i18n.t('mes.nav.mes-production-kanban');
      },
      titleKey: 'mes.nav.mes-production-kanban',
      template: 'kanban',
      group: 'analytics',
      requiredPermissions: ['mes:kanban:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionRecord,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionRecordPage'),
        'ProductionRecordPage'
      ),
      module: 'mes',
      code: 'mes-production-record',
      get title() {
        return i18n.t('mes.nav.mes-production-record');
      },
      titleKey: 'mes.nav.mes-production-record',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['mes:production_record:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.workReport,
      element: lazyWithRetry(() => import('@/components/mes/WorkReportPage'), 'WorkReportPage'),
      module: 'mes',
      code: 'mes-work-report',
      get title() {
        return i18n.t('mes.nav.mes-work-report');
      },
      titleKey: 'mes.nav.mes-work-report',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['mes:work_report:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.equipmentOee,
      element: lazyWithRetry(() => import('@/components/mes/EquipmentOEEPage'), 'EquipmentOEEPage'),
      module: 'mes',
      code: 'mes-equipment-oee',
      get title() {
        return i18n.t('mes.nav.mes-equipment-oee');
      },
      titleKey: 'mes.nav.mes-equipment-oee',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['mes:oee:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.materialBom,
      element: lazyWithRetry(() => import('@/components/mes/MaterialBOMPage'), 'MaterialBOMPage'),
      module: 'mes',
      code: 'mes-material-bom',
      get title() {
        return i18n.t('mes.nav.mes-material-bom');
      },
      titleKey: 'mes.nav.mes-material-bom',
      template: 'tree',
      group: 'business',
      requiredPermissions: ['mes:material:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.materialIssue,
      element: lazyWithRetry(
        () => import('@/components/mes/MaterialIssuePage'),
        'MaterialIssuePage'
      ),
      module: 'mes',
      code: 'mes-material-issue',
      get title() {
        return i18n.t('mes.nav.mes-material-issue');
      },
      titleKey: 'mes.nav.mes-material-issue',
      template: 'form',
      group: 'business',
      requiredPermissions: ['mes:material:update'],
      action: 'update',
    } as RouteConfigV2,
    {
      path: MES_PATHS.materialReturn,
      element: lazyWithRetry(
        () => import('@/components/mes/MaterialReturnPage'),
        'MaterialReturnPage'
      ),
      module: 'mes',
      code: 'mes-material-return',
      get title() {
        return i18n.t('mes.nav.mes-material-return');
      },
      titleKey: 'mes.nav.mes-material-return',
      template: 'form',
      group: 'business',
      requiredPermissions: ['mes:material:update'],
      action: 'update',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionDashboard,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionDashboardPage'),
        'ProductionDashboardPage'
      ),
      module: 'mes',
      code: 'mes-production-dashboard',
      get title() {
        return i18n.t('mes.nav.mes-production-dashboard');
      },
      titleKey: 'mes.nav.mes-production-dashboard',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:production_dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.apsScheduling,
      element: lazyWithRetry(
        () => import('@/components/mes/ApsSchedulingPage'),
        'ApsSchedulingPage'
      ),
      module: 'mes',
      code: 'mes-aps-scheduling',
      get title() {
        return i18n.t('mes.nav.mes-aps-scheduling');
      },
      titleKey: 'mes.nav.mes-aps-scheduling',
      template: 'dashboard',
      group: 'process',
      requiredPermissions: ['mes:production_schedule:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.productionCost,
      element: lazyWithRetry(
        () => import('@/components/mes/ProductionCostPage'),
        'ProductionCostPage'
      ),
      module: 'mes',
      code: 'mes-production-cost',
      get title() {
        return i18n.t('mes.nav.mes-production-cost');
      },
      titleKey: 'mes.nav.mes-production-cost',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:production_cost:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.energyManagement,
      element: lazyWithRetry(
        () => import('@/components/mes/EnergyManagementPage'),
        'EnergyManagementPage'
      ),
      module: 'mes',
      code: 'mes-energy-management',
      get title() {
        return i18n.t('mes.nav.mes-energy-management');
      },
      titleKey: 'mes.nav.mes-energy-management',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:energy_management:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.anomalyDetection,
      element: lazyWithRetry(
        () => import('@/components/mes/AnomalyDetectionPage'),
        'AnomalyDetectionPage'
      ),
      module: 'mes',
      code: 'mes-anomaly-detection',
      get title() {
        return i18n.t('mes.nav.mes-anomaly-detection');
      },
      titleKey: 'mes.nav.mes-anomaly-detection',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:anomaly_detection:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.workOrder,
      element: lazyWithRetry(() => import('@/components/mes/MesWorkOrderPage'), 'MesWorkOrderPage'),
      module: 'mes',
      code: 'mes-work-order',
      get title() {
        return i18n.t('mes.nav.mes-work-order');
      },
      titleKey: 'mes.nav.mes-work-order',
      template: 'list',
      group: 'business',
      requiredPermissions: ['mes:work_order:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.quality,
      element: lazyWithRetry(() => import('@/components/mes/MesQualityPage'), 'MesQualityPage'),
      module: 'mes',
      code: 'mes-quality',
      get title() {
        return i18n.t('mes.nav.mes-quality');
      },
      titleKey: 'mes.nav.mes-quality',
      template: 'list',
      group: 'process',
      requiredPermissions: ['mes:quality:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsOee,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesOeeDashboardPage'),
        'MesOeeDashboardPage'
      ),
      module: 'mes',
      code: 'mes-analytics-oee',
      get title() {
        return i18n.t('mes.nav.mes-analytics-oee');
      },
      titleKey: 'mes.nav.mes-analytics-oee',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsDelivery,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesDeliveryAnalyticsPage'),
        'MesDeliveryAnalyticsPage'
      ),
      module: 'mes',
      code: 'mes-analytics-delivery',
      get title() {
        return i18n.t('mes.nav.mes-analytics-delivery');
      },
      titleKey: 'mes.nav.mes-analytics-delivery',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsQualityPareto,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesQualityParetoPage'),
        'MesQualityParetoPage'
      ),
      module: 'mes',
      code: 'mes-analytics-quality-pareto',
      get title() {
        return i18n.t('mes.nav.mes-analytics-quality-pareto');
      },
      titleKey: 'mes.nav.mes-analytics-quality-pareto',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsMtbf,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesEquipmentMtbfPage'),
        'MesEquipmentMtbfPage'
      ),
      module: 'mes',
      code: 'mes-analytics-mtbf',
      get title() {
        return i18n.t('mes.nav.mes-analytics-mtbf');
      },
      titleKey: 'mes.nav.mes-analytics-mtbf',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsEnergy,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesEnergyCostPage'),
        'MesEnergyCostPage'
      ),
      module: 'mes',
      code: 'mes-analytics-energy',
      get title() {
        return i18n.t('mes.nav.mes-analytics-energy');
      },
      titleKey: 'mes.nav.mes-analytics-energy',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.analyticsCapacity,
      element: lazyWithRetry(
        () => import('@/components/mes/analytics/MesCapacityUtilizationPage'),
        'MesCapacityUtilizationPage'
      ),
      module: 'mes',
      code: 'mes-analytics-capacity',
      get title() {
        return i18n.t('mes.nav.mes-analytics-capacity');
      },
      titleKey: 'mes.nav.mes-analytics-capacity',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['mes:analytics:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.settingQualityTemplate,
      element: lazyWithRetry(
        () => import('@/components/mes/setting/QualityTemplatePage'),
        'QualityTemplatePage'
      ),
      module: 'mes',
      code: 'mes-quality-template',
      get title() {
        return i18n.t('mes.nav.mes-quality-template');
      },
      titleKey: 'mes.nav.mes-quality-template',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['mes:quality_template:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.settingBomVersionPolicy,
      element: lazyWithRetry(
        () => import('@/components/mes/setting/BomVersionPolicyPage'),
        'BomVersionPolicyPage'
      ),
      module: 'mes',
      code: 'mes-bom-version-policy',
      get title() {
        return i18n.t('mes.nav.mes-bom-version-policy');
      },
      titleKey: 'mes.nav.mes-bom-version-policy',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['mes:bom_version_policy:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.settingApsConfig,
      element: lazyWithRetry(
        () => import('@/components/mes/setting/ApsConfigPage'),
        'ApsConfigPage'
      ),
      module: 'mes',
      code: 'mes-aps-config',
      get title() {
        return i18n.t('mes.nav.mes-aps-config');
      },
      titleKey: 'mes.nav.mes-aps-config',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['mes:aps_config:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.settingEquipmentThreshold,
      element: lazyWithRetry(
        () => import('@/components/mes/setting/EquipmentThresholdPage'),
        'EquipmentThresholdPage'
      ),
      module: 'mes',
      code: 'mes-equipment-threshold',
      get title() {
        return i18n.t('mes.nav.mes-equipment-threshold');
      },
      titleKey: 'mes.nav.mes-equipment-threshold',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['mes:equipment_threshold:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: MES_PATHS.masterData,
      element: lazyWithRetry(
        () => import('@/components/mes/MesMasterDataPage'),
        'MesMasterDataPage'
      ),
      module: 'mes',
      code: 'mes-master-data',
      get title() {
        return i18n.t('mes.nav.mes-master-data');
      },
      titleKey: 'mes.nav.mes-master-data',
      template: 'management',
      group: 'master-data',
      requiredPermissions: ['mes:workshop:read'],
      action: 'read',
    } as unknown as RouteConfigV2,
    {
      path: MES_PATHS.capacity,
      element: lazyWithRetry(() => import('@/components/mes/CapacityPage'), 'CapacityPage'),
      module: 'mes',
      code: 'mes-capacity',
      get title() {
        return i18n.t('mes.nav.mes-capacity');
      },
      titleKey: 'mes.nav.mes-capacity',
      template: 'list',
      group: 'master',
      requiredPermissions: ['mes:workshop:read'],
      action: 'read',
    } as unknown as RouteConfigV2,
  ] as RouteConfigV2[],
};

// ---- 导航配置（供导航注册表使用） ----
export const mesNavConfig: ModuleNavConfig = {
  code: 'mes',
  get name() {
    return i18n.t('mes.nav.module_name');
  },
  nameKey: 'mes.nav.module_name',
  icon: 'Factory',
  path: MES_PATHS.root,
  permission: 'mes:module:read',
  source: 'core',
  suite: 'manufacturing',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('mes.nav.mes-dashboard_desc');
  },
  navItems: [
    {
      code: 'mes-dashboard',
      get label() {
        return i18n.t('mes.nav.mes-dashboard');
      },
      labelKey: 'mes.nav.mes-dashboard',
      icon: 'LayoutDashboard',
      path: MES_PATHS.dashboard,
      permission: 'mes:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('mes.nav.mes-production-orders_desc');
      },
    },
    {
      code: 'mes-production-orders',
      get label() {
        return i18n.t('mes.nav.mes-production-orders');
      },
      labelKey: 'mes.nav.mes-production-orders',
      icon: 'ClipboardList',
      path: MES_PATHS.productionOrders,
      permission: 'mes:production_order:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('mes.nav.mes-work-orders_desc');
      },
    },
    {
      code: 'mes-equipment',
      get label() {
        return i18n.t('mes.nav.mes-equipment');
      },
      labelKey: 'mes.nav.mes-equipment',
      icon: 'Wrench',
      path: MES_PATHS.equipment,
      permission: 'mes:equipment:read',
      order: 3,
      group: 'master',
      get description() {
        return i18n.t('mes.nav.mes-work-stations_desc');
      },
    },
    {
      code: 'mes-work-stations',
      get label() {
        return i18n.t('mes.nav.mes-work-stations');
      },
      labelKey: 'mes.nav.mes-work-stations',
      icon: 'MapPin',
      path: MES_PATHS.workStations,
      permission: 'mes:work_station:read',
      order: 4,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-teams_desc');
      },
    },
    {
      code: 'mes-teams',
      get label() {
        return i18n.t('mes.nav.mes-teams');
      },
      labelKey: 'mes.nav.mes-teams',
      icon: 'Users',
      path: MES_PATHS.teams,
      permission: 'mes:team:read',
      order: 5,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-material-requirement_desc');
      },
    },
    {
      code: 'mes-material-requirement',
      get label() {
        return i18n.t('mes.nav.mes-material-requirement');
      },
      labelKey: 'mes.nav.mes-material-requirement',
      icon: 'Package',
      path: MES_PATHS.materialRequirement,
      permission: 'mes:material:read',
      order: 6,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-process-routes_desc');
      },
    },
    {
      code: 'mes-process-routes',
      get label() {
        return i18n.t('mes.nav.mes-process-routes');
      },
      labelKey: 'mes.nav.mes-process-routes',
      icon: 'Route',
      path: MES_PATHS.processRoutes,
      permission: 'mes:process_route:read',
      order: 1,
      group: 'process',
      get description() {
        return i18n.t('mes.nav.mes-process-flow_desc');
      },
    },
    {
      code: 'mes-process-flow',
      get label() {
        return i18n.t('mes.nav.mes-process-flow');
      },
      labelKey: 'mes.nav.mes-process-flow',
      icon: 'GitBranch',
      path: MES_PATHS.processFlow,
      permission: 'mes:process_flow:read',
      order: 2,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-production-process_desc');
      },
    },
    {
      code: 'mes-production-process',
      get label() {
        return i18n.t('mes.nav.mes-production-process');
      },
      labelKey: 'mes.nav.mes-production-process',
      icon: 'Activity',
      path: MES_PATHS.productionProcess,
      permission: 'mes:production_process:read',
      order: 3,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-production-schedule_desc');
      },
    },
    {
      code: 'mes-production-schedule',
      get label() {
        return i18n.t('mes.nav.mes-production-schedule');
      },
      labelKey: 'mes.nav.mes-production-schedule',
      icon: 'Calendar',
      path: MES_PATHS.productionSchedule,
      permission: 'mes:production_schedule:read',
      order: 4,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-wip_desc');
      },
    },
    {
      code: 'mes-wip',
      get label() {
        return i18n.t('mes.nav.mes-wip');
      },
      labelKey: 'mes.nav.mes-wip',
      icon: 'Box',
      path: MES_PATHS.wip,
      permission: 'mes:wip:read',
      order: 5,
      group: 'process',
      get description() {
        return i18n.t('mes.nav.mes-quality-inspection_desc');
      },
    },
    {
      code: 'mes-quality-inspection',
      get label() {
        return i18n.t('mes.nav.mes-quality-inspection');
      },
      labelKey: 'mes.nav.mes-quality-inspection',
      icon: 'CheckCircle',
      path: MES_PATHS.qualityInspection,
      permission: 'mes:quality:read',
      order: 7,
      group: 'process',
      get description() {
        return i18n.t('mes.nav.mes-traceability_desc');
      },
    },
    {
      code: 'mes-traceability',
      get label() {
        return i18n.t('mes.nav.mes-traceability');
      },
      labelKey: 'mes.nav.mes-traceability',
      icon: 'Search',
      path: MES_PATHS.traceability,
      permission: 'mes:traceability:read',
      order: 8,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-production-kanban_desc');
      },
    },
    {
      code: 'mes-production-kanban',
      get label() {
        return i18n.t('mes.nav.mes-production-kanban');
      },
      labelKey: 'mes.nav.mes-production-kanban',
      icon: 'LayoutGrid',
      path: MES_PATHS.productionKanban,
      permission: 'mes:kanban:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('mes.nav.mes-production-record_desc');
      },
    },
    {
      code: 'mes-production-record',
      get label() {
        return i18n.t('mes.nav.mes-production-record');
      },
      labelKey: 'mes.nav.mes-production-record',
      icon: 'ScrollText',
      path: MES_PATHS.productionRecord,
      permission: 'mes:production_record:read',
      order: 2,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-work-report_desc');
      },
    },
    {
      code: 'mes-work-report',
      get label() {
        return i18n.t('mes.nav.mes-work-report');
      },
      labelKey: 'mes.nav.mes-work-report',
      icon: 'FileCheck',
      path: MES_PATHS.workReport,
      permission: 'mes:work_report:read',
      order: 3,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-equipment-oee_desc');
      },
    },
    {
      code: 'mes-equipment-oee',
      get label() {
        return i18n.t('mes.nav.mes-equipment-oee');
      },
      labelKey: 'mes.nav.mes-equipment-oee',
      icon: 'Gauge',
      path: MES_PATHS.equipmentOee,
      permission: 'mes:oee:read',
      order: 4,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-production-dashboard_desc');
      },
    },
    {
      code: 'mes-production-dashboard',
      get label() {
        return i18n.t('mes.nav.mes-production-dashboard');
      },
      labelKey: 'mes.nav.mes-production-dashboard',
      icon: 'BarChart3',
      path: MES_PATHS.productionDashboard,
      permission: 'mes:production_dashboard:read',
      order: 5,
      group: 'analytics',
      get description() {
        return i18n.t('mes.nav.mes-aps-scheduling_desc');
      },
    },
    {
      code: 'mes-aps-scheduling',
      get label() {
        return i18n.t('mes.nav.mes-aps-scheduling');
      },
      labelKey: 'mes.nav.mes-aps-scheduling',
      icon: 'Brain',
      path: MES_PATHS.apsScheduling,
      permission: 'mes:production_schedule:read',
      order: 6,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-production-cost_desc');
      },
    },
    {
      code: 'mes-production-cost',
      get label() {
        return i18n.t('mes.nav.mes-production-cost');
      },
      labelKey: 'mes.nav.mes-production-cost',
      icon: 'DollarSign',
      path: MES_PATHS.productionCost,
      permission: 'mes:production_cost:read',
      order: 6,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-energy-management_desc');
      },
    },
    {
      code: 'mes-energy-management',
      get label() {
        return i18n.t('mes.nav.mes-energy-management');
      },
      labelKey: 'mes.nav.mes-energy-management',
      icon: 'Zap',
      path: MES_PATHS.energyManagement,
      permission: 'mes:energy_management:read',
      order: 7,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-anomaly-detection_desc');
      },
    },
    {
      code: 'mes-anomaly-detection',
      get label() {
        return i18n.t('mes.nav.mes-anomaly-detection');
      },
      labelKey: 'mes.nav.mes-anomaly-detection',
      icon: 'AlertTriangle',
      path: MES_PATHS.anomalyDetection,
      permission: 'mes:anomaly_detection:read',
      order: 8,
      group: 'analytics',
      get description() {
        return i18n.t('mes.nav.mes-work-order_desc');
      },
    },
    {
      code: 'mes-work-order',
      get label() {
        return i18n.t('mes.nav.mes-work-order');
      },
      labelKey: 'mes.nav.mes-work-order',
      icon: 'ClipboardList',
      path: MES_PATHS.workOrder,
      permission: 'mes:work_order:read',
      order: 7,
      group: 'business',
      get description() {
        return i18n.t('mes.nav.mes-material-bom_desc');
      },
    },
    {
      code: 'mes-material-bom',
      get label() {
        return i18n.t('mes.nav.mes-material-bom');
      },
      labelKey: 'mes.nav.mes-material-bom',
      icon: 'GitBranch',
      path: MES_PATHS.materialBom,
      permission: 'mes:material:read',
      order: 8,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-material-issue_desc');
      },
    },
    {
      code: 'mes-material-issue',
      get label() {
        return i18n.t('mes.nav.mes-material-issue');
      },
      labelKey: 'mes.nav.mes-material-issue',
      icon: 'ArrowUpFromLine',
      path: MES_PATHS.materialIssue,
      permission: 'mes:material:update',
      order: 9,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-material-return_desc');
      },
    },
    {
      code: 'mes-material-return',
      get label() {
        return i18n.t('mes.nav.mes-material-return');
      },
      labelKey: 'mes.nav.mes-material-return',
      icon: 'ArrowDownToLine',
      path: MES_PATHS.materialReturn,
      permission: 'mes:material:update',
      order: 10,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-quality_desc');
      },
    },
    {
      code: 'mes-quality',
      get label() {
        return i18n.t('mes.nav.mes-quality');
      },
      labelKey: 'mes.nav.mes-quality',
      icon: 'CheckCircle',
      path: MES_PATHS.quality,
      permission: 'mes:quality:read',
      order: 9,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-oee_desc');
      },
    },
    {
      code: 'mes-analytics-oee',
      get label() {
        return i18n.t('mes.nav.mes-analytics-oee');
      },
      labelKey: 'mes.nav.mes-analytics-oee',
      icon: 'Gauge',
      path: MES_PATHS.analyticsOee,
      permission: 'mes:analytics:read',
      order: 9,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-delivery_desc');
      },
    },
    {
      code: 'mes-analytics-delivery',
      get label() {
        return i18n.t('mes.nav.mes-analytics-delivery');
      },
      labelKey: 'mes.nav.mes-analytics-delivery',
      icon: 'Truck',
      path: MES_PATHS.analyticsDelivery,
      permission: 'mes:analytics:read',
      order: 10,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-quality-pareto_desc');
      },
    },
    {
      code: 'mes-analytics-quality-pareto',
      get label() {
        return i18n.t('mes.nav.mes-analytics-quality-pareto');
      },
      labelKey: 'mes.nav.mes-analytics-quality-pareto',
      icon: 'BarChart3',
      path: MES_PATHS.analyticsQualityPareto,
      permission: 'mes:analytics:read',
      order: 11,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-mtbf_desc');
      },
    },
    {
      code: 'mes-analytics-mtbf',
      get label() {
        return i18n.t('mes.nav.mes-analytics-mtbf');
      },
      labelKey: 'mes.nav.mes-analytics-mtbf',
      icon: 'Wrench',
      path: MES_PATHS.analyticsMtbf,
      permission: 'mes:analytics:read',
      order: 12,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-energy_desc');
      },
    },
    {
      code: 'mes-analytics-energy',
      get label() {
        return i18n.t('mes.nav.mes-analytics-energy');
      },
      labelKey: 'mes.nav.mes-analytics-energy',
      icon: 'Zap',
      path: MES_PATHS.analyticsEnergy,
      permission: 'mes:analytics:read',
      order: 13,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-analytics-capacity_desc');
      },
    },
    {
      code: 'mes-analytics-capacity',
      get label() {
        return i18n.t('mes.nav.mes-analytics-capacity');
      },
      labelKey: 'mes.nav.mes-analytics-capacity',
      icon: 'TrendingUp',
      path: MES_PATHS.analyticsCapacity,
      permission: 'mes:analytics:read',
      order: 14,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-quality-template_desc');
      },
    },
    {
      code: 'mes-quality-template',
      get label() {
        return i18n.t('mes.nav.mes-quality-template');
      },
      labelKey: 'mes.nav.mes-quality-template',
      icon: 'ClipboardCheck',
      path: MES_PATHS.settingQualityTemplate,
      permission: 'mes:quality_template:read',
      order: 1,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-bom-version-policy_desc');
      },
    },
    {
      code: 'mes-bom-version-policy',
      get label() {
        return i18n.t('mes.nav.mes-bom-version-policy');
      },
      labelKey: 'mes.nav.mes-bom-version-policy',
      icon: 'GitBranch',
      path: MES_PATHS.settingBomVersionPolicy,
      permission: 'mes:bom_version_policy:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-aps-config_desc');
      },
    },
    {
      code: 'mes-aps-config',
      get label() {
        return i18n.t('mes.nav.mes-aps-config');
      },
      labelKey: 'mes.nav.mes-aps-config',
      icon: 'Settings2',
      path: MES_PATHS.settingApsConfig,
      permission: 'mes:aps_config:read',
      order: 3,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-equipment-threshold_desc');
      },
    },
    {
      code: 'mes-equipment-threshold',
      get label() {
        return i18n.t('mes.nav.mes-equipment-threshold');
      },
      labelKey: 'mes.nav.mes-equipment-threshold',
      icon: 'Gauge',
      path: MES_PATHS.settingEquipmentThreshold,
      permission: 'mes:equipment_threshold:read',
      order: 4,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-equipment-threshold_desc');
      },
    },
    {
      code: 'mes-master-data',
      get label() {
        return i18n.t('mes.nav.mes-master-data');
      },
      labelKey: 'mes.nav.mes-master-data',
      icon: 'Factory',
      path: MES_PATHS.masterData,
      permission: 'mes:workshop:read',
      order: 5,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-master-data_desc');
      },
    },
    {
      code: 'mes-capacity',
      get label() {
        return i18n.t('mes.nav.mes-capacity');
      },
      labelKey: 'mes.nav.mes-capacity',
      icon: 'CalendarDays',
      path: MES_PATHS.capacity,
      permission: 'mes:workshop:read',
      order: 6,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('mes.nav.mes-capacity_desc');
      },
    },
  ],
};
