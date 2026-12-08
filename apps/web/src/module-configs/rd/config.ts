import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 RD_PATHS.xxx，而非硬编码字符串

export const RD_PATHS = {
  root: '/rd',
  dashboard: '/rd/dashboard',
  overview: '/rd/overview',
  project: '/rd/project',
  projectCreate: '/rd/project/create',
  experiment: '/rd/experiment',
  experimentCreate: '/rd/experiment/create',
  formula: '/rd/formula',
  formulaCreate: '/rd/formula/create',
  material: '/rd/material',
  patent: '/rd/patent',
  researchCost: '/rd/research-cost',
  changeRequest: '/rd/change-request',
  materialTest: '/rd/material-test',
  code: '/rd/code',
  build: '/rd/build',
  test: '/rd/test',
  bug: '/rd/bug',
  review: '/rd/review',
  deploy: '/rd/deploy',
  release: '/rd/release',
  milestone: '/rd/milestone',
  doc: '/rd/doc',
  report: '/rd/report',
  settings: '/rd/settings',
  aiAnalysis: '/rd/ai-analyses',
} as const;
export interface DashboardPageProps {}

const dashboardRoute: RouteConfigV2 = {
  path: RD_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/rd/DashboardPage'), 'DashboardPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-dashboard');
  },
  titleKey: 'rd.nav.rd-dashboard',
  code: 'rd-dashboard',
  requiredPermissions: ['rd:dashboard:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const rsOverviewRoute: RouteConfigV2 = {
  path: RD_PATHS.overview,
  element: lazyWithRetry(() => import('@/components/rd/RsOverviewPage'), 'RsOverviewPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-overview');
  },
  titleKey: 'rd.nav.rd-overview',
  code: 'rd-overview',
  requiredPermissions: ['rd:overview:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const rsProjectListRoute: RouteConfigV2 = {
  path: RD_PATHS.project,
  element: lazyWithRetry(() => import('@/components/rd/RsProjectListPage'), 'RsProjectListPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-project');
  },
  titleKey: 'rd.nav.rd-project',
  code: 'rd-project',
  requiredPermissions: ['rd:project:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const rsProjectCreateRoute: RouteConfigV2 = {
  path: RD_PATHS.projectCreate,
  element: lazyWithRetry(
    () => import('@/components/rd/RsProjectCreatePage'),
    'RsProjectCreatePage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-project-create');
  },
  titleKey: 'rd.nav.rd-project-create',
  code: 'rd-project-create',
  requiredPermissions: ['rd:project:write'],
  action: 'write',
  template: 'form',
  group: 'business',
};

const rsProjectDetailRoute: RouteConfigV2 = {
  path: `${RD_PATHS.project}/:id`,
  element: lazyWithRetry(
    () => import('@/components/rd/RsProjectDetailPage'),
    'RsProjectDetailPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-project-detail');
  },
  titleKey: 'rd.nav.rd-project-detail',
  code: 'rd-project-detail',
  requiredPermissions: ['rd:project:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'detail',
  group: 'business',
};

const rsExperimentListRoute: RouteConfigV2 = {
  path: RD_PATHS.experiment,
  element: lazyWithRetry(
    () => import('@/components/rd/RsExperimentListPage'),
    'RsExperimentListPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-experiment');
  },
  titleKey: 'rd.nav.rd-experiment',
  code: 'rd-experiment',
  requiredPermissions: ['rd:experiment:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const rsExperimentCreateRoute: RouteConfigV2 = {
  path: RD_PATHS.experimentCreate,
  element: lazyWithRetry(
    () => import('@/components/rd/RsExperimentCreatePage'),
    'RsExperimentCreatePage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-experiment-create');
  },
  titleKey: 'rd.nav.rd-experiment-create',
  code: 'rd-experiment-create',
  requiredPermissions: ['rd:experiment:write'],
  action: 'write',
  template: 'form',
  group: 'business',
};

const rsExperimentDetailRoute: RouteConfigV2 = {
  path: `${RD_PATHS.experiment}/:id`,
  element: lazyWithRetry(
    () => import('@/components/rd/RsExperimentDetailPage'),
    'RsExperimentDetailPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-experiment-detail');
  },
  titleKey: 'rd.nav.rd-experiment-detail',
  code: 'rd-experiment-detail',
  requiredPermissions: ['rd:experiment:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'detail',
  group: 'business',
};

