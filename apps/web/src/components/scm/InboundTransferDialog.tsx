import { useCallback, useEffect, useState } from 'react';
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
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { CheckCircle, Filter, PackageOpen, RefreshCw } from 'lucide-react';
import { inboundTransferApi } from '@/api/scm/inboundTransfer';
import type {
  TransferAction,
  TransferBoard,
  TransferRow,
  TransferSummary,
} from '@/api/scm/inboundTransfer';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface InboundTransferDialogProps {
  open: boolean;
  onClose: () => void;
  /** 真转了才需要刷新订单列表与转单概况卡 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<TransferAction, 'success' | 'warning' | 'error' | 'info' | 'default'> = {
  transfer: 'success',
  retry: 'warning',
  fix: 'error',
  done: 'default',
  broken: 'error',
};

const money = (v?: number | null) =>
  v === null || v === undefined || v === 0
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 转单体检与批量转入库（T140）
 *
 * 「已审批 → 入库单」这段原来只能一张张点行按钮，失败以后原因只落在
 * sync_error 里；还有一类更麻烦的：状态已经是 confirmed，但入库单快照根本不存在，
 * 收货台永远等不到货，页面上却显示已转入库。这里把两类都摆出来，能转的批量转。
 */
export default function InboundTransferDialog({
  open,
  onClose,
  onChanged,
}: InboundTransferDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<TransferBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<TransferSummary | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await inboundTransferApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
        setPicked((prev) =>
          prev.filter((id) => (res.data?.rows ?? []).some((r) => r.orderId === id && r.canTransfer))
        );
      } catch (err) {
        addNotification({
          type: 'error',
          message: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, onlyRisk]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      setPicked([]);
      void load(onlyRisk);
    }
  }, [open]);

  const transfer = async (dryRun = false, ids?: string[]) => {
    setBusy(true);
    try {
      const res = await inboundTransferApi.transfer({
        ...(ids && ids.length > 0 ? { orderIds: ids } : {}),
        dryRun,
      });
      const data = res.data;
      setSummary(data ?? null);
      if (!dryRun && (data?.transferred ?? 0) > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        setPicked([]);
        onChanged?.();
      } else {
        addNotification({ type: dryRun ? 'info' : 'warning', message: data?.hint ?? '' });
      }
      await load(onlyRisk);
    } catch (err) {
      addNotification({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const rows = board?.rows ?? [];
  const pickable = rows.filter((r) => r.canTransfer);
  const allPicked = pickable.length > 0 && picked.length === pickable.length;
  const canBulk = (board?.ready ?? 0) + (board?.retry ?? 0) > 0;

  const toggle = (row: TransferRow) => {
    if (!row.canTransfer) return;
    setPicked((prev) =>
      prev.includes(row.orderId) ? prev.filter((v) => v !== row.orderId) : [...prev, row.orderId]
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1580px, 98vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <PackageOpen size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.inbound_transfer.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inbound_transfer.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1.5}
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
              {t('scm.inbound_transfer.k2')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {board?.ready ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inbound_transfer.k3', { qty: board?.readyQuantity ?? 0 })}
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
              {t('scm.inbound_transfer.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.retry ?? 0}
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
              {t('scm.inbound_transfer.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.fix ?? 0}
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
              {t('scm.inbound_transfer.k6')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.broken ?? 0}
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
              {t('scm.inbound_transfer.k7')}
            </Typography>
            <Typography variant='h6'>{board?.done ?? 0}</Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center', mb: 1.5 }}
        >
          <Button
            size='small'
            startIcon={<Filter size={16} />}
            variant={onlyRisk ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !onlyRisk;
              setOnlyRisk(next);
              void load(next);
            }}
          >
            {onlyRisk ? t('scm.inbound_transfer.k9') : t('scm.inbound_transfer.k8')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.inbound_transfer.k10', { count: picked.length })}
          </Typography>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.inbound_transfer.k11')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !canBulk}
            onClick={() => void transfer(true, picked.length > 0 ? picked : undefined)}
          >
            {t('scm.inbound_transfer.k12')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<PackageOpen size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void transfer(false, picked.length > 0 ? picked : undefined)}
          >
            {picked.length > 0
              ? t('scm.inbound_transfer.k14', { count: picked.length })
              : t('scm.inbound_transfer.k13')}
          </Button>
        </Stack>

        {board ? (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {board.hint}
          </Alert>
        ) : null}

        {summary ? (
          <Alert
            severity={summary.skipped > 0 ? 'warning' : 'success'}
            icon={<CheckCircle size={18} />}
            sx={{ mb: 1.5 }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 600 }}
            >
              {summary.hint}
            </Typography>
            <Stack
              spacing={0.3}
              sx={{ mt: 0.5 }}
            >
              {summary.results.slice(0, 8).map((r) => (
                <Typography
                  key={r.orderId}
                  variant='caption'
                  color='text.secondary'
                >
                  {r.poNo} · {r.ok ? r.reason : `${t('scm.inbound_transfer.k15')}：${r.reason}`}
                  {r.ok && r.quantity > 0
                    ? ` · ${t('scm.inbound_transfer.k31', { n: r.quantity })}`
                    : ''}
                  {r.ok && r.inboundOrderNumber ? ` · ${r.inboundOrderNumber}` : ''}
                </Typography>
              ))}
            </Stack>
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='success'>{t('scm.inbound_transfer.k16')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1450 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell padding='checkbox'>
                    <Checkbox
                      size='small'
                      checked={allPicked}
                      indeterminate={picked.length > 0 && !allPicked}
                      onChange={() => setPicked(allPicked ? [] : pickable.map((r) => r.orderId))}
                    />
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 180 }}>
                    {t('scm.inbound_transfer.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 110 }}>
                    {t('scm.inbound_transfer.k18')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.inbound_transfer.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.inbound_transfer.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.inbound_transfer.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 110 }}
                  >
                    {t('scm.inbound_transfer.k22')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.inbound_transfer.k23')}
                  </TableCell>
                  <TableCell>{t('scm.inbound_transfer.k24')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.inbound_transfer.k25')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.orderId}
                    hover
                    selected={picked.includes(r.orderId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        disabled={!r.canTransfer}
                        checked={picked.includes(r.orderId)}
                        onChange={() => toggle(r)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.poNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.status}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{r.supplierName ?? '-'}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.supplierStatus ?? '-'}
                        {r.frozen ? ` · ${t('scm.inbound_transfer.k26')}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {r.expectedDate ?? '-'}
                      {r.daysToDeliver !== null && r.daysToDeliver !== undefined ? (
                        <Typography
                          variant='caption'
                          color={r.daysToDeliver < 0 ? 'error.main' : 'text.secondary'}
                        >
                          {t('scm.inbound_transfer.k27', { days: r.daysToDeliver })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>{r.itemCount}</TableCell>
                    <TableCell align='right'>{r.quantityTotal}</TableCell>
                    <TableCell align='right'>{money(r.totalAmount)}</TableCell>
                    <TableCell>
                      {r.inboundOrderNumber ?? '-'}
                      {r.failedBefore > 0 ? (
                        <Typography
                          variant='caption'
                          color='warning.main'
                        >
                          {t('scm.inbound_transfer.k28', { count: r.failedBefore })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      <Stack spacing={0.3}>
                        {r.blockers.map((b) => (
                          <Typography
                            key={b}
                            variant='caption'
                            color='error.main'
                          >
                            · {b}
                          </Typography>
                        ))}
                        {r.warnings.map((w) => (
                          <Typography
                            key={w}
                            variant='caption'
                            color='warning.main'
                          >
                            · {w}
                          </Typography>
                        ))}
                        {r.lastError ? (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {t('scm.inbound_transfer.k29')}：{r.lastError}
                          </Typography>
                        ) : null}
                        {r.blockers.length === 0 && r.warnings.length === 0 && !r.lastError ? (
                          <Typography
                            variant='caption'
                            color='success.main'
                          >
                            {r.hint}
                          </Typography>
                        ) : null}
                      </Stack>
                    </TableCell>
                    <TableCell align='center'>
                      <Chip
                        size='small'
                        color={ACTION_COLOR[r.nextAction]}
                        variant={r.nextAction === 'transfer' ? 'filled' : 'outlined'}
                        label={t(`scm.inbound_transfer.act_${r.nextAction}`)}
                      />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, py: 1.5 }}>
        <Button onClick={onClose}>{t('scm.inbound_transfer.k30')}</Button>
        <Button
          variant='contained'
          disabled={busy || !canBulk}
          onClick={() => void transfer(false, picked.length > 0 ? picked : undefined)}
        >
          {picked.length > 0
            ? t('scm.inbound_transfer.k14', { count: picked.length })
            : t('scm.inbound_transfer.k13')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
