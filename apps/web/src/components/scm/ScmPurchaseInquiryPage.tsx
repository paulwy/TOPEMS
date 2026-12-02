import React, { useMemo, useState } from 'react';
import { Box, Button, Stack, Typography } from '@mui/material';
import { useQueryClient } from '@tanstack/react-query';
import { CheckCircle2, Gavel, Scale, Send, UserPlus, XCircle } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseInquirySchema } from '@/schemas/scm/purchaseInquiry';
import { scmApi } from '@/api/scm';
import type {
  PurchaseInquiry,
  CreatePurchaseInquiryRequest,
  UpdatePurchaseInquiryRequest,
} from '@/api/scm';
import InquiryQuoteComparisonDialog from '@/components/scm/InquiryQuoteComparisonDialog';
import AwardReadinessDialog from '@/components/scm/AwardReadinessDialog';
import InquirySuppliersDialog from '@/components/scm/InquirySuppliersDialog';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

const adapter = createCrudPageAdapter<
  PurchaseInquiry,
  CreatePurchaseInquiryRequest,
  UpdatePurchaseInquiryRequest
>(scmApi.purchaseInquiries as never);

const ScmPurchaseInquiryPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [supplierDialog, setSupplierDialog] = useState<PurchaseInquiry | null>(null);
  const [comparisonDialog, setComparisonDialog] = useState<PurchaseInquiry | null>(null);
  const [readinessOpen, setReadinessOpen] = useState(false);

  const runAction = async (
    id: string,
    action: 'publish' | 'close' | 'cancel',
    successText: string
  ) => {
    try {
      const response =
        action === 'publish'
          ? await scmApi.purchaseInquiries.publish(id)
          : action === 'close'
            ? await scmApi.purchaseInquiries.close(id)
            : await scmApi.purchaseInquiries.cancel(id);
      if (response.success) {
        addNotification({ title: successText, message: successText, type: 'success' });
        await queryClient.invalidateQueries();
      } else {
        addNotification({
          title: i18n.t('scm.purchase_inquiry.k33'),
          message: response.message || i18n.t('scm.purchase_inquiry.k33'),
          type: 'error',
        });
      }
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.k33'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.k33'),
        type: 'error',
      });
    }
  };

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'comparison',
        label: i18n.t('scm.purchase_inquiry.c0'),
        icon: <Scale size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setComparisonDialog(row as unknown as PurchaseInquiry);
        },
      },
      {
        key: 'suppliers',
        label: i18n.t('scm.purchase_inquiry.s11'),
        icon: <UserPlus size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setSupplierDialog(row as unknown as PurchaseInquiry);
        },
      },
      {
        key: 'publish',
        label: i18n.t('scm.purchase_inquiry.k28'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => (row as unknown as PurchaseInquiry).status === 'draft',
        onClick: (row) => {
          void runAction(String(row.id), 'publish', i18n.t('scm.purchase_inquiry.k28'));
        },
      },
      {
        key: 'close',
        label: i18n.t('scm.purchase_inquiry.k29'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => (row as unknown as PurchaseInquiry).status === 'active',
        onClick: (row) => {
          void runAction(String(row.id), 'close', i18n.t('scm.purchase_inquiry.k29'));
        },
      },
      {
        key: 'cancel',
        label: i18n.t('scm.purchase_inquiry.k30'),
        icon: <XCircle size={16} />,
        color: 'warning',
        show: (row) => {
          const status = (row as unknown as PurchaseInquiry).status;
          return status === 'draft' || status === 'active';
        },
        onClick: (row) => {
          void runAction(String(row.id), 'cancel', i18n.t('scm.purchase_inquiry.k30'));
        },
      },
    ],
    // runAction 只依赖 queryClient / addNotification，两者在组件生命周期内稳定

    [queryClient, addNotification]
  );

  const headerContent = useMemo(
    () => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, flexWrap: 'wrap' }}>
        <Stack
          spacing={0.25}
          sx={{ flex: 1, minWidth: 240 }}
        >
          <Typography variant='subtitle2'>{i18n.t('scm.purchase_inquiry.k0')}</Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {i18n.t('scm.award_readiness.k1')}
          </Typography>
        </Stack>
        <Button
          variant='outlined'
          size='small'
          startIcon={<Gavel size={16} />}
          onClick={() => setReadinessOpen(true)}
        >
          {i18n.t('scm.award_readiness.k28')}
        </Button>
      </Box>
    ),
    []
  );

  return (
    <>
      <CrudPage
        schema={purchaseInquirySchema}
        apiAdapter={adapter}
        // 后端 create_inquiry 校验 scm:write（PurchaseOrderWrite → PermissionAction::Write）。
        writePermission='scm:write'
        customRowActions={customRowActions}
        headerContent={headerContent}
        rowActionGuard={(action, row) =>
          action === 'edit' || action === 'delete'
            ? (row as unknown as PurchaseInquiry).status === 'draft'
            : true
        }
        breadcrumbs={[
          { label: i18n.t('scm.nav.section'), href: DASHBOARD_PATHS.root },
          { label: i18n.t('scm.purchase_inquiry.k0'), href: SCM_PATHS.purchaseInquiry },
        ]}
      />

      <InquiryQuoteComparisonDialog
        open={Boolean(comparisonDialog)}
        inquiryId={String(comparisonDialog?.id ?? '')}
        inquiryNo={String(comparisonDialog?.inquiry_no ?? '')}
        onClose={() => setComparisonDialog(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
        onInviteMore={() => {
          const current = comparisonDialog;
          setComparisonDialog(null);
          if (current) setSupplierDialog(current);
        }}
      />

      <AwardReadinessDialog
        open={readinessOpen}
        onClose={() => setReadinessOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <InquirySuppliersDialog
        open={Boolean(supplierDialog)}
        inquiryId={String(supplierDialog?.id ?? '')}
        inquiryNo={String(supplierDialog?.inquiry_no ?? '')}
        editable={supplierDialog?.status === 'draft' || supplierDialog?.status === 'active'}
        onClose={() => setSupplierDialog(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />
    </>
  );
};

export default ScmPurchaseInquiryPage;
