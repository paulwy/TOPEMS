/**
 * chunk 加载失败后的整页刷新兜底（routes/utils 与 utils/createSafeLazy 共用）。
 *
 * 背景：发布换版会覆盖 /assets，浏览器里跑着上一版页面的会话再懒加载旧 chunk 就只剩 404
 * （2026-12-13 生产 /oa/vehicles、/oa/meetings 实测）。重试同一 URL 没有意义，只能整页刷新
 * 换新版资源图。这里只负责「识别 chunk 错误 + 按模块冷却刷新」，不依赖 React / i18n，
 * 方便两套 lazy 实现与单测共用。
 */

// 同一模块在冷却期内只刷一次，避免资源真的坏掉时反复刷新把用户锁死。
// 注意这是刻意的权衡：10 分钟窗口内即使发了新版本、同一逻辑模块再次缺 chunk，
// 也不会自动再刷，而是落到错误页（用户可手动点「刷新重试」）。
const CHUNK_RELOAD_COOLDOWN_MS = 10 * 60 * 1000;
const CHUNK_RELOAD_KEY_PREFIX = 'topems:chunk-reload:';

const CHUNK_ERROR_PATTERNS = [
  /failed to fetch dynamically imported module/i,
  /error loading dynamically imported module/i,
  /importing a module script failed/i,
  /loading chunk \d+ failed/i,
  /chunkloaderror/i,
  /unable to preload css/i,
];

// 有的库抛的是普通对象而不是 Error，统一把 message 抠出来判断。
export const readErrorMessage = (error: unknown): string => {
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

export const chunkReloadKey = (identity?: string): string =>
  `${CHUNK_RELOAD_KEY_PREFIX}${identity || 'unknown'}`;

export const clearChunkReloadFlag = (identity?: string): void => {
  try {
    window.sessionStorage.removeItem(chunkReloadKey(identity));
  } catch {
    // sessionStorage 不可用（隐私模式 / 配额）时静默：冷却只是防循环的优化，不影响渲染。
  }
};

/**
 * 从错误文案里尽力提取一个稳定的模块标识，供没有显式传 moduleName 的懒加载路由使用。
 * 优先取 chunk 文件名并去掉内容 hash（换版后 hash 变、逻辑名不变）；
 * webpack 的 `Loading chunk 42 failed` 退化为 `chunk:42`；都没有时返回 undefined。
 */
export const deriveChunkIdentity = (error: unknown): string | undefined => {
  const message = readErrorMessage(error);
  if (!message) {
    return undefined;
  }
  // 匹配 /assets/xxx-HASH.js|css 或任意路径下的 chunk 文件名。
  const fileMatch = message.match(/([^/\s"']+\.(?:js|css))(?:[?#][^\s"']*)?/i);
  if (fileMatch) {
    const file = fileMatch[1];
    // Vite/Rollup 产物形如 Foo-B1a2b3c4.js；去掉 8 位以上的 hash 段。
    const stable = file.replace(/-[A-Za-z0-9_-]{8,}\.(js|css)$/i, '.$1');
    return stable;
  }
  const chunkId = message.match(/loading chunk (\d+) failed/i);
  if (chunkId) {
    return `chunk:${chunkId[1]}`;
  }
  return undefined;
};

/**
 * chunk 加载失败时整页刷新一次，让浏览器重新取 index.html 和新的资源图。
 * 返回是否真的触发了刷新；同一标识在冷却期内重复调用不会再次刷新。
 * 加载成功后调用 clearChunkReloadFlag 清标记，下一次发版还能再救一次。
 */
export const reloadOnceForChunkError = (
  identity?: string,
  activate: () => void = () => window.location.reload()
): boolean => {
  if (typeof window === 'undefined') {
    return false;
  }
  const key = chunkReloadKey(identity);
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
