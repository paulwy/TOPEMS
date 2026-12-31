import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import React, { useState, useEffect, useMemo, useCallback } from 'react';
import styles from './EhsHazardDetailPage.module.css';
import { apiLogger } from '@/utils/logger';
import { useParams } from 'react-router-dom';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { AlertTriangle, MapPin, Users, Shield, Clock, Plus, Trash2 } from 'lucide-react';
import {
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  TextField,
  Chip,
  Box,
  Typography,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  Button,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { DataTable } from '@/components/common/DataTable';
import type { ColumnDef } from '@tanstack/react-table';
import { ehsApi } from '@/api/ehs';
import type { Hazard, RiskAssessment, ControlMeasure, SafetyHazard } from '@/api/ehs';
import { EHSStatusBadge, EHSMeasureTypeBadge, calculateRiskLevel } from '@/components/ehs';
import { useNotification } from '@/hooks/useNotification';
import { DetailPageTemplate, type TabConfig } from '@/components/templates';
import { ConfirmDialog } from '@topems/shared-components';
import { EHS_PATHS } from '@/module-configs/ehs/config';

import { useTranslation } from 'react-i18next';

interface ControlFormData {
  measure_type: 'engineering' | 'administrative' | 'ppe';
  description: string;
  responsible: string;
  deadline: string;
}

const assessmentColumns: ColumnDef<RiskAssessment>[] = [
  {
    accessorKey: 'assessment_date',
    header: i18n.t('ehs.ehs_hazard_detail_page.date'),
    cell: ({ row }) => (
      <span>
        {row.original.assessment_date
          ? new Date(row.original.assessment_date).toLocaleDateString('zh-CN')
          : '-'}
      </span>
    ),
  },
  {
    accessorKey: 'assessor',
    header: i18n.t('ehs.ehs_hazard_detail_page.evaluator'),
    cell: ({ row }) => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
        <Box
          component={Users}
          sx={{ fontSize: designTokens.typography.fontSize.base }}
        />
        <span>{row.original.assessor || '-'}</span>
      </Box>
    ),
  },
  {
    accessorKey: 'risklevel',
    header: i18n.t('ehs.ehs_hazard_detail_page.risk_level'),
    cell: ({ row }) => {
      const riskResult = calculateRiskLevel(
        row.original.severity || 'medium',
        row.original.likelihood || 'medium'
      );
      const colorMap: Record<string, { bg: string; color: string }> = {
        [i18n.t('pages.ehs_hazard_detail_page.k0')]: { bg: 'error.50', color: 'error.700' },
        [i18n.t('pages.ehs_hazard_detail_page.k1')]: {
          bg: 'warning.100',
          color: 'var(--warning-600)',
        },
        [i18n.t('pages.ehs_hazard_detail_page.k2')]: {
          bg: 'success.50',
          color: 'success.700',
        },
      };
      const colors = colorMap[
        `${riskResult.level}${i18n.t('pages.ehs_hazard_detail_page.k0')}`
      ] || {
        bg: 'grey.100',
        color: 'text.secondary',
      };
      return (
        <Chip
          label={`${riskResult.level}${i18n.t('pages.ehs_hazard_detail_page.k1')}`}
          size='small'
          sx={{ backgroundColor: colors.bg, color: colors.color }}
        />
      );
    },
  },
  {
    accessorKey: 'recommendations',
    header: i18n.t('ehs.ehs_hazard_detail_page.rectification_suggestions'),
  },
];

const EhsHazardDetailPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const { id } = useParams<{ id: string }>();
  const queryClient = useQueryClient();
  const { success, error } = useNotification();

  const [showEditModal, setShowEditModal] = useState(false);
  const [showControlModal, setShowControlModal] = useState(false);
  const [formData, setFormData] = useState({
    name: '',
    description: '',
    category: '',
    location: '',
    severity: 'medium' as 'high' | 'medium' | 'low',
    exposure: 'medium' as 'high' | 'medium' | 'low',
    likelihood: 'medium' as 'high' | 'medium' | 'low',
    status: 'active' as 'active' | 'controlled' | 'eliminated' | 'archived',
  });
  const [controlFormData, setControlFormData] = useState<ControlFormData>({
    measure_type: 'engineering',
    description: '',
    responsible: '',
    deadline: '',
  });
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [deletingMeasureId, setDeletingMeasureId] = useState<string | null>(null);

  const {
    data: hazard,
    isPending: hazardLoading,
    error: hazardQueryError,
  } = useQuery({
    queryKey: QUERY_KEYS.EHS.HAZARD(id || ''),
    enabled: !!id,
    queryFn: async () => {
      const response = await ehsApi.getHazard(id!);
      if (response.success && response.data) {
        const safetyHazard = response.data as unknown as SafetyHazard;
        const hazardData: Hazard = {
          id: safetyHazard.id,
          name: safetyHazard.name,
          description: safetyHazard.description,
          category: safetyHazard.category,
          location: safetyHazard.location,
          severity: safetyHazard.level?.includes(t('ehs.ehs_hazard_detail_page.hazard_details'))
            ? 'high'
            : safetyHazard.level?.includes(t('ehs.ehs_hazard_detail_page.hazard_details_2'))
              ? 'high'
              : safetyHazard.level?.includes(t('ehs.ehs_hazard_detail_page.hazard_details_3'))
                ? 'medium'
                : 'low',
          exposure: 'medium',
          likelihood: 'medium',
          status:
            safetyHazard.status === 'identified'
              ? 'active'
              : safetyHazard.status === 'controlled'
                ? 'controlled'
                : safetyHazard.status === 'eliminated'
                  ? 'eliminated'
                  : 'archived',
          created_at: safetyHazard.created_at,
          updated_at: safetyHazard.updated_at,
        };
        return hazardData;
      }
      throw new Error(response.message || t('ehs.ehs_hazard_detail_page.detail'));
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const { data: assessmentsData } = useQuery({
    queryKey: QUERY_KEYS.EHS.HAZARD_RISK_ASSESSMENTS(id || ''),
    enabled: !!id,
    queryFn: async () => {
      const response = await ehsApi.listRiskAssessments(id!);
      if (response.success && response.data) {
        const data = response.data as unknown as Record<string, unknown>;
        return Array.isArray(data) ? data : data.data || data.assessments || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  const assessments = useMemo(() => (assessmentsData as RiskAssessment[]) || [], [assessmentsData]);

  const { data: controlsData } = useQuery({
    queryKey: QUERY_KEYS.EHS.HAZARD_CONTROL_MEASURES(id || ''),
    enabled: !!id,
    queryFn: async () => {
      const response = await ehsApi.listControlMeasures(id!);
      if (response.success && response.data) {
        const data = response.data as unknown as Record<string, unknown>;
        return Array.isArray(data) ? data : data.data || data.measures || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  const controls = useMemo(() => (controlsData as ControlMeasure[]) || [], [controlsData]);

  const loading = hazardLoading;
  const errorMessage = hazardQueryError ? t('ehs.ehs_hazard_detail_page.detail') : undefined;

  useEffect(() => {
    if (hazard) {
      setFormData({
        name: hazard.name || '',
        description: hazard.description || '',
        category: hazard.category || '',
        location: hazard.location || '',
        severity: hazard.severity || 'medium',
        exposure: hazard.exposure || 'medium',
        likelihood: hazard.likelihood || 'medium',
        status: hazard.status || 'active',
      });
    }
  }, [hazard]);

  const getStatusBadge = (status: string) => {
    return (
      <EHSStatusBadge
        status={status}
        type='hazard'
      />
    );
  };

  const updateHazardMutation = useMutation({
    mutationFn: (variables: { id: string; data: Parameters<typeof ehsApi.updateHazard>[1] }) =>
      ehsApi.updateHazard(variables.id, variables.data),
    onSuccess: () => {
      success(t('ehs.ehs_hazard_detail_page.update'));
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.EHS.HAZARD(id || ''),
        exact: false,
        refetchType: 'active',
      });
      setShowEditModal(false);
    },
    onError: (err: unknown) => {
      apiLogger.error(t('ehs.ehs_hazard_detail_page.update_1'), err);
      error(t('ehs.ehs_hazard_detail_page.update_2'));
    },
  });

  const handleUpdateHazard = () => {
    if (!hazard) return;
    if (!formData.name.trim()) {
      error(t('ehs.ehs_hazard_detail_page.please_input'));
      return;
    }
    updateHazardMutation.mutate({
      id: hazard.id,
      data: {
        name: formData.name,
        description: formData.description,
        category: formData.category,
        location: formData.location,
        level:
          formData.severity === 'high'
            ? t('ehs.ehs_hazard_detail_page.hazard_details')
            : formData.severity === 'medium'
              ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
              : t('ehs.ehs_hazard_detail_page.low'),
        status: formData.status,
      },
    });
  };

  const createControlMutation = useMutation({
    mutationFn: (variables: {
      hazardId: string;
      data: Parameters<typeof ehsApi.createControlMeasure>[1];
    }) => ehsApi.createControlMeasure(variables.hazardId, variables.data),
    onSuccess: () => {
      success(t('ehs.ehs_hazard_detail_page.success'));
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.EHS.HAZARD_CONTROL_MEASURES(id || ''),
        exact: false,
        refetchType: 'active',
      });
      setShowControlModal(false);
      setControlFormData({
        measure_type: 'engineering',
        description: '',
        responsible: '',
        deadline: '',
      });
    },
    onError: (err: unknown) => {
      apiLogger.error(t('ehs.ehs_hazard_detail_page.fail'), err);
      error(t('ehs.ehs_hazard_detail_page.fail_1'));
    },
  });

  const handleAddControl = () => {
    if (!hazard) return;
    if (!controlFormData.description.trim()) {
      error(t('ehs.ehs_hazard_detail_page.please_input_1'));
      return;
    }
    createControlMutation.mutate({
      hazardId: hazard.id,
      data: {
        measure_type: controlFormData.measure_type,
        description: controlFormData.description,
        responsible: controlFormData.responsible || null,
        deadline: controlFormData.deadline || null,
        status: 'pending',
      },
    });
  };

  const handleDeleteControl = useCallback((measureId: string) => {
    setDeletingMeasureId(measureId);
    setDeleteDialogOpen(true);
  }, []);

  const deleteControlMutation = useMutation({
    mutationFn: (variables: { hazardId: string; measureId: string }) =>
      ehsApi.deleteControlMeasure(variables.hazardId, variables.measureId),
    onSuccess: () => {
      success(t('ehs.ehs_hazard_detail_page.delete_success'));
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.EHS.HAZARD_CONTROL_MEASURES(id || ''),
        exact: false,
        refetchType: 'active',
      });
      setDeleteDialogOpen(false);
      setDeletingMeasureId(null);
    },
    onError: (err: unknown) => {
      apiLogger.error(t('ehs.ehs_hazard_detail_page.delete'), err);
      error(t('ehs.ehs_hazard_detail_page.delete_1'));
      setDeleteDialogOpen(false);
      setDeletingMeasureId(null);
    },
  });

  const confirmDeleteControl = () => {
    if (!hazard || !deletingMeasureId) return;
    deleteControlMutation.mutate({ hazardId: hazard.id, measureId: deletingMeasureId });
  };

  const controlColumns = useMemo<ColumnDef<ControlMeasure>[]>(
    () => [
      {
        accessorKey: 'measure_type',
        header: t('ehs.ehs_hazard_detail_page.type'),
        cell: ({ row }) => <EHSMeasureTypeBadge type={row.original.measure_type} />,
      },
      { accessorKey: 'description', header: t('ehs.ehs_hazard_detail_page.description') },
      {
        accessorKey: 'responsible',
        header: t('ehs.ehs_hazard_detail_page.manager'),
        cell: ({ row }) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
            <Box
              component={Users}
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            />
            <span>{row.original.responsible || '-'}</span>
          </Box>
        ),
      },
      {
        accessorKey: 'deadline',
        header: t('ehs.ehs_hazard_detail_page.completed'),
        cell: ({ row }) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
            <Box
              component={Clock}
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            />
            {row.original.deadline
              ? new Date(row.original.deadline).toLocaleDateString('zh-CN')
              : '-'}
          </Box>
        ),
      },
      {
        accessorKey: 'status',
        header: t('ehs.ehs_hazard_detail_page.status'),
        cell: ({ row }) => (
          <EHSStatusBadge
            status={row.original.status}
            type='control'
          />
        ),
      },
      {
        id: 'actions',
        header: t('ehs.ehs_hazard_detail_page.action'),
        cell: ({ row }) => (
          <Button
            variant='text'
            size='small'
            onClick={() => handleDeleteControl(row.original.id)}
            sx={{ color: 'error.700', '&:hover': { backgroundColor: 'error.50' } }}
            startIcon={
              <Box
                component={Trash2}
                sx={{ fontSize: designTokens.typography.fontSize.base }}
              />
            }
          />
        ),
      },
    ],
    [handleDeleteControl, t]
  );

  const basicInfoContent = useMemo(() => {
    if (!hazard) return null;
    const riskInfo = calculateRiskLevel(hazard.severity || 'medium', hazard.likelihood || 'medium');
    return (
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <Box
          sx={{ p: 2, border: 1, borderColor: 'divider', borderRadius: 'var(--radius-sm, 4px)' }}
        >
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600, mb: 2 }}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k3')}
          </Typography>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Box
              component={Shield}
              sx={{ fontSize: designTokens.typography.fontSize['5xl'], color: 'warning.600' }}
            />
            <Box>
              <Typography
                sx={{ color: 'warning.600', fontSize: designTokens.typography.fontSize.sm }}
              >
                {t('ehs.ehs_hazard_detail_page.k0')}
              </Typography>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize['2xl'],
                  fontWeight: 700,
                  mt: 0.5,
                  px: 2,
                  py: 1,
                  borderRadius: 'var(--radius-sm, 4px)',
                  bgcolor: riskInfo.bgColor,
                  color: riskInfo.color,
                  display: 'inline-block',
                }}
              >
                {riskInfo.level}
                {i18n.t('pages.ehs_hazard_detail_page.k0')}
              </Typography>
            </Box>
          </Box>
        </Box>

        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
          <Box>
            <Typography
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
            >
              {t('ehs.ehs_hazard_detail_page.k1')}
            </Typography>
            <Typography sx={{ color: 'text.primary', mt: 0.5 }}>
              {hazard.category || '-'}
            </Typography>
          </Box>
          <Box>
            <Typography
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
            >
              {t('ehs.ehs_hazard_detail_page.k2')}
            </Typography>
            <Typography sx={{ color: 'text.primary', mt: 0.5 }}>
              <Box
                component={MapPin}
                sx={{ fontSize: designTokens.typography.fontSize.base, mr: 0.5, display: 'inline' }}
              />
              {hazard.location || '-'}
            </Typography>
          </Box>
        </Box>

        <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 1.5 }}>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'error.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography sx={{ color: 'error.700', fontSize: designTokens.typography.fontSize.xs }}>
              {t('ehs.ehs_hazard_detail_page.k3')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: 'error.700', mt: 0.5 }}>
              {hazard.severity === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.severity === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'warning.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography
              sx={{
                color: theme.palette.yellow[600],
                fontSize: designTokens.typography.fontSize.xs,
              }}
            >
              {t('ehs.ehs_hazard_detail_page.k4')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: theme.palette.yellow[700], mt: 0.5 }}>
              {hazard.exposure === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.exposure === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'primary.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography
              sx={{ color: 'primary.700', fontSize: designTokens.typography.fontSize.xs }}
            >
              {t('ehs.ehs_hazard_detail_page.k5')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: 'primary.700', mt: 0.5 }}>
              {hazard.likelihood === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.likelihood === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
        </Box>

        <Box sx={{ pt: 2, borderTop: 1, borderColor: 'divider' }}>
          <Typography
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
          >
            {t('ehs.ehs_hazard_detail_page.k6')}
          </Typography>
          <Typography
            sx={{
              color: 'text.primary',
              mt: 0.5,
              fontSize: designTokens.typography.fontSize.sm,
              lineHeight: LINE_HEIGHT.relaxed,
            }}
          >
            {hazard.description || t('ehs.ehs_hazard_detail_page.description_1')}
          </Typography>
        </Box>
      </Box>
    );
  }, [hazard, t]);

  const assessmentsContent = useMemo(() => {
    return (
      <Box>
        <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 2 }}>
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600 }}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k4')}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('pages.ehs_hazard_detail_page.k1')} {assessments.length}{' '}
            {i18n.t('pages.ehs_hazard_detail_page.k2')}
          </Typography>
        </Box>
        {assessments.length > 0 ? (
          <DataTable
            columns={assessmentColumns}
            data={assessments}
            enablePagination={false}
          />
        ) : (
          <Box sx={{ textAlign: 'center', py: 6, color: 'text.secondary' }}>
            <Box
              component={AlertTriangle}
              sx={{ fontSize: 64, color: 'grey.400', mx: 'auto', mb: 2 }}
            />
            <Typography>{t('ehs.ehs_hazard_detail_page.k7')}</Typography>
          </Box>
        )}
      </Box>
    );
  }, [assessments, t]);

  const controlsContent = useMemo(() => {
    return (
      <Box>
        <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 2 }}>
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600 }}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k5')}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('pages.ehs_hazard_detail_page.k3')} {controls.length}{' '}
            {i18n.t('pages.ehs_hazard_detail_page.k4')}
          </Typography>
        </Box>
        {controls.length > 0 ? (
          <DataTable
            columns={controlColumns}
            data={controls}
            enablePagination={false}
          />
        ) : (
          <Box sx={{ textAlign: 'center', py: 6, color: 'text.secondary' }}>
            <Box
              component={Shield}
              sx={{ fontSize: 64, color: 'grey.400', mx: 'auto', mb: 2 }}
            />
            <Typography>{t('ehs.ehs_hazard_detail_page.k8')}</Typography>
            <Button
              variant='outlined'
              size='small'
              sx={{ mt: 2 }}
              onClick={() => setShowControlModal(true)}
              startIcon={
                <Box
                  component={Plus}
                  sx={{ fontSize: designTokens.typography.fontSize.xs }}
                />
              }
            >
              {i18n.t('pages.ehs_hazard_detail_page.k6')}
            </Button>
          </Box>
        )}
      </Box>
    );
  }, [controls, t, controlColumns]);

  const tabs = useMemo<TabConfig[]>(
    () => [
      {
        id: 'basic',
        label: t('ehs.ehs_hazard_detail_page.info'),
        content: basicInfoContent || <></>,
      },
      {
        id: 'assessments',
        label: t('ehs.ehs_hazard_detail_page.risk_assessment'),
        content: assessmentsContent,
      },
      {
        id: 'controls',
        label: t('ehs.ehs_hazard_detail_page.control_measures'),
        content: controlsContent,
      },
    ],
    [basicInfoContent, assessmentsContent, controlsContent, t]
  );

  const infoCard = useMemo(() => {
    if (!hazard) return;
    const riskInfo = calculateRiskLevel(hazard.severity || 'medium', hazard.likelihood || 'medium');
    return {
      avatar: (
        <AlertTriangle
          size={32}
          color='warning.600'
        />
      ),
      title: hazard.name,
      subtitle: getStatusBadge(hazard.status),
      tags: [hazard.category || ''],
      stats: [
        {
          label: t('ehs.ehs_hazard_detail_page.severity'),
          value:
            hazard.severity === 'high'
              ? t('ehs.ehs_hazard_detail_page.hazard_details')
              : hazard.severity === 'medium'
                ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                : t('ehs.ehs_hazard_detail_page.low'),
        },
        {
          label: t('ehs.ehs_hazard_detail_page.risk_level'),
          value: `${riskInfo.level}${i18n.t('pages.ehs_hazard_detail_page.k2')}`,
        },
      ],
    };
  }, [hazard, t]);

  return (
    <>
      <DetailPageTemplate
        title=''
        pageIcon={<AlertTriangle sx={{ width: 20, height: 20 }} />}
        pageGradient={`linear-gradient(135deg, ${theme.palette.orange[500]} 0%, ${theme.palette.orange[600]} 100%)`}
        detailItemName={hazard?.name || hazard?.id || t('ehs.ehs_hazard_detail_page.k9')}
        backHref={EHS_PATHS.hazard}
        loading={loading}
        emptyState={{ show: !loading && !hazard }}
        error={errorMessage}
        onEdit={() => setShowEditModal(true)}
        infoCard={infoCard}
        tabs={tabs}
        actions={[
          {
            label: t('ehs.ehs_hazard_detail_page.add_control_measure'),
            icon: <Plus className={styles.il1} />,
            variant: 'outlined',
            onClick: () => setShowControlModal(true),
          },
        ]}
      />

      <Dialog
        open={showEditModal}
        onClose={() => setShowEditModal(false)}
        maxWidth='lg'
        fullWidth
      >
        <DialogTitle>{t('ehs.ehs_hazard_detail_page.k10')}</DialogTitle>
        <DialogContent>
          <Box sx={{ mt: 1, display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Box>
              <Typography
                variant='body2'
                sx={{ mb: 0.5, display: 'block' }}
              >
                {i18n.t('pages.ehs_hazard_detail_page.k7')}
              </Typography>
              <TextField
                size='small'
                fullWidth
                value={formData.name}
                onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                  setFormData((prev) => ({ ...prev, name: e.target.value }))
                }
                placeholder={t('ehs.ehs_hazard_detail_page.please_input')}
              />
            </Box>
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k8')}
                </Typography>
                <TextField
                  size='small'
                  fullWidth
                  value={formData.category}
                  onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                    setFormData((prev) => ({ ...prev, category: e.target.value }))
                  }
                  placeholder={t('ehs.ehs_hazard_detail_page.please_input_2')}
                />
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k9')}
                </Typography>
                <TextField
                  size='small'
                  fullWidth
                  value={formData.location}
                  onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                    setFormData((prev) => ({ ...prev, location: e.target.value }))
                  }
                  placeholder={t('ehs.ehs_hazard_detail_page.please_input_3')}
                />
              </Box>
            </Box>
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 2 }}>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k10')}
                </Typography>
                <FormControl
                  fullWidth
                  size='small'
                >
                  <InputLabel>{t('ehs.ehs_hazard_detail_page.k11')}</InputLabel>
                  <Select
                    value={formData.severity}
                    label={t('ehs.ehs_hazard_detail_page.severity')}
                    onChange={(e) =>
                      setFormData((prev) => ({
                        ...prev,
                        severity: e.target.value as 'high' | 'medium' | 'low',
                      }))
                    }
                  >
                    <MenuItem value='high'>{i18n.t('pages.ehs_hazard_detail_page.k11')}</MenuItem>
                    <MenuItem value='medium'>{i18n.t('pages.ehs_hazard_detail_page.k12')}</MenuItem>
                    <MenuItem value='low'>{i18n.t('pages.ehs_hazard_detail_page.k13')}</MenuItem>
                  </Select>
                </FormControl>
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k14')}
                </Typography>
                <FormControl
                  fullWidth
                  size='small'
                >
                  <InputLabel>{t('ehs.ehs_hazard_detail_page.k12')}</InputLabel>
                  <Select
                    value={formData.exposure}
                    label={t('ehs.ehs_hazard_detail_page.exposure')}
                    onChange={(e) =>
                      setFormData((prev) => ({
                        ...prev,
                        exposure: e.target.value as 'high' | 'medium' | 'low',
                      }))
                    }
                  >
                    <MenuItem value='high'>{i18n.t('pages.ehs_hazard_detail_page.k15')}</MenuItem>
                    <MenuItem value='medium'>{i18n.t('pages.ehs_hazard_detail_page.k16')}</MenuItem>
                    <MenuItem value='low'>{i18n.t('pages.ehs_hazard_detail_page.k17')}</MenuItem>
                  </Select>
                </FormControl>
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k18')}
                </Typography>
                <FormControl
                  fullWidth
                  size='small'
                >
                  <InputLabel>{t('ehs.ehs_hazard_detail_page.k13')}</InputLabel>
                  <Select
                    value={formData.likelihood}
                    label={t('ehs.ehs_hazard_detail_page.likelihood')}
                    onChange={(e) =>
                      setFormData((prev) => ({
                        ...prev,
                        likelihood: e.target.value as 'high' | 'medium' | 'low',
                      }))
                    }
                  >
                    <MenuItem value='high'>{i18n.t('pages.ehs_hazard_detail_page.k19')}</MenuItem>
                    <MenuItem value='medium'>{i18n.t('pages.ehs_hazard_detail_page.k20')}</MenuItem>
                    <MenuItem value='low'>{i18n.t('pages.ehs_hazard_detail_page.k21')}</MenuItem>
                  </Select>
                </FormControl>
              </Box>
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{ mb: 0.5, display: 'block' }}
              >
                {i18n.t('pages.ehs_hazard_detail_page.k22')}
              </Typography>
              <FormControl
                fullWidth
                size='small'
              >
                <InputLabel>{t('ehs.ehs_hazard_detail_page.k14')}</InputLabel>
                <Select
                  value={formData.status}
                  label={t('ehs.ehs_hazard_detail_page.status')}
                  onChange={(e) =>
                    setFormData((prev) => ({
                      ...prev,
                      status: e.target.value as 'active' | 'controlled' | 'eliminated' | 'archived',
                    }))
                  }
                >
                  <MenuItem value='active'>{t('ehs.ehs_hazard_detail_page.k15')}</MenuItem>
                  <MenuItem value='controlled'>{t('ehs.ehs_hazard_detail_page.k16')}</MenuItem>
                  <MenuItem value='eliminated'>{t('ehs.ehs_hazard_detail_page.k17')}</MenuItem>
                  <MenuItem value='archived'>{t('ehs.ehs_hazard_detail_page.k18')}</MenuItem>
                </Select>
              </FormControl>
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{ mb: 0.5, display: 'block' }}
              >
                {i18n.t('pages.ehs_hazard_detail_page.k23')}
              </Typography>
              <TextField
                multiline
                rows={3}
                fullWidth
                value={formData.description}
                onChange={(e: React.ChangeEvent<HTMLTextAreaElement>) =>
                  setFormData((prev) => ({ ...prev, description: e.target.value }))
                }
                placeholder={t('ehs.ehs_hazard_detail_page.description_2')}
              />
            </Box>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button
            variant='outlined'
            onClick={() => setShowEditModal(false)}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k24')}
          </Button>
          <Button
            variant='contained'
            onClick={handleUpdateHazard}
            sx={{
              backgroundColor: 'warning.600',
              '&:hover': { backgroundColor: theme.palette.orange[700] },
            }}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k25')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={showControlModal}
        onClose={() => setShowControlModal(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('ehs.ehs_hazard_detail_page.k19')}</DialogTitle>
        <DialogContent>
          <Box sx={{ mt: 1, display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Box>
              <Typography
                variant='body2'
                sx={{ mb: 0.5, display: 'block' }}
              >
                {i18n.t('pages.ehs_hazard_detail_page.k26')}
              </Typography>
              <FormControl
                fullWidth
                size='small'
              >
                <InputLabel>{t('ehs.ehs_hazard_detail_page.k20')}</InputLabel>
                <Select
                  value={controlFormData.measure_type}
                  label={t('ehs.ehs_hazard_detail_page.type')}
                  onChange={(e) =>
                    setControlFormData((prev) => ({
                      ...prev,
                      measure_type: e.target.value as 'engineering' | 'administrative' | 'ppe',
                    }))
                  }
                >
                  <MenuItem value='engineering'>{t('ehs.ehs_hazard_detail_page.k21')}</MenuItem>
                  <MenuItem value='administrative'>{t('ehs.ehs_hazard_detail_page.k22')}</MenuItem>
                  <MenuItem value='ppe'>{t('ehs.ehs_hazard_detail_page.k23')}</MenuItem>
                </Select>
              </FormControl>
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{ mb: 0.5, display: 'block' }}
              >
                {i18n.t('pages.ehs_hazard_detail_page.k27')}
              </Typography>
              <TextField
                multiline
                rows={3}
                fullWidth
                value={controlFormData.description}
                onChange={(e: React.ChangeEvent<HTMLTextAreaElement>) =>
                  setControlFormData((prev) => ({ ...prev, description: e.target.value }))
                }
                placeholder={t('ehs.ehs_hazard_detail_page.description_3')}
              />
            </Box>
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k28')}
                </Typography>
                <TextField
                  size='small'
                  fullWidth
                  value={controlFormData.responsible}
                  onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                    setControlFormData((prev) => ({ ...prev, responsible: e.target.value }))
                  }
                  placeholder={t('ehs.ehs_hazard_detail_page.manager_1')}
                />
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ mb: 0.5, display: 'block' }}
                >
                  {i18n.t('pages.ehs_hazard_detail_page.k29')}
                </Typography>
                <TextField
                  type='date'
                  size='small'
                  fullWidth
                  value={controlFormData.deadline}
                  onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                    setControlFormData((prev) => ({ ...prev, deadline: e.target.value }))
                  }
                />
              </Box>
            </Box>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button
            variant='outlined'
            onClick={() => setShowControlModal(false)}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k30')}
          </Button>
          <Button
            variant='contained'
            onClick={handleAddControl}
            sx={{
              backgroundColor: 'warning.600',
              '&:hover': { backgroundColor: theme.palette.orange[700] },
            }}
          >
            {i18n.t('pages.ehs_hazard_detail_page.k31')}
          </Button>
        </DialogActions>
      </Dialog>

      <ConfirmDialog
        isOpen={deleteDialogOpen}
        onClose={() => {
          setDeleteDialogOpen(false);
          setDeletingMeasureId(null);
        }}
        onConfirm={confirmDeleteControl}
        title={t('ehs.ehs_hazard_detail_page.confirm_delete')}
        message={t('ehs.ehs_hazard_detail_page.confirm')}
        danger
      />
    </>
  );
};

export default EhsHazardDetailPage;
