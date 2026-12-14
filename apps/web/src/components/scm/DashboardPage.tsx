import React, { useMemo } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  Users,
  ArrowRight,
  ShoppingCart,
  RefreshCw,
  Truck,
  ClipboardCheck,
  TrendingUp,
  DollarSign,
  AlertTriangle,
  Warehouse,
  Inbox,
} from 'lucide-react';
import {
  DashboardTemplate,
  type StatCard,
  type ChartCard,
  type QuickAction,
} from '@/components/templates';
import { PageContainer } from '@/components/common';
import { scmApi, scmAnalyticsApi, supplyChainDashboardApi } from '@/api/scm';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import { formatNumber, formatMoney } from '@/utils/format';
import type {
  SupplyChainRealTimeStatus,
  MrpPlan,
  IncomingInspection,
  InventoryTurnoverStat,
  PriceComparison,
} from '@/api/scm';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { LazyChart } from '@/components/charts';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

export const DashboardPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const checkPermission = useOptionalPermission();
  const canWrite = checkPermission('scm:dashboard:write');

  const replenishmentSnapshotMutation = useMutation({
    mutationFn: () => supplyChainDashboardApi.generateReplenishmentSnapshots(),
    onSuccess: (res) => {
      addNotification({
        type: 'success',
        message: i18n.t('scm.dashboard_page.k45', { count: res.data?.generated ?? 0 }),
      });
      void queryClient.invalidateQueries({ queryKey: [QUERY_KEYS.SCM.OVERVIEW] });
    },
    onError: (error) => {
      addNotification({
        type: 'error',
        message: `${i18n.t('scm.dashboard_page.k46')}: ${extractErrorMessage(error)}`,
      });
    },
  });

  const { data: trendData } = useQuery({
    queryKey: [QUERY_KEYS.SCM.OVERVIEW, 'trend'],
    queryFn: () => scmAnalyticsApi.getPurchaseTrend(),
    staleTime: 60_000,
  });

  const { data: statusData } = useQuery({
    queryKey: [QUERY_KEYS.SCM.OVERVIEW, 'status'],
    queryFn: () => scmAnalyticsApi.getPurchaseStatus(),
    staleTime: 60_000,
  });

  const { data: rankingData } = useQuery({
    queryKey: [QUERY_KEYS.SCM.OVERVIEW, 'ranking'],
    queryFn: () => scmAnalyticsApi.getSupplierRanking(),
    staleTime: 60_000,
  });

  // T54：原来把 total_amount 除以 1 万再取整，小额订单一律变 0（演示数据 ¥3 → 0），
  // 图上只剩空坐标轴。改为按元展示，并按金额降序取前 6 家，和卡片「本月采购额」同单位。
  const barData = useMemo(
    () =>
      [...(rankingData?.data ?? [])]
        .sort((a, b) => b.total_amount - a.total_amount)
        .slice(0, 6)
        .map((item) => ({
          name: item.supplier_name,
          value: Math.round(item.total_amount),
        })),
    [rankingData]
  );
  const pieData = useMemo(
    () =>
      statusData?.data?.map((item) => ({
        name: item.status,
        value: Math.round(item.percentage),
      })) ?? [],
    [statusData]
  );
  const lineData = useMemo(
    () =>
      trendData?.data?.map((item) => ({
        name: item.date.slice(5),
        value: item.count,
      })) ?? [],
    [trendData]
  );

  // T54：概览 KPI 走 /dashboard/kpi-summary（真实口径）。
  // 原代码读 /dashboard/overview 上的 inventory_turnover_rate / quality_pass_rate /
  // on_time_delivery_rate / order_completion_rate / total_amount_month 等扁平字段，
  // 但后端从未返回过这些字段（真实响应是 period/purchase/suppliers/inventory/... 嵌套），
  // 于是周转率、合格率、交付率、完成率、本月采购额一律显示 0。
  const { data: kpi, isPending: kpiLoading } = useQuery({
    queryKey: [...QUERY_KEYS.SCM.OVERVIEW, 'kpi'],
    queryFn: async () => {
      const response = await scmApi.supplyChainDashboard.kpiSummary();
      return response.success && response.data ? response.data : null;
    },
    staleTime: 60 * 1000,
  });

  const { data: realtime } = useQuery({
    queryKey: QUERY_KEYS.SCM.REAL_TIME_STATUS,
    queryFn: async () => {
      const response = await scmApi.supplyChainDashboard.realTimeStatus();
      if (response.success && response.data) {
        return response.data as SupplyChainRealTimeStatus;
      }
      return null;
    },
    staleTime: 60 * 1000,
    refetchInterval: 5 * 60 * 1000,
  });

  const { isPending: mrpLoading } = useQuery({
    queryKey: QUERY_KEYS.SCM.MRP_PLANS,
    queryFn: async () => {
      const response = await scmApi.mrpPlans.list({ page: 1, pageSize: 5 });
      if (response.success && response.data) {
        return (response.data as unknown as { suggestions?: MrpPlan[] }).suggestions ?? [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const { isPending: inspectionLoading } = useQuery({
    queryKey: QUERY_KEYS.SCM.INCOMING_INSPECTIONS,
    queryFn: async () => {
      const response = await scmApi.incomingInspections.list({ page: 1, pageSize: 5 });
      // 后端 /incoming-inspections list 返回 { inspections, total, page, page_size }
      // （非共享 PaginatedResponse 的 items），此处对齐实际契约。
      if (response.success && response.data) {
        return (
          (response.data as unknown as { inspections?: IncomingInspection[] }).inspections ?? []
        );
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const { isPending: inventoryLoading } = useQuery({
    queryKey: QUERY_KEYS.SCM.INVENTORY_TURNOVER,
    queryFn: async () => {
      const response = await scmApi.inventoryTurnover.list({ page: 1, pageSize: 5 });
      if (response.success && response.data) {
        return response.data.items as InventoryTurnoverStat[];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const { isPending: priceLoading } = useQuery({
    queryKey: QUERY_KEYS.SCM.PRICE_COMPARISONS,
    queryFn: async () => {
      const response = await scmApi.priceComparisons.list({ page: 1, pageSize: 5 });
      if (response.success && response.data) {
        return (response.data as unknown as { comparisons?: PriceComparison[] }).comparisons ?? [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const loading = kpiLoading || mrpLoading || inspectionLoading || inventoryLoading || priceLoading;

  const stats: StatCard[] = useMemo(
    () => [
      {
        id: 'suppliers',
        title: i18n.t('scm.dashboard_page.k10'),
        value: String(kpi?.supplier.active ?? 0),
        subtitle: `${i18n.t('scm.dashboard_page.supplier_total')} ${kpi?.supplier.total ?? 0}`,
        icon: <Users size={24} />,
        color: 'primary',
      },
      {
        id: 'orders',
        title: i18n.t('scm.dashboard_page.k12'),
        value: String(kpi?.purchase.total_orders ?? 0),
        subtitle: `${i18n.t('scm.dashboard_page.month_orders')} ${kpi?.purchase.month_orders ?? 0}`,
        icon: <ShoppingCart size={24} />,
        color: 'success',
      },
      {
        id: 'pendingOrders',
        title: i18n.t('scm.dashboard_page.pending_orders'),
        value: String(kpi?.purchase.pending_orders ?? 0),
        icon: <ClipboardCheck size={24} />,
        color: 'warning',
      },
      {
        id: 'pendingInbound',
        title: i18n.t('scm.dashboard_page.k31'),
        value: realtime?.pending_inbound_orders?.toString() ?? '0',
        icon: <Inbox size={24} />,
        color: 'info',
      },
      {
        id: 'pendingOutbound',
        title: i18n.t('scm.dashboard_page.k33'),
        value: realtime?.pending_outbound_orders?.toString() ?? '0',
        icon: <Warehouse size={24} />,
        color: 'info',
      },
      {
        id: 'lowStock',
        title: i18n.t('scm.dashboard_page.k35'),
        value: String(kpi?.inventory.low_stock ?? 0),
        subtitle: `${i18n.t('scm.dashboard_page.zero_stock')} ${kpi?.inventory.zero_stock ?? 0}`,
        icon: <AlertTriangle size={24} />,
        color: 'error',
      },
      {
        id: 'turnover',
        title: i18n.t('scm.dashboard_page.k14'),
        value: formatNumber(kpi?.inventory.turnover_rate, 2),
        subtitle: `${i18n.t('scm.dashboard_page.turnover_basis')} ${formatMoney(kpi?.inventory.outbound_value_90d)}`,
        icon: <RefreshCw size={24} />,
        color: 'info',
      },
      {
        id: 'turnoverDays',
        title: i18n.t('scm.dashboard_page.k37'),
        value: kpi?.inventory.turnover_days
          ? `${kpi.inventory.turnover_days.toFixed(0)} ${i18n.t('scm.dashboard_page.k39')}`
          : '—',
        icon: <RefreshCw size={24} />,
        color: 'info',
      },
      {
        id: 'quality',
        title: i18n.t('scm.dashboard_page.k16'),
        value: `${formatNumber(kpi?.quality.pass_rate, 0)}%`,
        subtitle: `${i18n.t('scm.dashboard_page.inspected')} ${kpi?.quality.passed ?? 0}/${
          kpi?.quality.inspected ?? 0
        } · ${i18n.t('scm.dashboard_page.pending')} ${kpi?.quality.pending ?? 0}`,
        icon: <ClipboardCheck size={24} />,
        color: 'warning',
      },
      {
        id: 'delivery',
        title: i18n.t('scm.dashboard_page.k18'),
        value: `${formatNumber(kpi?.delivery.on_time_rate, 0)}%`,
        subtitle: `${i18n.t('scm.dashboard_page.delivered')} ${kpi?.delivery.delivered ?? 0}/${
          kpi?.delivery.total ?? 0
        }`,
        icon: <Truck size={24} />,
        color: 'success',
      },
      {
        id: 'completion',
        title: t('scm.dashboard_page.k20'),
        value: `${formatNumber(kpi?.purchase.completion_rate, 0)}%`,
        subtitle: `${i18n.t('scm.dashboard_page.k43')} ${kpi?.purchase.completed_orders ?? 0}`,
        icon: <TrendingUp size={24} />,
        color: 'primary',
      },
      {
        id: 'monthAmount',
        title: t('scm.dashboard_page.k24'),
        value: formatMoney(kpi?.purchase.month_amount),
        icon: <DollarSign size={24} />,
        color: 'info',
      },
    ],
    [kpi, realtime, t]
  );

  const charts: ChartCard[] = useMemo(
    () => [
      {
        id: 'purchase-volume',
        title: i18n.t('scm.dashboard_page.k26'),
        chart: (
          <LazyChart
            type='bar'
            data={barData}
            xKey='name'
            yKey='value'
          />
        ),
        height: 300,
        type: 'bar',
      },
      {
        id: 'weekly-trend',
        title: i18n.t('scm.dashboard_page.k27'),
        chart: (
          <LazyChart
            type='line'
            data={lineData}
            xKey='name'
            yKey='value'
          />
        ),
        height: 300,
        type: 'line',
      },
      {
        id: 'purchase-type',
        title: i18n.t('scm.dashboard_page.k28'),
        chart: (
          <LazyChart
            type='pie'
            data={pieData}
          />
        ),
        height: 300,
        type: 'pie',
      },
    ],
    [barData, lineData, pieData]
  );

  const quickActions: QuickAction[] = useMemo(
    () => [
      ...(canWrite
        ? [
            {
              id: 'replenishment-snapshot',
              label: i18n.t('scm.dashboard_page.k44'),
              icon: <RefreshCw size={18} />,
              onClick: () => replenishmentSnapshotMutation.mutate(),
            },
          ]
        : []),
      {
        id: 'new-supplier',
        label: i18n.t('scm.dashboard_page.k29'),
        icon: <ArrowRight size={18} />,
        onClick: () => navigate(SCM_PATHS.suppliers),
      },
    ],
    [navigate, canWrite, replenishmentSnapshotMutation]
  );

  return (
    <PageContainer
      padding={false}
      maxWidth={false}
    >
      <DashboardTemplate
        autoTitle={false}
        title=''
        stats={stats}
        charts={charts}
        quickActions={quickActions}
        quickActionsTitle={t('scm.dashboard_page.k30')}
        loading={loading}
      />
    </PageContainer>
  );
};

export default DashboardPage;
