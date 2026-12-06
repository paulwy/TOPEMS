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
  IconButton,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import { CheckCircle2, MailCheck, RefreshCw } from 'lucide-react';
import { poHealthReminderReceiptApi } from '@/api/scm/poHealthReminderReceipt';
import type { ReceiptBoard, ReceiptRow } from '@/api/scm/poHealthReminderReceipt';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthReminderReceiptDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 催办回执台账（T182）
 *
 * 催办发出去只有「发了什么」，没有「对方认没认」。这里按批次补回执：
 * 超过 24 小时没人认的批次排最前，接收人点一下「已收到」才算这件事办完。
 */
export default function PoHealthReminderReceiptDialog({
  open,
  onClose,
}: PoHealthReminderReceiptDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ReceiptBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [acking, setAcking] = useState<string | null>(null);
  const [pendingOnly, setPendingOnly] = useState(false);

  const fetchData = useCallback(
    async (onlyPending: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthReminderReceiptApi.list({
          pending_only: onlyPending || undefined,
        });
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_reminder_receipt.k3', {
            message: e instanceof Error ? e.message : String(e),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (open) {
      setPendingOnly(false);
      void fetchData(false);
    }
  }, [open, fetchData]);

  const handleAck = async (row: ReceiptRow) => {
    setAcking(row.batchNo);
    try {
      const res = await poHealthReminderReceiptApi.ack(
        row.batchNo,
        t('scm.po_health_reminder_receipt.k26')
      );
      addNotification({ type: 'success', message: res.data.hint });
      await fetchData(pendingOnly);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_reminder_receipt.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setAcking(null);
    }
  };

  const rows = data?.rows ?? [];
  const oldest = data?.oldestHours ?? 0;
  const cards = [
    {
      label: t('scm.po_health_reminder_receipt.k5'),
      text: formatNumber(data?.batches ?? 0, 0),
      color: 'text.primary',
    },
    {
      label: t('scm.po_health_reminder_receipt.k6'),
      text: formatNumber(data?.pending ?? 0, 0),
      color: 'warning.main',
    },
    {
      label: t('scm.po_health_reminder_receipt.k7'),
      text: formatNumber(data?.acked ?? 0, 0),
      color: 'success.main',
    },
    {
      label: t('scm.po_health_reminder_receipt.k8'),
      text: oldest === 0 ? '-' : t('scm.po_health_reminder_receipt.k18', { hours: oldest }),
      color: oldest >= 24 ? 'error.main' : 'text.secondary',
    },
  ];

  const statusColor = (s: string): 'success' | 'warning' | 'error' => {
    if (s === 'acked') return 'success';
    if (s === 'overdue') return 'error';
    return 'warning';
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1160px, 96vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <MailCheck size={18} />
        {t('scm.po_health_reminder_receipt.k9')}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData(pendingOnly)}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={14} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ py: 8, textAlign: 'center' }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, flexWrap: 'wrap' }}
              useFlexGap
            >
              {cards.map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ px: 2, py: 1, minWidth: 120 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography
                    variant='h6'
                    sx={{ color: c.color }}
                  >
                    {c.text}
                  </Typography>
                </Paper>
              ))}
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.overdue > 0 ? 'error' : data.pending > 0 ? 'warning' : 'success'}
                sx={{ mb: 2 }}
              >
                {data.hint}
              </Alert>
            )}

            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 2, alignItems: 'center' }}
              useFlexGap
            >
              <Chip
                size='small'
                label={t('scm.po_health_reminder_receipt.k10')}
                color={!pendingOnly ? 'primary' : 'default'}
                variant={!pendingOnly ? 'filled' : 'outlined'}
                onClick={() => {
                  setPendingOnly(false);
                  void fetchData(false);
                }}
              />
              <Chip
                size='small'
                label={t('scm.po_health_reminder_receipt.k11')}
                color={pendingOnly ? 'primary' : 'default'}
                variant={pendingOnly ? 'filled' : 'outlined'}
                onClick={() => {
                  setPendingOnly(true);
                  void fetchData(true);
                }}
              />
              <Box sx={{ flex: 1 }} />
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_reminder_receipt.k20')}
              </Typography>
            </Stack>

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_reminder_receipt.k12')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.po_health_reminder_receipt.k13')}</TableCell>
                      <TableCell>{t('scm.po_health_reminder_receipt.k14')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_reminder_receipt.k15')}</TableCell>
                      <TableCell>{t('scm.po_health_reminder_receipt.k16')}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_reminder_receipt.k17')}
                      </TableCell>
                      <TableCell align='right'>{t('scm.po_health_reminder_receipt.k21')}</TableCell>
                      <TableCell>{t('scm.po_health_reminder_receipt.k22')}</TableCell>
                      <TableCell>{t('scm.po_health_reminder_receipt.k23')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r: ReceiptRow) => (
                      <TableRow
                        key={r.batchNo}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap', fontFamily: 'monospace' }}>
                          {r.batchNo.slice(0, 8)}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.levelLabel}</TableCell>
                        <TableCell align='right'>{formatNumber(r.poCount, 0)}</TableCell>
                        <TableCell>{r.ownerText}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.sentAt ?? '-'}</TableCell>
                        <TableCell align='right'>
                          {r.status === 'acked'
                            ? '-'
                            : t('scm.po_health_reminder_receipt.k18', { hours: r.hours })}
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={statusColor(r.status)}
                            label={r.statusLabel}
                          />
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.status === 'acked' ? (
                            <Tooltip title={r.note ?? ''}>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {r.ackedAt ?? '-'}
                                {r.ackedName ? ` · ${r.ackedName}` : ''}
                              </Typography>
                            </Tooltip>
                          ) : (
                            <Button
                              size='small'
                              startIcon={<CheckCircle2 size={14} />}
                              disabled={acking === r.batchNo}
                              onClick={() => void handleAck(r)}
                            >
                              {t('scm.po_health_reminder_receipt.k24')}
                            </Button>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_reminder_receipt.k25')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_reminder_receipt.k27')}</Button>
      </DialogActions>
    </Dialog>
  );
}
