import { designTokens } from '@topems/tokens';
import React from 'react';
import styles from './EquipmentOEEPage.module.css';
import { Box, Typography, LinearProgress, InputLabel, useTheme } from '@mui/material';
import { PageContainer } from '@/components/common';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { equipmentOeeSchema } from '@/schemas/mes';
import { mesApi } from '@/api/mes';
import type { OeeRecord } from '@/api/mes';
import { useQuery } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { Gauge, Activity, TrendingUp, CheckCircle2 } from 'lucide-react';
import i18n from '@/i18n';
import { formatNumber } from '@/utils/format';

const apiAdapter = createCrudPageAdapter(mesApi.equipmentOee, {
  itemsField: 'records',
});
const getOEEColor = (value: number | undefined | null) => {
  if (value == null || isNaN(value)) return 'primary';
  if (value >= 85) return 'success';
  if (value >= 70) return 'warning';
  return 'error';
};
const getOEEColorHex = (value: number | undefined | null) => {
  if (value == null || isNaN(value)) return 'text.primary';
  if (value >= 85) return 'var(--success-text)';
  if (value >= 70) return 'var(--warning-text)';
  return 'var(--error-text)';
};
const EquipmentOEEPage: React.FC = () => {
  const theme = useTheme();
  const { data: statistics } = useQuery({
    queryKey: QUERY_KEYS.MES.EQUIPMENT_OEE_STATISTICS,
    queryFn: async () => {
      const response = await mesApi.equipmentOee.getStatistics();
      if (response.success && response.data) {
        return response.data;
      }
      return null;
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  const renderDetailContent = (row: Record<string, unknown>) => {
    const record = row as unknown as OeeRecord;
    return (
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3, pt: 1 }}>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
            gap: 2,
          }}
        >
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k0')}
            </InputLabel>
            <Box
              component='span'
              sx={{ fontWeight: 500 }}
            >
              {record.equipment_code}
            </Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k1')}
            </InputLabel>
            <Box component='span'>{record.equipment_name}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k2')}
            </InputLabel>
            <Box component='span'>{new Date(record.record_date).toLocaleDateString('zh-CN')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k3')}
            </InputLabel>
            <Box component='span'>{record.shift || '-'}</Box>
          </Box>
        </Box>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: 'repeat(4, 1fr)' },
            gap: 2,
          }}
        >
          <Box
            sx={{
              p: 2,
              bgcolor: 'primary.100',
              borderRadius: 'var(--radius-lg, 12px)',
              textAlign: 'center',
            }}
          >
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', mb: 0.5 }}
            >
              {i18n.t('pages.equipment_oee_page.oee_0')}
            </Typography>
            <Typography
              variant='h5'
              sx={{
                fontWeight: 700,
                color: getOEEColorHex(record.oee),
              }}
            >
              {`${formatNumber(record.oee, 1)}%`}
            </Typography>
          </Box>
          <Box
            sx={{
              p: 2,
              bgcolor: theme.palette.success[100],
              borderRadius: 'var(--radius-lg, 12px)',
              textAlign: 'center',
            }}
          >
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', mb: 0.5 }}
            >
              {i18n.t('pages.equipment_oee_page.k1')}
            </Typography>
            <Typography
              variant='h5'
              sx={{ fontWeight: 700, color: 'var(--success-text)' }}
            >
              {`${formatNumber(record.availability, 1)}%`}
            </Typography>
          </Box>
          <Box
            sx={{
              p: 2,
              bgcolor: 'warning.100',
              borderRadius: 'var(--radius-lg, 12px)',
              textAlign: 'center',
            }}
          >
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', mb: 0.5 }}
            >
              {i18n.t('pages.equipment_oee_page.k2')}
            </Typography>
            <Typography
              variant='h5'
              sx={{ fontWeight: 700, color: 'var(--warning-text)' }}
            >
              {`${formatNumber(record.performance, 1)}%`}
            </Typography>
          </Box>
          <Box
            sx={{
              p: 2,
              bgcolor: theme.palette.secondary[100],
              borderRadius: 'var(--radius-lg, 12px)',
              textAlign: 'center',
            }}
          >
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', mb: 0.5 }}
            >
              {i18n.t('pages.equipment_oee_page.k3')}
            </Typography>
            <Typography
              variant='h5'
              sx={{ fontWeight: 700, color: 'var(--accent-secondary-text)' }}
            >
              {`${formatNumber(record.quality, 1)}%`}
            </Typography>
          </Box>
        </Box>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
            gap: 2,
          }}
        >
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k4')}
            </InputLabel>
            <Box component='span'>{i18n.t('pages.equipment_oee_page.k0')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k5')}
            </InputLabel>
            <Box component='span'>{i18n.t('pages.equipment_oee_page.recordruntime_1')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k6')}
            </InputLabel>
            <Box component='span'>{i18n.t('pages.equipment_oee_page.recorddowntime_2')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k7')}
            </InputLabel>
            <Box component='span'>{i18n.t('pages.equipment_oee_page.k3')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k8')}
            </InputLabel>
            <Box component='span'>{i18n.t('pages.equipment_oee_page.k4')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k9')}
            </InputLabel>
            <Box
              component='span'
              sx={{ color: 'success.700' }}
            >
              {record.good_count} {i18n.t('pages.equipment_oee_page.k0')}
            </Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k10')}
            </InputLabel>
            <Box
              component='span'
              sx={{ color: 'error.700' }}
            >
              {record.reject_count} {i18n.t('pages.equipment_oee_page.k1')}
            </Box>
          </Box>
        </Box>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
            gap: 2,
          }}
        >
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k11')}
            </InputLabel>
            <Box component='span'>{new Date(record.created_at).toLocaleString('zh-CN')}</Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
            >
              {i18n.t('mes.equipment_oee_page.k12')}
            </InputLabel>
            <Box component='span'>{new Date(record.updated_at).toLocaleString('zh-CN')}</Box>
          </Box>
        </Box>
      </Box>
    );
  };
  const statsContent = (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Box sx={{ p: 2, bgcolor: 'primary.100', borderRadius: 'var(--radius-lg, 12px)' }}>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <Activity
            size={18}
            sx={{ color: 'primary.700' }}
          />
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.equipment_oee_page.oee_4')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{
            fontWeight: 700,
            color: statistics ? getOEEColorHex(statistics.avg_oee) : 'text.primary',
          }}
        >
          {statistics ? `${formatNumber(statistics.avg_oee, 1)}%` : '-'}
        </Typography>
        <LinearProgress
          variant='determinate'
          value={statistics?.avg_oee || 0}
          sx={{ mt: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
          color={statistics ? getOEEColor(statistics.avg_oee) : 'primary'}
        />
      </Box>
      <Box
        sx={{ p: 2, bgcolor: theme.palette.success[100], borderRadius: 'var(--radius-lg, 12px)' }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <Gauge
            size={18}
            sx={{ color: 'var(--success-text)' }}
          />
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.equipment_oee_page.k5')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--success-text)' }}
        >
          {statistics ? `${formatNumber(statistics.avg_availability, 1)}%` : '-'}
        </Typography>
        <LinearProgress
          variant='determinate'
          value={statistics?.avg_availability || 0}
          sx={{ mt: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
          color='success'
        />
      </Box>
      <Box sx={{ p: 2, bgcolor: 'warning.100', borderRadius: 'var(--radius-lg, 12px)' }}>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <TrendingUp
            size={18}
            sx={{ color: 'var(--warning-text)' }}
          />
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.equipment_oee_page.k6')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--warning-text)' }}
        >
          {statistics ? `${formatNumber(statistics.avg_performance, 1)}%` : '-'}
        </Typography>
        <LinearProgress
          variant='determinate'
          value={statistics?.avg_performance || 0}
          sx={{ mt: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
          color='warning'
        />
      </Box>
      <Box
        sx={{ p: 2, bgcolor: theme.palette.secondary[100], borderRadius: 'var(--radius-lg, 12px)' }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <CheckCircle2
            size={18}
            sx={{ color: 'var(--accent-secondary-text)' }}
          />
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.equipment_oee_page.k7')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--accent-secondary-text)' }}
        >
          {statistics ? `${formatNumber(statistics.avg_quality, 1)}%` : '-'}
        </Typography>
        <LinearProgress
          variant='determinate'
          value={statistics?.avg_quality || 0}
          sx={{ mt: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
          color='primary'
        />
      </Box>
    </Box>
  );
  return (
    <PageContainer
      autoTitle
      autoBreadcrumbs
      headerProps={{
        pageIcon: <Gauge className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.primary.main} 0%, ${theme.palette.primary.dark} 100%)`,
      }}
    >
      <CrudPage
        schema={equipmentOeeSchema}
        apiAdapter={apiAdapter as CrudApiAdapter}
        breadcrumbs={[{ label: 'MES' }, { label: i18n.t('mes.equipment_oee_page.oee_13') }]}
        detailMaxWidth='md'
        detailContent={renderDetailContent}
        headerContent={statsContent}
      />
    </PageContainer>
  );
};
export default EquipmentOEEPage;
