import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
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
import { RefreshCw, ShieldAlert } from 'lucide-react';
import { poHealthFollowupEscalationApi } from '@/api/scm/poHealthFollowupEscalation';
import type { EscalationBoard, EscalationRow } from '@/api/scm/poHealthFollowupEscalation';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthFollowupEscalationDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 会议待办逾期升级（T196）
 *
 * 待办逾期只标红，没人往上递。这里把逾期 ≥2 天的待办升级给采购主管，
 * 主管确认后留痕，谁也不能当没看见。
 */
export default function PoHealthFollowupEscalationDialog({
  open,
  onClose,
}: PoHealthFollowupEscalationDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<EscalationBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [running, setRunning] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthFollowupEscalationApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup_escalation.k3', {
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

  const handleRun = async () => {
    setRunning(true);
    try {
      const res = await poHealthFollowupEscalationApi.run();
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_followup_escalation.k9'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup_escalation.k10', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setRunning(false);
    }
  };

  const handleAck = async (row: EscalationRow) => {
    try {
      const res = await poHealthFollowupEscalationApi.ack(row.id);
      setData(res.data);
      addNotification({ type: 'success', message: t('scm.po_health_followup_escalation.k11') });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup_escalation.k12', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={18} />
        {t('scm.po_health_followup_escalation.k0')}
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
            <Alert severity={sevColor(data.severity)}>{data.hint}</Alert>

            <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1.5 }}>
              {[
                { label: t('scm.po_health_followup_escalation.k4'), value: data.pendingCount },
                { label: t('scm.po_health_followup_escalation.k5'), value: data.overdueCount },
                { label: t('scm.po_health_followup_escalation.k6'), value: data.escalatedCount },
                { label: t('scm.po_health_followup_escalation.k7'), value: data.pendingAck },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5, minWidth: 104, flex: '1 1 104px' }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography variant='h6'>{formatNumber(c.value, 0)}</Typography>
                </Paper>
              ))}
            </Box>

            {data.candidates.length > 0 && (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.po_health_followup_escalation.k8')}
                </Typography>
                <Stack spacing={0.8}>
                  {data.candidates.map((c) => (
                    <Paper
                      key={c.followupId}
                      variant='outlined'
                      sx={{ p: 1, borderColor: c.alreadyEscalated ? undefined : 'warning.main' }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {c.title}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={ownerLabel(c.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        />
                        <Chip
                          size='small'
                          color={c.alreadyEscalated ? 'default' : 'warning'}
                          label={c.tierLabel}
                        />
                        {c.alreadyEscalated && (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={t('scm.po_health_followup_escalation.k13')}
                          />
                        )}
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_followup_escalation.k14', {
                            date: c.dueDate,
                            n: c.daysPast,
                          })}
                        </Typography>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              </Box>
            )}

            {data.history.length > 0 && (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.po_health_followup_escalation.k15')}
                </Typography>
                <Stack spacing={0.8}>
                  {data.history.map((h) => (
                    <Paper
                      key={h.id}
                      variant='outlined'
                      sx={{ p: 1 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {h.title}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={ownerLabel(h.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        />
                        <Chip
                          size='small'
                          color={h.status === 'acked' ? 'success' : 'warning'}
                          label={h.statusLabel}
                        />
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_followup_escalation.k16', {
                            to: h.escalateTo,
                            at: h.createdAt,
                          })}
                        </Typography>
                        {h.status === 'sent' && (
                          <Button
                            size='small'
                            onClick={() => void handleAck(h)}
                          >
                            {t('scm.po_health_followup_escalation.k17')}
                          </Button>
                        )}
                        {h.status === 'acked' && (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {t('scm.po_health_followup_escalation.k18', {
                              name: h.ackedName ?? '',
                              at: h.ackedAt ?? '',
                            })}
                          </Typography>
                        )}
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
          {t('scm.po_health_followup_escalation.k2', { date: data?.asOf ?? '' })}
        </Typography>
        <Button
          size='small'
          startIcon={<ShieldAlert size={15} />}
          disabled={running || !data || data.pendingCount === 0}
          onClick={() => void handleRun()}
        >
          {t('scm.po_health_followup_escalation.k1', { n: data?.pendingCount ?? 0 })}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_followup_escalation.k19')}</Button>
      </DialogActions>
    </Dialog>
  );
}
