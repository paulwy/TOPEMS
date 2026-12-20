import type {
  AxiosInstance,
  AxiosResponse,
  AxiosRequestConfig,
  InternalAxiosRequestConfig,
} from 'axios';
import i18n from '@/i18n';
import axios from 'axios';
import config, { isProduction, isDevelopment } from '../config/runtime';
import { EDGE_TOLERANT_TIMEOUT_MS, isNavigationEndpoint } from '../config/edgeTimeout';
import { deploymentConfig } from '../config/deployment';
import { createLogger, apiLogger } from '../utils/logger';
import { useNotificationStore } from '@/store/notificationStore';
import { API_TIMEOUT } from '@topems/tokens';
import type {
  ApiResponse as SharedApiResponse,
  PaginatedResponse as SharedPaginatedResponse,
} from '@topems/shared-types';
import {
  csrfRequestInterceptor,
  csrfResponseInterceptor,
  initCsrfProtection,
} from '@/components/security';
import { injectTraceContext } from '@/utils/telemetry';
import { serializeParams } from '@topems/api-client';
import { cleanEmptyOptionalFields } from '@/utils/payloadCleaner';
import { getCurrentTraceId, getCurrentSpanId, startTrace } from '@/utils/tracing';

import { handleApiError, type AppError } from '../utils/errors';

const logger = createLogger('ApiClient');

export type ApiResponse<T = unknown> = SharedApiResponse<T>;

/**
 * 断言后端业务成功，失败即抛出（供 react-query `mutationFn` 走 `onError`）。
 *
 * 后端以 **HTTP 200 + `success:false`** 表达业务失败（权限不足、状态冲突、未实现等）；
 * 不判 `success` 直接把 200 当成功，界面就会「假成功」——提示成功而数据未变。
 * HTTP 4xx/5xx 已由 axios 拦截器 reject，无需在此重复判断。
 */
export function assertApiSuccess(
  res: { success?: boolean; message?: string; code?: string | number } | null | undefined
): void {
  if (res && res.success === false) {
    const error = new Error(res.message || 'request failed') as Error & { code?: string | number };
    error.code = res.code;
    throw error;
  }
}
export type PaginatedResponse<T = unknown> = SharedPaginatedResponse<T>;
export type { PaginatedResult } from '@topems/shared-types';
/**
 * 宽松的列表响应类型（4 字段，无 total_pages/camelCase 双写要求）。
 * 历史：apps 里有 WMS/mobile 两处本地定义，统一后统一走这里。
 */
export type ListResponse<T> = {
  items: T[];
  total: number;
  page: number;
  page_size: number;
};

export interface PaginationParams {
  page?: number;
  pageSize?: number;
  page_size?: number;
  search?: string;
}

// 该 HTTP 客户端被大量 API 模块以不传泛型的方式调用（直接返回值断言为具体 ApiResponse<T>），
// 方法的泛型默认值必须保持宽松以兼容这些调用点；此处有意保留 any 默认值。
/* eslint-disable @typescript-eslint/no-explicit-any */
type TypedAxiosInstance = Omit<AxiosInstance, 'get' | 'post' | 'put' | 'patch' | 'delete'> & {
  defaults: { baseURL?: string };
  get<T = any, R = ApiResponse<T>, D = any>(
    url: string,
    config?: AxiosRequestConfig<D>
  ): Promise<R>;
  post<T = any, R = ApiResponse<T>, D = any>(
    url: string,
    data?: D,
    config?: AxiosRequestConfig<D>
  ): Promise<R>;
  put<T = any, R = ApiResponse<T>, D = any>(
    url: string,
    data?: D,
    config?: AxiosRequestConfig<D>
  ): Promise<R>;
  patch<T = any, R = ApiResponse<T>, D = any>(
    url: string,
    data?: D,
    config?: AxiosRequestConfig<D>
  ): Promise<R>;
  delete<T = any, R = ApiResponse<T>, D = any>(
    url: string,
    config?: AxiosRequestConfig<D>
  ): Promise<R>;
};

interface TimeoutError {
  code?: string;
  message?: string;
  response?: {
    statusText?: string;
    status?: number;
  };
}

const API_RETRY_CONFIG = {
  MAX_RETRIES: 2,
  BASE_DELAY: 500,
  MAX_DELAY: 3000,
  MAX_TOTAL_WAIT: 10000,
} as const;

const isTimeoutError = (error: TimeoutError): boolean => {
  return (
    error.code === 'ECONNABORTED' ||
    (error.response?.statusText || '').toLowerCase() === 'timeout' ||
    (error.message || '').includes('timeout')
  );
};

const isNetworkError = (error: TimeoutError): boolean => {
  return !error.response || error.code === 'ERR_NETWORK';
};

const isServiceUnavailable = (error: TimeoutError): boolean => {
  return error.response?.status === 503;
};

const calculateRetryDelay = (retries: number): number => {
  const delay = API_RETRY_CONFIG.BASE_DELAY * Math.pow(2, retries);
  const jitter = Math.random() * 200 - 100;
  return Math.min(delay + jitter, API_RETRY_CONFIG.MAX_DELAY);
};

/**
 * 幂等方法白名单：只有这些方法在 5xx / 网络错误后自动重试是安全的。
 * POST 不重试——服务端可能已经落库再返回 500，重试会造出两条记录
 *（合同/客户等新建接口实测就是这么重复提交的）。
 */
const IDEMPOTENT_METHODS = new Set(['get', 'head', 'options', 'put', 'delete']);

const shouldRetry = (
  error: TimeoutError,
  retries: number,
  startTime: number,
  method?: string
): boolean => {
  if (retries >= API_RETRY_CONFIG.MAX_RETRIES) return false;

  const elapsed = Date.now() - startTime;
  if (elapsed >= API_RETRY_CONFIG.MAX_TOTAL_WAIT) return false;

  if (isServiceUnavailable(error)) return false;

  // 写请求可能已生效，自动重试会造成重复数据；失败直接交给页面提示。
  if (!IDEMPOTENT_METHODS.has((method || 'get').toLowerCase())) return false;

  return (
    isTimeoutError(error) ||
    isNetworkError(error) ||
    (error.response?.status !== undefined && error.response.status >= 500)
  );
};

