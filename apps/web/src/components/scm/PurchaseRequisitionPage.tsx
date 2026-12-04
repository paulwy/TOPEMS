import { useCallback, useEffect, useMemo, useState } from 'react';
import { Box, Button } from '@mui/material';
import {
  CheckCircle2,
  ClipboardCheck,
  List,
  RotateCcw,
  Send,
  ShoppingCart,
  ShieldAlert,
  ThumbsUp,
  XCircle,
} from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseRequisitionSchema } from '@/schemas/scm';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { scmApi } from '@/api/scm';
import type { PurchaseRequisition } from '@/api/scm';
import PurchaseRequisitionConvertDialog from '@/components/scm/PurchaseRequisitionConvertDialog';
import PurchaseRequisitionItemsDialog from '@/components/scm/PurchaseRequisitionItemsDialog';
import RequisitionIntegrityDialog from '@/components/scm/RequisitionIntegrityDialog';
import RequisitionLandingDialog from '@/components/scm/RequisitionLandingDialog';
import RequisitionRecoveryDialog from '@/components/scm/RequisitionRecoveryDialog';
import RequisitionReworkDialog from '@/components/scm/RequisitionReworkDialog';
import RequisitionResubmitApprovalDialog from '@/components/scm/RequisitionResubmitApprovalDialog';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';
import { useQueryClient } from '@tanstack/react-query';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseRequisitions);

/**
 * SCM 采购申请页
 *
 * T35：补「转采购订单」行操作 —— 后端 convert-to-order 此前只把申请状态改成
 * converted、不落任何订单；现在会真实生成草稿采购订单，页面为已审批的申请提供入口。
 * T36：补「明细」行操作 —— 申请此前只有表头，写不出买什么、买多少；现在可维护明细，
 * 金额随明细自动重算，转单时整套明细复制到订单。
 * T84：补「转单体检」入口 —— MRP 转出来的申请常常有明细、没单价、没供应商，
 * 金额 0 也能转成 0 元订单；现在能一键体检并补价、补供应商。
 */
