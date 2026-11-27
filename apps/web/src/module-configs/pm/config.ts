import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

interface PmDashboardPageProps {}
interface PmProjectListPageProps {
  page?: number;
  pageSize?: number;
  status?: string;
}
interface PmProjectDetailPageProps {
  id?: string;
  projectId?: string;
  tab?: string;
}
interface PmProjectCreatePageProps {}
interface TaskBoardProps {
  projectId?: string;
  sprintId?: string;
  filters?: Record<string, unknown>;
}
interface PmContractListPageProps {}
interface PmContractDetailPageProps {
  id?: string;
}
interface PmContractCreatePageProps {}
interface ProjectTimelinePageProps {
  projectId?: string;
}

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 PM_PATHS.xxx，而非硬编码字符串
export const PM_PATHS = {
  root: '/pm',
  dashboard: '/pm/dashboard',
  projects: '/pm/projects',
  projectCreate: '/pm/projects/create',
  projectDetail: '/pm/projects/:id',
  projectEdit: '/pm/projects/:id/edit',
  contracts: '/pm/contracts',
  contractCreate: '/pm/contracts/create',
  contractDetail: '/pm/contracts/:id',
  resources: '/pm/resources',
  templates: '/pm/templates',
  reports: '/pm/reports',
  taskKanban: '/pm/task-kanban',
  projectWizard: '/pm/project-wizard',
  timeline: '/pm/timeline',
  projectList: '/pm/project-list',
  projectTypeConfig: '/pm/project-type-config',
} as const;

