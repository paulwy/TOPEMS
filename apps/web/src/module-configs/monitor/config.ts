import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import i18n from '@/i18n';

export const MONITOR_PATHS = {
  root: '/monitor',
  dashboard: '/monitor/dashboard',
  alerts: '/monitor/alerts',
  alertHistory: '/monitor/alerts/history',
  rules: '/monitor/rules',
  thresholds: '/monitor/thresholds',
  metrics: '/monitor/metrics',
  logs: '/monitor/logs',
  settings: '/monitor/settings',
  suppression: '/monitor/suppression',
} as const;

// ---- 路由配置（供路由系统使用） ----
export const monitorModuleConfig: RouteModuleConfig = {
  code: 'monitor',
  get name() {
    return i18n.t('shared.config.monitor_name');
  },
  nameKey: 'shared.config.monitor_name',
  icon: 'Activity',
  path: MONITOR_PATHS.root,
  source: 'core',
  suite: 'platform',
  status: 'online',
  order: 5,
  get description() {
    return i18n.t('monitor.nav.module_name_desc');
  },
  permission: 'monitor:dashboard:read',
  routes: [
    {
      path: MONITOR_PATHS.dashboard,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorDashboardPage'),
        'MonitorDashboardPage'
      ),
      module: 'monitor',
      code: 'monitor-dashboard',
      get title() {
        return i18n.t('monitor.nav.monitor-dashboard');
      },
      titleKey: 'monitor.nav.monitor-dashboard',
      template: 'dashboard',
      group: 'overview',
      requiredPermissions: ['monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.alerts,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorAlertsPage'),
        'MonitorAlertsPage'
      ),
      module: 'monitor',
      code: 'monitor-alerts',
      get title() {
        return i18n.t('monitor.nav.monitor-alerts');
      },
      titleKey: 'monitor.nav.monitor-alerts',
      template: 'list',
      group: 'process',
      requiredPermissions: ['monitor:alert:read', 'monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.alertHistory,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorAlertHistoryPage'),
        'MonitorAlertHistoryPage'
      ),
      module: 'monitor',
      code: 'monitor-alert-history',
      get title() {
        return i18n.t('monitor.nav.monitor-alert-history');
      },
      titleKey: 'monitor.nav.monitor-alert-history',
      template: 'list',
      group: 'business',
      requiredPermissions: ['monitor:alert:read', 'monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.rules,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorAlertRulesPage'),
        'MonitorAlertRulesPage'
      ),
      module: 'monitor',
      code: 'monitor-rules',
      get title() {
        return i18n.t('monitor.nav.monitor-rules');
      },
      titleKey: 'monitor.nav.monitor-rules',
      template: 'list',
      group: 'setting',
      requiredPermissions: ['monitor:rule:read', 'monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.thresholds,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorThresholdsPage'),
        'MonitorThresholdsPage'
      ),
      module: 'monitor',
      code: 'monitor-thresholds',
      title: i18n.t('monitor.nav.monitor-thresholds'),
      titleKey: 'monitor.nav.monitor-thresholds',
      template: 'list',
      group: 'setting',
      requiredPermissions: ['monitor:threshold:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.metrics,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorMetricsPage'),
        'MonitorMetricsPage'
      ),
      module: 'monitor',
      code: 'monitor-metrics',
      get title() {
        return i18n.t('monitor.nav.monitor-metrics');
      },
      titleKey: 'monitor.nav.monitor-metrics',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['monitor:metric:read', 'monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.logs,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorLogsPage'),
        'MonitorLogsPage'
      ),
      module: 'monitor',
      code: 'monitor-logs',
      get title() {
        return i18n.t('monitor.nav.monitor-logs');
      },
      titleKey: 'monitor.nav.monitor-logs',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['monitor:log:read', 'monitor:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.settings,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorSettingsPage'),
        'MonitorSettingsPage'
      ),
      module: 'monitor',
      code: 'monitor-settings',
      get title() {
        return i18n.t('monitor.nav.monitor-settings');
      },
      titleKey: 'monitor.nav.monitor-settings',
      template: 'settings',
      group: 'setting',
      requiredPermissions: ['monitor:dashboard:admin'],
      action: 'admin',
    } satisfies RouteConfigV2,
    {
      path: MONITOR_PATHS.suppression,
      element: lazyWithRetry(
        () => import('@/components/monitor/MonitorSuppressionPage'),
        'MonitorSuppressionPage'
      ),
      module: 'monitor',
      code: 'monitor-suppression',
      get title() {
        return i18n.t('monitor.nav.monitor-suppression');
      },
      titleKey: 'monitor.nav.monitor-suppression',
      template: 'list',
      group: 'process',
      requiredPermissions: ['monitor:alert:read'],
      action: 'write',
    } satisfies RouteConfigV2,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const monitorNavConfig: ModuleNavConfig = {
  code: 'monitor',
  get name() {
    return i18n.t('monitor.nav.module_name');
  },
  nameKey: 'monitor.nav.module_name',
  icon: 'Activity',
  path: MONITOR_PATHS.root,
  permission: 'monitor:dashboard:read',
  source: 'core',
  suite: 'platform',
  status: 'online',
  order: 5,
  get description() {
    return i18n.t('monitor.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'monitor-dashboard',
      get label() {
        return i18n.t('monitor.nav.monitor-dashboard');
      },
      labelKey: 'monitor.nav.monitor-dashboard',
      icon: 'LayoutDashboard',
      path: MONITOR_PATHS.dashboard,
      permission: 'monitor:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('monitor.nav.monitor-dashboard_desc');
      },
    },
    {
      code: 'monitor-alerts',
      get label() {
        return i18n.t('monitor.nav.monitor-alerts');
      },
      labelKey: 'monitor.nav.monitor-alerts',
      icon: 'AlertTriangle',
      path: MONITOR_PATHS.alerts,
      permission: 'monitor:alert:read',
      order: 1,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('monitor.nav.monitor-alerts_desc');
      },
    },
    {
      code: 'monitor-alert-history',
      get label() {
        return i18n.t('monitor.nav.monitor-alert-history');
      },
      labelKey: 'monitor.nav.monitor-alert-history',
      icon: 'History',
      path: MONITOR_PATHS.alertHistory,
      permission: 'monitor:alert:read',
      order: 2,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('monitor.nav.monitor-alert-history_desc');
      },
    },
    {
      code: 'monitor-rules',
      get label() {
        return i18n.t('monitor.nav.monitor-rules');
      },
      labelKey: 'monitor.nav.monitor-rules',
      icon: 'Settings',
      path: MONITOR_PATHS.rules,
      permission: 'monitor:rule:read',
      order: 3,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('monitor.nav.monitor-rules_desc');
      },
    },
    {
      code: 'monitor-thresholds',
      label: i18n.t('monitor.nav.monitor-thresholds'),
      labelKey: 'monitor.nav.monitor-thresholds',
      icon: 'SlidersHorizontal',
      path: MONITOR_PATHS.thresholds,
      permission: 'monitor:threshold:read',
      order: 2,
      group: 'setting',
      showInSidebar: false,
      description: i18n.t('monitor.nav.monitor-thresholds_desc'),
    },
    {
      code: 'monitor-metrics',
      get label() {
        return i18n.t('monitor.nav.monitor-metrics');
      },
      labelKey: 'monitor.nav.monitor-metrics',
      icon: 'BarChart3',
      path: MONITOR_PATHS.metrics,
      permission: 'monitor:metric:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('monitor.nav.monitor-metrics_desc');
      },
    },
    {
      code: 'monitor-logs',
      get label() {
        return i18n.t('monitor.nav.monitor-logs');
      },
      labelKey: 'monitor.nav.monitor-logs',
      icon: 'FileText',
      path: MONITOR_PATHS.logs,
      permission: 'monitor:log:read',
      order: 2,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('monitor.nav.monitor-logs_desc');
      },
    },
    {
      code: 'monitor-settings',
      get label() {
        return i18n.t('monitor.nav.monitor-settings');
      },
      labelKey: 'monitor.nav.monitor-settings',
      icon: 'Settings',
      path: MONITOR_PATHS.settings,
      permission: 'monitor:dashboard:admin',
      order: 1,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('monitor.nav.monitor-settings_desc');
      },
    },
    {
      code: 'monitor-suppression',
      get label() {
        return i18n.t('monitor.nav.monitor-suppression');
      },
      labelKey: 'monitor.nav.monitor-suppression',
      icon: 'Shield',
      path: MONITOR_PATHS.suppression,
      permission: 'monitor:alert:read',
      order: 4,
      group: 'process',
      showInTabs: true,
      get description() {
        return i18n.t('monitor.nav.monitor-suppression_desc');
      },
    },
  ],
};
