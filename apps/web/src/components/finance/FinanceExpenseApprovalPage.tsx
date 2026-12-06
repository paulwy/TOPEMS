import { useCallback, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Banknote, CheckCircle2, Send, XCircle } from 'lucide-react';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { expenseApprovalSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(financeApi.expenseApproval);

/** B357：报销专用动作只允许从 approved 出发，列表行按钮同口径收窄。 */
const REIMBURSABLE_STATUS = 'approved';
const SUBMITTABLE_STATUS = 'draft';
const APPROVABLE_STATUS = 'pending';

type ReasonAction = 'submit' | 'reject';

interface ReasonDialogState {
  action: ReasonAction;
  id: string;
}

function extractErrorMessage(err: unknown): string {
  if (err && typeof err === 'object' && 'response' in err) {
    const response = (err as { response?: { data?: { message?: string } } }).response;
    if (response?.data?.message) return response.data.message;
  }
  return err instanceof Error ? err.message : '';
}

export default function FinanceExpenseApprovalPage() {
  const { t } = useTranslation('finance');
  const addNotification = useNotificationStore((s) => s.addNotification);
  const queryClient = useQueryClient();
  const [reasonDialog, setReasonDialog] = useState<ReasonDialogState | null>(null);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(() => {
    queryClient.invalidateQueries({ queryKey: ['financeExpenseApproval'], exact: false });
  }, [queryClient]);

  const notifyError = useCallback(
    (titleKey: string, message: string) => {
      addNotification({ type: 'error', title: i18n.t(titleKey), message });
    },
    [addNotification]
  );

  const runSubmit = useCallback(
    async (id: string, overrideReason?: string) => {
      try {
        const res = await financeApi.expenseApproval.submit(id, overrideReason);
        if (!res.success) {
          const message = res.message || '';
          if (message.includes(i18n.t('finance.finance_expense_approval_page.limit_keyword'))) {
            setReason('');
            setReasonDialog({ action: 'submit', id });
            return false;
          }
          notifyError('finance.finance_expense_approval_page.submit_failed', message);
          return false;
        }
        refresh();
        addNotification({
          type: 'success',
          title: i18n.t('finance.finance_expense_approval_page.submit_success'),
          message: '',
        });
        return true;
      } catch (err) {
        const message = extractErrorMessage(err);
        if (message.includes(i18n.t('finance.finance_expense_approval_page.limit_keyword'))) {
          setReason('');
          setReasonDialog({ action: 'submit', id });
          return false;
        }
        notifyError('finance.finance_expense_approval_page.submit_failed', message);
        return false;
      }
    },
    [notifyError, refresh]
  );

  const handleReimburse = useCallback(
    async (row: Record<string, unknown>) => {
      const id = String(row.id ?? '');
      if (!id) {
        notifyError(
          'finance.finance_expense_approval_page.reimburse_failed',
          i18n.t('finance.finance_expense_approval_page.reimburse_missing_id')
        );
        return;
      }
      try {
        const res = await financeApi.expenseApproval.reimburse(id);
        if (!res.success) {
          notifyError('finance.finance_expense_approval_page.reimburse_failed', res.message || '');
          return;
        }
        refresh();
        addNotification({
          type: 'success',
          title: i18n.t('finance.finance_expense_approval_page.reimburse_success'),
          message: '',
        });
      } catch (err) {
        notifyError(
          'finance.finance_expense_approval_page.reimburse_failed',
          extractErrorMessage(err)
        );
      }
    },
    [addNotification, notifyError, refresh]
  );

  const handleApprove = useCallback(
    async (row: Record<string, unknown>) => {
      const id = String(row.id ?? '');
      if (!id) return;
      try {
        const res = await financeApi.expenseApproval.approve(id);
        if (!res.success) {
          notifyError('finance.finance_expense_approval_page.approve_failed', res.message || '');
          return;
        }
        refresh();
        addNotification({
          type: 'success',
          title: i18n.t('finance.finance_expense_approval_page.approve_success'),
          message: '',
        });
      } catch (err) {
        notifyError(
          'finance.finance_expense_approval_page.approve_failed',
          extractErrorMessage(err)
        );
      }
    },
    [addNotification, notifyError, refresh]
  );

  const handleReasonConfirm = useCallback(async () => {
    if (!reasonDialog) return;
    const trimmed = reason.trim();
    if (!trimmed) return;
    setBusy(true);
    try {
      if (reasonDialog.action === 'submit') {
        const ok = await runSubmit(reasonDialog.id, trimmed);
        if (ok) setReasonDialog(null);
      } else {
        const res = await financeApi.expenseApproval.reject(reasonDialog.id, trimmed);
        if (!res.success) {
          notifyError('finance.finance_expense_approval_page.reject_failed', res.message || '');
          return;
        }
        refresh();
        setReasonDialog(null);
        addNotification({
          type: 'success',
          title: i18n.t('finance.finance_expense_approval_page.reject_success'),
          message: '',
        });
      }
    } catch (err) {
      notifyError('finance.finance_expense_approval_page.action_failed', extractErrorMessage(err));
    } finally {
      setBusy(false);
      setReason('');
    }
  }, [addNotification, notifyError, reason, reasonDialog, refresh, runSubmit]);

  const customRowActions = useMemo<RowAction[]>(
    () => [
      {
        key: 'submit',
        label: i18n.t('finance.finance_expense_approval_page.submit_action'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => row.status === SUBMITTABLE_STATUS,
        onClick: (row) => {
          void runSubmit(String(row.id ?? ''));
        },
      },
      {
        key: 'approve',
        label: i18n.t('finance.finance_expense_approval_page.approve_action'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => row.status === APPROVABLE_STATUS,
        onClick: (row) => {
          void handleApprove(row);
        },
      },
      {
        key: 'reject',
        label: i18n.t('finance.finance_expense_approval_page.reject_action'),
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => row.status === APPROVABLE_STATUS,
        onClick: (row) => {
          setReason('');
          setReasonDialog({ action: 'reject', id: String(row.id ?? '') });
        },
      },
      {
        key: 'reimburse',
        label: i18n.t('finance.finance_expense_approval_page.reimburse_action'),
        icon: <Banknote size={16} />,
        color: 'success',
        show: (row) => row.status === REIMBURSABLE_STATUS,
        confirm: true,
        confirmMessage: i18n.t('finance.finance_expense_approval_page.reimburse_confirm'),
        onClick: (row) => {
          void handleReimburse(row);
        },
      },
    ],
    [handleApprove, handleReimburse, runSubmit]
  );

  const isSubmitReason = reasonDialog?.action === 'submit';

  return (
    <>
      <CrudPage
        schema={expenseApprovalSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        breadcrumbs={[
          { label: t('finance.finance_expense_approval_page.k1') },
          { label: t('finance.finance_expense_approval_page.k0') },
        ]}
      />
      <Dialog
        open={reasonDialog !== null}
        onClose={() => {
          if (!busy) setReasonDialog(null);
        }}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {isSubmitReason
            ? i18n.t('finance.finance_expense_approval_page.limit_override_title')
            : i18n.t('finance.finance_expense_approval_page.reject_title')}
        </DialogTitle>
        <DialogContent>
          <Stack spacing={1.5}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {isSubmitReason
                ? i18n.t('finance.finance_expense_approval_page.limit_override_hint')
                : i18n.t('finance.finance_expense_approval_page.reject_hint')}
            </Typography>
            <TextField
              autoFocus
              multiline
              minRows={3}
              value={reason}
              onChange={(event) => setReason(event.target.value)}
              label={i18n.t('finance.finance_expense_approval_page.reason_label')}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setReasonDialog(null)}
            disabled={busy}
          >
            {i18n.t('finance.finance_expense_approval_page.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void handleReasonConfirm()}
            disabled={busy || !reason.trim()}
          >
            {i18n.t('finance.finance_expense_approval_page.confirm')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
