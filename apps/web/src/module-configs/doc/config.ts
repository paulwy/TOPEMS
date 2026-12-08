import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 DOC_PATHS.xxx，而非硬编码字符串

export const DOC_PATHS = {
  root: '/doc',
  dashboard: '/doc/dashboard',
  list: '/doc/list',
  documents: '/doc/documents',
  documentCenter: '/doc/document-center',
  knowledgeBase: '/doc/knowledge-base',
  documentDetail: '/doc/documents/:id',
  fileCenter: '/doc/file-center',
} as const;
export interface DashboardPageProps {}

const dashboardRoute: RouteConfigV2 = {
  path: DOC_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/doc/DashboardPage'), 'DashboardPage'),
  module: 'doc',
  code: 'doc-dashboard',
  get title() {
    return i18n.t('doc.nav.doc-dashboard');
  },
  titleKey: 'doc.nav.doc-dashboard',
  template: 'dashboard',
  group: 'overview',
  requiredPermissions: ['doc:dashboard:read'],
  action: 'read',
};

const documentListRoute: RouteConfigV2 = {
  path: DOC_PATHS.list,
  element: lazyWithRetry(() => import('@/components/doc/DocumentListPage'), 'DocumentListPage'),
  module: 'doc',
  code: 'doc-list',
  get title() {
    return i18n.t('doc.nav.doc-list');
  },
  titleKey: 'doc.nav.doc-list',
  template: 'list',
  group: 'master',
  requiredPermissions: ['doc:dashboard:read'],
  action: 'read',
};

const documentsRoute: RouteConfigV2 = {
  path: DOC_PATHS.documents,
  element: lazyWithRetry(() => import('@/components/doc/DocumentsPage'), 'DocumentsPage'),
  module: 'doc',
  code: 'doc-documents',
  get title() {
    return i18n.t('doc.nav.doc-documents');
  },
  titleKey: 'doc.nav.doc-documents',
  template: 'list',
  group: 'master',
  requiredPermissions: ['doc:document:read', 'doc:dashboard:read'],
  action: 'read',
};

const documentCenterRoute: RouteConfigV2 = {
  path: DOC_PATHS.documentCenter,
  element: lazyWithRetry(() => import('@/components/doc/DocumentCenterPage'), 'DocumentCenterPage'),
  module: 'doc',
  code: 'doc-document-center',
  get title() {
    return i18n.t('doc.nav.doc-document-center');
  },
  titleKey: 'doc.nav.doc-document-center',
  template: 'list',
  group: 'master',
  requiredPermissions: ['doc:center:read', 'doc:dashboard:read'],
  action: 'read',
};

const fileCenterRoute: RouteConfigV2 = {
  path: DOC_PATHS.fileCenter,
  element: lazyWithRetry(() => import('@/components/doc/FileCenterPage'), 'FileCenterPage'),
  module: 'doc',
  code: 'doc-file-center',
  get title() {
    return i18n.t('doc.nav.doc-file-center');
  },
  titleKey: 'doc.nav.doc-file-center',
  template: 'list',
  group: 'master',
  requiredPermissions: ['file:read'],
  action: 'read',
};

const knowledgeBaseRoute: RouteConfigV2 = {
  path: DOC_PATHS.knowledgeBase,
  element: lazyWithRetry(() => import('@/components/doc/KnowledgeBasePage'), 'KnowledgeBasePage'),
  module: 'doc',
  code: 'doc-knowledge-base',
  get title() {
    return i18n.t('doc.nav.doc-knowledge-base');
  },
  titleKey: 'doc.nav.doc-knowledge-base',
  template: 'tree',
  group: 'master',
  requiredPermissions: ['doc:dashboard:read'],
  action: 'read',
};

