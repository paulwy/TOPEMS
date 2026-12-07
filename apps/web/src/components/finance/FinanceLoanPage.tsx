import { useCallback, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Ban, Banknote, CheckCircle2, Send, Wallet, XCircle } from 'lucide-react';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { loanSchema } from '@/schemas/finance/loan';
import { loanApi } from '@/api/finance/loan';
import { useNotificationStore } from '@/store';

const apiAdapter = createCrudPageAdapter(loanApi);

type DialogKind = 'reject' | 'disburse' | 'repay';

interface ActionDialogState {
  kind: DialogKind;
  id: string;
  maxAmount?: number;
}

function extractErrorMessage(err: unknown): string {
  if (err && typeof err === 'object' && 'response' in err) {
    const response = (err as { response?: { data?: { message?: string } } }).response;
    if (response?.data?.message) return response.data.message;
  }
  return err instanceof Error ? err.message : '';
}

function today(): string {
  const now = new Date();
  const offset = now.getTimezoneOffset() * 60000;
  return new Date(now.getTime() - offset).toISOString().slice(0, 10);
}

export default function FinanceLoanPage() {
  const addNotification = useNotificationStore((s) => s.addNotification);
  const queryClient = useQueryClient();
  const [dialog, setDialog] = useState<ActionDialogState | null>(null);
  const [busy, setBusy] = useState(false);
  const [reason, setReason] = useState('');
  const [amount, setAmount] = useState('');
  const [actionDate, setActionDate] = useState(today());
  const [voucherNo, setVoucherNo] = useState('');
  const [method, setMethod] = useState('bank');
  const [repayNote, setRepayNote] = useState('');

  const refresh = useCallback(() => {
    queryClient.invalidateQueries({ queryKey: ['financeLoan'], exact: false });
  }, [queryClient]);

  const notifyError = useCallback(
    (title: string, message: string) => {
      addNotification({ type: 'error', title, message });
    },
    [addNotification]
  );

  const runSimple = useCallback(
    async (row: Record<string, unknown>, action: 'submit' | 'approve' | 'cancel') => {
      const id = String(row.id ?? '');
      if (!id) return;
      const titles = {
        submit: '提交成功',
        approve: '审批通过',
        cancel: '已撤回',
      } as const;
      try {
        const res =
          action === 'submit'
            ? await loanApi.submit(id)
            : action === 'approve'
              ? await loanApi.approve(id)
              : await loanApi.cancel(id);
        if (!res.success) {
          notifyError(`${titles[action]}失败`, res.message || '');
          return;
        }
        refresh();
        addNotification({ type: 'success', title: titles[action], message: '' });
      } catch (err) {
        notifyError(`${titles[action]}失败`, extractErrorMessage(err));
      }
    },
    [addNotification, notifyError, refresh]
  );

  const openDialog = useCallback((kind: DialogKind, row: Record<string, unknown>) => {
    setDialog({
      kind,
      id: String(row.id ?? ''),
      maxAmount: Number(row.outstanding_amount ?? row.amount ?? 0),
    });
    setReason('');
    setAmount(String(row.outstanding_amount ?? row.amount ?? ''));
    setActionDate(today());
    setVoucherNo('');
    setMethod('bank');
    setRepayNote('');
  }, []);

  const confirmDialog = useCallback(async () => {
    if (!dialog) return;
    const id = dialog.id;
    if (!id) return;

    if (dialog.kind === 'reject' && !reason.trim()) {
      notifyError('驳回失败', '请填写驳回原因');
      return;
    }
    if (dialog.kind === 'repay') {
      const value = Number(amount);
      if (!Number.isFinite(value) || value <= 0) {
        notifyError('还款失败', '还款金额必须大于 0');
        return;
      }
      if (dialog.maxAmount && value > dialog.maxAmount) {
        notifyError('还款失败', '还款金额不能超过未还余额');
        return;
      }
    }

    setBusy(true);
    try {
      const res =
        dialog.kind === 'reject'
          ? await loanApi.reject(id, reason.trim())
          : dialog.kind === 'disburse'
            ? await loanApi.disburse(id, {
                disburse_date: actionDate || undefined,
                voucher_no: voucherNo.trim() || undefined,
              })
            : await loanApi.repay(id, {
                repayment_date: actionDate || undefined,
                amount: Number(amount),
                method,
                voucher_no: voucherNo.trim() || undefined,
                note: repayNote.trim() || undefined,
              });
      if (!res.success) {
        notifyError(
          dialog.kind === 'reject' ? '驳回失败' : dialog.kind === 'disburse' ? '放款失败' : '还款失败',
          res.message || ''
        );
        return;
      }
      const title =
        dialog.kind === 'reject' ? '已驳回' : dialog.kind === 'disburse' ? '放款成功' : '还款登记成功';
      refresh();
      setDialog(null);
      addNotification({ type: 'success', title, message: '' });
    } catch (err) {
      notifyError(
        dialog.kind === 'reject' ? '驳回失败' : dialog.kind === 'disburse' ? '放款失败' : '还款失败',
        extractErrorMessage(err)
      );
    } finally {
      setBusy(false);
    }
  }, [actionDate, addNotification, amount, dialog, method, notifyError, reason, refresh, repayNote, voucherNo]);

  const customRowActions = useMemo<RowAction[]>(
    () => [
      {
        key: 'loan-submit',
        label: '提交',
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => row.status === 'draft',
        onClick: (row) => void runSimple(row, 'submit'),
      },
      {
        key: 'loan-approve',
        label: '审批通过',
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => row.status === 'pending',
        onClick: (row) => void runSimple(row, 'approve'),
      },
      {
        key: 'loan-reject',
        label: '驳回',
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => row.status === 'pending',
        onClick: (row) => openDialog('reject', row),
      },
      {
        key: 'loan-cancel',
        label: '撤回',
        icon: <Ban size={16} />,
        color: 'warning',
        show: (row) => row.status === 'draft' || row.status === 'pending',
        confirm: true,
        confirmMessage: '撤回后该借款单不可继续流转，确认撤回？',
        onClick: (row) => void runSimple(row, 'cancel'),
      },
      {
        key: 'loan-disburse',
        label: '放款',
        icon: <Banknote size={16} />,
        color: 'primary',
        show: (row) => row.status === 'approved',
        onClick: (row) => openDialog('disburse', row),
      },
      {
        key: 'loan-repay',
        label: '还款',
        icon: <Wallet size={16} />,
        color: 'success',
        show: (row) =>
          (row.status === 'disbursed' || row.status === 'repaying') &&
          Number(row.outstanding_amount ?? 0) > 0,
        onClick: (row) => openDialog('repay', row),
      },
    ],
    [openDialog, runSimple]
  );

  const dialogTitle =
    dialog?.kind === 'reject' ? '驳回借款' : dialog?.kind === 'disburse' ? '放款登记' : '还款登记';

  return (
    <>
      <CrudPage
        schema={loanSchema}
        apiAdapter={apiAdapter}
        rowActionGuard={(action, row) => row.status === 'draft' && (action === 'edit' || action === 'delete')}
        customRowActions={customRowActions}
        breadcrumbs={[{ label: '财务' }, { label: '借款管理' }]}
      />

      <Dialog open={!!dialog} onClose={() => (busy ? undefined : setDialog(null))} maxWidth="sm" fullWidth>
        <DialogTitle>{dialogTitle}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ mt: 1 }}>
            {dialog?.kind === 'reject' ? (
              <TextField
                label="驳回原因"
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                multiline
                minRows={3}
                required
                fullWidth
              />
            ) : null}

            {dialog?.kind === 'disburse' || dialog?.kind === 'repay' ? (
              <TextField
                label={dialog.kind === 'disburse' ? '放款日期' : '还款日期'}
                type="date"
                value={actionDate}
                onChange={(e) => setActionDate(e.target.value)}
                fullWidth
              />
            ) : null}

            {dialog?.kind === 'repay' ? (
              <>
                <TextField
                  label="还款金额"
                  type="number"
                  value={amount}
                  onChange={(e) => setAmount(e.target.value)}
                  required
                  fullWidth
                  helperText={dialog.maxAmount ? `未还余额 ${dialog.maxAmount.toFixed(2)} 元` : undefined}
                />
                <TextField
                  select
                  label="还款方式"
                  value={method}
                  onChange={(e) => setMethod(e.target.value)}
                  fullWidth
                >
                  <MenuItem value="bank">银行转账</MenuItem>
                  <MenuItem value="cash">现金</MenuItem>
                  <MenuItem value="payroll">工资代扣</MenuItem>
                  <MenuItem value="other">其他</MenuItem>
                </TextField>
                <TextField
                  label="还款备注"
                  value={repayNote}
                  onChange={(e) => setRepayNote(e.target.value)}
                  multiline
                  minRows={2}
                  fullWidth
                />
              </>
            ) : null}

            {dialog?.kind === 'disburse' || dialog?.kind === 'repay' ? (
              <TextField
                label={dialog.kind === 'disburse' ? '放款凭证号' : '还款凭证号'}
                value={voucherNo}
                onChange={(e) => setVoucherNo(e.target.value)}
                fullWidth
              />
            ) : null}

            {dialog?.kind === 'disburse' ? (
              <Typography variant="body2" color="text.secondary">
                放款仅登记日期与凭证号，不生成付款单或总账凭证。
              </Typography>
            ) : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDialog(null)} disabled={busy}>
            取消
          </Button>
          <Button onClick={() => void confirmDialog()} variant="contained" disabled={busy}>
            确认
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
