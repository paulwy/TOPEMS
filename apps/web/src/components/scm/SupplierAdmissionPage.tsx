import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Send, Check, XCircle, Building2 } from 'lucide-react';
import { Alert, Box, Paper, Stack } from '@mui/material';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { ConfirmDialog } from '@topems/shared-components';

import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierAdmissionSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type {
  SupplierAdmission,
  CreateSupplierAdmissionRequest,
  UpdateSupplierAdmissionRequest,
} from '@/api/scm';
import i18n from '@/i18n';
import { useNotificationStore } from '@/store';
import { apiLogger } from '@/utils/logger';

import { QUERY_KEYS } from '@/lib/reactQuery';
import SupplierOnboardingDialog from './SupplierOnboardingDialog';
import { useTranslation } from 'react-i18next';

const apiAdapter = createCrudPageAdapter<
  SupplierAdmission,
  CreateSupplierAdmissionRequest,
  UpdateSupplierAdmissionRequest
>(scmApi.supplierAdmissions);

const OnboardingHeader: React.FC = () => {
  const tr = (k: string) => i18n.t(`scm.supplier_admission_page.${k}`) as string;
  const overviewQuery = useQuery({
    queryKey: ['scm', 'supplier-admissions', 'onboarding-overview'],
    queryFn: async () => {
      const res = await scmApi.supplierOnboarding.overview();
      return res.success ? res.data : null;
    },
    refetchOnWindowFocus: false,
  });
  const o = overviewQuery.data;
  const num = (v?: number) => (typeof v === 'number' ? v.toLocaleString('zh-CN') : '-');
  const rate = typeof o?.materializationRate === 'number' ? o.materializationRate : 0;
  const awaiting = typeof o?.awaitingProfile === 'number' ? o.awaitingProfile : 0;

  const cards = [
    {
      label: tr('k30'),
      value: num(o?.total),
      sub: `${tr('k31')} ${num(o?.draft)} · ${tr('k32')} ${num(o?.pending)} · ${tr('k33')} ${num(
        o?.rejected
      )}`,
      color: 'text.primary',
    },
    {
      label: tr('k34'),
      value: num(awaiting),
      sub: tr('k35'),
      color: awaiting > 0 ? 'warning.main' : 'success.main',
    },
    {
      label: tr('k36'),
      value: num(o?.materialized),
      sub: tr('k37'),
      color: 'success.main',
    },
    {
      label: tr('k38'),
      value: `${rate}%`,
      sub: tr('k39'),
      color: 'info.main',
    },
  ];

  return (
    <Box sx={{ mb: 2 }}>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: awaiting > 0 ? 1.5 : 0 }}
      >
        {cards.map((c) => (
          <Paper
            key={c.label}
            elevation={0}
            sx={{
              p: 2,
              flex: 1,
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          >
            <Box
              sx={{
                color: 'text.secondary',
                fontSize: designTokens.typography.fontSize.sm,
                mb: 0.5,
              }}
            >
              {c.label}
            </Box>
            <Box sx={{ fontSize: 28, fontWeight: 600, color: c.color }}>{c.value}</Box>
            <Box
              sx={{
                color: 'text.secondary',
                fontSize: designTokens.typography.fontSize.xs,
                mt: 0.5,
              }}
            >
              {c.sub}
            </Box>
          </Paper>
        ))}
      </Stack>
      {awaiting > 0 ? (
        <Alert
          severity='warning'
          sx={{ borderRadius: 'var(--radius-md, 8px)' }}
        >
          {i18n.t('scm.supplier_admission_page.e5', { v1: awaiting })}
        </Alert>
      ) : null}
    </Box>
  );
};

interface PendingAction {
  title: string;
  message: string;
  onConfirm: () => void;
  danger?: boolean;
}

const SupplierAdmissionPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [pendingAction, setPendingAction] = useState<PendingAction | null>(null);
  const [onboardTarget, setOnboardTarget] = useState<string | null>(null);

  const invalidateAdmissions = () =>
    queryClient.invalidateQueries({
      queryKey: [supplierAdmissionSchema.entity],
      exact: false,
      refetchType: 'active',
    });

  const submitMutation = useMutation({
    mutationFn: (id: string) => scmApi.supplierAdmissions.submit(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.SCM.OVERVIEW,
        exact: false,
        refetchType: 'active',
      });
      invalidateAdmissions();
      addNotification({
        type: 'success',
        title: t('scm.supplier_admission_page.k0'),
        message: t('scm.supplier_admission_page.k1'),
      });
    },
    onError: (err: unknown) => {
      apiLogger.error(i18n.t('scm.supplier_admission_page.m1'), err);
      addNotification({
        type: 'error',
        title: t('scm.supplier_admission_page.k2'),
        message: t('scm.supplier_admission_page.k3'),
      });
    },
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => scmApi.supplierAdmissions.approve(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.SCM.OVERVIEW,
        exact: false,
        refetchType: 'active',
      });
      invalidateAdmissions();
      addNotification({
        type: 'success',
        title: t('scm.supplier_admission_page.k4'),
        message: t('scm.supplier_admission_page.k5'),
      });
    },
    onError: (err: unknown) => {
      apiLogger.error(i18n.t('scm.supplier_admission_page.m2'), err);
      addNotification({
        type: 'error',
        title: t('scm.supplier_admission_page.k6'),
        message: t('scm.supplier_admission_page.k7'),
      });
    },
  });

  const rejectMutation = useMutation({
    mutationFn: (id: string) => scmApi.supplierAdmissions.reject(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.SCM.OVERVIEW,
        exact: false,
        refetchType: 'active',
      });
      invalidateAdmissions();
      addNotification({
        type: 'success',
        title: t('scm.supplier_admission_page.k8'),
        message: t('scm.supplier_admission_page.k9'),
      });
    },
    onError: (err: unknown) => {
      apiLogger.error(i18n.t('scm.supplier_admission_page.m2'), err);
      addNotification({
        type: 'error',
        title: t('scm.supplier_admission_page.k10'),
        message: t('scm.supplier_admission_page.k11'),
      });
    },
  });

  const customRowActions: RowAction<SupplierAdmission>[] = [
    {
      key: 'submit',
      label: t('scm.supplier_admission_page.k16'),
      icon: <Send size={14} />,
      color: 'primary',
      show: (row) => row.status === 'draft',
      onClick: (row) => {
        setPendingAction({
          title: t('scm.supplier_admission_page.k17'),
          message: i18n.t('scm.supplier_admission_page.e1', { v1: row.admission_no }),
          onConfirm: () => submitMutation.mutate(row.id),
        });
      },
    },
    {
      key: 'approve',
      label: t('scm.supplier_admission_page.k18'),
      icon: <Check size={14} />,
      color: 'success',
      show: (row) => row.status === 'pending',
      onClick: (row) => {
        setPendingAction({
          title: t('scm.supplier_admission_page.k19'),
          message: i18n.t('scm.supplier_admission_page.e2', { v1: row.admission_no }),
          onConfirm: () => approveMutation.mutate(row.id),
        });
      },
    },
    {
      key: 'reject',
      label: t('scm.supplier_admission_page.k20'),
      icon: <XCircle size={14} />,
      color: 'error',
      show: (row) => row.status === 'pending',
      onClick: (row) => {
        setPendingAction({
          title: t('scm.supplier_admission_page.k21'),
          message: i18n.t('scm.supplier_admission_page.e3', { v1: row.admission_no }),
          onConfirm: () => rejectMutation.mutate(row.id),
          danger: true,
        });
      },
    },
    {
      key: 'materialize',
      label: t('scm.supplier_admission_page.k22'),
      icon: <Building2 size={14} />,
      color: 'success',
      show: (row) => row.status === 'approved' || row.status === 'active',
      onClick: (row) => setOnboardTarget(row.id),
    },
  ];

  return (
    <>
      <CrudPage
        schema={supplierAdmissionSchema}
        apiAdapter={apiAdapter as CrudApiAdapter}
        customRowActions={customRowActions as unknown as RowAction<Record<string, unknown>>[]}
        headerContent={<OnboardingHeader />}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.supplier_admission_page.k24') }]}
      />

      <SupplierOnboardingDialog
        open={!!onboardTarget}
        admissionId={onboardTarget}
        onClose={() => setOnboardTarget(null)}
        onChanged={invalidateAdmissions}
      />

      <ConfirmDialog
        isOpen={!!pendingAction}
        onClose={() => setPendingAction(null)}
        onConfirm={() => {
          pendingAction?.onConfirm();
          setPendingAction(null);
        }}
        title={pendingAction?.title || ''}
        message={pendingAction?.message || ''}
        danger={pendingAction?.danger}
      />
    </>
  );
};

export default SupplierAdmissionPage;
