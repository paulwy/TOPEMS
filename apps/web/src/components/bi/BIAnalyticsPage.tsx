import { useState, useEffect, useCallback } from 'react';
import { useQuery } from '@tanstack/react-query';
import { logger } from '@/utils/logger';
import { useNavigate } from 'react-router-dom';
import { BI_PATHS } from '@/module-configs/bi/config';
import { BarChart3, ArrowRight, Database, CheckCircle, AlertCircle } from 'lucide-react';
import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  PieChart as RechartsPieChart,
  Pie,
} from 'recharts';
import { fetchAnalyticsOverview, fetchModuleData } from '@/api/bi';
import { isHttpStatus } from '@/utils/errors';
import { BIChartColors } from '@/components/charts/chartTheme';
import { Box, Typography, Alert, useTheme } from '@mui/material';
import { SkeletonStatValue, SkeletonLine, SkeletonBlock } from '../common/SkeletonPrimitives';
import {
  DashboardTemplate,
  type StatCard,
  type ChartCard as ChartCardType,
} from '@/components/templates';
import { PageContainer } from '@/components/common';
import { formatNumber } from '@/utils/format';
import { designTokens } from '@/theme/tokens';

import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

import { QUERY_KEYS } from '@/lib/reactQuery';

const ct = designTokens.colors;

const ModuleCard = ({
  id,
  name,
  icon,
  stats,
  onSelect,
}: {
  id: string;
  name: string;
  icon: string;
  stats: Record<string, string | number>;
  onSelect: (id: string) => void;
  color: string;
}) => {
  return (
    <Box
      onClick={() => onSelect(id)}
      sx={{
        position: 'relative',
        bgcolor: 'background.paper',
        borderRadius: 'var(--radius-lg, 12px)',
        boxShadow: 'var(--elevation-card-flat)',
        border: '1px solid',
        borderColor: 'divider',
        p: 3,
        cursor: 'pointer',
        transition: 'all var(--duration-slow)',
        overflow: 'hidden',
        '&:hover': {
          boxShadow: 'var(--elevation-card-hover)',
          borderColor: 'divider',
          transform: 'scale(1.02)',
        },
      }}
    >
      {/* Background decoration */}
      <Box
        sx={{
          position: 'absolute',
          top: 0,
          right: 0,
          width: 96,
          height: 96,
          opacity: 0.05,
        }}
      >
        <Box
          sx={{
            width: '100%',
            height: '100%',
            background: 'linear-gradient(to bottom right, var(--accent-primary), transparent)',
            borderRadius: '50%',
            filter: 'blur(48px)',
            transform: 'translate(32px, -32px)',
          }}
        />
      </Box>

      <Box sx={{ position: 'relative', zIndex: (theme) => theme.zIndex.contentLayer }}>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            mb: 3,
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Typography variant='h4'>{icon}</Typography>
            <Box>
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 600, color: 'text.primary' }}
              >
                {name}
              </Typography>
            </Box>
          </Box>
          <ArrowRight
            sx={{
              width: 20,
              height: 20,
              color: 'text.disabled',
              transition: 'all var(--duration-slow)',
              '.group:hover &': {
                color: 'text.secondary',
                transform: 'translateX(4px)',
              },
            }}
          />
        </Box>

        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: 'repeat(3, 1fr)',
            gap: 2,
            pt: 2,
            borderTop: '1px solid',
            borderColor: 'divider',
          }}
        >
          {Object.keys(stats).length === 0 && (
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', gridColumn: '1 / -1', textAlign: 'center' }}
            >
              {i18n.t('bi.bi_index_page.empty')}
            </Typography>
          )}
          {Object.entries(stats)
            .slice(0, 3)
            .map(([key, value]) => (
              <Box
                key={key}
                sx={{ textAlign: 'center' }}
              >
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 700, color: 'text.primary' }}
                >
                  {typeof value === 'number' ? value.toLocaleString() : String(value)}
                </Typography>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', mt: 0.25 }}
                >
                  {key}
                </Typography>
              </Box>
            ))}
        </Box>
      </Box>
    </Box>
  );
};

interface ModuleInfo {
  id: string;
  name: string;
  icon: string;
  stats: Record<string, string | number>;
  trend: 'up' | 'down' | 'stable';
  color: string;
}

