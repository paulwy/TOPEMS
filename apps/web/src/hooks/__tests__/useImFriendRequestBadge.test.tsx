import { describe, it, expect, beforeEach, vi } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import React from 'react';

import { imApi } from '@/api/im';
import { useAuth } from '@/hooks/useAuth';
import { usePermission } from '@/hooks/usePermission';
import { useNavBadgeStore } from '@/store/navBadgeStore';
import { useImFriendRequestBadge, IM_CONTACTS_NAV_CODE } from '../useImFriendRequestBadge';

vi.mock('@/api/im', () => ({
  imApi: {
    getPendingRequestCount: vi.fn(),
  },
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

describe('useImFriendRequestBadge', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    wsState.lastOptions = undefined;
    useNavBadgeStore.setState({ badges: {} });
    authState.isAuthenticated = true;
    authState.user = { id: 'user-1' };
    permissionState.canRead = true;
  });

  it('writes pending count into the nav badge store when permitted', async () => {
    vi.mocked(imApi.getPendingRequestCount).mockResolvedValue({
      code: 0,
      success: true,
      data: { count: 3 },
      message: 'ok',
      timestamp: Date.now(),
    } as never);

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    await waitFor(() => {
      expect(useNavBadgeStore.getState().badges[IM_CONTACTS_NAV_CODE]).toBe(3);
    });
    expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
  });

  it('clears the badge when count is zero', async () => {
    useNavBadgeStore.getState().setNavBadge(IM_CONTACTS_NAV_CODE, 5);
    vi.mocked(imApi.getPendingRequestCount).mockResolvedValue({
      code: 0,
      success: true,
      data: { count: 0 },
      message: 'ok',
      timestamp: Date.now(),
    } as never);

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

  it('invalidates the im-contacts query when an incoming friend-request WS frame arrives', async () => {
    vi.mocked(imApi.getPendingRequestCount).mockResolvedValue({
      code: 0,
      success: true,
      data: { count: 1 },
      message: 'ok',
      timestamp: Date.now(),
    } as never);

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
  });

  it('does not invalidate for non-request frames', async () => {
    vi.mocked(imApi.getPendingRequestCount).mockResolvedValue({
      code: 0,
      success: true,
      data: { count: 1 },
      message: 'ok',
      timestamp: Date.now(),
    } as never);

    const wrapper = createWrapper();
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    renderHook(() => useImFriendRequestBadge(), { wrapper });

    await waitFor(() => {
      expect(imApi.getPendingRequestCount).toHaveBeenCalledTimes(1);
    });

    // 申请已通过 / 通讯录其他 Tab / 无关通知均不应触发失效
    wsState.lastOptions?.onNotification?.({
      data: { link_url: '/im/contacts?tab=friends' },
    });
    wsState.lastOptions?.onNotification?.({
      data: { link: '/im/contacts?tab=directory' },
    });
    wsState.lastOptions?.onNotification?.({ data: { link_url: '/other/page' } });
    wsState.lastOptions?.onNotification?.({ data: {} });

    expect(invalidateSpy).not.toHaveBeenCalled();
  });
});