// ---- 路由配置（供路由系统使用） ----
// P34-4: PM 默认所有路由为 basic 层级；advanced 模块（project_approval/service_integration/...）
// 在前端未提供独立页面，故不在此配置。
const pmDashboardRoute: RouteConfigV2<PmDashboardPageProps> = {
  path: PM_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/pm/DashboardPage'), 'DashboardPage'),
  module: 'pm',
  code: 'pm-dashboard',
  get title() {
    return i18n.t('pm.nav.pm-dashboard');
  },
  titleKey: 'pm.nav.pm-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const pmProjectListRoute: RouteConfigV2<PmProjectListPageProps> = {
  path: PM_PATHS.projects,
  element: lazyWithRetry(() => import('@/components/pm/PmProjectListPage'), 'PmProjectListPage'),
  module: 'pm',
  code: 'pm-projects',
  get title() {
    return i18n.t('pm.nav.pm-projects');
  },
  titleKey: 'pm.nav.pm-projects',
  template: 'list',
  group: 'business',
  requiredPermissions: ['pm:project:read', 'pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const pmProjectDetailRoute: RouteConfigV2<PmProjectDetailPageProps> = {
  path: PM_PATHS.projectDetail,
  element: lazyWithRetry(
    () => import('@/components/pm/PmProjectDetailPage'),
    'PmProjectDetailPage'
  ),
  module: 'pm',
  code: 'pm-project-detail',
  get title() {
    return i18n.t('pm.nav.pm-project-detail');
  },
  titleKey: 'pm.nav.pm-project-detail',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['pm:project:read', 'pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const taskKanbanRoute: RouteConfigV2<TaskBoardProps> = {
  path: PM_PATHS.taskKanban,
  element: lazyWithRetry(
    () => import('@/components/pm/ProjectTaskKanbanPage'),
    'ProjectTaskKanbanPage'
  ),
  module: 'pm',
  code: 'pm-task-kanban',
  get title() {
    return i18n.t('pm.nav.pm-task-kanban');
  },
  titleKey: 'pm.nav.pm-task-kanban',
  template: 'kanban',
  group: 'business',
  requiredPermissions: ['pm:task:read', 'pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const pmContractListRoute: RouteConfigV2<PmContractListPageProps> = {
  path: PM_PATHS.contracts,
  element: lazyWithRetry(() => import('@/components/pm/PmContractListPage'), 'PmContractListPage'),
  module: 'pm',
  code: 'pm-contracts',
  get title() {
    return i18n.t('pm.nav.pm-contracts');
  },
  titleKey: 'pm.nav.pm-contracts',
  template: 'list',
  group: 'business',
  requiredPermissions: ['pm:contract:read', 'pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const pmContractDetailRoute: RouteConfigV2<PmContractDetailPageProps> = {
  path: PM_PATHS.contractDetail,
  element: lazyWithRetry(
    () => import('@/components/pm/PmContractDetailPage'),
    'PmContractDetailPage'
  ),
  module: 'pm',
  code: 'pm-contract-detail',
  get title() {
    return i18n.t('pm.nav.pm-contract-detail');
  },
  titleKey: 'pm.nav.pm-contract-detail',
  template: 'detail',
  group: 'business',
  requiredPermissions: ['pm:contract:read', 'pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const projectTimelineRoute: RouteConfigV2<ProjectTimelinePageProps> = {
  path: PM_PATHS.timeline,
  element: lazyWithRetry(
    () => import('@/components/pm/ProjectTimelinePage'),
    'ProjectTimelinePage'
  ),
  module: 'pm',
  code: 'pm-timeline',
  get title() {
    return i18n.t('pm.nav.pm-timeline');
  },
  titleKey: 'pm.nav.pm-timeline',
  template: 'timeline',
  group: 'analytics',
  requiredPermissions: ['pm:dashboard:read'],
  action: 'read',
  tier: 'basic',
};

const pmRoutes: RouteConfigV2[] = [
  pmDashboardRoute,
  pmProjectListRoute,
  {
    path: PM_PATHS.projectCreate,
    element: lazyWithRetry(
      () => import('@/components/pm/PmProjectCreatePage'),
      'PmProjectCreatePage'
    ),
    module: 'pm',
    code: 'pm-project-create',
    get title() {
      return i18n.t('pm.nav.pm-project-create');
    },
    titleKey: 'pm.nav.pm-project-create',
    template: 'form',
    group: 'business',
    requiredPermissions: ['pm:project:create'],
    action: 'write',
    tier: 'basic',
  } as RouteConfigV2<PmProjectCreatePageProps>,
  pmProjectDetailRoute,
  {
    path: PM_PATHS.projectEdit,
    element: lazyWithRetry(() => import('@/components/pm/PmProjectEditPage'), 'PmProjectEditPage'),
    module: 'pm',
    code: 'pm-project-edit',
    get title() {
      return i18n.t('pm.nav.pm-project-detail');
    },
    titleKey: 'pm.nav.pm-project-detail',
    template: 'form',
    group: 'business',
    requiredPermissions: ['pm:project:read', 'pm:project:create'],
    action: 'write',
    tier: 'basic',
  } as RouteConfigV2<Record<string, never>>,
  pmContractListRoute,
  {
    path: PM_PATHS.contractCreate,
    element: lazyWithRetry(
      () => import('@/components/pm/PmContractCreatePage'),
      'PmContractCreatePage'
    ),
    module: 'pm',
    code: 'pm-contract-create',
    get title() {
      return i18n.t('pm.nav.pm-contract-create');
    },
    titleKey: 'pm.nav.pm-contract-create',
    template: 'form',
    group: 'business',
    requiredPermissions: ['pm:contract:create'],
    action: 'write',
    tier: 'basic',
  } as RouteConfigV2<PmContractCreatePageProps>,
  pmContractDetailRoute,
  {
    path: PM_PATHS.resources,
    element: lazyWithRetry(() => import('@/components/pm/PmResourcePage'), 'PmResourcePage'),
    module: 'pm',
    code: 'pm-resources',
    get title() {
      return i18n.t('pm.nav.pm-resources');
    },
    titleKey: 'pm.nav.pm-resources',
    template: 'list',
    group: 'process',
    requiredPermissions: ['pm:resource:read', 'pm:dashboard:read'],
    action: 'read',
    tier: 'basic',
  },
  {
    path: PM_PATHS.templates,
    element: lazyWithRetry(() => import('@/components/pm/PmTemplatePage'), 'PmTemplatePage'),
    module: 'pm',
    code: 'pm-templates',
    get title() {
      return i18n.t('pm.nav.pm-templates');
    },
    titleKey: 'pm.nav.pm-templates',
    template: 'list',
    group: 'process',
    requiredPermissions: ['pm:template:read', 'pm:dashboard:read'],
    action: 'read',
    tier: 'basic',
  },
  {
    path: PM_PATHS.reports,
    element: lazyWithRetry(() => import('@/components/pm/PmReportPage'), 'PmReportPage'),
    module: 'pm',
    code: 'pm-reports',
    get title() {
      return i18n.t('pm.nav.pm-reports');
    },
    titleKey: 'pm.nav.pm-reports',
    template: 'stats',
    group: 'analytics',
    requiredPermissions: ['pm:report:read', 'pm:dashboard:read'],
    action: 'read',
    tier: 'basic',
  },
  taskKanbanRoute,
  {
    path: PM_PATHS.projectWizard,
    element: lazyWithRetry(
      () => import('@/components/pm/ProjectCreateWizardPage'),
      'ProjectCreateWizardPage'
    ),
    module: 'pm',
    code: 'pm-project-wizard',
    get title() {
      return i18n.t('pm.nav.pm-project-wizard');
    },
    titleKey: 'pm.nav.pm-project-wizard',
    template: 'wizard',
    group: 'business',
    requiredPermissions: ['pm:project:create'],
    action: 'write',
    tier: 'basic',
  },
  projectTimelineRoute,
  {
    path: PM_PATHS.projectList,
    element: lazyWithRetry(
      () => import('@/components/pm/ProjectMasterDetailPage'),
      'ProjectMasterDetailPage'
    ),
    module: 'pm',
    code: 'pm-project-list',
    get title() {
      return i18n.t('pm.nav.pm-project-list');
    },
    titleKey: 'pm.nav.pm-project-list',
    template: 'master-detail',
    group: 'business',
    requiredPermissions: ['pm:project:read', 'pm:dashboard:read'],
    action: 'read',
    tier: 'basic',
  },
  {
    path: PM_PATHS.projectTypeConfig,
    element: lazyWithRetry(
      () => import('@/components/pm/PmProjectTypeConfigPage'),
      'PmProjectTypeConfigPage'
    ),
    module: 'pm',
    code: 'pm-project-type-config',
    get title() {
      return i18n.t('pm.project_type_config.title');
    },
    titleKey: 'pm.project_type_config.title',
    template: 'list',
    group: 'business',
    requiredPermissions: ['pm:read'],
    action: 'read',
    tier: 'basic',
  },
];

export const pmModuleConfig: RouteModuleConfig = {
  code: 'pm',
  get name() {
    return i18n.t('shared.config.pm_name');
  },
  nameKey: 'shared.config.pm_name',
  icon: 'FolderKanban',
  path: PM_PATHS.root,
  source: 'core',
  suite: 'project',
  status: 'online',
  order: 13,
  get description() {
    return i18n.t('pm.nav.module_name_desc');
  },
  permission: 'pm:dashboard:read',
  tier: 'basic',
  routes: pmRoutes,
};

// ---- 导航配置（供导航注册表使用） ----
export const pmNavConfig: ModuleNavConfig = {
  code: 'pm',
  get name() {
    return i18n.t('pm.nav.module_name');
  },
  nameKey: 'pm.nav.module_name',
  icon: 'FolderKanban',
  path: PM_PATHS.root,
  permission: 'pm:dashboard:read',
  source: 'core',
  suite: 'project',
  status: 'online',
  order: 13,
  get description() {
    return i18n.t('pm.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'pm-dashboard',
      get label() {
        return i18n.t('pm.nav.pm-dashboard');
      },
      labelKey: 'pm.nav.pm-dashboard',
      icon: 'LayoutDashboard',
      path: PM_PATHS.dashboard,
      permission: 'pm:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('pm.nav.pm-dashboard_desc');
      },
    },
    {
      code: 'pm-projects',
      get label() {
        return i18n.t('pm.nav.pm-projects');
      },
      labelKey: 'pm.nav.pm-projects',
      icon: 'FolderKanban',
      path: PM_PATHS.projects,
      permission: 'pm:project:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('pm.nav.pm-projects_desc');
      },
    },
    {
      code: 'pm-project-list',
      get label() {
        return i18n.t('pm.nav.pm-project-list');
      },
      labelKey: 'pm.nav.pm-project-list',
      icon: 'ListTree',
      path: PM_PATHS.projectList,
      permission: 'pm:project:read',
      order: 2,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('pm.nav.pm-project-list_desc');
      },
    },
    {
      code: 'pm-task-kanban',
      get label() {
        return i18n.t('pm.nav.pm-task-kanban');
      },
      labelKey: 'pm.nav.pm-task-kanban',
      icon: 'SquareKanban',
      path: PM_PATHS.taskKanban,
      permission: 'pm:task:read',
      order: 3,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('pm.nav.pm-task-kanban_desc');
      },
    },
    {
      code: 'pm-project-wizard',
      get label() {
        return i18n.t('pm.nav.pm-project-wizard');
      },
      labelKey: 'pm.nav.pm-project-wizard',
      icon: 'Wand2',
      path: PM_PATHS.projectWizard,
      permission: 'pm:project:create',
      order: 4,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('pm.nav.pm-project-wizard_desc');
      },
    },
    {
      code: 'pm-contracts',
      get label() {
        return i18n.t('pm.nav.pm-contracts');
      },
      labelKey: 'pm.nav.pm-contracts',
      icon: 'FileText',
      path: PM_PATHS.contracts,
      permission: 'pm:contract:read',
      order: 5,
      group: 'business',
      get description() {
        return i18n.t('pm.nav.pm-contracts_desc');
      },
    },
    {
      code: 'pm-resources',
      get label() {
        return i18n.t('pm.nav.pm-resources');
      },
      labelKey: 'pm.nav.pm-resources',
      icon: 'Users',
      path: PM_PATHS.resources,
      permission: 'pm:resource:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('pm.nav.pm-resources_desc');
      },
    },
    {
      code: 'pm-templates',
      get label() {
        return i18n.t('pm.nav.pm-templates');
      },
      labelKey: 'pm.nav.pm-templates',
      icon: 'LayoutTemplate',
      path: PM_PATHS.templates,
      permission: 'pm:template:read',
      order: 2,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('pm.nav.pm-templates_desc');
      },
    },
    {
      code: 'pm-project-type-config',
      get label() {
        return i18n.t('pm.project_type_config.title');
      },
      labelKey: 'pm.project_type_config.title',
      icon: 'ClipboardList',
      path: PM_PATHS.projectTypeConfig,
      permission: 'pm:read',
      order: 3,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('pm.project_type_config.desc');
      },
    },
    {
      code: 'pm-reports',
      get label() {
        return i18n.t('pm.nav.pm-reports');
      },
      labelKey: 'pm.nav.pm-reports',
      icon: 'BarChart3',
      path: PM_PATHS.reports,
      permission: 'pm:report:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('pm.nav.pm-reports_desc');
      },
    },
    {
      code: 'pm-timeline',
      get label() {
        return i18n.t('pm.nav.pm-timeline');
      },
      labelKey: 'pm.nav.pm-timeline',
      icon: 'Clock',
      path: PM_PATHS.timeline,
      permission: 'pm:dashboard:read',
      order: 2,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('pm.nav.pm-timeline_desc');
      },
    },
  ],
};
