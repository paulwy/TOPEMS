/**
 * 计划对比详情页
 *
 * 展示生产计划与实际执行的对比分析。
 * 计划数据来自 APS API；实际执行数据后端尚未提供接口，
 * 因此不再用常量伪造，统一显示“实际数据未接入”。
 */
import { useEffect, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { Box, Grid, Typography, Alert, Button } from '@mui/material';
import i18n from '@/i18n';
import { productionPlanApi } from '@/api/mes/aps';
import type { ProductionPlan } from '@/api/mes/aps/types';
import { StatusBadge } from '@/components/aps/StatusBadge';
import { useTranslation } from 'react-i18next';
import { DetailPageTemplate } from '@/components/templates';
import { type SectionConfig } from '@/components/templates/DetailPageTemplate';

export default function PlanComparisonDetailPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const { t } = useTranslation('aps');
  const [plan, setPlan] = useState<ProductionPlan | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    if (!id) return;
    setLoading(true);
    productionPlanApi
      .get(id)
      .then((res) => {
        if (res.success && res.data) {
          setPlan(res.data);
        }
      })
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [id]);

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
              {i18n.t('pages.plan_comparison_detail_page.k1')}
            </Button>
          }
        >
          {t('aps.plan_comparison_detail_page.k6')}
        </Alert>
      </Box>
    );
  }

  const totalPlanned = plan?.target_quantity ?? 0;

  const sections: SectionConfig[] = plan
    ? [
        {
          id: 'chart',
          title: t('aps.plan_comparison_detail_page.vs_10'),
          content: (
            <Alert severity='info'>
              {t('aps.plan_comparison_detail_page.actual_not_connected')}
            </Alert>
          ),
        },
        {
          id: 'basic',
          title: t('aps.plan_comparison_detail_page.k13'),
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
                  {t('aps.plan_comparison_detail_page.k14')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.plan_no}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.plan_comparison_detail_page.k15')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.plan_name}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.plan_comparison_detail_page.k16')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.plan_type ?? '-'}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.plan_comparison_detail_page.k17')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>{plan.product_name ?? '-'}</Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.plan_comparison_detail_page.k18')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>
                  {plan.target_quantity?.toLocaleString() ?? '-'}
                </Typography>
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('aps.plan_comparison_detail_page.k19')}
                </Typography>
                <Typography sx={{ fontWeight: 500 }}>
                  {plan.start_date ?? '-'} ~ {plan.end_date ?? '-'}
                </Typography>
              </Grid>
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
          <StatusBadge
            fsm='production_plan'
            status={plan.status ?? 'draft'}
          />
        )
      }
      infoCard={
        plan
          ? {
              stats: [
                {
                  label: t('aps.plan_comparison_detail_page.k7'),
                  value: totalPlanned.toLocaleString(),
                },
                {
                  label: t('aps.plan_comparison_detail_page.k8'),
                  value: '—',
                },
                { label: t('aps.plan_comparison_detail_page.k9'), value: '—' },
              ],
            }
          : undefined
      }
      sections={sections}
    />
  );
}
