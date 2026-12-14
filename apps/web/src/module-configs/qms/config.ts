import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 QMS_PATHS.xxx，而非硬编码字符串
export const QMS_PATHS = {
  root: '/qms',
  dashboard: '/qms/dashboard',
  inspection: '/qms/inspection',
  qualityControl: '/qms/quality-control',
  nonconformance: '/qms/nonconformance',
  correctiveActions: '/qms/corrective-actions',
  auditManagement: '/qms/audit-management',
  standards: '/qms/standards',
  inspectionStandard: '/qms/inspection-standard',
  standardDetail: '/qms/standards/:id',
  apqp: '/qms/apqp',
  fmea: '/qms/fmea',
  spc: '/qms/spc',
  eightd: '/qms/eightd',
  qualityCost: '/qms/quality-cost',
  // BI 分析页（6 个）
  qualityTrend: '/qms/analytics/quality-trend',
  defectPareto: '/qms/analytics/defect-pareto',
  costAnalysis: '/qms/analytics/cost-analysis',
  spcControlChart: '/qms/analytics/spc-control-chart',
  fmeaRiskMatrix: '/qms/analytics/fmea-risk-matrix',
  auditCompliance: '/qms/analytics/audit-compliance',
  // 详情页（6 个）
  inspectionDetail: '/qms/inspection/:id',
  issueDetail: '/qms/issues/:id',
  auditPlanDetail: '/qms/audit-management/:id',
  eightDDetail: '/qms/eightd/:id',
  apqpDetail: '/qms/apqp/:id',
  fmeaDetail: '/qms/fmea/:id',
  eightD: '/qms/eight-d',
  audit: '/qms/audit',
  qualityTasks: '/qms/quality-tasks',
  alerts: '/qms/alerts',
} as const;
// ---- 路由配置（供路由系统使用） ----
export const qmsModuleConfig: RouteModuleConfig = {
  code: 'qms',
  get name() {
    return i18n.t('shared.config.qms_name');
  },
  nameKey: 'shared.config.qms_name',
  icon: 'Shield',
  path: QMS_PATHS.root,
  source: 'core',
  suite: 'quality',
  status: 'online',
  order: 9,
  get description() {
    return i18n.t('qms.nav.module_name_desc');
  },
  permission: 'qms:dashboard:read',
  routes: [
    {
      path: QMS_PATHS.inspectionStandard,
      element: lazyWithRetry(
        () => import('@/components/qms/InspectionStandardPage'),
        'InspectionStandardPage'
      ),
      module: 'qms',
      code: 'qms-inspection-standard',
      get title() {
        return i18n.t('qms.nav.qms-inspection-standard');
      },
      titleKey: 'qms.nav.qms-inspection-standard',
      template: 'list',
      group: 'master',
      requiredPermissions: ['qms:standard:read'],
      action: 'read',
    } as unknown as RouteConfigV2,
    {
      path: QMS_PATHS.dashboard,
      element: lazyWithRetry(() => import('@/components/qms/QmsDashboardPage'), 'QmsDashboardPage'),
      module: 'qms',
      code: 'qms-dashboard',
      get title() {
        return i18n.t('qms.nav.qms-dashboard');
      },
      titleKey: 'qms.nav.qms-dashboard',
      template: 'dashboard',
      group: 'overview',
      requiredPermissions: ['qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.inspection,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsInspectionRedesignPage'),
        'QmsInspectionRedesignPage'
      ),
      module: 'qms',
      code: 'qms-inspection',
      get title() {
        return i18n.t('qms.nav.qms-inspection');
      },
      titleKey: 'qms.nav.qms-inspection',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:inspection:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.qualityControl,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsQualityControlPage'),
        'QmsQualityControlPage'
      ),
      module: 'qms',
      code: 'qms-quality-control',
      get title() {
        return i18n.t('qms.nav.qms-quality-control');
      },
      titleKey: 'qms.nav.qms-quality-control',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:quality_control:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.nonconformance,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsNonconformanceRedesignPage'),
        'QmsNonconformanceRedesignPage'
      ),
      module: 'qms',
      code: 'qms-nonconformance',
      get title() {
        return i18n.t('qms.nav.qms-nonconformance');
      },
      titleKey: 'qms.nav.qms-nonconformance',
      template: 'list',
      group: 'business',
      requiredPermissions: ['qms:nonconformance:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.correctiveActions,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsCorrectiveActionPage'),
        'QmsCorrectiveActionPage'
      ),
      module: 'qms',
      code: 'qms-corrective-actions',
      get title() {
        return i18n.t('qms.nav.qms-corrective-actions');
      },
      titleKey: 'qms.nav.qms-corrective-actions',
      template: 'list',
      group: 'business',
      requiredPermissions: ['qms:action:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.auditManagement,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsAuditManagementPage'),
        'QmsAuditManagementPage'
      ),
      module: 'qms',
      code: 'qms-audit-management',
      get title() {
        return i18n.t('qms.nav.qms-audit-management');
      },
      titleKey: 'qms.nav.qms-audit-management',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:audit:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.eightD,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsEightDRedesignPage'),
        'QmsEightDRedesignPage'
      ),
      module: 'qms',
      code: 'qms-eight-d',
      get title() {
        return i18n.t('qms.nav.qms-eight-d');
      },
      titleKey: 'qms.nav.qms-eight-d',
      template: 'list',
      group: 'business',
      requiredPermissions: ['qms:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.audit,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsAuditRedesignPage'),
        'QmsAuditRedesignPage'
      ),
      module: 'qms',
      code: 'qms-audit',
      get title() {
        return i18n.t('qms.nav.qms-audit');
      },
      titleKey: 'qms.nav.qms-audit',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:audit:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.standards,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsStandardListPage'),
        'QmsStandardListPage'
      ),
      module: 'qms',
      code: 'qms-standards',
      get title() {
        return i18n.t('qms.nav.qms-standards');
      },
      titleKey: 'qms.nav.qms-standards',
      template: 'list',
      group: 'master',
      requiredPermissions: ['qms:standard:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.standardDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsStandardDetailPage'),
        'QmsStandardDetailPage'
      ),
      module: 'qms',
      code: 'qms-standard-detail',
      get title() {
        return i18n.t('qms.nav.qms-standard-detail');
      },
      titleKey: 'qms.nav.qms-standard-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:standard:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.apqp,
      element: lazyWithRetry(() => import('@/components/qms/QmsApqpPage'), 'QmsApqpPage'),
      module: 'qms',
      code: 'qms-apqp',
      get title() {
        return i18n.t('qms.nav.qms-apqp');
      },
      titleKey: 'qms.nav.qms-apqp',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:apqp:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.fmea,
      element: lazyWithRetry(() => import('@/components/qms/QmsFmeaPage'), 'QmsFmeaPage'),
      module: 'qms',
      code: 'qms-fmea',
      get title() {
        return i18n.t('qms.nav.qms-fmea');
      },
      titleKey: 'qms.nav.qms-fmea',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:fmea:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.spc,
      element: lazyWithRetry(() => import('@/components/qms/QmsSpcPage'), 'QmsSpcPage'),
      module: 'qms',
      code: 'qms-spc',
      get title() {
        return i18n.t('qms.nav.qms-spc');
      },
      titleKey: 'qms.nav.qms-spc',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:spc:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.eightd,
      element: lazyWithRetry(() => import('@/components/qms/QmsEightDPage'), 'QmsEightDPage'),
      module: 'qms',
      code: 'qms-eightd',
      get title() {
        return i18n.t('qms.nav.qms-eightd');
      },
      titleKey: 'qms.nav.qms-eightd',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:eightd:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.qualityCost,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsQualityCostPage'),
        'QmsQualityCostPage'
      ),
      module: 'qms',
      code: 'qms-quality-cost',
      get title() {
        return i18n.t('qms.nav.qms-quality-cost');
      },
      titleKey: 'qms.nav.qms-quality-cost',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:quality_cost:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    // ---- BI 分析页（6 个） ----
    {
      path: QMS_PATHS.qualityTrend,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsQualityTrendPage'),
        'QmsQualityTrendPage'
      ),
      module: 'qms',
      code: 'qms-quality-trend',
      get title() {
        return i18n.t('qms.nav.qms-quality-trend');
      },
      titleKey: 'qms.nav.qms-quality-trend',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.defectPareto,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsDefectParetoPage'),
        'QmsDefectParetoPage'
      ),
      module: 'qms',
      code: 'qms-defect-pareto',
      get title() {
        return i18n.t('qms.nav.qms-defect-pareto');
      },
      titleKey: 'qms.nav.qms-defect-pareto',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.costAnalysis,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsCostAnalysisPage'),
        'QmsCostAnalysisPage'
      ),
      module: 'qms',
      code: 'qms-cost-analysis',
      get title() {
        return i18n.t('qms.nav.qms-cost-analysis');
      },
      titleKey: 'qms.nav.qms-cost-analysis',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.spcControlChart,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsSpcControlChartPage'),
        'QmsSpcControlChartPage'
      ),
      module: 'qms',
      code: 'qms-spc-control-chart',
      get title() {
        return i18n.t('qms.nav.qms-spc-control-chart');
      },
      titleKey: 'qms.nav.qms-spc-control-chart',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.fmeaRiskMatrix,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsFmeaRiskMatrixPage'),
        'QmsFmeaRiskMatrixPage'
      ),
      module: 'qms',
      code: 'qms-fmea-risk-matrix',
      get title() {
        return i18n.t('qms.nav.qms-fmea-risk-matrix');
      },
      titleKey: 'qms.nav.qms-fmea-risk-matrix',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.auditCompliance,
      element: lazyWithRetry(
        () => import('@/components/qms/analytics/QmsAuditCompliancePage'),
        'QmsAuditCompliancePage'
      ),
      module: 'qms',
      code: 'qms-audit-compliance',
      get title() {
        return i18n.t('qms.nav.qms-audit-compliance');
      },
      titleKey: 'qms.nav.qms-audit-compliance',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['qms:analytics:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    // ---- 详情页（6 个） ----
    {
      path: QMS_PATHS.inspectionDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsInspectionDetailPage'),
        'QmsInspectionDetailPage'
      ),
      module: 'qms',
      code: 'qms-inspection-detail',
      get title() {
        return i18n.t('qms.nav.qms-inspection-detail');
      },
      titleKey: 'qms.nav.qms-inspection-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:inspection:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.issueDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsIssueDetailPage'),
        'QmsIssueDetailPage'
      ),
      module: 'qms',
      code: 'qms-issue-detail',
      get title() {
        return i18n.t('qms.nav.qms-issue-detail');
      },
      titleKey: 'qms.nav.qms-issue-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:nonconformance:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.auditPlanDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsAuditPlanDetailPage'),
        'QmsAuditPlanDetailPage'
      ),
      module: 'qms',
      code: 'qms-audit-plan-detail',
      get title() {
        return i18n.t('qms.nav.qms-audit-plan-detail');
      },
      titleKey: 'qms.nav.qms-audit-plan-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:audit:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.eightDDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsEightDDetailPage'),
        'QmsEightDDetailPage'
      ),
      module: 'qms',
      code: 'qms-eightd-detail',
      get title() {
        return i18n.t('shared.config.8d_7');
      },
      titleKey: 'shared.config.8d_7',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:eightd:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.apqpDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsApqpProjectDetailPage'),
        'QmsApqpProjectDetailPage'
      ),
      module: 'qms',
      code: 'qms-apqp-detail',
      get title() {
        return i18n.t('shared.config.apqp_8');
      },
      titleKey: 'shared.config.apqp_8',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:apqp:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.fmeaDetail,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsFmeaDetailPage'),
        'QmsFmeaDetailPage'
      ),
      module: 'qms',
      code: 'qms-fmea-detail',
      get title() {
        return i18n.t('shared.config.fmea_9');
      },
      titleKey: 'shared.config.fmea_9',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['qms:fmea:read', 'qms:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.qualityTasks,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsQualityTaskPage'),
        'QmsQualityTaskPage'
      ),
      module: 'qms',
      code: 'qms-quality-tasks',
      get title() {
        return i18n.t('qms.nav.qms-quality-tasks');
      },
      titleKey: 'qms.nav.qms-quality-tasks',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:quality_task:read'],
      action: 'write',
    } as RouteConfigV2,
    {
      path: QMS_PATHS.alerts,
      element: lazyWithRetry(
        () => import('@/components/qms/QmsAlertCenterPage'),
        'QmsAlertCenterPage'
      ),
      module: 'qms',
      code: 'qms-alerts',
      get title() {
        return i18n.t('qms.nav.qms-alerts');
      },
      titleKey: 'qms.nav.qms-alerts',
      template: 'list',
      group: 'process',
      requiredPermissions: ['qms:dashboard:read'],
      action: 'write',
    } as RouteConfigV2,
  ] as RouteConfigV2[],
};

