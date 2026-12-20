import React, { useMemo, useState } from 'react';
import styles from './EhsOccupationalDiseasePage.module.css';
import { Box, Card, CardContent, Typography, Chip, useTheme, Tabs, Tab } from '@mui/material';
import { HeartPulse, CalendarCheck, AlertCircle, ClipboardList, ShieldCheck } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import {
  occupationalDiseaseSchema,
  hazardFactorSchema,
  hazardDetectionRecordSchema,
  protectionMeasureSchema,
} from '@/schemas/ehs';
import { ehsApi } from '@/api/ehs';
import type {
  OccupationalDiseaseCase,
  CreateOccupationalDiseaseCaseRequest,
  UpdateOccupationalDiseaseCaseRequest,
  HazardFactor,
  CreateHazardFactorRequest,
  UpdateHazardFactorRequest,
  HazardDetectionRecord,
  CreateHazardDetectionRecordRequest,
  UpdateHazardDetectionRecordRequest,
  ProtectionMeasure,
  CreateProtectionMeasureRequest,
  UpdateProtectionMeasureRequest,
} from '@/api/ehs';
import { PageContainer } from '@/components/common';
import { designTokens } from '@/theme/tokens';

import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

const occupationalDiseaseCaseApi = {
  list: ehsApi.occupationalDiseases.listOccupationalDiseaseCases,
  create: ehsApi.occupationalDiseases.createOccupationalDiseaseCase,
  update: ehsApi.occupationalDiseases.updateOccupationalDiseaseCase,
  delete: ehsApi.occupationalDiseases.deleteOccupationalDiseaseCase,
};

const baseAdapter = createCrudPageAdapter<
  OccupationalDiseaseCase,
  CreateOccupationalDiseaseCaseRequest,
  UpdateOccupationalDiseaseCaseRequest
>(occupationalDiseaseCaseApi);

const occupationalDiseaseAdapter: CrudApiAdapter<OccupationalDiseaseCase> = {
  list: baseAdapter.list as unknown as CrudApiAdapter<OccupationalDiseaseCase>['list'],
  create: baseAdapter.create as unknown as CrudApiAdapter<OccupationalDiseaseCase>['create'],
  update: baseAdapter.update as unknown as CrudApiAdapter<OccupationalDiseaseCase>['update'],
  delete: baseAdapter.delete,
};

const hazardFactorBase = createCrudPageAdapter<
  HazardFactor,
  CreateHazardFactorRequest,
  UpdateHazardFactorRequest
>({
  list: ehsApi.occupationalDiseases.listHazardFactors,
  create: ehsApi.occupationalDiseases.createHazardFactor,
  update: ehsApi.occupationalDiseases.updateHazardFactor,
  delete: ehsApi.occupationalDiseases.deleteHazardFactor,
});

const hazardFactorAdapter: CrudApiAdapter<HazardFactor> = {
  list: hazardFactorBase.list as unknown as CrudApiAdapter<HazardFactor>['list'],
  create: hazardFactorBase.create as unknown as CrudApiAdapter<HazardFactor>['create'],
  update: hazardFactorBase.update as unknown as CrudApiAdapter<HazardFactor>['update'],
  delete: hazardFactorBase.delete,
};

const hazardDetectionBase = createCrudPageAdapter<
  HazardDetectionRecord,
  CreateHazardDetectionRecordRequest,
  UpdateHazardDetectionRecordRequest
>({
  list: ehsApi.occupationalDiseases.listHazardDetectionRecords,
  create: ehsApi.occupationalDiseases.createHazardDetectionRecord,
  update: ehsApi.occupationalDiseases.updateHazardDetectionRecord,
  delete: ehsApi.occupationalDiseases.deleteHazardDetectionRecord,
});

const hazardDetectionAdapter: CrudApiAdapter<HazardDetectionRecord> = {
  list: hazardDetectionBase.list as unknown as CrudApiAdapter<HazardDetectionRecord>['list'],
  create: hazardDetectionBase.create as unknown as CrudApiAdapter<HazardDetectionRecord>['create'],
  update: hazardDetectionBase.update as unknown as CrudApiAdapter<HazardDetectionRecord>['update'],
  delete: hazardDetectionBase.delete,
};

const protectionMeasureBase = createCrudPageAdapter<
  ProtectionMeasure,
  CreateProtectionMeasureRequest,
  UpdateProtectionMeasureRequest
>({
  list: ehsApi.occupationalDiseases.listProtectionMeasures,
  create: ehsApi.occupationalDiseases.createProtectionMeasure,
  update: ehsApi.occupationalDiseases.updateProtectionMeasure,
  delete: ehsApi.occupationalDiseases.deleteProtectionMeasure,
});

