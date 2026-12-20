import { WS_TIMEOUT } from '@topems/tokens';
import type { RuntimeConfig } from './types';

function getImportMetaEnvSafe(): Record<string, string | boolean | undefined> {
  try {
    // 必须直接写 import.meta.env（不能用 new Function 包装字符串——
    // 因为 import.meta 只允许出现在真正的 ESM 模块源码中，动态字符串会触发 SyntaxError）
    if (typeof import.meta !== 'undefined' && import.meta.env) {
      return import.meta.env as unknown as Record<string, string | boolean | undefined>;
    }
  } catch {
    // ignore
  }
  return {};
}

export function getEnv(key: string, defaultValue: string = ''): string {
  if (
    typeof globalThis !== 'undefined' &&
    (globalThis as unknown as { import?: { meta?: { env?: Record<string, string> } } }).import?.meta
      ?.env
  ) {
    return (
      (globalThis as unknown as { import: { meta: { env: Record<string, string> } } }).import.meta
        .env[key] || defaultValue
    );
  }

  const env = getImportMetaEnvSafe();
  if (env && typeof env[key] !== 'undefined') {
    return String(env[key]);
  }

  return defaultValue;
}

function getEnvBool(key: string, defaultValue: boolean = false): boolean {
  const value = getEnv(key, String(defaultValue));
  return value === 'true';
}

function getEnvNumber(key: string, defaultValue: number): number {
  const value = getEnv(key, String(defaultValue));
  const parsed = Number(value);
  return isNaN(parsed) ? defaultValue : parsed;
}

