import { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { FormDialog, FormSelect, Dialog } from '@/components/common';
import { refundSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useNotificationStore } from '@/store';
import { formatMoney } from '@/utils/format';
import { Stack, TextField, Typography, FormHelperText, Box, Button } from '@mui/material';
import type { ApiResponse } from '@/types/finance';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

// 可退预收候选（运行时字段以后端预收出参为准）
interface RefundablePrepayment {
  id: string;
  customer_id?: string;
  customer_name?: string;
  currency?: string;
  amount?: number;
  balance?: number;
  status?: string;
}

const normalizeCurrency = (c: unknown): string =>
  String(c ?? '')
    .trim()
    .toUpperCase() || 'CNY';

const SOURCE_LABEL: Record<string, string> = {
  prepayment: i18n.t('finance.refund.k4'),
  receivable: i18n.t('finance.refund.k5'),
  collection: i18n.t('finance.refund.k6'),
};

const STATUS_LABEL: Record<string, string> = {
  pending: i18n.t('finance.refund.k11'),
  approved: i18n.t('finance.refund.k12'),
  refunded: i18n.t('finance.refund.k13'),
  rejected: i18n.t('finance.refund.k14'),
};

const apiAdapter = {
  list: async (params?: Record<string, unknown>) => {
    const res = await financeApi.refund.list(
      params as Parameters<typeof financeApi.refund.list>[0]
    );
    return {
      data: (res.data?.items ?? []) as unknown as Record<string, unknown>[],
      total: res.data?.total ?? 0,
    };
  },
  get: async (id: string) => {
    const res = await financeApi.refund.get(id);
    return (res.data ?? {}) as unknown as Record<string, unknown>;
  },
  // 退款申请走申请弹窗直调 create；台账无编辑/删除端点，占位避免类型缺口
  create: async (data: Record<string, unknown>) => {
    const res = await financeApi.refund.create(
      data as unknown as Parameters<typeof financeApi.refund.create>[0]
    );
    return (res.data ?? {}) as unknown as Record<string, unknown>;
  },
  update: async (): Promise<Record<string, unknown>> => {
    throw new Error(i18n.t('finance.refund.k41'));
  },
  delete: async (): Promise<void> => {
    throw new Error(i18n.t('finance.refund.k41'));
  },
};

export default function FinanceRefundPage() {
  const { t } = useTranslation('finance');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  // 申请退款弹窗
  const [applyOpen, setApplyOpen] = useState(false);
  const [selectedPrepaymentId, setSelectedPrepaymentId] = useState('');
  const [amountInput, setAmountInput] = useState('');
  const [reasonInput, setReasonInput] = useState('');
  const [submitting, setSubmitting] = useState(false);

  // 驳回弹窗
  const [rejectRow, setRejectRow] = useState<Record<string, unknown> | null>(null);
  const [rejectReason, setRejectReason] = useState('');
  const [rejectSubmitting, setRejectSubmitting] = useState(false);

  // 详情抽屉
  const [detailRow, setDetailRow] = useState<Record<string, unknown> | null>(null);

  const prepaymentOptions = useQuery({
    queryKey: [...QUERY_KEYS.FINANCE.RECEIVABLES, 'refund-prepay-options'],
    queryFn: async (): Promise<RefundablePrepayment[]> => {
      const res = await financeApi.prepayment.list({ status: 'open', page_size: 200 });
      if (res.success && res.data)
        return (res.data.items || []) as unknown as RefundablePrepayment[];
      return [];
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const openPrepayments = useMemo(
    () => (prepaymentOptions.data || []).filter((p) => Number(p.balance ?? 0) > 0),
    [prepaymentOptions.data]
  );

  const selectedPrepayment = openPrepayments.find((p) => p.id === selectedPrepaymentId);
  const prepaymentBalance = Number(selectedPrepayment?.balance ?? 0);
  const enteredAmount = Number(amountInput);

  const validationError = (() => {
    if (!selectedPrepaymentId) return i18n.t('finance.refund.k25');
    if (!amountInput || Number.isNaN(enteredAmount) || enteredAmount <= 0)
      return i18n.t('finance.refund.k24');
    if (enteredAmount > prepaymentBalance) return i18n.t('finance.refund.k23');
    return '';
  })();
  const canSubmit = !validationError && !submitting;

  const prepaymentSelectOptions = openPrepayments.map((p) => ({
    value: String(p.id),
    label: `${p.customer_name ?? ''} · ${formatMoney(p.balance)} ${normalizeCurrency(p.currency)}`,
  }));

  const invalidateRefunds = () => {
    queryClient.invalidateQueries({
      queryKey: ['financeRefund'],
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.FINANCE.RECEIVABLES,
      exact: false,
      refetchType: 'active',
    });
  };

  const notifyError = (message: string) =>
    addNotification({ title: i18n.t('common.error'), message, type: 'error' });

  const notifySuccess = (message: string) =>
    addNotification({ title: i18n.t('common.success'), message, type: 'success' });

  /** 通用动作执行：审批通过 / 执行退款 / 撤回；驳回走独立弹窗 */
  const runAction = async (
    row: Record<string, unknown>,
    action: 'approve' | 'execute' | 'cancel',
    successMsg: string
  ) => {
    const id = String(row.id ?? '');
    if (!id) {
      notifyError(i18n.t('finance.refund.k41'));
      return;
    }
    try {
      const res: ApiResponse<unknown> =
        action === 'approve'
          ? await financeApi.refund.approve(id)
          : action === 'execute'
            ? await financeApi.refund.execute(id)
            : await financeApi.refund.cancel(id);
      if (!res.success) throw new Error(res.message || i18n.t('finance.refund.k41'));
      notifySuccess(res.message || successMsg);
      invalidateRefunds();
    } catch (err) {
      notifyError(err instanceof Error ? err.message : i18n.t('finance.refund.k41'));
    }
  };

  const openDetail = async (row: Record<string, unknown>) => {
    setDetailRow(row);
    try {
      const full = await apiAdapter.get(String(row.id));
      setDetailRow((prev) => ({ ...(prev ?? {}), ...full }));
    } catch {
      // 详情拉取失败保留列表行
    }
  };

  const openReject = (row: Record<string, unknown>) => {
    setRejectRow(row);
    setRejectReason('');
  };

  const closeReject = () => {
    setRejectRow(null);
    setRejectReason('');
    setRejectSubmitting(false);
  };

  const confirmReject = async () => {
    if (!rejectRow || rejectSubmitting) return;
    if (!rejectReason.trim()) {
      notifyError(i18n.t('finance.refund.k34'));
      return;
    }
    setRejectSubmitting(true);
    try {
      const res = await financeApi.refund.reject(String(rejectRow.id), {
        reason: rejectReason.trim(),
      });
      if (!res.success) throw new Error(res.message || i18n.t('finance.refund.k41'));
      notifySuccess(res.message || i18n.t('finance.refund.k38'));
      invalidateRefunds();
      closeReject();
    } catch (err) {
      notifyError(err instanceof Error ? err.message : i18n.t('finance.refund.k41'));
      setRejectSubmitting(false);
    }
  };

  const closeApply = () => {
    setApplyOpen(false);
    setSelectedPrepaymentId('');
    setAmountInput('');
    setReasonInput('');
    setSubmitting(false);
  };

  const openApply = () => {
    setSelectedPrepaymentId('');
    setAmountInput('');
    setReasonInput('');
    setSubmitting(false);
    setApplyOpen(true);
  };

  const confirmApply = async () => {
    if (!canSubmit || !selectedPrepayment) return;
    setSubmitting(true);
    try {
      const res = await financeApi.refund.create({
        source_type: 'prepayment',
        source_id: selectedPrepayment.id,
        amount: enteredAmount,
        reason: reasonInput.trim() || undefined,
        currency: normalizeCurrency(selectedPrepayment.currency),
      });
      if (!res.success) throw new Error(res.message || i18n.t('finance.refund.k41'));
      notifySuccess(res.message || i18n.t('finance.refund.k36'));
      invalidateRefunds();
      closeApply();
    } catch (err) {
      notifyError(err instanceof Error ? err.message : i18n.t('finance.refund.k41'));
      setSubmitting(false);
    }
  };

  const rowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'view-refund',
        label: i18n.t('common.view', i18n.t('finance.refund.k42')),
        color: 'primary',
        onClick: (row) => void openDetail(row),
      },
      {
        key: 'approve-refund',
        label: i18n.t('finance.refund.k27'),
        color: 'success',
        show: (row) => row.status === 'pending',
        confirm: true,
        confirmMessage: i18n.t('finance.refund.k31'),
        onClick: (row) => void runAction(row, 'approve', i18n.t('finance.refund.k37')),
      },
      {
        key: 'reject-refund',
        label: i18n.t('finance.refund.k28'),
        color: 'error',
        show: (row) => row.status === 'pending',
        onClick: (row) => openReject(row),
      },
      {
        key: 'execute-refund',
        label: i18n.t('finance.refund.k29'),
        color: 'info',
        show: (row) => row.status === 'approved',
        confirm: true,
        confirmMessage: i18n.t('finance.refund.k32'),
        onClick: (row) => void runAction(row, 'execute', i18n.t('finance.refund.k39')),
      },
      {
        key: 'cancel-refund',
        label: i18n.t('finance.refund.k30'),
        color: 'warning',
        show: (row) => row.status === 'pending' || row.status === 'approved',
        confirm: true,
        confirmMessage: i18n.t('finance.refund.k33'),
        onClick: (row) => void runAction(row, 'cancel', i18n.t('finance.refund.k40')),
      },
    ],
    []
  );

  const formatDate = (v: unknown): string => (typeof v === 'string' && v ? v.slice(0, 10) : '-');

  const detailFields: Array<{ label: string; value: React.ReactNode }> = [
    { label: i18n.t('finance.refund.k1'), value: String(detailRow?.refund_no ?? '-') },
    { label: i18n.t('finance.refund.k2'), value: String(detailRow?.customer_name ?? '-') },
    {
      label: i18n.t('finance.refund.k3'),
      value:
        SOURCE_LABEL[String(detailRow?.source_type ?? '')] ?? String(detailRow?.source_type ?? '-'),
    },
    { label: i18n.t('finance.refund.k7'), value: String(detailRow?.currency ?? '-') },
    { label: i18n.t('finance.refund.k8'), value: formatMoney(detailRow?.amount as number) },
    {
      label: i18n.t('finance.refund.k10'),
      value: STATUS_LABEL[String(detailRow?.status ?? '')] ?? String(detailRow?.status ?? '-'),
    },
    { label: i18n.t('finance.refund.k9'), value: String(detailRow?.reason ?? '-') },
    { label: i18n.t('finance.refund.k15'), value: String(detailRow?.reject_reason ?? '-') },
    { label: i18n.t('finance.refund.k16'), value: String(detailRow?.applicant_id ?? '-') },
    { label: i18n.t('finance.refund.k17'), value: String(detailRow?.approver_id ?? '-') },
    { label: i18n.t('finance.refund.k18'), value: formatDate(detailRow?.approved_at) },
    { label: i18n.t('finance.refund.k19'), value: formatDate(detailRow?.refunded_at) },
    { label: i18n.t('finance.refund.k20'), value: formatDate(detailRow?.created_at) },
  ];

  return (
    <>
      <CrudPage
        schema={refundSchema}
        apiAdapter={apiAdapter}
        customRowActions={rowActions}
        headerContent={
          <Box sx={{ display: 'flex', justifyContent: 'flex-end' }}>
            <Button
              variant='contained'
              onClick={openApply}
            >
              {t('finance.refund.k21')}
            </Button>
          </Box>
        }
        breadcrumbs={[
          { label: t('finance.finance_refund_page.k1') },
          { label: t('finance.finance_refund_page.k0') },
        ]}
      />

      <Dialog
        open={!!detailRow}
        onClose={() => setDetailRow(null)}
        title={i18n.t('finance.refund.k0')}
        maxWidth='md'
      >
        <Stack
          spacing={2}
          sx={{ mt: 1 }}
        >
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
              gap: 1.5,
            }}
          >
            {detailFields.map((f) => (
              <Box key={f.label}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {f.label}
                </Typography>
                <Typography variant='body2'>{f.value}</Typography>
              </Box>
            ))}
          </Box>
        </Stack>
      </Dialog>

      <FormDialog
        open={applyOpen}
        title={i18n.t('finance.refund.k21')}
        onClose={closeApply}
        onSubmit={confirmApply}
        loading={submitting}
        disableSubmit={!canSubmit}
        confirmText={i18n.t('finance.refund.k35')}
      >
        <Stack
          spacing={2}
          sx={{ mt: 1 }}
        >
          <FormSelect
            name='refund-prepayment'
            label={i18n.t('finance.refund.k22')}
            options={prepaymentSelectOptions}
            value={selectedPrepaymentId}
            onChange={(value) => setSelectedPrepaymentId(String(value ?? ''))}
            error={!selectedPrepaymentId ? i18n.t('finance.refund.k25') : undefined}
            required
          />
          {openPrepayments.length === 0 && (
            <FormHelperText error>{i18n.t('finance.refund.k43')}</FormHelperText>
          )}
          {selectedPrepayment != null && (
            <Typography variant='body2'>
              {i18n.t('finance.refund.k26')}: {formatMoney(prepaymentBalance)}{' '}
              {normalizeCurrency(selectedPrepayment.currency)}
            </Typography>
          )}
          <TextField
            label={i18n.t('finance.refund.k8')}
            type='number'
            fullWidth
            value={amountInput}
            onChange={(e) => setAmountInput(e.target.value)}
            slotProps={{ htmlInput: { min: 0, step: '0.01' } }}
            helperText={`${i18n.t('finance.refund.k26')}: ${formatMoney(prepaymentBalance)}`}
          />
          <TextField
            label={i18n.t('finance.refund.k9')}
            fullWidth
            multiline
            rows={3}
            value={reasonInput}
            onChange={(e) => setReasonInput(e.target.value)}
          />
          {validationError && <FormHelperText error>{validationError}</FormHelperText>}
        </Stack>
      </FormDialog>

      <FormDialog
        open={!!rejectRow}
        title={i18n.t('finance.refund.k28')}
        onClose={closeReject}
        onSubmit={confirmReject}
        loading={rejectSubmitting}
        disableSubmit={!rejectReason.trim()}
        confirmText={i18n.t('finance.refund.k35')}
      >
        <Stack
          spacing={2}
          sx={{ mt: 1 }}
        >
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('finance.refund.k1')}: {String(rejectRow?.refund_no ?? rejectRow?.id ?? '-')}
          </Typography>
          <TextField
            label={i18n.t('finance.refund.k34')}
            fullWidth
            multiline
            rows={3}
            value={rejectReason}
            onChange={(e) => setRejectReason(e.target.value)}
            error={!rejectReason.trim()}
            required
          />
        </Stack>
      </FormDialog>
    </>
  );
}
