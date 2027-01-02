import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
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
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { CheckCircle, RefreshCw, Scale, TrendingUp, X } from 'lucide-react';
import { priceAnomalyApi } from '@/api/scm/priceAnomaly';
import type {
  NegotiationTask,
  NegotiationTaskLedger,
  PriceAnomalyLedger,
  PriceAnomalyRow,
} from '@/api/scm/priceAnomaly';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PriceAnomalyDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

// 金额出网是字符串（契约 §3.3），展示前先转成有限数值，坏值显示占位
const price = (v?: number | string | null, digits = 4) => {
  const n = typeof v === 'string' ? Number(v) : v;
  return n === null || n === undefined || !Number.isFinite(n)
    ? '-'
    : n.toLocaleString(undefined, {
        minimumFractionDigits: 2,
        maximumFractionDigits: digits,
      });
};

const STATUS_COLOR: Record<string, 'default' | 'warning' | 'success' | 'error'> = {
  open: 'warning',
  negotiating: 'warning',
  resolved: 'success',
  waived: 'default',
};

/**
 * 物料价格异常监控 + 议价任务（T88）
 *
 * 价格对比页过去只能手工把几家报价填进一张比价单，没人盯着「同一物料
 * 这次买贵了没有」。这里按物料把历史成交做成加权均价基线，最近一笔明显
 * 高于基线就冒出来，可以一键立议价任务，谈完登记成交价并回写报价。
 */
