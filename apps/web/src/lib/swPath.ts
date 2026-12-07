/**
 * Service Worker 路径与版本（唯一源）
 *
 * 为什么带版本参数：`/service-worker.js` 命中 nginx 的 `.js` 7 天 immutable 规则后
 * 会被浏览器与 Cloudflare 长期缓存，SW 脚本永远拿不到新版本，发布后用户停留在旧前端
 * （2026-12-07 工单列表修复上线时实测到这一现象）。带 `?v=` 视为不同 URL，可绕过旧缓存。
 *
 * 纪律：改 `public/service-worker.js` 的 `CACHE_VERSION` 时同步提升这里的 `SW_VERSION`，
 * 否则浏览器会因路径不变而继续使用旧脚本。
 */
export const SW_VERSION = 'v7';

export const SW_PATH = `/service-worker.js?v=${SW_VERSION}`;
