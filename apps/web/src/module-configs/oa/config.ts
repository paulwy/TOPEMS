import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

export const OA_PATHS = {
  root: '/oa',
  dashboard: '/oa/dashboard',
  documents: '/oa/documents',
  announcements: '/oa/announcements',
  meetings: '/oa/meetings',
  vehicles: '/oa/vehicles',
} as const;
interface DashboardPageProps {}

interface DocumentManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

export interface AnnouncementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

interface MeetingManagementPageProps {
  mode?: 'create' | 'edit' | 'view';
  initialValues?: Record<string, unknown>;
}

interface VehicleManagementPageProps {
  page?: number;
  pageSize?: number;
  filters?: Record<string, unknown>;
}

const dashboardRoute: RouteConfigV2<DashboardPageProps> = {
  path: OA_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/oa/DashboardPage'), 'DashboardPage'),
  module: 'oa',
  get title() {
    return i18n.t('oa.nav.oa-dashboard');
  },
  titleKey: 'oa.nav.oa-dashboard',
  code: 'oa-dashboard',
  requiredPermissions: ['oa:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const documentManagementRoute: RouteConfigV2<DocumentManagementPageProps> = {
  path: OA_PATHS.documents,
  element: lazyWithRetry(
    () => import('@/components/oa/DocumentManagementPage'),
    'DocumentManagementPage'
  ),
  module: 'oa',
  code: 'oa-documents',
  get title() {
    return i18n.t('oa.nav.oa-documents');
  },
  titleKey: 'oa.nav.oa-documents',
  template: 'list',
  group: 'business',
  requiredPermissions: ['oa:document:read'],
  action: 'read',
};

const announcementRoute: RouteConfigV2<AnnouncementPageProps> = {
  path: OA_PATHS.announcements,
  element: lazyWithRetry(() => import('@/components/oa/AnnouncementPage'), 'AnnouncementPage'),
  module: 'oa',
  code: 'oa-announcements',
  get title() {
    return i18n.t('oa.nav.oa-announcements');
  },
  titleKey: 'oa.nav.oa-announcements',
  template: 'list',
  group: 'master',
  requiredPermissions: ['oa:announcement:read'],
  action: 'read',
};

const meetingManagementRoute: RouteConfigV2<MeetingManagementPageProps> = {
  path: OA_PATHS.meetings,
  element: lazyWithRetry(
    () => import('@/components/oa/MeetingManagementPage'),
    'MeetingManagementPage'
  ),
  module: 'oa',
  code: 'oa-meetings',
  get title() {
    return i18n.t('oa.nav.oa-meetings');
  },
  titleKey: 'oa.nav.oa-meetings',
  template: 'form',
  group: 'process',
  requiredPermissions: ['oa:meeting:read'],
  action: 'read',
};

const vehicleManagementRoute: RouteConfigV2<VehicleManagementPageProps> = {
  path: OA_PATHS.vehicles,
  element: lazyWithRetry(
    () => import('@/components/oa/VehicleManagementPage'),
    'VehicleManagementPage'
  ),
  module: 'oa',
  code: 'oa-vehicles',
  get title() {
    return i18n.t('oa.nav.oa-vehicles');
  },
  titleKey: 'oa.nav.oa-vehicles',
  template: 'list',
  group: 'business',
  requiredPermissions: ['oa:vehicle:read'],
  action: 'read',
};

export const oaModuleConfig: RouteModuleConfig = {
  code: 'oa',
  get name() {
    return i18n.t('shared.config.oa_name');
  },
  nameKey: 'shared.config.oa_name',
  icon: 'FileText',
  path: OA_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 92,
  get description() {
    return i18n.t('oa.nav.module_name_desc');
  },
  permission: 'oa:documents:read',
  routes: [
    dashboardRoute,
    documentManagementRoute,
    announcementRoute,
    meetingManagementRoute,
    vehicleManagementRoute,
  ],
};

export const oaNavConfig: ModuleNavConfig = {
  code: 'oa',
  get name() {
    return i18n.t('oa.nav.module_name');
  },
  nameKey: 'oa.nav.module_name',
  icon: 'FileText',
  path: OA_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  order: 92,
  navItems: [
    {
      code: 'oa-dashboard',
      get label() {
        return i18n.t('oa.nav.oa-dashboard');
      },
      labelKey: 'oa.nav.oa-dashboard',
      icon: 'LayoutDashboard',
      path: OA_PATHS.dashboard,
      permission: 'oa:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('oa.nav.oa-dashboard_desc');
      },
    },
    {
      code: 'oa-documents',
      get label() {
        return i18n.t('oa.nav.oa-documents');
      },
      labelKey: 'oa.nav.oa-documents',
      path: OA_PATHS.documents,
      permission: 'oa:document:read',
      group: 'business',
      showInSidebar: true,
    },
    {
      code: 'oa-announcements',
      get label() {
        return i18n.t('oa.nav.oa-announcements');
      },
      labelKey: 'oa.nav.oa-announcements',
      path: OA_PATHS.announcements,
      permission: 'oa:announcement:read',
      group: 'master',
      showInSidebar: true,
    },
    {
      code: 'oa-meetings',
      get label() {
        return i18n.t('oa.nav.oa-meetings');
      },
      labelKey: 'oa.nav.oa-meetings',
      path: OA_PATHS.meetings,
      permission: 'oa:meeting:read',
      group: 'process',
      showInSidebar: true,
    },
    {
      code: 'oa-vehicles',
      get label() {
        return i18n.t('oa.nav.oa-vehicles');
      },
      labelKey: 'oa.nav.oa-vehicles',
      path: OA_PATHS.vehicles,
      permission: 'oa:vehicle:read',
      group: 'business',
      // P3 批4：车辆域唯一归属 tms（tms.tms_vehicles 主数据源）。
      // oa-vehicles 页面实为调用 erp vehicleApi（erp.vehicles 与 tms_vehicles 同语义双表），
      // 车辆主数据入口侧边栏隐藏（路由/权限保留可直达）；用车申请（erp.vehicle_requests）走 erp-vehicle-request。
      showInSidebar: false,
    },
  ],
};
