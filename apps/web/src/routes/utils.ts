import type { ComponentType, LazyExoticComponent, ReactElement } from 'react';
import React from 'react';
import i18n from '@/i18n';
import {
  clearChunkReloadFlag,
  deriveChunkIdentity,
  isChunkLoadError,
  reloadOnceForChunkError,
} from '@/utils/chunkReload';

// 兼容既有单测与外部引用：chunk 识别 / 冷却刷新的实现已抽到 @/utils/chunkReload。
export { isChunkLoadError, reloadOnceForChunkError } from '@/utils/chunkReload';

const MAX_RETRIES = 3;
const RETRY_DELAY_MS = 1000;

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

export function lazyWithRetry<T extends ComponentType<Record<string, unknown>>>(
  factory: () => Promise<{ default: T }>,
  moduleName?: string
): LazyExoticComponent<T> {
  return React.lazy(async () => {
    let lastError: Error | null = null;
    let lastAttempt = 0;
    for (let attempt = 1; attempt <= MAX_RETRIES; attempt++) {
      lastAttempt = attempt;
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
        // chunk 404 是确定性失败：资源已随发版删除，重试同一 URL 不会恢复，
        // 立即跳出重试循环走整页刷新，别白等 1+2+3 秒退避。
        if (isChunkLoadError(lastError)) {
          break;
        }
        if (attempt < MAX_RETRIES) {
          await new Promise((resolve) => setTimeout(resolve, RETRY_DELAY_MS * attempt));
        }
      }
    }
    logError(
      `[Lazy Load] Component ${moduleName || 'unknown'} failed after ${lastAttempt} attempt(s)`
    );
    const chunkIdentity = moduleName || deriveChunkIdentity(lastError);
    if (isChunkLoadError(lastError) && reloadOnceForChunkError(chunkIdentity)) {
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
        const chunkIdentity = moduleName || deriveChunkIdentity(err);
        if (isChunkLoadError(err) && reloadOnceForChunkError(chunkIdentity)) {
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