const protectionMeasureAdapter: CrudApiAdapter<ProtectionMeasure> = {
  list: protectionMeasureBase.list as unknown as CrudApiAdapter<ProtectionMeasure>['list'],
  create: protectionMeasureBase.create as unknown as CrudApiAdapter<ProtectionMeasure>['create'],
  update: protectionMeasureBase.update as unknown as CrudApiAdapter<ProtectionMeasure>['update'],
  delete: protectionMeasureBase.delete,
};

const statusColorMap: Record<string, { bg: string; color: string }> = {
  suspected: { bg: 'warning.50', color: 'warning.700' },
  confirmed: { bg: 'error.50', color: 'error.700' },
  recovered: { bg: 'success.50', color: 'success.700' },
  chronic: { bg: 'info.50', color: 'info.700' },
  deceased: { bg: 'grey.100', color: 'text.secondary' },
};

const statusLabelMap: Record<string, string> = {
  suspected: i18n.t('ehs.ehs_occupational_disease_page.k0'),
  confirmed: i18n.t('ehs.ehs_occupational_disease_page.k1'),
  recovered: i18n.t('ehs.ehs_occupational_disease_page.k2'),
  chronic: i18n.t('ehs.ehs_occupational_disease_page.k3'),
  deceased: i18n.t('ehs.ehs_occupational_disease_page.k4'),
};

const severityColorMap: Record<string, { bg: string; color: string }> = {
  mild: { bg: 'success.50', color: 'success.700' },
  moderate: { bg: 'warning.50', color: 'warning.700' },
  severe: { bg: 'error.50', color: 'error.700' },
  fatal: { bg: 'error.50', color: 'error.700' },
};

const severityLabelMap: Record<string, string> = {
  mild: i18n.t('ehs.ehs_occupational_disease_page.k5'),
  moderate: i18n.t('ehs.ehs_occupational_disease_page.k6'),
  severe: i18n.t('ehs.ehs_occupational_disease_page.k7'),
  fatal: i18n.t('ehs.ehs_occupational_disease_page.k8'),
};

function extractListData(response: unknown): OccupationalDiseaseCase[] {
  if (!response || typeof response !== 'object') return [];
  const obj = response as Record<string, unknown>;
  const data = obj.data;
  if (!data) return [];
  if (Array.isArray(data)) return data as OccupationalDiseaseCase[];
  if (typeof data === 'object') {
    const d = data as Record<string, unknown>;
    if (Array.isArray(d.items)) return d.items as OccupationalDiseaseCase[];
    if (Array.isArray(d.data)) return d.data as OccupationalDiseaseCase[];
  }
  return [];
}

