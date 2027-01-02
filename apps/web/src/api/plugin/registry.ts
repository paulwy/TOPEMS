import axios from 'axios';
import { apiLogger } from '@/utils/logger';
import { PLUGIN_TIMEOUT } from '@topems/tokens';
import type { PluginRuntimeInfo, SuiteInfo } from './types';
import i18n from '@/i18n';
import { deploymentConfig } from '@/config/deployment';

export const getSuites = (): SuiteInfo[] => [
  {
    id: 'finance',
    code: 'finance',
    name: i18n.t('shared.registry.k0'),
    description: i18n.t('shared.registry.k1'),
    icon: 'DollarSign',
    plugins: ['finance'],
    category: 'finance',
    price_cents: 99900,
  },
  {
    id: 'hr',
    code: 'hr',
    name: i18n.t('shared.registry.k2'),
    description: i18n.t('shared.registry.k3'),
    icon: 'Users',
    plugins: ['hrm'],
    category: 'hr',
    price_cents: 79900,
  },
  {
    id: 'manufacturing',
    code: 'manufacturing',
    name: i18n.t('shared.registry.k4'),
    description: i18n.t('shared.registry.k5'),
    icon: 'Factory',
    plugins: ['mes', 'pdm', 'wms'],
    category: 'manufacturing',
    price_cents: 129900,
  },
  {
    id: 'quality',
    code: 'quality',
    name: i18n.t('shared.registry.k6'),
    description: i18n.t('shared.registry.k7'),
    icon: 'ShieldCheck',
    plugins: ['qms', 'lims', 'ehs'],
    category: 'quality',
    price_cents: 89900,
  },
  {
    id: 'supply',
    code: 'supply',
    name: i18n.t('shared.registry.k8'),
    description: i18n.t('shared.registry.k9'),
    icon: 'Truck',
    plugins: ['scm', 'srm'],
    category: 'supply',
    price_cents: 89900,
  },
  {
    id: 'crm',
    code: 'crm',
    name: i18n.t('shared.registry.k10'),
    description: i18n.t('shared.registry.k11'),
    icon: 'Target',
    plugins: ['crm', 'bi'],
    category: 'crm',
    price_cents: 69900,
  },
  {
    id: 'project',
    code: 'project',
    name: i18n.t('shared.registry.k12'),
    description: i18n.t('shared.registry.k13'),
    icon: 'FolderKanban',
    plugins: ['pm', 'rd'],
    category: 'project',
    price_cents: 79900,
  },
  {
    id: 'gis',
    code: 'gis',
    name: i18n.t('shared.registry.k14'),
    description: i18n.t('shared.registry.k15'),
    icon: 'Map',
    plugins: ['gis'],
    category: 'gis',
    price_cents: 59900,
  },
];

export const PLUGIN_SUITE_MAP: Record<string, string> = {
  finance: 'finance',
  hrm: 'hr',
  mes: 'manufacturing',
  pdm: 'manufacturing',
  wms: 'manufacturing',
  qms: 'quality',
  lims: 'quality',
  ehs: 'quality',
  scm: 'supply',
  srm: 'supply',
  crm: 'crm',
  bi: 'crm',
  pm: 'project',
  rd: 'project',
  gis: 'gis',
};

export const getPluginRegistry = (): Record<
  string,
  { url: string; port: number; name: string; icon: string }
> => ({
  workflow: {
    url: '/api/core/flow',
    port: 8000,
    name: i18n.t('shared.registry.k16'),
    icon: 'GitBranch',
  },
  erp: { url: '/api/erp', port: 8010, name: 'ERP', icon: 'Building2' },
  hrm: { url: '/api/hrm', port: 8020, name: i18n.t('shared.registry.k17'), icon: 'Users' },
  pm: { url: '/api/pm', port: 8023, name: i18n.t('shared.registry.k18'), icon: 'Target' },
  crm: { url: '/api/crm', port: 8029, name: i18n.t('shared.registry.k19'), icon: 'Users' },
  mes: { url: '/api/mes', port: 8030, name: i18n.t('shared.registry.k20'), icon: 'Factory' },
  pdm: { url: '/api/pdm', port: 8031, name: i18n.t('shared.registry.k21'), icon: 'Layers' },
  scm: { url: '/api/scm', port: 8040, name: i18n.t('shared.registry.k22'), icon: 'Truck' },
  wms: { url: '/api/wms', port: 8041, name: i18n.t('shared.registry.k23'), icon: 'Warehouse' },
  srm: { url: '/api/srm', port: 8042, name: i18n.t('shared.registry.k24'), icon: 'Handshake' },
  qms: { url: '/api/qms', port: 8050, name: i18n.t('shared.registry.k25'), icon: 'Shield' },
  lims: { url: '/api/lims', port: 8051, name: i18n.t('shared.registry.k26'), icon: 'FlaskConical' },
  ehs: { url: '/api/ehs', port: 8052, name: i18n.t('shared.registry.k27'), icon: 'Leaf' },
  rd: { url: '/api/rd', port: 8053, name: i18n.t('shared.registry.k28'), icon: 'FlaskRound' },
  bi: { url: '/api/bi', port: 8060, name: i18n.t('shared.registry.k29'), icon: 'BarChart3' },
  portal: {
    url: '/api/portal',
    port: 8063,
    name: i18n.t('shared.registry.k30'),
    icon: 'LayoutDashboard',
  },
  mobile: {
    url: '/api/mobile',
    port: 8070,
    name: i18n.t('shared.registry.k31'),
    icon: 'Smartphone',
  },
  gis: { url: '/api/gis', port: 8071, name: i18n.t('shared.registry.k32'), icon: 'Map' },
  integration: {
    url: '/api/integration',
    port: 8072,
    name: i18n.t('shared.registry.k33'),
    icon: 'Network',
  },
});

