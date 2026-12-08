import { describe, it, expect, beforeEach, vi } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import React from 'react';

import { imApi } from '@/api/im';
import { getUnreadCount } from '@/api/notification';
import { useAuth } from '@/hooks/useAuth';
import { usePermission } from '@/hooks/usePermission';
import { useNavBadgeStore } from '@/store/navBadgeStore';
import { useNotificationBadgeStore } from '@/store/notificationBadgeStore';
import { useImFriendRequestBadge, IM_CONTACTS_NAV_CODE } from '../useImFriendRequestBadge';

vi.mock('@/api/im', () => ({
  imApi: {
    getPendingRequestCount: vi.fn(),
  },
}));

vi.mock('@/api/notification', () => ({
  getUnreadCount: vi.fn(),
}));

// 捕获 useNotificationWebSocket 的入参（onNotification / autoConnect / userId），
// 避免真实 WebSocket 连接，并用于断言 WS 实时失效行为。
const wsState = vi.hoisted(() => ({
  lastOptions: undefined as
    | {
        userId?: string;
        autoConnect?: boolean;
        onNotification?: (notification: Record<string, unknown>) => void;
      }
    | undefined,
}));

vi.mock('@/hooks/useNotificationWebSocket', () => ({
  useNotificationWebSocket: vi.fn((options) => {
    wsState.lastOptions = options;
    return {
      isConnected: false,
      notifications: [],
      unreadCount: 0,
      error: null,
      markAsRead: vi.fn(),
      clearNotifications: vi.fn(),
      reconnect: vi.fn(),
    };
  }),
}));

const authState = { isAuthenticated: true, user: { id: 'user-1' } };
const permissionState = { canRead: true };

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => authState,
}));

vi.mock('@/hooks/usePermission', () => ({
  usePermission: () => ({
    checkPermission: (code: string) => (code === 'im:read' ? permissionState.canRead : false),
  }),
}));

let queryClient: QueryClient;

function createWrapper() {
  queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return function Wrapper({ children }: { children: React.ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  };
}

const pendingOk = (count: number) =>
  vi.mocked(imApi.getPendingRequestCount).mockResolvedValue({
    code: 0,
    success: true,
    data: { count },
    message: 'ok',
    timestamp: Date.now(),
  } as never);

const unreadOk = (count: number) =>
  vi.mocked(getUnreadCount).mockResolvedValue({
    code: 0,
    success: true,
    data: count,
    message: 'ok',
    timestamp: Date.now(),
  } as never);

describe('useImFriendRequestBadge', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    wsState.lastOptions = undefined;
    useNavBadgeStore.setState({ badges: {} });
    useNotificationBadgeStore.setState({ unreadCount: 0 });
    authState.isAuthenticated = true;
    authState.user = { id: 'user-1' };
    permissionState.canRead = true;
    unreadOk(0);
  });

  it('writes pending count into the nav badge store when permitted', async () => {
    pendingOk(3);

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    await waitFor(() => {
      expect(useNavBadgeStore.getState().badges[IM_CONTACTS_NAV_CODE]).toBe(3);
    });
    expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
  });

  it('clears the badge when count is zero', async () => {
    useNavBadgeStore.getState().setNavBadge(IM_CONTACTS_NAV_CODE, 5);
    pendingOk(0);

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    await waitFor(() => {
      expect(IM_CONTACTS_NAV_CODE in useNavBadgeStore.getState().badges).toBe(false);
    });
  });

  it('does not fetch, clears stale badge and does not connect WS when lacking im:read', async () => {
    permissionState.canRead = false;
    useNavBadgeStore.getState().setNavBadge(IM_CONTACTS_NAV_CODE, 9);

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    await waitFor(() => {
      expect(IM_CONTACTS_NAV_CODE in useNavBadgeStore.getState().badges).toBe(false);
    });
    expect(imApi.getPendingRequestCount).not.toHaveBeenCalled();
    expect(wsState.lastOptions?.autoConnect).toBe(false);
    expect(wsState.lastOptions?.userId).toBe('');
  });

  it('does not fetch or connect WS when unauthenticated', async () => {
    authState.isAuthenticated = false;

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    // 给 effect 一个微任务窗口，确认没有发起请求 / 连接
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(imApi.getPendingRequestCount).not.toHaveBeenCalled();
    expect(wsState.lastOptions?.autoConnect).toBe(false);
    expect(wsState.lastOptions?.userId).toBe('');
  });

  it('invalidates the im-contacts domain and refreshes unread when an incoming frame arrives', async () => {
    pendingOk(1);
    unreadOk(3);

    const wrapper = createWrapper();
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    renderHook(() => useImFriendRequestBadge(), { wrapper });

    await waitFor(() => {
      expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
    });
    expect(wsState.lastOptions?.autoConnect).toBe(true);
    expect(wsState.lastOptions?.userId).toBe('user-1');

    wsState.lastOptions?.onNotification?.({
      data: { link_url: '/im/contacts?tab=requests' },
    });

    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ['im-contacts'] });
    await waitFor(() => expect(getUnreadCount).toHaveBeenCalledTimes(1));
    expect(useNotificationBadgeStore.getState().unreadCount).toBe(3);
  });

  it('invalidates friends/requests and refreshes unread when an accepted frame arrives', async () => {
    pendingOk(0);
    unreadOk(2);

    const wrapper = createWrapper();
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    renderHook(() => useImFriendRequestBadge(), { wrapper });

    await waitFor(() => {
      expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
    });
    invalidateSpy.mockClear();

    wsState.lastOptions?.onNotification?.({
      data: { link_url: '/im/contacts?tab=friends' },
    });

    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ['im-contacts', 'friends'] });
    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ['im-contacts', 'requests'] });
    // accepted 是申请人侧事件，不应失效整个域或 incoming 待处理计数。
    expect(invalidateSpy).not.toHaveBeenCalledWith({ queryKey: ['im-contacts'] });
    expect(invalidateSpy).not.toHaveBeenCalledWith({
      queryKey: ['im-contacts', 'pending-count'],
    });
    await waitFor(() => expect(getUnreadCount).toHaveBeenCalledTimes(1));
    expect(useNotificationBadgeStore.getState().unreadCount).toBe(2);
  });

  it('does not invalidate or refresh unread for unrelated frames', async () => {
    pendingOk(1);

    const wrapper = createWrapper();
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    renderHook(() => useImFriendRequestBadge(), { wrapper });

    await waitFor(() => {
      expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
    });
    invalidateSpy.mockClear();

    wsState.lastOptions?.onNotification?.({
      data: { link: '/im/contacts?tab=directory' },
    });
    wsState.lastOptions?.onNotification?.({ data: { link_url: '/other/page' } });
    wsState.lastOptions?.onNotification?.({ data: {} });

    expect(invalidateSpy).not.toHaveBeenCalled();
    expect(getUnreadCount).not.toHaveBeenCalled();
  });
});
