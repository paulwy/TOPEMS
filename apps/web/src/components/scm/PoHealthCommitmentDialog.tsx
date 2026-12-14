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
  LinearProgress,
  Paper,
  Stack,
  Typography,
} from '@mui/material';
import {
  AlertTriangle,
  CheckCircle2,
  ClipboardCheck,
  Gauge,
  RefreshCw,
  Timer,
  Users,
} from 'lucide-react';
import { poHealthCommitmentApi } from '@/api/scm/poHealthCommitment';
import { poHealthFollowupApi } from '@/api/scm/poHealthFollowup';
import PoHealthFollowupDialog from '@/components/scm/PoHealthFollowupDialog';
import type {
  CommitLateRow,
  CommitOverdueRow,
  CommitmentBoard,
} from '@/api/scm/poHealthCommitment';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthCommitmentDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 整改承诺兑现（T191）
 *
 * 前面都在往前推，主管真正被问的是「答应的事有几件按时做到」。
 * 这里只看结果：按期率、平均延误、按人的兑现情况、还在过期的单。
 */
export default function PoHealthCommitmentDialog({ open, onClose }: PoHealthCommitmentDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<CommitmentBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [todoOpen, setTodoOpen] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthCommitmentApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_commit.k3', {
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

  const handleGenerate = async () => {
    try {
      const res = await poHealthFollowupApi.generate('commitment');
      addNotification({ type: 'success', message: res.message || t('scm.po_health_commit.k29') });
      setTodoOpen(true);
      void fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_commit.k30', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const rate = data?.onTimeRate;
  const avgLate = data?.avgLateDays;
  const owners = data?.owners ?? [];
  const overdue = data?.overdue ?? [];
  const lateList = data?.lateList ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Gauge size={18} />
        {t('scm.po_health_commit.k0')}
        <Box sx={{ flex: 1 }} />
        {data && (
          <Chip
            size='small'
            label={t(`scm.po_health_commit.sev_${data.severity}`)}
            color={sevColor(data.severity)}
          />
        )}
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
        {loading && <LinearProgress sx={{ mb: 2 }} />}
        {data && (
          <Stack spacing={2}>
            <Alert
              severity={sevColor(data.severity)}
              icon={<Timer size={18} />}
            >
              {data.hint}
            </Alert>

            <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1.5 }}>
              {[
                {
                  label: t('scm.po_health_commit.k4'),
                  value: formatNumber(data.promised, 0),
                  tone: 'default',
                },
                {
                  label: t('scm.po_health_commit.k5'),
                  value: formatNumber(data.onTime, 0),
                  tone: 'ok',
                },
                {
                  label: t('scm.po_health_commit.k6'),
                  value: formatNumber(data.late, 0),
                  tone: 'watch',
                },
                {
                  label: t('scm.po_health_commit.k7'),
                  value: formatNumber(data.openOverdue, 0),
                  tone: 'alert',
                },
                {
                  label: t('scm.po_health_commit.k8'),
                  value: rate === null ? '—' : `${rate}%`,
                  tone: 'default',
                },
                {
                  label: t('scm.po_health_commit.k9'),
                  value: avgLate == null ? '—' : avgLate.toFixed(1),
                  tone: 'default',
                },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5, minWidth: 108, flex: '1 1 108px' }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography
                    variant='h6'
                    sx={{
                      color:
                        c.tone === 'alert'
                          ? 'error.main'
                          : c.tone === 'watch'
                            ? 'warning.main'
                            : c.tone === 'ok'
                              ? 'success.main'
                              : 'text.primary',
                    }}
                  >
                    {c.value}
                  </Typography>
                </Paper>
              ))}
            </Box>

            <Box>
              <Stack
                direction='row'
                spacing={0.8}
                sx={{ alignItems: 'center', mb: 1 }}
              >
                <Users size={16} />
                <Typography variant='subtitle2'>{t('scm.po_health_commit.k10')}</Typography>
              </Stack>
              {owners.length === 0 ? (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_commit.k11')}
                </Typography>
              ) : (
                <Stack spacing={1}>
                  {owners.map((o) => (
                    <Paper
                      key={o.ownerName}
                      variant='outlined'
                      sx={{ p: 1.2 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.6 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {ownerLabel(o.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={t('scm.po_health_commit.k14', { n: o.promised })}
                        />
                        {o.openOverdue > 0 && (
                          <Chip
                            size='small'
                            color='error'
                            label={t('scm.po_health_commit.k15', { n: o.openOverdue })}
                          />
                        )}
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {o.onTimeRate === null
                            ? t('scm.po_health_commit.k16')
                            : t('scm.po_health_commit.k17', { rate: `${o.onTimeRate}%` })}
                        </Typography>
                      </Box>
                      <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
                        <Typography
                          variant='caption'
                          sx={{ color: 'success.main' }}
                        >
                          {t('scm.po_health_commit.k18')} {formatNumber(o.onTime, 0)}
                        </Typography>
                        <Typography
                          variant='caption'
                          sx={{ color: 'warning.main' }}
                        >
                          {t('scm.po_health_commit.k19')} {formatNumber(o.late, 0)}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_commit.k20')} {formatNumber(o.openIntime, 0)}
                        </Typography>
                        <Typography
                          variant='caption'
                          sx={{ color: 'error.main' }}
                        >
                          {t('scm.po_health_commit.k21')} {formatNumber(o.openOverdue, 0)}
                        </Typography>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              )}
            </Box>

            <Box>
              <Stack
                direction='row'
                spacing={0.8}
                sx={{ alignItems: 'center', mb: 1 }}
              >
                <AlertTriangle size={16} />
                <Typography variant='subtitle2'>{t('scm.po_health_commit.k12')}</Typography>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_commit.k22')}
                </Typography>
              </Stack>
              {overdue.length === 0 ? (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_commit.k23')}
                </Typography>
              ) : (
                <Stack spacing={0.8}>
                  {overdue.map((r: CommitOverdueRow) => (
                    <Paper
                      key={r.poNo}
                      variant='outlined'
                      sx={{ p: 1 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {r.poNo}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        />
                        <Chip
                          size='small'
                          variant='outlined'
                          label={r.statusLabel}
                        />
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_commit.k24', { date: r.dueDate })}
                        </Typography>
                        <Chip
                          size='small'
                          color='error'
                          label={t('scm.po_health_commit.k25', { n: r.daysOverdue })}
                        />
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              )}
            </Box>

            {lateList.length > 0 && (
              <Box>
                <Stack
                  direction='row'
                  spacing={0.8}
                  sx={{ alignItems: 'center', mb: 1 }}
                >
                  <CheckCircle2 size={16} />
                  <Typography variant='subtitle2'>{t('scm.po_health_commit.k13')}</Typography>
                </Stack>
                <Stack spacing={0.8}>
                  {lateList.map((r: CommitLateRow) => (
                    <Paper
                      key={r.poNo}
                      variant='outlined'
                      sx={{ p: 1 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {r.poNo}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        />
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_commit.k26', {
                            due: r.dueDate,
                            closed: r.closedOn,
                          })}
                        </Typography>
                        <Typography
                          variant='caption'
                          sx={{ color: 'warning.main' }}
                        >
                          {t('scm.po_health_commit.k27', { n: r.daysLate })}
                        </Typography>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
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
          {t('scm.po_health_commit.k2', { date: data?.asOf ?? '' })}
        </Typography>
        <Button
          size='small'
          startIcon={<ClipboardCheck size={15} />}
          onClick={() => void handleGenerate()}
          disabled={!data || data.openOverdue === 0}
        >
          {t('scm.po_health_commit.k28')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_commit.k1')}</Button>
      </DialogActions>
      <PoHealthFollowupDialog
        open={todoOpen}
        onClose={() => setTodoOpen(false)}
      />
    </Dialog>
  );
}
