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
import { Building2, RefreshCw } from 'lucide-react';
import { poHealthEscalationSupplierApi } from '@/api/scm/poHealthEscalationSupplier';
import type {
  EscalationSupplierBoard,
  EscalationSupplierRow,
} from '@/api/scm/poHealthEscalationSupplier';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthEscalationSupplierDialogProps {
  open: boolean;
  onClose: () => void;
}

const riskColor = (risk: string): 'error' | 'warning' | 'default' => {
  if (risk === 'high') return 'error';
  if (risk === 'watch') return 'warning';
  return 'default';
};

/**
 * 供应商维度升级汇总（T180）
 *
 * 升级台账一条行是一次升级动作，同一个供应商的单反复被升、反复没人认，
 * 在台账里只是行数变多。这里换供应商视角：谁被升得最多、谁在重复升、
 * 谁一直不确认、确认平均要拖多久。
 */
export default function PoHealthEscalationSupplierDialog({
  open,
  onClose,
}: PoHealthEscalationSupplierDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<EscalationSupplierBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyRisk, setOnlyRisk] = useState(false);

  const fetchData = useCallback(
    async (riskOnly: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthEscalationSupplierApi.list({ only_risk: riskOnly || undefined });
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_escalation_supplier.k3', {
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
      setOnlyRisk(false);
      void fetchData(false);
    }
  }, [open, fetchData]);

  const rows = data?.rows ?? [];
  const cards = [
    {
      label: t('scm.po_health_escalation_supplier.k4'),
      value: data?.totalSuppliers ?? 0,
      color: 'text.primary',
    },
    {
      label: t('scm.po_health_escalation_supplier.k5'),
      value: data?.totalNotices ?? 0,
      color: 'primary.main',
    },
    {
      label: t('scm.po_health_escalation_supplier.k6'),
      value: data?.pending ?? 0,
      color: 'warning.main',
    },
    {
      label: t('scm.po_health_escalation_supplier.k7'),
      value:
        data?.avgAckHours == null
          ? t('scm.po_health_escalation_supplier.k19')
          : formatNumber(data.avgAckHours, 1),
      color: 'info.main',
    },
  ];

  const hoursText = (v?: number | null) =>
    v == null ? '-' : t('scm.po_health_escalation_supplier.k18', { hours: formatNumber(v, 1) });

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1180px, 96vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Building2 size={18} />
        {t('scm.po_health_escalation_supplier.k8')}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData(onlyRisk)}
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
                severity={data.pending > 0 ? 'warning' : 'info'}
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
                label={t('scm.po_health_escalation_supplier.k9')}
                color={!onlyRisk ? 'primary' : 'default'}
                variant={!onlyRisk ? 'filled' : 'outlined'}
                onClick={() => {
                  setOnlyRisk(false);
                  void fetchData(false);
                }}
              />
              <Chip
                size='small'
                label={t('scm.po_health_escalation_supplier.k10')}
                color={onlyRisk ? 'primary' : 'default'}
                variant={onlyRisk ? 'filled' : 'outlined'}
                onClick={() => {
                  setOnlyRisk(true);
                  void fetchData(true);
                }}
              />
              <Box sx={{ flex: 1 }} />
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_escalation_supplier.k17')}
              </Typography>
            </Stack>

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_escalation_supplier.k11')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.po_health_escalation_supplier.k12')}</TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k5')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k13')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k14')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k6')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k15')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k16')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('scm.po_health_escalation_supplier.k7')}
                      </TableCell>
                      <TableCell>{t('scm.po_health_escalation_supplier.k20')}</TableCell>
                      <TableCell>{t('scm.po_health_escalation_supplier.k21')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r: EscalationSupplierRow) => (
                      <TableRow
                        key={r.supplierName}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.supplierName}</TableCell>
                        <TableCell align='right'>{formatNumber(r.notices, 0)}</TableCell>
                        <TableCell align='right'>{formatNumber(r.pos, 0)}</TableCell>
                        <TableCell align='right'>
                          {r.repeatExtra > 0 ? (
                            <Tooltip
                              title={t('scm.po_health_escalation_supplier.k22', {
                                n: r.repeatExtra,
                              })}
                            >
                              <Chip
                                size='small'
                                color='warning'
                                variant='outlined'
                                label={formatNumber(r.repeatExtra, 0)}
                              />
                            </Tooltip>
                          ) : (
                            formatNumber(0, 0)
                          )}
                        </TableCell>
                        <TableCell align='right'>{formatNumber(r.pending, 0)}</TableCell>
                        <TableCell align='right'>{formatNumber(r.auto, 0)}</TableCell>
                        <TableCell align='right'>
                          {r.daysPastMax == null
                            ? '-'
                            : t('scm.po_health_escalation_supplier.k23', { days: r.daysPastMax })}
                        </TableCell>
                        <TableCell align='right'>{hoursText(r.avgAckHours)}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.lastAt ?? '-'}</TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={riskColor(r.risk)}
                            label={r.riskLabel}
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
          {t('scm.po_health_escalation_supplier.k24')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_escalation_supplier.k25')}</Button>
      </DialogActions>
    </Dialog>
  );
}
