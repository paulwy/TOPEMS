import { useCallback, useEffect, useMemo, useState } from 'react';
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
  MenuItem,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { CheckCircle2, Filter, Pencil, RefreshCw, Scale } from 'lucide-react';
import { poPriceBoardApi } from '@/api/scm/poPriceBoard';
import type { PriceAction, PriceBoard, PriceRow, ReviseSummary } from '@/api/scm/poPriceBoard';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoPriceBoardDialogProps {
  open: boolean;
  onClose: () => void;
  /** 改价成功后刷新订单列表 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<PriceAction, 'success' | 'warning' | 'error' | 'default'> = {
  ok: 'success',
  watch: 'warning',
  high: 'error',
  low: 'warning',
  noBaseline: 'default',
  zero: 'error',
};

const num = (v?: number | null, digits = 2) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString(undefined, {
        minimumFractionDigits: 0,
        maximumFractionDigits: digits,
      });

/**
 * 采购明细价格体检 + 批量改价（T145）
 *
 * 只覆盖 draft / pending / approved 的订单：这些还来得及改。
 * 基线是同料近 N 天已下达/已完成订单的成交价（排除本单），
 * 明着比均价贵 50% 以上、或高过历史最高价的直接挡；
 * 贵 15%~50% 给提醒；低 15% 以上提醒可能报错价或降规格。
 */
export default function PoPriceBoardDialog({ open, onClose, onChanged }: PoPriceBoardDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<PriceBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(true);
  const [days, setDays] = useState(180);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<ReviseSummary | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [prices, setPrices] = useState<Record<string, string>>({});

  const load = useCallback(
    async (risk = onlyRisk, windowDays = days) => {
      setLoading(true);
      try {
        const res = await poPriceBoardApi.board({
          only: risk ? 'risk' : 'all',
          days: windowDays,
        });
        const data = res.data ?? null;
        setBoard(data);
        setPicked((prev) =>
          prev.filter((id) => (data?.rows ?? []).some((r) => r.itemId === id && r.canRevise))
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
    [addNotification, days, onlyRisk]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      setPicked([]);
      setPrices({});
      void load(onlyRisk, days);
    }
  }, [open]);

  const rows = useMemo(() => board?.rows ?? [], [board]);
  const pickable = rows.filter((r) => r.canRevise);
  const allPicked = pickable.length > 0 && pickable.length === picked.length;

  const toggle = (row: PriceRow) => {
    if (!row.canRevise) return;
    setPicked((prev) =>
      prev.includes(row.itemId) ? prev.filter((v) => v !== row.itemId) : [...prev, row.itemId]
    );
  };

  const fillAvg = () => {
    const targets = rows.filter((r) => picked.includes(r.itemId) && r.avgPrice);
    if (targets.length === 0) {
      addNotification({ type: 'warning', message: t('scm.po_price.k24') });
      return;
    }
    setPrices((prev) => {
      const next = { ...prev };
      targets.forEach((r) => {
        next[r.itemId] = Number(r.avgPrice).toFixed(2);
      });
      return next;
    });
  };

  const submit = async (dryRun: boolean) => {
    const payload = rows
      .filter((r) => picked.includes(r.itemId))
      .map((r) => ({ itemId: r.itemId, unitPrice: Number(prices[r.itemId]) }))
      .filter((v) => Number.isFinite(v.unitPrice) && v.unitPrice > 0);
    if (payload.length === 0) {
      addNotification({ type: 'warning', message: t('scm.po_price.k25') });
      return;
    }
    setBusy(true);
    try {
      const res = await poPriceBoardApi.revise({ items: payload, dryRun });
      const data = res.data ?? null;
      setSummary(data);
      if (!dryRun && (data?.revised ?? 0) > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        setPicked([]);
        onChanged?.();
      } else {
        addNotification({ type: dryRun ? 'info' : 'warning', message: data?.hint ?? '' });
      }
      await load(onlyRisk, days);
    } catch (err) {
      addNotification({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1560px, 98vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Scale size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.po_price.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_price.k1')}
            </Typography>
          </Box>
          <TextField
            select
            size='small'
            value={days}
            onChange={(e) => {
              const v = Number(e.target.value);
              setDays(v);
              void load(onlyRisk, v);
            }}
            sx={{ width: 132 }}
          >
            <MenuItem value={90}>{t('scm.po_price.k36', { n: 90 })}</MenuItem>
            <MenuItem value={180}>{t('scm.po_price.k36', { n: 180 })}</MenuItem>
            <MenuItem value={365}>{t('scm.po_price.k36', { n: 365 })}</MenuItem>
          </TextField>
          <Button
            size='small'
            variant={onlyRisk ? 'contained' : 'outlined'}
            startIcon={<Filter size={16} />}
            onClick={() => {
              const next = !onlyRisk;
              setOnlyRisk(next);
              void load(next, days);
            }}
          >
            {t('scm.po_price.k10')}
          </Button>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void load(onlyRisk, days)}
            disabled={loading}
          >
            {t('scm.po_price.k11')}
          </Button>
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
              {t('scm.po_price.k2')}
            </Typography>
            <Typography variant='h6'>{board?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_price.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.high ?? 0}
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
              {t('scm.po_price.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {(board?.watch ?? 0) + (board?.low ?? 0)}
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
              {t('scm.po_price.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='text.secondary'
            >
              {(board?.noBaseline ?? 0) + (board?.zero ?? 0)}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1.2 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_price.k8')}
            </Typography>
            <Typography
              variant='h6'
              color='primary.main'
            >
              {board?.ready ?? 0}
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
              {t('scm.po_price.k9')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              ¥{num(board?.overpayAmount)}
            </Typography>
          </Paper>
        </Stack>

        {board?.hint && (
          <Alert
            severity={board.total === 0 ? 'success' : 'info'}
            sx={{ mb: 1.5 }}
          >
            {board.hint}
          </Alert>
        )}

        {summary && (
          <Alert
            severity={summary.skipped > 0 ? 'warning' : 'success'}
            sx={{ mb: 1.5 }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 600 }}
            >
              {summary.dryRun ? t('scm.po_price.k30') : t('scm.po_price.k31')}：{summary.hint}
            </Typography>
            <Typography variant='caption'>
              {t('scm.po_price.k32')} {num(summary.beforeAmount)} → {num(summary.afterAmount)}
              {summary.results
                .filter((r) => !r.ok)
                .slice(0, 3)
                .map((r) => `；${r.poNo || r.itemId.slice(0, 8)}：${r.reason}`)
                .join('')}
            </Typography>
          </Alert>
        )}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <Button
            size='small'
            variant='outlined'
            startIcon={<CheckCircle2 size={16} />}
            onClick={fillAvg}
            disabled={picked.length === 0}
          >
            {t('scm.po_price.k23')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            startIcon={<Pencil size={16} />}
            onClick={() => void submit(true)}
            disabled={busy || picked.length === 0}
          >
            {t('scm.po_price.k26')}
          </Button>
          <Button
            size='small'
            variant='contained'
            onClick={() => void submit(false)}
            disabled={busy || picked.length === 0}
          >
            {t('scm.po_price.k27')}（{picked.length}）
          </Button>
          {busy && <CircularProgress size={18} />}
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.po_price.k35')}
          </Typography>
        </Stack>

        <TableContainer
          component={Paper}
          variant='outlined'
          sx={{ maxHeight: 520 }}
        >
          <Table
            size='small'
            stickyHeader
          >
            <TableHead>
              <TableRow>
                <TableCell padding='checkbox'>
                  <Checkbox
                    size='small'
                    checked={allPicked}
                    indeterminate={picked.length > 0 && !allPicked}
                    onChange={() => setPicked(allPicked ? [] : pickable.map((r) => r.itemId))}
                  />
                </TableCell>
                <TableCell>{t('scm.po_price.k12')}</TableCell>
                <TableCell>{t('scm.po_price.k13')}</TableCell>
                <TableCell>{t('scm.po_price.k14')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k15')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k16')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k17')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k18')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k19')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k20')}</TableCell>
                <TableCell>{t('scm.po_price.k21')}</TableCell>
                <TableCell align='right'>{t('scm.po_price.k28')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((r) => (
                <TableRow
                  key={r.itemId}
                  hover
                >
                  <TableCell padding='checkbox'>
                    <Checkbox
                      size='small'
                      checked={picked.includes(r.itemId)}
                      disabled={!r.canRevise}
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
                      #{r.lineNo} · {r.status}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    <Typography variant='body2'>{r.itemName}</Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {[r.specification, r.unit].filter(Boolean).join(' / ') || '-'}
                    </Typography>
                  </TableCell>
                  <TableCell>{r.supplierName ?? '-'}</TableCell>
                  <TableCell align='right'>{num(r.quantity, 3)}</TableCell>
                  <TableCell align='right'>{num(r.unitPrice)}</TableCell>
                  <TableCell align='right'>{num(r.avgPrice)}</TableCell>
                  <TableCell align='right'>
                    {r.minPrice === null || r.minPrice === undefined
                      ? '-'
                      : `${num(r.minPrice)} ~ ${num(r.maxPrice)}`}
                  </TableCell>
                  <TableCell align='right'>
                    {r.deviationPct === null || r.deviationPct === undefined
                      ? '-'
                      : `${r.deviationPct > 0 ? '+' : ''}${r.deviationPct.toFixed(1)}%`}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ color: r.impactAmount > 0 ? 'error.main' : 'text.secondary' }}
                  >
                    {r.impactAmount === 0 ? '-' : num(r.impactAmount)}
                  </TableCell>
                  <TableCell>
                    <Stack
                      direction='row'
                      spacing={0.5}
                      sx={{ alignItems: 'center' }}
                    >
                      <Chip
                        size='small'
                        label={t(`scm.po_price.act_${r.nextAction}`)}
                        color={ACTION_COLOR[r.nextAction]}
                        variant='outlined'
                      />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.po_price.k29')} {r.samples}
                      </Typography>
                    </Stack>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {r.blockers[0] ?? r.warnings[0] ?? r.hint}
                    </Typography>
                  </TableCell>
                  <TableCell align='right'>
                    <TextField
                      size='small'
                      value={prices[r.itemId] ?? ''}
                      onChange={(e) =>
                        setPrices((prev) => ({ ...prev, [r.itemId]: e.target.value }))
                      }
                      placeholder={r.avgPrice ? num(r.avgPrice) : '-'}
                      disabled={!r.canRevise}
                      sx={{ width: 104 }}
                      slotProps={{ htmlInput: { style: { textAlign: 'right' } } }}
                    />
                  </TableCell>
                </TableRow>
              ))}
              {rows.length === 0 && !loading && (
                <TableRow>
                  <TableCell
                    colSpan={12}
                    align='center'
                  >
                    <Typography
                      variant='body2'
                      color='text.secondary'
                      sx={{ py: 3 }}
                    >
                      {t('scm.po_price.k33')}
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
              {loading && (
                <TableRow>
                  <TableCell
                    colSpan={12}
                    align='center'
                  >
                    <CircularProgress
                      size={22}
                      sx={{ my: 2 }}
                    />
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.po_price.k34')}</Button>
      </DialogActions>
    </Dialog>
  );
}
