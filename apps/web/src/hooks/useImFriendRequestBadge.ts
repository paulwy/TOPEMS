import { useCallback, useEffect } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { imApi } from '@/api/im';
import { getUnreadCount } from '@/api/notification';
import { useAuth } from '@/hooks/useAuth';
import { usePermission } from '@/hooks/usePermission';
import { useNotificationWebSocket } from '@/hooks/useNotificationWebSocket';
import { isFriendAcceptedFrame, isIncomingFriendRequestFrame } from '@/utils/imFriendRequestFrame';
import { useClearNavBadge, useSetNavBadge } from '@/store/navBadgeStore';
import { useSetUnreadNotificationCount } from '@/store/notificationBadgeStore';

/** 通讯录「好友申请」导航项 code（与 module-configs/im/config.ts 的 navItems 一致）。 */
export const IM_CONTACTS_NAV_CODE = 'im-contacts';

/** 与 ContactsPage 申请角标共用同一 query key，react-query 自动去重/共享缓存。 */
export const IM_PENDING_COUNT_QUERY_KEY = ['im-contacts', 'pending-count'] as const;

/** 通讯录域查询前缀：申请到达时一并失效待处理计数与申请列表。 */
export const IM_CONTACTS_QUERY_PREFIX = ['im-contacts'] as const;

/** 好友列表查询前缀（ContactsPage「我的好友」Tab，key 形如 ['im-contacts','friends',...]）。 */
export const IM_FRIENDS_QUERY_PREFIX = ['im-contacts', 'friends'] as const;

/** 好友申请列表查询前缀（ContactsPage「好友申请」Tab，含 incoming/outgoing）。 */
export const IM_REQUESTS_QUERY_PREFIX = ['im-contacts', 'requests'] as const;

/**
 * 全局好友申请角标 bridge：登录且拥有 `im:read` 时拉取待处理申请数，写入导航角标
 * store，供左侧「通讯录」菜单实时显示。
 *
 * 实时性：订阅通知 WS——
 * - 「新好友申请」帧（`?tab=requests`）：invalidate 整个 `['im-contacts']` 域，常驻的
 *   pending-count observer 与挂载中的申请列表随之 refetch，更新菜单角标；
 * - 「申请已通过」帧（`?tab=friends`，申请人侧）：invalidate friends/requests 前缀，
 *   刷新好友列表与「我发出的」申请状态；不触碰 incoming 待处理计数（与申请人无关）。
 * 两类帧都会权威重取未读通知数并写入全局 notificationBadgeStore（侧边栏通知角标）。
 * 60s 轮询作为 WS 断连/多端已读的兜底。未登录或无 `im:read` 权限时不建立 WS、清除
 * 角标，避免越权请求与残留计数。
 */
export function useImFriendRequestBadge(): void {
  const { isAuthenticated, user } = useAuth();
  const { checkPermission } = usePermission();
  const queryClient = useQueryClient();
  const setNavBadge = useSetNavBadge();
  const clearNavBadge = useClearNavBadge();
  const setUnreadCount = useSetUnreadNotificationCount();

  const canRead = isAuthenticated && checkPermission('im:read');
  const userId = user?.id;

  const { data } = useQuery<number>({
    queryKey: IM_PENDING_COUNT_QUERY_KEY,
    queryFn: async () => (await imApi.getPendingRequestCount()).data?.count ?? 0,
    enabled: canRead,
    staleTime: 30_000,
    refetchInterval: 60_000,
    retry: false,
  });

  // 事件驱动刷新全局未读数（权威值，避免本地 +1 与多端/已读状态不一致）；
  // 失败时保留当前值，由 GlobalLayout 的 60s 轮询兜底。
  const refreshUnreadCount = useCallback(async () => {
    try {
      const res = await getUnreadCount();
      if (res.success) {
        setUnreadCount(typeof res.data === 'number' ? res.data : Number(res.data) || 0);
      }
    } catch {
      // 接口不可用时保持当前未读数，不打断 WS 事件处理。
    }
  }, [setUnreadCount]);

  const handleNotification = useCallback(
    (frame: Record<string, unknown>) => {
      if (isIncomingFriendRequestFrame(frame)) {
        void queryClient.invalidateQueries({ queryKey: IM_CONTACTS_QUERY_PREFIX });
        void refreshUnreadCount();
      } else if (isFriendAcceptedFrame(frame)) {
        // 申请人侧：好友关系已建立，刷新好友列表与「我发出的」申请状态；
        // 不失效 pending-count（incoming 待处理数与申请人无关）。
        void queryClient.invalidateQueries({ queryKey: IM_FRIENDS_QUERY_PREFIX });
        void queryClient.invalidateQueries({ queryKey: IM_REQUESTS_QUERY_PREFIX });
        void refreshUnreadCount();
      }
    },
    [queryClient, refreshUnreadCount]
  );

  // 仅在有权限时连接；userId 为空时 hook 内部也会跳过订阅。
  useNotificationWebSocket({
    userId: canRead ? (userId ?? '') : '',
    autoConnect: canRead,
    onNotification: handleNotification,
  });

  useEffect(() => {
    if (!canRead) {
      clearNavBadge(IM_CONTACTS_NAV_CODE);
      return;
    }
    const count = typeof data === 'number' && Number.isFinite(data) ? data : 0;
    setNavBadge(IM_CONTACTS_NAV_CODE, count > 0 ? count : undefined);
  }, [canRead, data, setNavBadge, clearNavBadge]);
}
