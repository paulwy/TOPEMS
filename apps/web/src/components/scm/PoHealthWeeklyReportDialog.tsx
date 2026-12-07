import { useCallback, useEffect, useState } from 'react';
import {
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
  Typography,
} from '@mui/material';
import { CalendarCheck, Copy, FileText, RefreshCw } from 'lucide-react';
import { poHealthWeeklyReportApi } from '@/api/scm/poHealthWeeklyReport';
import PoHealthFollowupDialog from '@/components/scm/PoHealthFollowupDialog';
import PoHealthSupplierScorecardDialog from '@/components/scm/PoHealthSupplierScorecardDialog';
import type { WeekRow, WeeklyReport } from '@/api/scm/poHealthWeeklyReport';
import { useNotificationStore } from '@/store/notificationStore';
import { formatNumber } from '@/utils/format';
import { useTranslation } from 'react-i18next';

interface PoHealthWeeklyReportDialogProps {
  open: boolean;
  onClose: () => void;
}

const netColor = (net: number): 'error' | 'success' | 'default' =>
  net > 0 ? 'error' : net < 0 ? 'success' : 'default';

/**
 * 整改周报（T185）
 *
 * 趋势看方向、总览看现状；周会要的是能直接念的一段话。
 * 这里按自然周列出进出账，并给一份可复制的纯文本。
 */