const moduleConfigs: Omit<ModuleInfo, 'stats' | 'trend'>[] = [
  {
    id: 'development',
    name: i18n.t('bi.bi_analytics_page.k0'),
    icon: '🔬',
    color: 'from-blue-500 to-cyan-500',
  },
  {
    id: 'quality',
    name: i18n.t('bi.bi_analytics_page.k1'),
    icon: '✅',
    color: 'from-emerald-500 to-teal-500',
  },
  {
    id: 'production',
    name: i18n.t('bi.bi_analytics_page.k2'),
    icon: '🏭',
    color: 'from-amber-500 to-orange-500',
  },
  {
    id: 'laboratory',
    name: i18n.t('bi.bi_analytics_page.k3'),
    icon: '🧪',
    color: 'from-violet-500 to-purple-500',
  },
  {
    id: 'ehs',
    name: i18n.t('bi.bi_analytics_page.k4'),
    icon: '🛡️',
    color: 'from-rose-500 to-pink-500',
  },
  {
    id: 'srm',
    name: i18n.t('bi.bi_analytics_page.k5'),
    icon: '📦',
    color: 'from-cyan-500 to-blue-500',
  },
];

const BIAnalyticsPage = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const navigate = useNavigate();

  const overviewQuery = useQuery<{
    overview: Record<string, unknown> | null;
    modulesData: Record<string, unknown>;
    // 后端诚实返回 501：分析数据源尚未接入，按“未接入”降级，而非通用失败。
    notConfigured: boolean;
  }>({
    queryKey: QUERY_KEYS.AD_HOC.BI_ANALYTICS_OVERVIEW_BASE,
    queryFn: async () => {
      let overview: Record<string, unknown> | null = null;
      let notConfigured = false;
      try {
        const res = await fetchAnalyticsOverview();
        overview = res.success && res.data ? res.data : null;
      } catch (e) {
        if (isHttpStatus(e, 501)) {
          // 501 是“未实现/未接入”的确定性信号：吞掉并标记降级，避免 React Query
          // 按瞬时故障反复重试、拉长首屏加载，也不弹通用失败 Alert。
          logger.info('BI analytics overview not configured (501), degrading to empty state');
          notConfigured = true;
          overview = null;
        } else {
          throw e;
        }
      }

      const modulePromises = moduleConfigs.map(async (mod) => {
        try {
          const moduleRes = await fetchModuleData(mod.id);
          if (moduleRes.success && moduleRes.data) {
            return { id: mod.id, data: moduleRes.data };
          }
          return { id: mod.id, data: null };
        } catch (e) {
          // 各模块汇总同样可能是 501（未接入）；单模块失败不影响整体降级渲染。
          logger.error(`Failed to load module ${mod.id}:`, e);
          return { id: mod.id, data: null };
        }
      });

      const results = await Promise.all(modulePromises);
      const dataMap: Record<string, unknown> = {};
      results.forEach((r) => {
        dataMap[r.id] = r.data;
      });

      return { overview, modulesData: dataMap, notConfigured };
    },
    // 501 属于确定性的“未接入”，不重试；其余错误沿用默认重试策略。
    retry: (failureCount, error) => (isHttpStatus(error, 501) ? false : failureCount < 3),
    staleTime: 5 * 60 * 1000,
  });

  const overview = overviewQuery.data?.overview ?? null;
  const modulesData = overviewQuery.data?.modulesData ?? {};
  const notConfigured = overviewQuery.data?.notConfigured ?? false;
  const loading = overviewQuery.isLoading;

  useEffect(() => {
    // 501 已在 queryFn 内降级为成功数据，这里仅对真正的故障展示通用错误。
    if (overviewQuery.isError && !isHttpStatus(overviewQuery.error, 501)) {
      logger.error('Failed to load analytics:', overviewQuery.error);
      setError(t('bi.bi_analytics_page.fail'));
    } else {
      setError(null);
    }
  }, [overviewQuery.isError, overviewQuery.error, t]);

  const handleRefresh = useCallback(() => {
    overviewQuery.refetch();
  }, [overviewQuery]);

  interface AnalyticsModuleData {
    total_projects?: number;
    active_projects?: number;
    project_status_distribution?: { completed?: number };
    total_inspections?: number;
    pass_rate?: number;
    failed_inspections?: number;
    total_production_batches?: number;
    completed_batches?: number;
    production_efficiency?: number;
    total_samples?: number;
    completed_tests?: number;
    instrument_usage_rate?: number;
    total_risks?: number;
    high_risks?: number;
    incidents?: number;
    total_suppliers?: number;
    qualified?: number;
    avg_rating?: number;
    trend?: 'up' | 'down' | 'stable';
  }

  const getModuleStats = (moduleId: string): Record<string, string | number> => {
    const data = modulesData[moduleId] as AnalyticsModuleData;
    if (!data) {
      // 后端 analytics 明确返回 501（无真实数据源），不再编造模块 KPI
      return {};
    }

    const statsMap: Record<string, Record<string, string | number>> = {
      development: {
        [i18n.t('bi.analytics.stats.total_projects')]: data.total_projects || 0,
        [i18n.t('bi.analytics.stats.in_progress')]: data.active_projects || 0,
        [i18n.t('bi.analytics.stats.completion_rate')]: data.project_status_distribution
          ? `${Math.round(((data.project_status_distribution.completed || 0) / (data.total_projects || 1)) * 100)}%`
          : '0%',
      },
      quality: {
        [i18n.t('bi.analytics.stats.total_inspections')]: data.total_inspections || 0,
        [i18n.t('bi.analytics.stats.pass_rate')]: data.pass_rate ? `${data.pass_rate}%` : '0%',
        [i18n.t('bi.analytics.stats.pending')]: data.failed_inspections || 0,
      },
      production: {
        [i18n.t('bi.analytics.stats.total_batches')]: data.total_production_batches || 0,
        [i18n.t('bi.analytics.stats.completed')]: data.completed_batches || 0,
        [i18n.t('bi.analytics.stats.efficiency')]: data.production_efficiency
          ? `${data.production_efficiency}%`
          : '0%',
      },
      laboratory: {
        [i18n.t('bi.analytics.stats.total_samples')]: data.total_samples || 0,
        [i18n.t('bi.analytics.stats.completed_tests')]: data.completed_tests || 0,
        [i18n.t('bi.analytics.stats.instrument_usage')]: data.instrument_usage_rate
          ? `${data.instrument_usage_rate}%`
          : '0%',
      },
      ehs: {
        [i18n.t('bi.analytics.stats.total_risks')]: data.total_risks || 0,
        [i18n.t('bi.analytics.stats.high_risks')]: data.high_risks || 0,
        [i18n.t('bi.analytics.stats.incidents')]: data.incidents || 0,
      },
      srm: {
        [i18n.t('bi.analytics.stats.total_suppliers')]: data.total_suppliers || 0,
        [i18n.t('bi.analytics.stats.qualified')]: data.qualified || 0,
        [i18n.t('bi.analytics.stats.avg_rating')]: data.avg_rating || 0,
      },
    };
    return statsMap[moduleId] || {};
  };

  const getModuleTrend = (moduleId: string): 'up' | 'down' | 'stable' => {
    const data = modulesData[moduleId] as AnalyticsModuleData;
    if (!data) {
      const fallbackTrends: Record<string, 'up' | 'down' | 'stable'> = {
        development: 'up',
        quality: 'up',
        production: 'stable',
        laboratory: 'up',
        ehs: 'down',
        srm: 'up',
      };
      return fallbackTrends[moduleId] || 'stable';
    }
    return data.trend || 'stable';
  };

  const modules: ModuleInfo[] = moduleConfigs.map((config) => ({
    ...config,
    stats: getModuleStats(config.id),
    trend: getModuleTrend(config.id),
  }));

  if (loading) {
    return (
      <Box sx={{ minHeight: '100vh', bgcolor: 'background.default', p: 3 }}>
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
          <Box
            sx={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <Box>
              <SkeletonStatValue
                width={128}
                sx={{ mb: 1 }}
              />
              <SkeletonLine width={96} />
            </Box>
          </Box>
          <SkeletonBlock
            height={64}
            radius='lg'
          />
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: {
                xs: 'repeat(1, 1fr)',
                lg: 'repeat(3, 1fr)',
              },
              gap: 3,
            }}
          >
            <SkeletonBlock
              height={320}
              radius='lg'
              sx={{ gridColumn: { lg: 'span 2' } }}
            />
            <SkeletonBlock
              height={320}
              radius='lg'
            />
          </Box>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: {
                xs: 'repeat(1, 1fr)',
                md: 'repeat(2, 1fr)',
                lg: 'repeat(3, 1fr)',
              },
              gap: 2,
            }}
          >
            {[1, 2, 3, 4, 5, 6].map((i) => (
              <SkeletonBlock
                key={i}
                height={160}
                radius='lg'
              />
            ))}
          </Box>
        </Box>
      </Box>
    );
  }

  const handleModuleSelect = (moduleId: string) => {
    navigate(BI_PATHS.module.replace(':moduleId', moduleId));
  };

  // 构建统计数据卡片
  // 数据源未接入（501）时数值类指标统一展示占位符，避免把“无数据”误渲染成 0。
  const metricValue = (value: unknown): number | string =>
    notConfigured ? '-' : ((value as number | undefined) ?? 0);

  const statsCards: StatCard[] = [
    {
      id: 'total-projects',
      title: t('bi.bi_analytics_page.total_projects'),
      value: metricValue(overview?.total_projects),
      icon: <BarChart3 size={24} />,
      color: 'primary',
      onClick: () => navigate(BI_PATHS.module.replace(':moduleId', 'development')),
    },
    {
      id: 'total-samples',
      title: t('bi.bi_analytics_page.total_samples'),
      value: metricValue(overview?.total_samples),
      icon: <Database size={24} />,
      color: 'info',
      onClick: () => navigate(BI_PATHS.module.replace(':moduleId', 'laboratory')),
    },
    {
      id: 'pass-rate',
      title: t('bi.bi_analytics_page.pass_rate'),
      value:
        notConfigured || overview?.pass_rate == null ? '-' : formatNumber(overview.pass_rate, 1),
      unit: '%',
      icon: <CheckCircle size={24} />,
      color: 'success',
    },
    {
      id: 'active-risks',
      title: t('bi.bi_analytics_page.total_risks'),
      value: metricValue(overview?.active_risks),
      icon: <AlertCircle size={24} />,
      color: 'warning',
      onClick: () => navigate(BI_PATHS.module.replace(':moduleId', 'ehs')),
    },
  ];

  // 构建图表数据
  const chartData =
    (overview?.chartData as Array<{ name: string; value: number }> | undefined) ?? [];

  // 构建图表卡片
  const chartCards: ChartCardType[] = [
    {
      id: 'module-bar-chart',
      title: t('bi.bi_analytics_page.module_data_distribution'),
      subtitle: t('bi.bi_analytics_page.module_metric_comparison'),
      chart: (
        <ResponsiveContainer
          width='100%'
          height='100%'
          minWidth={0}
          minHeight={0}
        >
          <BarChart data={chartData}>
            <CartesianGrid
              strokeDasharray='3 3'
              stroke={ct.border.default}
            />
            <XAxis
              dataKey='name'
              tick={{ fill: theme.palette.text.secondary, fontSize: 12 }}
            />
            <YAxis tick={{ fill: theme.palette.text.secondary, fontSize: 12 }} />
            <Tooltip />
            <Bar
              dataKey='value'
              radius={[4, 4, 0, 0]}
            >
              {chartData.map((_entry: { name: string; value: number }, index: number) => (
                <rect
                  key={`cell-${index}`}
                  fill={BIChartColors.series[index % BIChartColors.series.length]}
                />
              ))}
            </Bar>
          </BarChart>
        </ResponsiveContainer>
      ),
      height: 300,
      type: 'bar',
      onRefresh: handleRefresh,
    },
    {
      id: 'module-pie-chart',
      title: t('bi.bi_analytics_page.module_share_analysis'),
      subtitle: t('bi.bi_analytics_page.module_metric_share'),
      chart: (
        <ResponsiveContainer
          width='100%'
          height='100%'
          minWidth={0}
          minHeight={0}
        >
          <RechartsPieChart>
            <Pie
              data={chartData}
              cx='50%'
              cy='50%'
              labelLine={false}
              label={({ name, percent }: { name?: string; percent?: number }) =>
                `${name ?? ''} ${((percent || 0) * 100).toFixed(0)}%`
              }
              outerRadius={80}
              innerRadius={50}
              dataKey='value'
            >
              {chartData.map((_entry: { name: string; value: number }, index: number) => (
                <rect
                  key={`cell-${index}`}
                  fill={BIChartColors.series[index % BIChartColors.series.length]}
                />
              ))}
            </Pie>
            <Tooltip />
          </RechartsPieChart>
        </ResponsiveContainer>
      ),
      height: 300,
      type: 'pie',
      onRefresh: handleRefresh,
    },
  ];

  return (
    <PageContainer
      title={t('bi.bi_analytics_page.data_analytics_heading')}
      subtitle={t('bi.bi_analytics_page.multi_dim_insights')}
      padding={false}
      maxWidth={false}
    >
      <DashboardTemplate
        autoTitle={false}
        title=''
        subtitle=''
        breadcrumbs={[
          { label: t('bi.bi_analytics_page.home'), href: '/dashboard' },
          { label: 'BI' },
          { label: t('bi.bi_analytics_page.data_analytics_tab') },
        ]}
        stats={statsCards}
        charts={chartCards}
        loading={loading}
        onRefresh={handleRefresh}
      >
        {error && (
          <Alert
            severity='error'
            sx={{ mb: 3 }}
            data-testid='bi-analytics-error'
          >
            {error}
          </Alert>
        )}

        {notConfigured && (
          <Alert
            severity='info'
            sx={{ mb: 3 }}
            data-testid='bi-analytics-not-configured'
          >
            {t('bi.bi_analytics_page.not_connected_hint')}
          </Alert>
        )}

        {/* Module card list */}
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: {
              xs: 'repeat(1, 1fr)',
              md: 'repeat(2, 1fr)',
              lg: 'repeat(3, 1fr)',
            },
            gap: 2,
            mb: 3,
          }}
        >
          {modules.map((module) => (
            <ModuleCard
              key={module.id}
              id={module.id}
              name={module.name}
              icon={module.icon}
              stats={module.stats}
              onSelect={handleModuleSelect}
              color={module.color}
            />
          ))}
        </Box>

        {/* System status */}
        <Box
          sx={{
            bgcolor: 'background.paper',
            borderRadius: 'var(--radius-lg, 12px)',
            boxShadow: 'var(--elevation-card-flat)',
            border: '1px solid',
            borderColor: 'divider',
            p: 3,
          }}
        >
          <Typography
            variant='h6'
            sx={{ fontWeight: 600, color: 'text.primary', mb: 2 }}
          >
            {t('bi.bi_analytics_page.k6')}
          </Typography>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: {
                xs: 'repeat(1, 1fr)',
                md: 'repeat(3, 1fr)',
              },
              gap: 3,
            }}
          >
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1.5,
              }}
            >
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('bi.bi_analytics_page.k7')}
              </Typography>
              <Typography
                variant='body2'
                sx={{ fontWeight: 500, color: 'text.primary' }}
              >
                {new Date().toLocaleString('zh-CN')}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1.5,
                borderTop: '1px solid',
                borderColor: 'divider',
              }}
            >
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('bi.bi_analytics_page.k6')}
              </Typography>
              <Typography
                variant='caption'
                sx={{
                  px: 1.25,
                  py: 0.5,
                  bgcolor: overview ? 'success.50' : 'warning.50',
                  color: overview ? 'success.700' : 'warning.700',
                  fontWeight: 600,
                  borderRadius: 'var(--radius-sm, 4px)',
                }}
              >
                {overview ? t('bi.bi_analytics_page.k8') : t('bi.bi_analytics_page.no_source')}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1.5,
                borderTop: '1px solid',
                borderColor: 'divider',
              }}
            >
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('bi.bi_analytics_page.k9')}
              </Typography>
              <Typography
                variant='caption'
                sx={{
                  px: 1.25,
                  py: 0.5,
                  bgcolor: overview ? 'success.50' : 'warning.50',
                  color: overview ? 'success.700' : 'warning.700',
                  fontWeight: 600,
                  borderRadius: 'var(--radius-sm, 4px)',
                }}
              >
                {overview ? t('bi.bi_analytics_page.k10') : t('bi.bi_analytics_page.no_source')}
              </Typography>
            </Box>
          </Box>
        </Box>
      </DashboardTemplate>
    </PageContainer>
  );
};

export default BIAnalyticsPage;
