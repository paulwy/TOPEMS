import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  IconButton,
  Paper,
  Stack,
  Switch,
  Typography,
} from '@mui/material';
import { Bell, RefreshCw } from 'lucide-react';
import { poHealthAlertApi } from '@/api/scm/poHealthAlert';
import type { AlertCenter, AlertItem, Subscription } from '@/api/scm/poHealthAlert';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthAlertDialogProps {
  open: boolean;
  onClose: () => void;
}

const kindColor = (kind: string): 'error' | 'warning' | 'success' | 'info' =>
  kind === 'overdue_action' || kind === 'overdue_receipt'
    ? 'error'
    : kind === 'pending_escalation'
      ? 'warning'
      : 'info';

/**
 * 整改通知订阅（T188）
 *
 * 之前所有信息都得主动点开；这里按事件类型订阅，打开只看自己关心的那几类。
 */
export default function PoHealthAlertDialog({ open, onClose }: PoHealthAlertDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<AlertCenter | null>(null);
  const [sub, setSub] = useState<Subscription | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const [center, subscription] = await Promise.all([
        poHealthAlertApi.center(),
        poHealthAlertApi.subscription(),
      ]);
      setData(center.data);
      setSub(subscription.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_alert.k3', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void fetchData();
  }, [open, fetchData]);

  const toggleKind = async (kind: string, checked: boolean) => {
    if (!sub) return;
    const next = checked ? [...sub.kinds, kind] : sub.kinds.filter((k) => k !== kind);
    setSaving(true);
    try {
      const res = await poHealthAlertApi.save(next);
      setSub(res.data);
      const center = await poHealthAlertApi.center();
      setData(center.data);
      addNotification({ type: 'success', message: t('scm.po_health_alert.k9') });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_alert.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSaving(false);
    }
  };

  const handleAck = async () => {
    try {
      await poHealthAlertApi.ack();
      await fetchData();
      addNotification({ type: 'success', message: t('scm.po_health_alert.k10') });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_alert.k5', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const items = data?.items ?? [];
  const labelOf = (kind: string) => t(`scm.po_health_alert.${kind}`);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Bell size={20} />
        {t('scm.po_health_alert.k1')}
        {data && data.unread > 0 && (
          <Chip
            size='small'
            color='error'
            label={data.unread}
          />
        )}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData()}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={16} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            <Paper
              variant='outlined'
              sx={{ p: 1.5 }}
            >
              <Typography
                variant='subtitle2'
                sx={{ mb: 0.5 }}
              >
                {t('scm.po_health_alert.k6')}
              </Typography>
              <Stack
                direction='row'
                spacing={2}
                sx={{ flexWrap: 'wrap' }}
              >
                {(sub?.available ?? []).map((kind) => (
                  <FormControlLabel
                    key={kind}
                    control={
                      <Switch
                        size='small'
                        checked={(sub?.kinds ?? []).includes(kind)}
                        disabled={saving}
                        onChange={(e) => void toggleKind(kind, e.target.checked)}
                      />
                    }
                    label={<Typography variant='caption'>{labelOf(kind)}</Typography>}
                  />
                ))}
              </Stack>
              {sub && (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {sub.hint}
                </Typography>
              )}
            </Paper>

            {data && (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {data.hint}
              </Typography>
            )}

            {items.length === 0 ? (
              <Alert severity='success'>{t('scm.po_health_alert.k11')}</Alert>
            ) : (
              <Paper variant='outlined'>
                {items.map((it: AlertItem, idx: number) => (
                  <Box
                    key={`${it.kind}-${it.refKey}-${idx}`}
                    sx={{
                      px: 2,
                      py: 1.25,
                      borderTop: idx === 0 ? 'none' : '1px solid',
                      borderColor: 'divider',
                      display: 'flex',
                      alignItems: 'center',
                      gap: 1.5,
                    }}
                  >
                    <Box
                      sx={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        bgcolor: it.unread ? 'error.main' : 'transparent',
                        flexShrink: 0,
                      }}
                    />
                    <Chip
                      size='small'
                      color={kindColor(it.kind)}
                      variant='outlined'
                      label={it.kindLabel}
                      sx={{ minWidth: 92 }}
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ flex: 1 }}
                    >
                      {it.detail}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {it.at}
                    </Typography>
                  </Box>
                ))}
              </Paper>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_alert.k12')}
        </Typography>
        <Button
          size='small'
          onClick={() => void handleAck()}
          disabled={items.length === 0}
        >
          {t('scm.po_health_alert.k2')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_alert.k8')}</Button>
      </DialogActions>
    </Dialog>
  );
}