const handleTimeoutError = (url: string): void => {
  logger.error(`Request timeout: ${url}`);
};

const handleNetworkError = (url: string): void => {
  logger.error(`Network error: ${url}`);
};

const handleServiceUnavailable = (url: string): void => {
  logger.warn(`Service unavailable: ${url}, skipping retries`);
};

const handleAuthError = (): void => {
  if (localStorage.getItem('token')) {
    // 开发模式下通过 URL 注入的测试身份仅用于 UI 验证，后端未就绪时避免 401 触发登出
    if (isDevelopment() && localStorage.getItem('dev_auth_bypass')) {
      logger.warn('Dev auth bypass active: skipping logout on 401');
      return;
    }
    logger.warn('Unauthorized, clearing invalid token');
    localStorage.removeItem('token');
    localStorage.removeItem('user');
    localStorage.removeItem('roles');
    localStorage.removeItem('permissions');
    localStorage.removeItem('dev_auth_bypass');
    apiClient.clearAuthToken();
    window.dispatchEvent(new CustomEvent('auth:unauthorized'));
  }
};

const PUBLIC_API_PATTERNS = [
  '/health',
  '/auth/login',
  '/auth/register',
  '/auth/refresh',
  '/auth/forgot-password',
  '/auth/reset-password',
];

const isPublicPath = (url: string): boolean => {
  return PUBLIC_API_PATTERNS.some((p) => url === p || url.endsWith(p));
};

// Notification 只读接口（GET /notifications/*）：
// - GlobalLayout 在用户未登录时就会调用（未读角标、通知列表）。
// - 后端路由要求 Extension<Claims>，无 token 时返回 401，Axios 会在浏览器控制台
//   打印完整错误堆栈，既干扰调试也制造“前端报错”的用户感知。
// - 这里声明这些路径在缺 token / 401 时应降级为默认空数据，而不是 reject / 抛错。
// 匹配模式：相对路径（不含 baseURL），与 apiClient.notification.get('/notifications/...') 对齐。
const NOTIFICATION_READ_GRACE_PATHS: readonly RegExp[] = [
  /^\/notifications\/unread-count(?:\?.*)?$/,
  /^\/notifications\/unread(?:\?.*)?$/,
  /^\/notifications(?:\?.*)?$/,
  /^\/notifications\/stats\/me(?:\?.*)?$/,
  /^\/notifications\/archived(?:\?.*)?$/,
];

// GIS 只读查询接口（GET /maps、/devices、/pipelines 等）：
// - 后端查询路由已迁入认证组（要求 Extension<Claims>），无 token / token 失效时返回 401。
// - 未登录或开发测试身份（dev_auth_bypass）访问 gis 页面时，不应因 401 触发登出或页面报错，
//   这里声明这些路径在 401 时应降级为默认空数据，而不是 reject / 抛错。
// 匹配模式：相对路径（不含 baseURL），与 apiClient.gis.get('/maps') 等调用对齐。
const GIS_READ_GRACE_PATHS: readonly RegExp[] = [
  /^\/maps(?:\/|$|\?)/,
  /^\/maps\/[0-9a-f-]+\/layers(?:\?|$)/,
  /^\/factory-maps(?:\/|$|\?)/,
  /^\/device-locations(?:\/|$|\?)/,
  /^\/pipelines(?:\/|$|\?)/,
  /^\/warehouse-locations(?:\/|$|\?)/,
  /^\/location-photos(?:\/|$|\?)/,
  /^\/map-markers(?:\/|$|\?)/,
  /^\/geodata(?:\/|$|\?)/,
  /^\/locations(?:\/|$|\?)/,
  /^\/devices(?:\/|$|\?)/,
  /^\/statistics(?:\/|$|\?)/,
  /^\/search(?:\?|$)/,
  /^\/geojson\/export(?:\?|$)/,
  /^\/business-locations(?:\/|$|\?)/,
];

const isGisGraceRead = (
  method: string | undefined,
  url: string,
  baseURL: string | undefined
): boolean => {
  if ((method || 'GET').toUpperCase() !== 'GET') return false;
  // 仅对 gis 子客户端生效：baseURL 以 /api/gis 结尾
  if (!baseURL || !baseURL.endsWith('/api/gis')) return false;
  return GIS_READ_GRACE_PATHS.some((re) => re.test(url));
};

const gisGraceFallback = (): ApiResponse => ({
  code: 0,
  success: true,
  data: {},
  message: 'Skipped (no auth token)',
  timestamp: Date.now(),
});

const isNotificationGraceRead = (
  method: string | undefined,
  url: string,
  baseURL: string | undefined
): boolean => {
  if ((method || 'GET').toUpperCase() !== 'GET') return false;
  // 仅对 notification 子客户端生效：baseURL 以 /api/communication/notification 结尾
  if (!baseURL || !baseURL.endsWith('/api/communication/notification')) return false;
  return NOTIFICATION_READ_GRACE_PATHS.some((re) => re.test(url));
};

/// Plugin marketplace：可选功能（V64 收敛共享 client 后语义保留）——
/// 401 仅静默 reject，不触发全局登出/清 token（插件市场不可用时降级而非登出）
const isPluginMarketplaceRequest = (url: string): boolean => url.startsWith('/api/plugin/');