export default function PurchaseRequisitionPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const [convertTarget, setConvertTarget] = useState<PurchaseRequisition | null>(null);
  const [itemsTarget, setItemsTarget] = useState<PurchaseRequisition | null>(null);
  const [integrityOpen, setIntegrityOpen] = useState(false);
  // T146：申请落地队列 —— 草稿久放 / 审批久等 / 批了缺供应商或明细 / 可转未转
  const [landingOpen, setLandingOpen] = useState(false);
  // T147：已审批却转不了的申请 —— 退回草稿补齐，或填原因终止
  const [recoveryOpen, setRecoveryOpen] = useState(false);
  // T148：退回后的返工队列 —— 补没补、有没有重提
  const [reworkOpen, setReworkOpen] = useState(false);
  // T149：返工重提后的审批队列 —— 重提了却和普通待审混在一起，等着没人管
  const [resubmitOpen, setResubmitOpen] = useState(false);
  const [searchParams, setSearchParams] = useSearchParams();

  useEffect(() => {
    const check = searchParams.get('check');
    if (
      check !== 'landing' &&
      check !== 'recovery' &&
      check !== 'rework' &&
      check !== 'resubmit'
    )
      return;
    if (check === 'recovery') setRecoveryOpen(true);
    else if (check === 'rework') setReworkOpen(true);
    else if (check === 'resubmit') setResubmitOpen(true);
    else setLandingOpen(true);
    const next = new URLSearchParams(searchParams);
    next.delete('check');
    setSearchParams(next, { replace: true });
  }, [searchParams, setSearchParams]);

  // T46：草稿提不出、审批没入口 —— 之前页面上只有「编辑」能改 status，等于绕过审批流程，
  // 这里把 提交 / 通过 / 驳回 三个真实动作接到后端状态机。
  const addNotification = useNotificationStore((state) => state.addNotification);

  const runWorkflowAction = useCallback(
    async (id: string, action: 'submit' | 'approve' | 'reject', successText: string) => {
      const api = scmApi.purchaseRequisitions;
      try {
        const res =
          action === 'submit'
            ? await api.submit(id)
            : action === 'approve'
              ? await api.approve(id)
              : await api.reject(id);
        if (res && res.success === false) {
          throw new Error(res.message || successText);
        }
        // T66：后端在自动转单后会返回「审批通过并自动生成采购订单」，优先展示它
        addNotification({
          type: 'success',
          title: successText,
          message: res?.message && res.message !== successText ? res.message : '',
        });
        void queryClient.invalidateQueries();
      } catch (error) {
        addNotification({
          type: 'error',
          title: i18n.t('scm.purchase_requisition.k96'),
          message: error instanceof Error ? error.message : String(error ?? ''),
        });
      }
    },
    [addNotification, queryClient]
  );

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'submit',
        label: i18n.t('scm.purchase_requisition.k91'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => (row as { status?: string }).status === 'draft',
        onClick: (row) => {
          void runWorkflowAction(
            String((row as { id?: string }).id),
            'submit',
            i18n.t('scm.purchase_requisition.k92')
          );
        },
      },
      {
        key: 'approve',
        label: i18n.t('scm.purchase_requisition.k93'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => (row as { status?: string }).status === 'pending',
        onClick: (row) => {
          void runWorkflowAction(
            String((row as { id?: string }).id),
            'approve',
            i18n.t('scm.purchase_requisition.k94')
          );
        },
      },
      {
        key: 'reject',
        label: i18n.t('scm.purchase_requisition.k95'),
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => (row as { status?: string }).status === 'pending',
        onClick: (row) => {
          void runWorkflowAction(
            String((row as { id?: string }).id),
            'reject',
            i18n.t('scm.purchase_requisition.k97')
          );
        },
      },
      {
        key: 'convert-to-order',
        label: i18n.t('scm.purchase_requisition.k53'),
        icon: <ShoppingCart size={16} />,
        color: 'primary',
        show: (row) => (row as { status?: string }).status === 'approved',
        onClick: (row) => {
          setConvertTarget(row as unknown as PurchaseRequisition);
        },
      },
      {
        key: 'items',
        label: i18n.t('scm.purchase_requisition.k64'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setItemsTarget(row as unknown as PurchaseRequisition);
        },
      },
    ],
    [runWorkflowAction]
  );

  return (
    <>
      <CrudPage
        schema={purchaseRequisitionSchema as EntitySchema & SchemaExtensions}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1, mb: 1 }}>
            <Button
              size='small'
              variant='outlined'
              startIcon={<ClipboardCheck size={16} />}
              onClick={() => setLandingOpen(true)}
            >
              {i18n.t('scm.requisition_landing.k24')}
            </Button>
            <Button
              size='small'
              variant='outlined'
              color='warning'
              startIcon={<ShieldAlert size={16} />}
              onClick={() => setRecoveryOpen(true)}
            >
              {i18n.t('scm.requisition_recovery.k0')}
            </Button>
            <Button
              size='small'
              variant='outlined'
              startIcon={<RotateCcw size={16} />}
              onClick={() => setReworkOpen(true)}
            >
              {i18n.t('scm.requisition_rework.k0')}
            </Button>
            <Button
              size='small'
              variant='outlined'
              color='success'
              startIcon={<ThumbsUp size={16} />}
              onClick={() => setResubmitOpen(true)}
            >
              {i18n.t('scm.requisition_resubmit_approval.k0')}
            </Button>
            <Button
              size='small'
              variant='outlined'
              startIcon={<ShieldAlert size={16} />}
              onClick={() => setIntegrityOpen(true)}
            >
              {i18n.t('scm.requisition_integrity.k32')}
            </Button>
          </Box>
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.purchase_requisition_page.k0') }]}
      />

      <PurchaseRequisitionConvertDialog
        open={Boolean(convertTarget)}
        requisitionId={String(convertTarget?.id ?? '')}
        requisitionNo={String(convertTarget?.requisition_no ?? '')}
        title={String(convertTarget?.title ?? '')}
        supplierName={convertTarget?.supplier_name}
        totalAmount={convertTarget?.total_amount ?? null}
        onClose={() => setConvertTarget(null)}
        onConverted={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <RequisitionResubmitApprovalDialog
        open={resubmitOpen}
        onClose={() => setResubmitOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <RequisitionReworkDialog
        open={reworkOpen}
        onClose={() => setReworkOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <RequisitionRecoveryDialog
        open={recoveryOpen}
        onClose={() => setRecoveryOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <RequisitionLandingDialog
        open={landingOpen}
        onClose={() => setLandingOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      {integrityOpen ? (
        <RequisitionIntegrityDialog
          open={integrityOpen}
          onClose={() => setIntegrityOpen(false)}
          onChanged={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

      <PurchaseRequisitionItemsDialog
        open={Boolean(itemsTarget)}
        requisitionId={String(itemsTarget?.id ?? '')}
        requisitionNo={String(itemsTarget?.requisition_no ?? '')}
        requisitionStatus={itemsTarget?.status}
        onClose={() => setItemsTarget(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />
    </>
  );
}
