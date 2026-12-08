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

function createWrapper() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return function Wrapper({ children }: { children: React.ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  };
}

describe('useImFriendRequestBadge', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useNavBadgeStore.setState({ badges: {} });
    authState.isAuthenticated = true;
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

  it('does not fetch and clears stale badge when lacking im:read', async () => {
    permissionState.canRead = false;
    useNavBadgeStore.getState().setNavBadge(IM_CONTACTS_NAV_CODE, 9);

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    await waitFor(() => {
      expect(IM_CONTACTS_NAV_CODE in useNavBadgeStore.getState().badges).toBe(false);
    });
    expect(imApi.getPendingRequestCount).not.toHaveBeenCalled();
  });

  it('does not fetch when unauthenticated', async () => {
    authState.isAuthenticated = false;

    renderHook(() => useImFriendRequestBadge(), { wrapper: createWrapper() });

    // 给 effect 一个微任务窗口，确认没有发起请求
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(imApi.getPendingRequestCount).not.toHaveBeenCalled();
  });
});
