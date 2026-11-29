import { useCallback, useMemo, useState } from 'react';
import { Ban, CheckCircle2, List, RotateCcw, Send, XCircle } from 'lucide-react';
import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  TextField,
} from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseContractWizardSchema } from '@/schemas/scm';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { scmApi } from '@/api/scm';
import type { PurchaseContract } from '@/api/scm';
import PurchaseContractItemsDialog from '@/components/scm/PurchaseContractItemsDialog';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseContracts);

/** 草稿与被驳回可改：已提交/审批中的合同金额与条款必须冻结 */
const EDITABLE_STATUSES = ['draft', 'rejected'];
/** 审批中可被驳回 */
const REJECTABLE_STATUSES = ['pending'];
/** 已审批（已生效）可终止 */
const TERMINABLE_STATUSES = ['approved'];
/** 到期/已终止可续签回草稿 */
const RENEWABLE_STATUSES = ['expired', 'terminated'];

type WorkflowKind = 'reject' | 'terminate' | 'renew';

interface WorkflowDialogState {
  kind: WorkflowKind;
  target: PurchaseContract;
}

/**
 * SCM 采购合同页。
 *
 * T48：后端 submit/approve/reject/cancel/terminate/renew 六个状态机动作此前在页面上
 * 一个入口都没有，只能靠「编辑」直接改 status 绕过审批；这里补齐行操作，
 * 并按状态收口「编辑/删除」，避免点了才报 400。
 */
export default function ScmPurchaseContractPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [itemsTarget, setItemsTarget] = useState<PurchaseContract | null>(null);
  const [dialog, setDialog] = useState<WorkflowDialogState | null>(null);
  const [reason, setReason] = useState('');
  const [renewExpiry, setRenewExpiry] = useState('');
  const [busy, setBusy] = useState(false);
  const [dialogError, setDialogError] = useState<string | null>(null);

  const runAction = useCallback(
    async (id: string, action: 'submit' | 'approve', successText: string) => {
      const api = scmApi.purchaseContracts;
      try {
        const res = action === 'submit' ? await api.submit(id) : await api.approve(id);
        if (res && res.success === false) {
          throw new Error(res.message || successText);
        }
        addNotification({ type: 'success', title: successText, message: '' });
        void queryClient.invalidateQueries();
      } catch (error) {
        addNotification({
          type: 'error',
          title: i18n.t('scm.purchase_contract.k65'),
          message: error instanceof Error ? error.message : String(error ?? ''),
        });
      }
    },
    [addNotification, queryClient]
  );

  const closeDialog = useCallback(() => {
    setDialog(null);
    setReason('');
    setRenewExpiry('');
    setDialogError(null);
    setBusy(false);
  }, []);

  const submitDialog = useCallback(async () => {
    if (!dialog) return;
    const api = scmApi.purchaseContracts;
    const id = String(dialog.target.id);
    setBusy(true);
    setDialogError(null);
    try {
      const res =
        dialog.kind === 'reject'
          ? await api.reject(id, reason || undefined)
          : dialog.kind === 'terminate'
            ? await api.terminate(id, reason || undefined)
            : await api.renew(id, renewExpiry ? { expiry_date: renewExpiry } : undefined);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.purchase_contract.k65'));
      }
      const successKey =
        dialog.kind === 'reject'
          ? 'scm.purchase_contract.k60'
          : dialog.kind === 'terminate'
            ? 'scm.purchase_contract.k62'
            : 'scm.purchase_contract.k64';
      addNotification({ type: 'success', title: i18n.t(successKey), message: '' });
      void queryClient.invalidateQueries();
      closeDialog();
    } catch (error) {
      setDialogError(error instanceof Error ? error.message : String(error ?? ''));
      setBusy(false);
    }
  }, [dialog, reason, renewExpiry, addNotification, queryClient, closeDialog]);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'items',
        label: i18n.t('scm.purchase_contract.k67'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => setItemsTarget(row as unknown as PurchaseContract),
      },
      {
        key: 'submit',
        label: i18n.t('scm.purchase_contract.k55'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => EDITABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          void runAction(
            String((row as { id?: string }).id),
            'submit',
            i18n.t('scm.purchase_contract.k56')
          );
        },
      },
      {
        key: 'approve',
        label: i18n.t('scm.purchase_contract.k57'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => (row as { status?: string }).status === 'pending',
        onClick: (row) => {
          void runAction(
            String((row as { id?: string }).id),
            'approve',
            i18n.t('scm.purchase_contract.k58')
          );
        },
      },
      {
        key: 'reject',
        label: i18n.t('scm.purchase_contract.k59'),
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => REJECTABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'reject', target: row as unknown as PurchaseContract });
        },
      },
      {
        key: 'terminate',
        label: i18n.t('scm.purchase_contract.k61'),
        icon: <Ban size={16} />,
        color: 'error',
        show: (row) => TERMINABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'terminate', target: row as unknown as PurchaseContract });
        },
      },
      {
        key: 'renew',
        label: i18n.t('scm.purchase_contract.k63'),
        icon: <RotateCcw size={16} />,
        color: 'primary',
        show: (row) => RENEWABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'renew', target: row as unknown as PurchaseContract });
        },
      },
    ],
    [runAction]
  );

  const rowActionGuard = useCallback(
    (_action: 'edit' | 'delete', row: Record<string, unknown>) =>
      EDITABLE_STATUSES.includes(String(row.status)),
    []
  );

  const dialogTitle = dialog
    ? dialog.kind === 'reject'
      ? i18n.t('scm.purchase_contract.k59')
      : dialog.kind === 'terminate'
        ? i18n.t('scm.purchase_contract.k61')
        : i18n.t('scm.purchase_contract.k63')
    : '';

  return (
    <>
      <CrudPage
        schema={purchaseContractWizardSchema as EntitySchema & SchemaExtensions}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        rowActionGuard={rowActionGuard}
        breadcrumbs={[
          { label: t('scm.scm_purchase_contract_page.k1') },
          { label: t('scm.scm_purchase_contract_page.k0') },
        ]}
        createPermission='scm:contract:create'
        editPermission='scm:contract:update'
        deletePermission='scm:contract:delete'
      />

      <PurchaseContractItemsDialog
        open={Boolean(itemsTarget)}
        contract={itemsTarget}
        onClose={() => setItemsTarget(null)}
      />

      <Dialog
        open={Boolean(dialog)}
        onClose={busy ? undefined : closeDialog}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {dialogTitle}
          {dialog?.target?.contract_no ? ` · ${dialog.target.contract_no}` : ''}
        </DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            {dialogError ? <Alert severity='error'>{dialogError}</Alert> : null}
            {dialog?.kind === 'renew' ? (
              <TextField
                label={i18n.t('scm.purchase_contract.k74')}
                type='date'
                size='small'
                value={renewExpiry}
                onChange={(e) => setRenewExpiry(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
                helperText={i18n.t('scm.purchase_contract.k71')}
              />
            ) : (
              <TextField
                label={
                  dialog?.kind === 'terminate'
                    ? i18n.t('scm.purchase_contract.k69')
                    : i18n.t('scm.purchase_contract.k68')
                }
                size='small'
                multiline
                minRows={2}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
              />
            )}
            <Alert severity='info'>{i18n.t('scm.purchase_contract.k66')}</Alert>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={closeDialog}
            disabled={busy}
          >
            {i18n.t('scm.purchase_contract.k73')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void submitDialog()}
            disabled={busy}
          >
            {i18n.t('scm.purchase_contract.k72')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
