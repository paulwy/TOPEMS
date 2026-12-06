/**
 * SCM 供应链概览（采购总览）
 *
 * 数据来源：
 *  - GET /api/scm/dashboard/supply-summary：库存结构（按分类/仓库）、供应商覆盖、
 *    送货预约风险、评估进度（T53 新增）
 *  - GET /api/scm/dashboard/overview：采购订单状态分布与近 30 天采购量
 *  - GET /api/scm/mrp/plans：MRP 计划数
 *  - GET /api/scm/purchase-orders：最近采购订单
 *
 * 原先「库存总值」取自 /dashboard/overview 的 inventory.total_value，后端把 NUMERIC
 * 直接按 f64 解码失败并吞成 0，页面长期显示 0；后端已补 ::float8，前端改用新端点
 * 的库存结构数据，并补上按分类/按仓库的真实分布图。
 */
import React, { useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { useNavigate } from 'react-router-dom';
import { Users, ShoppingCart, Clock, Calculator, Package, Truck, HeartPulse } from 'lucide-react';
import { DashboardTemplate } from '@/components/templates';
import type { StatCard, ChartCard, QuickAction, RecentItem } from '@/components/templates';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { formatMoney, formatNumber } from '@/utils/format';
import { useTheme } from '@mui/material';
import {
  dashboardSummaryApi,
  mrpPlanApi,
  purchaseOrderApi,
  supplyChainDashboardApi,
} from '@/api/scm';
import type { PurchaseOrder } from '@/api/scm/types';
import { poHealthOverviewApi } from '@/api/scm/poHealthOverview';

interface ScmOverview {
  period?: { start_date?: string; end_date?: string };
  purchase?: {
    total_orders?: number;
    pending_orders?: number;
    approved_orders?: number;
    rejected_orders?: number;
    completed_orders?: number;
    total_amount?: number;
  };
  suppliers?: { active_count?: number };
  inventory?: { total_skus?: number; total_value?: number; low_stock_count?: number };
}

const ScmOverviewPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation('scm');
  const navigate = useNavigate();

  const summaryQuery = useQuery({
    queryKey: [...QUERY_KEYS.AD_HOC.SCM_DASHBOARD_BASE, 'supply-summary'],
    queryFn: async () => {
      const res = await dashboardSummaryApi.supplySummary();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60 * 1000,
  });

  const overviewQuery = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.SCM_DASHBOARD_BASE,
    queryFn: async () => {
      const res = await supplyChainDashboardApi.overview();
      return res.success && res.data ? (res.data as unknown as ScmOverview) : null;
    },
    staleTime: 60 * 1000,
  });

  const mrpQuery = useQuery({
    queryKey: [...QUERY_KEYS.AD_HOC.SCM_DASHBOARD_BASE, 'mrp'],
    queryFn: async () => {
      const res = await mrpPlanApi.list({ page: 1, pageSize: 1 });
      return res.success && res.data ? Number(res.data.total ?? 0) : 0;
    },
    staleTime: 60 * 1000,
  });

  const healthQuery = useQuery({
    queryKey: [...QUERY_KEYS.AD_HOC.SCM_DASHBOARD_BASE, 'po-health-overview'],
    queryFn: async () => {
      const res = await poHealthOverviewApi.get();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60 * 1000,
  });

  const recentQuery = useQuery({
    queryKey: [...QUERY_KEYS.AD_HOC.SCM_DASHBOARD_BASE, 'recent-po'],
    queryFn: async () => {
      const res = await purchaseOrderApi.list({ page: 1, pageSize: 5 });
      return res.success && res.data ? (res.data.items ?? []) : [];
    },
    staleTime: 60 * 1000,
  });

  const loading =
    summaryQuery.isLoading ||
    overviewQuery.isLoading ||
    mrpQuery.isLoading ||
    recentQuery.isLoading;
  const summary = summaryQuery.data;
  const inventory = summary?.inventory;
  const suppliers = summary?.suppliers;
  const delivery = summary?.delivery;
  const overview = overviewQuery.data;
  const purchase = overview?.purchase;

  const stats: StatCard[] = useMemo(
    () => [
      {
        id: 'supplier-active',
        title: i18n.t('scm.scm_overview_page.active_suppliers'),
        value: String(suppliers?.active ?? overview?.suppliers?.active_count ?? 0),
        subtitle:
          suppliers?.with_material_relations != null
            ? `${i18n.t('scm.scm_overview_page.supplier_with_relation')} ${suppliers.with_material_relations}`
            : undefined,
        icon: <Users size={24} />,
        color: 'primary',
        onClick: () => navigate(SCM_PATHS.suppliers),
      },
      {
        id: 'purchase-orders',
        title: i18n.t('scm.scm_overview_page.k2'),
        value: String(purchase?.total_orders ?? 0),
        icon: <ShoppingCart size={24} />,
        color: 'info',
        onClick: () => navigate(SCM_PATHS.purchaseOrders),
      },
      {
        id: 'pending-approval',
        title: i18n.t('scm.scm_overview_page.k4'),
        value: String(purchase?.pending_orders ?? 0),
        icon: <Clock size={24} />,
        color: 'warning',
        onClick: () => navigate(SCM_PATHS.purchaseOrders),
      },
      {
        id: 'mrp-plans',
        title: i18n.t('scm.mrp_plan_page.m3'),
        value: String(mrpQuery.data ?? 0),
        icon: <Calculator size={24} />,
        color: 'success',
        onClick: () => navigate(SCM_PATHS.mrpPlan),
      },
      {
        id: 'inventory-value',
        title: i18n.t('scm.scm_overview_page.inventory_value'),
        value: formatNumber(inventory?.total_value, 2),
        subtitle:
          inventory != null
            ? `${inventory.total_skus} SKU · ${i18n.t('scm.scm_overview_page.low_stock')} ${inventory.low_stock_count}`
            : undefined,
        icon: <Package size={24} />,
        color: 'primary',
        onClick: () => navigate(SCM_PATHS.inventoryTurnover),
      },
      {
        id: 'po-health',
        title: i18n.t('scm.po_health_overview.k1'),
        value: String(healthQuery.data?.score ?? 0),
        subtitle:
          healthQuery.data != null
            ? `${healthQuery.data.gradeLabel} · ${i18n.t('scm.po_health_overview.k14', {
                n:
                  (healthQuery.data.actionsOverdue ?? 0) +
                  (healthQuery.data.noticesPending ?? 0) +
                  (healthQuery.data.receiptsOverdue ?? 0),
              })}`
            : undefined,
        icon: <HeartPulse size={24} />,
        color:
          healthQuery.data?.grade === 'alert'
            ? 'error'
            : healthQuery.data?.grade === 'watch'
              ? 'warning'
              : 'success',
        onClick: () => navigate(SCM_PATHS.purchaseOrders),
      },
      {
        id: 'delivery-overdue',
        title: i18n.t('scm.scm_overview_page.delivery_overdue'),
        value: String(delivery?.overdue ?? 0),
        subtitle:
          delivery != null
            ? `${i18n.t('scm.scm_overview_page.delivery_pending')} ${delivery.pending_approval} · ${i18n.t('scm.scm_overview_page.delivery_due_7d')} ${delivery.due_next_7_days}`
            : undefined,
        icon: <Truck size={24} />,
        color: 'error',
        onClick: () => navigate(SCM_PATHS.deliveryAppointment),
      },
    ],
    [
      summary,
      overview,
      purchase,
      inventory,
      suppliers,
      delivery,
      mrpQuery.data,
      healthQuery.data,
      navigate,
    ]
  );

  const categoryData = useMemo(
    () =>
      (inventory?.by_category ?? []).map((b) => ({
        label: b.key,
        value: Number(b.value.toFixed(2)),
      })),
    [inventory]
  );

  const warehouseData = useMemo(
    () =>
      (inventory?.by_warehouse ?? []).map((b) => ({
        label: b.key,
        value: Number(b.value.toFixed(2)),
      })),
    [inventory]
  );

  const statusData = useMemo(
    () => [
      {
        label: i18n.t('scm.scm_overview_page.status_pending'),
        value: purchase?.pending_orders ?? 0,
      },
      {
        label: i18n.t('scm.scm_overview_page.status_approved'),
        value: purchase?.approved_orders ?? 0,
      },
      {
        label: i18n.t('scm.scm_overview_page.status_rejected'),
        value: purchase?.rejected_orders ?? 0,
      },
      {
        label: i18n.t('scm.scm_overview_page.status_completed'),
        value: purchase?.completed_orders ?? 0,
      },
    ],
    [purchase]
  );

  const charts: ChartCard[] = useMemo(
    () => [
      {
        id: 'inventory-by-category',
        title: i18n.t('scm.scm_overview_page.inventory_by_category'),
        subtitle: i18n.t('scm.scm_overview_page.inventory_by_category_hint'),
        type: 'bar',
        data: categoryData,
      },
      {
        id: 'inventory-by-warehouse',
        title: i18n.t('scm.scm_overview_page.inventory_by_warehouse'),
        subtitle: i18n.t('scm.scm_overview_page.inventory_by_warehouse_hint'),
        type: 'pie',
        data: warehouseData,
      },
      {
        id: 'po-status',
        title: i18n.t('scm.scm_overview_page.k39'),
        type: 'bar',
        data: statusData,
      },
    ],
    [categoryData, warehouseData, statusData]
  );

  const quickActions: QuickAction[] = useMemo(
    () => [
      {
        id: 'supplier-manage',
        label: i18n.t('scm.scm_overview_page.k21'),
        icon: <Users size={20} />,
        onClick: () => navigate(SCM_PATHS.suppliers),
        color: theme.palette.primary.dark,
      },
      {
        id: 'purchase-order',
        label: i18n.t('scm.scm_overview_page.k22'),
        icon: <ShoppingCart size={20} />,
        onClick: () => navigate(SCM_PATHS.purchaseOrders),
        color: theme.palette.secondary[700],
      },
      {
        id: 'mrp-plan',
        label: i18n.t('scm.mrp_plan_page.m3'),
        icon: <Calculator size={20} />,
        onClick: () => navigate(SCM_PATHS.mrpPlan),
        color: theme.palette.success[700],
      },
      {
        id: 'inventory-turnover',
        label: i18n.t('scm.scm_overview_page.k41'),
        icon: <Package size={20} />,
        onClick: () => navigate(SCM_PATHS.inventoryTurnover),
        color: theme.palette.info[700],
      },
      {
        id: 'delivery-appointment',
        label: i18n.t('scm.scm_overview_page.k24'),
        icon: <Truck size={20} />,
        onClick: () => navigate(SCM_PATHS.deliveryAppointment),
        color: theme.palette.teal[700],
      },
    ],
    [navigate, theme]
  );

  const recentItems: RecentItem[] = useMemo(() => {
    const rows: PurchaseOrder[] = recentQuery.data ?? [];
    return rows.map((po) => ({
      id: po.id,
      title: po.order_number,
      description: po.total_amount != null ? formatMoney(po.total_amount) : '',
      time: po.order_date ? String(po.order_date).slice(0, 10) : '',
      icon: <ShoppingCart size={18} />,
      status:
        po.status === 'completed'
          ? ('success' as const)
          : po.status === 'pending'
            ? ('warning' as const)
            : po.status === 'rejected'
              ? ('error' as const)
              : ('info' as const),
      onClick: () => navigate(SCM_PATHS.purchaseOrders),
    }));
  }, [recentQuery.data, navigate]);

  return (
    <DashboardTemplate
      title={t('scm.scm_overview_page.k34')}
      breadcrumbs={[
        { label: t('scm.scm_overview_page.k36'), href: '/dashboard' },
        { label: t('scm.scm_overview_page.k35') },
      ]}
      stats={stats}
      charts={charts}
      recentItems={recentItems}
      recentTitle={t('scm.scm_overview_page.k37')}
      quickActions={quickActions}
      quickActionsTitle={t('scm.scm_overview_page.k38')}
      loading={loading}
    />
  );
};

export default ScmOverviewPage;
