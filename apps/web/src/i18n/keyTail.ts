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

/**
 * 导航 / 标题等「必须给人看」的位置在译文未就绪时的兜底文案。
 *
 * 场景：业务命名空间是懒加载的，侧边栏却要一次性展示全部模块。若某个 NS 的
 * chunk 还没落地（或加载失败），`i18n.exists(key)` 为 false，此时绝对不能把
 * `im.nav.im-contacts` 这种带点号的原始 key 摆到菜单上 —— 那是内部标识，不是文案。
 *
 * 规则：
 * - 取末段（`im.nav.im-contacts` → `im-contacts`）；
 * - 去掉与命名空间重复的模块前缀（`im-contacts` + key 首段 `im` → `contacts`）；
 * - 连字符/下划线转空格，按词首字母大写（`purchase-inquiry` → `Purchase Inquiry`）；
 * - 机器段 `k0/k1` 返回空串，交给调用方继续兜底。
 */
export const readableKeyLabel = (key?: string): string => {
  const tail = readableKeyTail(key);
  if (!tail) return '';
  const namespace = typeof key === 'string' ? key.split(/[.:]/).filter(Boolean)[0] : '';
  const words = tail.split(/[-_\s]+/).filter(Boolean);
  if (words.length > 1 && namespace && words[0].toLowerCase() === namespace.toLowerCase()) {
    words.shift();
  }
  return words
    .map((word) =>
      // 全大写缩写（im → IM、qms → QMS）保留，其余按词首大写
      word.length <= 3 && word === word.toLowerCase() && !/[aeiou]/i.test(word)
        ? word.toUpperCase()
        : word.charAt(0).toUpperCase() + word.slice(1)
    )
    .join(' ');
};