const config: RuntimeConfig = {
  api: {
    baseUrl: getEnv('VITEApiBaseUrl', '/api'),
    // F-21：全局 5s 太短——演示环境里报表/看板/大列表一次查询常超 5s，
    // 直接被 abort 成“请求失败/超时”，页面停在骨架或空表。
    // 统一放宽到 15s；确实更久的导出/AI 请求各自用 timeout 覆盖。
    timeout: getEnvNumber('VITE_API_TIMEOUT', 15000),
    // 登录单独放宽到 60s：iam 登录在冷启动/首次命中时实测 50s+ 才返回，
    // 套用全局 15s 会让"首次登录"稳定超时（生产实测 2026-12-14：54.5s）。
    // 热态后续请求 1.8~12.8s，因此 60s 只兜住冷启动，不会拖慢正常登录。
    authLoginTimeout: getEnvNumber('VITE_AUTH_LOGIN_TIMEOUT', 60000),
  },
  ws: {
    reconnectInterval: getEnvNumber('VITE_WS_RECONNECT_INTERVAL', WS_TIMEOUT.RECONNECT_DELAY),
    maxReconnectAttempts: getEnvNumber(
      'VITE_WS_MAX_RECONNECT_ATTEMPTS',
      WS_TIMEOUT.MAX_RECONNECT_ATTEMPTS
    ),
  },
  services: {
    // === Group 1: core 虚拟服务（unified-core 承载，8000 端口） ===
    iam: getEnv('VITE_IAM_SERVICE_URL', '/api/core/iam'),
    /** @deprecated 推荐使用标准名 `flow`（与后端 GROUP1_MODULES 对齐），workflow 将在后续版本移除 */
    workflow: getEnv('VITE_FLOW_SERVICE_URL', '/api/core/flow'),
    flow: getEnv('VITE_FLOW_SERVICE_URL', '/api/core/flow'),
    file: getEnv('VITE_FILE_SERVICE_URL', '/api/core/file'),
    'master-data': getEnv('VITE_MASTER_SERVICE_URL', '/api/master-data'),
    // V514-2: 后端实际注册 /api/core/api/migrations/*（migration_routes 自身带 /api 前缀 + unified-core nest /api/core），
    // 旧值 /api/core/migration 导致 /api/core/migration/migrations/* 404，已对齐
    migration: getEnv('VITE_MIGRATION_SERVICE_URL', '/api/core/api'),

    // === Group 2: 独立进程服务（独立 deployment/port，路径格式 /api/{svc}） ===
    // Communication 独立服务（端口 8084，从 unified-core 外迁）
    mail: getEnv('VITE_MAIL_SERVICE_URL', '/api/communication/mail'),
    im: getEnv('VITE_IM_SERVICE_URL', '/api/communication/im'),
    notification: getEnv('VITE_NOTIFICATION_SERVICE_URL', '/api/communication/notification'),

    // Search 独立服务（端口 8082，全文搜索）
    search: getEnv('VITE_SEARCH_SERVICE_URL', '/api/search'),

    erp: getEnv('VITE_ERP_SERVICE_URL', '/api/erp'),
    finance: getEnv('VITE_FINANCE_SERVICE_URL', '/api/finance'),
    doc: getEnv('VITE_DOC_SERVICE_URL', '/api/core/doc'),
    ai: getEnv('VITE_AI_SERVICE_URL', '/api/ai'),
    hrm: getEnv('VITE_HRM_SERVICE_URL', '/api/hrm'),
    pm: getEnv('VITE_PM_SERVICE_URL', '/api/pm'),
    crm: getEnv('VITE_CRM_SERVICE_URL', '/api/crm'),
    mes: getEnv('VITE_MES_SERVICE_URL', '/api/mes'),
    pdm: getEnv('VITE_PDM_SERVICE_URL', '/api/pdm'),
    scm: getEnv('VITE_SCM_SERVICE_URL', '/api/scm'),
    wms: getEnv('VITE_WMS_SERVICE_URL', '/api/wms'),
    tms: getEnv('VITE_TMS_SERVICE_URL', '/api/tms'),
    /** aps 无独立服务：已并入 mes，统一用 apiClient.mes（/api/mes）；aps 客户端键 2026-11-30 移除 */
    srm: getEnv('VITE_SRM_SERVICE_URL', '/api/srm'),
    qms: getEnv('VITE_QMS_SERVICE_URL', '/api/qms'),
    lims: getEnv('VITE_LIMS_SERVICE_URL', '/api/lims'),
    ehs: getEnv('VITE_EHS_SERVICE_URL', '/api/ehs'),
    rd: getEnv('VITE_RD_SERVICE_URL', '/api/rd'),
    bi: getEnv('VITE_BI_SERVICE_URL', '/api/bi'),
    /** 别名：历史上 svc 目录名为 analytics，路径与 bi 完全一致 */
    analytics: getEnv('VITE_BI_SERVICE_URL', '/api/bi'),
    /** bi 无独立 svc 目录：由 svc/analytics 服务提供（api_prefix /api/bi），目录名与路由前缀不一致（架构评估 P2，V531 记录） */
    monitor: getEnv('VITE_MONITOR_SERVICE_URL', '/api/monitor'),
    portal: getEnv('VITE_PORTAL_SERVICE_URL', '/api/portal'),
    mobile: getEnv('VITE_MOBILE_SERVICE_URL', '/api/mobile'),
    gis: getEnv('VITE_GIS_SERVICE_URL', '/api/gis'),
    integration: getEnv('VITE_INTEGRATION_SERVICE_URL', '/api/integration'),

    // === V68.1 拆分服务（从 unified-core 迁移至独立进程） ===
    // plugin-registry: 插件注册与管理服务（端口 8096）
    'plugin-registry': getEnv('VITE_PLUGIN_REGISTRY_SERVICE_URL', '/api/plugin'),

    // === 独立基础设施服务 ===
    ticket: getEnv('VITE_TICKET_SERVICE_URL', '/api/ticket'),

    // [V2026.08 已合并] feedback 已合并至 ticket（customer_feedback 类型），client 映射随 svc/feedback 一起移除

    // [V2026.08 已移除] lowcode 空壳占位服务（后端尚未立项，所有handler返回501）
    // 如未来立项，可恢复：lowcode: getEnv('VITE_LOWCODE_SERVICE_URL', '/api/lowcode'),

    // === 自动化编排（V64 新增，初期落地 unified-core，路径 /api/core/automation） ===
    // 开发态走 vite proxy 指向 unified-core（端口 8000）；后端落地后改 VITE_AUTOMATION_SERVICE_URL
    automation: getEnv('VITE_AUTOMATION_SERVICE_URL', '/api/core/automation'),

    // === 顶层辅助服务 ===
    core: getEnv('VITE_CORE_SERVICE_URL', '/api/core'),
    jaeger: getEnv('VITE_JAEGER_SERVICE_URL', 'http://localhost:14268'),
  },
  features: {
    debugMode: getEnvBool('VITEEnableDebugMode', false),
    hotReload: getEnvBool('VITE_ENABLE_HOT_RELOAD', false),
    apiDocs: getEnvBool('VITE_ENABLE_API_DOCS', false),
    oauthGithub: getEnvBool('VITE_OAUTH_GITHUB_ENABLED', false),
    oauthGoogle: getEnvBool('VITE_OAUTH_GOOGLE_ENABLED', false),
    darkMode: getEnvBool('VITE_ENABLE_DARK_MODE', false),
  },
  upload: {
    maxSize: getEnvNumber('VITE_MAX_UPLOAD_SIZE', 104857600),
    allowedTypes: getEnv('VITE_ALLOWED_FILE_TYPES', '')?.split(',') || [],
  },
  logging: {
    level: getEnv('VITELogLevel', 'info'),
    errorTracking: getEnvBool('VITE_ENABLE_ERROR_TRACKING', false),
  },
  theme: {
    default: getEnv('VITE_DEFAULT_THEME', 'light') as 'light' | 'dark',
    enableDarkMode: getEnvBool('VITE_ENABLE_DARK_MODE', false),
  },
  i18n: {
    defaultLocale: getEnv('VITE_DEFAULT_LOCALE', 'zh-CN'),
    fallbackLocale: getEnv('VITE_FALLBACK_LOCALE', 'en-US'),
    supportedLocales: getEnv('VITE_SUPPORTED_LOCALES', 'zh-CN,en-US')?.split(',') || [
      'zh-CN',
      'en-US',
    ],
  },
  analytics: {
    enabled: getEnvBool('VITE_ENABLE_ANALYTICS', false),
    id: getEnv('VITE_ANALYTICS_ID', ''),
  },
  security: {
    csrfTokenUrl: getEnv('VITE_CSRF_TOKEN_URL', '/api/csrf-token'),
    sessionTimeout: getEnvNumber('VITE_SESSION_TIMEOUT', 120),
  },
  thirdParty: {
    sentryDsn: getEnv('VITE_SENTRY_DSN', ''),
    gaTrackingId: getEnv('VITE_GA_TRACKING_ID', ''),
    amapKey: getEnv('VITE_AMAP_API_KEY', ''),
  },
};

export default config;

export function isProduction(): boolean {
  return getEnvBool('PROD', false);
}

export function isDevelopment(): boolean {
  return getEnvBool('DEV', true);
}