export default function PoHealthWeeklyReportDialog({
  open,
  onClose,
}: PoHealthWeeklyReportDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<WeeklyReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [todoOpen, setTodoOpen] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthWeeklyReportApi.get(4);
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_weekly.k3', {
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

  const handleCopy = async () => {
    if (!data) return;
    try {
      await navigator.clipboard.writeText(data.digest);
      addNotification({ type: 'success', message: t('scm.po_health_weekly.k7') });
    } catch {
      addNotification({ type: 'error', message: t('scm.po_health_weekly.k8') });
    }
  };

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <FileText size={20} />
        {t('scm.po_health_weekly.k1')}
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
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_health_weekly.k9')}
            </Typography>

            <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
              <Chip
                size='small'
                variant='outlined'
                label={t('scm.po_health_weekly.k15', {
                  rate: data?.commitmentRate == null ? '—' : `${data.commitmentRate}%`,
                  late: data?.commitmentLate ?? 0,
                })}
                color={data && data.commitmentLate > 0 ? 'warning' : 'default'}
              />
              <Chip
                size='small'
                variant='outlined'
                label={t('scm.po_health_weekly.k16', {
                  n: data?.recurringCount ?? 0,
                  labels: data?.recurringLabels || '—',
                })}
                color={data && data.recurringCount > 0 ? 'error' : 'default'}
              />
              <Chip
                size='small'
                variant='outlined'
                label={t('scm.po_health_weekly.k17', {
                  n: data?.receiptTotal ?? 0,
                  rate: data?.receiptRate ?? 0,
                  hours:
                    data?.receiptAvgHours == null
                      ? '—'
                      : `${formatNumber(data.receiptAvgHours, 1)}h`,
                })}
                color={data && data.receiptRate < 60 ? 'warning' : 'default'}
              />
              {data && data.receiptStale > 0 && (
                <Chip
                  size='small'
                  color='error'
                  label={t('scm.po_health_weekly.k18', { n: data.receiptStale })}
                />
              )}
              {(data?.receiptEscalated ?? 0) > 0 && (
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.po_health_weekly.k19', {
                    n: data?.receiptEscalated ?? 0,
                    pending: data?.receiptEscalationPending ?? 0,
                  })}
                  color={(data?.receiptEscalationPending ?? 0) > 0 ? 'warning' : 'default'}
                />
              )}
              {(data?.supplierLowCount ?? 0) > 0 || (data?.supplierActionsTotal ?? 0) > 0 ? (
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.po_health_weekly.k21', {
                    low: data?.supplierLowCount ?? 0,
                    total: data?.supplierActionsTotal ?? 0,
                    newN: data?.supplierActionsNew ?? 0,
                    closed: data?.supplierActionsClosed ?? 0,
                  })}
                  color={(data?.supplierRelapses ?? 0) > 0 ? 'error' : 'default'}
                />
              ) : null}
              {(data?.supplierActionsOverdue ?? 0) > 0 && (
                <Chip
                  size='small'
                  color='error'
                  label={t('scm.po_health_weekly.k22', { n: data?.supplierActionsOverdue ?? 0 })}
                />
              )}
              {(data?.supplierReviewsKeep ?? 0) +
                (data?.supplierReviewsDowngrade ?? 0) +
                (data?.supplierReviewsBackup ?? 0) >
                0 && (
                <Chip
                  size='small'
                  variant='outlined'
                  onClick={() => setReviewOpen(true)}
                  sx={{ cursor: 'pointer' }}
                  label={t('scm.po_health_weekly.k24', {
                    keep: data?.supplierReviewsKeep ?? 0,
                    down: data?.supplierReviewsDowngrade ?? 0,
                    backup: data?.supplierReviewsBackup ?? 0,
                  })}
                />
              )}
              {(data?.supplierRelapses ?? 0) > 0 && (
                <Chip
                  size='small'
                  color='warning'
                  variant='outlined'
                  label={t('scm.po_health_weekly.k23', { n: data?.supplierRelapses ?? 0 })}
                />
              )}
              {data?.receiptEscalationRate != null && (
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.po_health_weekly.k20', {
                    rate: `${data.receiptEscalationRate}%`,
                  })}
                />
              )}
            </Box>

            <Paper variant='outlined'>
              {rows.map((r: WeekRow, idx: number) => (
                <Box
                  key={`${r.start}-${r.end}`}
                  sx={{
                    px: 2,
                    py: 1.5,
                    borderTop: idx === 0 ? 'none' : '1px solid',
                    borderColor: 'divider',
                  }}
                >
                  <Stack
                    direction='row'
                    spacing={1.5}
                    sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                  >
                    <Typography
                      variant='body2'
                      sx={{ minWidth: 96 }}
                    >
                      {r.start} ~ {r.end}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_weekly.k10', {
                        newCount: r.newActions,
                        closedCount: r.closedActions,
                      })}
                    </Typography>
                    <Chip
                      size='small'
                      color={netColor(r.net)}
                      variant='outlined'
                      label={`${r.net > 0 ? '+' : ''}${r.net} · ${r.note}`}
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_weekly.k11', {
                        escalated: r.escalated,
                        reminded: r.remindedBatches,
                      })}
                    </Typography>
                    <Box sx={{ flex: 1 }} />
                    {r.score !== null && (
                      <Chip
                        size='small'
                        variant='outlined'
                        label={`${t('scm.po_health_weekly.k25', { n: r.score })}`}
                      />
                    )}
                  </Stack>
                  {r.topOwners && (
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ pl: 12 }}
                    >
                      {t('scm.po_health_weekly.k12', { owners: r.topOwners })}
                    </Typography>
                  )}
                </Box>
              ))}
            </Paper>

            {data && (
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mb: 0.5 }}
                >
                  {t('scm.po_health_weekly.k13')}
                </Typography>
                <Paper
                  variant='outlined'
                  sx={{ p: 1.5, bgcolor: 'action.hover', whiteSpace: 'pre-wrap' }}
                >
                  <Typography
                    variant='caption'
                    component='pre'
                    sx={{ m: 0, fontFamily: 'inherit' }}
                  >
                    {data.digest}
                  </Typography>
                </Paper>
              </Box>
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
          {t('scm.po_health_weekly.k14')}
        </Typography>
        <Button
          size='small'
          startIcon={<Copy size={15} />}
          onClick={() => void handleCopy()}
        >
          {t('scm.po_health_weekly.k2')}
        </Button>
        <Button
          size='small'
          startIcon={<CalendarCheck size={15} />}
          onClick={() => setTodoOpen(true)}
        >
          {t('scm.po_health_followup.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_weekly.k6')}</Button>
      </DialogActions>
      <PoHealthFollowupDialog
        open={todoOpen}
        onClose={() => setTodoOpen(false)}
      />
      <PoHealthSupplierScorecardDialog
        open={reviewOpen}
        onClose={() => setReviewOpen(false)}
        initialSort='urgency'
      />
    </Dialog>
  );
}
