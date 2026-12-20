import { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { FormDialog, FormSelect, Dialog } from '@/components/common';
import { prepaymentSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useNotificationStore } from '@/store';
import { formatMoney } from '@/utils/format';
import {
  Stack,
  TextField,
  Typography,
  FormHelperText,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Box,
  Button,
} from '@mui/material';
import type { ApiResponse } from '@/types/finance';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import PrepaymentReconciliationDialog from './PrepaymentReconciliationDialog';

const normalizeCurrency = (c: unknown): string =>
  String(c ?? '')
    .trim()
    .toUpperCase() || 'CNY';

const normalizeCustomerName = (name?: string | null): string =>
  String(name ?? '')
    .trim()
    .replace(/\s+/g, ' ')
    .toLowerCase();

const sameCustomer = (
  targetCid?: string | null,
  targetName?: string | null,
  recCid?: string | null,
  recName?: string | null
): boolean => {
  const tid = String(targetCid ?? '').trim();
  const rid = String(recCid ?? '').trim();
  if (tid && rid) return tid === rid;
  const tn = normalizeCustomerName(targetName);
  const rn = normalizeCustomerName(recName);
  if (tn || rn) return tn !== '' && tn === rn;
  return true;
};

// 可冲抵应收候选（运行时字段以后端应收出参为准）
interface ClaimReceivable {
  id: string;
  receivable_no?: string;
  invoice_no?: string;
  customer_id?: string;
  customer_name?: string;
  amount?: number;
  currency?: string;
  received_amount?: number;
  balance?: number;
  settlement_status?: string;
}

const apiAdapter = {
  list: async (params?: Record<string, unknown>) => {
    const res = await financeApi.prepayment.list(
      params as Parameters<typeof financeApi.prepayment.list>[0]
    );
    return {
      data: (res.data?.items ?? []) as unknown as Record<string, unknown>[],
      total: res.data?.total ?? 0,
    };
  },
  get: async (id: string) => {
    const res = await financeApi.prepayment.get(id);
    return (res.data ?? {}) as unknown as Record<string, unknown>;
  },
  create: async (data: Record<string, unknown>) => {
    const res = await financeApi.prepayment.create(
      data as unknown as Parameters<typeof financeApi.prepayment.create>[0]
    );
    return (res.data ?? {}) as unknown as Record<string, unknown>;
  },
  // 后端无预收编辑/删除端点；actions 未挂 edit/delete，占位避免类型缺口
  update: async (): Promise<Record<string, unknown>> => {
    throw new Error(i18n.t('finance.prepayment.k22'));
  },
  delete: async (): Promise<void> => {
    throw new Error(i18n.t('finance.prepayment.k22'));
  },
};

export default function FinancePrepaymentPage() {
  const { t } = useTranslation('finance');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [applyTarget, setApplyTarget] = useState<Record<string, unknown> | null>(null);
  const [selectedReceivableId, setSelectedReceivableId] = useState('');
  const [amountInput, setAmountInput] = useState('');
  const [submitting, setSubmitting] = useState(false);

  // F-U3 详情抽屉：列表行先行展示，再远程拉详情回填冲抵追溯明细
  const [detailRow, setDetailRow] = useState<Record<string, unknown> | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);

  // F-L3 预收 ↔ 2203 只读对账视图
  const [reconcileOpen, setReconcileOpen] = useState(false);

  const receivableOptions = useQuery({
    queryKey: [...QUERY_KEYS.FINANCE.RECEIVABLES, 'prepay-apply-options'],
    queryFn: async (): Promise<ClaimReceivable[]> => {
      const res = await financeApi.receivablePayable.listSalesInvoices();
      if (res.success && res.data) return (res.data.items || []) as unknown as ClaimReceivable[];
      return [];
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const targetCid = applyTarget?.customer_id as string | undefined;
  const targetName = applyTarget?.customer_name as string | undefined;
  const targetHasCustomerBasis =
    Boolean(String(targetCid ?? '').trim()) || Boolean(normalizeCustomerName(targetName));

  const allOpenReceivables = useMemo(
    () =>
      (receivableOptions.data || []).filter(
        (r) => r.settlement_status === 'unpaid' || r.settlement_status === 'partial'
      ),
    [receivableOptions.data]
  );
  const openReceivables = useMemo(() => {
    if (!targetHasCustomerBasis) return allOpenReceivables;
    return allOpenReceivables.filter((r) =>
      sameCustomer(targetCid, targetName, r.customer_id, r.customer_name)
    );
  }, [allOpenReceivables, targetCid, targetName, targetHasCustomerBasis]);

  const applyActions: RowAction[] = useMemo(
    () => [
      {
        key: 'view-prepayment',
        label: i18n.t('common.view', i18n.t('components.crud_page.k0')),
        color: 'primary',
        onClick: (row) => void openDetail(row),
      },
      {
        key: 'apply-prepayment',
        label: i18n.t('finance.prepayment.k13'),
        color: 'success',
        show: (row) => row.status === 'open',
        onClick: (row) => openApply(row),
      },
    ],
    []
  );

  const openDetail = async (row: Record<string, unknown>) => {
    setDetailRow(row);
    setDetailLoading(true);
    try {
      const full = await apiAdapter.get(String(row.id));
      setDetailRow((prev) => ({ ...(prev ?? {}), ...full }));
    } catch {
      // 详情拉取失败保留列表行，冲抵明细按空态展示
    } finally {
      setDetailLoading(false);
    }
  };

  const closeDetail = () => {
    setDetailRow(null);
    setDetailLoading(false);
  };

  const openApply = (row: Record<string, unknown>) => {
    setApplyTarget(row);
    setSelectedReceivableId('');
    setAmountInput(row.balance != null ? String(row.balance) : '');
  };

  const closeDialog = () => {
    setApplyTarget(null);
    setSelectedReceivableId('');
    setAmountInput('');
    setSubmitting(false);
  };

  const prepaymentBalance = Number(applyTarget?.balance ?? 0);
  const selectedReceivable = allOpenReceivables.find((r) => r.id === selectedReceivableId);
  const receivableBalance = selectedReceivable
    ? Number(
        selectedReceivable.balance ??
          Number(selectedReceivable.amount ?? 0) - Number(selectedReceivable.received_amount ?? 0)
      )
    : undefined;
  const enteredAmount = Number(amountInput);

  const currencyMismatch =
    selectedReceivable != null &&
    normalizeCurrency(selectedReceivable.currency) !== normalizeCurrency(applyTarget?.currency);

  const validationError = (() => {
    if (!selectedReceivableId) return i18n.t('finance.prepayment.k17');
    if (!amountInput || Number.isNaN(enteredAmount) || enteredAmount <= 0)
      return i18n.t('finance.prepayment.k18');
    if (enteredAmount > prepaymentBalance) return i18n.t('finance.prepayment.k16');
    if (receivableBalance != null && enteredAmount > receivableBalance)
      return i18n.t('finance.prepayment.k20');
    if (currencyMismatch) return i18n.t('finance.prepayment.k19');
    return '';
  })();
  const canSubmit = !validationError && !submitting;

  const receivableSelectOptions = openReceivables.map((r) => ({
    value: String(r.id),
    label: `${r.receivable_no ?? r.invoice_no ?? r.id} · ${r.customer_name ?? ''} · ${formatMoney(
      r.balance ?? Number(r.amount ?? 0) - Number(r.received_amount ?? 0)
    )} ${normalizeCurrency(r.currency)}`,
  }));

  const confirmApply = async () => {
    if (!applyTarget || !canSubmit) return;
    setSubmitting(true);
    try {
      const res: ApiResponse<unknown> = await financeApi.prepayment.apply(String(applyTarget.id), {
        receivable_id: selectedReceivableId,
        amount: enteredAmount,
      });
      if (!res.success) {
        throw new Error(res.message || i18n.t('finance.prepayment.k15'));
      }
      addNotification({
        title: i18n.t('common.success'),
        message: i18n.t('finance.prepayment.k15'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: ['financePrepayment'],
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.FINANCE.RECEIVABLES,
        exact: false,
        refetchType: 'active',
      });
      closeDialog();
    } catch (err) {
      addNotification({
        title: i18n.t('common.error'),
        message: err instanceof Error ? err.message : i18n.t('finance.prepayment.k15'),
        type: 'error',
      });
      setSubmitting(false);
    }
  };

  const detailApplications = Array.isArray(detailRow?.applications)
    ? (detailRow!.applications as Record<string, unknown>[])
    : [];

  const detailStatusLabel =
    detailRow?.status === 'settled'
      ? i18n.t('finance.prepayment.k9')
      : i18n.t('finance.prepayment.k8');

  const formatDate = (v: unknown): string => (typeof v === 'string' && v ? v.slice(0, 10) : '-');

  const detailFields: Array<{ label: string; value: React.ReactNode }> = [
    { label: i18n.t('finance.prepayment.k24'), value: String(detailRow?.customer_name ?? '-') },
    { label: i18n.t('finance.prepayment.k2'), value: String(detailRow?.currency ?? '-') },
    { label: i18n.t('finance.prepayment.k3'), value: formatMoney(detailRow?.amount as number) },
    { label: i18n.t('finance.prepayment.k4'), value: formatMoney(detailRow?.balance as number) },
    { label: i18n.t('finance.prepayment.k5'), value: detailStatusLabel },
    {
      label: i18n.t('finance.prepayment.k25'),
      value: String(detailRow?.source_collection_id ?? '-'),
    },
    { label: i18n.t('finance.prepayment.k7'), value: formatDate(detailRow?.created_at) },
    { label: i18n.t('finance.prepayment.k26'), value: formatDate(detailRow?.updated_at) },
    { label: i18n.t('finance.prepayment.k6'), value: String(detailRow?.remark ?? '-') },
  ];

  return (
    <>
      <CrudPage
        schema={prepaymentSchema}
        apiAdapter={apiAdapter}
        customRowActions={applyActions}
        headerContent={
          <Box sx={{ display: 'flex', justifyContent: 'flex-end' }}>
            <Button
              variant='outlined'
              onClick={() => setReconcileOpen(true)}
            >
              {t('finance.prepayment.k32')}
            </Button>
          </Box>
        }
        breadcrumbs={[
          { label: t('finance.finance_prepayment_page.k1') },
          { label: t('finance.finance_prepayment_page.k0') },
        ]}
      />

      <Dialog
        open={!!detailRow}
        onClose={closeDetail}
        title={i18n.t('finance.prepayment.k0')}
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

          <Typography variant='subtitle2'>{i18n.t('finance.prepayment.k27')}</Typography>
          <Table size='small'>
            <TableHead>
              <TableRow sx={{ bgcolor: 'var(--surface-2)' }}>
                <TableCell sx={{ fontWeight: 600 }}>{i18n.t('finance.prepayment.k28')}</TableCell>
                <TableCell sx={{ fontWeight: 600 }}>{i18n.t('finance.prepayment.k29')}</TableCell>
                <TableCell sx={{ fontWeight: 600 }}>{i18n.t('finance.prepayment.k30')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {detailLoading ? (
                <TableRow>
                  <TableCell colSpan={3}>
                    <FormHelperText>{i18n.t('common.loading')}</FormHelperText>
                  </TableCell>
                </TableRow>
              ) : detailApplications.length === 0 ? (
                <TableRow>
                  <TableCell colSpan={3}>
                    <FormHelperText>{i18n.t('finance.prepayment.k31')}</FormHelperText>
                  </TableCell>
                </TableRow>
              ) : (
                detailApplications.map((app) => (
                  <TableRow key={String(app.id)}>
                    <TableCell>
                      {String(app.invoice_no ?? app.customer_name ?? app.receivable_id ?? '-')}
                    </TableCell>
                    <TableCell>
                      {formatMoney(app.amount as number)} {String(app.currency ?? '')}
                    </TableCell>
                    <TableCell>{formatDate(app.applied_at)}</TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
        </Stack>
      </Dialog>

      <FormDialog
        open={!!applyTarget}
        title={i18n.t('finance.prepayment.k13')}
        onClose={closeDialog}
        onSubmit={confirmApply}
        loading={submitting}
        disableSubmit={!canSubmit}
        confirmText={i18n.t('finance.prepayment.k14')}
      >
        <Stack
          spacing={2}
          sx={{ mt: 1 }}
        >
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('finance.prepayment.k23', {
              v1: applyTarget?.customer_name ?? '',
              v2: formatMoney(prepaymentBalance),
            })}
          </Typography>

          <FormSelect
            name='apply-receivable'
            label={i18n.t('finance.prepayment.k11')}
            options={receivableSelectOptions}
            value={selectedReceivableId}
            onChange={(value) => setSelectedReceivableId(String(value ?? ''))}
            error={!selectedReceivableId ? i18n.t('finance.prepayment.k17') : undefined}
            required
          />

          {!targetHasCustomerBasis && (
            <FormHelperText>{i18n.t('finance.receipt.k63')}</FormHelperText>
          )}
          {targetHasCustomerBasis && openReceivables.length === 0 && (
            <FormHelperText error>{i18n.t('finance.receipt.k62')}</FormHelperText>
          )}

          {selectedReceivable != null && (
            <Typography variant='body2'>
              {i18n.t('finance.receipt.k56')}:{' '}
              {formatMoney(
                selectedReceivable.balance ??
                  Number(selectedReceivable.amount ?? 0) -
                    Number(selectedReceivable.received_amount ?? 0)
              )}{' '}
              {normalizeCurrency(selectedReceivable.currency)}
            </Typography>
          )}

          <TextField
            label={i18n.t('finance.prepayment.k12')}
            type='number'
            fullWidth
            value={amountInput}
            onChange={(e) => setAmountInput(e.target.value)}
            slotProps={{ htmlInput: { min: 0, step: '0.01' } }}
            helperText={`${i18n.t('finance.prepayment.k4')}: ${formatMoney(prepaymentBalance)}`}
          />

          {validationError && <FormHelperText error>{validationError}</FormHelperText>}
        </Stack>
      </FormDialog>

      <PrepaymentReconciliationDialog
        open={reconcileOpen}
        onClose={() => setReconcileOpen(false)}
      />
    </>
  );
}
