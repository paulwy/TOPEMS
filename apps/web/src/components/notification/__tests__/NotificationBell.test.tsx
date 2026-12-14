import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, act } from '@testing-library/react';
import '@testing-library/jest-dom';
import React from 'react';
import { renderWithProviders } from '@/__tests__/test-utils';

import NotificationBell, { isIncomingFriendRequestFrame } from '../NotificationBell';
import { useNotificationState } from '@/hooks/useNotificationState';

const { tMock, wsState } = vi.hoisted(() => {
  const i18nMap: Record<string, string> = {
    'shared.notification_bell.k0': '通知',
    'shared.notification_bell.k1': '有新通知',
    'shared.notification_bell.k2': '未读通知',
  };
  const tMock = (key: string): string => i18nMap[key] || key;
  // 捕获 useNotificationWebSocket 传入的 options，便于测试手动触发 onNotification。
  const wsState: {
    lastOptions: { onNotification?: (n: Record<string, unknown>) => void } | null;
  } = { lastOptions: null };
  return { tMock, wsState };
});

vi.mock('@/i18n', () => ({
  default: {
    t: tMock,
    language: 'zh',
    on: () => {},
    off: () => {},
    use: () => ({ init: () => {} }),
    init: () => {},
    changeLanguage: () => {},
  },
  SUPPORTED_LANGUAGES: [
    { code: 'zh', name: '中文', flag: 'CN' },
    { code: 'en', name: 'English', flag: 'US' },
  ],
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: tMock,
    i18n: {
      changeLanguage: vi.fn(),
    },
  }),
  initReactI18next: {
    type: '3rdParty',
    init: vi.fn(),
  },
  Trans: ({ children }: unknown) => children,
}));

vi.mock('@/hooks/useAuth', () => ({
  useAuth: vi.fn(() => ({
    user: { id: 'user-1' },
    isAuthenticated: true,
  })),
}));

vi.mock('@/hooks/useNotificationState', () => ({
  useNotificationState: vi.fn(() => ({
    notifications: [],
    unreadCount: 0,
    loading: false,
    error: null,
    addNotification: vi.fn(),
    updateNotification: vi.fn(),
    removeNotification: vi.fn(),
    fetchNotifications: vi.fn(),
    fetchUnreadCount: vi.fn(),
  })),
}));

vi.mock('@/hooks/useNotificationWebSocket', () => ({
  useNotificationWebSocket: vi.fn((options: unknown) => {
    wsState.lastOptions = options as typeof wsState.lastOptions;
    return {
      isConnected: false,
      error: null,
      reconnect: vi.fn(),
    };
  }),
}));

vi.mock('../NotificationPanel', () => ({
  default: ({ onClose }: { onClose: () => void; onUnreadCountChange: (count: number) => void }) => (
    <div data-testid='notification-panel'>
      <button
        data-testid='panel-close'
        onClick={onClose}
      >
        Close
      </button>
    </div>
  ),
}));

describe('isIncomingFriendRequestFrame', () => {
  it('matches the requests tab via link_url or link', () => {
    expect(isIncomingFriendRequestFrame({ data: { link_url: '/im/contacts?tab=requests' } })).toBe(
      true
    );
    expect(isIncomingFriendRequestFrame({ data: { link: '/im/contacts?tab=requests' } })).toBe(
      true
    );
    expect(
      isIncomingFriendRequestFrame({
        data: { link_url: '/im/contacts?tab=requests&foo=1' },
      })
    ).toBe(true);
    expect(
      isIncomingFriendRequestFrame({
        data: { link_url: 'https://example.com/im/contacts?tab=requests' },
      })
    ).toBe(true);
  });

  it('rejects accepted frames, other tabs, missing data and non-objects', () => {
    expect(isIncomingFriendRequestFrame({ data: { link_url: '/im/contacts?tab=friends' } })).toBe(
      false
    );
    expect(isIncomingFriendRequestFrame({ data: { link_url: '/im/contacts?tab=directory' } })).toBe(
      false
    );
    expect(isIncomingFriendRequestFrame({ data: { link_url: '/other/page' } })).toBe(false);
    expect(isIncomingFriendRequestFrame({ data: {} })).toBe(false);
    expect(isIncomingFriendRequestFrame({})).toBe(false);
    expect(isIncomingFriendRequestFrame(null)).toBe(false);
    expect(isIncomingFriendRequestFrame('requests')).toBe(false);
  });
});

