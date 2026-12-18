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
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import { RefreshCw, Timer } from 'lucide-react';
import { poHealthSlaApi } from '@/api/scm/poHealthSla';
import type { SlaBoard, SlaOwnerRow } from '@/api/scm/poHealthSla';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthSlaDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 整改处置 SLA 看板（T181）
 *
 * 所有指标都在数「发生了几次」，这里换成时间口径：登记到首次处置多久、
 * 闭环平均几天、超承诺日的单压在谁手上，按责任人排出来谁掉队。
 */
export default function PoHealthSlaDialog({ open, onClose }: PoHealthSlaDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<SlaBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [behindOnly, setBehindOnly] = useState(false);

  const fetchData = useCallback(
    async (onlyBehind: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthSlaApi.list({ behind_only: onlyBehind || undefined });
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_sla.k3', {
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
      setBehindOnly(false);
      void fetchData(false);
    }
  }, [open, fetchData]);

  const rows = data?.rows ?? [];
  const hoursText = (v?: number | null) =>
    v == null ? '-' : t('scm.po_health_sla.k17', { hours: formatNumber(v, 1) });
  const daysText = (v?: number | null) =>
    v == null ? '-' : t('scm.po_health_sla.k18', { days: formatNumber(v, 1) });

  const cards = [
    { label: t('scm.po_health_sla.k4'), value: data?.owners ?? 0, color: 'text.primary' },
    {
      label: t('scm.po_health_sla.k5'),
      value: hoursText(data?.avgRespondHours),
      color: (data?.avgRespondHours ?? 99) <= 24 ? 'success.main' : 'error.main',
    },
    {
      label: t('scm.po_health_sla.k6'),
      value: daysText(data?.avgCloseDays),
      color: (data?.avgCloseDays ?? 99) <= 3 ? 'success.main' : 'error.main',
    },
    {
      label: t('scm.po_health_sla.k7'),
      value: data?.overdueOpen ?? 0,
      color: (data?.overdueOpen ?? 0) > 0 ? 'error.main' : 'success.main',
    },
  ];

  const rateColor = (r: number): 'success' | 'warning' | 'error' => {
    if (r > 0.5) return 'error';
    if (r > 0) return 'warning';
    return 'success';
  };
  const statusColor = (s: string): 'success' | 'warning' | 'error' => {
    if (s === 'ok') return 'success';
    return 'error';
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1180px, 96vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Timer size={18} />
        {t('scm.po_health_sla.k8')}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData(behindOnly)}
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
                    {typeof c.value === 'number' ? formatNumber(c.value, 0) : c.value}
                  </Typography>
                </Paper>
              ))}
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.behind > 0 ? 'warning' : 'success'}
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
                label={t('scm.po_health_sla.k9')}
                color={!behindOnly ? 'primary' : 'default'}
                variant={!behindOnly ? 'filled' : 'outlined'}
                onClick={() => {
                  setBehindOnly(false);
                  void fetchData(false);
                }}
              />
              <Chip
                size='small'
                label={t('scm.po_health_sla.k10')}
                color={behindOnly ? 'primary' : 'default'}
                variant={behindOnly ? 'filled' : 'outlined'}
                onClick={() => {
                  setBehindOnly(true);
                  void fetchData(true);
                }}
              />
              <Box sx={{ flex: 1 }} />
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_sla.k16')}
              </Typography>
            </Stack>

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_sla.k11')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.po_health_sla.k12')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_sla.k13')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_sla.k14')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_sla.k7')}</TableCell>
                      <TableCell sx={{ minWidth: 120 }}>{t('scm.po_health_sla.k19')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_sla.k5')}</TableCell>
                      <TableCell align='right'>{t('scm.po_health_sla.k6')}</TableCell>
                      <TableCell>{t('scm.po_health_sla.k20')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r: SlaOwnerRow) => (
                      <TableRow
                        key={r.ownerKey}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {ownerLabel(r.owner, t('scm.po_health_owner.unassigned_label'))}
                        </TableCell>
                        <TableCell align='right'>{formatNumber(r.orders, 0)}</TableCell>
                        <TableCell align='right'>
                          {formatNumber(r.open, 0)}
                          {r.closed > 0 && (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {t('scm.po_health_sla.k21', { n: r.closed })}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell align='right'>
                          {r.overdueOpen > 0 ? (
                            <Chip
                              size='small'
                              color='error'
                              variant='outlined'
                              label={formatNumber(r.overdueOpen, 0)}
                            />
                          ) : (
                            formatNumber(0, 0)
                          )}
                        </TableCell>
                        <TableCell>
                          <Tooltip
                            title={t('scm.po_health_sla.k22', {
                              rate: formatNumber(r.overdueRate * 100, 0),
                            })}
                          >
                            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                              <LinearProgress
                                variant='determinate'
                                value={Math.min(100, r.overdueRate * 100)}
                                color={rateColor(r.overdueRate)}
                                sx={{ flex: 1, height: 6, borderRadius: 'var(--radius-sm, 4px)' }}
                              />
                              <Typography
                                variant='caption'
                                sx={{ minWidth: 34 }}
                              >
                                {formatNumber(r.overdueRate * 100, 0)}%
                              </Typography>
                            </Box>
                          </Tooltip>
                        </TableCell>
                        <TableCell align='right'>{hoursText(r.avgRespondHours)}</TableCell>
                        <TableCell align='right'>{daysText(r.avgCloseDays)}</TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={statusColor(r.status)}
                            label={r.statusLabel}
                          />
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
          {t('scm.po_health_sla.k23')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_sla.k24')}</Button>
      </DialogActions>
    </Dialog>
  );
}
