import { createElement } from 'react';
import { Navigate } from 'react-router-dom';
import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

interface ReportDashboardPageProps {}
interface ReportListPageProps {}
interface ReportViewerPageRouteProps {
  reportId?: string;
  templateId?: string;
  parameters?: Record<string, unknown>;
}
interface ReportDesignPageProps {}
interface ReportBuilderPageProps {}
interface ReportSchedulePageProps {}
interface ReportSubscriptionPageProps {}
interface TemplateManagementPageProps {}

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 REPORT_PATHS.xxx，而非硬编码字符串
export const REPORT_PATHS = {
  root: '/report',
  dashboard: '/report/dashboard',
  list: '/report/list',
  viewer: '/report/viewer',
  design: '/report/design',
  builder: '/report/builder',
  schedule: '/report/schedule',
  subscription: '/report/subscription',
  template: '/report/template',
  report: '/report/report',
} as const;

// ---- 路由配置（供路由系统使用） ----
const reportDashboardRoute: RouteConfigV2<ReportDashboardPageProps> = {
  path: REPORT_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/report/ReportPage'), 'ReportPage'),
  module: 'report',
  get title() {
    return i18n.t('report.nav.report-dashboard');
  },
  titleKey: 'report.nav.report-dashboard',
  code: 'report-dashboard',
  requiredPermissions: ['report:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const reportListRoute: RouteConfigV2<ReportListPageProps> = {
  path: REPORT_PATHS.list,
  element: lazyWithRetry(() => import('@/components/report/ReportListPage'), 'ReportListPage'),
  module: 'report',
  get title() {
    return i18n.t('report.nav.report-list');
  },
  titleKey: 'report.nav.report-list',
  code: 'report-list',
  requiredPermissions: ['report:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'report',
};

const reportViewerRoute = {
  path: REPORT_PATHS.viewer,
  element: lazyWithRetry(() => import('@/components/report/ReportViewer'), 'ReportViewer'),
  module: 'report',
  get title() {
    return i18n.t('report.nav.report-viewer');
  },
  titleKey: 'report.nav.report-viewer',
  code: 'report-viewer',
  requiredPermissions: ['report:dashboard:read'],
  action: 'read',
  template: 'detail',
  group: 'business',
} as RouteConfigV2<ReportViewerPageRouteProps>;

const reportRoutes: RouteConfigV2[] = [
  reportDashboardRoute,
  reportListRoute,
  reportViewerRoute,
  {
    path: REPORT_PATHS.design,
    element: lazyWithRetry(
      () => import('@/components/report/ReportDesignPage'),
      'ReportDesignPage'
    ),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-design');
    },
    titleKey: 'report.nav.report-design',
    code: 'report-design',
    requiredPermissions: ['report:design:write'],
    action: 'write',
    template: 'form',
    group: 'report',
  } as RouteConfigV2<ReportDesignPageProps>,
  {
    path: REPORT_PATHS.builder,
    element: lazyWithRetry(
      () => import('@/components/report/ReportBuilderPage'),
      'ReportBuilderPage'
    ),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-builder');
    },
    titleKey: 'report.nav.report-builder',
    code: 'report-builder',
    requiredPermissions: ['report:builder:write'],
    action: 'write',
    template: 'form',
    group: 'report',
  } as RouteConfigV2<ReportBuilderPageProps>,
  {
    path: REPORT_PATHS.schedule,
    element: lazyWithRetry(
      () => import('@/components/report/ReportSchedulePage'),
      'ReportSchedulePage'
    ),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-schedule');
    },
    titleKey: 'report.nav.report-schedule',
    code: 'report-schedule',
    requiredPermissions: ['report:schedule:read', 'report:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'process',
  } as RouteConfigV2<ReportSchedulePageProps>,
  {
    path: REPORT_PATHS.subscription,
    element: lazyWithRetry(
      () => import('@/components/report/ReportSubscriptionPage'),
      'ReportSubscriptionPage'
    ),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-subscription');
    },
    titleKey: 'report.nav.report-subscription',
    code: 'report-subscription',
    requiredPermissions: ['report:subscription:read', 'report:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'process',
  } as RouteConfigV2<ReportSubscriptionPageProps>,
  {
    path: REPORT_PATHS.template,
    element: lazyWithRetry(
      () => import('@/components/report/TemplateManagementPage'),
      'TemplateManagementPage'
    ),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-template');
    },
    titleKey: 'report.nav.report-template',
    code: 'report-template',
    requiredPermissions: ['report:template:read', 'report:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'setting',
  } as RouteConfigV2<TemplateManagementPageProps>,
  {
    /**
     * 2026-11-27：该路径与 BI 报表中心是同一后端、同一入口（见本文件导航段的
     * 「报表域唯一归属 bi」说明）。旧 ReportPage 假定后端返回带 config 包装的
     * ReportData，而 /api/bi/reports 实际是扁平行（{id,name,report_type,...}），
     * 页面因此长期卡在加载态 / 触发错误边界。这里改为重定向到 BI 报表中心，
     * 保留 /report/report 作为兼容入口，不再维护两套报表页。
     */
    path: REPORT_PATHS.report,
    element: createElement(Navigate, { to: '/bi/report', replace: true }),
    module: 'report',
    get title() {
      return i18n.t('report.nav.report-report');
    },
    titleKey: 'report.nav.report-report',
    code: 'report-report',
    requiredPermissions: ['report:dashboard:read'],
    action: 'read',
    template: 'list',
    group: 'report',
  },
];