describe('NotificationBell', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    wsState.lastOptions = null;
  });

  it('renders bell button with aria-label 通知', () => {
    renderWithProviders(<NotificationBell />);
    const bellButton = screen.getByLabelText('通知');
    expect(bellButton).toBeInTheDocument();
  });

  it('shows unread count badge when unreadCount > 0', () => {
    vi.mocked(useNotificationState).mockReturnValue({
      notifications: [],
      unreadCount: 5,
      loading: false,
      error: null,
      addNotification: vi.fn(),
      updateNotification: vi.fn(),
      removeNotification: vi.fn(),
      fetchNotifications: vi.fn(),
      fetchUnreadCount: vi.fn(),
    });

    renderWithProviders(<NotificationBell />);
    expect(screen.getByText('5')).toBeInTheDocument();
  });

  it('does not show badge when unreadCount is 0', () => {
    vi.mocked(useNotificationState).mockReturnValue({
      notifications: [],
      unreadCount: 0,
      loading: false,
      error: null,
      addNotification: vi.fn(),
      updateNotification: vi.fn(),
      removeNotification: vi.fn(),
      fetchNotifications: vi.fn(),
      fetchUnreadCount: vi.fn(),
    });

    renderWithProviders(<NotificationBell />);
    const bellButton = screen.getByLabelText('通知');
    const numberSpans = Array.from(bellButton.querySelectorAll('span')).filter((span) =>
      /\d+/.test(span.textContent || '')
    );
    expect(numberSpans.length).toBe(0);
  });

  it('opens panel when bell is clicked', () => {
    renderWithProviders(<NotificationBell />);
    const bellButton = screen.getByLabelText('通知');
    fireEvent.click(bellButton);
    expect(screen.getByTestId('notification-panel')).toBeInTheDocument();
  });

  it('calls onNotificationClick callback when bell is clicked', () => {
    const handleClick = vi.fn();
    renderWithProviders(<NotificationBell onNotificationClick={handleClick} />);
    const bellButton = screen.getByLabelText('通知');
    fireEvent.click(bellButton);
    expect(handleClick).toHaveBeenCalledTimes(1);
  });

  it('closes panel when panel onClose is triggered', () => {
    renderWithProviders(<NotificationBell />);
    const bellButton = screen.getByLabelText('通知');
    fireEvent.click(bellButton);
    expect(screen.getByTestId('notification-panel')).toBeInTheDocument();

    const closeButton = screen.getByTestId('panel-close');
    fireEvent.click(closeButton);
    expect(screen.queryByTestId('notification-panel')).not.toBeInTheDocument();
  });

  it('shows 99+ when unreadCount exceeds 99', () => {
    vi.mocked(useNotificationState).mockReturnValue({
      notifications: [],
      unreadCount: 100,
      loading: false,
      error: null,
      addNotification: vi.fn(),
      updateNotification: vi.fn(),
      removeNotification: vi.fn(),
      fetchNotifications: vi.fn(),
      fetchUnreadCount: vi.fn(),
    });

    renderWithProviders(<NotificationBell />);
    expect(screen.getByText('99+')).toBeInTheDocument();
  });

  const mockNotificationState = (fetchUnreadCount: ReturnType<typeof vi.fn>) => {
    vi.mocked(useNotificationState).mockReturnValue({
      notifications: [],
      unreadCount: 0,
      loading: false,
      error: null,
      addNotification: vi.fn(),
      updateNotification: vi.fn(),
      removeNotification: vi.fn(),
      fetchNotifications: vi.fn(),
      fetchUnreadCount,
    });
  };

  it('invalidates im-contacts queries and refreshes unread when an incoming frame arrives', async () => {
    vi.useFakeTimers();
    const fetchUnreadCount = vi.fn();
    mockNotificationState(fetchUnreadCount);
    try {
      const { queryClient } = renderWithProviders(<NotificationBell />);
      const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
      fetchUnreadCount.mockClear();

      await act(async () => {
        wsState.lastOptions?.onNotification?.({
          data: { link_url: '/im/contacts?tab=requests' },
        });
        vi.advanceTimersByTime(3000);
      });

      expect(invalidate).toHaveBeenCalledWith({ queryKey: ['im-contacts'] });
      expect(fetchUnreadCount).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('invalidates friends/requests and refreshes unread for an accepted frame', async () => {
    vi.useFakeTimers();
    const fetchUnreadCount = vi.fn();
    mockNotificationState(fetchUnreadCount);
    try {
      const { queryClient } = renderWithProviders(<NotificationBell />);
      const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
      fetchUnreadCount.mockClear();

      await act(async () => {
        wsState.lastOptions?.onNotification?.({
          data: { link_url: '/im/contacts?tab=friends' },
        });
        vi.advanceTimersByTime(3000);
      });

      expect(invalidate).toHaveBeenCalledWith({ queryKey: ['im-contacts', 'friends'] });
      expect(invalidate).toHaveBeenCalledWith({ queryKey: ['im-contacts', 'requests'] });
      expect(fetchUnreadCount).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('does not invalidate or refresh unread for unrelated notifications', async () => {
    vi.useFakeTimers();
    const fetchUnreadCount = vi.fn();
    mockNotificationState(fetchUnreadCount);
    try {
      const { queryClient } = renderWithProviders(<NotificationBell />);
      const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
      fetchUnreadCount.mockClear();

      await act(async () => {
        wsState.lastOptions?.onNotification?.({
          data: { link_url: '/im/contacts?tab=directory' },
        });
        wsState.lastOptions?.onNotification?.({ data: { link_url: '/other/page' } });
        wsState.lastOptions?.onNotification?.({});
        vi.advanceTimersByTime(3000);
      });

      expect(invalidate).not.toHaveBeenCalled();
      expect(fetchUnreadCount).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});
