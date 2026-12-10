import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

// ---- 路径常量：唯一真相源 ----
// 组件中应引用 IM_PATHS.xxx，而非硬编码字符串

export const IM_PATHS = {
  root: '/im',
  dashboard: '/im/dashboard',
  chat: '/im/chat',
  contacts: '/im/contacts',
  mail: '/im/mail',
} as const;
export interface DashboardPageProps {}

const dashboardRoute: RouteConfigV2 = {
  path: IM_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/im/DashboardPage'), 'DashboardPage'),
  module: 'im',
  get title() {
    return i18n.t('im.nav.im-dashboard');
  },
  titleKey: 'im.nav.im-dashboard',
  code: 'im-dashboard',
  requiredPermissions: ['im:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const chatRoute: RouteConfigV2 = {
  path: IM_PATHS.chat,
  element: lazyWithRetry(() => import('@/components/im/ChatPage'), 'ChatPage'),
  module: 'im',
  get title() {
    return i18n.t('im.nav.im-chat');
  },
  titleKey: 'im.nav.im-chat',
  code: 'im-chat',
  requiredPermissions: ['im:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const contactsRoute: RouteConfigV2 = {
  path: IM_PATHS.contacts,
  element: lazyWithRetry(() => import('@/components/im/ContactsPage'), 'ContactsPage'),
  module: 'im',
  get title() {
    return i18n.t('im.nav.im-contacts');
  },
  titleKey: 'im.nav.im-contacts',
  code: 'im-contacts',
  requiredPermissions: ['im:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

const mailRoute: RouteConfigV2 = {
  path: IM_PATHS.mail,
  element: lazyWithRetry(() => import('@/components/im/MailPage'), 'MailPage'),
  module: 'im',
  get title() {
    return i18n.t('im.nav.im-mail');
  },
  titleKey: 'im.nav.im-mail',
  code: 'im-mail',
  requiredPermissions: ['im:mail:read'],
  action: 'read',
  template: 'list',
  group: 'business',
};

// ---- 路由配置（供路由系统使用） ----
export const imModuleConfig: RouteModuleConfig = {
  code: 'im',
  get name() {
    return i18n.t('shared.config.im_name');
  },
  nameKey: 'shared.config.im_name',
  icon: 'MessageSquare',
  path: IM_PATHS.root,
  source: 'plugin',
  suite: 'collaboration',
  status: 'online',
  // 审计 P0-3 核销：后端 communication 已提供 82 条路由（/im/rooms、/im/contacts、
  // /im/messages…，见 svc/communication/src/main.rs），api/im 也在真实调用，
  // 原 frontendOnly:true 是过时标记。真实缺口是**前端只接了 dashboard + mail 两页**，
  // 聊天界面未做——这是页面覆盖问题，不是"无后端"。
  frontendOnly: false,
  order: 22,
  get description() {
    return i18n.t('im.nav.module_name_desc');
  },
  // 模块基础门 = IM 协作只读（聊天/通讯录/好友申请），普通员工 employee 角色即授予；
  // 邮件是独立子域，其叶子路由/导航仍单独要求 im:mail:read。
  permission: 'im:read',
  routes: [dashboardRoute, chatRoute, contactsRoute, mailRoute],
};

// ---- 导航配置（供导航注册表使用） ----
export const imNavConfig: ModuleNavConfig = {
  code: 'im',
  get name() {
    return i18n.t('im.nav.module_name');
  },
  nameKey: 'im.nav.module_name',
  icon: 'MessageSquare',
  path: IM_PATHS.root,
  // 与 imModuleConfig 对齐：模块/导航基础门用 im:read；邮件叶子另用 im:mail:read。
  permission: 'im:read',
  source: 'plugin',
  suite: 'collaboration',
  status: 'online',
  order: 22,
  get description() {
    return i18n.t('im.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'im-dashboard',
      get label() {
        return i18n.t('im.nav.im-dashboard');
      },
      labelKey: 'im.nav.im-dashboard',
      icon: 'LayoutDashboard',
      path: IM_PATHS.dashboard,
      permission: 'im:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('im.nav.im-dashboard_desc');
      },
    },
    {
      code: 'im-chat',
      get label() {
        return i18n.t('im.nav.im-chat');
      },
      labelKey: 'im.nav.im-chat',
      icon: 'MessagesSquare',
      path: IM_PATHS.chat,
      permission: 'im:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('im.nav.im-chat_desc');
      },
    },
    {
      code: 'im-contacts',
      get label() {
        return i18n.t('im.nav.im-contacts');
      },
      labelKey: 'im.nav.im-contacts',
      icon: 'Users',
      path: IM_PATHS.contacts,
      permission: 'im:read',
      order: 2,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('im.nav.im-contacts_desc');
      },
    },
    {
      code: 'im-mail',
      get label() {
        return i18n.t('im.nav.im-mail');
      },
      labelKey: 'im.nav.im-mail',
      icon: 'Mail',
      path: IM_PATHS.mail,
      permission: 'im:mail:read',
      order: 3,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('im.nav.im-mail_desc');
      },
    },
  ],
};
