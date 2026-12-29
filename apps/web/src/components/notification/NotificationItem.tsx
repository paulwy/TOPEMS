import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import styles from './NotificationItem.module.css';
import { useTheme } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { Check, Trash2, ExternalLink } from 'lucide-react';
import type { Notification } from '@/api/notification';
import { markAsRead, deleteNotification } from '@/api/notification';
import { logger } from '@/utils/logger';
import i18n from '@/i18n';

interface NotificationItemProps {
  notification: Notification;
  onUpdate: (notification: Notification) => void;
  onDelete: (id: string) => void;
}

const getNotificationIcon = (type: string, theme: { palette: unknown }) => {
  switch (type) {
    case 'system':
      return (
        <div
          style={{
            width: 40,
            height: 40,
            borderRadius: 'var(--radius-full)',
            backgroundColor: 'var(--surface-2)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <svg
            style={{
              width: 20,
              height: 20,
              color: (theme.palette as Record<string, { dark: string }>).primary.dark,
            }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.066c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.572c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z'
            />
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M15 12a3 3 0 11-6 0a3 3 0 016 0z'
            />
          </svg>
        </div>
      );
    case 'workflow':
      return (
        <div
          style={{
            width: 40,
            height: 40,
            borderRadius: 'var(--radius-full)',
            backgroundColor: 'var(--surface-2)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <svg
            style={{ width: 20, height: 20, color: 'var(--violet-500)' }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2m-6 9l2 2 4-4'
            />
          </svg>
        </div>
      );
    case 'alert':
      return (
        <div className={styles.il1}>
          <svg
            style={{
              width: 20,
              height: 20,
              color: (theme.palette as Record<string, { dark: string }>).error.dark,
            }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z'
            />
          </svg>
        </div>
      );
    case 'reminder':
      return (
        <div
          style={{
            width: 40,
            height: 40,
            borderRadius: 'var(--radius-full)',
            backgroundColor: 'var(--surface-2)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <svg
            style={{ width: 20, height: 20, color: 'yellow.600' }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z'
            />
          </svg>
        </div>
      );
    case 'message':
      return (
        <div className={styles.il2}>
          <svg
            style={{
              width: 20,
              height: 20,
              color: (theme.palette as Record<string, { dark: string }>).success.dark,
            }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M8 12h.01M12 12h.01M16 12h.01M21 12c0 4.418-4.03 8-9 8a9.863 9.863 0 01-4.255-.949L3 20l1.395-3.72C3.512 15.042 3 13.574 3 12c0-4.418 4.03-8 9-8s9 3.582 9 8z'
            />
          </svg>
        </div>
      );
    default:
      return (
        <div
          style={{
            width: 40,
            height: 40,
            borderRadius: 'var(--radius-full)',
            backgroundColor: 'surface.100',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <svg
            style={{ width: 20, height: 20, color: 'var(--text-secondary)' }}
            fill='none'
            stroke='currentColor'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0a9 9 0 0118 0z'
            />
          </svg>
        </div>
      );
  }
};

const _getPriorityColor = (priority: number) => {
  if (priority >= 4) return { color: 'error.700' };
  if (priority >= 3) return { color: 'warning.600' };
  if (priority >= 2) return { color: 'yellow.600' };
  return { color: 'text.secondary' };
};

const getPriorityLabel = (priority: number) => {
  if (priority >= 4) return i18n.t('shared.notification_item.k0');
  if (priority >= 3) return i18n.t('shared.notification_item.k1');
  if (priority >= 2) return i18n.t('shared.notification_item.k2');
  return i18n.t('shared.notification_item.k3');
};

// 兼容两种链接字段：REST 通知 data.link（IM 好友申请/接受），以及 WS 实时帧
// 经事件桥白名单保留的 data.link_url。优先 link，缺失时回退 link_url。
export const getLink = (notification: Notification): string | undefined => {
  const data = notification.data as Record<string, unknown> | undefined;
  const link = data?.link ?? data?.link_url;
  return typeof link === 'string' && link.length > 0 ? link : undefined;
};

const NotificationItem: React.FC<NotificationItemProps> = ({
  notification,
  onUpdate,
  onDelete,
}) => {
  const theme = useTheme();
  const [isHovered, setIsHovered] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);

  const handleMarkAsRead = async (e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      const response = await markAsRead(notification.id);
      if (response.success && response.data) {
        onUpdate(response.data);
      }
    } catch (error: unknown) {
      logger.error('Failed to mark as read:', error);
    }
  };

  const handleDelete = async (e: React.MouseEvent) => {
    e.stopPropagation();
    setIsDeleting(true);
    try {
      const response = await deleteNotification(notification.id);
      if (response.success) {
        onDelete(notification.id);
      }
    } catch (error: unknown) {
      logger.error('Failed to delete notification:', error);
      setIsDeleting(false);
    }
  };

  const handleClick = async () => {
    if (!notification.is_read) {
      await handleMarkAsRead({ stopPropagation: () => {} } as React.MouseEvent);
    }

    const link = getLink(notification) as string | undefined;
    if (link) {
      window.location.href = link;
    }
  };

  const formatTime = (dateString: string) => {
    const date = new Date(dateString);
    const now = new Date();
    const diff = now.getTime() - date.getTime();
    const minutes = Math.floor(diff / 60000);
    const hours = Math.floor(diff / 3600000);
    const days = Math.floor(diff / 86400000);

    if (minutes < 1) return i18n.t('shared.notification_item.k4');
    if (minutes < 60) return `${minutes}${i18n.t('components.notification_item.k0')}`;
    if (hours < 24) return `${hours}${i18n.t('components.notification_item.k1')}`;
    if (days < 7) return `${days}${i18n.t('components.notification_item.k2')}`;
    return date.toLocaleDateString('zh-CN');
  };

  return (
    <div
      style={{
        position: 'relative',
        padding: 16,
        backgroundColor: !notification.is_read
          ? `${alpha(theme.palette.primary.main, 0.05)}`
          : undefined,
        opacity: isDeleting ? 0.5 : 1,
        cursor: 'pointer',
        transition: 'background-color var(--duration-fast)',
      }}
      role='button'
      tabIndex={0}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      onClick={handleClick}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          handleClick();
        }
      }}
    >
      <div className={styles.il3}>
        {getNotificationIcon(notification.notification_type, theme)}

        <div className={styles.il4}>
          <div className={styles.il5}>
            <h4
              style={{
                fontSize: designTokens.typography.fontSize.sm,
                fontWeight: 500,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                color: !notification.is_read ? theme.palette.text.primary : theme.palette.grey[700],
              }}
            >
              {notification.title}
            </h4>
            {!notification.is_read && (
              <span
                style={{
                  width: 8,
                  height: 8,
                  backgroundColor: theme.palette.primary.main,
                  borderRadius: 'var(--radius-full)',
                  flexShrink: 0,
                  marginTop: 6,
                }}
              />
            )}
          </div>

          <p
            style={{
              fontSize: designTokens.typography.fontSize.sm,
              color: theme.palette.text.secondary,
              marginBottom: 8,
              overflow: 'hidden',
              display: '-webkit-box',
              WebkitLineClamp: 2,
              WebkitBoxOrient: 'vertical',
            }}
          >
            {notification.content}
          </p>

          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              fontSize: designTokens.typography.fontSize.xs,
              color: theme.palette.text.secondary,
            }}
          >
            <span>{formatTime(notification.created_at)}</span>
            <span className={styles.il6}>{getPriorityLabel(notification.priority)}</span>
          </div>
        </div>
      </div>

      {isHovered && (
        <div className={styles.il7}>
          {!notification.is_read && (
            <button
              onClick={handleMarkAsRead}
              style={{
                padding: 6,
                color: theme.palette.text.secondary,
                backgroundColor: 'transparent',
                border: 'none',
                borderRadius: 'var(--radius-md, 8px)',
                cursor: 'pointer',
                transition: 'all var(--duration-fast)',
              }}
              title={i18n.t('shared.notification_item.k5')}
            >
              <Check size={16} />
            </button>
          )}
          <button
            onClick={handleDelete}
            style={{
              padding: 6,
              color: theme.palette.text.secondary,
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: 'var(--radius-md, 8px)',
              cursor: 'pointer',
              transition: 'all var(--duration-fast)',
            }}
            title={i18n.t('shared.notification_item.k6')}
          >
            <Trash2 size={16} />
          </button>
          {!!getLink(notification) && (
            <button
              onClick={(e) => {
                e.stopPropagation();
                window.location.href = getLink(notification) as string;
              }}
              style={{
                padding: 6,
                color: theme.palette.text.secondary,
                backgroundColor: 'transparent',
                border: 'none',
                borderRadius: 'var(--radius-md, 8px)',
                cursor: 'pointer',
                transition: 'all var(--duration-fast)',
              }}
              title={i18n.t('shared.notification_item.k7')}
            >
              <ExternalLink size={16} />
            </button>
          )}
        </div>
      )}
    </div>
  );
};

export default NotificationItem;