const buildNotificationGraceFallback = (
  relativeUrl: string,
  pageParam: unknown,
  pageSizeParam: unknown
): ApiResponse => {
  const page = typeof pageParam === 'number' ? pageParam : Number(pageParam) || 1;
  const pageSize = typeof pageSizeParam === 'number' ? pageSizeParam : Number(pageSizeParam) || 20;
  // unread-count: number
  if (relativeUrl.startsWith('/notifications/unread-count')) {
    return {
      code: 0,
      success: true,
      data: 0,
      message: 'Skipped (no auth token)',
      timestamp: Date.now(),
    };
  }
  // unread: Notification[]
  if (relativeUrl.startsWith('/notifications/unread')) {
    return {
      code: 0,
      success: true,
      data: [],
      message: 'Skipped (no auth token)',
      timestamp: Date.now(),
    };
  }
  // stats/me: object, 返回空
  if (relativeUrl.includes('/stats/me')) {
    return {
      code: 0,
      success: true,
      data: { unread: 0, total: 0, today: 0 },
      message: 'Skipped (no auth token)',
      timestamp: Date.now(),
    };
  }
  // archived / notifications list: paginated
  return {
    code: 0,
    success: true,
    data: {
      notifications: [],
      total: 0,
      page,
      page_size: pageSize,
      unread_count: 0,
    },
    message: 'Skipped (no auth token)',
    timestamp: Date.now(),
  };
};

/**
 * 从 422 响应体提取可读校验错误信息。
 * 兼容：纯文本（axum 默认 "Failed to deserialize the JSON body: ..."）、
 * { message } / { error } / { detail } / { errors: [{ msg }] } 等常见形状。
 */
function extractValidationMessage(data: unknown): string | undefined {
  if (typeof data === 'string') {
    const trimmed = data.trim();
    return trimmed || undefined;
  }
  if (data && typeof data === 'object') {
    const obj = data as Record<string, unknown>;
    if (typeof obj.message === 'string' && obj.message.trim()) return obj.message.trim();
    if (typeof obj.error === 'string' && obj.error.trim()) return obj.error.trim();
    if (typeof obj.detail === 'string' && obj.detail.trim()) return obj.detail.trim();
    const errors = obj.errors;
    if (Array.isArray(errors) && errors.length > 0) {
      const first = errors[0] as { msg?: string; message?: string } | undefined;
      const msg = first?.msg || first?.message;
      if (typeof msg === 'string' && msg.trim()) return msg.trim();
    }
  }
  return undefined;
}

/**
 * 是否为 axum/serde 的反序列化错误串（英文技术细节，不能直接展示给用户）。
 */
function isDeserializationError(message: string): boolean {
  return /failed to deserialize|missing field|invalid type|unknown variant/i.test(message);
}

interface CreateAxiosClientOptions {
  baseURL: string;
  timeout?: number;
  withCsrf?: boolean;
  returnData?: boolean;
  /**
   * FE-17 阶段 2（FE-18 收敛）：query 键名 camelCase→snake_case 转换（pageSize→page_size）。
   * 已全量放开（后端 serde 契约全 snake_case）。回滚：改回 false 或按服务白名单。
   */
  snakeCaseParams?: boolean;
}