const runtimeAxios = axios.create({
  timeout: PLUGIN_TIMEOUT.DEFAULT,
});

runtimeAxios.interceptors.request.use((config) => {
  const token = localStorage.getItem('token');
  if (token && !config.headers['Authorization']) {
    config.headers['Authorization'] = `Bearer ${token}`;
  }
  const tenantId =
    localStorage.getItem('current_tenant_id') ||
    localStorage.getItem('tenant_id') ||
    deploymentConfig.defaultTenantId;
  if (!config.headers['X-Tenant-ID']) {
    config.headers['X-Tenant-ID'] = tenantId;
  }
  return config;
});

const HEALTH_PATH_OVERRIDES: Record<string, string> = {
  // BI 的 /health 会被业务路由当作 Unknown module: health；详细健康端点由 analytics 提供。
  bi: '/health/detailed',
};

const UNKNOWN_PROBE_THRESHOLD = 2;
const UNKNOWN_PROBE_COOLDOWN_MS = 5 * 60 * 1000;

const healthProbeState = {
  consecutiveUnknownRounds: 0,
  disabledUntil: 0,
};

export const resetPluginHealthProbeStateForTest = (): void => {
  healthProbeState.consecutiveUnknownRounds = 0;
  healthProbeState.disabledUntil = 0;
};

const getPluginHealthUrl = (code: string): string =>
  `/api/${code}${HEALTH_PATH_OVERRIDES[code] ?? '/health'}`;

interface ParsedPluginHealth {
  healthy: boolean;
  status?: string;
  unknown?: boolean;
}

const isHtmlResponse = (payload: unknown, contentType: string): boolean => {
  const normalizedContentType = contentType.toLowerCase();
  if (normalizedContentType.includes('text/html')) return true;
  return typeof payload === 'string' && payload.trimStart().startsWith('<');
};

const parsePluginHealthResponse = (payload: unknown, contentType: string): ParsedPluginHealth => {
  if (isHtmlResponse(payload, contentType)) {
    return { healthy: false, unknown: true };
  }

  let body: unknown = payload;
  if (typeof payload === 'string') {
    const trimmed = payload.trim();
    if (!trimmed) {
      return { healthy: false, unknown: true };
    }
    try {
      body = JSON.parse(trimmed);
    } catch {
      // text/plain 健康端点（如 Mobile Service OK）直接以非空文本表示存活。
      return { healthy: true, status: 'running' };
    }
  }

  if (!body || typeof body !== 'object') {
    return { healthy: false, unknown: true };
  }

  const envelope = body as {
    success?: boolean;
    status?: string;
    message?: string;
    data?: unknown;
  };
  if (envelope.success === false) {
    const data = envelope.data as { status?: string } | null | undefined;
    return {
      healthy: false,
      status: data?.status || envelope.status || 'unhealthy',
    };
  }

  const data = envelope.data;
  const dataStatus =
    typeof data === 'object' && data !== null && 'status' in data
      ? String((data as { status?: unknown }).status ?? '')
      : typeof data === 'string'
        ? data
        : '';
  const status = dataStatus || envelope.status || (envelope.message ? 'running' : undefined);

  if (status && /^(unhealthy|degraded|down|error|failed)$/i.test(status)) {
    return { healthy: false, status };
  }

  return { healthy: true, status: status || 'running' };
};

const buildFallbackPluginInfo = (code: string): PluginRuntimeInfo | null => {
  const config = getPluginRegistry()[code];
  if (!config) return null;

  const suiteCode = PLUGIN_SUITE_MAP[code];
  const suite = getSuites().find((item) => item.code === suiteCode);

  return {
    code,
    name: config.name,
    version: 'unknown',
    description: suite?.description ?? '',
    author: 'topems',
    category: suite?.category ?? 'platform',
    plugin_type: 'runtime',
    permissions: [],
  };
};