const rsFormulaListRoute: RouteConfigV2 = {
  path: RD_PATHS.formula,
  element: lazyWithRetry(() => import('@/components/rd/RsFormulaListPage'), 'RsFormulaListPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-formula');
  },
  titleKey: 'rd.nav.rd-formula',
  code: 'rd-formula',
  requiredPermissions: ['rd:formula:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsFormulaCreateRoute: RouteConfigV2 = {
  path: RD_PATHS.formulaCreate,
  element: lazyWithRetry(
    () => import('@/components/rd/RsFormulaCreatePage'),
    'RsFormulaCreatePage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-formula-create');
  },
  titleKey: 'rd.nav.rd-formula-create',
  code: 'rd-formula-create',
  requiredPermissions: ['rd:formula:write'],
  action: 'write',
  template: 'form',
  group: 'business',
};

const rsFormulaDetailRoute: RouteConfigV2 = {
  path: `${RD_PATHS.formula}/:id`,
  element: lazyWithRetry(
    () => import('@/components/rd/RsFormulaDetailPage'),
    'RsFormulaDetailPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-formula-detail');
  },
  titleKey: 'rd.nav.rd-formula-detail',
  code: 'rd-formula-detail',
  requiredPermissions: ['rd:formula:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'detail',
  group: 'business',
};

const rsMaterialListRoute: RouteConfigV2 = {
  path: RD_PATHS.material,
  element: lazyWithRetry(() => import('@/components/rd/RsMaterialListPage'), 'RsMaterialListPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-material');
  },
  titleKey: 'rd.nav.rd-material',
  code: 'rd-material',
  requiredPermissions: ['rd:material:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsPatentListRoute: RouteConfigV2 = {
  path: RD_PATHS.patent,
  element: lazyWithRetry(() => import('@/components/rd/RsPatentListPage'), 'RsPatentListPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-patent');
  },
  titleKey: 'rd.nav.rd-patent',
  code: 'rd-patent',
  requiredPermissions: ['rd:patent:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsResearchCostListRoute: RouteConfigV2 = {
  path: RD_PATHS.researchCost,
  element: lazyWithRetry(
    () => import('@/components/rd/RsResearchCostListPage'),
    'RsResearchCostListPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-research-cost');
  },
  titleKey: 'rd.nav.rd-research-cost',
  code: 'rd-research-cost',
  requiredPermissions: ['rd:research_cost:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsChangeRequestListRoute: RouteConfigV2 = {
  path: RD_PATHS.changeRequest,
  element: lazyWithRetry(
    () => import('@/components/rd/RsChangeRequestListPage'),
    'RsChangeRequestListPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-change-request');
  },
  titleKey: 'rd.nav.rd-change-request',
  code: 'rd-change-request',
  requiredPermissions: ['rd:change:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsMaterialTestListRoute: RouteConfigV2 = {
  path: RD_PATHS.materialTest,
  element: lazyWithRetry(
    () => import('@/components/rd/RsMaterialTestListPage'),
    'RsMaterialTestListPage'
  ),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-material-test');
  },
  titleKey: 'rd.nav.rd-material-test',
  code: 'rd-material-test',
  requiredPermissions: ['rd:material:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'master',
};

