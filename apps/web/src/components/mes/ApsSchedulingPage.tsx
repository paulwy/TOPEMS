import React, { useCallback, useMemo, useState } from 'react';
import styles from './ApsSchedulingPage.module.css';
import {
  Box,
  Typography,
  Button,
  Select,
  MenuItem,
  FormControl,
  InputLabel,
  Grid,
  Chip,
  LinearProgress,
  Alert,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  IconButton,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery } from '@tanstack/react-query';
import { useNotificationStore } from '@/store';
import {
  Brain,
  Play,
  CheckCircle,
  XCircle,
  TrendingUp,
  Gauge,
  Zap,
  BarChart3,
  Eye,
} from 'lucide-react';
import { designTokens } from '@topems/tokens';
import type { ApsScheduleResult, ApsScheduleItem, SimulateResult } from '@/api/mes';
import { apsOptimizationApi } from '@/api/mes';
import { QUERY_KEYS, queryClient } from '@/lib/reactQuery';
import { StatsPageTemplate } from '@/components/templates/StatsPageTemplate';
import type {
  StatCard,
  ChartConfig,
  DataTable,
  TabItem,
} from '@/components/templates/StatsPageTemplate';

const ct = designTokens.colors;

type TabValue = 'schedule' | 'optimization' | 'bottleneck';
type Strategy = 'forward' | 'backward' | 'bidirectional' | 'bottleneck_driven';

const riskColorMap: Record<string, string> = {
  low: ct.success.main,
  medium: ct.warning.main,
  high: ct.error.main,
  critical: ct.purple['500'],
};

const riskLabelMap: Record<string, string> = {
  low: i18n.t('pages.aps_scheduling_page.risk.low'),
  medium: i18n.t('pages.aps_scheduling_page.risk.medium'),
  high: i18n.t('pages.aps_scheduling_page.risk.high'),
  critical: i18n.t('pages.aps_scheduling_page.risk.critical'),
};

const strategyLabelKeys: Record<Strategy, string> = {
  forward: 'pages.aps_scheduling_page.strategy.forward',
  backward: 'pages.aps_scheduling_page.strategy.backward',
  bidirectional: 'pages.aps_scheduling_page.strategy.bidirectional',
  bottleneck_driven: 'pages.aps_scheduling_page.strategy.bottleneck_driven',
};

const strategyDescriptionKeys: Record<Strategy, string> = {
  forward: 'pages.aps_scheduling_page.strategy.forward_desc',
  backward: 'pages.aps_scheduling_page.strategy.backward_desc',
  bidirectional: 'pages.aps_scheduling_page.strategy.bidirectional_desc',
  bottleneck_driven: 'pages.aps_scheduling_page.strategy.bottleneck_desc',
};

const ApsSchedulingPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const { addNotification } = useNotificationStore();
  const [activeTab, setActiveTab] = useState<TabValue>('schedule');
  const [strategy, setStrategy] = useState<Strategy>('forward');
  const [scheduleResult, setScheduleResult] = useState<ApsScheduleResult | null>(null);
  const [simulateResult, setSimulateResult] = useState<SimulateResult | null>(null);
  const [selectedItem, setSelectedItem] = useState<ApsScheduleItem | null>(null);

  const scheduleMutation = useMutation({
    mutationFn: apsOptimizationApi.schedule,
    onSuccess: (res) => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.APS_OPTIMIZATION_REPORT_BASE,
        exact: false,
        refetchType: 'active',
      });
      if (res.success && res.data) {
        setScheduleResult(res.data);
        addNotification({
          type: 'success',
          title: i18n.t('pages.aps_scheduling_page.toast.schedule_success_title'),
          message: i18n.t('pages.aps_scheduling_page.toast.schedule_success_message', {
            scheduled: res.data.scheduled_orders,
            total: res.data.total_orders,
          }),
        });
      } else {
        addNotification({
          type: 'error',
          title: i18n.t('pages.aps_scheduling_page.toast.schedule_failed_title'),
          message: res.message || i18n.t('pages.aps_scheduling_page.toast.schedule_failed_message'),
        });
      }
    },
    onError: (err: Error) =>
      addNotification({
        type: 'error',
        title: i18n.t('pages.aps_scheduling_page.toast.schedule_failed_title'),
        message: err.message,
      }),
  });

  const simulateMutation = useMutation({
    mutationFn: apsOptimizationApi.simulate,
    onSuccess: (res) => {
      if (res.success && res.data) {
        setSimulateResult(res.data);
        addNotification({
          type: 'success',
          title: i18n.t('pages.aps_scheduling_page.toast.simulate_success_title'),
          message: i18n.t('pages.aps_scheduling_page.toast.simulate_success_message', {
            scenario: res.data.scenario_name,
            orders: res.data.simulated_schedules.length,
            hours: res.data.total_makespan_hours.toFixed(1),
            rate: res.data.on_time_rate.toFixed(1),
          }),
        });
      } else {
        addNotification({
          type: 'error',
          title: i18n.t('pages.aps_scheduling_page.toast.simulate_failed_title'),
          message: res.message || i18n.t('pages.aps_scheduling_page.toast.simulate_failed_message'),
        });
      }
    },
    onError: (err: Error) =>
      addNotification({
        type: 'error',
        title: i18n.t('pages.aps_scheduling_page.toast.simulate_failed_title'),
        message: err.message,
      }),
  });

  const { data: optimizationReport, isPending: reportLoading } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.APS_OPTIMIZATION_REPORT_BASE,
    queryFn: apsOptimizationApi.getOptimizationReport,
    staleTime: 5 * 60 * 1000,
  });

  const { data: bottleneckAnalysis, isPending: bottleneckLoading } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.APS_BOTTLENECK_ANALYSIS_BASE,
    queryFn: () => apsOptimizationApi.getBottleneckAnalysis('7d'),
    staleTime: 5 * 60 * 1000,
  });

  const handleRunSchedule = useCallback(() => {
    scheduleMutation.mutate({
      strategy,
      overwrite_existing: true,
    });
  }, [scheduleMutation, strategy]);

  const handleSimulate = useCallback(() => {
    // 已执行过排程时以该批订单为试算范围，否则交由后端按「全部待排程订单」试算
    const orders = scheduleResult ? scheduleResult.items.map((item) => item.order_id) : [];
    simulateMutation.mutate({
      scenario_name: `${i18n.t(strategyLabelKeys[strategy])} · ${new Date().toLocaleString()}`,
      strategy,
      orders,
    });
  }, [scheduleResult, simulateMutation, strategy]);

  const report = optimizationReport?.data;
  const bottleneck = bottleneckAnalysis?.data;

  const tabItems: TabItem[] = useMemo(
    () => [
      {
        value: 'schedule',
        label: i18n.t('pages.aps_scheduling_page.tab.schedule'),
        icon: <Brain size={16} />,
      },
      {
        value: 'optimization',
        label: i18n.t('pages.aps_scheduling_page.tab.optimization'),
        icon: <BarChart3 size={16} />,
      },
      {
        value: 'bottleneck',
        label: i18n.t('pages.aps_scheduling_page.tab.bottleneck'),
        icon: <Gauge size={16} />,
      },
    ],
    []
  );

  const loading = useMemo(() => {
    switch (activeTab) {
      case 'schedule':
        return scheduleMutation.isPending;
      case 'optimization':
        return reportLoading;
      case 'bottleneck':
        return bottleneckLoading;
      default:
        return false;
    }
  }, [activeTab, scheduleMutation.isPending, reportLoading, bottleneckLoading]);

  const statCards = useMemo<StatCard[]>(() => {
    if (activeTab === 'schedule' && scheduleResult) {
      return [
        {
          id: 'scheduled_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.scheduled_orders'),
          value: scheduleResult.scheduled_orders,
          suffix: ` / ${scheduleResult.total_orders} ${i18n.t('pages.aps_scheduling_page.unit.orders')}`,
          icon: <CheckCircle size={18} />,
          color: 'primary',
        },
        {
          id: 'average_utilization',
          title: i18n.t('pages.aps_scheduling_page.stat.average_utilization'),
          value: scheduleResult.average_utilization.toFixed(1),
          suffix: '%',
          icon: <TrendingUp size={18} />,
          color: 'success',
        },
        {
          id: 'total_makespan',
          title: i18n.t('pages.aps_scheduling_page.stat.total_makespan'),
          value: scheduleResult.total_makespan_hours.toFixed(1),
          suffix: 'h',
          icon: <Gauge size={18} />,
          color: 'warning',
        },
        {
          id: 'tardy_count',
          title: i18n.t('pages.aps_scheduling_page.stat.tardy_count'),
          value: scheduleResult.tardy_count,
          icon: <XCircle size={18} />,
          color: scheduleResult.tardy_count > 0 ? 'error' : 'success',
        },
      ];
    }

    if (activeTab === 'optimization' && report) {
      return [
        {
          id: 'total_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.total_orders'),
          value: report.total_orders,
          icon: <Brain size={18} />,
          color: 'primary',
        },
        {
          id: 'on_time_rate',
          title: i18n.t('pages.aps_scheduling_page.stat.on_time_rate'),
          value: report.on_time_rate.toFixed(1),
          suffix: '%',
          icon: <CheckCircle size={18} />,
          color: 'success',
        },
        {
          id: 'average_lead_time',
          title: i18n.t('pages.aps_scheduling_page.stat.average_lead_time'),
          value: report.average_lead_time_hours.toFixed(1),
          suffix: 'h',
          icon: <TrendingUp size={18} />,
          color: 'info',
        },
        {
          id: 'unscheduled_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.unscheduled_orders'),
          value: report.unscheduled_orders,
          icon: <XCircle size={18} />,
          color: 'warning',
        },
      ];
    }

    if (activeTab === 'bottleneck' && bottleneck) {
      return [
        {
          id: 'total_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.total_orders'),
          value: bottleneck.throughput_analysis.total_orders,
          icon: <Brain size={18} />,
          color: 'primary',
        },
        {
          id: 'completed_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.completed_orders'),
          value: bottleneck.throughput_analysis.completed_orders,
          icon: <CheckCircle size={18} />,
          color: 'success',
        },
        {
          id: 'in_progress_orders',
          title: i18n.t('pages.aps_scheduling_page.stat.in_progress_orders'),
          value: bottleneck.throughput_analysis.in_progress_orders,
          icon: <Gauge size={18} />,
          color: 'warning',
        },
        {
          id: 'average_cycle_time',
          title: i18n.t('pages.aps_scheduling_page.stat.average_cycle_time'),
          value: bottleneck.throughput_analysis.average_cycle_time_hours.toFixed(1),
          suffix: 'h',
          icon: <TrendingUp size={18} />,
          color: 'info',
        },
      ];
    }

    return [];
  }, [activeTab, scheduleResult, report, bottleneck]);

  const charts = useMemo<ChartConfig[]>(() => {
    if (activeTab === 'schedule' && scheduleResult) {
      const riskCounts = scheduleResult.items.reduce(
        (acc, item) => {
          acc[item.risk_level] = (acc[item.risk_level] || 0) + 1;
          return acc;
        },
        {} as Record<string, number>
      );
      const data = Object.entries(riskCounts).map(([level, count]) => ({
        name: riskLabelMap[level] || level,
        value: count,
        color: riskColorMap[level],
      }));
      return data.length > 0
        ? [
            {
              id: 'risk-distribution',
              title: i18n.t('pages.aps_scheduling_page.chart.risk_distribution'),
              type: 'pie',
              dataKey: 'value',
              nameKey: 'name',
              data,
            },
          ]
        : [];
    }

    if (activeTab === 'optimization' && report) {
      return [
        {
          id: 'bottleneck-utilization',
          title: i18n.t('pages.aps_scheduling_page.chart.bottleneck_utilization'),
          type: 'bar',
          dataKey: 'value',
          nameKey: 'name',
          data: report.bottleneck_resources
            .slice()
            .sort((a, b) => b.utilization_rate - a.utilization_rate)
            .map((r) => ({
              name: r.resource_name,
              value: Math.min(r.utilization_rate, 100),
              color:
                r.utilization_rate > 80
                  ? theme.palette.error.main
                  : r.utilization_rate > 60
                    ? theme.palette.warning.main
                    : theme.palette.success.main,
            })),
        },
      ];
    }

    if (activeTab === 'bottleneck' && bottleneck) {
      const utilized = Math.min(bottleneck.capacity_vs_demand.capacity_utilization, 100);
      return [
        {
          id: 'capacity-utilization',
          title: i18n.t('pages.aps_scheduling_page.chart.capacity_vs_demand'),
          type: 'donut',
          dataKey: 'value',
          nameKey: 'name',
          data: [
            {
              name: i18n.t('pages.aps_scheduling_page.chart.utilized'),
              value: utilized,
              color: theme.palette.primary.main,
            },
            {
              name: i18n.t('pages.aps_scheduling_page.chart.idle'),
              value: Math.max(100 - utilized, 0),
              color: theme.palette.grey[300],
            },
          ],
        },
        {
          id: 'bottleneck-resources',
          title: i18n.t('pages.aps_scheduling_page.chart.bottleneck_resources'),
          type: 'bar',
          dataKey: 'value',
          nameKey: 'name',
          data: bottleneck.bottleneck_resources
            .slice()
            .sort((a, b) => b.utilization_rate - a.utilization_rate)
            .map((r) => ({
              name: r.resource_name,
              value: Math.min(r.utilization_rate, 100),
              color:
                r.utilization_rate > 80 ? theme.palette.error.main : theme.palette.primary.main,
            })),
        },
      ];
    }

    return [];
  }, [activeTab, scheduleResult, report, bottleneck]);

  const tables = useMemo<DataTable[]>(() => {
    if (activeTab === 'schedule' && scheduleResult) {
      return [
        {
          id: 'schedule-items',
          title: i18n.t('pages.aps_scheduling_page.table.schedule_items'),
          columns: [
            {
              id: 'orderNo',
              label: i18n.t('pages.aps_scheduling_page.col.order_no'),
              field: 'order_no',
            },
            {
              id: 'product_name',
              label: i18n.t('pages.aps_scheduling_page.col.product'),
              field: 'product_name',
            },
            {
              id: 'quantity',
              label: i18n.t('pages.aps_scheduling_page.col.quantity'),
              field: 'quantity',
              align: 'center',
            },
            {
              id: 'work_station_name',
              label: i18n.t('pages.aps_scheduling_page.col.work_station'),
              field: 'work_station_name',
            },
            {
              id: 'planned_start',
              label: i18n.t('pages.aps_scheduling_page.col.planned_start'),
              field: 'planned_start',
              render: (value) =>
                new Date(String(value)).toLocaleString('zh-CN', {
                  month: 'short',
                  day: 'numeric',
                  hour: '2-digit',
                  minute: '2-digit',
                }),
            },
            {
              id: 'planned_end',
              label: i18n.t('pages.aps_scheduling_page.col.planned_end'),
              field: 'planned_end',
              render: (value) =>
                new Date(String(value)).toLocaleString('zh-CN', {
                  month: 'short',
                  day: 'numeric',
                  hour: '2-digit',
                  minute: '2-digit',
                }),
            },
            {
              id: 'processing_time_hours',
              label: i18n.t('pages.aps_scheduling_page.col.processing_time'),
              field: 'processing_time_hours',
              align: 'center',
              render: (value) => `${Number(value).toFixed(1)}h`,
            },
            {
              id: 'material_ready',
              label: i18n.t('pages.aps_scheduling_page.col.material'),
              field: 'material_ready',
              align: 'center',
              render: (value) =>
                value ? (
                  <Chip
                    size='small'
                    icon={<CheckCircle size={14} />}
                    label={i18n.t('pages.aps_scheduling_page.material.ready')}
                    color='success'
                  />
                ) : (
                  <Chip
                    size='small'
                    icon={<XCircle size={14} />}
                    label={i18n.t('pages.aps_scheduling_page.material.not_ready')}
                    color='error'
                  />
                ),
            },
            {
              id: 'feasibility_score',
              label: i18n.t('pages.aps_scheduling_page.col.feasibility'),
              field: 'feasibility_score',
              align: 'center',
              render: (value) => (
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  <LinearProgress
                    variant='determinate'
                    value={Number(value)}
                    sx={{
                      width: 60,
                      height: 1,
                      borderRadius: 9999,
                    }}
                  />
                  <Typography variant='caption'>{Number(value).toFixed(0)}%</Typography>
                </Box>
              ),
            },
            {
              id: 'risk_level',
              label: i18n.t('pages.aps_scheduling_page.col.risk'),
              field: 'risk_level',
              align: 'center',
              render: (value) => (
                <Chip
                  size='small'
                  label={riskLabelMap[String(value)] || String(value)}
                  sx={{
                    bgcolor: riskColorMap[String(value)] || theme.palette.grey[400],
                    color: ct.common.white,
                    fontWeight: 500,
                  }}
                />
              ),
            },
            {
              id: 'detail',
              label: i18n.t('pages.aps_scheduling_page.col.detail'),
              align: 'center',
              render: (_value, row) => (
                <IconButton
                  size='small'
                  onClick={() => setSelectedItem(row as unknown as ApsScheduleItem)}
                  aria-label={i18n.t('pages.aps_scheduling_page.action.view_detail')}
                >
                  <Eye size={16} />
                </IconButton>
              ),
            },
          ],
          data: scheduleResult.items as unknown as Record<string, unknown>[],
        },
      ];
    }

    if (activeTab === 'optimization' && report) {
      return [
        {
          id: 'improvement-suggestions',
          title: i18n.t('pages.aps_scheduling_page.table.improvement_suggestions'),
          columns: [
            {
              id: 'category',
              label: i18n.t('pages.aps_scheduling_page.col.category'),
              field: 'category',
              align: 'center',
              render: (value) => (
                <Chip
                  size='small'
                  label={String(value)}
                  color='primary'
                  variant='outlined'
                />
              ),
            },
            {
              id: 'title',
              label: i18n.t('pages.aps_scheduling_page.col.title'),
              field: 'title',
            },
            {
              id: 'description',
              label: i18n.t('pages.aps_scheduling_page.col.description'),
              field: 'description',
            },
            {
              id: 'estimated_impact',
              label: i18n.t('pages.aps_scheduling_page.col.estimated_impact'),
              field: 'estimated_impact',
              align: 'center',
              render: (value) => (
                <Typography
                  variant='caption'
                  color='success.700'
                >
                  {String(value)}
                </Typography>
              ),
            },
          ],
          data: report.improvement_suggestions as unknown as Record<string, unknown>[],
        },
      ];
    }

    if (activeTab === 'bottleneck' && bottleneck) {
      return [
        {
          id: 'bottleneck-resources',
          title: i18n.t('pages.aps_scheduling_page.table.bottleneck_resources'),
          columns: [
            {
              id: 'rank',
              label: '#',
              align: 'center',
              render: (_value, row) => String(Number(row._index) + 1),
            },
            {
              id: 'resource_name',
              label: i18n.t('pages.aps_scheduling_page.col.resource_name'),
              field: 'resource_name',
            },
            {
              id: 'utilization_rate',
              label: i18n.t('pages.aps_scheduling_page.col.utilization_rate'),
              field: 'utilization_rate',
              align: 'center',
              render: (value) => `${Number(value).toFixed(1)}%`,
            },
            {
              id: 'queue_length',
              label: i18n.t('pages.aps_scheduling_page.col.queue_length'),
              field: 'queue_length',
              align: 'center',
            },
          ],
          data: bottleneck.bottleneck_resources.map((r, index) => ({
            ...r,
            _index: index,
          })) as Record<string, unknown>[],
        },
      ];
    }

    return [];
  }, [activeTab, scheduleResult, report, bottleneck]);

  const customToolbar = useMemo(
    () => (
      <Box>
        <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', alignItems: 'center' }}>
          <FormControl
            size='small'
            sx={{ minWidth: '25ch' }}
          >
            <InputLabel>{i18n.t('pages.aps_scheduling_page.strategy.label')}</InputLabel>
            <Select
              value={strategy}
              label={i18n.t('pages.aps_scheduling_page.strategy.label')}
              onChange={(e) => setStrategy(e.target.value as Strategy)}
            >
              <MenuItem value='forward'>{i18n.t(strategyLabelKeys.forward)}</MenuItem>
              <MenuItem value='backward'>{i18n.t(strategyLabelKeys.backward)}</MenuItem>
              <MenuItem value='bidirectional'>{i18n.t(strategyLabelKeys.bidirectional)}</MenuItem>
              <MenuItem value='bottleneck_driven'>
                {i18n.t(strategyLabelKeys.bottleneck_driven)}
              </MenuItem>
            </Select>
          </FormControl>
          <Box sx={{ display: 'flex', gap: 2 }}>
            <Button
              variant='contained'
              startIcon={<Play size={16} />}
              onClick={handleRunSchedule}
              disabled={scheduleMutation.isPending || simulateMutation.isPending}
            >
              {scheduleMutation.isPending
                ? i18n.t('pages.aps_scheduling_page.action.run_schedule_pending')
                : i18n.t('pages.aps_scheduling_page.action.run_schedule')}
            </Button>
            <Button
              variant='outlined'
              startIcon={<Zap size={16} />}
              onClick={handleSimulate}
              disabled={scheduleMutation.isPending || simulateMutation.isPending}
            >
              {simulateMutation.isPending
                ? i18n.t('pages.aps_scheduling_page.action.simulate_pending')
                : i18n.t('pages.aps_scheduling_page.action.simulate')}
            </Button>
          </Box>
        </Box>
        <Alert
          severity='info'
          sx={{ mt: 2, py: 0.5 }}
        >
          {t(strategyDescriptionKeys[strategy])}
        </Alert>
      </Box>
    ),
    [strategy, t, scheduleMutation.isPending, handleRunSchedule, handleSimulate]
  );

  const children = useMemo(() => {
    if (activeTab === 'schedule') {
      const simulateCard = simulateResult ? (
        <Alert
          severity='info'
          icon={<Zap size={18} />}
          sx={{ mb: 3 }}
        >
          <Box
            sx={{
              display: 'flex',
              alignItems: 'flex-start',
              justifyContent: 'space-between',
              gap: 2,
              flexWrap: 'wrap',
            }}
          >
            <Box>
              <Typography variant='subtitle2'>
                {i18n.t('pages.aps_scheduling_page.simulate.title')}：{simulateResult.scenario_name}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {i18n.t('pages.aps_scheduling_page.simulate.dry_run_hint')}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', gap: 3, flexWrap: 'wrap' }}>
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {i18n.t('pages.aps_scheduling_page.simulate.orders')}
                </Typography>
                <Typography variant='body1'>{simulateResult.simulated_schedules.length}</Typography>
              </Box>
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {i18n.t('pages.aps_scheduling_page.simulate.makespan')}
                </Typography>
                <Typography variant='body1'>
                  {simulateResult.total_makespan_hours.toFixed(1)}{' '}
                  {i18n.t('pages.aps_scheduling_page.unit.hours')}
                </Typography>
              </Box>
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {i18n.t('pages.aps_scheduling_page.simulate.on_time_rate')}
                </Typography>
                <Typography variant='body1'>{simulateResult.on_time_rate.toFixed(1)}%</Typography>
              </Box>
            </Box>
          </Box>
          {Object.keys(simulateResult.resource_utilization).length > 0 && (
            <Box sx={{ mt: 1.5, display: 'flex', gap: 1, flexWrap: 'wrap' }}>
              {Object.entries(simulateResult.resource_utilization)
                .sort((a, b) => Number(b[1]) - Number(a[1]))
                .slice(0, 6)
                .map(([name, value]) => (
                  <Chip
                    key={name}
                    size='small'
                    label={`${name} ${Number(value).toFixed(0)}%`}
                  />
                ))}
            </Box>
          )}
        </Alert>
      ) : null;

      if (scheduleMutation.isPending || simulateMutation.isPending) {
        return (
          <>
            {simulateCard}
            <Box sx={{ mb: 3 }}>
              <LinearProgress />
              <Typography
                variant='body2'
                sx={{ mt: 1, textAlign: 'center' }}
              >
                {scheduleMutation.isPending
                  ? i18n.t('pages.aps_scheduling_page.status.scheduling')
                  : i18n.t('pages.aps_scheduling_page.status.simulating')}
              </Typography>
            </Box>
          </>
        );
      }

      if (scheduleResult && scheduleResult.warnings.length > 0) {
        return (
          <>
            {simulateCard}
            <Alert
              severity='warning'
              sx={{ mb: 3 }}
            >
              {scheduleResult.warnings.map((w, i) => (
                <div key={i}>{w}</div>
              ))}
            </Alert>
          </>
        );
      }

      if (!scheduleResult) {
        return (
          <>
            {simulateCard}
            <Box
              sx={{
                textAlign: 'center',
                py: 8,
                bgcolor: 'background.paper',
                borderRadius: 4,
              }}
            >
              <Brain
                size={64}
                color={theme.palette.grey[300]}
                className={styles.il1}
              />
              <Typography
                variant='h6'
                color='text.secondary'
              >
                {t('pages.aps_scheduling_page.empty.schedule_title')}
              </Typography>
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mt: 1 }}
              >
                {t('pages.aps_scheduling_page.empty.schedule_description')}
              </Typography>
            </Box>
          </>
        );
      }

      return simulateCard;
    }

    if (activeTab === 'optimization') {
      if (!report && !reportLoading) {
        return (
          <Alert severity='info'>{i18n.t('pages.aps_scheduling_page.empty.optimization')}</Alert>
        );
      }
      return null;
    }

    if (activeTab === 'bottleneck') {
      if (!bottleneck && !bottleneckLoading) {
        return (
          <Alert severity='info'>{i18n.t('pages.aps_scheduling_page.empty.bottleneck')}</Alert>
        );
      }
      if (bottleneck && bottleneck.capacity_vs_demand.capacity_gap_hours > 0) {
        return (
          <Alert severity='error'>
            {i18n.t('pages.aps_scheduling_page.capacity.gap')}:{' '}
            {bottleneck.capacity_vs_demand.capacity_gap_hours.toFixed(1)}{' '}
            {i18n.t('pages.aps_scheduling_page.unit.hours')}
          </Alert>
        );
      }
      return null;
    }

    return null;
  }, [
    activeTab,
    scheduleMutation.isPending,
    simulateMutation.isPending,
    scheduleResult,
    simulateResult,
    report,
    reportLoading,
    bottleneck,
    bottleneckLoading,
    theme.palette.grey,
    t,
  ]);

  return (
    <>
      <StatsPageTemplate
        title={i18n.t('pages.aps_scheduling_page.title')}
        subtitle={i18n.t('pages.aps_scheduling_page.subtitle')}
        tabs={tabItems}
        tabValue={activeTab}
        onTabChange={(value) => setActiveTab(value as TabValue)}
        statCards={statCards}
        statColumns={4}
        charts={charts}
        tables={tables}
        loading={loading}
        customToolbar={customToolbar}
        showSearch={false}
        showTimeRange={false}
        showExport={false}
        showRefresh={false}
      >
        {children}
      </StatsPageTemplate>

      <Dialog
        open={!!selectedItem}
        onClose={() => setSelectedItem(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('pages.aps_scheduling_page.detail.title')}</DialogTitle>
        <DialogContent>
          {selectedItem && (
            <Box sx={{ pt: 1 }}>
              <Grid
                container
                spacing={2}
              >
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.order_no')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.order_no}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.product')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.product_name}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.quantity')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.quantity}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.priority')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.priority || '-'}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.work_station')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.work_station_name}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.equipment')}
                  </Typography>
                  <Typography variant='body1'>{selectedItem.equipment_name || '-'}</Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.planned_start')}
                  </Typography>
                  <Typography variant='body1'>
                    {new Date(selectedItem.planned_start).toLocaleString('zh-CN')}
                  </Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.planned_end')}
                  </Typography>
                  <Typography variant='body1'>
                    {new Date(selectedItem.planned_end).toLocaleString('zh-CN')}
                  </Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.processing_time')}
                  </Typography>
                  <Typography variant='body1'>
                    {selectedItem.processing_time_hours.toFixed(2)}{' '}
                    {i18n.t('pages.aps_scheduling_page.unit.hours')}
                  </Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.setup_time')}
                  </Typography>
                  <Typography variant='body1'>
                    {selectedItem.setup_time_hours.toFixed(2)}{' '}
                    {i18n.t('pages.aps_scheduling_page.unit.hours')}
                  </Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.material')}
                  </Typography>
                  <Typography variant='body1'>
                    {selectedItem.material_ready ? (
                      <Chip
                        size='small'
                        label={i18n.t('pages.aps_scheduling_page.material.ready')}
                        color='success'
                      />
                    ) : (
                      <Chip
                        size='small'
                        label={i18n.t('pages.aps_scheduling_page.material.not_ready')}
                        color='error'
                      />
                    )}
                  </Typography>
                </Grid>
                <Grid size={{ xs: 6 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.aps_scheduling_page.detail.feasibility')}
                  </Typography>
                  <Typography variant='body1'>
                    {selectedItem.feasibility_score.toFixed(0)} / 100
                  </Typography>
                </Grid>
              </Grid>
            </Box>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setSelectedItem(null)}>
            {i18n.t('pages.aps_scheduling_page.action.close')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ApsSchedulingPage;
