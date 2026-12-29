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
  Typography,
} from '@mui/material';
import { CheckCircle, PackageCheck, RefreshCw, ShieldAlert, Truck, XCircle } from 'lucide-react';
import { orderFulfillmentApi } from '@/api/scm/orderFulfillment';
import type { FulfillmentLedger, FulfillmentRow } from '@/api/scm/orderFulfillment';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface OrderFulfillmentDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const num = (v?: number | null) =>
  v === null || v === undefined ? '-' : v.toLocaleString('zh-CN', { maximumFractionDigits: 3 });

/**
 * 采购订单履约台账（T86）
 *
 * 订单量 / 已到货 / 在途 / 已入库 / 未交量摆一行，结论分七档：
 * 已收尾、超收、完全交货、到货未入库、部分交货、在途、从未交货。
 * 到货未入库的可以一键补建入库单；部分交货的可以把尾量结案。
 */
export default function OrderFulfillmentDialog({
  open,
  onClose,
  onChanged,
}: OrderFulfillmentDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<FulfillmentLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [lastMessage, setLastMessage] = useState<string | null>(null);
  const [onlyAttention, setOnlyAttention] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const res = await orderFulfillmentApi.ledger({ limit: 200 });
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_fulfillment.k2', {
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
      void load();
    }
  }, [open]);

  const adopt = async (row: FulfillmentRow) => {
    setBusyId(row.id);
    try {
      const res = await orderFulfillmentApi.adoptArrival(row.id);
      setLastMessage(
        t('scm.order_fulfillment.k13', {
          no: row.poNo,
          inbound: res.data?.inboundOrderNumber ?? '-',
        })
      );
      addNotification({ type: 'success', message: t('scm.order_fulfillment.k14') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_fulfillment.k15', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const closeShort = async (row: FulfillmentRow) => {
    setBusyId(row.id);
    try {
      const res = await orderFulfillmentApi.closeShort(row.id);
      setLastMessage(
        t('scm.order_fulfillment.k16', {
          no: row.poNo,
          short: num(res.data?.shortClosedQuantity ?? row.remainingQuantity),
        })
      );
      addNotification({ type: 'success', message: t('scm.order_fulfillment.k17') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_fulfillment.k18', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const stateChip = (state: string) => {
    switch (state) {
      case 'complete':
        return (
          <Chip
            size='small'
            color='success'
            icon={<CheckCircle size={14} />}
            label={t('scm.order_fulfillment.k5')}
          />
        );
      case 'over':
        return (
          <Chip
            size='small'
            color='error'
            icon={<ShieldAlert size={14} />}
            label={t('scm.order_fulfillment.k6')}
          />
        );
      case 'awaiting_inbound':
        return (
          <Chip
            size='small'
            color='warning'
            icon={<Truck size={14} />}
            label={t('scm.order_fulfillment.k7')}
          />
        );
      case 'partial':
        return (
          <Chip
            size='small'
            color='warning'
            icon={<PackageCheck size={14} />}
            label={t('scm.order_fulfillment.k8')}
          />
        );
      case 'in_transit':
        return (
          <Chip
            size='small'
            color='info'
            icon={<Truck size={14} />}
            label={t('scm.order_fulfillment.k9')}
          />
        );
      case 'settled':
        return (
          <Chip
            size='small'
            variant='outlined'
            label={t('scm.order_fulfillment.k10')}
          />
        );
      default:
        return (
          <Chip
            size='small'
            variant='outlined'
            icon={<XCircle size={14} />}
            label={t('scm.order_fulfillment.k11')}
          />
        );
    }
  };

  const summary = data?.summary;
  const all = data?.items ?? [];
  const items = onlyAttention
    ? all.filter(
        (r) => r.state === 'awaiting_inbound' || r.state === 'partial' || r.state === 'over'
      )
    : all;
  const attention =
    (summary?.awaitingInbound ?? 0) + (summary?.partialOrders ?? 0) + (summary?.overReceived ?? 0);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <PackageCheck size={20} />
        {t('scm.order_fulfillment.k0')}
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
              {t('scm.order_fulfillment.k19')}
            </Typography>
            <Typography variant='h6'>{summary?.totalOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.order_fulfillment.k7')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {summary?.awaitingInbound ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.order_fulfillment.k8')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {summary?.partialOrders ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.order_fulfillment.k20')}
            </Typography>
            <Typography variant='h6'>{num(summary?.remainingQuantity ?? 0)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.order_fulfillment.k21')}
            </Typography>
            <Typography
              variant='h6'
              color='text.secondary'
            >
              {num(summary?.shortClosedQuantity ?? 0)}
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

        {attention > 0 ? (
          <Alert
            severity='warning'
            icon={<ShieldAlert size={18} />}
            sx={{ mb: 2 }}
          >
            {t('scm.order_fulfillment.k22', {
              inbound: summary?.awaitingInbound ?? 0,
              partial: summary?.partialOrders ?? 0,
              over: summary?.overReceived ?? 0,
            })}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          sx={{ justifyContent: 'flex-end', mb: 1 }}
        >
          <Button
            size='small'
            variant={onlyAttention ? 'contained' : 'outlined'}
            onClick={() => setOnlyAttention((v) => !v)}
          >
            {onlyAttention ? t('scm.order_fulfillment.k23') : t('scm.order_fulfillment.k24')}
          </Button>
        </Stack>

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
          >
            {t('scm.order_fulfillment.k12')}
          </Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 460 }}>
            <Table
              size='small'
              stickyHeader
              sx={{
                tableLayout: 'fixed',
                '& td, & th': { verticalAlign: 'middle', px: 1.5 },
              }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 176 }}>{t('scm.order_fulfillment.k25')}</TableCell>
                  <TableCell sx={{ width: 70 }}>{t('scm.order_fulfillment.k26')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 74 }}
                  >
                    {t('scm.order_fulfillment.k27')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 74 }}
                  >
                    {t('scm.order_fulfillment.k28')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 64 }}
                  >
                    {t('scm.order_fulfillment.k29')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 76 }}
                  >
                    {t('scm.order_fulfillment.k30')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 68 }}
                  >
                    {t('scm.order_fulfillment.k31')}
                  </TableCell>
                  <TableCell sx={{ width: 104 }}>{t('scm.order_fulfillment.k32')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 148 }}
                  >
                    {t('scm.order_fulfillment.k33')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs, whiteSpace: 'nowrap' }}
                      >
                        {row.poNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{
                          display: 'block',
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell
                      sx={{ whiteSpace: 'nowrap', fontSize: designTokens.typography.fontSize.xs }}
                    >
                      {row.status}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {num(row.orderedQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {num(row.arrivedQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap', color: 'text.secondary' }}
                    >
                      {num(row.pendingQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {num(row.receivedQuantity)}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{
                          fontWeight: 600,
                          color: row.remainingQuantity > 0 ? 'warning.main' : 'inherit',
                        }}
                      >
                        {num(row.remainingQuantity)}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {stateChip(row.state)}
                      {row.shortClosedQuantity > 0 ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ display: 'block' }}
                        >
                          {t('scm.order_fulfillment.k34', { qty: num(row.shortClosedQuantity) })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.canAdoptArrival ? (
                        <Button
                          size='small'
                          variant='outlined'
                          color='warning'
                          disabled={busyId === row.id}
                          onClick={() => void adopt(row)}
                        >
                          {busyId === row.id
                            ? t('scm.order_fulfillment.k35')
                            : t('scm.order_fulfillment.k36')}
                        </Button>
                      ) : row.canCloseShort ? (
                        <Button
                          size='small'
                          variant='outlined'
                          disabled={busyId === row.id}
                          onClick={() => void closeShort(row)}
                        >
                          {busyId === row.id
                            ? t('scm.order_fulfillment.k35')
                            : t('scm.order_fulfillment.k37')}
                        </Button>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.disabled'
                        >
                          -
                        </Typography>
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
          {t('scm.order_fulfillment.k38', {
            complete: summary?.completeOrders ?? 0,
            transit: summary?.inTransit ?? 0,
          })}
        </Typography>
        <Button onClick={onClose}>{t('scm.order_fulfillment.k3')}</Button>
        <Button
          variant='contained'
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load()}
        >
          {t('scm.order_fulfillment.k4')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
