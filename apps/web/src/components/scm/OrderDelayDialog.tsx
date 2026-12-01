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
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { CheckCircle, Clock, RefreshCw, Send, Truck } from 'lucide-react';
import { orderDelayApi } from '@/api/scm/orderDelay';
import { deliveryReliabilityApi } from '@/api/scm/deliveryReliability';
import type { ReliabilityBoard, ReliabilityLevel } from '@/api/scm/deliveryReliability';
import { formatNumber } from '@/utils/format';
import type { DelayFollowup, DelayLedger, DelayRow } from '@/api/scm/orderDelay';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface OrderDelayDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const RELIABILITY_COLOR: Record<ReliabilityLevel, 'success' | 'warning' | 'error' | 'default'> = {
  reliable: 'success',
  watch: 'warning',
  risky: 'error',
  broken: 'error',
};

const LEVEL_COLOR: Record<string, 'error' | 'warning' | 'info' | 'default'> = {
  critical: 'error',
  warn: 'warning',
  notice: 'warning',
  due_soon: 'info',
};

const qty = (v?: number | null) =>
  v === null || v === undefined ? '-' : v.toLocaleString(undefined, { maximumFractionDigits: 3 });

const todayPlus = (days: number) => {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return d.toISOString().slice(0, 10);
};

/**
 * 采购订单交期延误预警（T89）
 *
 * 一屏看清哪些单还没交完、逾期几天；逾期可以一键催办留痕，供应商答应改期直接写回订单，
 * 下次再看这张单的承诺日就是新的。
 */
