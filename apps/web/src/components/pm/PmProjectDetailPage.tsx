import React, { useMemo, useState } from 'react';
import { Edit, DollarSign, FileText, TrendingUp } from 'lucide-react';
import { useNavigate, useParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import {
  Box,
  Typography,
  Card,
  CardContent,
  CardHeader,
  LinearProgress,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
} from '@mui/material';

import GanttChart from '@/components/pm/GanttChart';
import { pmApi, settlementApi } from '@/api/pm';
import type {
  ProjectPhase,
  ProjectMilestone,
  GanttPhase,
  GanttMilestone,
  Settlement,
  SettlementItem,
  SettlementAdjustment,
} from '@/api/pm';
import { DetailPageTemplate, type TabConfig, type SectionConfig } from '@/components/templates';
import { ActionButton, StatusBadge, PageContainer } from '@/components/common';
import { designTokens } from '@/theme/tokens';
import { PM_PATHS } from '@/module-configs/pm/config';
import { useQuery, useQueryClient } from '@tanstack/react-query';

import { QUERY_KEYS } from '@/lib/reactQuery';
import { formatNumber, formatMoney } from '@/utils/format';

const getStatusLabels = (): Record<string, string> => ({
  active: i18n.t('pm.pm_project_detail_page.k0'),
  completed: i18n.t('pm.pm_project_detail_page.k1'),
  pending: i18n.t('pm.pm_project_detail_page.k2'),
  approved: i18n.t('pm.pm_project_detail_page.k3'),
  cancelled: i18n.t('pm.pm_project_detail_page.k4'),
  draft: i18n.t('pm.pm_project_detail_page.k5'),
});

const getRiskLabels = (): Record<string, string> => ({
  high: i18n.t('pm.pm_project_detail_page.k6'),
  medium: i18n.t('pm.pm_project_detail_page.k7'),
  low: i18n.t('pm.pm_project_detail_page.k8'),
});

const PmProjectDetailPage: React.FC = () => {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation();

  const projectQuery = useQuery({
    queryKey: QUERY_KEYS.PM.PROJECT(id || ''),
    queryFn: () => pmApi.projects.get(id || ''),
    enabled: !!id,
    staleTime: 5 * 60 * 1000,
    gcTime: 10 * 60 * 1000,
  });

  const phasesQuery = useQuery({
    queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'phases'],
    queryFn: () => pmApi.phases.list(id || ''),
    enabled: !!id,
    staleTime: 5 * 60 * 1000,
    gcTime: 10 * 60 * 1000,
  });

  const milestonesQuery = useQuery({
    queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'milestones'],
    queryFn: () => pmApi.milestones.list(id || ''),
    enabled: !!id,
    staleTime: 5 * 60 * 1000,
    gcTime: 10 * 60 * 1000,
  });

  const [selectedSettlementId, setSelectedSettlementId] = useState<string | null>(null);

  const settlementsQuery = useQuery({
    queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'settlements'],
    queryFn: () => settlementApi.list(id || ''),
    enabled: !!id,
    staleTime: 5 * 60 * 1000,
    gcTime: 10 * 60 * 1000,
  });

  const settlementItemsQuery = useQuery({
    queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'settlement_items', selectedSettlementId],
    queryFn: () => settlementApi.items(selectedSettlementId || ''),
    enabled: !!selectedSettlementId,
    staleTime: 5 * 60 * 1000,
  });

  const settlementAdjustmentsQuery = useQuery({
    queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'settlement_adjustments', selectedSettlementId],
    queryFn: () => settlementApi.adjustments(selectedSettlementId || ''),
    enabled: !!selectedSettlementId,
    staleTime: 5 * 60 * 1000,
  });

  const project =
    projectQuery.data?.success && projectQuery.data.data ? projectQuery.data.data : null;
  const phases = useMemo(
    () =>
      phasesQuery.data?.success && phasesQuery.data.data
        ? phasesQuery.data.data.phases || phasesQuery.data.data || []
        : [],
    [phasesQuery.data]
  );
  const milestones = useMemo(
    () =>
      milestonesQuery.data?.success && milestonesQuery.data.data
        ? milestonesQuery.data.data.milestones || milestonesQuery.data.data || []
        : [],
    [milestonesQuery.data]
  );
  const loading = projectQuery.isLoading || phasesQuery.isLoading || milestonesQuery.isLoading;
  const error = projectQuery.error || phasesQuery.error || milestonesQuery.error;

  const formatDate = (dateStr?: string) => {
    if (!dateStr) return '-';
    return new Date(dateStr).toLocaleDateString('zh-CN');
  };

  const ganttPhases: GanttPhase[] = phases.map((p: ProjectPhase) => ({
    id: p.id,
    name: p.name,
    project_id: p.project_id,
    start_date: p.start_date,
    end_date: p.end_date,
    progress: p.progress,
    status: p.status,
    predecessor_ids: p.predecessor_ids || [],
  }));

  const ganttMilestones: GanttMilestone[] = milestones.map((m: ProjectMilestone) => ({
    id: m.id,
    name: m.name,
    project_id: m.project_id,
    date: m.date,
    status: m.status,
  }));

  const completedPhases = phases.filter((p: { status: string }) => p.status === 'completed').length;
  const completedMilestones = milestones.filter(
    (m: { status: string }) => m.status === 'completed'
  ).length;

  const overviewSections: SectionConfig[] = useMemo(() => {
    if (!project) return [];

    return [
      {
        id: 'basic-info',
        title: t('pm.pm_project_detail_page.k9'),
        content: (
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k10')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>{project.code}</Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k11')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {project.project_type}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k12')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {project.leader || '-'}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k13')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {formatDate(project.start_date)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k14')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {formatDate(project.end_date)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.pm_project_detail_page.k15')}
              </Typography>
              <StatusBadge
                status={project.risklevel || 'low'}
                label={
                  getRiskLabels()[project.risklevel || ''] || t('pm.pm_project_detail_page.k16')
                }
                color={
                  project.risklevel === 'high'
                    ? 'error'
                    : project.risklevel === 'medium'
                      ? 'warning'
                      : 'success'
                }
              />
            </Box>
          </CardContent>
        ),
      },
      {
        id: 'key-indicators',
        title: t('pm.pm_project_detail_page.k17'),
        content: (
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <Box>
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  mb: 1,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'grey.600' }}
                >
                  {i18n.t('pages.pm_project_detail_page.k0')}
                </Typography>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 500, color: 'grey.900' }}
                >
                  {project.progress}%
                </Typography>
              </Box>
              <LinearProgress
                value={project.progress}
                sx={{ height: 12 }}
              />
            </Box>
            <Box>
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  mb: 1,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'grey.600' }}
                >
                  {i18n.t('pages.pm_project_detail_page.k1')}
                </Typography>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 500, color: 'grey.900' }}
                >
                  {phases.length > 0 ? Math.round((completedPhases / phases.length) * 100) : 0}%
                </Typography>
              </Box>
              <LinearProgress
                value={phases.length > 0 ? Math.round((completedPhases / phases.length) * 100) : 0}
                sx={{ height: 12 }}
              />
            </Box>
            <Box>
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  mb: 1,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'grey.600' }}
                >
                  {i18n.t('pages.pm_project_detail_page.k2')}
                </Typography>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 500, color: 'grey.900' }}
                >
                  {milestones.length > 0
                    ? Math.round((completedMilestones / milestones.length) * 100)
                    : 0}
                  %
                </Typography>
              </Box>
              <LinearProgress
                value={
                  milestones.length > 0
                    ? Math.round((completedMilestones / milestones.length) * 100)
                    : 0
                }
                sx={{ height: 12 }}
              />
            </Box>
          </CardContent>
        ),
      },
    ];
  }, [project, phases, milestones, completedPhases, completedMilestones, t]);

  const phasesContent = useMemo(
    () => (
      <Card>
        <CardHeader
          sx={{
            pb: 2,
            display: 'flex',
            flexDirection: 'row',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <Typography
            variant='h6'
            sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
          >
            {i18n.t('pages.pm_project_detail_page.k3')}
          </Typography>
          <ActionButton
            label={t('pm.pm_project_detail_page.k18')}
            variant='secondary'
            size='small'
          />
        </CardHeader>
        <CardContent sx={{ p: 0 }}>
          <Box sx={{ overflowX: 'auto' }}>
            <Table>
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 200 }}>{t('pm.pm_project_detail_page.k19')}</TableCell>
                  <TableCell>{t('pm.pm_project_detail_page.k20')}</TableCell>
                  <TableCell sx={{ width: 180 }}>{t('pm.pm_project_detail_page.k21')}</TableCell>
                  <TableCell sx={{ width: 150 }}>{t('pm.pm_project_detail_page.k22')}</TableCell>
                  <TableCell sx={{ width: 120 }}>{t('pm.pm_project_detail_page.k23')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {phases.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={5}
                      sx={{ textAlign: 'center', py: 6, color: 'text.secondary' }}
                    >
                      {i18n.t('pages.pm_project_detail_page.k4')}
                    </TableCell>
                  </TableRow>
                ) : (
                  phases.map((phase: ProjectPhase) => (
                    <TableRow
                      key={phase.id}
                      sx={{ '&:hover': { bgcolor: 'grey.50' } }}
                    >
                      <TableCell>
                        <Box>
                          <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                            {phase.name}
                          </Typography>
                          {phase.description && (
                            <Typography
                              variant='body2'
                              sx={{
                                color: 'text.secondary',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {phase.description}
                            </Typography>
                          )}
                        </Box>
                      </TableCell>
                      <TableCell>
                        <StatusBadge
                          status={phase.status}
                          label={
                            phase.status === 'completed'
                              ? t('pm.pm_project_detail_page.k24')
                              : phase.status === 'active'
                                ? t('pm.pm_project_detail_page.k25')
                                : t('pm.pm_project_detail_page.k26')
                          }
                          color={
                            phase.status === 'completed'
                              ? 'success'
                              : phase.status === 'active'
                                ? 'primary'
                                : 'default'
                          }
                        />
                      </TableCell>
                      <TableCell>
                        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                          <Box sx={{ width: 96 }}>
                            <LinearProgress
                              value={phase.progress}
                              sx={{ height: 8 }}
                            />
                          </Box>
                          <Typography
                            variant='body2'
                            sx={{ color: 'grey.600' }}
                          >
                            {phase.progress}%
                          </Typography>
                        </Box>
                      </TableCell>
                      <TableCell
                        sx={{
                          fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                          color: 'grey.600',
                        }}
                      >
                        <Box>
                          <Typography variant='body2'>{formatDate(phase.start_date)}</Typography>
                          <Typography
                            variant='body2'
                            sx={{
                              color: 'grey.400',
                              fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                            }}
                          >
                            {i18n.t('pages.pm_project_detail_page.k0')} {formatDate(phase.end_date)}
                          </Typography>
                        </Box>
                      </TableCell>
                      <TableCell>
                        <ActionButton
                          label={t('pm.pm_project_detail_page.k27')}
                          icon={<Edit size={16} />}
                          variant='text'
                          size='small'
                        />
                      </TableCell>
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </Box>
        </CardContent>
      </Card>
    ),
    [phases, t]
  );

  const milestonesContent = useMemo(
    () => (
      <Card>
        <CardHeader
          sx={{
            pb: 2,
            display: 'flex',
            flexDirection: 'row',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <Typography
            variant='h6'
            sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
          >
            {t('pm.project_detail.milestone_list')}
          </Typography>
          <ActionButton
            label={t('pm.project_detail.add_milestone')}
            variant='secondary'
            size='small'
          />
        </CardHeader>
        <CardContent sx={{ p: 0 }}>
          <Box sx={{ overflowX: 'auto' }}>
            <Table>
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 200 }}>{t('pm.project_detail.milestone_name')}</TableCell>
                  <TableCell sx={{ width: 150 }}>{t('pm.project_detail.target_date')}</TableCell>
                  <TableCell>{t('pm.project_detail.status_label')}</TableCell>
                  <TableCell>{t('pm.project_detail.belongs_to_phase')}</TableCell>
                  <TableCell sx={{ width: 120 }}>{t('pm.project_detail.action')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {milestones.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={5}
                      sx={{ textAlign: 'center', py: 6, color: 'text.secondary' }}
                    >
                      {t('pm.project_detail.no_milestone_data')}
                    </TableCell>
                  </TableRow>
                ) : (
                  milestones.map((milestone: ProjectMilestone) => (
                    <TableRow
                      key={milestone.id}
                      sx={{ '&:hover': { bgcolor: 'grey.50' } }}
                    >
                      <TableCell>
                        <Box>
                          <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                            {milestone.name}
                          </Typography>
                          {milestone.description && (
                            <Typography
                              variant='body2'
                              sx={{
                                color: 'text.secondary',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {milestone.description}
                            </Typography>
                          )}
                        </Box>
                      </TableCell>
                      <TableCell
                        sx={{
                          fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                          color: 'grey.600',
                        }}
                      >
                        {formatDate(milestone.date)}
                      </TableCell>
                      <TableCell>
                        <StatusBadge
                          status={milestone.status}
                          label={
                            milestone.status === 'completed'
                              ? t('pm.project_detail.completed')
                              : milestone.status === 'active'
                                ? t('pm.project_detail.in_progress')
                                : t('pm.project_detail.not_started')
                          }
                          color={
                            milestone.status === 'completed'
                              ? 'success'
                              : milestone.status === 'active'
                                ? 'primary'
                                : 'default'
                          }
                        />
                      </TableCell>
                      <TableCell
                        sx={{
                          fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                          color: 'grey.600',
                        }}
                      >
                        {milestone.phase_id
                          ? phases.find((p: ProjectPhase) => p.id === milestone.phase_id)?.name ||
                            '-'
                          : '-'}
                      </TableCell>
                      <TableCell>
                        <ActionButton
                          label={t('pm.project_detail.edit')}
                          icon={<Edit size={16} />}
                          variant='text'
                          size='small'
                        />
                      </TableCell>
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </Box>
        </CardContent>
      </Card>
    ),
    [milestones, phases, t]
  );

  const financeContent = useMemo(() => {
    if (!project) return null;

    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: '1fr', lg: '1fr 1fr' },
          gap: 3,
        }}
      >
        <Card>
          <CardHeader sx={{ pb: 2 }}>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
            >
              {t('pm.project_detail.budget_execution_overview')}
            </Typography>
          </CardHeader>
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.project_budget')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {formatMoney(project.budget)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.actual_cost')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'warning.700' }}>
                {formatMoney(project.actual_cost)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.committed_cost')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'primary.700' }}>
                {formatMoney(project.committed_cost)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.remaining_budget')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'success.700' }}>
                {formatMoney(project.remaining_budget)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.cost_variance')}
              </Typography>
              <Typography
                sx={{
                  fontWeight: 500,
                  color: (project.cost_variance || 0) >= 0 ? 'success.dark' : 'error.dark',
                }}
              >
                {formatMoney(project.cost_variance)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.budget_utilization_rate')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {`${formatNumber(project.budget_utilization_rate, 1)}%`}
              </Typography>
            </Box>
          </CardContent>
        </Card>

        <Card>
          <CardHeader sx={{ pb: 2 }}>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
            >
              {t('pm.project_detail.revenue_and_profit')}
            </Typography>
          </CardHeader>
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.recognized_revenue')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {formatMoney(project.revenue_recognized)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.accounts_receivable')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'warning.700' }}>
                {formatMoney(project.accounts_receivable)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.invoiced_amount')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'primary.700' }}>
                {formatMoney(
                  (project.revenue_recognized || 0) - (project.accounts_receivable || 0)
                )}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.gross_profit')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'success.700' }}>
                {formatMoney(project.gross_profit)}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.gross_margin')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {`${formatNumber(project.gross_margin, 1)}%`}
              </Typography>
            </Box>
          </CardContent>
        </Card>

        <Card sx={{ lg: { gridColumn: 'span 2' } }}>
          <CardHeader
            sx={{
              pb: 2,
              display: 'flex',
              flexDirection: 'row',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
            >
              {t('pm.project_detail.cost_composition_analysis')}
            </Typography>
            <ActionButton
              label={t('pm.project_detail.view_details')}
              variant='secondary'
              size='small'
            />
          </CardHeader>
          <CardContent>
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(5, 1fr)' },
                gap: 2,
              }}
            >
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'var(--surface-2)',
                  borderLeft: '3px solid',
                  borderColor: 'primary.main',
                  borderRadius: 3,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary', mb: 0.5 }}
                >
                  {t('pm.project_detail.labor_cost')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600, color: 'primary.700' }}
                >
                  -
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'var(--surface-2)',
                  borderLeft: '3px solid',
                  borderColor: 'success.main',
                  borderRadius: 3,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary', mb: 0.5 }}
                >
                  {t('pm.project_detail.material_cost')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600, color: 'success.700' }}
                >
                  -
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'var(--surface-2)',
                  borderLeft: '3px solid',
                  borderColor: 'warning.main',
                  borderRadius: 3,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary', mb: 0.5 }}
                >
                  {t('pm.project_detail.expense_cost')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600, color: 'warning.700' }}
                >
                  -
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'var(--surface-2)',
                  borderLeft: '3px solid',
                  borderColor: 'secondary.main',
                  borderRadius: 3,
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary', mb: 0.5 }}
                >
                  {t('pm.project_detail.subcontract_cost')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600, color: 'secondary.700' }}
                >
                  -
                </Typography>
              </Box>
              <Box sx={{ p: 2, bgcolor: 'grey.50', borderRadius: 3 }}>
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary', mb: 0.5 }}
                >
                  {t('pm.project_detail.other_cost')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600, color: 'text.secondary' }}
                >
                  -
                </Typography>
              </Box>
            </Box>
          </CardContent>
        </Card>

        <Card>
          <CardHeader sx={{ pb: 2 }}>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
            >
              {t('pm.project_detail.cost_center_info')}
            </Typography>
          </CardHeader>
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.cost_center_id')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {project.cost_center_id || '-'}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
                borderBottom: '1px solid',
                borderColor: 'grey.100',
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.cost_center_name')}
              </Typography>
              <Typography sx={{ fontWeight: 500, color: 'grey.900' }}>
                {project.cost_center_name || '-'}
              </Typography>
            </Box>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                py: 1,
              }}
            >
              <Typography sx={{ color: 'text.secondary' }}>
                {t('pm.project_detail.execution_status')}
              </Typography>
              <StatusBadge
                status={
                  project.budget_utilization_rate && project.budget_utilization_rate > 100
                    ? 'overbudget'
                    : project.budget_utilization_rate && project.budget_utilization_rate > 80
                      ? 'warning'
                      : 'normal'
                }
                label={
                  project.budget_utilization_rate && project.budget_utilization_rate > 100
                    ? t('pm.project_detail.over_budget')
                    : project.budget_utilization_rate && project.budget_utilization_rate > 80
                      ? t('pm.project_detail.warning_status')
                      : t('pm.project_detail.normal')
                }
                color={
                  project.budget_utilization_rate && project.budget_utilization_rate > 100
                    ? 'error'
                    : project.budget_utilization_rate && project.budget_utilization_rate > 80
                      ? 'warning'
                      : 'success'
                }
              />
            </Box>
          </CardContent>
        </Card>

        <Card>
          <CardHeader sx={{ pb: 2 }}>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
            >
              {t('pm.project_detail.quick_actions')}
            </Typography>
          </CardHeader>
          <CardContent sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <ActionButton
              label={t('pm.project_detail.view_cost_details')}
              icon={<DollarSign size={16} />}
              variant='secondary'
              sx={{ justifyContent: 'flex-start' }}
            />
            <ActionButton
              label={t('pm.project_detail.view_project_invoices')}
              icon={<FileText size={16} />}
              variant='secondary'
              sx={{ justifyContent: 'flex-start' }}
            />
            <ActionButton
              label={t('pm.project_detail.budget_execution_analysis')}
              icon={<TrendingUp size={16} />}
              variant='secondary'
              sx={{ justifyContent: 'flex-start' }}
            />
            <ActionButton
              label={t('pm.project_detail.generate_voucher')}
              icon={<FileText size={16} />}
              variant='secondary'
              sx={{ justifyContent: 'flex-start' }}
            />
          </CardContent>
        </Card>
      </Box>
    );
  }, [project, t]);

  const settlements = useMemo(() => {
    const res = settlementsQuery.data;
    return res && res.success && res.data ? res.data : [];
  }, [settlementsQuery.data]);

  const selectedSettlement = useMemo(
    () => settlements.find((item) => item.id === selectedSettlementId) ?? null,
    [settlements, selectedSettlementId]
  );

  const settlementItems = useMemo(() => {
    const res = settlementItemsQuery.data;
    return res && res.success && res.data ? res.data : [];
  }, [settlementItemsQuery.data]);

  const settlementAdjustments = useMemo(() => {
    const res = settlementAdjustmentsQuery.data;
    return res && res.success && res.data ? res.data : [];
  }, [settlementAdjustmentsQuery.data]);

  const settlementStatusLabel = useMemo(
    () => ({
      draft: t('pm.settlement_page.k22'),
      pending: t('pm.settlement_page.k23'),
      approved: t('pm.settlement_page.k24'),
      rejected: t('pm.settlement_page.k25'),
    }),
    [t]
  );

  const settlementContent = useMemo(() => {
    if (settlementsQuery.isPending) {
      return (
        <Box sx={{ p: 3 }}>
          <LinearProgress />
        </Box>
      );
    }

    if (settlements.length === 0) {
      return (
        <Card>
          <CardContent sx={{ py: 6, textAlign: 'center' }}>
            <Typography sx={{ color: 'text.secondary' }}>{t('pm.settlement_page.k9')}</Typography>
          </CardContent>
        </Card>
      );
    }

    const itemsActualTotal = settlementItems.reduce(
      (sum, item) => sum + Number(item.actual_amount || 0),
      0
    );
    const mismatch =
      selectedSettlement &&
      settlementItems.length > 0 &&
      Math.abs(itemsActualTotal - Number(selectedSettlement.amount || 0)) > 0.005;

    return (
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <Card>
          <CardHeader
            title={t('pm.settlement_page.k0')}
            subheader={`${settlements.length}`}
          />
          <CardContent>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.settlement_page.k1')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k2')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k3')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k4')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k5')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k7')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k8')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {settlements.map((item: Settlement) => (
                  <TableRow
                    key={item.id}
                    hover
                    selected={item.id === selectedSettlementId}
                    onClick={() => setSelectedSettlementId(item.id)}
                    sx={{ cursor: 'pointer' }}
                  >
                    <TableCell>{item.settlement_no || '-'}</TableCell>
                    <TableCell>{item.settlement_name || '-'}</TableCell>
                    <TableCell>{item.settlement_type}</TableCell>
                    <TableCell>
                      {item.settlement_date
                        ? new Date(item.settlement_date).toLocaleDateString()
                        : '-'}
                    </TableCell>
                    <TableCell align='right'>
                      {formatMoney(Number(item.amount || 0))} {item.currency || ''}
                    </TableCell>
                    <TableCell>
                      <StatusBadge
                        status={item.status}
                        label={
                          settlementStatusLabel[
                            item.status as keyof typeof settlementStatusLabel
                          ] || item.status
                        }
                      />
                    </TableCell>
                    <TableCell>
                      {item.settlement_period_start && item.settlement_period_end
                        ? `${new Date(item.settlement_period_start).toLocaleDateString()} ~ ${new Date(
                            item.settlement_period_end
                          ).toLocaleDateString()}`
                        : '-'}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </CardContent>
        </Card>

        {selectedSettlement && (
          <Card>
            <CardHeader
              title={`${t('pm.settlement_page.k10')} · ${selectedSettlement.settlement_name || selectedSettlement.settlement_no || ''}`}
            />
            <CardContent>
              {mismatch && (
                <Typography
                  variant='body2'
                  color='warning.main'
                  sx={{ mb: 2 }}
                >
                  {t('pm.settlement_page.k21')}
                </Typography>
              )}
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('pm.settlement_page.k2')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k11')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k12')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k13')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k14')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {settlementItems.map((item: SettlementItem) => (
                    <TableRow key={item.id}>
                      <TableCell>{item.item_name}</TableCell>
                      <TableCell>{formatMoney(Number(item.budget_amount || 0))}</TableCell>
                      <TableCell>{formatMoney(Number(item.actual_amount || 0))}</TableCell>
                      <TableCell>{formatMoney(Number(item.variance_amount || 0))}</TableCell>
                      <TableCell>
                        {item.variance_percent !== undefined && item.variance_percent !== null
                          ? `${Number(item.variance_percent).toFixed(2)}%`
                          : '-'}
                      </TableCell>
                    </TableRow>
                  ))}
                  {settlementItems.length === 0 && (
                    <TableRow>
                      <TableCell colSpan={5}>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('pm.settlement_page.k9')}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
              <Box sx={{ display: 'flex', gap: 4, mt: 2 }}>
                <Typography variant='body2'>
                  {t('pm.settlement_page.k19')}: {formatMoney(itemsActualTotal)}
                </Typography>
                <Typography variant='body2'>
                  {t('pm.settlement_page.k20')}:{' '}
                  {formatMoney(Number(selectedSettlement.amount || 0))}
                </Typography>
              </Box>

              <Typography
                variant='subtitle2'
                sx={{ mt: 3, mb: 1 }}
              >
                {t('pm.settlement_page.k15')}
              </Typography>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('pm.settlement_page.k16')}</TableCell>
                    <TableCell align='right'>{t('pm.settlement_page.k5')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k17')}</TableCell>
                    <TableCell>{t('pm.settlement_page.k18')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {settlementAdjustments.map((item: SettlementAdjustment) => (
                    <TableRow key={item.id}>
                      <TableCell>{item.adjustment_type}</TableCell>
                      <TableCell align='right'>{formatMoney(Number(item.amount || 0))}</TableCell>
                      <TableCell>{item.reason || '-'}</TableCell>
                      <TableCell>{item.description || '-'}</TableCell>
                    </TableRow>
                  ))}
                  {settlementAdjustments.length === 0 && (
                    <TableRow>
                      <TableCell colSpan={4}>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('pm.settlement_page.k9')}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        )}
      </Box>
    );
  }, [
    settlementsQuery.isPending,
    settlements,
    settlementItems,
    settlementAdjustments,
    selectedSettlement,
    selectedSettlementId,
    settlementStatusLabel,
    t,
  ]);

  const tabs: TabConfig[] = useMemo(
    () => [
      {
        id: 'overview',
        label: t('pm.project_detail.tab_overview'),
        content: (
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', lg: '1fr 1fr' },
              gap: 3,
            }}
          >
            {overviewSections.map((section) => (
              <Card key={section.id}>
                <CardHeader sx={{ pb: 2 }}>
                  <Typography
                    variant='h6'
                    sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
                  >
                    {section.title}
                  </Typography>
                </CardHeader>
                {section.content}
              </Card>
            ))}
          </Box>
        ),
      },
      {
        id: 'gantt',
        label: t('pm.project_detail.tab_gantt'),
        content: (
          <Card>
            <CardHeader sx={{ pb: 2 }}>
              <Typography
                variant='h6'
                sx={{ fontSize: designTokens.typography.fontSize.scale['1.125rem'] }}
              >
                {t('pm.project_detail.project_gantt_chart')}
              </Typography>
            </CardHeader>
            <CardContent>
              {project ? (
                <GanttChart
                  phases={ganttPhases}
                  milestones={ganttMilestones}
                  projectStartDate={project.start_date}
                  projectEndDate={project.end_date}
                />
              ) : null}
            </CardContent>
          </Card>
        ),
      },
      {
        id: 'phases',
        label: t('pm.project_detail.tab_phases'),
        content: phasesContent,
      },
      {
        id: 'milestones',
        label: t('pm.project_detail.tab_milestones'),
        content: milestonesContent,
      },
      {
        id: 'finance',
        label: t('pm.project_detail.tab_finance'),
        content: financeContent,
      },
      {
        id: 'settlement',
        label: t('pm.settlement_page.k0'),
        content: settlementContent,
      },
    ],
    [
      overviewSections,
      phasesContent,
      milestonesContent,
      financeContent,
      settlementContent,
      project,
      ganttPhases,
      ganttMilestones,
      t,
    ]
  );

  const infoCard = useMemo(() => {
    if (!project) return;

    const statusKey = project.status || 'draft';

    return {
      title: project.name,
      subtitle: project.code,
      tags: [
        getStatusLabels()[statusKey],
        getRiskLabels()[project.risklevel || ''] || t('pm.project_detail.not_evaluated'),
      ],
      stats: [
        { label: t('pm.project_detail.project_progress'), value: `${project.progress}%` },
        {
          label: t('pm.project_detail.phase_completion'),
          value: `${completedPhases}/${phases.length}`,
        },
        { label: t('pm.project_detail.project_budget'), value: formatMoney(project.budget) },
        {
          label: t('pm.project_detail.milestone'),
          value: `${completedMilestones}/${milestones.length}`,
        },
      ],
    };
  }, [project, phases, milestones, completedPhases, completedMilestones, t]);

  const handleRefresh = () => {
    queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.PM.PROJECT(id || ''),
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'phases'],
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: [...QUERY_KEYS.PM.PROJECT(id || ''), 'milestones'],
      exact: false,
      refetchType: 'active',
    });
  };

  return (
    <PageContainer
      title={project?.name || t('pm.project_detail.project_detail_title')}
      subtitle={project?.code}
    >
      <DetailPageTemplate
        title=''
        emptyState={{ show: !loading && !project }}
        subtitle=''
        detailItemName={project?.name || project?.code || t('pm.pm_project_detail_page.k28')}
        breadcrumbs={[
          { label: t('pm.project_detail.home'), href: '/dashboard' },
          { label: t('pm.project_detail.project_management'), href: PM_PATHS.projects },
          { label: t('pm.project_detail.project_detail_title') },
        ]}
        loading={loading}
        error={error ? (error as Error).message : ''}
        backHref={PM_PATHS.projects}
        onEdit={() => id && navigate(`${PM_PATHS.projects}/${id}/edit`)}
        tabs={tabs}
        defaultTab='overview'
        infoCard={infoCard}
        onRefresh={handleRefresh}
      />
    </PageContainer>
  );
};

export default PmProjectDetailPage;
