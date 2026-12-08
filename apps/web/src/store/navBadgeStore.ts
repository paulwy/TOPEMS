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

/**
 * 导航树节点的最小结构（与 @topems/app-shell 的 NavItem 结构兼容，避免 store 反向依赖 UI 包）。
 */
export interface BadgeTreeNode {
  badge?: number | string;
  children?: BadgeTreeNode[];
}

/**
 * 自底向上聚合导航树角标，让父级（模块 / 业务域组）在子项有待处理数时也能显示总数：
 *
 * - 节点自身已有「有效」角标（正数或非空字符串）时**优先保留**，不与后代重复累加
 *   （例如通知模块的未读数是独立来源，不应再叠加其叶子角标）；
 * - 自身无角标（undefined / 0 / ''）时，把后代的**数字**角标求和作为自身 badge；
 * - 后代中的字符串角标（如 "99+"）无法算术求和，跳过；
 * - 求和为 0 时不设置 badge（避免渲染「0」）。
 *
 * 返回新树（节点浅拷贝、children 递归为新数组），不修改入参。
 */
export function aggregateNavBadges<T extends BadgeTreeNode>(nodes: T[]): T[] {
  return nodes.map((node): T => {
    const children = node.children
      ? (aggregateNavBadges(node.children as T[]) as T['children'])
      : node.children;

    // 自身已有非空 badge：保留，不聚合后代
    if (!isEmptyBadge(node.badge)) {
      return { ...node, children } as T;
    }

    let sum = 0;
    if (children) {
      for (const child of children) {
        if (typeof child.badge === 'number' && child.badge > 0) {
          sum += child.badge;
        }
      }
    }

    return {
      ...node,
      children,
      badge: sum > 0 ? sum : undefined,
    } as T;
  });
}