const rsCodeRoute: RouteConfigV2 = {
  path: RD_PATHS.code,
  element: lazyWithRetry(() => import('@/components/rd/RsCodePage'), 'RsCodePage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-code');
  },
  titleKey: 'rd.nav.rd-code',
  code: 'rd-code',
  requiredPermissions: ['rd:code:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const rsBuildRoute: RouteConfigV2 = {
  path: RD_PATHS.build,
  element: lazyWithRetry(() => import('@/components/rd/RsBuildPage'), 'RsBuildPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-build');
  },
  titleKey: 'rd.nav.rd-build',
  code: 'rd-build',
  requiredPermissions: ['rd:build:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsTestRoute: RouteConfigV2 = {
  path: RD_PATHS.test,
  element: lazyWithRetry(() => import('@/components/rd/RsTestPage'), 'RsTestPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-test');
  },
  titleKey: 'rd.nav.rd-test',
  code: 'rd-test',
  requiredPermissions: ['rd:test:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsBugRoute: RouteConfigV2 = {
  path: RD_PATHS.bug,
  element: lazyWithRetry(() => import('@/components/rd/RsBugPage'), 'RsBugPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-bug');
  },
  titleKey: 'rd.nav.rd-bug',
  code: 'rd-bug',
  requiredPermissions: ['rd:bug:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsReviewRoute: RouteConfigV2 = {
  path: RD_PATHS.review,
  element: lazyWithRetry(() => import('@/components/rd/RsReviewPage'), 'RsReviewPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-review');
  },
  titleKey: 'rd.nav.rd-review',
  code: 'rd-review',
  requiredPermissions: ['rd:review:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsDeployRoute: RouteConfigV2 = {
  path: RD_PATHS.deploy,
  element: lazyWithRetry(() => import('@/components/rd/RsDeployPage'), 'RsDeployPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-deploy');
  },
  titleKey: 'rd.nav.rd-deploy',
  code: 'rd-deploy',
  requiredPermissions: ['rd:deploy:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsReleaseRoute: RouteConfigV2 = {
  path: RD_PATHS.release,
  element: lazyWithRetry(() => import('@/components/rd/RsReleasePage'), 'RsReleasePage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-release');
  },
  titleKey: 'rd.nav.rd-release',
  code: 'rd-release',
  requiredPermissions: ['rd:release:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsMilestoneRoute: RouteConfigV2 = {
  path: RD_PATHS.milestone,
  element: lazyWithRetry(() => import('@/components/rd/RsMilestonePage'), 'RsMilestonePage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-milestone');
  },
  titleKey: 'rd.nav.rd-milestone',
  code: 'rd-milestone',
  requiredPermissions: ['rd:milestone:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'process',
};

const rsDocRoute: RouteConfigV2 = {
  path: RD_PATHS.doc,
  element: lazyWithRetry(() => import('@/components/rd/RsDocPage'), 'RsDocPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-doc');
  },
  titleKey: 'rd.nav.rd-doc',
  code: 'rd-doc',
  requiredPermissions: ['rd:doc:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const rsReportRoute: RouteConfigV2 = {
  path: RD_PATHS.report,
  element: lazyWithRetry(() => import('@/components/rd/RsReportPage'), 'RsReportPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-report');
  },
  titleKey: 'rd.nav.rd-report',
  code: 'rd-report',
  requiredPermissions: ['rd:report:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'stats',
  group: 'analytics',
};

const rsSettingsRoute: RouteConfigV2 = {
  path: RD_PATHS.settings,
  element: lazyWithRetry(() => import('@/components/rd/RsSettingsPage'), 'RsSettingsPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-settings');
  },
  titleKey: 'rd.nav.rd-settings',
  code: 'rd-settings',
  requiredPermissions: ['rd:settings:read', 'rd:dashboard:read'],
  action: 'read',
  template: 'settings',
  group: 'setting',
};

const rsAiAnalysisRoute: RouteConfigV2 = {
  path: RD_PATHS.aiAnalysis,
  element: lazyWithRetry(() => import('@/components/rd/RDAiAnalysisPage'), 'RDAiAnalysisPage'),
  module: 'rd',
  get title() {
    return i18n.t('rd.nav.rd-ai-analysis');
  },
  titleKey: 'rd.nav.rd-ai-analysis',
  code: 'rd-ai-analysis',
  requiredPermissions: ['rd:read', 'rd:write'],
  action: 'write',
  template: 'list',
  group: 'analytics',
};

