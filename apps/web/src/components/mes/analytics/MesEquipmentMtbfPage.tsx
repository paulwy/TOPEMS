import { useMemo } from 'react';
import i18n from '@/i18n';
import {
  StatsPageTemplate,
  type StatCard,
  type ChartConfig,
  type DataTable,
} from '@/components/templates/StatsPageTemplate';
import { useAnalyticsData } from '@/hooks/useAnalyticsData';
import { mesAnalyticsApi } from '@/api/mes/analytics';

interface EquipmentTypeMtbf {
  equipment_type?: string;
  mtbf_hours?: number;
  mttr_hours?: number;
}

interface FaultReason {
  reason?: string;
  frequency?: number;
}

interface MtbfScatterPoint {
  label?: string;
  oee?: number;
}

interface EquipmentMtbfResponse {
  avg_mtbf?: number;
  by_equipment_type?: EquipmentTypeMtbf[];
  fault_reasons?: FaultReason[];
  scatter?: MtbfScatterPoint[];
}

export default function MesEquipmentMtbfPage() {
  const { data: analyticsData, loading } = useAnalyticsData<EquipmentMtbfResponse>({
    fetcher: () => mesAnalyticsApi.getEquipmentMtbf({ days: 90 }),
    deps: [],
  });

  const byEquipmentType = useMemo(
    () =>
      (analyticsData?.by_equipment_type ?? []).map((item) => ({
        type: item.equipment_type ?? '',
        mtbf_hours: Number(item.mtbf_hours ?? 0),
        mttr_hours: Number(item.mttr_hours ?? 0),
      })),
    [analyticsData]
  );

  const faultReasons = useMemo(() => analyticsData?.fault_reasons ?? [], [analyticsData]);
  const scatter = useMemo(
    () =>
      (analyticsData?.scatter ?? []).map((item) => ({
        label: item.label ?? '',
        oee: Number(item.oee ?? 0),
      })),
    [analyticsData]
  );

  const statCards: StatCard[] = useMemo(() => {
    const avgMtbf = Number(analyticsData?.avg_mtbf ?? 0);
    const avgMttr = byEquipmentType.length
      ? Number(
          (
            byEquipmentType.reduce((sum, item) => sum + item.mttr_hours, 0) / byEquipmentType.length
          ).toFixed(1)
        )
      : 0;
    const totalFaults = faultReasons.reduce((sum, item) => sum + Number(item.frequency ?? 0), 0);

    return [
      {
        id: 'avg-mtbf',
        title: 'MTBF',
        value: avgMtbf.toFixed(1),
        suffix: 'h',
        color: 'primary',
      },
      {
        id: 'avg-mttr',
        title: 'MTTR',
        value: avgMttr,
        suffix: 'h',
        color: 'warning',
      },
      {
        id: 'total-faults',
        title: i18n.t('pages.mes_equipment_mtbf_page.topn_20'),
        value: totalFaults,
        color: 'error',
      },
    ];
  }, [analyticsData, byEquipmentType, faultReasons]);

  const charts: ChartConfig[] = useMemo(() => {
    const result: ChartConfig[] = [];

    if (byEquipmentType.length > 0) {
      result.push({
        id: 'mttr-by-type',
        title: i18n.t('pages.mes_equipment_mtbf_page.mttr_19'),
        type: 'bar',
        dataKey: 'value',
        nameKey: 'name',
        data: byEquipmentType.map((item) => ({
          name: item.type,
          value: item.mttr_hours,
        })),
      });
    }

    if (scatter.length > 0) {
      result.push({
        id: 'mtbf-vs-oee',
        title: i18n.t('mes:mes_equipment_mtbf_page.mtbfvsoee_1'),
        type: 'line',
        dataKey: 'value',
        nameKey: 'name',
        data: scatter.map((item) => ({ name: item.label, value: item.oee })),
      });
    }

    return result;
  }, [byEquipmentType, scatter]);

  const tables: DataTable[] = useMemo(() => {
    const total = faultReasons.reduce((sum, item) => sum + Number(item.frequency ?? 0), 0);

    return [
      {
        id: 'fault-reasons',
        title: i18n.t('pages.mes_equipment_mtbf_page.topn_20'),
        columns: [
          {
            id: 'reason',
            label: i18n.t('pages.mes_equipment_mtbf_page.k21'),
            field: 'reason',
          },
          {
            id: 'frequency',
            label: i18n.t('pages.mes_equipment_mtbf_page.k22'),
            field: 'frequency',
            render: (value) =>
              i18n.t('mes:mes_equipment_mtbf_page.v0_0', {
                v0: Number(value),
              }),
          },
          {
            id: 'percentage',
            label: i18n.t('pages.mes_equipment_mtbf_page.k23'),
            field: 'frequency',
            render: (value) => (total > 0 ? `${((Number(value) / total) * 100).toFixed(1)}%` : '-'),
          },
        ],
        data: faultReasons as unknown as Record<string, unknown>[],
      },
    ];
  }, [faultReasons]);

  return (
    <StatsPageTemplate
      title={i18n.t('mes:mes_equipment_mtbf_page.mtbfmttr_3')}
      statCards={statCards}
      statColumns={3}
      charts={charts}
      chartColumns={{ xs: 1, md: 2 }}
      tables={tables}
      loading={loading}
      showSearch={false}
      showTimeRange={false}
      showExport={false}
      showRefresh={false}
    />
  );
}
