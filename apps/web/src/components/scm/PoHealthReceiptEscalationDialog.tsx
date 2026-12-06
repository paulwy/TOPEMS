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
import { Bell, Megaphone, RefreshCw, Users } from 'lucide-react';
import { poHealthReceiptEscalationApi } from '@/api/scm/poHealthReceiptEscalation';
import type {
  ReceiptEscalationBoard,
  ReceiptEscalationCandidate,
  ReceiptEscalationRow,
} from '@/api/scm/poHealthReceiptEscalation';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthReceiptEscalationDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 供应商回执超时升级（T200）
 *
 * 回执超时只是个红标，没人真去催。这里把超时 ≥3 天的回执升级给采购主管，
 * 主管确认后升级才算落地，形成「发起→超时→升级→确认」闭环。
 */
export default function PoHealthReceiptEscalationDialog({
  open,
  onClose,
}: PoHealthReceiptEscalationDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ReceiptEscalationBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [running, setRunning] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthReceiptEscalationApi.list();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_receipt_escalation.k2', {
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
      const res = await poHealthReceiptEscalationApi.run();
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_receipt_escalation.k13'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_receipt_escalation.k14', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setRunning(false);
    }
  };

  const handleRemind = async (row: ReceiptEscalationRow) => {
    try {
      const res = await poHealthReceiptEscalationApi.remind(row.id);
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_receipt_escalation.k23'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_receipt_escalation.k16', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const handleLeadEscalate = async () => {
    setRunning(true);
    try {
      const res = await poHealthReceiptEscalationApi.leadEscalate();
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_receipt_escalation.k24'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_receipt_escalation.k16', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setRunning(false);
    }
  };

  const handleAck = async (row: ReceiptEscalationRow) => {
    try {
      const res = await poHealthReceiptEscalationApi.ack(row.id);
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_receipt_escalation.k15'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_receipt_escalation.k16', {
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
        <Megaphone size={18} />
        {t('scm.po_health_receipt_escalation.k0')}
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

            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))',
                gap: 1.5,
              }}
            >
              {[
                { label: t('scm.po_health_receipt_escalation.k3'), value: data.pendingCount },
                { label: t('scm.po_health_receipt_escalation.k4'), value: data.overdueCount },
                { label: t('scm.po_health_receipt_escalation.k5'), value: data.escalatedCount },
                {
                  label: t('scm.po_health_receipt_escalation.k6'),
                  value: data.pendingAck,
                  alarm: true,
                },
                {
                  label: t('scm.po_health_receipt_escalation.k25'),
                  value: data.pendingLead,
                  alarm: true,
                },
                { label: t('scm.po_health_receipt_escalation.k26'), value: data.leadEscalated },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography
                    variant='h6'
                    sx={{ color: c.alarm && c.value > 0 ? 'error.main' : 'text.primary' }}
                  >
                    {formatNumber(c.value, 0)}
                  </Typography>
                </Paper>
              ))}
            </Box>

            <Box>
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.po_health_receipt_escalation.k7')}
              </Typography>
              {data.candidates.length === 0 ? (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_receipt_escalation.k8')}
                </Typography>
              ) : (
                <Stack spacing={1}>
                  {data.candidates.map((c: ReceiptEscalationCandidate) => (
                    <Paper
                      key={c.receiptId}
                      variant='outlined'
                      sx={{ p: 1.2 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {c.poNo}
                        </Typography>
                        {c.supplierName && (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={c.supplierName}
                          />
                        )}
                        <Chip
                          size='small'
                          color={c.tier === 'red' ? 'error' : 'warning'}
                          label={c.tierLabel}
                        />
                        {c.alreadyEscalated && (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={t('scm.po_health_receipt_escalation.k9')}
                          />
                        )}
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_receipt_escalation.k10', {
                            date: c.sentDay,
                            n: c.daysPast,
                          })}
                        </Typography>
                      </Box>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {c.requestTitle}
                      </Typography>
                    </Paper>
                  ))}
                </Stack>
              )}
            </Box>

            <Box>
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.po_health_receipt_escalation.k11')}
              </Typography>
              {data.history.length === 0 ? (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_receipt_escalation.k12')}
                </Typography>
              ) : (
                <Stack spacing={1}>
                  {data.history.map((r) => (
                    <Paper
                      key={r.id}
                      variant='outlined'
                      sx={{ p: 1.2, borderColor: r.status === 'sent' ? 'warning.main' : undefined }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {r.poNo}
                        </Typography>
                        {r.supplierName && (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={r.supplierName}
                          />
                        )}
                        <Chip
                          size='small'
                          color={r.status === 'acked' ? 'success' : 'warning'}
                          label={r.statusLabel}
                        />
                        {r.remindCount > 0 && (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={t('scm.po_health_receipt_escalation.k27', { n: r.remindCount })}
                          />
                        )}
                        {r.escalatedToLead && (
                          <Chip
                            size='small'
                            color='error'
                            variant='outlined'
                            label={t('scm.po_health_receipt_escalation.k28', {
                              at: r.leadAt ?? '-',
                            })}
                          />
                        )}
                        <Box sx={{ flex: 1 }} />
                        {r.status === 'sent' ? (
                          <>
                            <Button
                              size='small'
                              startIcon={<Bell size={14} />}
                              onClick={() => void handleRemind(r)}
                            >
                              {t('scm.po_health_receipt_escalation.k29')}
                            </Button>
                            <Button
                              size='small'
                              onClick={() => void handleAck(r)}
                            >
                              {t('scm.po_health_receipt_escalation.k17')}
                            </Button>
                          </>
                        ) : (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {t('scm.po_health_receipt_escalation.k18', {
                              name: r.ackedName ?? '-',
                              at: r.ackedAt ?? '-',
                            })}
                          </Typography>
                        )}
                      </Box>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block' }}
                      >
                        {t('scm.po_health_receipt_escalation.k19', {
                          to: r.escalateTo,
                          at: r.createdAt,
                        })}
                        {r.daysPast != null
                          ? ` · ${t('scm.po_health_receipt_escalation.k20', { n: r.daysPast })}`
                          : ''}
                      </Typography>
                    </Paper>
                  ))}
                </Stack>
              )}
            </Box>
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_receipt_escalation.k1', { date: data?.asOf ?? '' })}
        </Typography>
        <Button
          size='small'
          startIcon={<Users size={15} />}
          onClick={() => void handleLeadEscalate()}
          disabled={!data || data.pendingLead === 0 || running}
        >
          {t('scm.po_health_receipt_escalation.k30', { n: data?.pendingLead ?? 0 })}
        </Button>
        <Button
          size='small'
          startIcon={<Megaphone size={15} />}
          onClick={() => void handleRun()}
          disabled={!data || data.pendingCount === 0 || running}
        >
          {t('scm.po_health_receipt_escalation.k21', { n: data?.pendingCount ?? 0 })}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_receipt_escalation.k22')}</Button>
      </DialogActions>
    </Dialog>
  );
}
