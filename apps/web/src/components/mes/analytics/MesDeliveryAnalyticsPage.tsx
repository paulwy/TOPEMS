import { useMemo } from 'react';
import i18n from '@/i18n';
import {
  StatsPageTemplate,
  type StatCard,
  type ChartConfig,
} from '@/components/templates/StatsPageTemplate';
import { useAnalyticsData } from '@/hooks/useAnalyticsData';
import { mesAnalyticsApi } from '@/api/mes/analytics';

interface DeliveryTrendItem {
  date?: string;
  on_time_rate?: number;
}

interface DeliveryAnalyticsResponse {
  total_orders?: number;
  delayed_orders?: number;
  on_time_rate?: number;
  trend?: DeliveryTrendItem[];
}

export default function MesDeliveryAnalyticsPage() {
  const { data: analyticsData, loading } = useAnalyticsData<DeliveryAnalyticsResponse>({
    fetcher: () => mesAnalyticsApi.getDeliveryAnalytics({ days: 30 }),
    deps: [],
  });

  const statCards: StatCard[] = useMemo(() => {
    const onTimeRate = Number(analyticsData?.on_time_rate ?? 0);
    const totalOrders = Number(analyticsData?.total_orders ?? 0);
    const delayedOrders = Number(analyticsData?.delayed_orders ?? 0);

    return [
      {
        id: 'on-time-rate',
        title: i18n.t('mes.mes_delivery_analytics_page.k13'),
        value: onTimeRate.toFixed(1),
        suffix: '%',
        color: 'success',
      },
      {
        id: 'total-orders',
        title: i18n.t('mes.mes_delivery_analytics_page.k24'),
        value: totalOrders,
        color: 'info',
      },
      {
        id: 'delayed-orders',
        title: i18n.t('mes.mes_delivery_analytics_page.k25'),
        value: delayedOrders,
        color: 'warning',
      },
    ];
  }, [analyticsData]);

  const charts: ChartConfig[] = useMemo(() => {
    const trend = Array.isArray(analyticsData?.trend) ? analyticsData.trend : [];
    if (trend.length === 0) {
      return [];
    }

    return [
      {
        id: 'delivery-on-time-trend',
        title: i18n.t('mes.mes_delivery_analytics_page.k13'),
        type: 'area',
        dataKey: 'value',
        nameKey: 'name',
        data: trend.map((item) => ({
          name: item.date ?? '',
          value: Number(item.on_time_rate ?? 0),
        })),
      },
    ];
  }, [analyticsData]);

  return (
    <StatsPageTemplate
      title={i18n.t('mes.mes_delivery_analytics_page.k10')}
      statCards={statCards}
      statColumns={3}
      charts={charts}
      chartColumns={{ xs: 1, md: 2 }}
      loading={loading}
      showSearch={false}
      showTimeRange={false}
      showExport={false}
      showRefresh={false}
    />
  );
}
