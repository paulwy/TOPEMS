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
import { CheckCircle, ClipboardCheck, Filter, RefreshCw } from 'lucide-react';
import { receiptBoardApi } from '@/api/scm/receiptBoard';
import type {
  ReceiptAction,
  ReceiptBoard,
  ReceiptRow,
  ReceiptSummary,
} from '@/api/scm/receiptBoard';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ReceiptBoardDialogProps {
  open: boolean;
  onClose: () => void;
  /** 真收了才需要刷新入库单与订单列表 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<ReceiptAction, 'success' | 'warning' | 'error'> = {
  receive: 'success',
  review: 'warning',
  fix: 'error',
};

const money = (v?: number | null) =>
  v === null || v === undefined || v === 0
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 收货体检与批量收货（T141）
 *
 * 原来的收货列表只是「所有待收的入库单」，谁该先收、谁不能收全靠人判断。
 * 这里把到货逾期、单据挂账、供应商冻结、采购单已关闭这几类挑出来，
 * 能收的一次收掉，收不了的写清楚为什么。
 */
export default function ReceiptBoardDialog({ open, onClose, onChanged }: ReceiptBoardDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ReceiptBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<ReceiptSummary | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await receiptBoardApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
        setPicked((prev) =>
          prev.filter((id) =>
            (res.data?.rows ?? []).some((r) => r.inboundId === id && r.canReceive)
          )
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

  const receive = async (dryRun = false, ids?: string[]) => {
    setBusy(true);
    try {
      const res = await receiptBoardApi.receive({
        ...(ids && ids.length > 0 ? { inboundIds: ids } : {}),
        dryRun,
      });
      const data = res.data;
      setSummary(data ?? null);
      if (!dryRun && (data?.received ?? 0) > 0) {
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
  const pickable = rows.filter((r) => r.canReceive);
  const allPicked = pickable.length > 0 && picked.length === pickable.length;
  const canBulk = (board?.ready ?? 0) + (board?.review ?? 0) > 0;

  const toggle = (row: ReceiptRow) => {
    if (!row.canReceive) return;
    setPicked((prev) =>
      prev.includes(row.inboundId)
        ? prev.filter((v) => v !== row.inboundId)
        : [...prev, row.inboundId]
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
          <ClipboardCheck size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.receipt_board.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.receipt_board.k1')}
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
              {t('scm.receipt_board.k2')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {board?.ready ?? 0}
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
              {t('scm.receipt_board.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.review ?? 0}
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
              {t('scm.receipt_board.k4')}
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
              {t('scm.receipt_board.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.overdue ?? 0}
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
              {t('scm.receipt_board.k6')}
            </Typography>
            <Typography variant='h6'>{board?.frozen ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1.4 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.receipt_board.k7')}
            </Typography>
            <Typography variant='h6'>
              {board?.totalQuantity ?? 0} · {money(board?.totalAmount)}
            </Typography>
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
            {onlyRisk ? t('scm.receipt_board.k9') : t('scm.receipt_board.k8')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.receipt_board.k10', { count: picked.length })}
          </Typography>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.receipt_board.k11')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !canBulk}
            onClick={() => void receive(true, picked.length > 0 ? picked : undefined)}
          >
            {t('scm.receipt_board.k12')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<ClipboardCheck size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void receive(false, picked.length > 0 ? picked : undefined)}
          >
            {picked.length > 0
              ? t('scm.receipt_board.k14', { count: picked.length })
              : t('scm.receipt_board.k13')}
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
                  key={r.inboundId}
                  variant='caption'
                  color='text.secondary'
                >
                  {r.orderNumber} · {r.ok ? r.reason : `${t('scm.receipt_board.k15')}：${r.reason}`}
                  {r.ok && r.quantity > 0
                    ? ` · ${t('scm.receipt_board.k31', { n: r.quantity })}`
                    : ''}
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
          <Alert severity='success'>{t('scm.receipt_board.k16')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1420 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell padding='checkbox'>
                    <Checkbox
                      size='small'
                      checked={allPicked}
                      indeterminate={picked.length > 0 && !allPicked}
                      onChange={() => setPicked(allPicked ? [] : pickable.map((r) => r.inboundId))}
                    />
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 200 }}>
                    {t('scm.receipt_board.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 160 }}>
                    {t('scm.receipt_board.k18')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 110 }}>
                    {t('scm.receipt_board.k19')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 130 }}>
                    {t('scm.receipt_board.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.receipt_board.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 110 }}
                  >
                    {t('scm.receipt_board.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.receipt_board.k23')}
                  </TableCell>
                  <TableCell>{t('scm.receipt_board.k24')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.inboundId}
                    hover
                    selected={picked.includes(r.inboundId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        disabled={!r.canReceive}
                        checked={picked.includes(r.inboundId)}
                        onChange={() => toggle(r)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.orderNumber}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.poNo ?? '-'}
                        {r.poStatus ? ` · ${r.poStatus}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{r.supplierName ?? '-'}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.supplierStatus ?? '-'}
                        {r.frozen ? ` · ${t('scm.receipt_board.k26')}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell>{r.quantity}</TableCell>
                    <TableCell>
                      {r.expectedDate ?? '-'}
                      {r.daysLate !== null && r.daysLate !== undefined ? (
                        <Typography
                          variant='caption'
                          color={r.daysLate > 0 ? 'error.main' : 'text.secondary'}
                        >
                          {t('scm.receipt_board.k27', { days: r.daysLate })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>{money(r.amount)}</TableCell>
                    <TableCell align='right'>
                      {r.createdAt}
                      <Typography
                        variant='caption'
                        color={r.agingDays >= 14 ? 'error.main' : 'text.secondary'}
                      >
                        {t('scm.receipt_board.k28', { days: r.agingDays })}
                      </Typography>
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
                        {r.blockers.length === 0 && r.warnings.length === 0 ? (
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
                        variant={r.nextAction === 'receive' ? 'filled' : 'outlined'}
                        label={t(`scm.receipt_board.act_${r.nextAction}`)}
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
        <Button onClick={onClose}>{t('scm.receipt_board.k30')}</Button>
        <Button
          variant='contained'
          disabled={busy || !canBulk}
          onClick={() => void receive(false, picked.length > 0 ? picked : undefined)}
        >
          {picked.length > 0
            ? t('scm.receipt_board.k14', { count: picked.length })
            : t('scm.receipt_board.k13')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
