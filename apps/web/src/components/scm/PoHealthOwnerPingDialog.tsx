import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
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
  Typography,
} from '@mui/material';
import { Megaphone, RefreshCw } from 'lucide-react';
import { poHealthOwnerPingApi } from '@/api/scm/poHealthOwnerPing';
import type { PingBoard, PingCandidate, PingRow } from '@/api/scm/poHealthOwnerPing';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthOwnerPingDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 整改提醒定向到人（T189）
 *
 * 周报/对账是主管视角；这一页把提醒真的发给责任人：勾人、发出去、等确认。
 */
export default function PoHealthOwnerPingDialog({ open, onClose }: PoHealthOwnerPingDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<PingBoard | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [sending, setSending] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthOwnerPingApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_ping.k3', {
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

  const toggle = (name: string) => {
    setSelected((prev) => (prev.includes(name) ? prev.filter((n) => n !== name) : [...prev, name]));
  };

  const handleSend = async () => {
    if (selected.length === 0) {
      addNotification({ type: 'warning', message: t('scm.po_health_ping.k7') });
      return;
    }
    setSending(true);
    try {
      const res = await poHealthOwnerPingApi.send(selected);
      const skipped = res.data.skipped ?? [];
      addNotification({
        type: skipped.length > 0 ? 'warning' : 'success',
        message:
          skipped.length > 0
            ? t('scm.po_health_ping.k8', { count: res.data.sent, skipped: skipped.join('、') })
            : t('scm.po_health_ping.k9', { count: res.data.sent }),
      });
      setSelected([]);
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_ping.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSending(false);
    }
  };

  const handleAck = async (row: PingRow) => {
    try {
      await poHealthOwnerPingApi.ack(row.id);
      addNotification({ type: 'success', message: t('scm.po_health_ping.k10') });
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_ping.k5', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const candidates = data?.candidates ?? [];
  const rows = data?.rows ?? [];
  const preview = useMemo<PingCandidate | undefined>(
    () => candidates.find((c) => selected.includes(c.ownerName)),
    [candidates, selected]
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Megaphone size={20} />
        {t('scm.po_health_ping.k1')}
        {data && data.pending > 0 && (
          <Chip
            size='small'
            color='warning'
            label={data.pending}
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
              <Box sx={{ display: 'flex', alignItems: 'center', mb: 1 }}>
                <Typography variant='subtitle2'>{t('scm.po_health_ping.k6')}</Typography>
                <Box sx={{ flex: 1 }} />
                <Button
                  size='small'
                  onClick={() =>
                    setSelected(
                      selected.length === candidates.length
                        ? []
                        : candidates.map((c) => c.ownerName)
                    )
                  }
                  disabled={candidates.length === 0}
                >
                  {selected.length === candidates.length
                    ? t('scm.po_health_ping.k13')
                    : t('scm.po_health_ping.k12')}
                </Button>
                <Button
                  size='small'
                  variant='contained'
                  onClick={() => void handleSend()}
                  disabled={sending}
                >
                  {t('scm.po_health_ping.k2')}
                </Button>
              </Box>
              {candidates.length === 0 ? (
                <Alert severity='success'>{t('scm.po_health_ping.k11')}</Alert>
              ) : (
                candidates.map((c) => (
                  <FormControlLabel
                    key={c.ownerName}
                    sx={{ display: 'flex', m: 0, py: 0.25 }}
                    control={
                      <Checkbox
                        size='small'
                        checked={selected.includes(c.ownerName)}
                        onChange={() => toggle(c.ownerName)}
                      />
                    }
                    label={
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 500 }}
                        >
                          {ownerLabel(c.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={t('scm.po_health_ping.k14', { count: c.openCount })}
                        />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {c.nearestDue
                            ? t('scm.po_health_ping.k15', { date: c.nearestDue })
                            : t('scm.po_health_ping.k16')}
                        </Typography>
                      </Box>
                    }
                  />
                ))
              )}
              {preview && (
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mt: 1 }}
                >
                  {t('scm.po_health_ping.k17', { message: preview.preview })}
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

            {rows.length === 0 ? (
              <Alert severity='info'>{t('scm.po_health_ping.k18')}</Alert>
            ) : (
              <Paper variant='outlined'>
                {rows.map((row, idx) => (
                  <Box
                    key={row.id}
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
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 500, minWidth: 56, whiteSpace: 'nowrap' }}
                    >
                      {ownerLabel(row.ownerName, t('scm.po_health_owner.unassigned_label'))}
                    </Typography>
                    <Chip
                      size='small'
                      color={row.status === 'acked' ? 'success' : 'warning'}
                      variant='outlined'
                      label={row.statusLabel}
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ flex: 1 }}
                    >
                      {t('scm.po_health_ping.k19', {
                        count: row.poCount,
                        nos: row.poNos.join('、'),
                      })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.ackedAt
                        ? t('scm.po_health_ping.k20', {
                            who: row.ackedName ?? '-',
                            at: row.ackedAt,
                          })
                        : row.createdAt}
                    </Typography>
                    {row.status === 'sent' && (
                      <Button
                        size='small'
                        sx={{ whiteSpace: 'nowrap' }}
                        onClick={() => void handleAck(row)}
                      >
                        {t('scm.po_health_ping.k21')}
                      </Button>
                    )}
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
          {t('scm.po_health_ping.k22')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_ping.k23')}</Button>
      </DialogActions>
    </Dialog>
  );
}
