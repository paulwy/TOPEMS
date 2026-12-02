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
} as const;

// ---- V257 P0-1：页面级 Props interface（Frontend 泛型收紧 · 3/15 核心模块首批）----
// 命名规则：<DisplayName> + 'Props'，严格 1:1 对应 lazyWithRetry 第 2 参数 DisplayName
// 字段策略：template 通用字段（list/pageSize/filters · form/mode/initialValues · detail/id · etc.）+ PATH 动态段参数（:id → id?）
// 深层字段（filters/initialValues）先宽松 Record<string, unknown>，V257 P1-1 tsc 后细化

interface InspectionStandardPageProps {
  /** 激活 Tab：items | plans | samplingPlans */
  activeTab?: string;
}

interface QmsDashboardPageProps {
  /** 统计指标列表（可选）*/

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 时间范围自定义起点（period='custom' 时）*/

  periodStart?: string;

  /** 时间范围自定义终点 */

  periodEnd?: string;

  /** 自动刷新间隔（秒）*/

  refreshIntervalSec?: number;
}

interface QmsInspectionPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsQualityControlPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsNonconformancePageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsCorrectiveActionPageProps {
  /** 分页：当前页码 */
  page?: number;

  /** 分页：每页大小 */
  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown> */
  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框） */
  searchKeyword?: string;
}

interface QmsAuditManagementPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsStandardListPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsStandardDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsApqpPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsFmeaPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsSpcPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsEightDPageProps {
  /** 分页：当前页码 */

  page?: number;

  /** 分页：每页大小 */

  pageSize?: number;

  /** 过滤器：前端宽松 Record<string, unknown>（V257 P1-1 深度细化时升级为 schema）*/

  filters?: Record<string, unknown>;

  /** 关键字搜索（顶部搜索框）*/

  searchKeyword?: string;

  /** 排序字段 */

  sortBy?: string;

  /** 排序方向 */

  sortOrder?: 'asc' | 'desc';
}

interface QmsQualityCostPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsQualityTrendPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsDefectParetoPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsCostAnalysisPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsSpcControlChartPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsFmeaRiskMatrixPageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsAuditCompliancePageProps {
  /** 统计维度 */

  dimensions?: string[];

  /** 统计指标 */

  metrics?: string[];

  /** 时间范围 */

  period?: '7d' | '30d' | '90d' | 'custom';

  /** 过滤器 */

  filters?: Record<string, unknown>;
}

interface QmsInspectionDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsIssueDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsAuditPlanDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsEightDDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsApqpProjectDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}

interface QmsFmeaDetailPageProps {
  /** 实体主键 ID（匹配 PATHS.:id）*/

  id?: string;

  /** 实体类型（多态详情页：区分 inspection/issue/audit-plan 等）*/

  entityType?: string;

  /** 是否预览模式（部分详情页只读预览）*/

  previewMode?: boolean;

  /** 版本号（带版本控制的实体）*/

  version?: string | number;
}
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
    } as unknown as RouteConfigV2<InspectionStandardPageProps>,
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
    } as RouteConfigV2<QmsDashboardPageProps>,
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
    } as RouteConfigV2<QmsInspectionPageProps>,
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
    } as RouteConfigV2<QmsQualityControlPageProps>,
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
    } as RouteConfigV2<QmsNonconformancePageProps>,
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
    } as RouteConfigV2<QmsCorrectiveActionPageProps>,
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
    } as RouteConfigV2<QmsAuditManagementPageProps>,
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
    } as RouteConfigV2<Record<string, never>>,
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
    } as RouteConfigV2<Record<string, never>>,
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
    } as RouteConfigV2<QmsStandardListPageProps>,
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
    } as RouteConfigV2<QmsStandardDetailPageProps>,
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
    } as RouteConfigV2<QmsApqpPageProps>,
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
    } as RouteConfigV2<QmsFmeaPageProps>,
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
    } as RouteConfigV2<QmsSpcPageProps>,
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
    } as RouteConfigV2<QmsEightDPageProps>,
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
    } as RouteConfigV2<QmsQualityCostPageProps>,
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
    } as RouteConfigV2<QmsQualityTrendPageProps>,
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
    } as RouteConfigV2<QmsDefectParetoPageProps>,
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
    } as RouteConfigV2<QmsCostAnalysisPageProps>,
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
    } as RouteConfigV2<QmsSpcControlChartPageProps>,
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
    } as RouteConfigV2<QmsFmeaRiskMatrixPageProps>,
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
    } as RouteConfigV2<QmsAuditCompliancePageProps>,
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
    } as RouteConfigV2<QmsInspectionDetailPageProps>,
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
    } as RouteConfigV2<QmsIssueDetailPageProps>,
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
    } as RouteConfigV2<QmsAuditPlanDetailPageProps>,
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
    } as RouteConfigV2<QmsEightDDetailPageProps>,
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
    } as RouteConfigV2<QmsApqpProjectDetailPageProps>,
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
    } as RouteConfigV2<QmsFmeaDetailPageProps>,
  ] as RouteConfigV2<Record<string, unknown>>[],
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
  ],
};