const createAxiosClient = ({
  baseURL,
  timeout = config.api.timeout,
  withCsrf = true,
  returnData = true,
  snakeCaseParams = true,
}: CreateAxiosClientOptions): AxiosInstance => {
  const client = axios.create({
    baseURL,
    timeout,
    // #18：HttpOnly Cookie 迁移——跨域请求携带 Cookie（后端 CORS allow_credentials 已开启）
    withCredentials: true,
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/json',
    },
    paramsSerializer: {
      serialize: (params: Record<string, unknown>) => serializeParams(params, { snakeCaseParams }),
    },
  });

  // F-21：超时/网络最终失败后，弹一次带“重试”按钮的 toast（同接口 30s 内只提示一次，避免刷屏）
  const TIMEOUT_TOAST_WINDOW = 30_000;
  const recentTimeoutToastAt = new Map<string, number>();
  const notifyTimeoutRetry = (failedConfig: AxiosRequestConfig | undefined, key: string): void => {
    if (!failedConfig) return;
    const last = recentTimeoutToastAt.get(key) ?? 0;
    if (Date.now() - last < TIMEOUT_TOAST_WINDOW) return;
    recentTimeoutToastAt.set(key, Date.now());

    const timeoutMs = Number(failedConfig.timeout) || 15_000;
    useNotificationStore.getState().addNotification({
      type: 'warning',
      title: '请求超时',
      message: `接口 ${Math.round(timeoutMs / 1000)}s 未返回，已自动重试仍失败。可手动重试，或稍后再试。`,
      duration: 10_000,
      action: {
        label: '重试',
        onClick: () => {
          const retryConfig: AxiosRequestConfig = {
            ...failedConfig,
            headers: { ...(failedConfig.headers || {}), 'X-Retry-Count': 0 },
            timeout: timeoutMs,
          };
          void client.request(retryConfig).catch(() => undefined);
        },
      },
    });
  };

  client.interceptors.request.use(
    (requestConfig: InternalAxiosRequestConfig) => {
      const token = localStorage.getItem('token');
      // 防御：忽略 alg:none 伪 JWT（旧 dev 注入器遗留的 `{header}.{payload}.` token），
      // 后端 jsonwebtoken 拒绝 none 算法并返回 401；此类 token 视为未登录。
      const isNoneAlgToken = (t: string): boolean => {
        try {
          const [h] = t.split('.');
          const header = JSON.parse(atob(h.replace(/-/g, '+').replace(/_/g, '/')));
          return header?.alg === 'none';
        } catch {
          return false;
        }
      };
      const effectiveToken = token && !isNoneAlgToken(token) ? token : null;
      const url = requestConfig.url || '';
      const requestBaseURL = requestConfig.baseURL || '';
      const fullUrl = `${requestBaseURL}${url}`;

      apiLogger.info(
        `${i18n.t('shared.client.1_0')}${requestConfig.method?.toUpperCase()} ${fullUrl}`,
        {
          hasToken: !!effectiveToken,
          tokenLength: effectiveToken?.length || 0,
          hasAuthHeader: !!requestConfig.headers['Authorization'],
          isPublicPath: isPublicPath(url),
          timestamp: new Date().toISOString(),
        }
      );

      if (isDevelopment()) {
        apiLogger.debug(`[API Request] ${requestConfig.method?.toUpperCase()} ${fullUrl}`, {
          url: fullUrl,
          method: requestConfig.method?.toUpperCase(),
          baseURL: requestBaseURL,
          tokenExists: !!effectiveToken,
          isPublicPath: isPublicPath(url),
          params: requestConfig.params,
          data: requestConfig.data
            ? JSON.stringify(requestConfig.data).length > 1000
              ? 'Truncated (over 1000 chars)'
              : requestConfig.data
            : undefined,
        });
      }

      // 导航类端点（/menus、/tenant/*/modules 等）走边缘链路尾部可达 5s+，
      // 沿用全局 5s 会把整页打成 `加载中`，这里统一放宽到 15s。
      if (isNavigationEndpoint(url)) {
        requestConfig.timeout = EDGE_TOLERANT_TIMEOUT_MS;
      }

      if (effectiveToken && !requestConfig.headers['Authorization'] && !isPublicPath(url)) {
        requestConfig.headers['Authorization'] = `Bearer ${effectiveToken}`;
      }

      // FE-17-3 后续：租户头统一注入（BFF /api/portal/graphql 等各处手动 token/tenant 收口至此）。
      // 优先当前登录租户（切换租户时写入 localStorage），回落部署默认租户；
      // 用 ??= 保证调用方显式设置的 x-tenant-id 优先，不被覆盖。
      requestConfig.headers['x-tenant-id'] ??=
        localStorage.getItem('current_tenant_id') || deploymentConfig.defaultTenantId;

      // 注入 Accept-Language，后端据此做字段级双语切换（en / zh-CN，其余回退 zh）
      const rawLang = (i18n.language || 'zh').toLowerCase();
      const normalizedLang = rawLang.startsWith('en')
        ? 'en'
        : rawLang.startsWith('zh') || rawLang.startsWith('cn')
          ? 'zh-CN'
          : 'zh-CN';
      requestConfig.headers['Accept-Language'] = normalizedLang;

      // S1 全站修复：写操作（POST/PUT/PATCH）请求体统一清洗空串外键/日期字段。
      // 后端 Option<Uuid>/Option<DateTime> 收到 "" 会 serde 反序列化失败 → 422；
      // 这里把未选择的外键/日期空串从 payload 中删除（undefined），避免整包 422。
      // 仅处理普通 JSON 对象；FormData/URLSearchParams/原始字符串等原样透传。
      const method = (requestConfig.method || '').toUpperCase();
      const bodyData = requestConfig.data;
      if (
        (method === 'POST' || method === 'PUT' || method === 'PATCH') &&
        bodyData !== null &&
        typeof bodyData === 'object' &&
        !(bodyData instanceof FormData) &&
        !(bodyData instanceof URLSearchParams) &&
        !ArrayBuffer.isView(bodyData)
      ) {
        requestConfig.data = cleanEmptyOptionalFields(bodyData);
      }

      // Notification 只读接口（GET /notifications/*）在缺 token 时本地短路返回空数据：
      // - 不发网络请求，避免触发后端 401；
      // - 不进入 reject 链路，避免 axios / xhr 在控制台打印 AxiosError 堆栈。
      if (!token && isNotificationGraceRead(requestConfig.method, url, requestBaseURL)) {
        const fallback = buildNotificationGraceFallback(
          url,
          requestConfig.params?.page,
          requestConfig.params?.page_size || requestConfig.params?.pageSize
        );
        apiLogger.debug(`[Notification Grace] Skip ${url} (no token), returning fallback`);
        // 通过自定义 adapter 直接返回成功响应，绕开真实网络请求和 xhr 错误回调
        requestConfig.adapter = () =>
          Promise.resolve({
            data: fallback,
            status: 200,
            statusText: 'OK',
            headers: { 'content-type': 'application/json' },
            config: requestConfig,
          });
        // CSRF 跳过（adapter 已短路）
        return requestConfig;
      }

      if (!requestConfig.headers['X-Request-Start']) {
        requestConfig.headers['X-Request-Start'] = Date.now().toString();
      }

      const traceHeaders = injectTraceContext();
      Object.entries(traceHeaders).forEach(([key, value]) => {
        requestConfig.headers[key] = value;
      });

      // 补充后端 request_context_middleware 期望的自定义 trace headers
      let traceId = getCurrentTraceId();
      let spanId = getCurrentSpanId();
      if (!traceId) {
        const ctx = startTrace();
        traceId = ctx.traceId;
        spanId = ctx.spanId;
      }
      requestConfig.headers['x-trace-id'] = traceId;
      requestConfig.headers['x-span-id'] = spanId || '';
      requestConfig.headers['x-request-id'] = traceId;

      if (withCsrf) {
        return csrfRequestInterceptor(requestConfig);
      }
      return requestConfig;
    },
    (error) => {
      const url = error.config?.url || '';
      const baseURL = error.config?.baseURL || '';
      apiLogger.error(`[API Request Error] ${baseURL}${url}`, {
        url: `${baseURL}${url}`,
        errorCode: error.code,
        errorMessage: error.message,
      });
      return Promise.reject(error);
    }
  );

  client.interceptors.response.use(
    (response: AxiosResponse) => {
      const url = response.config?.url || '';
      const baseURL = response.config?.baseURL || '';
      const fullUrl = `${baseURL}${url}`;

      if (isDevelopment()) {
        apiLogger.debug(`[API Response] ${response.status} ${fullUrl}`, {
          url: fullUrl,
          status: response.status,
          statusText: response.statusText,
          responseTime: response.headers?.['x-response-time'] || 'N/A',
          data: response.data
            ? JSON.stringify(response.data).length > 2000
              ? 'Truncated (over 2000 chars)'
              : response.data
            : undefined,
          headers: {
            'Content-Type': response.headers?.['content-type'],
            'x-response-time': response.headers?.['x-response-time'],
          },
        });
      }

      if (withCsrf) {
        csrfResponseInterceptor(response);
      }

      return returnData ? response.data : response;
    },
    async (error) => {
      const url = error.config?.url || '';
      const baseURL = error.config?.baseURL || '';
      const fullUrl = `${baseURL}${url}`;
      const retries = error.config?.headers?.['X-Retry-Count'] || 0;
      const errorStatus = error.response?.status;

      // V64 + V205 静默降级：开发环境下后端服务未就绪或用户未登录时
      // 产生大量 401/404/502/503，降级为 warn 避免控制台 ERROR 刷屏。
      // 401 = 未登录/登录已失效（登录页、demo 环境常见），404/502/503 = 服务未就绪。
      // 生产环境仍保持 error 级别以捕获真正的问题。
      const isDevEnv = isDevelopment();
      const isServiceDownOrUnauth =
        errorStatus === 401 || errorStatus === 404 || errorStatus === 502 || errorStatus === 503;
      const logLevel = isDevEnv && isServiceDownOrUnauth ? 'warn' : 'error';
      apiLogger[logLevel](
        `[API ${isDevEnv && isServiceDownOrUnauth ? 'Warn' : 'Error'}] ${errorStatus || 'N/A'} ${fullUrl}`,
        {
          url: fullUrl,
          method: error.config?.method?.toUpperCase(),
          status: error.response?.status,
          statusText: error.response?.statusText,
          errorCode: error.code,
          errorMessage: error.message,
          retries,
          responseData: error.response?.data
            ? JSON.stringify(error.response?.data).length > 2000
              ? 'Truncated (over 2000 chars)'
              : error.response?.data
            : undefined,
          responseHeaders: error.response?.headers,
          requestConfig: {
            url,
            baseURL,
            params: error.config?.params,
            data: error.config?.data
              ? JSON.stringify(error.config?.data).length > 1000
                ? 'Truncated (over 1000 chars)'
                : error.config?.data
              : undefined,
            headers: {
              Authorization: error.config?.headers?.['Authorization']
                ? 'Bearer [token]'
                : undefined,
            },
          },
        }
      );

      if (error.code === 'ERR_CANCELED' || error.name === 'AbortError') {
        logger.debug('Request was canceled or aborted:', url);
        return Promise.reject(error);
      }

      if (isTimeoutError(error)) {
        handleTimeoutError(url);
      }

      if (!error.response || error.code === 'ERR_NETWORK') {
        handleNetworkError(url);
      }

      if (error.response?.status === 503) {
        handleServiceUnavailable(url);
      }

      if (error.response?.status === 401) {
        // Notification 只读接口：401 不 reject（不打印堆栈），直接返回默认空数据
        if (isNotificationGraceRead(error.config?.method, url, baseURL)) {
          const fallback = buildNotificationGraceFallback(
            url,
            error.config?.params?.page,
            error.config?.params?.page_size || error.config?.params?.pageSize
          );
          apiLogger.debug(
            `[Notification Grace] 401 on ${fullUrl}, returning fallback instead of rejecting`
          );
          return returnData
            ? fallback
            : { data: fallback, status: 200, statusText: 'OK', headers: {}, config: error.config };
        }

        // GIS 只读查询接口：401 不 reject、不触发登出，降级为空数据（未登录/测试身份友好）
        if (isGisGraceRead(error.config?.method, url, baseURL)) {
          const fallback = gisGraceFallback();
          apiLogger.debug(
            `[GIS Grace] 401 on ${fullUrl}, returning empty fallback instead of rejecting`
          );
          return returnData
            ? fallback
            : { data: fallback, status: 200, statusText: 'OK', headers: {}, config: error.config };
        }

        // Plugin marketplace（收敛共享 client，2026-10-25）：可选功能，
        // 401 静默 reject 不触发登出（V64 语义保留）
        if (isPluginMarketplaceRequest(fullUrl)) {
          apiLogger.debug(`[Plugin Grace] 401 on ${fullUrl}, rejecting without logout`);
          return Promise.reject(error);
        }

        const currentPath = window.location.pathname;
        const tokenBefore = localStorage.getItem('token');
        const requestIsAuthPublicApi = isPublicPath(url);

        apiLogger.warn(`${i18n.t('shared.client.2401_1')}${fullUrl}`, {
          currentPath,
          hasTokenBeforeClear: !!tokenBefore,
          isUserOnLoginPage: currentPath === '/login' || currentPath === '/register',
          isRequestAuthPublicApi: requestIsAuthPublicApi,
          serverMessage: error.response?.data?.message || error.response?.statusText,
          willClearToken:
            !requestIsAuthPublicApi && currentPath !== '/login' && currentPath !== '/register',
          timestamp: new Date().toISOString(),
        });

        // 关键：如果请求本身是登录/注册/刷新/找回密码等认证公开API，
        // 返回 401 是正常业务失败（如密码错误），不应清除 token 或触发登出事件
        if (!requestIsAuthPublicApi && currentPath !== '/login' && currentPath !== '/register') {
          // #18 批 B：401 自动刷新重试（单次 + 单飞）——
          // access_token 过期而 HttpOnly Cookie 仍有效时，先刷新再重放原请求；
          // 刷新失败 / 已重试过 / 无 token 则走原有登出逻辑。
          const cfg = error.config as
            (InternalAxiosRequestConfig & { _authRetried?: boolean }) | undefined;
          if (tokenBefore && cfg && !cfg._authRetried) {
            const refreshed = await renewAuthTokenOnce();
            if (refreshed) {
              cfg._authRetried = true;
              cfg.headers.set('Authorization', `Bearer ${localStorage.getItem('token') ?? ''}`);
              apiLogger.info(`[Auth Retry] 401 → refresh ok, retrying ${fullUrl}`);
              return client.request(cfg);
            }
            apiLogger.warn(`[Auth Retry] 401 → refresh failed, logging out (${fullUrl})`);
          }
          handleAuthError();
        }

        // 401 可读化：登录/注册等公开接口的 401 是业务失败（如「用户名或密码错误」），
        // 这里透出后端 message，页面就不会再显示 "Request failed with status code 401"。
        const unauthorizedBody = error.response?.data as { message?: string } | undefined;
        const unauthorizedMsg = String(unauthorizedBody?.message || '').trim();
        if (unauthorizedMsg) {
          (error as unknown as { originalMessage?: string }).originalMessage =
            (error as unknown as { originalMessage?: string }).originalMessage || error.message;
          error.message = unauthorizedMsg;
        }
        return Promise.reject(error);
      }

      // S1 加固：422（请求体校验/反序列化失败，如空串 UUID、缺必填字段）给出可读错误，
      // 不再只抛 "Request failed with status code 422"。提取后端明细写入 error.message，
      // 供通用 CrudPage 等 onError 通知直接展示。
      if (error.response?.status === 422) {
        const detail = extractValidationMessage(error.response.data);
        if (detail) {
          (error as unknown as { originalMessage?: string }).originalMessage = error.message;
          // axum 反序列化失败是整段英文技术串（"Failed to deserialize the JSON body into
          // the target type: missing field `project_id` ..."），不能直接给用户看。
          // 这类错误一律换成中文可读文案，原文只留在 originalMessage 与日志里排查。
          error.message = isDeserializationError(detail)
            ? '提交的数据不完整或格式不正确，请检查必填项后重试'
            : detail;
        }
        apiLogger.warn(`[API 422] ${fullUrl} validation failed: ${detail || error.message}`);
      }

      // 404 / 403 / 400 可读化：详情页等直接把 error.message 渲染给用户，此前会露出
      // axios 原文 "Request failed with status code 404"。优先后端 message
      //（如「记录不存在」「请填写到货数量…」），缺失时给中文兜底。
      // 400 是后端业务校验（ValidationFailed）的常用状态码，透出后端文案后
      // 用户能看到"到底哪条规则没过"，而不是一句英文技术错误。
      const httpStatus = error.response?.status;
      if (httpStatus === 404 || httpStatus === 403 || httpStatus === 400 || httpStatus === 409) {
        const body = error.response?.data as { message?: string; error?: string } | undefined;
        const backendMsg = String(body?.message || body?.error || '').trim();
        // F-04：唯一约束冲突此前只露 "Request failed with status code 409"，
        // 用户看不出是编码/编号重复；后端未给文案时用中文兜底。
        const fallbackMsg =
          httpStatus === 404
            ? '记录不存在或已被删除'
            : httpStatus === 403
              ? '无权访问该记录'
              : httpStatus === 409
                ? '数据重复：编码/编号已存在，请更换后重试'
                : '请求未通过校验，请检查填写内容';
        (error as unknown as { originalMessage?: string }).originalMessage =
          (error as unknown as { originalMessage?: string }).originalMessage || error.message;
        error.message = backendMsg || fallbackMsg;
        apiLogger.warn(`[API ${httpStatus}] ${fullUrl} → ${error.message}`);
      }

      // 5xx 可读化：后端 500 的 message 常带 DB/内部细节（如「查询失败: ...」），直接渲染会
      // 把实现细节和英文技术串暴露给用户。除 503（已由 handleServiceUnavailable 单独提示）
      // 与 501（后端给的「未接入/未实现」是可读文案，直接透出）外，统一给可读兜底，
      // 原始 message 保留在 originalMessage 与日志里供排查。
      if (httpStatus === 501) {
        const body = error.response?.data as { message?: string } | undefined;
        const backendMsg = String(body?.message || '').trim();
        if (backendMsg) {
          (error as unknown as { originalMessage?: string }).originalMessage =
            (error as unknown as { originalMessage?: string }).originalMessage || error.message;
          error.message = backendMsg;
          apiLogger.warn(`[API 501] ${fullUrl} → ${error.message}`);
        }
      } else if (httpStatus !== undefined && httpStatus >= 500 && httpStatus !== 503) {
        (error as unknown as { originalMessage?: string }).originalMessage =
          (error as unknown as { originalMessage?: string }).originalMessage || error.message;
        error.message = String(i18n.t('shared.error_handler.k8'));
        apiLogger.warn(`[API ${httpStatus}] ${fullUrl} → ${error.message}`);
      }

      const startTime = Number(error.config?.headers?.['X-Request-Start']) || Date.now();

      if (shouldRetry(error, retries, startTime, error.config?.method)) {
        const delay = calculateRetryDelay(retries);
        logger.info(
          `Retrying request (${retries + 1}/${API_RETRY_CONFIG.MAX_RETRIES}): ${fullUrl}, delay: ${Math.round(delay)}ms`
        );

        await new Promise((resolve) => setTimeout(resolve, delay));

        const newConfig = { ...error.config };
        newConfig.headers = {
          ...newConfig.headers,
          'X-Retry-Count': retries + 1,
          'X-Request-Start': startTime,
        };

        return client(newConfig);
      }

      // F-21：自动重试也失败且是超时 → 给一次带“重试”的提示
      if (isTimeoutError(error)) {
        notifyTimeoutRetry(
          error.config,
          `${(error.config?.method || 'get').toUpperCase()} ${error.config?.url || ''}`
        );
      }

      const isHealthCheck = url.includes('/health');
      const isNotFound = error.response?.status === 404;
      const hasServiceUnavailable = error.response?.status === 503;
      const isServerError = error.response?.status === 500;

      if (
        isProduction() ||
        !(isHealthCheck || isNotFound || hasServiceUnavailable || isServerError)
      ) {
        logger.error('Response error:', error);
      }

      return Promise.reject(error);
    }
  );

  return client;
};

