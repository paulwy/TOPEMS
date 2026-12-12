/**
 * 导航文案解析口径（唯一实现）。
 *
 * 背景：各模块的 i18n 命名空间是独立 chunk、按需加载，而侧边栏首屏就要展示全部
 * 模块与子菜单。资源未落地时 `i18n.exists(key)` 为 false，历史上直接把
 * `im.nav.im-contacts`、`master.moduleName` 这类原始 key 渲染到了菜单上。
 *
 * 解析优先级（任何情况都不返回带点号的原始 key）：
 *   1. key 已存在 → 译文；
 *   2. 调用方给的静态名称（且不是 key 本身）→ 直接使用；
 *   3. 一级模块名兜底（`module-names.json`，中英文成对）；
 *   4. key 末段人读化（`scm-purchase-inquiry` → `Purchase Inquiry`）；
 *   5. 空串（`k0` 这类机器段）。
 *
 * 资源就绪后由订阅 i18n 资源版本的组件重新计算，兜底文案随即被正式译文替换。
 */
import i18n from '@/i18n';
import { readableKeyLabel } from '@/i18n/keyTail';
import moduleNames from './module-names.json';

/** 兜底数据集的形状：模块 id → 中英文显示名 */
type ModuleNameEntry = { zh: string; en: string };
const MODULE_NAMES = moduleNames as Record<string, ModuleNameEntry | string>;

/** 一级模块名兜底：读同目录 module-names.json（纯数据，不在 UI 代码里写死文案） */
const resolveModuleName = (moduleId: string): string | undefined => {
  const entry = MODULE_NAMES[moduleId];
  if (!entry || typeof entry === 'string') return undefined;
  return (i18n.language || 'zh').startsWith('zh') ? entry.zh : entry.en;
};

/** 判断一个字符串是不是 i18n key（形如 `im.nav.im-contacts`），而不是给人看的文案 */
export const isI18nKey = (value: string): boolean => /^[a-z0-9_-]+(\.[a-z0-9_-]+)+$/i.test(value);

/**
 * 解析导航 / 面包屑 / Tab 文案。
 *
 * @param labelKey 翻译 key，如 `im.nav.im-contacts`
 * @param fallback 配置里声明的静态文案（可能是 getter 返回的 key 本身，会被忽略）
 */
export const resolveNavLabel = (labelKey?: string, fallback?: string): string => {
  // i18n 实例在运行期一定有 exists()；单测里常用 `vi.mock('@/i18n')` 只给 t，
  // 这里按能力探测，缺 exists 时直接走后面的静态名/模块名兜底，而不是抛错。
  const hasKey = (key: string): boolean => typeof i18n.exists === 'function' && i18n.exists(key);
  if (labelKey && hasKey(labelKey)) return i18n.t(labelKey);
  // 静态名称优先于模块名兜底：子项 label 是“供应商管理”这类具体名称，
  // 先走模块兜底会把三级子项全写成一级模块名（如 SAP 下全部变“供应链管理”）。
  if (fallback && fallback !== labelKey && !isI18nKey(fallback)) return fallback;
  if (labelKey) {
    const moduleName = resolveModuleName(labelKey.split('.')[0]);
    if (moduleName) return moduleName;
  }
  return readableKeyLabel(labelKey);
};
