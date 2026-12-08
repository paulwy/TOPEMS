import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

export const TICKET_PATHS = {
  root: '/ticket',
  dashboard: '/ticket/dashboard',
  center: '/ticket/center',
  feedbacks: '/ticket/feedbacks',
} as const;

interface DashboardPageProps {}

const dashboardRoute: RouteConfigV2 = {
  path: TICKET_PATHS.dashboard,
  element: lazyWithRetry(() => import('@/components/ticket/DashboardPage'), 'DashboardPage'),
  module: 'ticket',
  get title() {
    return i18n.t('ticket.nav.ticket-dashboard');
  },
  titleKey: 'ticket.nav.ticket-dashboard',
  code: 'ticket-dashboard',
  requiredPermissions: ['ticket:dashboard:read'],
  action: 'read',
  template: 'dashboard',
  group: 'overview',
};

const ticketCenterRoute: RouteConfigV2 = {
  path: TICKET_PATHS.center,
  element: lazyWithRetry(() => import('@/components/ticket/TicketCenterPage'), 'TicketCenterPage'),
  module: 'ticket',
  code: 'ticket-center',
  get title() {
    return i18n.t('ticket.nav.ticket-center');
  },
  titleKey: 'ticket.nav.ticket-center',
  template: 'list',
  group: 'business',
  requiredPermissions: ['ticket:dashboard:read'],
  action: 'read',
};

const feedbackRoute: RouteConfigV2 = {
  path: TICKET_PATHS.feedbacks,
  element: lazyWithRetry(() => import('@/components/ticket/FeedbackPage'), 'FeedbackPage'),
  module: 'ticket',
  code: 'ticket-feedbacks',
  get title() {
    return i18n.t('ticket.nav.ticket-feedbacks');
  },
  titleKey: 'ticket.nav.ticket-feedbacks',
  template: 'list',
  group: 'business',
  requiredPermissions: ['ticket:read'],
  action: 'read',
};

export const ticketModuleConfig: RouteModuleConfig = {
  code: 'ticket',
  get name() {
    return i18n.t('shared.config.ticket_name');
  },
  nameKey: 'shared.config.ticket_name',
  icon: 'Ticket',
  path: TICKET_PATHS.root,
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 6,
  get description() {
    return i18n.t('ticket.nav.module_name_desc');
  },
  permission: 'ticket:dashboard:read',
  routes: [dashboardRoute, ticketCenterRoute, feedbackRoute],
};

export const ticketNavConfig: ModuleNavConfig = {
  code: 'ticket',
  get name() {
    return i18n.t('ticket.nav.module_name');
  },
  nameKey: 'ticket.nav.module_name',
  icon: 'Ticket',
  path: TICKET_PATHS.root,
  permission: 'ticket:dashboard:read',
  source: 'core',
  suite: 'collaboration',
  status: 'online',
  order: 6,
  get description() {
    return i18n.t('ticket.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'ticket-dashboard',
      get label() {
        return i18n.t('ticket.nav.ticket-dashboard');
      },
      labelKey: 'ticket.nav.ticket-dashboard',
      icon: 'LayoutDashboard',
      path: TICKET_PATHS.dashboard,
      permission: 'ticket:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('ticket.nav.ticket-dashboard_desc');
      },
    },
    {
      code: 'ticket-center',
      get label() {
        return i18n.t('ticket.nav.ticket-center');
      },
      labelKey: 'ticket.nav.ticket-center',
      icon: 'Ticket',
      path: TICKET_PATHS.center,
      permission: 'ticket:dashboard:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('ticket.nav.ticket-center_desc');
      },
    },
    {
      code: 'ticket-feedbacks',
      get label() {
        return i18n.t('ticket.nav.ticket-feedbacks');
      },
      labelKey: 'ticket.nav.ticket-feedbacks',
      icon: 'MessageSquare',
      path: TICKET_PATHS.feedbacks,
      permission: 'ticket:read',
      order: 2,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('ticket.nav.ticket-feedbacks_desc');
      },
    },
  ],
};
