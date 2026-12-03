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
import { CheckCircle, Filter, RefreshCw, Undo2 } from 'lucide-react';
import { returnStockClosureApi } from '@/api/scm/returnStockClosure';
import type {
  ClosureAction,
  ClosureBoard,
  ClosureRow,
  PostSummary,
} from '@/api/scm/returnStockClosure';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ReturnStockClosureDialogProps {
  open: boolean;
  onClose: () => void;
  /** 补冲过才需要刷新退货单列表与库存 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<ClosureAction, 'success' | 'warning' | 'error'> = {
  ok: 'success',
  post: 'warning',
  reverse: 'error',
};

const num = (v?: number | null) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 3 });

/**
 * 退货库存冲销体检（T143）
 *
 * 退货单只走到 shipped / completed 就停了，货退走了库存没减，账上一直虚高。
 * 这里按退货单核对 return_out 流水，没冲的补冲、多冲的冲回；
 * 未结算、发运后长期没办结的只提示，结算仍走 T127 的结算台账。
 */
export default function ReturnStockClosureDialog({
  open,
  onClose,
  onChanged,
}: ReturnStockClosureDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ClosureBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<PostSummary | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await returnStockClosureApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
        setPicked((prev) =>
          prev.filter((id) => (res.data?.rows ?? []).some((r) => r.returnId === id && r.canPost))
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

  const runPost = async (dryRun = false, ids?: string[]) => {
    setBusy(true);
    try {
      const res = await returnStockClosureApi.post({
        ...(ids && ids.length > 0 ? { returnIds: ids } : {}),
        dryRun,
      });
      const data = res.data;
      setSummary(data ?? null);
      if (!dryRun && (data?.posted ?? 0) > 0) {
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
  const pickable = rows.filter((r) => r.canPost);
  const allPicked = pickable.length > 0 && picked.length === pickable.length;
  const fixable = (board?.missing ?? 0) + (board?.over ?? 0) > 0;

  const toggle = (row: ClosureRow) => {
    if (!row.canPost) return;
    setPicked((prev) =>
      prev.includes(row.returnId) ? prev.filter((v) => v !== row.returnId) : [...prev, row.returnId]
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1500px, 98vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Undo2 size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.return_closure.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.return_closure.k1')}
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
              {t('scm.return_closure.k2')}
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
              {t('scm.return_closure.k3')}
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
              {t('scm.return_closure.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.over ?? 0}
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
              {t('scm.return_closure.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.unsettled ?? 0}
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
              {t('scm.return_closure.k6')}
            </Typography>
            <Typography variant='h6'>
              {num(board?.totalQuantity)} ·{' '}
              {t('scm.return_closure.k7', { count: board?.total ?? 0 })}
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
            {onlyRisk ? t('scm.return_closure.k9') : t('scm.return_closure.k8')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.return_closure.k10', { count: picked.length })}
          </Typography>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.return_closure.k11')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !fixable}
            onClick={() => void runPost(true, picked.length > 0 ? picked : undefined)}
          >
            {t('scm.return_closure.k12')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<Undo2 size={16} />}
            disabled={busy || !fixable}
            onClick={() => void runPost(false, picked.length > 0 ? picked : undefined)}
          >
            {picked.length > 0
              ? t('scm.return_closure.k14', { count: picked.length })
              : t('scm.return_closure.k13')}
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
                  key={r.returnId}
                  variant='caption'
                  color='text.secondary'
                >
                  {r.returnNumber} ·{' '}
                  {r.ok
                    ? `${r.reason} · ${r.movementNo ?? ''}`
                    : `${t('scm.return_closure.k15')}：${r.reason}`}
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
          <Alert severity='success'>{t('scm.return_closure.k16')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1360 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell padding='checkbox'>
                    <Checkbox
                      size='small'
                      checked={allPicked}
                      indeterminate={picked.length > 0 && !allPicked}
                      onChange={() => setPicked(allPicked ? [] : pickable.map((r) => r.returnId))}
                    />
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 210 }}>
                    {t('scm.return_closure.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 180 }}>
                    {t('scm.return_closure.k18')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 140 }}>
                    {t('scm.return_closure.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.return_closure.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.return_closure.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.return_closure.k22')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 170 }}>
                    {t('scm.return_closure.k23')}
                  </TableCell>
                  <TableCell>{t('scm.return_closure.k24')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.return_closure.k25')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.returnId}
                    hover
                    selected={picked.includes(r.returnId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        disabled={!r.canPost}
                        checked={picked.includes(r.returnId)}
                        onChange={() => toggle(r)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.returnNumber}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.status} · {r.poNo ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{r.materialName ?? '-'}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.supplierName ?? '-'}
                        {r.warehouseName ? ` · ${r.warehouseName}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {r.shippedAt ?? '-'}
                      {r.daysSince !== null && r.daysSince !== undefined ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.return_closure.k26', { days: r.daysSince })}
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
                        {t('scm.return_closure.k27', { count: r.movementCount })}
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
                        variant={r.nextAction === 'ok' ? 'outlined' : 'filled'}
                        label={t(`scm.return_closure.act_${r.nextAction}`)}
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
        <Button onClick={onClose}>{t('scm.return_closure.k30')}</Button>
        <Button
          variant='contained'
          disabled={busy || !fixable}
          onClick={() => void runPost(false, picked.length > 0 ? picked : undefined)}
        >
          {picked.length > 0
            ? t('scm.return_closure.k14', { count: picked.length })
            : t('scm.return_closure.k13')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
