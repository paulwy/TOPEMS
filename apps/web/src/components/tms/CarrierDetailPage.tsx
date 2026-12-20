/**
 * 承运商详情页
 *
 * 包含：基本信息、状态机操作
 * 使用 StatusBadge + FSMActionButtons 组件。
 * 数据来自 TMS API client。
 */
import { useEffect, useState } from 'react';
import { useParams } from 'react-router-dom';
import { Box, Grid, Paper, Typography } from '@mui/material';
import { carrierApi } from '@/api/tms';
import type { Carrier, UpdateCarrierRequest } from '@/api/tms/types';
import { useNotificationStore } from '@/store';
import { StatusBadge } from '@/components/tms/StatusBadge';
import { FSMActionButtons } from '@/components/tms/FSMActionButtons';
import { DetailPageTemplate } from '@/components/templates';
import type { SectionConfig } from '@/components/templates/DetailPageTemplate';
import { TMS_PATHS } from '@/module-configs/tms/config';
import { useTranslation } from 'react-i18next';

export default function CarrierDetailPage() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation(['tms', 'common']);
  const [carrier, setCarrier] = useState<Carrier | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const addNotification = useNotificationStore((state) => state.addNotification);

  useEffect(() => {
    if (!id) return;
    setLoading(true);
    carrierApi
      .get(id)
      .then((res) => {
        if (res.success && res.data) {
          setCarrier(res.data);
        } else {
          setError(res.message || t('tms.carrier_detail_page.k0'));
        }
      })
      .catch(() => setError(t('tms.carrier_detail_page.k1')))
      .finally(() => setLoading(false));
  }, [id, t]);

  const handleAction = async (targetStatus: string, requiresApproval: boolean) => {
    if (!carrier || busy) return;
    // 审批类转换（requiresApproval）不在这里直写状态：后端 approve/reject 是独立端点且有审批人语义，
    // 详情页只提示走审批入口，避免绕过审批。
    if (requiresApproval) {
      addNotification({ type: 'info', message: t('tms.fsm_action.approval_required') });
      return;
    }
    setBusy(true);
    try {
      const res = await carrierApi.update(carrier.id, {
        status: targetStatus,
      } as UpdateCarrierRequest);
      if (res.success && res.data) {
        setCarrier(res.data);
        addNotification({ type: 'success', message: t('tms.fsm_action.updated') });
      } else {
        addNotification({
          type: 'error',
          message: res.message || t('tms.fsm_action.update_failed'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: t('tms.fsm_action.update_failed') });
    } finally {
      setBusy(false);
    }
  };

  const headerContent = carrier ? (
    <Box sx={{ mt: 2 }}>
      <StatusBadge
        fsm='carrier'
        status={carrier.status ?? 'pending_review'}
      />
    </Box>
  ) : null;

  const sections: SectionConfig[] = carrier
    ? [
        {
          id: 'basic-info',
          title: t('common.basic_info'),
          content: (
            <Grid
              container
              spacing={2}
            >
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k4')}
                  value={carrier.carrier_no}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k5')}
                  value={carrier.name}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k6')}
                  value={carrier.contact_person ?? '-'}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k7')}
                  value={carrier.contact_phone ?? '-'}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k8')}
                  value={carrier.status ?? '-'}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k9')}
                  value={carrier.service_area ?? '-'}
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k10')}
                  value={
                    carrier.created_at ? new Date(carrier.created_at).toLocaleString('zh-CN') : '-'
                  }
                />
              </Grid>
              <Grid size={{ xs: 12, md: 6 }}>
                <InfoField
                  label={t('tms.carrier_detail_page.k11')}
                  value={
                    carrier.updated_at ? new Date(carrier.updated_at).toLocaleString('zh-CN') : '-'
                  }
                />
              </Grid>
            </Grid>
          ),
        },
        {
          id: 'actions',
          title: t('tms.carrier_detail_page.k3'),
          content: (
            <FSMActionButtons
              fsm='carrier'
              currentStatus={carrier.status ?? 'pending_review'}
              onAction={handleAction}
              disabled={busy}
            />
          ),
        },
      ]
    : [];

  return (
    <DetailPageTemplate
      title={carrier?.name ?? ''}
      subtitle={carrier?.carrier_no ?? ''}
      loading={loading}
      emptyState={{ show: !loading && !carrier }}
      error={error ?? undefined}
      backHref={TMS_PATHS.carriers}
      headerContent={headerContent}
      sections={sections}
    />
  );
}

function InfoField({ label, value }: { label: string; value: string }) {
  return (
    <Paper
      sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
      elevation={0}
      variant='outlined'
    >
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {label}
      </Typography>
      <Typography
        variant='body1'
        sx={{ mt: 0.5, fontWeight: 500 }}
      >
        {value}
      </Typography>
    </Paper>
  );
}
