/**
 * 「这个 key 有没有译文」的唯一判定口径。
 *
 * 背景：`i18n.exists(key)` 是 i18next 的实例方法，但项目里存在两种不完整的实例：
 *   1. 单元测试里为了避免加载整套资源，常把 `@/i18n` 换成只带 `t` / `language` 的桩；
 *   2. 首屏在资源 chunk 落地前也可能拿到降级实例。
 * 直接调用 `i18n.exists(...)` 在这两种情况下会抛 `default.exists is not a function`，
 * 把「菜单文案兜底」这种纯展示逻辑变成渲染期崩溃。
 *
 * 这里统一处理：有 `exists` 用它；没有就退化成「t(key) 是否仍然等于 key」。
 * 语义与 i18next 一致——没有译文时 `t` 原样回吐 key。
 */
type I18nLike = {
  exists?: (key: string) => boolean;
  t: (key: string) => unknown;
};

export const hasTranslation = (instance: I18nLike, key: string): boolean => {
  if (!key) return false;
  if (typeof instance.exists === 'function') return instance.exists(key);
  const value = instance.t(key);
  return typeof value === 'string' && value !== '' && value !== key;
};
