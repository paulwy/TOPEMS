import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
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
  Divider,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TableContainer,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { CheckCircle, Clock, Download, RefreshCw, ShieldAlert, Truck } from 'lucide-react';
import { supplierDeliveryApi } from '@/api/scm/supplierDelivery';
import type { DeliveryPerformance, SupplierDeliveryRow } from '@/api/scm/supplierDelivery';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface SupplierDeliveryDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const fixed = (v?: number | null, digits = 1) =>
  v === null || v === undefined ? '-' : v.toFixed(digits);

/**
 * 供应商交付绩效（T87）
 *
 * 左边是「手填的交付分」，右边是「实际交期算出来的分」，差多少一眼看见；
 * 每行可以单独回写，也可以一次把窗口内所有供应商刷进评估单。
 */
export default function SupplierDeliveryDialog({
  open,
  onClose,
  onChanged,
}: SupplierDeliveryDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<DeliveryPerformance | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [batchBusy, setBatchBusy] = useState(false);
  const [days, setDays] = useState(90);
  const [lastMessage, setLastMessage] = useState<string | null>(null);

  const load = async (windowDays = days) => {
    setLoading(true);
    try {
      const res = await supplierDeliveryApi.performance({ days: windowDays, limit: 200 });
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.supplier_delivery.k2', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setLastMessage(null);
      void load(days);
    }
  }, [open]);

  const changeDays = (next: number) => {
    setDays(next);
    void load(next);
  };

  const writeOne = async (row: SupplierDeliveryRow) => {
    setBusyId(row.supplierId);
    try {
      const res = await supplierDeliveryApi.writeback(row.supplierId, { days });
      const r = res.data;
      setLastMessage(
        t('scm.supplier_delivery.k13', {
          name: row.supplierName ?? '-',
          from: fixed(r?.previousScore, 1),
          to: fixed(r?.deliveryScore, 1),
          no: r?.evaluationNo ?? '-',
        })
      );
      addNotification({ type: 'success', message: t('scm.supplier_delivery.k14') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.supplier_delivery.k15', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const writeBatch = async () => {
    setBatchBusy(true);
    try {
      const res = await supplierDeliveryApi.writebackBatch({ days });
      const r = res.data;
      setLastMessage(
        t('scm.supplier_delivery.k16', {
          written: r?.written ?? 0,
          created: r?.created ?? 0,
          skipped: r?.skipped ?? 0,
        })
      );
      addNotification({ type: 'success', message: t('scm.supplier_delivery.k17') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.supplier_delivery.k18', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBatchBusy(false);
    }
  };

  const summary = data?.summary;
  const items = data?.items ?? [];

  const scoreChip = (row: SupplierDeliveryRow) => {
    const score = row.deliveryScore;
    if (score === null || score === undefined) {
      return (
        <Chip
          size='small'
          variant='outlined'
          label={t('scm.supplier_delivery.k6')}
        />
      );
    }
    if (score >= 90) {
      return (
        <Chip
          size='small'
          color='success'
          icon={<CheckCircle size={14} />}
          label={fixed(score)}
        />
      );
    }
    if (score >= 75) {
      return (
        <Chip
          size='small'
          color='warning'
          icon={<Clock size={14} />}
          label={fixed(score)}
        />
      );
    }
    return (
      <Chip
        size='small'
        color='error'
        icon={<ShieldAlert size={14} />}
        label={fixed(score)}
      />
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Truck size={20} />
        {t('scm.supplier_delivery.k0')}
        <Box sx={{ flex: 1 }} />
        <ToggleButtonGroup
          size='small'
          exclusive
          value={days}
          onChange={(_, v) => {
            if (v) changeDays(v as number);
          }}
        >
          <ToggleButton value={30}>{t('scm.supplier_delivery.k7')}</ToggleButton>
          <ToggleButton value={90}>{t('scm.supplier_delivery.k8')}</ToggleButton>
          <ToggleButton value={180}>{t('scm.supplier_delivery.k9')}</ToggleButton>
        </ToggleButtonGroup>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_delivery.k19')}
            </Typography>
            <Typography variant='h6'>{summary?.suppliers ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_delivery.k20')}
            </Typography>
            <Typography variant='h6'>{fixed(summary?.avgOtdRate, 1)}%</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_delivery.k21')}
            </Typography>
            <Typography variant='h6'>{summary?.overdueOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_delivery.k22')}
            </Typography>
            <Typography variant='h6'>{fixed(summary?.avgDelayDays, 1)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_delivery.k23')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {summary?.droppedSuppliers ?? 0}
            </Typography>
          </Paper>
        </Stack>

        {lastMessage ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
            sx={{ mb: 2 }}
          >
            {lastMessage}
          </Alert>
        ) : null}

        {summary?.worstSupplier && (summary?.worstScore ?? 100) < 75 ? (
          <Alert
            severity='warning'
            icon={<ShieldAlert size={18} />}
            sx={{ mb: 2 }}
          >
            {t('scm.supplier_delivery.k24', {
              name: summary.worstSupplier,
              score: fixed(summary.worstScore),
              overdue: summary.overdueOrders ?? 0,
            })}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.supplier_delivery.k10', { days })}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 460 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 176 }}>{t('scm.supplier_delivery.k25')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 56 }}
                  >
                    {t('scm.supplier_delivery.k26')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 62 }}
                  >
                    {t('scm.supplier_delivery.k27')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 56 }}
                  >
                    {t('scm.supplier_delivery.k28')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 56 }}
                  >
                    {t('scm.supplier_delivery.k29')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 88 }}
                  >
                    {t('scm.supplier_delivery.k30')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 70 }}
                  >
                    {t('scm.supplier_delivery.k31')}
                  </TableCell>
                  <TableCell sx={{ width: 124 }}>{t('scm.supplier_delivery.k32')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96 }}
                  >
                    {t('scm.supplier_delivery.k33')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96 }}
                  >
                    {t('scm.supplier_delivery.k34')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.supplierId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName ?? '-'}
                      </Typography>
                      {row.evaluationNo ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {row.evaluationNo}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.orders}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.deliveredOrders}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.onTimeOrders}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ color: row.lateOrders > 0 ? 'warning.main' : 'inherit' }}
                      >
                        {row.lateOrders}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{
                          color: row.overdueOrders > 0 ? 'error.main' : 'inherit',
                          fontWeight: row.overdueOrders > 0 ? 600 : 400,
                        }}
                      >
                        {row.overdueOrders > 0
                          ? t('scm.supplier_delivery.k36', { n: row.overdueOrders })
                          : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.deliveredOrders > 0 ? `${fixed(row.otdRate, 1)}%` : '-'}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ alignItems: 'center' }}
                      >
                        {scoreChip(row)}
                        {row.scoreGap !== null &&
                        row.scoreGap !== undefined &&
                        Math.abs(row.scoreGap) >= 5 ? (
                          <Tooltip title={t('scm.supplier_delivery.k37')}>
                            <Typography
                              variant='caption'
                              sx={{
                                color: row.scoreGap > 0 ? 'error.main' : 'warning.main',
                                fontWeight: 600,
                              }}
                            >
                              {row.scoreGap > 0 ? '+' : ''}
                              {fixed(row.scoreGap)}
                            </Typography>
                          </Tooltip>
                        ) : null}
                      </Stack>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {fixed(row.evaluationScore, 1)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.deliveryScore === null || row.deliveryScore === undefined ? (
                        <Typography
                          variant='caption'
                          color='text.disabled'
                        >
                          -
                        </Typography>
                      ) : (
                        <Button
                          size='small'
                          variant='outlined'
                          disabled={busyId === row.supplierId}
                          onClick={() => void writeOne(row)}
                        >
                          {busyId === row.supplierId
                            ? t('scm.supplier_delivery.k35')
                            : t('scm.supplier_delivery.k5')}
                        </Button>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <Divider />
      <DialogActions sx={{ px: 3, py: 2 }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mr: 'auto' }}
        >
          {t('scm.supplier_delivery.k38', {
            orders: summary?.orders ?? 0,
            onTime: summary?.onTimeOrders ?? 0,
            late: summary?.lateOrders ?? 0,
          })}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_delivery.k3')}</Button>
        <Button
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load()}
        >
          {t('scm.supplier_delivery.k4')}
        </Button>
        <Button
          variant='contained'
          startIcon={<Download size={16} />}
          disabled={batchBusy || loading || items.length === 0}
          onClick={() => void writeBatch()}
        >
          {batchBusy ? t('scm.supplier_delivery.k35') : t('scm.supplier_delivery.k11')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
