import { useCallback, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Ban, Banknote, CheckCircle2, Eye, Send, Wallet, XCircle } from 'lucide-react';
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { loanSchema } from '@/schemas/finance/loan';
import { loanApi, type Loan } from '@/api/finance/loan';
import { formatMoney as formatMoneyText } from '@/utils/format';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(loanApi);

const STATUS_KEYS: Record<string, string> = {
  draft: 'finance.loan.k0',
  pending: 'finance.loan.k1',
  approved: 'finance.loan.k2',
  disbursed: 'finance.loan.k3',
  repaying: 'finance.loan.k4',
  closed: 'finance.loan.k5',
  rejected: 'finance.loan.k6',
  cancelled: 'finance.loan.k7',
};

const statusLabel = (status: string) => {
  const key = STATUS_KEYS[status];
  return key ? i18n.t(key) : status;
};

const METHOD_KEYS: Record<string, string> = {
  bank: 'finance.loan_page.k27',
  cash: 'finance.loan_page.k28',
  payroll: 'finance.loan_page.k29',
  other: 'finance.loan_page.k30',
};

const methodLabel = (method: string) => {
  const key = METHOD_KEYS[method];
  return key ? i18n.t(key) : method;
};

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
  const [detail, setDetail] = useState<Loan | null>(null);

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
        submit: i18n.t('finance.loan_page.k0'),
        approve: i18n.t('finance.loan_page.k1'),
        cancel: i18n.t('finance.loan_page.k2'),
      } as const;
      try {
        const res =
          action === 'submit'
            ? await loanApi.submit(id)
            : action === 'approve'
              ? await loanApi.approve(id)
              : await loanApi.cancel(id);
        if (!res.success) {
          notifyError(i18n.t('finance.loan_page.k3', { x: titles[action] }), res.message || '');
          return;
        }
        refresh();
        addNotification({ type: 'success', title: titles[action], message: '' });
      } catch (err) {
        notifyError(
          i18n.t('finance.loan_page.k3', { x: titles[action] }),
          extractErrorMessage(err)
        );
      }
    },
    [addNotification, notifyError, refresh]
  );

  const openDetail = useCallback(
    async (row: Record<string, unknown>) => {
      const id = String(row.id ?? '');
      if (!id) return;
      try {
        const res = await loanApi.get(id);
        if (!res.success || !res.data) {
          addNotification({
            type: 'error',
            title: i18n.t('finance.loan_page.k40'),
            message: res.message || i18n.t('finance.loan_page.k41'),
          });
          return;
        }
        setDetail(res.data);
      } catch (err) {
        addNotification({
          type: 'error',
          title: i18n.t('finance.loan_page.k40'),
          message: extractErrorMessage(err),
        });
      }
    },
    [addNotification]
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
      notifyError(i18n.t('finance.loan_page.k4'), i18n.t('finance.loan_page.k5'));
      return;
    }
    if (dialog.kind === 'repay') {
      const value = Number(amount);
      if (!Number.isFinite(value) || value <= 0) {
        notifyError(i18n.t('finance.loan_page.k6'), i18n.t('finance.loan_page.k7'));
        return;
      }
      if (dialog.maxAmount && value > dialog.maxAmount) {
        notifyError(i18n.t('finance.loan_page.k6'), i18n.t('finance.loan_page.k8'));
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
          dialog.kind === 'reject'
            ? i18n.t('finance.loan_page.k4')
            : dialog.kind === 'disburse'
              ? i18n.t('finance.loan_page.k9')
              : i18n.t('finance.loan_page.k6'),
          res.message || ''
        );
        return;
      }
      const title =
        dialog.kind === 'reject'
          ? i18n.t('finance.loan_page.k10')
          : dialog.kind === 'disburse'
            ? i18n.t('finance.loan_page.k11')
            : i18n.t('finance.loan_page.k12');
      refresh();
      setDialog(null);
      addNotification({ type: 'success', title, message: '' });
    } catch (err) {
      notifyError(
        dialog.kind === 'reject'
          ? i18n.t('finance.loan_page.k4')
          : dialog.kind === 'disburse'
            ? i18n.t('finance.loan_page.k9')
            : i18n.t('finance.loan_page.k6'),
        extractErrorMessage(err)
      );
    } finally {
      setBusy(false);
    }
  }, [
    actionDate,
    addNotification,
    amount,
    dialog,
    method,
    notifyError,
    reason,
    refresh,
    repayNote,
    voucherNo,
  ]);

  const customRowActions = useMemo<RowAction[]>(
    () => [
      {
        key: 'loan-detail',
        label: i18n.t('finance.loan_page.k39'),
        icon: <Eye size={16} />,
        show: () => true,
        onClick: (row) => void openDetail(row),
      },
      {
        key: 'loan-submit',
        label: i18n.t('finance.loan_page.k13'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => row.status === 'draft',
        onClick: (row) => void runSimple(row, 'submit'),
      },
      {
        key: 'loan-approve',
        label: i18n.t('finance.loan_page.k1'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => row.status === 'pending',
        onClick: (row) => void runSimple(row, 'approve'),
      },
      {
        key: 'loan-reject',
        label: i18n.t('finance.loan_page.k14'),
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => row.status === 'pending',
        onClick: (row) => openDialog('reject', row),
      },
      {
        key: 'loan-cancel',
        label: i18n.t('finance.loan_page.k15'),
        icon: <Ban size={16} />,
        color: 'warning',
        show: (row) => row.status === 'draft' || row.status === 'pending',
        confirm: true,
        confirmMessage: i18n.t('finance.loan_page.k16'),
        onClick: (row) => void runSimple(row, 'cancel'),
      },
      {
        key: 'loan-disburse',
        label: i18n.t('finance.loan_page.k17'),
        icon: <Banknote size={16} />,
        color: 'primary',
        show: (row) => row.status === 'approved',
        onClick: (row) => openDialog('disburse', row),
      },
      {
        key: 'loan-repay',
        label: i18n.t('finance.loan_page.k18'),
        icon: <Wallet size={16} />,
        color: 'success',
        show: (row) =>
          (row.status === 'disbursed' || row.status === 'repaying') &&
          Number(row.outstanding_amount ?? 0) > 0,
        onClick: (row) => openDialog('repay', row),
      },
    ],
    [openDetail, openDialog, runSimple]
  );

  const dialogTitle =
    dialog?.kind === 'reject'
      ? i18n.t('finance.loan_page.k19')
      : dialog?.kind === 'disburse'
        ? i18n.t('finance.loan_page.k20')
        : i18n.t('finance.loan_page.k21');

  return (
    <>
      <CrudPage
        schema={loanSchema}
        apiAdapter={apiAdapter}
        rowActionGuard={(action, row) =>
          row.status === 'draft' && (action === 'edit' || action === 'delete')
        }
        customRowActions={customRowActions}
        breadcrumbs={[
          { label: i18n.t('finance.loan_page.k22') },
          { label: i18n.t('finance.loan.k8') },
        ]}
      />

      <Dialog
        open={!!dialog}
        onClose={() => (busy ? undefined : setDialog(null))}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{dialogTitle}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            {dialog?.kind === 'reject' ? (
              <TextField
                label={i18n.t('finance.loan.k22')}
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
                label={
                  dialog.kind === 'disburse'
                    ? i18n.t('finance.loan.k20')
                    : i18n.t('finance.loan_page.k23')
                }
                type='date'
                value={actionDate}
                onChange={(e) => setActionDate(e.target.value)}
                fullWidth
              />
            ) : null}

            {dialog?.kind === 'repay' ? (
              <>
                <TextField
                  label={i18n.t('finance.loan_page.k24')}
                  type='number'
                  value={amount}
                  onChange={(e) => setAmount(e.target.value)}
                  required
                  fullWidth
                  helperText={
                    dialog.maxAmount
                      ? i18n.t('finance.loan_page.k25', { amount: dialog.maxAmount.toFixed(2) })
                      : undefined
                  }
                />
                <TextField
                  select
                  label={i18n.t('finance.loan_page.k26')}
                  value={method}
                  onChange={(e) => setMethod(e.target.value)}
                  fullWidth
                >
                  <MenuItem value='bank'>{i18n.t('finance.loan_page.k27')}</MenuItem>
                  <MenuItem value='cash'>{i18n.t('finance.loan_page.k28')}</MenuItem>
                  <MenuItem value='payroll'>{i18n.t('finance.loan_page.k29')}</MenuItem>
                  <MenuItem value='other'>{i18n.t('finance.loan_page.k30')}</MenuItem>
                </TextField>
                <TextField
                  label={i18n.t('finance.loan_page.k31')}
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
                label={
                  dialog.kind === 'disburse'
                    ? i18n.t('finance.loan.k21')
                    : i18n.t('finance.loan_page.k32')
                }
                value={voucherNo}
                onChange={(e) => setVoucherNo(e.target.value)}
                fullWidth
              />
            ) : null}

            {dialog?.kind === 'disburse' ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('finance.loan_page.k33')}
              </Typography>
            ) : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setDialog(null)}
            disabled={busy}
          >
            {i18n.t('finance.loan_page.k34')}
          </Button>
          <Button
            onClick={() => void confirmDialog()}
            variant='contained'
            disabled={busy}
          >
            {i18n.t('finance.loan_page.k35')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!detail}
        onClose={() => setDetail(null)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{i18n.t('finance.loan.k29')}</DialogTitle>
        <DialogContent dividers>
          {detail ? (
            <Stack spacing={2}>
              <Stack
                direction='row'
                spacing={2}
                sx={{ flexWrap: 'wrap', rowGap: 2 }}
              >
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k10')}
                  </Typography>
                  <Typography sx={{ fontWeight: 600 }}>{detail.loan_no || '-'}</Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k11')}
                  </Typography>
                  <Typography>{detail.employee_name || detail.employee_id}</Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k13')}
                  </Typography>
                  <Typography>{detail.department || '-'}</Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k19')}
                  </Typography>
                  <Typography>{statusLabel(detail.status)}</Typography>
                </Box>
              </Stack>
              <Stack
                direction='row'
                spacing={2}
                sx={{ flexWrap: 'wrap', rowGap: 2 }}
              >
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k14')}
                  </Typography>
                  <Typography>{formatMoneyText(detail.amount)}</Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k15')}
                  </Typography>
                  <Typography>{formatMoneyText(detail.repaid_amount)}</Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k16')}
                  </Typography>
                  <Typography sx={{ fontWeight: 600 }}>
                    {formatMoneyText(detail.outstanding_amount)}
                  </Typography>
                </Box>
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k21')}
                  </Typography>
                  <Typography>{detail.voucher_no || '-'}</Typography>
                </Box>
              </Stack>
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {i18n.t('finance.loan.k17')}
                </Typography>
                <Typography>{detail.purpose || '-'}</Typography>
              </Box>
              {detail.reject_reason ? (
                <Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('finance.loan.k22')}
                  </Typography>
                  <Typography color='error'>{detail.reject_reason}</Typography>
                </Box>
              ) : null}
              <Divider />
              <Typography variant='subtitle2'>{i18n.t('finance.loan_page.k42')}</Typography>
              {detail.repayments && detail.repayments.length > 0 ? (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('finance.loan_page.k23')}</TableCell>
                      <TableCell align='right'>{i18n.t('finance.loan_page.k43')}</TableCell>
                      <TableCell>{i18n.t('finance.loan_page.k26')}</TableCell>
                      <TableCell>{i18n.t('finance.loan_page.k44')}</TableCell>
                      <TableCell>{i18n.t('finance.loan.k23')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {detail.repayments.map((item, idx) => (
                      <TableRow key={item.id || `${item.repayment_date}-${idx}`}>
                        <TableCell>{item.repayment_date}</TableCell>
                        <TableCell align='right'>{formatMoneyText(item.amount)}</TableCell>
                        <TableCell>{methodLabel(item.method)}</TableCell>
                        <TableCell>{item.voucher_no || '-'}</TableCell>
                        <TableCell>{item.note || '-'}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {i18n.t('finance.loan_page.k45')}
                </Typography>
              )}
            </Stack>
          ) : null}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDetail(null)}>{i18n.t('finance.loan_page.k46')}</Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
