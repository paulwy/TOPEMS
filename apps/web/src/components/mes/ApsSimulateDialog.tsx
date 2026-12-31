/**
 * APS 排程试算对话框
 *
 * 对应后端 `POST /api/mes/aps/schedule/simulate`。此前页面上的「排程模拟」按钮只弹
 * 「功能提示 / 排程模拟功能开发中」，端点没有任何调用方；这里做成真实 what-if：
 *
 * - 订单池：`mes.production_orders` 中 `pending` + `released` 两态（与后端
 *   `fetch_pending_orders` 的 `status IN ('pending','released')` 口径一致）；
 * - 每单可选覆盖优先级（low/normal/high/urgent，留空即按库内），覆盖项由后端
 *   注入排程引擎，影响排序、展望裁剪、延期判定与风险等级；
 * - 结果面板展示完成时间、准时率、已排/未排/延期数与引擎告警，不落库。
 *
 * @module components/mes
 */

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  FormControl,
  InputLabel,
  LinearProgress,
  MenuItem,
  Select,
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
import { Play } from 'lucide-react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import { apsOptimizationApi, productionOrderApi } from '@/api/mes';
import type { ProductionOrder } from '@/api/mes/types';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

type Strategy = 'forward' | 'backward' | 'bidirectional' | 'bottleneck_driven';
type PriorityLabel = 'low' | 'normal' | 'high' | 'urgent';

interface ApsSimulateDialogProps {
  open: boolean;
  onClose: () => void;
  /** 继承页面当前选择的排程策略作为默认值 */
  defaultStrategy: Strategy;
}

/** 与后端 `fetch_pending_orders` 一致的两个可排程状态。 */
const PENDING_STATUSES = ['pending', 'released'] as const;

const PRIORITY_OPTIONS: PriorityLabel[] = ['low', 'normal', 'high', 'urgent'];

