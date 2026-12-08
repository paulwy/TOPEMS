import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 HRM_PATHS.xxx，而非硬编码字符串
export const HRM_PATHS = {
  root: '/hrm',
  setup: '/hrm/setup',
  dashboard: '/hrm/dashboard',
  employees: '/hrm/employees',
  employeeCreate: '/hrm/employees/create',
  employeeDetail: '/hrm/employees/:id',
  employeeEdit: '/hrm/employees/:id/edit',
  departments: '/hrm/departments',
  organization: '/hrm/organization',
  positions: '/hrm/positions',
  contracts: '/hrm/contracts',
  contractDetail: '/hrm/contracts/:id',
  company: '/hrm/company',
  attendance: '/hrm/attendance',
  leave: '/hrm/leave',
  payroll: '/hrm/payroll',
  payrollDetails: '/hrm/payroll-details',
  salaryAdjustment: '/hrm/salary-adjustment',
  recruitment: '/hrm/recruitment',
  training: '/hrm/training',
  performance: '/hrm/performance',
  reports: '/hrm/reports',
  overview: '/hrm/overview',
  settingAttendanceRule: '/hrm/setting/attendance-rule',
  settingPayrollTemplate: '/hrm/setting/payroll-template',
  settingRecruitmentFlow: '/hrm/setting/recruitment-flow',
  settingTrainingPlan: '/hrm/setting/training-plan',
} as const;

