import type React from 'react';
import { lazy, type ComponentType, type LazyExoticComponent } from 'react';
import { logger } from './logger';
import {
  clearChunkReloadFlag,
  deriveChunkIdentity,
  isChunkLoadError,
  reloadOnceForChunkError,
} from './chunkReload';

interface LazyOptions {
  fallback?: React.ReactNode;
  /**
   * 模块标识，用于 chunk 加载失败后的冷却刷新（sessionStorage 键）。
   * 不传时从错误文案里的 chunk 文件名尽力推导；都没有则归到 'unknown' 桶。
   */
  moduleName?: string;
}

export function createSafeLazy<T extends ComponentType<Record<string, unknown>>>(
  importFn: () => Promise<{ default: T }>,
  options: LazyOptions = {}
): LazyExoticComponent<T> {
  const { fallback = null, moduleName } = options;

  const LazyComponent = lazy(async () => {
    try {
      const module = await importFn();
      clearChunkReloadFlag(moduleName);
      return module as { default: T };
    } catch (error) {
      logger.error('[createSafeLazy] Failed to load component:', error);
      // 发布换版导致旧 chunk 404：整页刷新一次换新版资源图；冷却期内不重复刷。
      // 触发刷新时保持挂起，避免先闪一下 fallback（与 routes/utils 的 lazyWithRetry 一致）。
      const chunkIdentity = moduleName || deriveChunkIdentity(error);
      if (isChunkLoadError(error) && reloadOnceForChunkError(chunkIdentity)) {
        return new Promise<{ default: T }>(() => undefined);
      }
      return {
        default: () => fallback,
      } as unknown as { default: T };
    }
  });

  return LazyComponent;
}

export function lazyWithPreload<T extends ComponentType<Record<string, unknown>>>(
  importFn: () => Promise<{ default: T }>,
  options: LazyOptions = {}
): {
  lazy: LazyExoticComponent<T>;
  preload: () => Promise<{ default: T }>;
} {
  const LazyComponent = createSafeLazy(importFn, options);

  return {
    lazy: LazyComponent,
    preload: importFn,
  };
}