const EhsOccupationalDiseasePage: React.FC = () => {
  const theme = useTheme();
  const [tab, setTab] = useState(0);
  const { data: casesResp } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.EHS_OCCUPATIONALDISEASES_STATS_BASE,
    queryFn: async () =>
      ehsApi.occupationalDiseases.listOccupationalDiseaseCases({ page_size: 500 }),

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const stats = useMemo(() => {
    const cases = extractListData(casesResp);
    return {
      total: cases.length,
      thisMonth: cases.filter((c) => {
        if (!c.created_at) return false;
        const d = new Date(c.created_at);
        const now = new Date();
        return d.getMonth() === now.getMonth() && d.getFullYear() === now.getFullYear();
      }).length,
      suspected: cases.filter((c) => c.status === 'suspected').length,
      confirmed: cases.filter((c) => c.status === 'confirmed').length,
    };
  }, [casesResp]);

  const headerContent = () => (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Card sx={{ bgcolor: 'error.50' }}>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'error.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <HeartPulse sx={{ width: 20, height: 20, color: 'error.main' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_occupational_disease_page.k0')}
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
                bgcolor: 'primary.100',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <CalendarCheck sx={{ width: 20, height: 20, color: 'primary.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_occupational_disease_page.k1')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.thisMonth}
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
                bgcolor: 'warning.100',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <AlertCircle sx={{ width: 20, height: 20, color: theme.palette.yellow[600] }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_occupational_disease_page.k2')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.suspected}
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
                bgcolor: 'error.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <ClipboardList sx={{ width: 20, height: 20, color: 'error.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('pages.ehs_occupational_disease_page.k3')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stats.confirmed}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
    </Box>
  );

  const detailContent = (row: Record<string, unknown>) => {
    const caseRow = row as unknown as OccupationalDiseaseCase;
    const statusColors = statusColorMap[caseRow.status] || {
      bg: 'grey.100',
      color: 'text.secondary',
    };
    const statusLabel = statusLabelMap[caseRow.status] || caseRow.status;
    const severityColors = severityColorMap[caseRow.severity] || {
      bg: 'grey.100',
      color: 'text.secondary',
    };
    const severityLabel = severityLabelMap[caseRow.severity] || caseRow.severity;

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
            {i18n.t('pages.ehs_occupational_disease_page.k4')}
          </Box>
          <Box sx={{ fontWeight: 500, fontFamily: 'monospace' }}>{caseRow.case_no || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k5')}
          </Box>
          <Box sx={{ fontWeight: 500 }}>{caseRow.employee_name}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k6')}
          </Box>
          <Box>{caseRow.employee_id || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k7')}
          </Box>
          <Box>{caseRow.department || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k8')}
          </Box>
          <Box>{caseRow.hazard_factor || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k9')}
          </Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
            <CalendarCheck className={styles.il1} />
            {caseRow.diagnosis_date
              ? new Date(caseRow.diagnosis_date).toLocaleDateString('zh-CN')
              : '-'}
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k10')}
          </Box>
          <Box>{caseRow.disease_name || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k11')}
          </Box>
          <Box>{caseRow.disease_type || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k12')}
          </Box>
          <Box>{caseRow.diagnosis_hospital || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k13')}
          </Box>
          <Box sx={{ mt: 0.5 }}>
            <Chip
              label={severityLabel}
              size='small'
              sx={{
                backgroundColor: severityColors.bg,
                color: severityColors.color,
                fontWeight: 500,
              }}
            />
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.ehs_occupational_disease_page.k14')}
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
            {i18n.t('pages.ehs_occupational_disease_page.k15')}
          </Box>
          <Box>{caseRow.treatment || '-'}</Box>
        </Box>
      </Box>
    );
  };

  return (
    <PageContainer
      headerProps={{
        pageIcon: <HeartPulse sx={{ width: 20, height: 20 }} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.error.main} 0%, ${theme.palette.error[600]} 100%)`,
      }}
      maxWidth='xl'
    >
      <Tabs
        value={tab}
        onChange={(_, v) => setTab(v)}
        sx={{ mb: 3, borderBottom: 1, borderColor: 'divider' }}
      >
        <Tab
          sx={{ textTransform: 'none', fontWeight: 600 }}
          icon={<HeartPulse className={styles.il1} />}
          iconPosition='start'
          label={i18n.t('ehs.ehs_occupational_disease_page.k9')}
        />
        <Tab
          sx={{ textTransform: 'none', fontWeight: 600 }}
          icon={<AlertCircle className={styles.il2} />}
          iconPosition='start'
          label={i18n.t('ehs.hazard_factor.k0')}
        />
        <Tab
          sx={{ textTransform: 'none', fontWeight: 600 }}
          icon={<ClipboardList className={styles.il3} />}
          iconPosition='start'
          label={i18n.t('ehs.hazard_detection.k0')}
        />
        <Tab
          sx={{ textTransform: 'none', fontWeight: 600 }}
          icon={<ShieldCheck className={styles.il4} />}
          iconPosition='start'
          label={i18n.t('ehs.protection_measure.k0')}
        />
      </Tabs>

      {tab === 0 && (
        <CrudPage
          schema={occupationalDiseaseSchema}
          apiAdapter={occupationalDiseaseAdapter}
          breadcrumbs={[
            { label: 'EHS' },
            { label: i18n.t('ehs.ehs_occupational_disease_page.k9') },
          ]}
          headerContent={headerContent}
          detailContent={detailContent}
          detailMaxWidth='md'
        />
      )}
      {tab === 1 && (
        <CrudPage
          schema={hazardFactorSchema}
          apiAdapter={hazardFactorAdapter}
          breadcrumbs={[{ label: 'EHS' }, { label: i18n.t('ehs.hazard_factor.k0') }]}
          detailMaxWidth='md'
        />
      )}
      {tab === 2 && (
        <CrudPage
          schema={hazardDetectionRecordSchema}
          apiAdapter={hazardDetectionAdapter}
          breadcrumbs={[{ label: 'EHS' }, { label: i18n.t('ehs.hazard_detection.k0') }]}
          detailMaxWidth='md'
        />
      )}
      {tab === 3 && (
        <CrudPage
          schema={protectionMeasureSchema}
          apiAdapter={protectionMeasureAdapter}
          breadcrumbs={[{ label: 'EHS' }, { label: i18n.t('ehs.protection_measure.k0') }]}
          detailMaxWidth='md'
        />
      )}
    </PageContainer>
  );
};

export default EhsOccupationalDiseasePage;
