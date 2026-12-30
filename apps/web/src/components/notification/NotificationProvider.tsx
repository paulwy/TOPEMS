import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import css from './NotificationProvider.module.css';
import i18n from '@/i18n';

import React, { useEffect, useState } from 'react';
import { X, CheckCircle2, AlertCircle, Info, AlertTriangle } from 'lucide-react';
import { useNotificationStore } from '@/store';
import { Box, Typography, Button } from '@mui/material';

('use client');

type NotificationType = 'success' | 'error' | 'info' | 'warning';

interface ToastProps {
  id: string;
  title?: string;
  message: string;
  type: NotificationType;
  duration?: number;
  /** F-21：操作按钮（如“重试”） */
  action?: { label: string; onClick: () => void };
  removeNotification: (id: string) => void;
}

const Toast = ({ id, title, message, type, duration, action, removeNotification }: ToastProps) => {
  const [isVisible, setIsVisible] = useState(true);

  // 稳定 onClose 引用：仅当 id / removeNotification 变化时才重建（两者在 Toast 生命周期中都不变）
  // —— 否则若父组件 Toaster 在 notifications 变化时为每条 Toast 重新传入新的内联 onClose，
  //    会导致这里的 useEffect 每次都清理并重启计时器，产生不必要的计时器抖动
  const onClose = React.useCallback(() => {
    removeNotification(id);
  }, [removeNotification, id]);

  useEffect(() => {
    const autoCloseDuration = duration ?? 5000;
    if (autoCloseDuration <= 0) return;

    const timer = setTimeout(() => {
      setIsVisible(false);
      setTimeout(onClose, 300);
    }, autoCloseDuration);

    return () => clearTimeout(timer);
  }, [duration, onClose]);

  const getIcon = () => {
    switch (type) {
      case 'success':
        return (
          <CheckCircle2
            style={{ height: 20, width: 20, color: 'var(--success-600)', flexShrink: 0 }}
          />
        );
      case 'error':
        return (
          <AlertCircle
            style={{ height: 20, width: 20, color: 'var(--error-600)', flexShrink: 0 }}
          />
        );
      case 'warning':
        return (
          <AlertTriangle style={{ height: 20, width: 20, color: 'yellow.600', flexShrink: 0 }} />
        );
      case 'info':
      default:
        return (
          <Info style={{ height: 20, width: 20, color: 'var(--accent-primary)', flexShrink: 0 }} />
        );
    }
  };

  const getStyles = () => {
    switch (type) {
      case 'success':
        return {
          backgroundColor: 'success.50',
          borderColor: 'success.light',
          titleColor: 'success.800',
          messageColor: 'success.700',
        };
      case 'error':
        return {
          backgroundColor: 'error.50',
          borderColor: 'error.light',
          titleColor: 'error.800',
          messageColor: 'error.700',
        };
      case 'warning':
        return {
          backgroundColor: 'yellow.50',
          borderColor: 'warning.light',
          titleColor: 'yellow.800',
          messageColor: 'warning.700',
        };
      case 'info':
      default:
        return {
          backgroundColor: 'primary.50',
          borderColor: 'primary.200',
          titleColor: 'primary.800',
          messageColor: 'primary.700',
        };
    }
  };

  if (!isVisible) {
    return null;
  }

  const styles = getStyles();

  const handleClose = () => {
    setIsVisible(false);
    setTimeout(onClose, 300);
  };

  return (
    <Box
      sx={{
        display: 'flex',
        alignItems: 'flex-start',
        gap: 1.5,
        padding: `${designTokens.spacing.md} ${designTokens.spacing.md}px`,
        borderRadius: 'md',
        border: '1px solid',
        boxShadow: 'var(--elevation-panel)',
        transition: 'all var(--duration-slow) ease',
        animation: 'slideInRight var(--duration-slow) ease',
        backgroundColor: styles.backgroundColor,
        borderColor: styles.borderColor,
      }}
    >
      {getIcon()}
      <Box sx={{ flex: 1, minWidth: 0 }}>
        {title && (
          <Typography
            sx={{ fontWeight: 600, margin: 0, color: styles.titleColor, fontSize: '14px' }}
          >
            {title}
          </Typography>
        )}
        <Typography
          sx={{
            fontSize: '14px',
            margin: title ? '4px 0 0' : 0,
            color: styles.messageColor,
            lineHeight: LINE_HEIGHT.normal,
          }}
        >
          {message}
        </Typography>
        {action && (
          <Button
            size='small'
            onClick={() => {
              action.onClick();
              handleClose();
            }}
            sx={{
              marginTop: '6px',
              padding: '2px 8px',
              fontSize: '13px',
              textTransform: 'none',
              color: styles.titleColor,
              border: '1px solid currentColor',
              borderRadius: 'var(--radius-sm, 4px)',
              '&:hover': { backgroundColor: 'action.hover' },
            }}
          >
            {action.label}
          </Button>
        )}
      </Box>
      <Button
        onClick={handleClose}
        sx={{
          color: 'text.secondary',
          border: 'none',
          background: 'transparent',
          cursor: 'pointer',
          transition: 'color var(--duration-normal)',
          padding: 0.5,
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          minWidth: 'auto',
        }}
        aria-label={i18n.t('shared.notification_provider.k0')}
      >
        <X className={css.il1} />
      </Button>
    </Box>
  );
};

function Toaster() {
  const notifications = useNotificationStore((state) => state.notifications);
  const removeNotification = useNotificationStore((state) => state.removeNotification);

  if (notifications.length === 0) {
    return null;
  }

  return (
    <Box
      sx={{
        position: 'fixed',
        top: `${designTokens.spacing.md}px`,
        right: `${designTokens.spacing.md}px`,
        zIndex: (theme) => theme.zIndex.topmost,
        display: 'flex',
        flexDirection: 'column',
        gap: 1,
        maxWidth: '384px',
        width: 'calc(100% - 32px)',
        pointerEvents: 'auto',
      }}
    >
      {notifications.map((notification) => (
        <Toast
          key={notification.id}
          id={notification.id}
          title={notification.title}
          message={notification.message}
          type={notification.type}
          duration={notification.duration}
          action={notification.action}
          removeNotification={removeNotification}
        />
      ))}
    </Box>
  );
}

interface NotificationProviderProps {
  children: React.ReactNode;
}

export const NotificationProvider: React.FC<NotificationProviderProps> = ({ children }) => {
  return (
    <>
      {children}
      <Toaster />
    </>
  );
};

export default NotificationProvider;