const fetchPluginInfo = async (code: string): Promise<PluginRuntimeInfo | null> => {
  const config = getPluginRegistry()[code];
  if (!config) return null;

  try {
    const response = await runtimeAxios.get(`/api/${code}/plugins/info`, {
      validateStatus: (status) => status < 500,
    });
    const contentType = String(response.headers?.['content-type'] ?? '');
    if (response.status === 200 && !isHtmlResponse(response.data, contentType)) {
      const payload = response.data as
        { data?: PluginRuntimeInfo } | PluginRuntimeInfo | null | undefined;
      const info =
        payload && typeof payload === 'object' && 'data' in payload && payload.data
          ? payload.data
          : (payload as PluginRuntimeInfo | null | undefined);
      if (info?.code) return info;
    }
  } catch (error: unknown) {
    const axiosError = error as { response?: { status?: number } };
    if (axiosError.response?.status !== 404) {
      apiLogger.warn(`Failed to fetch plugin info for ${code}:`, error);
    }
  }

  // 多数业务模块尚未挂载 /plugins/info；管理页仍需展示静态注册表中的模块行。
  return buildFallbackPluginInfo(code);
};

export const fetchAllPluginInfo = async (): Promise<PluginRuntimeInfo[]> => {
  const results = await Promise.allSettled(
    Object.keys(getPluginRegistry()).map((code) => fetchPluginInfo(code))
  );

  return results
    .filter(
      (r): r is PromiseFulfilledResult<PluginRuntimeInfo> =>
        r.status === 'fulfilled' && r.value !== null
    )
    .map((r) => r.value);
};

const checkPluginHealth = async (
  code: string
): Promise<{ healthy: boolean; status?: string; latency?: number; unknown?: boolean }> => {
  const config = getPluginRegistry()[code];
  if (!config) return { healthy: false };

  const startTime = Date.now();
  try {
    // 生产边缘只转发 /api/*；根级 /plugin-health/* 会落到 SPA fallback 并返回 HTML。
    // 各模块标准 /api/{code}/health 已在生产可达，插件专属 /plugins/health 仅部分服务挂载。
    const response = await runtimeAxios.get(getPluginHealthUrl(code));
    const latency = Date.now() - startTime;
    const contentType = String(response.headers?.['content-type'] ?? '');
    const parsed = parsePluginHealthResponse(response.data, contentType);
    return { ...parsed, latency };
  } catch (error: unknown) {
    const latency = Date.now() - startTime;
    const axiosError = error as { code?: string; response?: { status?: number } };
    if (axiosError.code === 'ECONNREFUSED' || axiosError.code === 'ENOTFOUND') {
      return { healthy: false, latency };
    }
    const status = axiosError.response?.status;
    if (status === 401 || status === 403 || status === 404) {
      // 鉴权/路由未接通时无法判定模块健康，按 unknown 处理，避免误报红色故障。
      return { healthy: false, latency, unknown: true };
    }
    return { healthy: false, latency };
  }
};

export type PluginHealthMap = Record<
  string,
  { healthy: boolean; status?: string; latency?: number }
>;

export interface CheckAllPluginsHealthOptions {
  force?: boolean;
}

export const checkAllPluginsHealth = async (
  options: CheckAllPluginsHealthOptions = {}
): Promise<PluginHealthMap> => {
  if (!options.force && Date.now() < healthProbeState.disabledUntil) {
    return {};
  }

  const results = await Promise.allSettled(
    Object.keys(getPluginRegistry()).map(async (code) => {
      const health = await checkPluginHealth(code);
      return { code, ...health };
    })
  );

  const healthMap: PluginHealthMap = {};
  let unknownCount = 0;
  let knownCount = 0;

  results.forEach((r) => {
    if (r.status !== 'fulfilled') {
      unknownCount += 1;
      return;
    }

    // unknown 项（探活链路未打通）不写入 map，前端拿不到值就不渲染状态点，
    // 避免把「无法判定」显示成红色故障。
    if (r.value.unknown) {
      unknownCount += 1;
      return;
    }

    knownCount += 1;
    healthMap[r.value.code] = {
      healthy: r.value.healthy,
      status: r.value.status,
      latency: r.value.latency,
    };
  });

  if (unknownCount > 0 && knownCount === 0) {
    healthProbeState.consecutiveUnknownRounds += 1;
    if (healthProbeState.consecutiveUnknownRounds >= UNKNOWN_PROBE_THRESHOLD) {
      healthProbeState.disabledUntil = Date.now() + UNKNOWN_PROBE_COOLDOWN_MS;
      apiLogger.warn(
        `Plugin health probes are unavailable for ${unknownCount} modules; ` +
          `skipping probes for ${Math.round(UNKNOWN_PROBE_COOLDOWN_MS / 60000)} minutes.`
      );
    } else {
      apiLogger.warn(
        `Plugin health probes returned HTML or unsupported responses for ${unknownCount} modules; ` +
          'will retry on the next polling round.'
      );
    }
  } else if (knownCount > 0) {
    healthProbeState.consecutiveUnknownRounds = 0;
    healthProbeState.disabledUntil = 0;
  }

  return healthMap;
};