export const createBaseAxiosClient = (baseURL: string): AxiosInstance => {
  return createAxiosClient({ baseURL, withCsrf: false, returnData: false });
};

export const downloadBlob = async (
  serviceName: string,
  url: string,
  options?: { params?: Record<string, unknown>; timeout?: number }
): Promise<Blob> => {
  const serviceClient = apiClient.getClient(serviceName) as unknown as
    TypedAxiosInstance | undefined;
  if (!serviceClient) {
    // 第一参数必须是 clients 的 key（如 'rd' / 'lims' / 'erp'），传 baseURL 会走到这里
    throw new Error(`downloadBlob: unknown service "${serviceName}"`);
  }
  const response = await serviceClient.get(url, {
    responseType: 'blob' as const,
    params: options?.params,
    // P3-3：大报表/Excel 导出生成耗时远超全局 5s 超时，默认放宽到 120s（可按需覆盖）
    timeout: options?.timeout ?? 120_000,
    validateStatus: () => true,
  });

  const responseData = response as unknown as AxiosResponse<Blob>;
  const responseUrl = `${serviceClient.defaults.baseURL}${url}`;

  if (isDevelopment()) {
    apiLogger.debug(`[downloadBlob Response] ${responseData.status} ${responseUrl}`, {
      url: responseUrl,
      status: responseData.status,
      statusText: responseData.statusText,
      headers: {
        'Content-Type': responseData.headers?.['content-type'],
        'Content-Length': responseData.headers?.['content-length'],
      },
    });
  }

  if (responseData.status !== 200) {
    let errorMessage = `${i18n.t('shared.client.k2')}${responseData.status}`;
    if (responseData.data && typeof responseData.data.text === 'function') {
      const text = await responseData.data.text();
      if (isDevelopment()) {
        apiLogger.debug('downloadBlob - error response text:', text);
      }
      try {
        const json = JSON.parse(text);
        errorMessage = json.message || errorMessage;
      } catch {
        if (text.length < 100) {
          errorMessage = text;
        }
      }
    }
    throw new Error(errorMessage);
  }

  return responseData.data;
};

