import { designTokens } from '@topems/tokens';
import React from 'react';
import { useQuery } from '@tanstack/react-query';
import styles from './LimsProficiencyTestingPage.module.css';
import { Box, useTheme } from '@mui/material';
import { FileCheck, Clock, CheckCircle, Target, PackageCheck, FlaskConical } from 'lucide-react';
import { PageContainer } from '@/components/common';
import CrudPage from '@/components/templates/CrudPage';
import { ptPlanSchema } from '@/schemas/lims';
import { ptPlanApi } from '@/api/lims/proficiencyTesting';
import type { PtPlan, PtPlanStatusStats } from '@/api/lims/types';
import i18n from '@/i18n';

const ptPlanAdapter = {
  list: async (params?: { page?: number; pageSize?: number; search?: string; status?: string }) => {
    // 后端 GET /pt-plans 只认 page/page_size/status/year/plan_name/provider，没有 search/cycle
    const queryParams: Record<string, unknown> = {
      page: params?.page,
      page_size: params?.pageSize,
    };
    if (params?.search) queryParams.plan_name = params.search;
    if (params?.status && params.status !== 'all') queryParams.status = params.status;
    const response = await ptPlanApi.list(
      queryParams as unknown as Parameters<typeof ptPlanApi.list>[0]
    );
    // 后端 list_plans 直接返回数组（ApiResponse::success(data)），不是 {items,total} 信封
    const payload = response.data as unknown;
    if (response.success && Array.isArray(payload)) {
      return { data: payload as PtPlan[], total: payload.length };
    }
    const envelope = payload as { items?: PtPlan[]; total?: number } | undefined;
    if (response.success && envelope) {
      return { data: envelope.items || [], total: envelope.total || 0 };
    }
    return { data: [], total: 0 };
  },
  create: async (data: Partial<PtPlan>) => {
    const response = await ptPlanApi.create(data as Parameters<typeof ptPlanApi.create>[0]);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('lims.lims_proficiency_testing_page.k0'));
    }
    return response.data;
  },
  update: async (id: string, data: Partial<PtPlan>) => {
    const response = await ptPlanApi.update(id, data as Parameters<typeof ptPlanApi.update>[1]);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('lims.lims_proficiency_testing_page.k1'));
    }
    return response.data;
  },
  delete: async (id: string) => {
    const response = await ptPlanApi.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('lims.lims_proficiency_testing_page.k2'));
    }
  },
};

const PT_PLAN_STATS_QUERY_KEY = ['lims', 'pt-plans', 'stats'];

const StatCard: React.FC<{
  label: string;
  value: number | string;
  icon: React.ReactNode;
  bgColor: string;
  iconColor: string;
}> = ({ label, value, icon, bgColor, iconColor }) => (
  <Box
    sx={{
      // 浅底 + 浅灰字在暗色只有 1.03:1，统一中性底 + 语义左边框
      p: 2,
      bgcolor: 'var(--surface-2)',
      borderLeft: '3px solid',
      borderColor: bgColor,
      borderRadius: 'var(--radius-lg, 12px)',
    }}
  >
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
      <Box sx={{ display: 'flex', color: iconColor }}>{icon}</Box>
      <Box
        component='span'
        sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
      >
        {label}
      </Box>
    </Box>
    <Box
      sx={{ fontWeight: 700, fontSize: designTokens.typography.fontSize['2xl'], color: iconColor }}
    >
      {value}
    </Box>
  </Box>
);
const LimsProficiencyTestingPage: React.FC = () => {
  const theme = useTheme();
  const statsQuery = useQuery({
    queryKey: PT_PLAN_STATS_QUERY_KEY,
    queryFn: async (): Promise<PtPlanStatusStats> => {
      const response = await ptPlanApi.getPtPlanStats();
      if (!response.success || !response.data) {
        throw new Error(response.message || i18n.t('lims.lims_proficiency_testing_page.k7'));
      }
      return response.data;
    },
    staleTime: 30_000,
  });

  const headerContent = () => {
    const stats = statsQuery.data;
    const displayValue = (value: number) =>
      statsQuery.isLoading || statsQuery.isError ? '-' : value;

    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: {
            xs: 'repeat(2, 1fr)',
            sm: 'repeat(3, 1fr)',
            lg: 'repeat(5, 1fr)',
          },
          gap: 2,
          mb: 3,
        }}
      >
        <StatCard
          label={i18n.t('lims.lims_proficiency_testing_page.k3')}
          value={displayValue(stats?.total ?? 0)}
          icon={<Target size={18} />}
          bgColor={theme.palette.secondary[100]}
          iconColor='secondary.700'
        />
        <StatCard
          label={i18n.t('lims.pt_plan.k0')}
          value={displayValue(stats?.planning ?? 0)}
          icon={<Clock size={18} />}
          bgColor={theme.palette.grey[300]}
          iconColor='text.secondary'
        />
        <StatCard
          label={i18n.t('lims.pt_plan.k1')}
          value={displayValue(stats?.sample_received ?? 0)}
          icon={<PackageCheck size={18} />}
          bgColor={theme.palette.primary[100]}
          iconColor='primary.700'
        />
        <StatCard
          label={i18n.t('lims.pt_plan.k2')}
          value={displayValue(stats?.testing ?? 0)}
          icon={<FlaskConical size={18} />}
          bgColor='warning.light'
          iconColor='warning.700'
        />
        <StatCard
          label={i18n.t('lims.pt_plan.k3')}
          value={displayValue(stats?.evaluated ?? 0)}
          icon={<CheckCircle size={18} />}
          bgColor='info.50'
          iconColor='info.700'
        />
      </Box>
    );
  };
  return (
    <PageContainer
      autoTitle
      autoBreadcrumbs
      headerProps={{
        pageIcon: <FileCheck className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.primary.main} 0%, ${theme.palette.primary.dark} 100%)`,
      }}
    >
      <CrudPage
        schema={ptPlanSchema}
        apiAdapter={ptPlanAdapter}
        headerContent={headerContent}
        invalidateKeys={[PT_PLAN_STATS_QUERY_KEY]}
      />
    </PageContainer>
  );
};
export default LimsProficiencyTestingPage;
