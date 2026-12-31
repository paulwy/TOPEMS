import { useMemo } from 'react';
import { Box, Card, CardContent, Typography, useTheme } from '@mui/material';
import {
  ResponsiveContainer,
  ScatterChart,
  Scatter,
  XAxis,
  YAxis,
  ZAxis,
  CartesianGrid,
  Tooltip,
} from 'recharts';
import i18n from '@/i18n';
import { designTokens } from '@topems/tokens';
import { DashboardTemplate, type DataTableConfig } from '@/components/templates/DashboardTemplate';
import { useAnalyticsData } from '@/hooks/useAnalyticsData';
import { mesAnalyticsApi } from '@/api/mes/analytics';

const HEATMAP_HEIGHT = 320;

interface CapacityHeatmapItem {
  equipment?: string;
  shift?: string;
  /** 后端 `Decimal` 出网字符串（刻度 0–100）；参与运算前先 Number() */
  utilization?: string | number;
}

interface CapacityUtilizationResponse {
  heatmap?: CapacityHeatmapItem[];
  /** 后端 `Decimal` 出网字符串（刻度 0–100） */
  avg_utilization?: string | number;
  total_equipment?: number;
}

export default function MesCapacityUtilizationPage() {
  const theme = useTheme();
  const { data: analyticsData, loading } = useAnalyticsData<CapacityUtilizationResponse>({
    fetcher: () => mesAnalyticsApi.getCapacityUtilization({ days: 7 }),
    deps: [],
  });

  const heatmap = useMemo(() => analyticsData?.heatmap ?? [], [analyticsData]);

  const bottleneckTop10 = useMemo(() => {
    const equipmentMap = new Map<string, number[]>();
    heatmap.forEach((item) => {
      const equipment = item.equipment ?? '';
      if (!equipmentMap.has(equipment)) {
        equipmentMap.set(equipment, []);
      }
      equipmentMap.get(equipment)!.push(Number(item.utilization ?? 0));
    });

    return Array.from(equipmentMap.entries())
      .map(([equipment, utils]) => ({
        equipment,
        utilization: Math.round(utils.reduce((a, b) => a + b, 0) / utils.length),
      }))
      .sort((a, b) => a.utilization - b.utilization)
      .slice(0, 10);
  }, [heatmap]);

  const tableConfig: DataTableConfig = useMemo(
    () => ({
      title: i18n.t('mes.mes_capacity_utilization_page.top10_30'),
      loading,
      columns: [
        { id: 'equipment', label: i18n.t('mes.mes_capacity_utilization_page.k31') },
        { id: 'utilization', label: i18n.t('mes.mes_capacity_utilization_page.k32') },
        {
          id: 'status',
          label: i18n.t('mes.mes_capacity_utilization_page.k33'),
          render: (value: unknown) => {
            const utilization = Number(value);
            const isBottleneck = utilization < 80;
            return (
              <Box
                component='span'
                sx={{
                  display: 'inline-block',
                  px: 1,
                  py: 0.5,
                  borderRadius: 'var(--radius-sm, 4px)',
                  fontSize: designTokens.typography.fontSize.xs,
                  bgcolor: isBottleneck ? theme.palette.error[100] : theme.palette.success[100],
                  color: isBottleneck ? theme.palette.error[700] : theme.palette.success[700],
                }}
              >
                {isBottleneck
                  ? i18n.t('mes.mes_capacity_utilization_page.k35')
                  : i18n.t('mes.mes_capacity_utilization_page.k34')}
              </Box>
            );
          },
        },
      ],
      data: bottleneckTop10.map((item) => ({
        equipment: item.equipment,
        utilization: `${item.utilization}%`,
        status: item.utilization,
      })),
    }),
    [bottleneckTop10, loading, theme]
  );

  return (
    <DashboardTemplate
      title={i18n.t('mes.mes_capacity_utilization_page.k21')}
      table={tableConfig}
      loading={loading}
    >
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <Card variant='outlined'>
          <CardContent>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600, mb: 2 }}
            >
              {i18n.t('mes.analytics.capacityUtilization.k0')}
            </Typography>
            {heatmap.length === 0 ? (
              <Box
                sx={{
                  height: HEATMAP_HEIGHT,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: 'text.secondary',
                }}
              >
                {i18n.t('mes.index.k37')}
              </Box>
            ) : (
              <ResponsiveContainer
                width='100%'
                height={HEATMAP_HEIGHT}
              >
                <ScatterChart>
                  <CartesianGrid />
                  <XAxis
                    dataKey='equipment'
                    name={i18n.t('mes.mes_capacity_utilization_page.k24')}
                    type='category'
                    tick={{ fontSize: 11 }}
                  />
                  <YAxis
                    dataKey='shift'
                    name={i18n.t('mes.mes_capacity_utilization_page.k25')}
                    type='category'
                    tick={{ fontSize: 11 }}
                  />
                  <ZAxis
                    dataKey='utilization'
                    range={[50, 400]}
                    name={i18n.t('mes.mes_capacity_utilization_page.k26')}
                    unit='%'
                  />
                  <Tooltip cursor={{ strokeDasharray: '3 3' }} />
                  <Scatter
                    data={heatmap}
                    fill={theme.palette.secondary.dark}
                  />
                </ScatterChart>
              </ResponsiveContainer>
            )}
          </CardContent>
        </Card>
      </Box>
    </DashboardTemplate>
  );
}
