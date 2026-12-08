import React, { useState, useEffect, useCallback } from 'react';
import { Bell } from 'lucide-react';
import { useQueryClient } from '@tanstack/react-query';
import NotificationPanel from './NotificationPanel';
import { useNotificationWebSocket } from '../../hooks/useNotificationWebSocket';
import { useNotificationState } from '../../hooks/useNotificationState';
import { useAuth } from '../../hooks/useAuth';
import type { Notification } from '../../api/notification';
import { isIncomingFriendRequestFrame } from '@/utils/imFriendRequestFrame';
import i18n from '@/i18n';

// 帧判定已抽到 utils 供全局 badge hook 复用；保留 re-export 兼容既有导入路径。
export { isIncomingFriendRequestFrame };

interface NotificationBellProps {
  onNotificationClick?: () => void;
}

const NotificationBell: React.FC<NotificationBellProps> = ({ onNotificationClick }) => {
  const [showPanel, setShowPanel] = useState(false);
  const [hasNewNotification, setHasNewNotification] = useState(false);
  const { user, isAuthenticated } = useAuth();
  const queryClient = useQueryClient();

  const { unreadCount, addNotification, fetchNotifications, fetchUnreadCount } =
    useNotificationState();

  const handleNewNotification = useCallback(
    (notification: Notification) => {
      addNotification(notification);
      setHasNewNotification(true);
      setTimeout(() => setHasNewNotification(false), 3000);

      // 新好友申请到达：失效 IM 通讯录查询，挂载中的申请 Tab 角标/列表自动 refetch；
      // 未挂载时仅标记 stale，供后续进入页面时取最新值。
      if (isIncomingFriendRequestFrame(notification)) {
        void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
      }
    },
    [addNotification, queryClient]
  );

  const userId = user?.id;

  const { isConnected } = useNotificationWebSocket({
    userId: isAuthenticated ? (userId ?? '') : '',
    onNotification: handleNewNotification as unknown as (
      notification: Record<string, unknown>
    ) => void,
    onUnreadCountChange: fetchUnreadCount,
    maxReconnectAttempts: 5,
    autoConnect: isAuthenticated,
  });

  // Fetch initial data when component mounts and user is authenticated
  useEffect(() => {
    if (isAuthenticated) {
      fetchUnreadCount();
    }
  }, [isAuthenticated, fetchUnreadCount]);

  const handleBellClick = () => {
    setShowPanel(!showPanel);
    if (onNotificationClick) {
      onNotificationClick();
    }
    if (!showPanel) {
      fetchNotifications();
      fetchUnreadCount();
    }
  };

  const handleClose = () => {
    setShowPanel(false);
  };

  const handleUnreadCountChange = (_count: number) => {
    fetchUnreadCount();
  };

  return (
    <div className='relative'>
      <button
        onClick={handleBellClick}
        className='relative p-2 text-gray-600 hover:text-gray-900 hover:bg-gray-100 rounded-lg transition-all duration-200'
        aria-label={i18n.t('shared.notification_bell.k0')}
      >
        <Bell className='w-6 h-6' />
        {unreadCount > 0 && (
          <span className='absolute -top-1 -right-1 bg-red-500 text-var(--color-primary-foreground) text-xs font-bold rounded-full min-w-[20px] h-5 flex items-center justify-center px-1.5'>
            {unreadCount > 99 ? '99+' : unreadCount}
          </span>
        )}
        {hasNewNotification && (
          <span className='absolute -top-1 -right-1 w-3 h-3 bg-green-500 rounded-full animate-ping' />
        )}
        {isConnected && (
          <span
            className='absolute bottom-1 right-1 w-2 h-2 bg-green-500 rounded-full'
            title={i18n.t('shared.notification_bell.k1')}
          />
        )}
      </button>

      {showPanel && (
        <>
          <div
            className='fixed inset-0 z-40'
            role='button'
            tabIndex={0}
            aria-label={i18n.t('shared.notification_bell.k2')}
            onClick={handleClose}
            onKeyDown={(e) => {
              e.preventDefault();
              handleClose();
            }}
          />
          <NotificationPanel
            onClose={handleClose}
            onUnreadCountChange={handleUnreadCountChange}
          />
        </>
      )}
    </div>
  );
};

export default NotificationBell;
