import { designTokens } from '@topems/tokens';
import React, { useCallback, useEffect, useState } from 'react';
import { Bell, Send } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Button, Toggle } from '@/components/ui';
import pushConfigApi from '@/api/notification/pushConfig';
import {
  disableWebPush,
  enableWebPush,
  getCurrentSubscription,
  isWebPushSupported,
  type WebPushState,
} from '@/lib/webPush';
import { logger } from '@/utils/logger';

/**
 * 通知设置里的「浏览器推送」区块（B416）。
 *
 * 开关是真实链路：权限 → PushSubscription → 上报后端；关闭时本地 unsubscribe + 后端删除。
 * 「发送测试通知」走后端真投递（RFC 8291 加密 + VAPID），失败原因按后端返回的
 * delivered/removed 计数展示，不做前端假装成功。
 */
export interface WebPushSettingsProps {
  onNotify?: (message: string, type: 'success' | 'error' | 'info') => void;
}

export const WebPushSettings: React.FC<WebPushSettingsProps> = ({ onNotify }) => {
  const { t } = useTranslation();
  const [state, setState] = useState<WebPushState | 'checking'>('checking');
  const [busy, setBusy] = useState(false);
  const [deviceCount, setDeviceCount] = useState(0);

  const refresh = useCallback(async () => {
    if (!isWebPushSupported()) {
      setState('unsupported');
      return;
    }
    try {
      const subscription = await getCurrentSubscription();
      if (subscription) {
        setState('subscribed');
      } else if (typeof Notification !== 'undefined' && Notification.permission === 'denied') {
        setState('denied');
      } else if (typeof Notification !== 'undefined' && Notification.permission === 'granted') {
        setState('granted');
      } else {
        setState('default');
      }
      const resp = await pushConfigApi.listSubscriptions();
      setDeviceCount(resp?.data?.items?.length ?? 0);
    } catch (error) {
      logger.error('[web-push] 读取推送状态失败', error);
      setState('error');
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleToggle = async (next: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      const result = next ? await enableWebPush() : await disableWebPush();
      if (!result.ok) {
        const key =
          result.state === 'denied'
            ? 'notification.web_push.status_denied'
            : result.state === 'unsupported'
              ? 'notification.web_push.status_unsupported'
              : 'notification.web_push.status_error';
        onNotify?.(t(key), 'error');
      } else {
        onNotify?.(
          t(next ? 'notification.web_push.status_granted' : 'notification.web_push.status_default'),
          'success'
        );
      }
    } finally {
      setBusy(false);
      await refresh();
    }
  };

  const handleTest = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const resp = await pushConfigApi.testPush({
        channel_type: 'web',
        title: t('notification.web_push.label'),
        content: t('notification.web_push.test_ok'),
      });
      const data = resp?.data;
      if (resp?.success && (data?.delivered ?? 0) > 0) {
        onNotify?.(t('notification.web_push.test_ok'), 'success');
      } else if (resp?.code === 409) {
        onNotify?.(t('notification.web_push.test_none'), 'info');
      } else {
        onNotify?.(
          data?.error_detail || resp?.message || t('notification.web_push.test_fail'),
          'error'
        );
      }
    } catch (error) {
      logger.error('[web-push] 发送测试通知失败', error);
      onNotify?.(t('notification.web_push.test_fail'), 'error');
    } finally {
      setBusy(false);
      await refresh();
    }
  };

  const statusKey: Record<string, string> = {
    checking: 'notification.web_push.status_checking',
    unsupported: 'notification.web_push.status_unsupported',
    denied: 'notification.web_push.status_denied',
    default: 'notification.web_push.status_default',
    granted: 'notification.web_push.status_granted',
    subscribed: 'notification.web_push.status_granted',
    error: 'notification.web_push.status_error',
  };

  const enabled = state === 'subscribed';

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 'var(--space-2)',
        padding: 'var(--space-3)',
        border: '1px solid var(--divider)',
        borderRadius: 'var(--radius-md, 8px)',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'flex-start',
          justifyContent: 'space-between',
          gap: 'var(--space-3)',
        }}
      >
        <div>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              fontWeight: 600,
            }}
          >
            <Bell size={14} />
            {t('notification.web_push.label')}
          </div>
          <div
            style={{
              color: 'var(--text-secondary)',
              fontSize: designTokens.typography.fontSize.xs,
              marginTop: 'var(--space-1)',
            }}
          >
            {t('notification.web_push.desc')}
          </div>
          <div
            style={{
              color: 'var(--text-tertiary)',
              fontSize: designTokens.typography.fontSize.xs,
              marginTop: 'var(--space-1)',
            }}
          >
            {t(statusKey[state] ?? 'notification.web_push.status_error')}
            {deviceCount > 0 ? ` · ${t('notification.web_push.devices')}: ${deviceCount}` : ''}
          </div>
        </div>
        <Toggle
          checked={enabled}
          disabled={busy || state === 'unsupported' || state === 'checking' || state === 'denied'}
          onChange={(next: boolean) => {
            void handleToggle(next);
          }}
        />
      </div>
      <div>
        <Button
          size='sm'
          variant='ghost'
          leftIcon={<Send size={14} />}
          disabled={busy || !enabled}
          onClick={() => {
            void handleTest();
          }}
        >
          {t('notification.web_push.test')}
        </Button>
      </div>
    </div>
  );
};

export default WebPushSettings;