export default function OrderDelayDialog({ open, onClose, onChanged }: OrderDelayDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [ledger, setLedger] = useState<DelayLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [horizon, setHorizon] = useState(7);
  const [lastMessage, setLastMessage] = useState<string | null>(null);
  const [target, setTarget] = useState<DelayRow | null>(null);
  const [mode, setMode] = useState<'urge' | 'promise' | 'history'>('urge');
  const [channel, setChannel] = useState('phone');
  const [owner, setOwner] = useState('李催办');
  const [remark, setRemark] = useState('');
  const [promiseDate, setPromiseDate] = useState(todayPlus(7));
  const [history, setHistory] = useState<DelayFollowup[]>([]);
  const [busy, setBusy] = useState(false);
  const [reliability, setReliability] = useState<ReliabilityBoard | null>(null);
  const [relOnlyRisk, setRelOnlyRisk] = useState(false);

  const loadReliability = async (risk = relOnlyRisk) => {
    try {
      const res = await deliveryReliabilityApi.board(risk ? 'risk' : 'all');
      setReliability(res.data ?? null);
    } catch {
      // 交期台账本身仍可用，可靠性区块失败不打断主流程
      setReliability(null);
    }
  };

  const load = async (h = horizon) => {
    setLoading(true);
    try {
      const res = await orderDelayApi.ledger({ horizon: h, limit: 300 });
      setLedger(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_delay.k2', {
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
      void load(horizon);
      void loadReliability();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const openUrge = (row: DelayRow) => {
    setTarget(row);
    setMode('urge');
    setRemark('');
  };

  const openPromise = (row: DelayRow) => {
    setTarget(row);
    setMode('promise');
    setPromiseDate(todayPlus(7));
    setRemark('');
  };

  const openHistory = async (row: DelayRow) => {
    setTarget(row);
    setMode('history');
    setHistory([]);
    try {
      const res = await orderDelayApi.followups(row.id);
      setHistory(res.data ?? []);
    } catch {
      /* 历史拉不到不影响主流程 */
    }
  };

  const submitUrge = async () => {
    if (!target) return;
    setBusy(true);
    try {
      const res = await orderDelayApi.urge(target.id, {
        channel,
        owner: owner || undefined,
        remark: remark || undefined,
      });
      const r = res.data;
      setLastMessage(
        t('scm.order_delay.k20', {
          no: target.poNo,
          count: r?.urgeCount ?? 0,
          level: levelLabel(target.level),
        })
      );
      setTarget(null);
      await load();
      await loadReliability();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_delay.k22', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusy(false);
    }
  };

  const submitPromise = async () => {
    if (!target) return;
    setBusy(true);
    try {
      const res = await orderDelayApi.promise(target.id, {
        promisedDate: promiseDate,
        owner: owner || undefined,
        remark: remark || undefined,
      });
      const r = res.data;
      setLastMessage(
        t('scm.order_delay.k21', {
          no: target.poNo,
          from: r?.previousPromisedDate ?? '-',
          to: r?.newPromisedDate ?? promiseDate,
          next: Math.abs(r?.newOverdueDays ?? 0),
        })
      );
      setTarget(null);
      await load();
      await loadReliability();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.order_delay.k22', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusy(false);
    }
  };

  const levelLabel = (level: string) => {
    if (level === 'critical') return t('scm.order_delay.k5');
    if (level === 'warn') return t('scm.order_delay.k6');
    if (level === 'notice') return t('scm.order_delay.k7');
    return t('scm.order_delay.k8');
  };

  const summary = ledger?.summary;
  const items = ledger?.items ?? [];

  return (
    <Dialog open={open} onClose={onClose} maxWidth='xl' fullWidth>
      <DialogTitle sx={{ pb: 1 }}>
        <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
          <Clock size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.order_delay.k0')}</Typography>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1.5}
          sx={{ alignItems: 'center', flexWrap: 'wrap', mb: 1.5 }}
        >
          <Typography variant='caption' color='text.secondary'>
            {t('scm.order_delay.k3')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={horizon}
            onChange={(_e, v) => {
              if (v !== null) {
                setHorizon(v);
                void load(v);
              }
            }}
          >
            <ToggleButton value={0}>{t('scm.order_delay.k9')}</ToggleButton>
            <ToggleButton value={7}>{t('scm.order_delay.k10')}</ToggleButton>
            <ToggleButton value={15}>{t('scm.order_delay.k11')}</ToggleButton>
          </ToggleButtonGroup>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.order_delay.k12')}
          </Button>
        </Stack>

        <Stack direction='row' spacing={1.5} sx={{ mb: 2 }}>
          <Paper variant='outlined' sx={{ px: 2, py: 1.5, flex: 1 }}>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k13')}
            </Typography>
            <Typography variant='h6'>{summary?.orders ?? 0}</Typography>
          </Paper>
          <Paper variant='outlined' sx={{ px: 2, py: 1.5, flex: 1 }}>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k14')}
            </Typography>
            <Typography variant='h6' color='error.main'>
              {summary?.overdueOrders ?? 0}
            </Typography>
          </Paper>
          <Paper variant='outlined' sx={{ px: 2, py: 1.5, flex: 1 }}>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k15')}
            </Typography>
            <Typography variant='h6' color='error.main'>
              {summary?.critical ?? 0}
            </Typography>
          </Paper>
          <Paper variant='outlined' sx={{ px: 2, py: 1.5, flex: 1 }}>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k16')}
            </Typography>
            <Typography variant='h6'>{qty(summary?.overdueQuantity)}</Typography>
          </Paper>
          <Paper variant='outlined' sx={{ px: 2, py: 1.5, flex: 1 }}>
            <Typography variant='caption' color='text.secondary'>
              {t('scm.order_delay.k17')}
            </Typography>
            <Typography variant='h6'>
              {t('scm.order_delay.k18', { days: formatNumber(summary?.avgOverdueDays, 1) })}
            </Typography>
          </Paper>
        </Stack>

        {lastMessage ? (
          <Alert severity='success' icon={<CheckCircle size={18} />} sx={{ mb: 2 }}>
            {lastMessage}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.order_delay.k19', { horizon })}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 480 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 136 }}>{t('scm.order_delay.k23')}</TableCell>
                  <TableCell sx={{ width: 120 }}>{t('scm.order_delay.k24')}</TableCell>
                  <TableCell align='right' sx={{ width: 92 }}>{t('scm.order_delay.k25')}</TableCell>
                  <TableCell align='right' sx={{ width: 80 }}>{t('scm.order_delay.k26')}</TableCell>
                  <TableCell sx={{ width: 88 }}>{t('scm.order_delay.k27')}</TableCell>
                  <TableCell align='right' sx={{ width: 76 }}>{t('scm.order_delay.k28')}</TableCell>
                  <TableCell align='right' sx={{ width: 80 }}>{t('scm.order_delay.k29')}</TableCell>
                  <TableCell sx={{ width: 104 }}>{t('scm.order_delay.k30')}</TableCell>
                  <TableCell align='right' sx={{ width: 188 }}>{t('scm.order_delay.k31')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow key={row.id} hover>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: 12,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.poNo}
                      >
                        {row.poNo}
                      </Typography>
                      <Typography variant='caption' color='text.secondary' sx={{ fontSize: 11 }}>
                        {row.status}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: 12,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                      {row.promisedDate}
                    </TableCell>
                    <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        color={row.overdueDays > 0 ? 'error.main' : 'text.secondary'}
                        sx={{ fontWeight: row.overdueDays > 0 ? 600 : 400 }}
                      >
                        {row.overdueDays > 0
                          ? t('scm.order_delay.k32', { days: row.overdueDays })
                          : t('scm.order_delay.k33', { days: -row.overdueDays })}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={levelLabel(row.level)}
                        color={LEVEL_COLOR[row.level] ?? 'default'}
                      />
                    </TableCell>
                    <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                      {qty(row.remainingQuantity)}
                    </TableCell>
                    <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                      {row.urgeCount}
                    </TableCell>
                    <TableCell>
                      <Typography variant='caption' sx={{ fontSize: 11 }} color='text.secondary'>
                        {row.lastUrgeAt ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Stack direction='row' spacing={0.5} sx={{ justifyContent: 'flex-end' }}>
                        <Button size='small' onClick={() => openUrge(row)}>
                          {t('scm.order_delay.k34')}
                        </Button>
                        <Button size='small' onClick={() => openPromise(row)}>
                          {t('scm.order_delay.k56')}
                        </Button>
                        <Button size='small' color='inherit' onClick={() => void openHistory(row)}>
                          {t('scm.order_delay.k57')}
                        </Button>
                      </Stack>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        <Divider sx={{ my: 2 }} />
        <Stack direction='row' spacing={1} sx={{ alignItems: 'center', mb: 1 }}>
          <Typography variant='subtitle1' sx={{ fontWeight: 600 }}>
            {t('scm.delivery_reliability.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant={relOnlyRisk ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !relOnlyRisk;
              setRelOnlyRisk(next);
              void loadReliability(next);
            }}
          >
            {relOnlyRisk ? t('scm.delivery_reliability.k2') : t('scm.delivery_reliability.k1')}
          </Button>
        </Stack>
        {reliability ? (
          <Stack spacing={1}>
            <Alert
              severity={
                reliability.brokenSuppliers > 0
                  ? 'error'
                  : reliability.riskySuppliers > 0
                    ? 'warning'
                    : 'success'
              }
            >
              {reliability.hint}
            </Alert>
            {reliability.rows.length === 0 ? (
              <Typography variant='caption' color='text.secondary'>
                {t('scm.delivery_reliability.k3')}
              </Typography>
            ) : (
              <TableContainer sx={{ overflowX: 'auto' }}>
                <Table size='small' sx={{ minWidth: 960 }}>
                  <TableHead>
                    <TableRow>
                      <TableCell align='left' sx={{ whiteSpace: 'nowrap', width: 220 }}>{t('scm.delivery_reliability.k4')}</TableCell>
                      <TableCell align='right' sx={{ whiteSpace: 'nowrap', width: 64 }}>{t('scm.delivery_reliability.k5')}</TableCell>
                      <TableCell align='right' sx={{ whiteSpace: 'nowrap', width: 64 }}>{t('scm.delivery_reliability.k6')}</TableCell>
                      <TableCell align='right' sx={{ whiteSpace: 'nowrap', width: 80 }}>{t('scm.delivery_reliability.k7')}</TableCell>
                      <TableCell align='right' sx={{ whiteSpace: 'nowrap', width: 72 }}>{t('scm.delivery_reliability.k8')}</TableCell>
                      <TableCell align='right' sx={{ whiteSpace: 'nowrap', width: 110 }}>{t('scm.delivery_reliability.k9')}</TableCell>
                      <TableCell align='left' sx={{ whiteSpace: 'nowrap', width: 110 }}>{t('scm.delivery_reliability.k12')}</TableCell>
                      <TableCell align='left' sx={{ whiteSpace: 'nowrap' }}>{t('scm.delivery_reliability.k13')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {reliability.rows.map((r) => (
                      <TableRow key={r.supplierId ?? r.supplierName} hover>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.supplierName}</TableCell>
                        <TableCell align='right'>{r.trackedOrders}</TableCell>
                        <TableCell align='right'>{r.overdueOrders}</TableCell>
                        <TableCell align='right'>{r.overdueRate}%</TableCell>
                        <TableCell align='right'>{r.maxOverdueDays}</TableCell>
                        <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                          {r.urgeCount} / {r.promiseCount} / {r.brokenPromises}
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={RELIABILITY_COLOR[r.level] ?? 'default'}
                            label={t(`scm.delivery_reliability.level_${r.level}`)}
                            sx={{ width: 'fit-content' }}
                          />
                        </TableCell>
                        <TableCell>
                          <Stack spacing={0.3}>
                            <Typography variant='caption'>{r.hint}</Typography>
                            {r.worstPoNo && r.worstOverdueDays > 0 ? (
                              <Typography variant='caption' color='text.secondary'>
                                {t('scm.delivery_reliability.k14', {
                                  no: r.worstPoNo,
                                  days: r.worstOverdueDays,
                                })}
                              </Typography>
                            ) : null}
                          </Stack>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
            <Typography variant='caption' color='text.secondary'>
              {t('scm.delivery_reliability.k15')}
            </Typography>
          </Stack>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Typography variant='caption' color='text.secondary' sx={{ flex: 1, ml: 1 }}>
          {t('scm.order_delay.k37')}
        </Typography>
        <Button onClick={onClose}>{t('scm.order_delay.k38')}</Button>
      </DialogActions>

      <Dialog
        open={Boolean(target) && mode !== 'history'}
        onClose={() => setTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
            {mode === 'urge' ? <Send size={18} /> : <Truck size={18} />}
            <Typography variant='h6' sx={{ fontSize: 16 }}>
              {mode === 'urge' ? t('scm.order_delay.k34') : t('scm.order_delay.k35')}
            </Typography>
          </Stack>
        </DialogTitle>
        <DialogContent>
          <Typography variant='body2' sx={{ mb: 1.5 }}>
            {target?.poNo} · {target?.supplierName ?? '-'} ·{' '}
            {t('scm.order_delay.k39', { qty: qty(target?.remainingQuantity) })}
          </Typography>
          <Stack spacing={2} sx={{ mt: 1 }}>
            {mode === 'urge' ? (
              <TextField
                select
                size='small'
                label={t('scm.order_delay.k40')}
                value={channel}
                onChange={(e) => setChannel(e.target.value)}
              >
                <MenuItem value='phone'>{t('scm.order_delay.k41')}</MenuItem>
                <MenuItem value='email'>{t('scm.order_delay.k42')}</MenuItem>
                <MenuItem value='wechat'>{t('scm.order_delay.k43')}</MenuItem>
                <MenuItem value='visit'>{t('scm.order_delay.k44')}</MenuItem>
              </TextField>
            ) : (
              <TextField
                size='small'
                type='date'
                label={t('scm.order_delay.k45')}
                value={promiseDate}
                onChange={(e) => setPromiseDate(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
              />
            )}
            <TextField
              size='small'
              label={t('scm.order_delay.k46')}
              value={owner}
              onChange={(e) => setOwner(e.target.value)}
            />
            <TextField
              size='small'
              multiline
              minRows={2}
              label={t('scm.order_delay.k47')}
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTarget(null)}>{t('scm.order_delay.k38')}</Button>
          <Button
            variant='contained'
            disabled={busy || (mode === 'promise' && !promiseDate)}
            onClick={() => void (mode === 'urge' ? submitUrge() : submitPromise())}
          >
            {mode === 'urge' ? t('scm.order_delay.k48') : t('scm.order_delay.k49')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(target) && mode === 'history'}
        onClose={() => setTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          <Typography variant='h6' sx={{ fontSize: 16 }}>
            {t('scm.order_delay.k36')} · {target?.poNo}
          </Typography>
        </DialogTitle>
        <DialogContent dividers>
          {history.length === 0 ? (
            <Alert severity='info'>{t('scm.order_delay.k50')}</Alert>
          ) : (
            <Stack divider={<Divider />} spacing={1.5}>
              {history.map((h) => (
                <Box key={h.id}>
                  <Stack direction='row' spacing={1} sx={{ alignItems: 'center', mb: 0.5 }}>
                    <Chip
                      size='small'
                      label={h.action === 'urge' ? t('scm.order_delay.k51') : t('scm.order_delay.k52')}
                      color={h.action === 'urge' ? 'warning' : 'success'}
                      variant='outlined'
                    />
                    <Typography variant='caption' color='text.secondary'>
                      {h.createdAt ?? '-'}
                    </Typography>
                    {h.owner ? (
                      <Typography variant='caption' color='text.secondary'>
                        · {h.owner}
                      </Typography>
                    ) : null}
                  </Stack>
                  <Typography variant='body2'>
                    {h.action === 'promise'
                      ? t('scm.order_delay.k53', { date: h.promisedDate ?? '-' })
                      : t('scm.order_delay.k54', { days: h.overdueDays })}
                    {h.remark ? ` · ${h.remark}` : ''}
                  </Typography>
                </Box>
              ))}
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTarget(null)}>{t('scm.order_delay.k38')}</Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
