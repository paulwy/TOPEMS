import { create } from 'zustand';

/**
 * 侧边导航动态角标（按导航项 code 存储）。
 *
 * 与 `notificationBadgeStore` 同模式：写入方是各业务的全局 bridge hook（如
 * `useImFriendRequestBadge`），侧边栏构建菜单时按 code 读取并注入 `NavItem.badge`。
 * 这样通用导航层不硬编码任何业务，新增模块只需注册自己的 code → 计数来源。
 *
 * 值为 `0` / `null` / `undefined` / 空串时视为「无角标」并移除键——SideRail 对
 * `badge !== undefined` 会直接渲染，因此 0 必须归一为缺省，避免显示「0」。
 */
interface NavBadgeState {
  badges: Record<string, number | string>;
  setNavBadge: (code: string, value: number | string | null | undefined) => void;
  clearNavBadge: (code: string) => void;
}

const isEmptyBadge = (value: number | string | null | undefined): boolean =>
  value === null || value === undefined || value === 0 || value === '';

export const useNavBadgeStore = create<NavBadgeState>()((set) => ({
  badges: {},
  setNavBadge: (code, value) =>
    set((state) => {
      const next = { ...state.badges };
      // 内联判空以让 TS 在 else 分支把 value 窄化为 number | string
      if (value === null || value === undefined || value === 0 || value === '') {
        delete next[code];
      } else {
        next[code] = value;
      }
      return { badges: next };
    }),
  clearNavBadge: (code) =>
    set((state) => {
      if (!(code in state.badges)) return state;
      const next = { ...state.badges };
      delete next[code];
      return { badges: next };
    }),
}));

export const useNavBadges = (): Record<string, number | string> =>
  useNavBadgeStore((state) => state.badges);

export const useSetNavBadge = () => useNavBadgeStore((state) => state.setNavBadge);

export const useClearNavBadge = () => useNavBadgeStore((state) => state.clearNavBadge);

/**
 * 解析某个导航项最终展示的角标：动态 store 值优先，其次配置里的静态 badge。
 * 动态值为空（0/空串）时回退静态值；静态值同样把 0/空串归一为 undefined。
 */
export function resolveNavBadge(
  code: string,
  staticBadge: number | string | undefined,
  badges: Record<string, number | string>
): number | string | undefined {
  const dynamic = badges[code];
  if (!isEmptyBadge(dynamic)) {
    return dynamic;
  }
  return isEmptyBadge(staticBadge) ? undefined : staticBadge;
}