class ApiClient {
  private clients: Record<string, TypedAxiosInstance> = {};

  constructor() {
    initCsrfProtection();

    // FE-17/FE-18 灰度：query 键名 camelCase→snake_case 转换（pageSize→page_size）逐服务开关。
    // 回滚方式：把对应服务名从该集合移除即可（无需改其他端）。
    // 已逐服务取证后端 axum Query 分页结构：以下服务列表接口确实吃 page_size（snake_case 字段，
    // 或同时接受 page_size/pageSize 别名），开启后 pageSize→page_size 才能命中分页参数。
    // Kept off: gis (TrackingQuery uses limit, no page_size); plugin-registry (filter
    // structs unverified for camelCase keys); migration/aps/jaeger are not frontend services.
    // FE-17 阶段 2：已全量放开（836 行 snakeCaseParams: true），本集合保留作灰度历史与回滚名单。
    // eslint-disable-next-line @typescript-eslint/no-unused-vars
    const SNAKE_CASE_SERVICES = new Set([
      // 第一梯队（FE-18 已上线验证）
      'wms',
      // 第二梯队：共享 PaginationParams / ListQueryParams（snake_case 原生）
      'crm',
      'erp',
      'finance',
      'hrm',
      'scm',
      'tms',
      // 第二梯队：本地 Query struct 均为 pub page_size（snake_case 原生）
      'pdm',
      'ehs',
      'lims',
      'qms',
      'mes',
      'pm',
      'rd',
      'bi',
      'analytics', // bi 别名（同 /api/bi）
      'monitor',
      'portal',
      'search',
      'integration',
      'master-data',
      'mail',
      'im',
      'notification', // svc/communication NotificationQuery/ChannelQuery 均 page_size
      'ai',
      'flow',
      'workflow', // flow 别名
      'automation', // unified-core automation：page_size 原生 + pageSize_alt 双吃
      // Tier 3 (2026-10-17 full rollout): backend adapted or no pagination struct
      'mobile', // svc/mobile attendance/oa Query 已改 pub page_size（原生 snake_case）
      'ticket', // feedback_compat 已加 alias="page_size" 双吃
      'core', // unified-core tenant 分页 Query 已加 alias="page_size" 双吃
      'iam', // 无分页 Query struct，转换无操作
      'file',
      'doc',
    ]);

    Object.entries(config.services).forEach(([name, baseURL]) => {
      const timeout = name === 'ai' ? API_TIMEOUT.AI : config.api.timeout;
      const client = createAxiosClient({
        baseURL,
        timeout,
        // FE-17 阶段 2：全量放开 snakeCaseParams（后端 serde 契约全 snake_case）。
        // 回滚预案：改回 SNAKE_CASE_SERVICES.has(name) 并按服务白名单恢复灰度。
        snakeCaseParams: true,
      }) as unknown as TypedAxiosInstance;
      this.clients[name] = client;
    });
  }

