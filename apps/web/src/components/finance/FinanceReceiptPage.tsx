import { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { FormDialog, FormSelect, ConfirmDialog } from '@/components/common';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { receiptSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useNotificationStore } from '@/store';
import { formatMoney } from '@/utils/format';
import { Stack, TextField, Typography, FormHelperText } from '@mui/material';
import type { ApiResponse, CollectionRecord } from '@/types/finance';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter({
  list: (params?: Record<string, unknown>) => financeApi.receivablePayable.listCollections(params),
  create: (data: unknown) =>
    financeApi.receivablePayable.createCollection(
      data as Parameters<typeof financeApi.receivablePayable.createCollection>[0]
    ),
  // 原先是空壳：update 直接把入参当结果返回、delete 直接返回 undefined，
  // 用户点保存/删除都"看起来成功"，实际没有任何请求
  update: async (id: string, data: unknown) => {
    return financeApi.receivablePayable.updateCollection(id, data as Partial<CollectionRecord>);
  },
  delete: async (id: string) => {
    return financeApi.receivablePayable.deleteCollection(id);
  },
});

const normalizeCurrency = (c: unknown): string =>
  String(c ?? '')
    .trim()
    .toUpperCase() || 'CNY';

// 可挂接应收候选（运行时字段以后端应收出参为准；生成物 SalesInvoice 未含进度/余额字段，本地补形状）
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

// 客户名规范化（对齐后端决策 7 口径）：trim 首尾、合并内部连续空白、小写；不做全半角/拼音/子串。
const normalizeCustomerName = (name?: string | null): string =>
  String(name ?? '')
    .trim()
    .replace(/\s+/g, ' ')
    .toLowerCase();

// 同客户判定：双方 id 都在按 id；否则退规范化名称；两侧均无客户依据（历史脏行）同组放行。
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

export default function FinanceReceiptPage() {
  const { t } = useTranslation('finance');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [writeOffTarget, setWriteOffTarget] = useState<Record<string, unknown> | null>(null);
  // B1 分摊：'writeoff' 单笔核销/认领核销；'allocate' 一对多分次分摊到指定应收；
  // 'attach' 仅挂接应收（只建关系，不核销、不改金额/状态）
  const [actionMode, setActionMode] = useState<'writeoff' | 'allocate' | 'attach'>('writeoff');
  // 解绑二次确认目标（已挂接收款回待认领）
  const [detachTarget, setDetachTarget] = useState<Record<string, unknown> | null>(null);
  const [selectedReceivableId, setSelectedReceivableId] = useState('');
  const [amountInput, setAmountInput] = useState('');
  const [submitting, setSubmitting] = useState(false);

  // 可挂接的应收候选：未收讫（unpaid / partial）台账；已收讫 / 已核销不参与认领
  const receivableOptions = useQuery({
    queryKey: [...QUERY_KEYS.FINANCE.RECEIVABLES, 'claim-options'],
    queryFn: async (): Promise<ClaimReceivable[]> => {
      const res = await financeApi.receivablePayable.listSalesInvoices();
      if (res.success && res.data) return (res.data.items || []) as unknown as ClaimReceivable[];
      return [];
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  const targetCid = writeOffTarget?.customer_id as string | undefined;
  const targetName = writeOffTarget?.customer_name as string | undefined;
  const targetHasCustomerBasis =
    Boolean(String(targetCid ?? '').trim()) || Boolean(normalizeCustomerName(targetName));

  const allOpenReceivables = useMemo(
    () =>
      (receivableOptions.data || []).filter(
        (r) => r.settlement_status === 'unpaid' || r.settlement_status === 'partial'
      ),
    [receivableOptions.data]
  );
  // 认领按收款客户收敛；收款无客户依据（历史脏行）时不收敛，列全量交人工核对
  const openReceivables = useMemo(() => {
    if (!targetHasCustomerBasis) return allOpenReceivables;
    return allOpenReceivables.filter((r) =>
      sameCustomer(targetCid, targetName, r.customer_id, r.customer_name)
    );
  }, [allOpenReceivables, targetCid, targetName, targetHasCustomerBasis]);

  const isAttach = actionMode === 'attach';

  // 收款核销 / 认领核销：pending / confirmed 可操作；已挂接走核销，待认领（unmatched）走认领挂接
  // B1 分摊：pending / confirmed 且仍有剩余可分摊金额的收款，可分次摊到不同应收
  const writeOffActions: RowAction[] = useMemo(
    () => [
      {
        key: 'write-off-collection',
        label: i18n.t('finance.receipt.k49'),
        color: 'warning',
        show: (row) =>
          !!row.receivable_id && (row.status === 'pending' || row.status === 'confirmed'),
        onClick: (row) => openDialog(row, 'writeoff'),
      },
      {
        key: 'claim-receivable',
        label: i18n.t('finance.receipt.k53'),
        color: 'info',
        show: (row) =>
          !row.receivable_id && (row.status === 'pending' || row.status === 'confirmed'),
        onClick: (row) => openDialog(row, 'writeoff'),
      },
      {
        key: 'attach-receivable',
        label: i18n.t('finance.receipt.k70'),
        color: 'info',
        show: (row) =>
          !row.receivable_id && (row.status === 'pending' || row.status === 'confirmed'),
        onClick: (row) => openDialog(row, 'attach'),
      },
      {
        key: 'detach-collection',
        label: i18n.t('finance.receipt.k71'),
        color: 'secondary',
        show: (row) =>
          !!row.receivable_id && (row.status === 'pending' || row.status === 'confirmed'),
        onClick: (row) => setDetachTarget(row),
      },
      {
        key: 'allocate-collection',
        label: i18n.t('finance.receipt.k64'),
        color: 'secondary',
        show: (row) => row.status === 'pending' || row.status === 'confirmed',
        onClick: (row) => openDialog(row, 'allocate'),
      },
    ],

    []
  );

  const openDialog = (row: Record<string, unknown>, mode: 'writeoff' | 'allocate' | 'attach') => {
    setWriteOffTarget(row);
    setActionMode(mode);
    setSelectedReceivableId(row.receivable_id ? String(row.receivable_id) : '');
    // 分摊默认填剩余可分摊额；核销默认填收款总额；仅挂接不录金额
    const fallbackAmount =
      mode === 'allocate'
        ? Number(row.remaining_amount ?? Number(row.amount ?? 0) - Number(row.applied_amount ?? 0))
        : row.amount;
    setAmountInput(mode === 'attach' ? '' : fallbackAmount != null ? String(fallbackAmount) : '');
  };

  const closeDialog = () => {
    setWriteOffTarget(null);
    setActionMode('writeoff');
    setSelectedReceivableId('');
    setAmountInput('');
    setSubmitting(false);
  };

  // ---- 派生与前端预校验（超余额 / 币种 / 并发仍由后端兜底）----
  const isClaim = !!writeOffTarget && !writeOffTarget.receivable_id;
  // 分摊模式必须显式选应收；认领核销 / 仅挂接（未挂接）也需选应收；已挂接核销沿用既有应收
  const needReceivable = actionMode === 'allocate' || isClaim || isAttach;
  const collectionAmount = Number(writeOffTarget?.amount ?? 0);
  const appliedAmount = Number(writeOffTarget?.applied_amount ?? 0);
  const remainingAmount = Number(
    writeOffTarget?.remaining_amount ?? collectionAmount - appliedAmount
  );
  // 核销上限 = 收款总额；分摊上限 = 收款剩余可分摊额
  const upperLimit = actionMode === 'allocate' ? remainingAmount : collectionAmount;
  const selectedReceivable = allOpenReceivables.find((r) => r.id === selectedReceivableId);
  const receivableBalance = selectedReceivable
    ? Number(
        selectedReceivable.balance ??
          Number(selectedReceivable.amount ?? 0) - Number(selectedReceivable.received_amount ?? 0)
      )
    : undefined;
  const enteredAmount = Number(amountInput);

  // 仅挂接（attach）按决策 6② 只校同客户，不校币种；币种一致校验留核销/分摊事务内
  const currencyMismatch =
    !isAttach &&
    needReceivable &&
    selectedReceivable != null &&
    normalizeCurrency(selectedReceivable.currency) !== normalizeCurrency(writeOffTarget?.currency);

  const validationError = (() => {
    if (needReceivable && !selectedReceivableId) return i18n.t('finance.receipt.k57');
    if (isAttach) return '';
    if (!amountInput || Number.isNaN(enteredAmount) || enteredAmount <= 0)
      return i18n.t('finance.receipt.k61');
    if (enteredAmount > upperLimit)
      return actionMode === 'allocate'
        ? i18n.t('finance.receipt.k67')
        : i18n.t('finance.receipt.k58');
    if (receivableBalance != null && enteredAmount > receivableBalance)
      return i18n.t('finance.receipt.k59');
    if (currencyMismatch) return i18n.t('finance.receipt.k60');
    return '';
  })();
  const canSubmit = !validationError && !submitting;

  const receivableSelectOptions = openReceivables.map((r) => ({
    value: String(r.id),
    label: `${r.receivable_no ?? r.invoice_no ?? r.id} · ${r.customer_name ?? ''} · ${formatMoney(
      r.balance ?? Number(r.amount ?? 0) - Number(r.received_amount ?? 0)
    )} ${normalizeCurrency(r.currency)}`,
  }));

  const confirmWriteOff = async () => {
    if (!writeOffTarget || !canSubmit) return;
    const receivableId = selectedReceivableId || String(writeOffTarget.receivable_id);
    const successKey =
      actionMode === 'allocate'
        ? 'finance.receipt.k68'
        : isAttach
          ? 'finance.receipt.k73'
          : 'finance.receipt.k52';
    setSubmitting(true);
    try {
      const payload = {
        collection_id: String(writeOffTarget.id),
        receivable_id: receivableId,
        amount: enteredAmount,
      };
      const res: ApiResponse<CollectionRecord> = isAttach
        ? await financeApi.receivablePayable.attachCollection({
            collection_id: payload.collection_id,
            receivable_id: payload.receivable_id,
          })
        : actionMode === 'allocate'
          ? await financeApi.receivablePayable.allocateCollection(payload)
          : await financeApi.receivablePayable.writeOffCollection(payload);
      if (!res.success) {
        throw new Error(res.message || i18n.t(successKey));
      }
      addNotification({
        title: i18n.t('common.success'),
        message: i18n.t(successKey),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: ['financeReceipt'],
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
        message: err instanceof Error ? err.message : i18n.t(successKey),
        type: 'error',
      });
      setSubmitting(false);
    }
  };

  // 解绑：清空挂接关系回待认领（不改金额/币种/状态）；终态锁定由后端兜底
  const confirmDetach = async () => {
    if (!detachTarget) return;
    const res = await financeApi.receivablePayable.detachCollection(String(detachTarget.id));
    if (!res.success) {
      throw new Error(res.message || i18n.t('finance.receipt.k74'));
    }
    addNotification({
      title: i18n.t('common.success'),
      message: i18n.t('finance.receipt.k74'),
      type: 'success',
    });
    queryClient.invalidateQueries({
      queryKey: ['financeReceipt'],
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.FINANCE.RECEIVABLES,
      exact: false,
      refetchType: 'active',
    });
    setDetachTarget(null);
  };

  return (
    <>
      <CrudPage
        schema={receiptSchema}
        apiAdapter={apiAdapter}
        customRowActions={writeOffActions}
        breadcrumbs={[
          { label: t('finance.finance_receipt_page.k1') },
          { label: t('finance.finance_receipt_page.k0') },
        ]}
      />

      <FormDialog
        open={!!writeOffTarget}
        title={
          isAttach
            ? i18n.t('finance.receipt.k72')
            : actionMode === 'allocate'
              ? i18n.t('finance.receipt.k65')
              : isClaim
                ? i18n.t('finance.receipt.k53')
                : i18n.t('finance.receipt.k50')
        }
        onClose={closeDialog}
        onSubmit={confirmWriteOff}
        loading={submitting}
        disableSubmit={!canSubmit}
        confirmText={
          isAttach
            ? i18n.t('finance.receipt.k76')
            : actionMode === 'allocate'
              ? i18n.t('finance.receipt.k65')
              : i18n.t('finance.receipt.k50')
        }
      >
        <Stack
          spacing={2}
          sx={{ mt: 1 }}
        >
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('finance.receipt.k51', {
              v1: writeOffTarget?.collection_no ?? '',
              v2: formatMoney(writeOffTarget?.amount as number),
            })}
          </Typography>

          {needReceivable && (
            <FormSelect
              name='claim-receivable'
              label={i18n.t('finance.receipt.k54')}
              options={receivableSelectOptions}
              value={selectedReceivableId}
              onChange={(value) => setSelectedReceivableId(String(value ?? ''))}
              error={
                needReceivable && !selectedReceivableId ? i18n.t('finance.receipt.k57') : undefined
              }
              required
            />
          )}

          {needReceivable && !targetHasCustomerBasis && (
            <FormHelperText>{i18n.t('finance.receipt.k63')}</FormHelperText>
          )}
          {needReceivable && targetHasCustomerBasis && openReceivables.length === 0 && (
            <FormHelperText error>{i18n.t('finance.receipt.k62')}</FormHelperText>
          )}

          {selectedReceivable != null && !isAttach && (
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

          {!isAttach && (
            <TextField
              label={
                actionMode === 'allocate'
                  ? i18n.t('finance.receipt.k66')
                  : i18n.t('finance.receipt.k55')
              }
              type='number'
              fullWidth
              value={amountInput}
              onChange={(e) => setAmountInput(e.target.value)}
              slotProps={{ htmlInput: { min: 0, step: '0.01' } }}
              helperText={
                actionMode === 'allocate'
                  ? `${i18n.t('finance.receipt.k69')}: ${formatMoney(remainingAmount)}`
                  : receivableBalance != null
                    ? `${i18n.t('finance.receipt.k56')}: ${formatMoney(receivableBalance)}`
                    : undefined
              }
            />
          )}

          {validationError && <FormHelperText error>{validationError}</FormHelperText>}
        </Stack>
      </FormDialog>

      <ConfirmDialog
        isOpen={!!detachTarget}
        onClose={() => setDetachTarget(null)}
        onConfirm={confirmDetach}
        onError={(err) =>
          addNotification({
            title: i18n.t('common.error'),
            message: err.message,
            type: 'error',
          })
        }
        title={i18n.t('finance.receipt.k71')}
        message={i18n.t('finance.receipt.k75', {
          v1: detachTarget?.collection_no ?? '',
        })}
        type='warning'
      />
    </>
  );
}