export const reportModuleConfig: RouteModuleConfig = {
  code: 'report',
  get name() {
    return i18n.t('shared.config.report_name');
  },
  nameKey: 'shared.config.report_name',
  icon: 'FileSpreadsheet',
  path: REPORT_PATHS.root,
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 6,
  get description() {
    return i18n.t('report.nav.module_name_desc');
  },
  permission: 'report:dashboard:read',
  routes: reportRoutes,
};

// ---- 导航配置（供导航注册表使用） ----
export const reportNavConfig: ModuleNavConfig = {
  code: 'report',
  get name() {
    return i18n.t('report.nav.module_name');
  },
  nameKey: 'report.nav.module_name',
  icon: 'FileSpreadsheet',
  path: REPORT_PATHS.root,
  permission: 'report:dashboard:read',
  source: 'core',
  suite: 'enterprise',
  status: 'online',
  order: 6,
  get description() {
    return i18n.t('report.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'report-dashboard',
      get label() {
        return i18n.t('report.nav.report-dashboard');
      },
      labelKey: 'report.nav.report-dashboard',
      icon: 'LayoutDashboard',
      path: REPORT_PATHS.dashboard,
      permission: 'report:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      // P3 批4：报表域唯一归属 bi（report 前端复用 bi 后端 /api/bi，同一 analytics 服务）。
      // report-dashboard 与 bi-dashboard 重复入口，侧边栏隐藏（路由/权限/页签保留）。
      showInSidebar: false,
      get description() {
        return i18n.t('report.nav.report-dashboard_desc');
      },
    },
    {
      code: 'report-list',
      get label() {
        return i18n.t('report.nav.report-list');
      },
      labelKey: 'report.nav.report-list',
      icon: 'List',
      path: REPORT_PATHS.list,
      permission: 'report:dashboard:read',
      order: 1,
      group: 'report',
      showInTabs: true,
      // P3 批4：报表域唯一归属 bi（report-list 与 bi-report 重复入口，同一后端）。
      showInSidebar: false,
      get description() {
        return i18n.t('report.nav.report-list_desc');
      },
    },
    {
      code: 'report-design',
      get label() {
        return i18n.t('report.nav.report-design');
      },
      labelKey: 'report.nav.report-design',
      icon: 'Wand2',
      path: REPORT_PATHS.design,
      permission: 'report:design:write',
      order: 2,
      group: 'report',
      // P3 批4：报表域唯一归属 bi（report-design 与 bi-visualization 重复入口，同一后端）。
      showInSidebar: false,
      get description() {
        return i18n.t('report.nav.report-design_desc');
      },
    },
    {
      code: 'report-builder',
      get label() {
        return i18n.t('report.nav.report-builder');
      },
      labelKey: 'report.nav.report-builder',
      icon: 'Blocks',
      path: REPORT_PATHS.builder,
      permission: 'report:builder:write',
      order: 3,
      group: 'report',
      // P3 批4：报表域唯一归属 bi（report-builder 与 bi-report-builder 重复入口，同一后端）。
      showInSidebar: false,
      get description() {
        return i18n.t('report.nav.report-builder_desc');
      },
    },
    {
      code: 'report-schedule',
      get label() {
        return i18n.t('report.nav.report-schedule');
      },
      labelKey: 'report.nav.report-schedule',
      icon: 'Clock',
      path: REPORT_PATHS.schedule,
      permission: 'report:schedule:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('report.nav.report-schedule_desc');
      },
    },
    {
      code: 'report-subscription',
      get label() {
        return i18n.t('report.nav.report-subscription');
      },
      labelKey: 'report.nav.report-subscription',
      icon: 'Bell',
      path: REPORT_PATHS.subscription,
      permission: 'report:subscription:read',
      order: 2,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('report.nav.report-subscription_desc');
      },
    },
    {
      code: 'report-template',
      get label() {
        return i18n.t('report.nav.report-template');
      },
      labelKey: 'report.nav.report-template',
      icon: 'FolderKanban',
      path: REPORT_PATHS.template,
      permission: 'report:template:read',
      order: 1,
      group: 'setting',
      get description() {
        return i18n.t('report.nav.report-template_desc');
      },
    },
    {
      code: 'report-report',
      get label() {
        return i18n.t('report.nav.report-report');
      },
      labelKey: 'report.nav.report-report',
      icon: 'FileSpreadsheet',
      path: REPORT_PATHS.report,
      permission: 'report:dashboard:read',
      order: 4,
      group: 'report',
      // P3 批4：报表域唯一归属 bi（report-report 与 bi-report 重复入口，同一后端）。
      showInSidebar: false,
      get description() {
        return i18n.t('report.nav.report-report_desc');
      },
    },
    {
      code: 'report-viewer',
      get label() {
        return i18n.t('report.nav.report-viewer');
      },
      labelKey: 'report.nav.report-viewer',
      icon: 'Eye',
      path: REPORT_PATHS.viewer,
      permission: 'report:dashboard:read',
      order: 5,
      group: 'report',
      get description() {
        return i18n.t('report.nav.report-viewer_desc');
      },
    },
  ],
};
