/**
 * 物料计划详情页
 *
 * 展示物料计划详细信息，包含 StatusBadge 和 FSMActionButtons。
 * 使用 APS API client 获取数据。
 */
import { useParams, useNavigate } from 'react-router-dom';
import { Box, Grid, Typography, Alert, Button } from '@mui/material';
import { materialPlanApi } from '@/api/mes/aps';
import type { MaterialPlan } from '@/api/mes/aps/types';
import { StatusBadge } from '@/components/aps/StatusBadge';
import { FSMActionButtons } from '@/components/aps/FSMActionButtons';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { DetailPageTemplate } from '@/components/templates';
import { useDetailResource } from '@/hooks/useDetailResource';
import { useApsStatusAction } from './useApsStatusAction';
import { type SectionConfig } from '@/components/templates/DetailPageTemplate';

export default function MaterialPlanDetailPage() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation('aps');
  const navigate = useNavigate();
  const {
    data: plan,
    loading,
    error,
    reload,
  } = useDetailResource<MaterialPlan>(
    (detailId) => materialPlanApi.get(detailId),
    id,
    i18n.t('aps.shared_detail.load_failed')
  );
  const { runStatusAction } = useApsStatusAction(reload);

  const handleAction = (targetStatus: string, requiresApproval: boolean) => {
    if (!id || !plan) return;
    if (requiresApproval && targetStatus === 'requisitioned') {
      void runStatusAction((operator) => materialPlanApi.requisition(id, operator));
    } else if (targetStatus === 'cancelled') {
      void runStatusAction((operator) => materialPlanApi.cancel(id, operator));
    }
  };

  if (error) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='error'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => void reload()}
            >
              {i18n.t('aps.shared_detail.load_retry')}
            </Button>
          }
        >
          {error}
        </Alert>
      </Box>
    );
  }

  if (!plan && !loading) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='info'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => navigate('/aps/material-plans')}
            >
              {i18n.t('pages.material_plan_detail_page.k1')}
            </Button>
          }
        >
          {t('aps.material_plan_detail_page.k0')}
        </Alert>
      </Box>
    );
  }

  const sections: SectionConfig[] = plan
    ? [
        {
          id: 'basic',
          title: t('aps.material_plan_detail_page.k2'),
          content: (
            <Grid
              container
              spacing={2}
            >
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k3')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.plan_no}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k4')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.material_code ?? '-'}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k5')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.material_name ?? '-'}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k6')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>
                  {plan.required_quantity?.toLocaleString() ?? '-'}
                </Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k7')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>
                  {plan.available_quantity?.toLocaleString() ?? '-'}
                </Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k8')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>
                  {plan.shortfall_quantity?.toLocaleString() ?? '-'}
                </Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k9')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.required_date ?? '-'}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.material_plan_detail_page.k10')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.supply_type ?? '-'}</Typography>
              </Grid>
            </Grid>
          ),
        },
      ]
    : [];

  return (
    <DetailPageTemplate
      title={plan?.plan_no ?? '-'}
      subtitle={plan?.material_name ?? '-'}
      backHref='/aps/material-plans'
      loading={loading}
      emptyState={{ show: !loading && !plan }}
      headerContent={
        plan && (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, flexWrap: 'wrap' }}>
            <StatusBadge
              fsm='material_plan'
              status={plan.status ?? 'pending'}
            />
            <FSMActionButtons
              fsm='material_plan'
              currentStatus={plan.status ?? 'pending'}
              onAction={handleAction}
            />
          </Box>
        )
      }
      sections={sections}
    />
  );
}
