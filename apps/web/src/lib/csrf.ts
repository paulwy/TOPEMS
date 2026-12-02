/**
 * CSRF 拦截器 —— 装饰性，不是防护。
 *
 * 2026-11-30 实测：后端（`svc/**`）没有任何 CSRF 校验，`X-CSRF-Token` 既不校验也从不回传。
 * 本文件的 token 由 `localStorage` 本地随机生成（客户端自签），因此即便将来后端加了校验，
 * 这套链路也是可绕过的 —— 要么删除本机制，要么改为服务端下发 token。
 *
 * 当前真实的 CSRF 防线只有一处：`refresh_token` 的 HttpOnly Cookie 属性
 * （`Path=/; HttpOnly; SameSite=Lax`，见 `svc/unified-core/src/modules/iam/auth.rs::build_refresh_token_cookie`）。
 * 业务 API 走 `Authorization: Bearer`，浏览器跨站请求无法自动携带自定义 header，本就不适用 CSRF。
 *
 * 该防线由 `scripts/check-auth-cookie-hardening.mjs` 守住（SameSite=None 或属性缺失即 FAIL）。
 * 请勿把 `withCsrf` 当成安全依据。详见 `docs/audit/2026-11/遗留问题总清单-2026-11-30.md` §0.2。
 */

import type { AxiosRequestConfig, AxiosResponse } from 'axios';
import { getCsrfToken, initCsrfToken } from './security';

const CSRF_HEADER = 'X-CSRF-Token';
const CSRF_COOKIE_NAME = 'csrf_token';

export const csrfRequestInterceptor = <T extends AxiosRequestConfig>(config: T): T => {
  const token = getCsrfToken();

  if (token) {
    config.headers = config.headers || {};
    (config.headers as Record<string, string>)[CSRF_HEADER] = token;
  }

  return config;
};

export const csrfResponseInterceptor = (response: AxiosResponse): AxiosResponse => {
  const csrfToken = response.headers[CSRF_HEADER.toLowerCase()];

  if (csrfToken && typeof csrfToken === 'string') {
    const cookieValue = csrfToken;
    document.cookie = `${CSRF_COOKIE_NAME}=${cookieValue}; path=/; SameSite=Strict; Secure`;
  }

  return response;
};

export const initCsrfProtection = (): void => {
  initCsrfToken();
};
