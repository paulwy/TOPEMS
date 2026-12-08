import { useCallback, useEffect } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { imApi } from '@/api/im';
import { useAuth } from '@/hooks/useAuth';
import { usePermission } from '@/hooks/usePermission';
import { useNotificationWebSocket } from '@/hooks/useNotificationWebSocket';
import { isIncomingFriendRequestFrame } from '@/utils/imFriendRequestFrame';
import { useClearNavBadge, useSetNavBadge } from '@/store/navBadgeStore';

/** 通讯录「好友申请」导航项 code（与 module-configs/im/config.ts 的 navItems 一致）。 */
export const IM_CONTACTS_NAV_CODE = 'im-contacts';

/** 与 ContactsPage 申请角标共用同一 query key，react-query 自动去重/共享缓存。 */
export const IM_PENDING_COUNT_QUERY_KEY = ['im-contacts', 'pending-count'] as const;

/** 通讯录域查询前缀：申请到达时一并失效待处理计数与申请列表。 */
export const IM_CONTACTS_QUERY_PREFIX = ['im-contacts'] as const;

/**
 * 全局好友申请角标 bridge：登录且拥有 `im:read` 时拉取待处理申请数，写入导航角标
 * store，供左侧「通讯录」菜单实时显示。
 *
 * 实时性：订阅通知 WS，收到「新好友申请」帧（link 指向 `?tab=requests`）时 invalidate
 * `['im-contacts']`，本 hook 的 query 是常驻 observer，会随之 refetch 并更新菜单角标；
 * 60s 轮询作为 WS 断连/多端已读的兜底。未登录或无 `im:read` 权限时不建立 WS、清除
 * 角标，避免越权请求与残留计数。
 */
export function useImFriendRequestBadge(): void {
  const { isAuthenticated, user } = useAuth();
  const { checkPermission } = usePermission();
  const queryClient = useQueryClient();
  const setNavBadge = useSetNavBadge();
  const clearNavBadge = useClearNavBadge();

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

  const handleNotification = useCallback(
    (frame: Record<string, unknown>) => {
      if (isIncomingFriendRequestFrame(frame)) {
        void queryClient.invalidateQueries({ queryKey: IM_CONTACTS_QUERY_PREFIX });
      }
    },
    [queryClient]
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
