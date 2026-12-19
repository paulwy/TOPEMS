/**
 * Type declarations for Workbox service worker globals
 */

interface ServiceWorkerGlobalScope {
  // eslint-disable-next-line @typescript-eslint/naming-convention -- workbox 注入的占位符常量名，构建期替换
  __WB_MANIFEST: Array<{
    url: string;
    revision?: string;
  }>;
}