const fileDetailRoute: RouteConfigV2 = {
  path: DOC_PATHS.documentDetail,
  element: lazyWithRetry(() => import('@/components/doc/FileDetailPage'), 'FileDetailPage'),
  module: 'doc',
  code: 'doc-file-detail',
  get title() {
    return i18n.t('doc.nav.doc-file-detail');
  },
  titleKey: 'doc.nav.doc-file-detail',
  template: 'detail',
  group: 'master',
  requiredPermissions: ['doc:document:read', 'doc:dashboard:read'],
  action: 'read',
};

// ---- 路由配置（供路由系统使用） ----
export const docModuleConfig: RouteModuleConfig = {
  code: 'doc',
  get name() {
    return i18n.t('shared.config.doc_name');
  },
  nameKey: 'shared.config.doc_name',
  icon: 'FileText',
  path: DOC_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 4,
  get description() {
    return i18n.t('doc.nav.module_name_desc');
  },
  permission: 'doc:dashboard:read',
  routes: [
    dashboardRoute,
    documentListRoute,
    documentsRoute,
    documentCenterRoute,
    fileCenterRoute,
    knowledgeBaseRoute,
    fileDetailRoute,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const docNavConfig: ModuleNavConfig = {
  code: 'doc',
  get name() {
    return i18n.t('doc.nav.module_name');
  },
  nameKey: 'doc.nav.module_name',
  icon: 'FileText',
  path: DOC_PATHS.root,
  permission: 'doc:dashboard:read',
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 4,
  get description() {
    return i18n.t('doc.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'doc-dashboard',
      get label() {
        return i18n.t('doc.nav.doc-dashboard');
      },
      labelKey: 'doc.nav.doc-dashboard',
      icon: 'LayoutDashboard',
      path: DOC_PATHS.dashboard,
      permission: 'doc:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-dashboard_desc');
      },
    },
    {
      code: 'doc-list',
      get label() {
        return i18n.t('doc.nav.doc-list');
      },
      labelKey: 'doc.nav.doc-list',
      icon: 'FolderOpen',
      path: DOC_PATHS.list,
      permission: 'doc:dashboard:read',
      order: 1,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-list_desc');
      },
    },
    {
      code: 'doc-documents',
      get label() {
        return i18n.t('doc.nav.doc-documents');
      },
      labelKey: 'doc.nav.doc-documents',
      icon: 'FileText',
      path: DOC_PATHS.documents,
      permission: 'doc:document:read',
      order: 2,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-documents_desc');
      },
    },
    {
      code: 'doc-document-center',
      get label() {
        return i18n.t('doc.nav.doc-document-center');
      },
      labelKey: 'doc.nav.doc-document-center',
      icon: 'FolderOpen',
      path: DOC_PATHS.documentCenter,
      permission: 'doc:center:read',
      order: 3,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-document-center_desc');
      },
    },
    {
      code: 'doc-file-center',
      get label() {
        return i18n.t('doc.nav.doc-file-center');
      },
      labelKey: 'doc.nav.doc-file-center',
      icon: 'FolderOpen',
      path: DOC_PATHS.fileCenter,
      permission: 'file:read',
      order: 4,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-file-center_desc');
      },
    },
    {
      code: 'doc-knowledge-base',
      get label() {
        return i18n.t('doc.nav.doc-knowledge-base');
      },
      labelKey: 'doc.nav.doc-knowledge-base',
      icon: 'BookOpen',
      path: DOC_PATHS.knowledgeBase,
      permission: 'doc:dashboard:read',
      order: 4,
      group: 'master',
      showInTabs: true,
      get description() {
        return i18n.t('doc.nav.doc-knowledge-base_desc');
      },
    },
    {
      code: 'doc-file-detail',
      get label() {
        return i18n.t('doc.nav.doc-file-detail');
      },
      labelKey: 'doc.nav.doc-file-detail',
      icon: 'FileText',
      path: DOC_PATHS.documentDetail,
      permission: 'doc:document:read',
      order: 10,
      group: 'master',
      showInSidebar: false,
      showInTabs: false,
      get description() {
        return i18n.t('doc.nav.doc-file-detail_desc');
      },
    },
  ],
};