  public getClient(name: string): TypedAxiosInstance {
    return this.clients[name];
  }

  get iam() {
    return this.clients.iam;
  }
  get doc() {
    return this.clients.doc;
  }
  get ai() {
    return this.clients.ai;
  }
  get workflow() {
    return this.clients.workflow;
  }
  get flow() {
    return this.clients.workflow;
  }
  get rd() {
    return this.clients.rd;
  }
  get lims() {
    return this.clients.lims;
  }
  get qms() {
    return this.clients.qms;
  }
  get ehs() {
    return this.clients.ehs;
  }
  get srm() {
    return this.clients.srm;
  }
  get pdm() {
    return this.clients.pdm;
  }
  get bi() {
    return this.clients.bi;
  }
  get gis() {
    return this.clients.gis;
  }
  get mobile() {
    return this.clients.mobile;
  }
  get im() {
    return this.clients.im;
  }
  get erp() {
    return this.clients.erp;
  }
  get integration() {
    return this.clients.integration;
  }
  get wms() {
    return this.clients.wms;
  }
  get tms() {
    return this.clients.tms;
  }
  get hrm() {
    return this.clients.hrm;
  }
  get crm() {
    return this.clients.crm;
  }
  get mes() {
    return this.clients.mes;
  }
  get pm() {
    return this.clients.pm;
  }
  get core() {
    return this.clients.core;
  }
  get file() {
    return this.clients.file;
  }
  get scm() {
    return this.clients.scm;
  }
  get finance() {
    return this.clients.finance;
  }
  get notification() {
    return this.clients.notification;
  }
  get mail() {
    return this.clients.mail;
  }
  get migration() {
    return this.clients.migration;
  }
  get monitor() {
    return this.clients.monitor;
  }
  /** 主数据域唯一访问点（键名带连字符，getter 提供点号访问） */
  get masterData() {
    return this.clients['master-data'];
  }
  get portal() {
    return this.clients.portal;
  }
  get search() {
    return this.clients.search;
  }
  get billing() {
    return this.clients.billing;
  }
  get ticket() {
    return this.clients.ticket;
  }
  get lowcode() {
    return this.clients.lowcode;
  }
  get automation() {
    return this.clients.automation;
  }

