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
import { CheckCircle, Filter, RefreshCw, Scale } from 'lucide-react';
import { stockReconcileApi } from '@/api/scm/stockReconcile';
import type {
  FixSummary,
  ReconcileAction,
  ReconcileBoard,
  ReconcileRow,
} from '@/api/scm/stockReconcile';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface StockReconcileDialogProps {
  open: boolean;
  onClose: () => void;
  /** 补记过流水才需要刷新库存台账 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<ReconcileAction, 'success' | 'warning' | 'error' | 'default'> = {
  ok: 'success',
  backfill: 'warning',
  adjust: 'warning',
  review: 'error',
};

const num = (v?: number | null) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 3 });

/**
 * 入库对账与补记（T142）
 *
 * 按入库单比对快照数量与该单 purchase_in 流水合计：
 * 收货没进账的补一张流水，数量对不上的补一张调整流水（只追加、不改历史），
 * 重复记账 / 单据未收但流水已记的只报告，交给人核。
 */
export default function StockReconcileDialog({
  open,
  onClose,
  onChanged,
}: StockReconcileDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ReconcileBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<FixSummary | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await stockReconcileApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
        setPicked((prev) =>
          prev.filter((id) => (res.data?.rows ?? []).some((r) => r.inboundId === id && r.canFix))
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

  const runFix = async (dryRun = false, ids?: string[]) => {
    setBusy(true);
    try {
      const res = await stockReconcileApi.fix({
        ...(ids && ids.length > 0 ? { inboundIds: ids } : {}),
        dryRun,
      });
      const data = res.data;
      setSummary(data ?? null);
      if (!dryRun && (data?.fixed ?? 0) > 0) {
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
  const pickable = rows.filter((r) => r.canFix);
  const allPicked = pickable.length > 0 && picked.length === pickable.length;
  const fixable = (board?.missing ?? 0) + (board?.mismatch ?? 0) > 0;

  const toggle = (row: ReconcileRow) => {
    if (!row.canFix) return;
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
      sx={{ '& .MuiDialog-paper': { width: 'min(1520px, 98vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Scale size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.stock_reconcile.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.stock_reconcile.k1')}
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
              {t('scm.stock_reconcile.k2')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {board?.matched ?? 0}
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
              {t('scm.stock_reconcile.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.missing ?? 0}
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
              {t('scm.stock_reconcile.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.mismatch ?? 0}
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
              {t('scm.stock_reconcile.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.duplicate ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1.4 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.stock_reconcile.k6')}
            </Typography>
            <Typography variant='h6'>
              {num(board?.gapQuantity)} · {t('scm.stock_reconcile.k7', { days: board?.days ?? 0 })}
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
            {onlyRisk ? t('scm.stock_reconcile.k9') : t('scm.stock_reconcile.k8')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.stock_reconcile.k10', { count: picked.length })}
          </Typography>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.stock_reconcile.k11')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !fixable}
            onClick={() => void runFix(true, picked.length > 0 ? picked : undefined)}
          >
            {t('scm.stock_reconcile.k12')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<Scale size={16} />}
            disabled={busy || !fixable}
            onClick={() => void runFix(false, picked.length > 0 ? picked : undefined)}
          >
            {picked.length > 0
              ? t('scm.stock_reconcile.k14', { count: picked.length })
              : t('scm.stock_reconcile.k13')}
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
                  {r.orderNumber} ·{' '}
                  {r.ok
                    ? `${r.reason} · ${r.movementNo ?? ''}`
                    : `${t('scm.stock_reconcile.k15')}：${r.reason}`}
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
          <Alert severity='success'>{t('scm.stock_reconcile.k16')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1380 }}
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
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 210 }}>
                    {t('scm.stock_reconcile.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.stock_reconcile.k18')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 130 }}>
                    {t('scm.stock_reconcile.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.stock_reconcile.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.stock_reconcile.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.stock_reconcile.k22')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 170 }}>
                    {t('scm.stock_reconcile.k23')}
                  </TableCell>
                  <TableCell>{t('scm.stock_reconcile.k24')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.stock_reconcile.k25')}
                  </TableCell>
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
                        disabled={!r.canFix}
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
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{r.supplierName ?? '-'}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.itemName ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {r.receivedAt ?? '-'}
                      {r.daysSince !== null && r.daysSince !== undefined ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.stock_reconcile.k26', { days: r.daysSince })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>
                      {num(r.quantity)} {r.unit ?? ''}
                    </TableCell>
                    <TableCell align='right'>{num(r.movementQuantity)}</TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        color={Math.abs(r.gap) > 0.01 ? 'error.main' : 'text.primary'}
                      >
                        {num(r.gap)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {r.movementNo ?? '-'}
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.stock_reconcile.k27', { count: r.movementCount })}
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
                        {r.blockers.length === 0 ? (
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
                        variant={r.nextAction === 'ok' ? 'outlined' : 'filled'}
                        label={t(`scm.stock_reconcile.act_${r.nextAction}`)}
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
        <Button onClick={onClose}>{t('scm.stock_reconcile.k30')}</Button>
        <Button
          variant='contained'
          disabled={busy || !fixable}
          onClick={() => void runFix(false, picked.length > 0 ? picked : undefined)}
        >
          {picked.length > 0
            ? t('scm.stock_reconcile.k14', { count: picked.length })
            : t('scm.stock_reconcile.k13')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