// ---- 路由配置（供路由系统使用） ----
export const hrmModuleConfig: RouteModuleConfig = {
  code: 'hrm',
  get name() {
    return i18n.t('shared.config.hrm_name');
  },
  nameKey: 'shared.config.hrm_name',
  icon: 'Users',
  path: HRM_PATHS.root,
  source: 'core',
  suite: 'hr',
  status: 'online',
  order: 5,
  get description() {
    return i18n.t('hrm.nav.module_name_desc');
  },
  permission: 'hrm:module:read',
  routes: [
    {
      path: HRM_PATHS.setup,
      element: lazyWithRetry(
        () => import('@/components/hrm/setup/HrmSetupWizardPage'),
        'HrmSetupWizardPage'
      ),
      module: 'hrm',
      code: 'hrm-setup',
      get title() {
        return i18n.t('hrm.nav.hrm-setup');
      },
      titleKey: 'hrm.nav.hrm-setup',
      template: 'wizard',
      group: 'setting',
      // 初始化向导是建号前的引导流程：不挂业务权限码/模块门，仅要求已登录，
      // 避免新库尚无 hrm 权限时页面被 ModuleGate 拦截不可达
      requiredPermissions: [],
    } as RouteConfigV2,
    {
      path: HRM_PATHS.dashboard,
      element: lazyWithRetry(() => import('@/components/hrm/DashboardPage'), 'HrmDashboardPage'),
      module: 'hrm',
      code: 'hrm-dashboard',
      get title() {
        return i18n.t('hrm.nav.hrm-dashboard');
      },
      titleKey: 'hrm.nav.hrm-dashboard',
      template: 'dashboard',
      group: 'overview',
      requiredPermissions: ['hrm:dashboard:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.employees,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmEmployeeRedesignPage'),
        'HrmEmployeeRedesignPage'
      ),
      module: 'hrm',
      code: 'hrm-employees',
      get title() {
        return i18n.t('hrm.nav.hrm-employees');
      },
      titleKey: 'hrm.nav.hrm-employees',
      template: 'list',
      group: 'master',
      requiredPermissions: ['hrm:employee:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.employeeCreate,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmEmployeeCreatePage'),
        'HrmEmployeeCreatePage'
      ),
      module: 'hrm',
      code: 'hrm-employee-create',
      get title() {
        return i18n.t('hrm.nav.hrm-employee-create');
      },
      titleKey: 'hrm.nav.hrm-employee-create',
      template: 'form',
      group: 'master',
      requiredPermissions: ['hrm:employee:create'],
      action: 'write',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.employeeDetail,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmEmployeeDetailPage'),
        'HrmEmployeeDetailPage'
      ),
      module: 'hrm',
      code: 'hrm-employee-detail',
      get title() {
        return i18n.t('hrm.nav.hrm-employee-detail');
      },
      titleKey: 'hrm.nav.hrm-employee-detail',
      template: 'detail',
      group: 'master',
      requiredPermissions: ['hrm:employee:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.employeeEdit,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmEmployeeEditPage'),
        'HrmEmployeeEditPage'
      ),
      module: 'hrm',
      code: 'hrm-employee-edit',
      get title() {
        return i18n.t('hrm.nav.hrm-employee-edit');
      },
      titleKey: 'hrm.nav.hrm-employee-edit',
      template: 'form',
      group: 'master',
      requiredPermissions: ['hrm:employee:update'],
      action: 'update',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.departments,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmDepartmentPage'),
        'HrmDepartmentPage'
      ),
      module: 'hrm',
      code: 'hrm-departments',
      get title() {
        return i18n.t('hrm.nav.hrm-departments');
      },
      titleKey: 'hrm.nav.hrm-departments',
      template: 'list',
      group: 'master',
      requiredPermissions: ['hrm:department:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.organization,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmOrganizationPage'),
        'HrmOrganizationPage'
      ),
      module: 'hrm',
      code: 'hrm-organization',
      get title() {
        return i18n.t('hrm.nav.hrm-organization');
      },
      titleKey: 'hrm.nav.hrm-organization',
      template: 'tree',
      group: 'master',
      requiredPermissions: ['hrm:organization:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.positions,
      element: lazyWithRetry(() => import('@/components/hrm/HrmPositionPage'), 'HrmPositionPage'),
      module: 'hrm',
      code: 'hrm-positions',
      get title() {
        return i18n.t('hrm.nav.hrm-positions');
      },
      titleKey: 'hrm.nav.hrm-positions',
      template: 'list',
      group: 'master',
      requiredPermissions: ['hrm:position:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.contracts,
      element: lazyWithRetry(() => import('@/components/hrm/HrmContractPage'), 'HrmContractPage'),
      module: 'hrm',
      code: 'hrm-contracts',
      get title() {
        return i18n.t('hrm.nav.hrm-contracts');
      },
      titleKey: 'hrm.nav.hrm-contracts',
      template: 'list',
      group: 'master',
      requiredPermissions: ['hrm:contract:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.contractDetail,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmContractDetailPage'),
        'HrmContractDetailPage'
      ),
      module: 'hrm',
      code: 'hrm-contract-detail',
      get title() {
        return i18n.t('hrm.nav.hrm-contract-detail');
      },
      titleKey: 'hrm.nav.hrm-contract-detail',
      template: 'detail',
      group: 'master',
      requiredPermissions: ['hrm:contract:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.company,
      element: lazyWithRetry(() => import('@/components/hrm/HrmCompanyPage'), 'HrmCompanyPage'),
      module: 'hrm',
      code: 'hrm-company',
      get title() {
        return i18n.t('hrm.nav.hrm-company');
      },
      titleKey: 'hrm.nav.hrm-company',
      template: 'detail',
      group: 'master',
      requiredPermissions: ['hrm:company:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.attendance,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmAttendanceRedesignPage'),
        'HrmAttendanceRedesignPage'
      ),
      module: 'hrm',
      code: 'hrm-attendance',
      get title() {
        return i18n.t('hrm.nav.hrm-attendance');
      },
      titleKey: 'hrm.nav.hrm-attendance',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:attendance:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.leave,
      element: lazyWithRetry(() => import('@/components/hrm/HrmLeavePage'), 'HrmLeavePage'),
      module: 'hrm',
      code: 'hrm-leave',
      get title() {
        return i18n.t('hrm.nav.hrm-leave');
      },
      titleKey: 'hrm.nav.hrm-leave',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:leave:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.payroll,
      element: lazyWithRetry(() => import('@/components/hrm/HrmPayrollPage'), 'HrmPayrollPage'),
      module: 'hrm',
      code: 'hrm-payroll',
      get title() {
        return i18n.t('hrm.nav.hrm-payroll');
      },
      titleKey: 'hrm.nav.hrm-payroll',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:payroll:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.payrollDetails,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmPayrollDetailPage'),
        'HrmPayrollDetailPage'
      ),
      module: 'hrm',
      code: 'hrm-payroll-details',
      get title() {
        return i18n.t('hrm.nav.hrm-payroll-details');
      },
      titleKey: 'hrm.nav.hrm-payroll-details',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:payroll:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.salaryAdjustment,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmSalaryAdjustmentPage'),
        'HrmSalaryAdjustmentPage'
      ),
      module: 'hrm',
      code: 'hrm-salary-adjustment',
      get title() {
        return i18n.t('hrm.nav.hrm-salary-adjustment');
      },
      titleKey: 'hrm.nav.hrm-salary-adjustment',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:salary_adjustment:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.recruitment,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmRecruitmentPage'),
        'HrmRecruitmentPage'
      ),
      module: 'hrm',
      code: 'hrm-recruitment',
      get title() {
        return i18n.t('hrm.nav.hrm-recruitment');
      },
      titleKey: 'hrm.nav.hrm-recruitment',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:recruitment:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.training,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmTrainingRedesignPage'),
        'HrmTrainingRedesignPage'
      ),
      module: 'hrm',
      code: 'hrm-training',
      get title() {
        return i18n.t('hrm.nav.hrm-training');
      },
      titleKey: 'hrm.nav.hrm-training',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:training:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.performance,
      element: lazyWithRetry(
        () => import('@/components/hrm/HrmPerformanceRedesignPage'),
        'HrmPerformanceRedesignPage'
      ),
      module: 'hrm',
      code: 'hrm-performance',
      get title() {
        return i18n.t('hrm.nav.hrm-performance');
      },
      titleKey: 'hrm.nav.hrm-performance',
      template: 'list',
      group: 'process',
      requiredPermissions: ['hrm:performance:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.reports,
      element: lazyWithRetry(() => import('@/components/hrm/HrmReportsPage'), 'HrmReportsPage'),
      module: 'hrm',
      code: 'hrm-reports',
      get title() {
        return i18n.t('hrm.nav.hrm-reports');
      },
      titleKey: 'hrm.nav.hrm-reports',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['hrm:report:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.overview,
      element: lazyWithRetry(() => import('@/components/hrm/HrmOverviewPage'), 'HrmOverviewPage'),
      module: 'hrm',
      code: 'hrm-overview',
      get title() {
        return i18n.t('hrm.nav.hrm-overview');
      },
      titleKey: 'hrm.nav.hrm-overview',
      template: 'dashboard',
      group: 'analytics',
      requiredPermissions: ['hrm:overview:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.settingAttendanceRule,
      element: lazyWithRetry(
        () => import('@/components/hrm/setting/AttendanceRulePage'),
        'AttendanceRulePage'
      ),
      module: 'hrm',
      code: 'hrm-attendance-rule',
      get title() {
        return i18n.t('hrm.nav.hrm-attendance-rule');
      },
      titleKey: 'hrm.nav.hrm-attendance-rule',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['hrm:attendance_rule:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.settingPayrollTemplate,
      element: lazyWithRetry(
        () => import('@/components/hrm/setting/PayrollTemplatePage'),
        'PayrollTemplatePage'
      ),
      module: 'hrm',
      code: 'hrm-payroll-template',
      get title() {
        return i18n.t('hrm.nav.hrm-payroll-template');
      },
      titleKey: 'hrm.nav.hrm-payroll-template',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['hrm:payroll_template:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.settingRecruitmentFlow,
      element: lazyWithRetry(
        () => import('@/components/hrm/setting/RecruitmentFlowPage'),
        'RecruitmentFlowPage'
      ),
      module: 'hrm',
      code: 'hrm-recruitment-flow',
      get title() {
        return i18n.t('hrm.nav.hrm-recruitment-flow');
      },
      titleKey: 'hrm.nav.hrm-recruitment-flow',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['hrm:recruitment_flow:read'],
      action: 'read',
    } as RouteConfigV2,
    {
      path: HRM_PATHS.settingTrainingPlan,
      element: lazyWithRetry(
        () => import('@/components/hrm/setting/TrainingPlanPage'),
        'TrainingPlanPage'
      ),
      module: 'hrm',
      code: 'hrm-training-plan',
      get title() {
        return i18n.t('hrm.nav.hrm-training-plan');
      },
      titleKey: 'hrm.nav.hrm-training-plan',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['hrm:training_plan:read'],
      action: 'read',
    } as RouteConfigV2,
  ] as RouteConfigV2[],
};

// ---- 导航配置（供导航注册表使用） ----
export const hrmNavConfig: ModuleNavConfig = {
  code: 'hrm',
  get name() {
    return i18n.t('hrm.nav.module_name');
  },
  nameKey: 'hrm.nav.module_name',
  icon: 'Users',
  path: HRM_PATHS.root,
  permission: 'hrm:module:read',
  source: 'core',
  suite: 'hr',
  status: 'online',
  order: 5,
  get description() {
    return i18n.t('hrm.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'hrm-dashboard',
      get label() {
        return i18n.t('hrm.nav.hrm-dashboard');
      },
      labelKey: 'hrm.nav.hrm-dashboard',
      icon: 'LayoutDashboard',
      path: HRM_PATHS.dashboard,
      permission: 'hrm:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('hrm.nav.hrm-dashboard_desc');
      },
    },
    {
      code: 'hrm-employees',
      get label() {
        return i18n.t('hrm.nav.hrm-employees');
      },
      labelKey: 'hrm.nav.hrm-employees',
      icon: 'User',
      path: HRM_PATHS.employees,
      permission: 'hrm:employee:read',
      order: 1,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('hrm.nav.hrm-employees_desc');
      },
    },
    {
      code: 'hrm-departments',
      get label() {
        return i18n.t('hrm.nav.hrm-departments');
      },
      labelKey: 'hrm.nav.hrm-departments',
      icon: 'Network',
      path: HRM_PATHS.departments,
      permission: 'hrm:department:read',
      order: 2,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('hrm.nav.hrm-departments_desc');
      },
    },
    {
      code: 'hrm-organization',
      get label() {
        return i18n.t('hrm.nav.hrm-organization');
      },
      labelKey: 'hrm.nav.hrm-organization',
      icon: 'Building2',
      path: HRM_PATHS.organization,
      permission: 'hrm:organization:read',
      order: 3,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-organization_desc');
      },
    },
    {
      code: 'hrm-positions',
      get label() {
        return i18n.t('hrm.nav.hrm-positions');
      },
      labelKey: 'hrm.nav.hrm-positions',
      icon: 'Briefcase',
      path: HRM_PATHS.positions,
      permission: 'hrm:position:read',
      order: 4,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-positions_desc');
      },
    },
    {
      code: 'hrm-contracts',
      get label() {
        return i18n.t('hrm.nav.hrm-contracts');
      },
      labelKey: 'hrm.nav.hrm-contracts',
      icon: 'FileText',
      path: HRM_PATHS.contracts,
      permission: 'hrm:contract:read',
      order: 5,
      group: 'master',
      get description() {
        return i18n.t('hrm.nav.hrm-contracts_desc');
      },
    },
    {
      code: 'hrm-company',
      get label() {
        return i18n.t('hrm.nav.hrm-company');
      },
      labelKey: 'hrm.nav.hrm-company',
      icon: 'Building',
      path: HRM_PATHS.company,
      permission: 'hrm:company:read',
      order: 6,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-company_desc');
      },
    },
    {
      code: 'hrm-attendance',
      get label() {
        return i18n.t('hrm.nav.hrm-attendance');
      },
      labelKey: 'hrm.nav.hrm-attendance',
      icon: 'Clock',
      path: HRM_PATHS.attendance,
      permission: 'hrm:attendance:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('hrm.nav.hrm-attendance_desc');
      },
    },
    {
      code: 'hrm-leave',
      get label() {
        return i18n.t('hrm.nav.hrm-leave');
      },
      labelKey: 'hrm.nav.hrm-leave',
      icon: 'Calendar',
      path: HRM_PATHS.leave,
      permission: 'hrm:leave:read',
      order: 2,
      group: 'process',
      get description() {
        return i18n.t('hrm.nav.hrm-leave_desc');
      },
    },
    {
      code: 'hrm-payroll',
      get label() {
        return i18n.t('hrm.nav.hrm-payroll');
      },
      labelKey: 'hrm.nav.hrm-payroll',
      icon: 'Wallet',
      path: HRM_PATHS.payroll,
      permission: 'hrm:payroll:read',
      order: 3,
      group: 'process',
      get description() {
        return i18n.t('hrm.nav.hrm-payroll_desc');
      },
    },
    {
      code: 'hrm-payroll-details',
      get label() {
        return i18n.t('hrm.nav.hrm-payroll-details');
      },
      labelKey: 'hrm.nav.hrm-payroll-details',
      icon: 'ListTree',
      path: HRM_PATHS.payrollDetails,
      permission: 'hrm:payroll:read',
      order: 5,
      group: 'process',
      get description() {
        return i18n.t('hrm.nav.hrm-payroll-details_desc');
      },
    },
    {
      code: 'hrm-salary-adjustment',
      get label() {
        return i18n.t('hrm.nav.hrm-salary-adjustment');
      },
      labelKey: 'hrm.nav.hrm-salary-adjustment',
      icon: 'TrendingUp',
      path: HRM_PATHS.salaryAdjustment,
      permission: 'hrm:salary_adjustment:read',
      order: 4,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-salary-adjustment_desc');
      },
    },
    {
      code: 'hrm-recruitment',
      get label() {
        return i18n.t('hrm.nav.hrm-recruitment');
      },
      labelKey: 'hrm.nav.hrm-recruitment',
      icon: 'UserPlus',
      path: HRM_PATHS.recruitment,
      permission: 'hrm:recruitment:read',
      order: 5,
      group: 'process',
      get description() {
        return i18n.t('hrm.nav.hrm-recruitment_desc');
      },
    },
    {
      code: 'hrm-training',
      get label() {
        return i18n.t('hrm.nav.hrm-training');
      },
      labelKey: 'hrm.nav.hrm-training',
      icon: 'GraduationCap',
      path: HRM_PATHS.training,
      permission: 'hrm:training:read',
      order: 6,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-training_desc');
      },
    },
    {
      code: 'hrm-performance',
      get label() {
        return i18n.t('hrm.nav.hrm-performance');
      },
      labelKey: 'hrm.nav.hrm-performance',
      icon: 'Trophy',
      path: HRM_PATHS.performance,
      permission: 'hrm:performance:read',
      order: 7,
      group: 'process',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-performance_desc');
      },
    },
    {
      code: 'hrm-reports',
      get label() {
        return i18n.t('hrm.nav.hrm-reports');
      },
      labelKey: 'hrm.nav.hrm-reports',
      icon: 'BarChart3',
      path: HRM_PATHS.reports,
      permission: 'hrm:report:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-reports_desc');
      },
    },
    {
      code: 'hrm-overview',
      get label() {
        return i18n.t('hrm.nav.hrm-overview');
      },
      labelKey: 'hrm.nav.hrm-overview',
      icon: 'PieChart',
      path: HRM_PATHS.overview,
      permission: 'hrm:overview:read',
      order: 2,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-overview_desc');
      },
    },
    {
      code: 'hrm-setup',
      get label() {
        return i18n.t('hrm.nav.hrm-setup');
      },
      labelKey: 'hrm.nav.hrm-setup',
      icon: 'Settings',
      path: HRM_PATHS.setup,
      order: 0,
      group: 'setting',
      showInTabs: false,
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-setup_desc');
      },
    },
    {
      code: 'hrm-attendance-rule',
      get label() {
        return i18n.t('hrm.nav.hrm-attendance-rule');
      },
      labelKey: 'hrm.nav.hrm-attendance-rule',
      icon: 'Clock',
      path: HRM_PATHS.settingAttendanceRule,
      permission: 'hrm:attendance_rule:read',
      order: 1,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-attendance-rule_desc');
      },
    },
    {
      code: 'hrm-payroll-template',
      get label() {
        return i18n.t('hrm.nav.hrm-payroll-template');
      },
      labelKey: 'hrm.nav.hrm-payroll-template',
      icon: 'Wallet',
      path: HRM_PATHS.settingPayrollTemplate,
      permission: 'hrm:payroll_template:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-payroll-template_desc');
      },
    },
    {
      code: 'hrm-recruitment-flow',
      get label() {
        return i18n.t('hrm.nav.hrm-recruitment-flow');
      },
      labelKey: 'hrm.nav.hrm-recruitment-flow',
      icon: 'UserPlus',
      path: HRM_PATHS.settingRecruitmentFlow,
      permission: 'hrm:recruitment_flow:read',
      order: 3,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-recruitment-flow_desc');
      },
    },
    {
      code: 'hrm-training-plan',
      get label() {
        return i18n.t('hrm.nav.hrm-training-plan');
      },
      labelKey: 'hrm.nav.hrm-training-plan',
      icon: 'GraduationCap',
      path: HRM_PATHS.settingTrainingPlan,
      permission: 'hrm:training_plan:read',
      order: 4,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('hrm.nav.hrm-training-plan_desc');
      },
    },
  ],
};