// ---- 导航配置（供导航注册表使用） ----
export const qmsNavConfig: ModuleNavConfig = {
  code: 'qms',
  get name() {
    return i18n.t('qms.nav.module_name');
  },
  nameKey: 'qms.nav.module_name',
  icon: 'Shield',
  path: QMS_PATHS.root,
  permission: 'qms:dashboard:read',
  source: 'core',
  suite: 'quality',
  status: 'online',
  order: 9,
  get description() {
    return i18n.t('qms.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'qms-dashboard',
      get label() {
        return i18n.t('qms.nav.qms-dashboard');
      },
      labelKey: 'qms.nav.qms-dashboard',
      icon: 'LayoutDashboard',
      path: QMS_PATHS.dashboard,
      permission: 'qms:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('qms.nav.qms-dashboard_desc');
      },
    },
    {
      code: 'qms-inspection',
      get label() {
        return i18n.t('qms.nav.qms-inspection');
      },
      labelKey: 'qms.nav.qms-inspection',
      icon: 'CheckSquare',
      path: QMS_PATHS.inspection,
      permission: 'qms:inspection:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('qms.nav.qms-inspection_desc');
      },
    },
    {
      code: 'qms-quality-control',
      get label() {
        return i18n.t('qms.nav.qms-quality-control');
      },
      labelKey: 'qms.nav.qms-quality-control',
      icon: 'ClipboardList',
      path: QMS_PATHS.qualityControl,
      permission: 'qms:quality_control:read',
      order: 2,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-quality-control_desc');
      },
    },
    {
      code: 'qms-nonconformance',
      get label() {
        return i18n.t('qms.nav.qms-nonconformance');
      },
      labelKey: 'qms.nav.qms-nonconformance',
      icon: 'XCircle',
      path: QMS_PATHS.nonconformance,
      permission: 'qms:nonconformance:read',
      order: 3,
      group: 'business',
      get description() {
        return i18n.t('qms.nav.qms-nonconformance_desc');
      },
    },
    {
      code: 'qms-corrective-actions',
      get label() {
        return i18n.t('qms.nav.qms-corrective-actions');
      },
      labelKey: 'qms.nav.qms-corrective-actions',
      icon: 'Wrench',
      path: QMS_PATHS.correctiveActions,
      permission: 'qms:action:read',
      order: 3,
      group: 'business',
      get description() {
        return i18n.t('qms.nav.qms-corrective-actions_desc');
      },
    },
    {
      code: 'qms-standards',
      get label() {
        return i18n.t('qms.nav.qms-standards');
      },
      labelKey: 'qms.nav.qms-standards',
      icon: 'FileText',
      path: QMS_PATHS.standards,
      permission: 'qms:standard:read',
      order: 4,
      group: 'master',
      get description() {
        return i18n.t('qms.nav.qms-standards_desc');
      },
    },
    {
      code: 'qms-audit-management',
      get label() {
        return i18n.t('qms.nav.qms-audit-management');
      },
      labelKey: 'qms.nav.qms-audit-management',
      icon: 'SearchCheck',
      path: QMS_PATHS.auditManagement,
      permission: 'qms:audit:read',
      order: 3,
      group: 'process',
      get description() {
        return i18n.t('qms.nav.qms-audit-management_desc');
      },
    },
    {
      code: 'qms-apqp',
      get label() {
        return i18n.t('qms.nav.qms-apqp');
      },
      labelKey: 'qms.nav.qms-apqp',
      icon: 'BookOpen',
      path: QMS_PATHS.apqp,
      permission: 'qms:apqp:read',
      order: 4,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-apqp_desc');
      },
    },
    {
      code: 'qms-fmea',
      get label() {
        return i18n.t('qms.nav.qms-fmea');
      },
      labelKey: 'qms.nav.qms-fmea',
      icon: 'AlertTriangle',
      path: QMS_PATHS.fmea,
      permission: 'qms:fmea:read',
      order: 5,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-fmea_desc');
      },
    },
    {
      code: 'qms-eightd',
      get label() {
        return i18n.t('qms.nav.qms-eightd');
      },
      labelKey: 'qms.nav.qms-eightd',
      icon: 'FileCheck',
      path: QMS_PATHS.eightd,
      permission: 'qms:eightd:read',
      order: 6,
      group: 'process',
      get description() {
        return i18n.t('qms.nav.qms-eightd_desc');
      },
    },
    {
      code: 'qms-spc',
      get label() {
        return i18n.t('qms.nav.qms-spc');
      },
      labelKey: 'qms.nav.qms-spc',
      icon: 'TrendingUp',
      path: QMS_PATHS.spc,
      permission: 'qms:spc:read',
      order: 1,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-spc_desc');
      },
    },
    {
      code: 'qms-quality-cost',
      get label() {
        return i18n.t('qms.nav.qms-quality-cost');
      },
      labelKey: 'qms.nav.qms-quality-cost',
      icon: 'Wallet',
      path: QMS_PATHS.qualityCost,
      permission: 'qms:quality_cost:read',
      order: 2,
      group: 'analytics',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-quality-cost_desc');
      },
    },
    // ---- BI 分析页导航（6 个） ----
    {
      code: 'qms-quality-trend',
      get label() {
        return i18n.t('qms.nav.qms-quality-trend');
      },
      labelKey: 'qms.nav.qms-quality-trend',
      icon: 'LineChart',
      path: QMS_PATHS.qualityTrend,
      permission: 'qms:analytics:read',
      order: 3,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-quality-trend_desc');
      },
    },
    {
      code: 'qms-defect-pareto',
      get label() {
        return i18n.t('qms.nav.qms-defect-pareto');
      },
      labelKey: 'qms.nav.qms-defect-pareto',
      icon: 'BarChart3',
      path: QMS_PATHS.defectPareto,
      permission: 'qms:analytics:read',
      order: 4,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-defect-pareto_desc');
      },
    },
    {
      code: 'qms-cost-analysis',
      get label() {
        return i18n.t('qms.nav.qms-cost-analysis');
      },
      labelKey: 'qms.nav.qms-cost-analysis',
      icon: 'PieChart',
      path: QMS_PATHS.costAnalysis,
      permission: 'qms:analytics:read',
      order: 5,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-cost-analysis_desc');
      },
    },
    {
      code: 'qms-spc-control-chart',
      get label() {
        return i18n.t('qms.nav.qms-spc-control-chart');
      },
      labelKey: 'qms.nav.qms-spc-control-chart',
      icon: 'Activity',
      path: QMS_PATHS.spcControlChart,
      permission: 'qms:analytics:read',
      order: 6,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-spc-control-chart_desc');
      },
    },
    {
      code: 'qms-fmea-risk-matrix',
      get label() {
        return i18n.t('qms.nav.qms-fmea-risk-matrix');
      },
      labelKey: 'qms.nav.qms-fmea-risk-matrix',
      icon: 'Grid3x3',
      path: QMS_PATHS.fmeaRiskMatrix,
      permission: 'qms:analytics:read',
      order: 7,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-fmea-risk-matrix_desc');
      },
    },
    {
      code: 'qms-inspection-standard',
      get label() {
        return i18n.t('qms.nav.qms-inspection-standard');
      },
      labelKey: 'qms.nav.qms-inspection-standard',
      icon: 'ClipboardList',
      path: QMS_PATHS.inspectionStandard,
      permission: 'qms:standard:read',
      order: 9,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-inspection-standard_desc');
      },
    },
    {
      code: 'qms-audit-compliance',
      get label() {
        return i18n.t('qms.nav.qms-audit-compliance');
      },
      labelKey: 'qms.nav.qms-audit-compliance',
      icon: 'ShieldCheck',
      path: QMS_PATHS.auditCompliance,
      permission: 'qms:analytics:read',
      order: 8,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('qms.nav.qms-audit-compliance_desc');
      },
    },
    {
      code: 'qms-quality-tasks',
      get label() {
        return i18n.t('qms.nav.qms-quality-tasks');
      },
      labelKey: 'qms.nav.qms-quality-tasks',
      icon: 'Workflow',
      path: QMS_PATHS.qualityTasks,
      permission: 'qms:quality_task:read',
      order: 30,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('qms.nav.qms-quality-tasks_desc');
      },
    },
    {
      code: 'qms-alerts',
      get label() {
        return i18n.t('qms.nav.qms-alerts');
      },
      labelKey: 'qms.nav.qms-alerts',
      icon: 'Bell',
      path: QMS_PATHS.alerts,
      permission: 'qms:dashboard:read',
      order: 31,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('qms.nav.qms-alerts_desc');
      },
    },
  ],
};
