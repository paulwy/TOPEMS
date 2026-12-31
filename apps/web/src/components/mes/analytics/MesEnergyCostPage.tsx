import { useMemo } from 'react';
import i18n from '@/i18n';
import { designTokens } from '@topems/tokens';
import {
  StatsPageTemplate,
  type StatCard,
  type ChartConfig,
} from '@/components/templates/StatsPageTemplate';
import { useAnalyticsData } from '@/hooks/useAnalyticsData';
import { mesAnalyticsApi } from '@/api/mes/analytics';
import { parseMoney, type Money } from '@/utils/money';

// 金额字段是后端 Decimal 出的 JSON 字符串，全部走 parseMoney() 转数；占比仍是 number。
interface EnergyMixItem {
  energy_type?: string;
  percentage?: number;
  cost?: Money;
}

interface PerUnitTrendItem {
  date?: string;
  kwh_per_unit?: Money;
}

interface WorkshopTopItem {
  workshop?: string;
  cost?: Money;
}

interface EnergyCostResponse {
  total_cost?: Money;
  per_unit_trend?: PerUnitTrendItem[];
  energy_mix?: EnergyMixItem[];
  workshop_top_n?: WorkshopTopItem[];
}

const ENERGY_COLORS = [
  designTokens.colors.secondary.dark,
  designTokens.colors.warning.main,
  designTokens.colors.success.dark,
  designTokens.colors.primary.main,
];

export default function MesEnergyCostPage() {
  const { data: analyticsData, loading } = useAnalyticsData<EnergyCostResponse>({
    fetcher: () => mesAnalyticsApi.getEnergyCost({ days: 30 }),
    deps: [],
  });

  const energyMix = useMemo(
    () =>
      (analyticsData?.energy_mix ?? []).map((item) => ({
        type: item.energy_type ?? '',
        percentage: Number(item.percentage ?? 0),
        cost: parseMoney(item.cost),
      })),
    [analyticsData]
  );

  const perUnitTrend = useMemo(
    () =>
      (analyticsData?.per_unit_trend ?? []).map((item) => ({
        date: item.date ?? '',
        value: parseMoney(item.kwh_per_unit),
      })),
    [analyticsData]
  );

  const workshopTopN = useMemo(
    () =>
      (analyticsData?.workshop_top_n ?? []).map((item) => ({
        workshop: item.workshop ?? '',
        cost: parseMoney(item.cost),
      })),
    [analyticsData]
  );

  const totalCost = useMemo(() => {
    const raw = parseMoney(analyticsData?.total_cost);
    return Object.is(raw, -0) ? 0 : raw;
  }, [analyticsData]);

  const statCards: StatCard[] = useMemo(() => {
    const cards: StatCard[] = [
      {
        id: 'total-energy-cost',
        title: i18n.t('mes.mes_energy_cost_page.k25'),
        value: `¥${totalCost.toFixed(2)}`,
        color: 'primary',
      },
    ];

    const mixTotal = energyMix.reduce((sum, item) => sum + item.cost, 0);
    energyMix.forEach((item, index) => {
      const percentage = item.percentage || (mixTotal > 0 ? (item.cost / mixTotal) * 100 : 0);
      cards.push({
        id: `energy-mix-${item.type || index}`,
        title: item.type,
        value: `¥${(item.cost / 1000).toFixed(1)}`,
        suffix: 'k',
        color: ENERGY_COLORS[index % ENERGY_COLORS.length] as StatCard['color'],
        description: `${percentage.toFixed(1)}% ${i18n.t(
          'pages.mes_energy_cost_page.epercentage_0'
        )}`,
      });
    });

    return cards;
  }, [energyMix, totalCost]);

  const charts: ChartConfig[] = useMemo(() => {
    const result: ChartConfig[] = [];

    if (perUnitTrend.length > 0) {
      result.push({
        id: 'per-unit-trend',
        title: i18n.t('mes.mes_energy_cost_page.30_16'),
        type: 'line',
        dataKey: 'value',
        nameKey: 'name',
        data: perUnitTrend.map((item) => ({ name: item.date, value: item.value })),
      });
    }

    if (energyMix.length > 0) {
      result.push({
        id: 'energy-mix',
        title: i18n.t('pages.mes_energy_cost_page.epercentage_0'),
        type: 'donut',
        dataKey: 'value',
        nameKey: 'name',
        data: energyMix.map((item) => ({ name: item.type, value: item.cost })),
        colors: ENERGY_COLORS,
      });
    }

    if (workshopTopN.length > 0) {
      result.push({
        id: 'workshop-top-n',
        title: i18n.t('mes.mes_energy_cost_page.topn_23'),
        type: 'bar',
        dataKey: 'value',
        nameKey: 'name',
        data: workshopTopN.map((item) => ({ name: item.workshop, value: item.cost })),
      });
    }

    return result;
  }, [energyMix, perUnitTrend, workshopTopN]);

  return (
    <StatsPageTemplate
      title={i18n.t('mes.mes_energy_cost_page.k10')}
      statCards={statCards}
      statColumns={4}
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
