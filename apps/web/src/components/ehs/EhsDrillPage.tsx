import React, { useMemo } from 'react';
import styles from './EhsDrillPage.module.css';
import { Box, Card, CardContent, Typography, Chip, useTheme } from '@mui/material';
import { Clock, Activity, AlertCircle, Users } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { drillSchema } from '@/schemas/ehs';
import { ehsApi } from '@/api/ehs';
import type { DrillRecord, CreateDrillRecordRequest } from '@/api/ehs';
import { PageContainer } from '@/components/common';
import { designTokens } from '@/theme/tokens';

import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

const drillApi = {
  list: ehsApi.listDrillRecords,
  create: ehsApi.createDrillRecord,
  update: ehsApi.updateDrillRecord,
  delete: ehsApi.deleteDrillRecord,
};

const baseAdapter = createCrudPageAdapter<DrillRecord, CreateDrillRecordRequest>(drillApi);

const drillAdapter: CrudApiAdapter<DrillRecord> = {
  list: baseAdapter.list as unknown as CrudApiAdapter<DrillRecord>['list'],
  create: async (data) => {
    const transformed = { ...data };
    if (typeof transformed.participants === 'string') {
      transformed.participants = (transformed.participants as string)
        .split(',')
        .map((s) => s.trim())
        .filter((s) => s);
    }
    return baseAdapter.create(transformed) as unknown as DrillRecord;
  },
  update: async (id, data) => {
    const transformed = { ...data };
    if (typeof transformed.participants === 'string') {
      transformed.participants = (transformed.participants as string)
        .split(',')
        .map((s) => s.trim())
        .filter((s) => s);
    }
    return baseAdapter.update(id, transformed) as unknown as DrillRecord;
  },
  delete: baseAdapter.delete,
};

const statusColorMap: Record<string, { bg: string; color: string }> = {
  planned: { bg: 'info.50', color: 'info.700' },
  in_progress: { bg: 'warning.50', color: 'warning.700' },
  completed: { bg: 'success.50', color: 'success.700' },
};

const statusLabelMap: Record<string, string> = {
  planned: i18n.t('ehs.ehs_drill_page.k0'),
  in_progress: i18n.t('ehs.ehs_drill_page.k1'),
  completed: i18n.t('ehs.ehs_drill_page.k2'),
};

function extractListData(response: unknown): DrillRecord[] {
  if (!response || typeof response !== 'object') return [];
  const obj = response as Record<string, unknown>;
  const data = obj.data;
  if (!data) return [];
  if (Array.isArray(data)) return data as DrillRecord[];
  if (typeof data === 'object') {
    const d = data as Record<string, unknown>;
    if (Array.isArray(d.items)) return d.items as DrillRecord[];
    if (Array.isArray(d.data)) return d.data as DrillRecord[];
  }
  return [];
}

const EhsDrillPage: React.FC = () => {
  const theme = useTheme();
  const { data: drillsResp } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.EHS_DRILLS_STATS_BASE,
    queryFn: async () => ehsApi.listDrillRecords({ page_size: 500 }),

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const stats = useMemo(() => {
    const drills = extractListData(drillsResp);
    return {
      total: drills.length,
      completed: drills.filter((d) => d.status === 'completed').length,
      scheduled: drills.filter((d) => d.status === 'planned' || d.status === 'in_progress').length,
    };
  }, [drillsResp]);

  const headerContent = () => (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', md: 'repeat(3, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Card sx={{ bgcolor: 'warning.50' }}>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'warning.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Clock sx={{ width: 20, height: 20, color: 'warning.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_drill_page.k0')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.total}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'success.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Activity sx={{ width: 20, height: 20, color: 'success.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_drill_page.k1')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.completed}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'info.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <AlertCircle sx={{ width: 20, height: 20, color: 'info.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_drill_page.k2')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.scheduled}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
    </Box>
  );

  const detailContent = (row: Record<string, unknown>) => {
    const drill = row as unknown as DrillRecord;
    const statusColors = statusColorMap[drill.status] || {
      bg: 'grey.100',
      color: 'text.secondary',
    };
    const statusLabel = statusLabelMap[drill.status] || drill.status;
    const participantsText = Array.isArray(drill.participants)
      ? drill.participants.join(', ')
      : drill.participants || '-';

    return (
      <Box
        sx={{
          pt: 2,
          display: 'grid',
          gridTemplateColumns: '1fr 1fr',
          gap: 2,
        }}
      >
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k3')}
          </Box>
          <Box sx={{ fontWeight: 500 }}>{drill.drill_no}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k4')}
          </Box>
          <Box>{drill.drill_name}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k5')}
          </Box>
          <Box>{drill.drill_date || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k6')}
          </Box>
          <Box>{drill.duration_hours ?? '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k7')}
          </Box>
          <Box>{drill.location || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k8')}
          </Box>
          <Box sx={{ mt: 0.5 }}>
            <Chip
              label={statusLabel}
              size='small'
              sx={{
                backgroundColor: statusColors.bg,
                color: statusColors.color,
                fontWeight: 500,
              }}
            />
          </Box>
        </Box>
        <Box sx={{ gridColumn: '1 / -1' }}>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k9')}
          </Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
            <Users className={styles.il1} />
            {participantsText}
          </Box>
        </Box>
        <Box sx={{ gridColumn: '1 / -1' }}>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k10')}
          </Box>
          <Box>{drill.summary || '-'}</Box>
        </Box>
        <Box sx={{ gridColumn: '1 / -1' }}>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k11')}
          </Box>
          <Box>{drill.issues_found || '-'}</Box>
        </Box>
        <Box sx={{ gridColumn: '1 / -1' }}>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_drill_page.k12')}
          </Box>
          <Box>{drill.improvements || '-'}</Box>
        </Box>
      </Box>
    );
  };

  return (
    <PageContainer
      headerProps={{
        pageIcon: <Clock sx={{ width: 20, height: 20 }} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.warning.main} 0%, ${theme.palette.warning.dark} 100%)`,
      }}
      maxWidth='xl'
    >
      <CrudPage
        schema={drillSchema}
        apiAdapter={drillAdapter}
        breadcrumbs={[{ label: 'EHS' }, { label: i18n.t('ehs.ehs_drill_page.k3') }]}
        headerContent={headerContent}
        detailContent={detailContent}
        detailMaxWidth='lg'
      />
    </PageContainer>
  );
};

export default EhsDrillPage;
