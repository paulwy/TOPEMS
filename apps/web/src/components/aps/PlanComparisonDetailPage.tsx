/**
 * 计划执行对比详情页
 *
 * 计划量与实际产出的分桶对比。数据全部来自后端：
 * `GET /api/mes/production-plans/{id}/execution-comparison`（计划量按自然日分摊，
 * 实际量取 `mes.work_reports` 报工输出，排除 rejected 与已删除报工）。
 * 此前本页用 `MOCK_COMPARISON` 六周假数据画图，与真实计划毫无关系。
 */
import { useMemo, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  Legend,
  ResponsiveContainer,
} from 'recharts';
import {
  Alert,
  Box,
  Button,
  Chip,
  Grid,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
  useTheme,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import { productionPlanApi } from '@/api/mes/aps';
import type { ExecutionComparison, ExecutionGranularity } from '@/api/mes/aps/types';
import { StatusBadge } from '@/components/aps/StatusBadge';
import { DetailPageTemplate } from '@/components/templates';
import { type SectionConfig } from '@/components/templates/DetailPageTemplate';
import { extractErrorMessage } from '@/utils/errors';

const GRANULARITIES: ExecutionGranularity[] = ['day', 'week', 'month'];

const formatQuantity = (value: number): string => value.toLocaleString('zh-CN');

export default function PlanComparisonDetailPage() {
  const theme = useTheme();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const { t } = useTranslation('aps');
  const [granularity, setGranularity] = useState<ExecutionGranularity>('week');

  const planQuery = useQuery({
    queryKey: ['mes', 'aps', 'production-plan', id],
    enabled: Boolean(id),
    queryFn: async () => {
      const res = await productionPlanApi.get(id as string);
      if (!res.success) {
        throw new Error(res.message || t('aps.plan_comparison_detail_page.error.load'));
      }
      return res.data ?? null;
    },
  });

  const comparisonQuery = useQuery({
    queryKey: ['mes', 'aps', 'production-plan-execution', id, granularity],
    enabled: Boolean(id),
    queryFn: async () => {
      const res = await productionPlanApi.getExecutionComparison(id as string, granularity);
      if (!res.success) {
        throw new Error(res.message || t('aps.plan_comparison_detail_page.error.load'));
      }
      return res.data ?? null;
    },
  });

  const plan = planQuery.data ?? null;
  const comparison: ExecutionComparison | null = comparisonQuery.data ?? null;
  const loading = planQuery.isPending || comparisonQuery.isPending;

  const chartData = useMemo(
    () =>
      (comparison?.periods ?? []).map((period) => ({
        label: period.label,
        planned: period.planned_quantity,
        actual: period.actual_quantity,
      })),
    [comparison]
  );

  const comparisonError = comparisonQuery.isError
    ? extractErrorMessage(comparisonQuery.error, t('aps.plan_comparison_detail_page.error.load'))
    : null;

  const granularitySelector = (
    <ToggleButtonGroup
      exclusive
      size='small'
      value={granularity}
      onChange={(_event, value: ExecutionGranularity | null) => {
        if (value) setGranularity(value);
      }}
      aria-label={t('aps.plan_comparison_detail_page.section.chart')}
    >
      {GRANULARITIES.map((option) => (
        <ToggleButton
          key={option}
          value={option}
        >
          {t(`aps.plan_comparison_detail_page.granularity.${option}`)}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );

  if (!plan && !loading) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='info'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => navigate('/aps/production-plans')}
            >
              {t('aps.plan_comparison_detail_page.back')}
            </Button>
          }
        >
          {t('aps.plan_comparison_detail_page.empty.no_plan')}
        </Alert>
      </Box>
    );
  }

  const sections: SectionConfig[] = plan
    ? [
        {
          id: 'chart',
          title: t('aps.plan_comparison_detail_page.section.chart'),
          description:
            comparison && comparison.scope === 'all_products'
              ? t('aps.plan_comparison_detail_page.scope.all_products')
              : undefined,
          content: (
            <Paper sx={{ p: 2 }}>
              <Box sx={{ display: 'flex', justifyContent: 'flex-end', mb: 2 }}>
                {granularitySelector}
              </Box>
              {comparisonError && <Alert severity='error'>{comparisonError}</Alert>}
              {!comparisonError && comparison && chartData.length === 0 && (
                <Alert severity='info'>
                  {t('aps.plan_comparison_detail_page.empty.no_window')}
                </Alert>
              )}
              {chartData.length > 0 && (
                <ResponsiveContainer
                  width='100%'
                  height={350}
                >
                  <BarChart data={chartData}>
                    <CartesianGrid strokeDasharray='3 3' />
                    <XAxis dataKey='label' />
                    <YAxis />
                    <Tooltip formatter={(value) => formatQuantity(Number(value))} />
                    <Legend
                      formatter={(v) => <span style={{ color: 'var(--text-secondary)' }}>{v}</span>}
                    />
                    <Bar
                      dataKey='planned'
                      name={t('aps.plan_comparison_detail_page.chart.planned')}
                      fill={theme.palette.primary.main}
                    />
                    <Bar
                      dataKey='actual'
                      name={t('aps.plan_comparison_detail_page.chart.actual')}
                      fill={theme.palette.success.dark}
                    />
                  </BarChart>
                </ResponsiveContainer>
              )}
              {comparison && comparison.warnings.length > 0 && (
                <Alert
                  severity='warning'
                  sx={{ mt: 2 }}
                >
                  {comparison.warnings.map((warning) => (
                    <Typography
                      key={warning}
                      variant='body2'
                      component='div'
                    >
                      · {warning}
                    </Typography>
                  ))}
                </Alert>
              )}
            </Paper>
          ),
        },
        {
          id: 'detail',
          title: t('aps.plan_comparison_detail_page.section.detail'),
          content: (
            <Paper sx={{ p: 2 }}>
              {!comparison || comparison.periods.length === 0 ? (
                <Alert severity='info'>{t('aps.plan_comparison_detail_page.empty.no_data')}</Alert>
              ) : (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('aps.plan_comparison_detail_page.col.label')}</TableCell>
                      <TableCell align='right'>
                        {t('aps.plan_comparison_detail_page.col.planned')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('aps.plan_comparison_detail_page.col.actual')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('aps.plan_comparison_detail_page.col.approved')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('aps.plan_comparison_detail_page.col.cumulative')}
                      </TableCell>
                      <TableCell align='right'>
                        {t('aps.plan_comparison_detail_page.col.report_count')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {comparison.periods.map((period) => (
                      <TableRow key={period.period_start}>
                        <TableCell>{period.label}</TableCell>
                        <TableCell align='right'>
                          {formatQuantity(period.planned_quantity)}
                        </TableCell>
                        <TableCell align='right'>
                          {formatQuantity(period.actual_quantity)}
                        </TableCell>
                        <TableCell align='right'>
                          {formatQuantity(period.approved_quantity)}
                        </TableCell>
                        <TableCell align='right'>
                          {formatQuantity(period.cumulative_actual)}
                        </TableCell>
                        <TableCell align='right'>{period.report_count}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </Paper>
          ),
        },
        {
          id: 'basic',
          title: t('aps.plan_comparison_detail_page.section.basic'),
          content: (
            <Grid
              container
              spacing={2}
            >
              {[
                {
                  label: t('aps.plan_comparison_detail_page.field.plan_no'),
                  value: plan.plan_no,
                },
                {
                  label: t('aps.plan_comparison_detail_page.field.plan_name'),
                  value: plan.plan_name,
                },
                {
                  label: t('aps.plan_comparison_detail_page.field.plan_type'),
                  value: plan.plan_type ?? '-',
                },
                {
                  label: t('aps.plan_comparison_detail_page.field.product'),
                  value: plan.product_name ?? '-',
                },
                {
                  label: t('aps.plan_comparison_detail_page.field.target'),
                  value: plan.target_quantity?.toLocaleString() ?? '-',
                },
                {
                  label: t('aps.plan_comparison_detail_page.field.range'),
                  value: `${plan.start_date ?? '-'} ~ ${plan.end_date ?? '-'}`,
                },
              ].map((field) => (
                <Grid
                  key={field.label}
                  size={{ xs: 12, md: 6 }}
                >
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {field.label}
                  </Typography>
                  <Typography sx={{ fontWeight: 500 }}>{field.value}</Typography>
                </Grid>
              ))}
            </Grid>
          ),
        },
      ]
    : [];

  return (
    <DetailPageTemplate
      title={plan?.plan_name ?? '-'}
      subtitle={plan?.plan_no ?? '-'}
      backHref='/aps/production-plans'
      loading={loading}
      emptyState={{ show: !loading && !plan }}
      headerContent={
        plan && (
          <Box sx={{ display: 'flex', gap: 1, alignItems: 'center' }}>
            <StatusBadge
              fsm='production_plan'
              status={plan.status ?? 'draft'}
            />
            {comparison && comparison.scope === 'all_products' && (
              <Chip
                size='small'
                color='warning'
                variant='outlined'
                label={t('aps.plan_comparison_detail_page.scope.all_products')}
              />
            )}
          </Box>
        )
      }
      infoCard={
        plan
          ? {
              stats: [
                {
                  label: t('aps.plan_comparison_detail_page.stat.planned'),
                  value: formatQuantity(comparison?.target_quantity ?? plan.target_quantity ?? 0),
                },
                {
                  label: t('aps.plan_comparison_detail_page.stat.actual'),
                  value: formatQuantity(comparison?.total_actual ?? 0),
                },
                {
                  label: t('aps.plan_comparison_detail_page.stat.approved'),
                  value: formatQuantity(comparison?.total_approved ?? 0),
                },
                {
                  label: t('aps.plan_comparison_detail_page.stat.adherence'),
                  value: `${(comparison?.adherence_rate ?? 0).toFixed(1)}%`,
                },
              ],
            }
          : undefined
      }
      sections={sections}
    />
  );
}