export default function PriceAnomalyDialog({ open, onClose, onChanged }: PriceAnomalyDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [ledger, setLedger] = useState<PriceAnomalyLedger | null>(null);
  const [tasks, setTasks] = useState<NegotiationTaskLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(180);
  const [threshold, setThreshold] = useState(10);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [batchBusy, setBatchBusy] = useState(false);
  const [lastMessage, setLastMessage] = useState<string | null>(null);
  const [resolveTarget, setResolveTarget] = useState<NegotiationTask | null>(null);
  const [waiveTarget, setWaiveTarget] = useState<NegotiationTask | null>(null);
  const [achievedPrice, setAchievedPrice] = useState('');
  const [remark, setRemark] = useState('');

  const load = async (windowDays = days, th = threshold) => {
    setLoading(true);
    try {
      const [a, b] = await Promise.all([
        priceAnomalyApi.anomalies({ days: windowDays, threshold: th, limit: 200 }),
        priceAnomalyApi.tasks(),
      ]);
      setLedger(a.data ?? null);
      setTasks(b.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.price_anomaly.k2', {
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
      void load(days, threshold);
    }
  }, [open]);

  const createOne = async (row: PriceAnomalyRow) => {
    setBusyId(row.itemName);
    try {
      const res = await priceAnomalyApi.createTasks({
        itemNames: [row.itemName],
        days,
        threshold,
      });
      const r = res.data;
      setLastMessage(
        r && r.created > 0
          ? t('scm.price_anomaly.k61', { item: row.itemName, no: r.tasks[0]?.taskNo ?? '-' })
          : t('scm.price_anomaly.k62', { item: row.itemName })
      );
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.price_anomaly.k45', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const createAll = async () => {
    setBatchBusy(true);
    try {
      const res = await priceAnomalyApi.createTasks({ days, threshold });
      const r = res.data;
      setLastMessage(
        t('scm.price_anomaly.k44', { created: r?.created ?? 0, skipped: r?.skipped ?? 0 })
      );
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.price_anomaly.k45', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBatchBusy(false);
    }
  };

  const submitResolve = async () => {
    if (!resolveTarget) return;
    const task = resolveTarget;
    setBusyId(task.id);
    try {
      const res = await priceAnomalyApi.resolve(task.id, {
        achievedPrice: achievedPrice ? achievedPrice : undefined,
        remark: remark || undefined,
      });
      const r = res.data;
      setLastMessage(
        t('scm.price_anomaly.k46', {
          item: task.itemName,
          price: price(r?.achievedPrice),
          saved: formatMoney(r?.savedAmount),
        })
      );
      setResolveTarget(null);
      setAchievedPrice('');
      setRemark('');
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.price_anomaly.k45', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const submitWaive = async () => {
    if (!waiveTarget) return;
    const task = waiveTarget;
    setBusyId(task.id);
    try {
      await priceAnomalyApi.waive(task.id, { remark: remark || undefined });
      setLastMessage(t('scm.price_anomaly.k47', { item: task.itemName }));
      setWaiveTarget(null);
      setRemark('');
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.price_anomaly.k45', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const summary = ledger?.summary;
  const items = ledger?.items ?? [];
  const taskSummary = tasks?.summary;
  const taskItems = tasks?.items ?? [];
  const openTasks = taskItems.filter((x) => x.status === 'open' || x.status === 'negotiating');

  const statusLabel = (status: string) => {
    if (status === 'resolved') return t('scm.price_anomaly.k38');
    if (status === 'waived') return t('scm.price_anomaly.k39');
    return t('scm.price_anomaly.k37');
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Scale size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.price_anomaly.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.price_anomaly.k1')}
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
          <ToggleButtonGroup
            size='small'
            exclusive
            value={days}
            onChange={(_e, v) => {
              if (v) {
                setDays(v);
                void load(v, threshold);
              }
            }}
          >
            <ToggleButton value={90}>{t('scm.price_anomaly.k3')}</ToggleButton>
            <ToggleButton value={180}>{t('scm.price_anomaly.k4')}</ToggleButton>
            <ToggleButton value={365}>{t('scm.price_anomaly.k5')}</ToggleButton>
          </ToggleButtonGroup>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.price_anomaly.k6')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={threshold}
            onChange={(_e, v) => {
              if (v) {
                setThreshold(v);
                void load(days, v);
              }
            }}
          >
            <ToggleButton value={10}>10%</ToggleButton>
            <ToggleButton value={15}>15%</ToggleButton>
            <ToggleButton value={20}>20%</ToggleButton>
          </ToggleButtonGroup>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.price_anomaly.k10')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<TrendingUp size={16} />}
            onClick={() => void createAll()}
            disabled={batchBusy || items.length === 0}
          >
            {t('scm.price_anomaly.k11')}
          </Button>
        </Stack>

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
              {t('scm.price_anomaly.k12')}
            </Typography>
            <Typography variant='h6'>{summary?.materials ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.price_anomaly.k13')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {summary?.highCases ?? 0}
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
              {t('scm.price_anomaly.k14')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {summary?.watchCases ?? 0}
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
              {t('scm.price_anomaly.k15')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {formatMoney(summary?.impactAmount)}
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
              {t('scm.price_anomaly.k16')}
            </Typography>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.worstItem
                ? t('scm.price_anomaly.k60', {
                    item: summary.worstItem,
                    pct: price(summary.worstDeviationPct, 2),
                  })
                : '-'}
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

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.price_anomaly.k30', { days, threshold })}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 320 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 178 }}>{t('scm.price_anomaly.k17')}</TableCell>
                  <TableCell sx={{ width: 132 }}>{t('scm.price_anomaly.k18')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 86 }}
                  >
                    {t('scm.price_anomaly.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 86 }}
                  >
                    {t('scm.price_anomaly.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 74 }}
                  >
                    {t('scm.price_anomaly.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96 }}
                  >
                    {t('scm.price_anomaly.k22')}
                  </TableCell>
                  <TableCell sx={{ width: 62 }}>{t('scm.price_anomaly.k23')}</TableCell>
                  <TableCell sx={{ width: 112 }}>{t('scm.price_anomaly.k24')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 92 }}
                  >
                    {t('scm.price_anomaly.k25')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.itemName}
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
                        title={row.itemName}
                      >
                        {row.itemName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {t('scm.price_anomaly.k56', { count: row.dealCount })} ·{' '}
                        {row.lastOrderNo ?? '-'}
                      </Typography>
                    </TableCell>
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
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {price(row.baselinePrice)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {price(row.currentPrice)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        color='error.main'
                        sx={{ fontWeight: 600 }}
                      >
                        +{price(row.deviationPct, 2)}%
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.impactAmount)}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        label={
                          row.level === 'high'
                            ? t('scm.price_anomaly.k28')
                            : t('scm.price_anomaly.k29')
                        }
                        color={row.level === 'high' ? 'error' : 'warning'}
                        variant='outlined'
                      />
                    </TableCell>
                    <TableCell>
                      {row.taskNo ? (
                        <Typography
                          variant='caption'
                          sx={{ fontSize: 'var(--type-xs)' }}
                          title={row.taskNo}
                        >
                          {row.taskNo}
                        </Typography>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          -
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell align='right'>
                      {(() => {
                        const inTalk =
                          row.taskStatus === 'open' || row.taskStatus === 'negotiating';
                        return (
                          <Button
                            size='small'
                            disabled={inTalk || busyId === row.itemName}
                            onClick={() => void createOne(row)}
                          >
                            {inTalk
                              ? t('scm.price_anomaly.k27')
                              : row.taskNo
                                ? t('scm.price_anomaly.k64')
                                : t('scm.price_anomaly.k26')}
                          </Button>
                        );
                      })()}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        <Divider sx={{ my: 2 }} />

        <Stack
          direction='row'
          spacing={1.5}
          sx={{ alignItems: 'center', mb: 1 }}
        >
          <Typography variant='subtitle2'>{t('scm.price_anomaly.k31')}</Typography>
          <Chip
            size='small'
            color='warning'
            variant='outlined'
            label={`${t('scm.price_anomaly.k58')} ${taskSummary?.openCount ?? 0}`}
          />
          <Chip
            size='small'
            color='success'
            variant='outlined'
            label={`${t('scm.price_anomaly.k38')} ${taskSummary?.resolvedCount ?? 0}`}
          />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.price_anomaly.k42')} {formatMoney(taskSummary?.savedAmount)} ·{' '}
            {t('scm.price_anomaly.k43')} {formatMoney(taskSummary?.openImpactAmount)}
          </Typography>
        </Stack>

        {openTasks.length === 0 && taskItems.length === 0 ? (
          <Alert
            severity='info'
            sx={{ py: 0.5 }}
          >
            {t('scm.price_anomaly.k55')}
          </Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 260 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 140 }}>{t('scm.price_anomaly.k32')}</TableCell>
                  <TableCell sx={{ width: 168 }}>{t('scm.price_anomaly.k17')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 88 }}
                  >
                    {t('scm.price_anomaly.k33')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 88 }}
                  >
                    {t('scm.price_anomaly.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 88 }}
                  >
                    {t('scm.price_anomaly.k34')}
                  </TableCell>
                  <TableCell sx={{ width: 76 }}>{t('scm.price_anomaly.k35')}</TableCell>
                  <TableCell sx={{ width: 86 }}>{t('scm.price_anomaly.k36')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 148 }}
                  >
                    {t('scm.price_anomaly.k25')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {taskItems.map((task) => {
                  const done = task.status === 'resolved' || task.status === 'waived';
                  return (
                    <TableRow
                      key={task.id}
                      hover
                    >
                      <TableCell>
                        <Typography
                          variant='caption'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {task.taskNo}
                        </Typography>
                      </TableCell>
                      <TableCell>
                        <Typography
                          variant='body2'
                          sx={{
                            fontSize: designTokens.typography.fontSize.xs,
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={task.itemName}
                        >
                          {task.itemName}
                        </Typography>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {price(task.targetPrice ?? task.baselinePrice)}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {price(task.currentPrice)}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <Typography
                          variant='body2'
                          color={task.achievedPrice ? 'success.main' : 'text.secondary'}
                        >
                          {price(task.achievedPrice)}
                        </Typography>
                      </TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={statusLabel(task.status)}
                          color={STATUS_COLOR[task.status] ?? 'default'}
                          variant='outlined'
                        />
                      </TableCell>
                      <TableCell>
                        <Typography
                          variant='caption'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {task.owner ?? '-'}
                        </Typography>
                      </TableCell>
                      <TableCell align='right'>
                        {done ? (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {task.resolvedAt ?? '-'}
                          </Typography>
                        ) : (
                          <Stack
                            direction='row'
                            spacing={0.5}
                            sx={{ justifyContent: 'flex-end' }}
                          >
                            <Button
                              size='small'
                              disabled={busyId === task.id}
                              onClick={() => {
                                setResolveTarget(task);
                                setAchievedPrice('');
                                setRemark('');
                              }}
                            >
                              {t('scm.price_anomaly.k40')}
                            </Button>
                            <Button
                              size='small'
                              color='inherit'
                              disabled={busyId === task.id}
                              onClick={() => {
                                setWaiveTarget(task);
                                setRemark('');
                              }}
                            >
                              {t('scm.price_anomaly.k41')}
                            </Button>
                          </Stack>
                        )}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.price_anomaly.k59')}
        </Typography>
        <Button onClick={onClose}>{t('scm.price_anomaly.k52')}</Button>
      </DialogActions>

      <Dialog
        open={Boolean(resolveTarget)}
        onClose={() => setResolveTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>{t('scm.price_anomaly.k48')}</DialogTitle>
        <DialogContent>
          <Typography
            variant='body2'
            sx={{ mb: 1.5 }}
          >
            {resolveTarget?.itemName} · {price(resolveTarget?.currentPrice)} →{' '}
            {price(resolveTarget?.targetPrice ?? resolveTarget?.baselinePrice)}
          </Typography>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              size='small'
              type='number'
              label={t('scm.price_anomaly.k49')}
              value={achievedPrice}
              onChange={(e) => setAchievedPrice(e.target.value)}
            />
            <TextField
              size='small'
              label={t('scm.price_anomaly.k50')}
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setResolveTarget(null)}>{t('scm.price_anomaly.k52')}</Button>
          <Button
            variant='contained'
            disabled={busyId === resolveTarget?.id}
            onClick={() => void submitResolve()}
          >
            {t('scm.price_anomaly.k51')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(waiveTarget)}
        onClose={() => setWaiveTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center' }}
          >
            <X size={18} />
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {t('scm.price_anomaly.k41')}
            </Typography>
          </Stack>
        </DialogTitle>
        <DialogContent>
          <Typography
            variant='body2'
            sx={{ mb: 1.5 }}
          >
            {waiveTarget?.itemName}
          </Typography>
          <TextField
            size='small'
            fullWidth
            label={t('scm.price_anomaly.k53')}
            value={remark}
            onChange={(e) => setRemark(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setWaiveTarget(null)}>{t('scm.price_anomaly.k52')}</Button>
          <Button
            variant='contained'
            color='inherit'
            disabled={busyId === waiveTarget?.id}
            onClick={() => void submitWaive()}
          >
            {t('scm.price_anomaly.k54')}
          </Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