const formatDateTime = (iso: string): string => {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '-';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

const formatMakespan = (hours: number): string => {
  if (!Number.isFinite(hours) || hours <= 0) return '-';
  const totalMinutes = Math.round(hours * 60);
  const days = Math.floor(totalMinutes / (24 * 60));
  const restHours = Math.floor((totalMinutes % (24 * 60)) / 60);
  return days > 0 ? `${days}d ${restHours}h` : `${restHours}h`;
};

const ApsSimulateDialog: React.FC<ApsSimulateDialogProps> = ({
  open,
  onClose,
  defaultStrategy,
}) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [scenarioName, setScenarioName] = useState('');
  const [strategy, setStrategy] = useState<Strategy>(defaultStrategy);
  const [startTime, setStartTime] = useState('');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [priorityOverrides, setPriorityOverrides] = useState<Record<string, PriorityLabel>>({});

  // 每次打开重置：场景名默认按时间生成，起始时间默认当前，订单默认全选
  useEffect(() => {
    if (!open) return;
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    setScenarioName(
      `${t('pages.aps_simulate_page.default_scenario')}-${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`
    );
    setStrategy(defaultStrategy);
    setStartTime(
      `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}T${pad(now.getHours())}:${pad(now.getMinutes())}`
    );
    setPriorityOverrides({});
  }, [open, defaultStrategy, t]);

  const ordersQuery = useQuery({
    queryKey: ['mes', 'aps', 'simulate', 'pending_orders'],
    enabled: open,
    staleTime: 60 * 1000,
    queryFn: async () => {
      // 后端 `list` 只接受单个 status，`pending` + `released` 两次取并集
      const responses = await Promise.all(
        PENDING_STATUSES.map((status) =>
          productionOrderApi.list({ status, page_size: 200, page: 1 })
        )
      );
      const merged = new Map<string, ProductionOrder>();
      for (const res of responses) {
        if (!res.success) {
          throw new Error(res.message || t('pages.aps_simulate_page.message.load_fail'));
        }
        for (const order of res.data?.orders ?? []) merged.set(order.id, order);
      }
      return [...merged.values()].sort((a, b) =>
        (a.order_no ?? '').localeCompare(b.order_no ?? '')
      );
    },
  });

  const orders = useMemo(() => ordersQuery.data ?? [], [ordersQuery.data]);

  // 订单首次加载后默认全选
  useEffect(() => {
    if (orders.length > 0 && selectedIds.length === 0) {
      setSelectedIds(orders.map((o) => o.id));
    }
  }, [orders, selectedIds.length]);

  const toggleOrder = useCallback((id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  }, []);

  const toggleAll = useCallback(() => {
    setSelectedIds((prev) => (prev.length === orders.length ? [] : orders.map((o) => o.id)));
  }, [orders]);

  const simulateMutation = useMutation({
    mutationFn: apsOptimizationApi.simulate,
    onError: (err: Error) =>
      addNotification({
        type: 'error',
        title: t('pages.aps_simulate_page.message.run_fail_title'),
        message: err.message,
      }),
  });

  const result = simulateMutation.data?.data ?? null;
  const runError =
    simulateMutation.data && !simulateMutation.data.success
      ? simulateMutation.data.message || t('pages.aps_simulate_page.message.run_fail_default')
      : null;

  const handleRun = useCallback(() => {
    if (selectedIds.length === 0) {
      addNotification({
        type: 'info',
        title: t('pages.aps_simulate_page.message.select_required_title'),
        message: t('pages.aps_simulate_page.message.select_required_body'),
      });
      return;
    }
    simulateMutation.mutate({
      scenario_name: scenarioName.trim() || t('pages.aps_simulate_page.default_scenario'),
      strategy,
      ...(startTime ? { start_time: new Date(startTime).toISOString() } : {}),
      orders: selectedIds.map((id) => ({
        order_id: id,
        ...(priorityOverrides[id] ? { priority: priorityOverrides[id] } : {}),
      })),
    });
  }, [
    addNotification,
    priorityOverrides,
    scenarioName,
    selectedIds,
    simulateMutation,
    startTime,
    strategy,
    t,
  ]);

  const handleClose = useCallback(() => {
    if (simulateMutation.isPending) return;
    simulateMutation.reset();
    setSelectedIds([]);
    onClose();
  }, [onClose, simulateMutation]);

  const allSelected = orders.length > 0 && selectedIds.length === orders.length;
  const someSelected = selectedIds.length > 0 && !allSelected;

  return (
    <Dialog
      open={open}
      onClose={handleClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>{t('pages.aps_simulate_page.title')}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('pages.aps_simulate_page.description')}
          </Typography>

          <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
            <TextField
              size='small'
              label={t('pages.aps_simulate_page.field.scenario')}
              value={scenarioName}
              onChange={(e) => setScenarioName(e.target.value)}
              sx={{ minWidth: 260 }}
            />
            <FormControl
              size='small'
              sx={{ minWidth: 200 }}
            >
              <InputLabel>{t('pages.aps_simulate_page.field.strategy')}</InputLabel>
              <Select
                label={t('pages.aps_simulate_page.field.strategy')}
                value={strategy}
                onChange={(e) => setStrategy(e.target.value as Strategy)}
              >
                <MenuItem value='forward'>{t('pages.aps_simulate_page.strategy.forward')}</MenuItem>
                <MenuItem value='backward'>
                  {t('pages.aps_simulate_page.strategy.backward')}
                </MenuItem>
                <MenuItem value='bidirectional'>
                  {t('pages.aps_simulate_page.strategy.bidirectional')}
                </MenuItem>
                <MenuItem value='bottleneck_driven'>
                  {t('pages.aps_simulate_page.strategy.bottleneck_driven')}
                </MenuItem>
              </Select>
            </FormControl>
            <TextField
              size='small'
              type='datetime-local'
              label={t('pages.aps_simulate_page.field.start_time')}
              value={startTime}
              onChange={(e) => setStartTime(e.target.value)}
              slotProps={{ inputLabel: { shrink: true } }}
              sx={{ minWidth: 220 }}
            />
          </Box>

          <Divider />

          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Typography variant='subtitle2'>
              {t('pages.aps_simulate_page.orders_title', {
                selected: selectedIds.length,
                total: orders.length,
              })}
            </Typography>
            <Chip
              size='small'
              variant='outlined'
              label={t('pages.aps_simulate_page.orders_hint')}
            />
          </Box>

          {ordersQuery.isPending && <LinearProgress />}
          {ordersQuery.isError && (
            <Alert severity='error'>
              {extractErrorMessage(
                ordersQuery.error,
                t('pages.aps_simulate_page.message.load_fail')
              )}
            </Alert>
          )}
          {!ordersQuery.isPending && !ordersQuery.isError && orders.length === 0 && (
            <Alert severity='info'>{t('pages.aps_simulate_page.message.empty_orders')}</Alert>
          )}

          {orders.length > 0 && (
            <TableContainer sx={{ maxHeight: 320 }}>
              <Table
                size='small'
                stickyHeader
              >
                <TableHead>
                  <TableRow>
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        checked={allSelected}
                        indeterminate={someSelected}
                        onChange={toggleAll}
                        slotProps={{
                          input: { 'aria-label': t('pages.aps_simulate_page.col.select_all') },
                        }}
                      />
                    </TableCell>
                    <TableCell>{t('pages.aps_simulate_page.col.order_no')}</TableCell>
                    <TableCell>{t('pages.aps_simulate_page.col.product')}</TableCell>
                    <TableCell align='right'>{t('pages.aps_simulate_page.col.quantity')}</TableCell>
                    <TableCell>{t('pages.aps_simulate_page.col.due')}</TableCell>
                    <TableCell>{t('pages.aps_simulate_page.col.priority_override')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {orders.map((order) => (
                    <TableRow
                      key={order.id}
                      hover
                      selected={selectedIds.includes(order.id)}
                    >
                      <TableCell padding='checkbox'>
                        <Checkbox
                          size='small'
                          checked={selectedIds.includes(order.id)}
                          onChange={() => toggleOrder(order.id)}
                          slotProps={{ input: { 'aria-label': order.order_no } }}
                        />
                      </TableCell>
                      <TableCell>{order.order_no}</TableCell>
                      <TableCell>{order.product_name}</TableCell>
                      <TableCell align='right'>{order.quantity}</TableCell>
                      <TableCell>
                        {order.planned_end_date ? formatDateTime(order.planned_end_date) : '-'}
                      </TableCell>
                      <TableCell>
                        <Select
                          size='small'
                          displayEmpty
                          value={priorityOverrides[order.id] ?? ''}
                          onChange={(e) => {
                            const value = e.target.value as PriorityLabel | '';
                            setPriorityOverrides((prev) => {
                              const next = { ...prev };
                              if (value === '') delete next[order.id];
                              else next[order.id] = value;
                              return next;
                            });
                          }}
                          sx={{ minWidth: 130 }}
                        >
                          <MenuItem value=''>
                            {t('pages.aps_simulate_page.priority.inherit')}
                          </MenuItem>
                          {PRIORITY_OPTIONS.map((p) => (
                            <MenuItem
                              key={p}
                              value={p}
                            >
                              {t(`pages.aps_simulate_page.priority.${p}`)}
                            </MenuItem>
                          ))}
                        </Select>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          )}

          {simulateMutation.isPending && (
            <Box>
              <LinearProgress />
              <Typography
                variant='body2'
                sx={{ mt: 1, textAlign: 'center' }}
              >
                {t('pages.aps_simulate_page.message.running')}
              </Typography>
            </Box>
          )}

          {runError && <Alert severity='error'>{runError}</Alert>}

          {result && (
            <>
              <Divider />
              <Typography variant='subtitle1'>
                {t('pages.aps_simulate_page.result.title', { scenario: result.scenario_name })}
              </Typography>
              <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
                <Chip
                  color='primary'
                  label={t('pages.aps_simulate_page.result.makespan', {
                    value: formatMakespan(result.total_makespan_hours),
                  })}
                />
                <Chip
                  color={result.on_time_rate >= 90 ? 'success' : 'warning'}
                  label={t('pages.aps_simulate_page.result.on_time_rate', {
                    value: result.on_time_rate.toFixed(1),
                  })}
                />
                <Chip
                  variant='outlined'
                  label={t('pages.aps_simulate_page.result.scheduled', {
                    scheduled: result.scheduled_orders,
                    unscheduled: result.unscheduled_orders,
                  })}
                />
                <Chip
                  color={result.tardy_count > 0 ? 'error' : 'default'}
                  variant={result.tardy_count > 0 ? 'filled' : 'outlined'}
                  label={t('pages.aps_simulate_page.result.tardy', { count: result.tardy_count })}
                />
              </Box>

              {result.warnings.length > 0 && (
                <Alert severity='warning'>
                  <Typography variant='body2'>
                    {t('pages.aps_simulate_page.result.warnings', {
                      count: result.warnings.length,
                    })}
                  </Typography>
                  {result.warnings.slice(0, 10).map((w) => (
                    <Typography
                      key={w}
                      variant='caption'
                      component='div'
                    >
                      · {w}
                    </Typography>
                  ))}
                </Alert>
              )}

              {Object.keys(result.resource_utilization).length > 0 && (
                <Box>
                  <Typography
                    variant='subtitle2'
                    gutterBottom
                  >
                    {t('pages.aps_simulate_page.result.utilization')}
                  </Typography>
                  <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
                    {Object.entries(result.resource_utilization)
                      .sort((a, b) => b[1] - a[1])
                      .map(([station, rate]) => (
                        <Chip
                          key={station}
                          size='small'
                          variant='outlined'
                          label={`${station}: ${rate.toFixed(1)}%`}
                        />
                      ))}
                  </Box>
                </Box>
              )}

              {result.simulated_schedules.length > 0 && (
                <TableContainer sx={{ maxHeight: 320 }}>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('pages.aps_simulate_page.col.order_no')}</TableCell>
                        <TableCell>{t('pages.aps_simulate_page.col.station')}</TableCell>
                        <TableCell>{t('pages.aps_simulate_page.col.planned_start')}</TableCell>
                        <TableCell>{t('pages.aps_simulate_page.col.planned_end')}</TableCell>
                        <TableCell>{t('pages.aps_simulate_page.col.priority')}</TableCell>
                        <TableCell>{t('pages.aps_simulate_page.col.risk')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {result.simulated_schedules.map((item) => (
                        <TableRow key={item.order_id}>
                          <TableCell>{item.order_no}</TableCell>
                          <TableCell>{item.work_station_name}</TableCell>
                          <TableCell>{formatDateTime(item.planned_start)}</TableCell>
                          <TableCell>{formatDateTime(item.planned_end)}</TableCell>
                          <TableCell>{item.priority ?? '-'}</TableCell>
                          <TableCell>
                            <Chip
                              size='small'
                              variant='outlined'
                              label={t(`pages.aps_simulate_page.risk.${item.risk_level}`)}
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
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button
          onClick={handleClose}
          disabled={simulateMutation.isPending}
        >
          {t('pages.aps_simulate_page.action.close')}
        </Button>
        <Button
          variant='contained'
          startIcon={<Play size={16} />}
          onClick={handleRun}
          disabled={simulateMutation.isPending || orders.length === 0}
        >
          {t('pages.aps_simulate_page.action.run')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default ApsSimulateDialog;
