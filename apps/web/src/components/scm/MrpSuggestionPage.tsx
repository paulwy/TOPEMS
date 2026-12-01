import React, { useMemo, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { useQueryClient } from '@tanstack/react-query';
import { Check, X, ShoppingCart, CheckCircle, Layers, ShieldAlert } from 'lucide-react';
import { Box, Button } from '@mui/material';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter, CrudTab } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { ConfirmDialog } from '@topems/shared-components';

import { mrpSuggestionSchema, mrpMaterialSummarySchema } from '@/schemas/scm';
import MrpCoverageDialog from '@/components/scm/MrpCoverageDialog';
import MrpSuggestionOrderDialog from '@/components/scm/MrpSuggestionOrderDialog';
import { scmApi } from '@/api/scm';
import type {
  MrpSuggestion,
  MrpSuggestionQueryParams,
  MrpMaterialSummary,
  MrpMaterialSummaryQueryParams,
} from '@/api/scm';
import { useNotificationStore } from '@/store';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

const apiAdapter: CrudApiAdapter<MrpSuggestion> = {
  list: async (params) => {
    const response = await scmApi.mrpSuggestions.list(params as MrpSuggestionQueryParams);
    if (response.success && response.data) {
      return { data: response.data.suggestions || [], total: response.data.total || 0 };
    }
    return { data: [], total: 0 };
  },
  create: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.m1'));
  },
  update: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.m2'));
  },
  delete: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.m3'));
  },
};

const summaryApiAdapter: CrudApiAdapter<MrpMaterialSummary> = {
  list: async (params) => {
    const summaryParams: MrpMaterialSummaryQueryParams = {};
    if (params?.plan_id) summaryParams.plan_id = params.plan_id as string;
    const response = await scmApi.mrpSuggestions.summary(summaryParams);
    if (response.success && response.data) {
      return { data: response.data.summaries || [], total: response.data.total || 0 };
    }
    return { data: [], total: 0 };
  },
  create: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.k0'));
  },
  update: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.k1'));
  },
  delete: async () => {
    throw new Error(i18n.t('scm.mrp_suggestion_page.k2'));
  },
};

const MrpMaterialSummaryTab: React.FC<{ planId?: string }> = ({ planId }) => {
  return (
    <CrudPage
      schema={mrpMaterialSummarySchema}
      apiAdapter={summaryApiAdapter}
      breadcrumbs={[]}
      extraQueryParams={planId ? { plan_id: planId } : undefined}
    />
  );
};

interface PendingAction {
  title: string;
  message: string;
  onConfirm: () => void;
  danger?: boolean;
}

const MrpSuggestionPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const [searchParams] = useSearchParams();
  const planId = searchParams.get('plan_id') || '';
  const { addNotification } = useNotificationStore();
  const [coverageOpen, setCoverageOpen] = useState(false);
  // T126：建议不该只是列表——按物料聚成一料一单，直接落草稿采购单
  const [orderOpen, setOrderOpen] = useState(false);
  const [pendingAction, setPendingAction] = useState<PendingAction | null>(null);
  const queryClient = useQueryClient();

  // T45：写操作此前只弹成功提示、不发请求。这里统一接真实接口并刷新列表。
  const refresh = () =>
    queryClient.invalidateQueries({
      queryKey: [mrpSuggestionSchema.entity],
      exact: false,
      refetchType: 'active',
    });

  const runConfirm = async (ids: string[]) => {
    let done = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await scmApi.mrpSuggestions.confirm(id);
        if (res.success) done += 1;
        else errors.push(res.message || '');
      } catch (err) {
        errors.push(err instanceof Error ? err.message : String(err));
      }
    }
    await refresh();
    if (done > 0) {
      addNotification({
        type: 'success',
        title: i18n.t('scm.mrp_suggestion_page.k4'),
        message: i18n.t('scm.mrp_suggestion_page.e1', { v1: done }),
      });
    }
    if (errors.length > 0) {
      addNotification({
        type: 'error',
        title: i18n.t('scm.mrp_suggestion_page.k15'),
        message: errors[0] || i18n.t('scm.mrp_suggestion_page.m4'),
      });
    }
  };

  const runReject = async (ids: string[]) => {
    let done = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await scmApi.mrpSuggestions.reject(id);
        if (res.success) done += 1;
        else errors.push(res.message || '');
      } catch (err) {
        errors.push(err instanceof Error ? err.message : String(err));
      }
    }
    await refresh();
    if (done > 0) {
      addNotification({
        type: 'success',
        title: i18n.t('scm.mrp_suggestion_page.k20'),
        message: i18n.t('scm.mrp_suggestion_page.e5', { v1: done }),
      });
    }
    if (errors.length > 0) {
      addNotification({
        type: 'error',
        title: i18n.t('scm.mrp_suggestion_page.k17'),
        message: errors[0],
      });
    }
  };

  const runToRequisition = async (ids: string[]) => {
    const generated: string[] = [];
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await scmApi.mrpSuggestions.toRequisition(id);
        if (res.success && res.data?.requisition_no) generated.push(res.data.requisition_no);
        else errors.push(res.message || '');
      } catch (err) {
        errors.push(err instanceof Error ? err.message : String(err));
      }
    }
    await refresh();
    if (generated.length > 0) {
      addNotification({
        type: 'success',
        title: i18n.t('scm.mrp_suggestion_page.k24'),
        message: i18n.t('scm.mrp_suggestion_page.e4', { v1: generated.join('、') }),
      });
    }
    if (errors.length > 0) {
      addNotification({
        type: 'error',
        title: i18n.t('scm.mrp_suggestion_page.k22'),
        message: errors[0],
      });
    }
  };

  const schema = useMemo(
    () => ({
      ...mrpSuggestionSchema,
      batchActions: [
        {
          key: 'confirm',
          label: i18n.t('scm.mrp_suggestion_page.k3'),
          icon: <CheckCircle size={14} />,
          color: 'success' as const,
          onClick: (ids: string[]) => {
            if (ids.length > 0) void runConfirm(ids);
          },
          confirm: true,
          confirmMessage: i18n.t('scm.mrp_suggestion_page.k5'),
        },
        {
          key: 'reject',
          label: i18n.t('scm.mrp_suggestion_page.k31'),
          icon: <X size={14} />,
          color: 'error' as const,
          onClick: (ids: string[]) => {
            if (ids.length > 0) void runReject(ids);
          },
          confirm: true,
          confirmMessage: i18n.t('scm.mrp_suggestion_page.k5'),
        },
        {
          key: 'generateRequisition',
          label: i18n.t('scm.mrp_suggestion_page.k6'),
          icon: <ShoppingCart size={14} />,
          color: 'primary' as const,
          onClick: (ids: string[]) => {
            if (ids.length > 0) void runToRequisition(ids);
          },
          confirm: true,
          confirmMessage: i18n.t('scm.mrp_suggestion_page.k23'),
        },
      ],
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [addNotification]
  );

  const handleConfirm = (suggestion: MrpSuggestion) => {
    setPendingAction({
      title: t('scm.mrp_suggestion_page.k12'),
      message: i18n.t('scm.mrp_suggestion_page.r1', {
        v1: suggestion.material_name || suggestion.material_code,
      }),
      onConfirm: () => void runConfirm([suggestion.id]),
    });
  };

  const handleReject = (suggestion: MrpSuggestion) => {
    setPendingAction({
      title: t('scm.mrp_suggestion_page.k17'),
      message: i18n.t('scm.mrp_suggestion_page.r2', {
        v1: suggestion.material_name || suggestion.material_code,
      }),
      onConfirm: () => void runReject([suggestion.id]),
      danger: true,
    });
  };

  const handleGenerateRequisition = (suggestion: MrpSuggestion) => {
    setPendingAction({
      title: t('scm.mrp_suggestion_page.k22'),
      message: i18n.t('scm.mrp_suggestion_page.k23'),
      onConfirm: () => void runToRequisition([suggestion.id]),
    });
  };

  const customRowActions: RowAction<MrpSuggestion>[] = [
    {
      key: 'confirm',
      label: t('scm.mrp_suggestion_page.k30'),
      icon: <Check size={14} />,
      color: 'success',
      show: (row) => row.status === 'pending' || row.status === 'draft',
      onClick: (row) => handleConfirm(row),
    },
    {
      key: 'reject',
      label: t('scm.mrp_suggestion_page.k31'),
      icon: <X size={14} />,
      color: 'error',
      show: (row) => row.status === 'pending' || row.status === 'draft',
      onClick: (row) => handleReject(row),
    },
    {
      key: 'generateRequisition',
      label: t('scm.mrp_suggestion_page.k32'),
      icon: <ShoppingCart size={14} />,
      color: 'primary',
      show: (row) => row.status === 'confirmed',
      onClick: (row) => handleGenerateRequisition(row),
    },
  ];

  const tabs: CrudTab[] = [
    { id: 'list', label: t('scm.mrp_suggestion_page.k34'), content: null },
    {
      id: 'summary',
      label: t('scm.mrp_suggestion_page.k35'),
      content: <MrpMaterialSummaryTab planId={planId || undefined} />,
    },
  ];

  return (
    <>
      <CrudPage
        schema={schema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions as unknown as RowAction<Record<string, unknown>>[]}
        breadcrumbs={[{ label: 'SCM' }, { label: i18n.t('scm.mrp_suggestion_page.m4') }]}
        extraQueryParams={planId ? { plan_id: planId } : undefined}
        tabs={tabs}
        headerContent={
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1, mb: 1 }}>
            <Button
              size='small'
              variant='contained'
              startIcon={<Layers size={16} />}
              onClick={() => setOrderOpen(true)}
            >
              {i18n.t('scm.mrp_suggestion_order.k0')}
            </Button>
            <Button
              size='small'
              variant='outlined'
              startIcon={<ShieldAlert size={16} />}
              onClick={() => setCoverageOpen(true)}
            >
              {i18n.t('scm.mrp_coverage.k32')}
            </Button>
          </Box>
        }
      />

      {orderOpen ? (
        <MrpSuggestionOrderDialog
          open={orderOpen}
          onClose={() => setOrderOpen(false)}
          onDone={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

      {coverageOpen ? (
        <MrpCoverageDialog
          open={coverageOpen}
          onClose={() => setCoverageOpen(false)}
          onChanged={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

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

export default MrpSuggestionPage;

export const MRP_SUGGESTION_PAGE_PATH = SCM_PATHS.mrpSuggestion;
