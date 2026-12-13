import type { ComponentType, LazyExoticComponent, ReactElement } from 'react';
import React from 'react';
import i18n from '@/i18n';

const MAX_RETRIES = 3;
const RETRY_DELAY_MS = 1000;
// chunk 加载失败后整页刷新的冷却期：同一模块在冷却期内只刷一次，
// 避免资源真的坏掉时反复刷新把用户锁死。
const CHUNK_RELOAD_COOLDOWN_MS = 10 * 60 * 1000;
const CHUNK_RELOAD_KEY_PREFIX = 'topems:chunk-reload:';

// 内联简单错误组件，避免导入 ErrorPage 导致循环依赖
// 使用 React.createElement 避免在 .ts 文件中使用 JSX
const SimpleErrorPage: React.FC = () =>
  React.createElement(
    'div',
    { style: { padding: 24, textAlign: 'center' } },
    React.createElement('h2', null, i18n.t('routes.utils.lazy_load_failed')),
    React.createElement(
      'button',
      {
        type: 'button',
        onClick: () => window.location.reload(),
        style: { marginTop: 8, cursor: 'pointer' },
      },
      i18n.t('routes.utils.lazy_refresh_retry')
    )
  );

// 简单日志函数，避免导入 logger 导致循环依赖
const logError = (message: string, ...args: unknown[]) => {
  console.error(message, ...args);
};

// 发布换版会覆盖 /assets，浏览器里跑着旧页面的会话再懒加载旧 chunk 就只剩 404。
// 这种失败重试再多也没用（资源已经不在了），只能整页刷新换到新版资源图。
const CHUNK_ERROR_PATTERNS = [
  /failed to fetch dynamically imported module/i,
  /error loading dynamically imported module/i,
  /importing a module script failed/i,
  /loading chunk \d+ failed/i,
  /chunkloaderror/i,
  /unable to preload css/i,
];

// 有的库抛的是普通对象而不是 Error，统一把 message 抠出来判断
const readErrorMessage = (error: unknown): string => {
  if (typeof error === 'string') {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  if (error && typeof error === 'object' && 'message' in error) {
    const { message } = error as { message?: unknown };
    return message == null ? '' : String(message);
  }
  return '';
};

export const isChunkLoadError = (error: unknown): boolean => {
  const message = readErrorMessage(error);
  return message !== '' && CHUNK_ERROR_PATTERNS.some((pattern) => pattern.test(message));
};

const chunkReloadKey = (moduleName?: string) =>
  `${CHUNK_RELOAD_KEY_PREFIX}${moduleName || 'unknown'}`;

const clearChunkReloadFlag = (moduleName?: string) => {
  try {
    window.sessionStorage.removeItem(chunkReloadKey(moduleName));
  } catch {
    return;
  }
};

/**
 * chunk 加载失败时整页刷新一次，让浏览器重新取 index.html 和新的资源图。
 * 返回是否真的触发了刷新；同一模块在冷却期内重复调用不会再次刷新。
 * 加载成功后会清掉标记，所以下一次发版还能再救一次。
 */
export const reloadOnceForChunkError = (
  moduleName?: string,
  activate: () => void = () => window.location.reload()
): boolean => {
  if (typeof window === 'undefined') {
    return false;
  }
  const key = chunkReloadKey(moduleName);
  try {
    const last = Number(window.sessionStorage.getItem(key) || 0);
    if (last && Date.now() - last < CHUNK_RELOAD_COOLDOWN_MS) {
      return false;
    }
    window.sessionStorage.setItem(key, String(Date.now()));
  } catch {
    return false;
  }
  activate();
  return true;
};

export function lazyWithRetry<T extends ComponentType<Record<string, unknown>>>(
  factory: () => Promise<{ default: T }>,
  moduleName?: string
): LazyExoticComponent<T> {
  return React.lazy(async () => {
    let lastError: Error | null = null;
    for (let attempt = 1; attempt <= MAX_RETRIES; attempt++) {
      try {
        const loaded = await factory();
        clearChunkReloadFlag(moduleName);
        return loaded;
      } catch (error: unknown) {
        lastError = error instanceof Error ? error : new Error(String(error));
        logError(
          `[Lazy Load] Failed to load component ${moduleName || 'unknown'} (attempt ${attempt}/${
            MAX_RETRIES
          }):`,
          lastError.message
        );
        if (attempt < MAX_RETRIES) {
          await new Promise((resolve) => setTimeout(resolve, RETRY_DELAY_MS * attempt));
        }
      }
    }
    logError(
      `[Lazy Load] Component ${moduleName || 'unknown'} failed after ${MAX_RETRIES} retries`
    );
    if (isChunkLoadError(lastError) && reloadOnceForChunkError(moduleName)) {
      // 正在整页刷新，保持挂起，别先闪一下错误占位页
      return new Promise<{ default: T }>(() => undefined);
    }
    return { default: SimpleErrorPage as unknown as T };
  });
}

export const createSafeLazy = () => {
  return <T extends ComponentType<Record<string, unknown>>>(
    factory: () => Promise<{ default: T }>,
    moduleName?: string
  ): LazyExoticComponent<T> => {
    return React.lazy(async () => {
      try {
        const result = await factory();
        clearChunkReloadFlag(moduleName);
        return result;
      } catch (error: unknown) {
        const err = error instanceof Error ? error : new Error(String(error));
        logError(`[Safe Lazy] Failed to load component ${moduleName || 'unknown'}:`, err.message);
        if (isChunkLoadError(err) && reloadOnceForChunkError(moduleName)) {
          return new Promise<{ default: T }>(() => undefined);
        }
        return { default: SimpleErrorPage as unknown as T };
      }
    });
  };
};

export interface RouteConfig {
  path: string;
  element: ReactElement | LazyExoticComponent<ComponentType<Record<string, unknown>>>;
  requiredPermissions?: string[];
  module?: string;
  action?: 'read' | 'write' | 'update' | 'delete' | 'admin';
}