  /**
   * 插件注册与市场（键名带连字符，getter 提供点号访问）。
   *
   * P0/A2：`api/plugin/marketplace.ts` 此前用 createBaseAxiosClient 工厂自建实例（空基址），
   * 基址为空 → 依赖浏览器同源，跨环境（本地 3000 / nginx 8080 / 网关）行为不一致，
   * 且绕开 runtime 服务表，`check-api-domain-uniqueness` 只能 WARN。
   * 改为走统一客户端后：baseURL = `/api/plugin`（runtime.ts），CSRF / 401 语义 / 超时
   * 全部由同一工厂提供。调用方改用相对路径（`/marketplace`），拼接结果不变。
   */
  get pluginRegistry() {
    return this.clients['plugin-registry'];
  }

  async get<T = unknown>(url: string, config?: AxiosRequestConfig): Promise<ApiResponse<T>> {
    return this.clients.core.get<T>(url, config);
  }

  async post<T = unknown>(
    url: string,
    data?: unknown,
    config?: AxiosRequestConfig
  ): Promise<ApiResponse<T>> {
    return this.clients.core.post<T>(url, data, config);
  }

  async put<T = unknown>(
    url: string,
    data?: unknown,
    config?: AxiosRequestConfig
  ): Promise<ApiResponse<T>> {
    return this.clients.core.put<T>(url, data, config);
  }

  async patch<T = unknown>(
    url: string,
    data?: unknown,
    config?: AxiosRequestConfig
  ): Promise<ApiResponse<T>> {
    return this.clients.core.patch<T>(url, data, config);
  }

  async delete<T = unknown>(url: string, config?: AxiosRequestConfig): Promise<ApiResponse<T>> {
    return this.clients.core.delete<T>(url, config);
  }

  setAuthToken(token: string) {
    Object.values(this.clients).forEach((client) => {
      client.defaults.headers.common['Authorization'] = `Bearer ${token}`;
    });
  }

  clearAuthToken() {
    Object.values(this.clients).forEach((client) => {
      delete client.defaults.headers.common['Authorization'];
    });
  }

  getClients() {
    return this.clients;
  }
}

export const apiClient = new ApiClient();

// #18 批 B：401 自动刷新（单飞——并发 401 只触发一次 refresh；HttpOnly Cookie 模式，后端 cookie 优先）
let authRenewalPromise: Promise<boolean> | null = null;

const renewAuthTokenOnce = (): Promise<boolean> => {
  if (!authRenewalPromise) {
    authRenewalPromise = apiClient.iam
      .post<{ access_token: string }>('/auth/refresh')
      .then((r) => {
        const accessToken = r?.data?.access_token;
        if (r.success && accessToken) {
          localStorage.setItem('token', accessToken);
          apiClient.setAuthToken(accessToken);
          return true;
        }
        return false;
      })
      .catch(() => false)
      .finally(() => {
        authRenewalPromise = null;
      });
  }
  return authRenewalPromise;
};
export default apiClient;

// ============== Request utilities (merged from ./request.ts) ==============
const requestLogger = createLogger('request');

export interface RequestOptions {
  skipErrorHandler?: boolean;
  skipSuccessToast?: boolean;
  skipErrorToast?: boolean;
}

/**
 * 统一处理 API 响应
 */
export function handleResponse<T>(response: ApiResponse<T>, options?: RequestOptions): T {
  if (!response.success) {
    const error: AppError = {
      code: response.code,
      message: response.message,
      details: response.data,
    };

    if (!options?.skipErrorHandler) {
      requestLogger.error('API Error:', error);
      if (!options?.skipErrorToast) {
        throw error;
      }
    }

    throw error;
  }

  return response.data as T;
}

/**
 * 处理 API 错误
 */
export function handleRequestError(error: unknown): AppError {
  const appError = handleApiError(error);
  requestLogger.error('Request Error:', appError);
  return appError;
}

/**
 * 安全的 API 请求包装器
 */
export async function safeRequest<T>(
  requestFn: () => Promise<ApiResponse<T>>,
  options?: RequestOptions
): Promise<T | null> {
  try {
    const response = await requestFn();
    return handleResponse(response, options);
  } catch (error: unknown) {
    const appError = handleRequestError(error);
    if (!options?.skipErrorHandler) {
      throw appError;
    }
    return null;
  }
}

export interface PaginatedRequestParams {
  page?: number;
  page_size?: number;
  search?: string;
  [key: string]: unknown;
}

/**
 * 分页请求帮助函数
 */
export async function paginatedRequest<T>(
  requestFn: (
    _params: PaginatedRequestParams
  ) => Promise<ApiResponse<{ items: T[]; total: number; page: number; page_size: number }>>,
  params: PaginatedRequestParams = {}
): Promise<{ items: T[]; total: number; page: number; page_size: number }> {
  const response = await requestFn(params);

  if (!response.success) {
    const error = new Error(response.message) as Error & { code?: string | number };
    error.code = response.code;
    throw error;
  }

  return response.data as unknown as {
    items: T[];
    total: number;
    page: number;
    page_size: number;
  };
}
