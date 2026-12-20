import React from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { scoringDimensionSchema } from '@/schemas/srm';
import { srmApi } from '@/api/srm';
import { useQuery } from '@tanstack/react-query';
import { Box, Card, CardContent, Typography, useTheme } from '@mui/material';
import { Sliders } from 'lucide-react';
import { designTokens } from '@/theme/tokens';

import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

interface ScoringDimension {
  id: string;
  dimension_code: string;
  name: string;
  weight: number;
  min_score: number;
  max_score: number;
  description?: string;
  status: string;
  sort_order: number;
  created_at: string;
  updated_at: string;
}

const scoringDimensionApiAdapter: CrudApiAdapter = {
  list: async (params) => {
    const response = await srmApi.listScoringDimensions();
    if (!response.success || !response.data) {
      return { data: [], total: 0 };
    }
    const items = (response.data || []) as unknown as ScoringDimension[];
    const search = params?.search?.toLowerCase() || '';
    const page = params?.page || 1; // CrudPage 传 1-based
    const pageSize = params?.pageSize || 10;

    let filtered = items;
    if (search) {
      filtered = items.filter(
        (d) =>
          d.name.toLowerCase().includes(search) || d.dimension_code.toLowerCase().includes(search)
      );
    }

    const total = filtered.length;
    const data = filtered.slice((page - 1) * pageSize, page * pageSize);
    return { data: data as unknown as Record<string, unknown>[], total };
  },
  create: async (data) => {
    const response = await srmApi.createScoringDimension(
      data as unknown as Parameters<typeof srmApi.createScoringDimension>[0]
    );
    if (!response.success || !response.data)
      throw new Error(i18n.t('pages.srm_scoring_dimension_page.k0'));
    return response.data as unknown as Record<string, unknown>;
  },
  update: async (id, data) => {
    const response = await srmApi.updateScoringDimension(
      id,
      data as unknown as Parameters<typeof srmApi.updateScoringDimension>[1]
    );
    if (!response.success || !response.data)
      throw new Error(i18n.t('pages.srm_scoring_dimension_page.k1'));
    return response.data as unknown as Record<string, unknown>;
  },
  delete: async (id) => {
    const response = await srmApi.deleteScoringDimension(id);
    if (!response.success) throw new Error(i18n.t('pages.srm_scoring_dimension_page.k2'));
  },
};

const ScoringDimensionStats: React.FC = () => {
  const theme = useTheme();
  const { data: dimensions = [] } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.SRM_SCORING_DIMENSIONS_STATS_BASE,
    queryFn: async () => {
      const response = await srmApi.listScoringDimensions();
      if (response.success && response.data) {
        return response.data as unknown as ScoringDimension[];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const stats = React.useMemo(() => {
    const activeDims = dimensions.filter((d) => d.status === 'active');
    const totalWeight = activeDims.reduce((sum, d) => sum + (d.weight || 0), 0);
    return {
      total: dimensions.length,
      active: activeDims.length,
      totalWeight,
      inactive: dimensions.filter((d) => d.status === 'inactive').length,
    };
  }, [dimensions]);

  const statCards = [
    {
      label: i18n.t('pages.srm_scoring_dimension_page.k3'),
      value: stats.total,
      color: theme.palette.purple[500],
      bgColor: 'secondary.light',
    },
    {
      label: i18n.t('pages.srm_scoring_dimension_page.k4'),
      value: stats.active,
      color: 'success.700',
      bgColor: 'success.50',
    },
    {
      label: i18n.t('pages.srm_scoring_dimension_page.k5'),
      value: `${stats.totalWeight}%`,
      color: stats.totalWeight === 100 ? 'success.dark' : 'warning.dark',
      bgColor: stats.totalWeight === 100 ? 'success.50' : 'warning.50',
    },
    {
      label: i18n.t('pages.srm_scoring_dimension_page.k6'),
      value: stats.inactive,
      color: 'error.700',
      bgColor: 'error.50',
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 4,
      }}
    >
      {statCards.map((card) => (
        <Card key={card.label}>
          <CardContent sx={{ p: 2 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
              <Box
                sx={{
                  width: 40,
                  height: 40,
                  bgcolor: card.bgColor,
                  borderRadius: 'var(--radius-lg, 12px)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                }}
              >
                <Sliders sx={{ width: 20, height: 20, color: card.color }} />
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  }}
                >
                  {card.label}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700, color: 'slate.900' }}
                >
                  {card.value}
                </Typography>
              </Box>
            </Box>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
};

const SrmScoringDimensionPage: React.FC = () => {
  return (
    <CrudPage
      schema={scoringDimensionSchema}
      apiAdapter={scoringDimensionApiAdapter}
      breadcrumbs={[{ label: 'SRM' }, { label: i18n.t('pages.srm_scoring_dimension_page.k7') }]}
      headerContent={<ScoringDimensionStats />}
    />
  );
};

export default SrmScoringDimensionPage;
