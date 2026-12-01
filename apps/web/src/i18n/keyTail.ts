/**
 * A-P2 运行时兜底：从翻译 key 提取人类可读末段。
 *
 * 命中对象 / 数组（叶子-子键冲突残留）时，i18next 默认返回
 * `key '...' returned an object instead of string.` 内部错误串并被直接渲染进界面；
 * 经 `returnedObjectHandler` 拦截后改回退末段（机器段 `k0/k1` 回退空串），
 * 不再把库内部实现错误抛到 UI。
 *
 * 抽为独立纯函数模块，便于单测且不触发 i18n 实例副作用。
 */
export const readableKeyTail = (key?: string): string => {
  if (!key || typeof key !== 'string') return '';
  const seg = key.split(/[.:]/).filter(Boolean).pop() ?? '';
  if (/^k\d+$/i.test(seg)) return '';
  return seg;
};