// ---- 路由配置（供路由系统使用） ----
export const rdModuleConfig: RouteModuleConfig = {
  code: 'rd',
  get name() {
    return i18n.t('shared.config.rd_name');
  },
  nameKey: 'shared.config.rd_name',
  icon: 'FlaskConical',
  path: RD_PATHS.root,
  source: 'plugin',
  suite: 'project',
  status: 'online',
  order: 18,
  get description() {
    return i18n.t('rd.nav.module_name_desc');
  },
  permission: 'rd:dashboard:read',
  routes: [
    dashboardRoute,
    rsOverviewRoute,
    rsProjectListRoute,
    rsProjectCreateRoute,
    rsProjectDetailRoute,
    rsExperimentListRoute,
    rsExperimentCreateRoute,
    rsExperimentDetailRoute,
    rsFormulaListRoute,
    rsFormulaCreateRoute,
    rsFormulaDetailRoute,
    rsMaterialListRoute,
    rsPatentListRoute,
    rsResearchCostListRoute,
    rsChangeRequestListRoute,
    rsMaterialTestListRoute,
    rsCodeRoute,
    rsBuildRoute,
    rsTestRoute,
    rsBugRoute,
    rsReviewRoute,
    rsDeployRoute,
    rsReleaseRoute,
    rsMilestoneRoute,
    rsDocRoute,
    rsReportRoute,
    rsSettingsRoute,
    rsAiAnalysisRoute,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const rdNavConfig: ModuleNavConfig = {
  code: 'rd',
  get name() {
    return i18n.t('rd.nav.module_name');
  },
  nameKey: 'rd.nav.module_name',
  icon: 'FlaskConical',
  path: RD_PATHS.root,
  permission: 'rd:dashboard:read',
  source: 'plugin',
  suite: 'project',
  status: 'online',
  order: 18,
  get description() {
    return i18n.t('rd.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'rd-dashboard',
      get label() {
        return i18n.t('rd.nav.rd-dashboard');
      },
      labelKey: 'rd.nav.rd-dashboard',
      icon: 'LayoutDashboard',
      path: RD_PATHS.dashboard,
      permission: 'rd:dashboard:read',
      order: 1,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-dashboard_desc');
      },
    },
    {
      code: 'rd-overview',
      get label() {
        return i18n.t('rd.nav.rd-overview');
      },
      labelKey: 'rd.nav.rd-overview',
      icon: 'Grid3X3',
      path: RD_PATHS.overview,
      permission: 'rd:overview:read',
      order: 2,
      group: 'overview',
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-overview_desc');
      },
    },
    {
      code: 'rd-project',
      get label() {
        return i18n.t('rd.nav.rd-project');
      },
      labelKey: 'rd.nav.rd-project',
      icon: 'FolderKanban',
      path: RD_PATHS.project,
      permission: 'rd:project:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-project_desc');
      },
    },
    {
      code: 'rd-experiment',
      get label() {
        return i18n.t('rd.nav.rd-experiment');
      },
      labelKey: 'rd.nav.rd-experiment',
      icon: 'FlaskRound',
      path: RD_PATHS.experiment,
      permission: 'rd:experiment:read',
      order: 4,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-experiment_desc');
      },
    },
    {
      code: 'rd-formula',
      get label() {
        return i18n.t('rd.nav.rd-formula');
      },
      labelKey: 'rd.nav.rd-formula',
      icon: 'Beaker',
      path: RD_PATHS.formula,
      permission: 'rd:formula:read',
      order: 7,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-formula_desc');
      },
    },
    {
      code: 'rd-material',
      get label() {
        return i18n.t('rd.nav.rd-material');
      },
      labelKey: 'rd.nav.rd-material',
      icon: 'Layers',
      path: RD_PATHS.material,
      permission: 'rd:material:read',
      order: 10,
      group: 'master',
      showInTabs: true,
      // P3 批4：物料主数据域唯一归属 pdm（master_data.materials 主表待切流）。
      // rd-material 页面实为调用 erp /materials（erp.materials 冗余主数据源），
      // 与 pdm 物料主数据同语义重复，侧边栏隐藏（路由/权限/页签保留）；
      // RD 研发物料测试（rs.material_tests）走 rd-test 菜单。
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-material_desc');
      },
    },
    {
      code: 'rd-patent',
      get label() {
        return i18n.t('rd.nav.rd-patent');
      },
      labelKey: 'rd.nav.rd-patent',
      icon: 'BadgeCheck',
      path: RD_PATHS.patent,
      permission: 'rd:patent:read',
      order: 9,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-patent_desc');
      },
    },
    {
      code: 'rd-research-cost',
      get label() {
        return i18n.t('rd.nav.rd-research-cost');
      },
      labelKey: 'rd.nav.rd-research-cost',
      icon: 'Receipt',
      path: RD_PATHS.researchCost,
      permission: 'rd:research_cost:read',
      order: 10,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-research-cost_desc');
      },
    },
    {
      code: 'rd-change-request',
      get label() {
        return i18n.t('rd.nav.rd-change-request');
      },
      labelKey: 'rd.nav.rd-change-request',
      icon: 'GitPullRequest',
      path: RD_PATHS.changeRequest,
      permission: 'rd:change:read',
      order: 12,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-change-request_desc');
      },
    },
    {
      code: 'rd-material-test',
      get label() {
        return i18n.t('rd.nav.rd-material-test');
      },
      labelKey: 'rd.nav.rd-material-test',
      icon: 'FlaskConical',
      path: RD_PATHS.materialTest,
      permission: 'rd:material:read',
      order: 13,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-material-test_desc');
      },
    },
    {
      code: 'rd-code',
      get label() {
        return i18n.t('rd.nav.rd-code');
      },
      labelKey: 'rd.nav.rd-code',
      icon: 'Code2',
      path: RD_PATHS.code,
      permission: 'rd:code:read',
      order: 11,
      group: 'business',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-code_desc');
      },
    },
    {
      code: 'rd-build',
      get label() {
        return i18n.t('rd.nav.rd-build');
      },
      labelKey: 'rd.nav.rd-build',
      icon: 'Hammer',
      path: RD_PATHS.build,
      permission: 'rd:build:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-build_desc');
      },
    },
    {
      code: 'rd-test',
      get label() {
        return i18n.t('rd.nav.rd-test');
      },
      labelKey: 'rd.nav.rd-test',
      icon: 'Bug',
      path: RD_PATHS.test,
      permission: 'rd:test:read',
      order: 2,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-test_desc');
      },
    },
    {
      code: 'rd-bug',
      get label() {
        return i18n.t('rd.nav.rd-bug');
      },
      labelKey: 'rd.nav.rd-bug',
      icon: 'AlertTriangle',
      path: RD_PATHS.bug,
      permission: 'rd:bug:read',
      order: 3,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('rd.nav.rd-bug_desc');
      },
    },
    {
      code: 'rd-review',
      get label() {
        return i18n.t('rd.nav.rd-review');
      },
      labelKey: 'rd.nav.rd-review',
      icon: 'GitBranch',
      path: RD_PATHS.review,
      permission: 'rd:review:read',
      order: 4,
      group: 'process',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-review_desc');
      },
    },
    {
      code: 'rd-deploy',
      get label() {
        return i18n.t('rd.nav.rd-deploy');
      },
      labelKey: 'rd.nav.rd-deploy',
      icon: 'CloudUpload',
      path: RD_PATHS.deploy,
      permission: 'rd:deploy:read',
      order: 5,
      group: 'process',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-deploy_desc');
      },
    },
    {
      code: 'rd-release',
      get label() {
        return i18n.t('rd.nav.rd-release');
      },
      labelKey: 'rd.nav.rd-release',
      icon: 'Rocket',
      path: RD_PATHS.release,
      permission: 'rd:release:read',
      order: 6,
      group: 'process',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-release_desc');
      },
    },
    {
      code: 'rd-milestone',
      get label() {
        return i18n.t('rd.nav.rd-milestone');
      },
      labelKey: 'rd.nav.rd-milestone',
      icon: 'Flag',
      path: RD_PATHS.milestone,
      permission: 'rd:milestone:read',
      order: 7,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-milestone_desc');
      },
    },
    {
      code: 'rd-doc',
      get label() {
        return i18n.t('rd.nav.rd-doc');
      },
      labelKey: 'rd.nav.rd-doc',
      icon: 'FileText',
      path: RD_PATHS.doc,
      permission: 'rd:doc:read',
      order: 12,
      group: 'business',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-doc_desc');
      },
    },
    {
      code: 'rd-report',
      get label() {
        return i18n.t('rd.nav.rd-report');
      },
      labelKey: 'rd.nav.rd-report',
      icon: 'BarChart3',
      path: RD_PATHS.report,
      permission: 'rd:report:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-report_desc');
      },
    },
    {
      code: 'rd-settings',
      get label() {
        return i18n.t('rd.nav.rd-settings');
      },
      labelKey: 'rd.nav.rd-settings',
      icon: 'Settings',
      path: RD_PATHS.settings,
      permission: 'rd:settings:read',
      order: 1,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('rd.nav.rd-settings_desc');
      },
    },
    {
      code: 'rd-ai-analysis',
      get label() {
        return i18n.t('rd.nav.rd-ai-analysis');
      },
      labelKey: 'rd.nav.rd-ai-analysis',
      icon: 'Brain',
      path: RD_PATHS.aiAnalysis,
      permission: 'rd:write',
      order: 2,
      group: 'analytics',
      get description() {
        return i18n.t('rd.nav.rd-ai-analysis_desc');
      },
    },
  ],
};
