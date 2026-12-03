import { useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { ConfirmDialog } from '@/components/common';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { receiptSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useNotificationStore } from '@/store';
import { formatMoney } from '@/utils/format';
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

export default function FinanceReceiptPage() {
  const { t } = useTranslation('finance');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [writeOffTarget, setWriteOffTarget] = useState<Record<string, unknown> | null>(null);

  // 收款核销：仅已挂接应收（receivable_id）且处于 pending/confirmed 的收款可核销；
  // 待认领（unmatched，未挂接）行不显示入口。超收/余额/币种/并发校验由后端兜底。
  const writeOffActions: RowAction[] = useMemo(
    () => [
      {
        key: 'write-off-collection',
        label: i18n.t('finance.receipt.k49'),
        color: 'warning',
        show: (row) =>
          !!row.receivable_id && (row.status === 'pending' || row.status === 'confirmed'),
        onClick: (row) => setWriteOffTarget(row),
      },
    ],
    []
  );

  const confirmWriteOff = async () => {
    if (!writeOffTarget) return;
    const res: ApiResponse<CollectionRecord> =
      await financeApi.receivablePayable.writeOffCollection({
        collection_id: String(writeOffTarget.id),
        receivable_id: String(writeOffTarget.receivable_id),
        amount: writeOffTarget.amount as number,
      });
    if (!res.success) {
      throw new Error(res.message || i18n.t('finance.receipt.k52'));
    }
    addNotification({
      title: i18n.t('common.success'),
      message: i18n.t('finance.receipt.k52'),
      type: 'success',
    });
    queryClient.invalidateQueries({
      queryKey: ['financeReceipt'],
      exact: false,
      refetchType: 'active',
    });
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

      <ConfirmDialog
        isOpen={!!writeOffTarget}
        onClose={() => setWriteOffTarget(null)}
        onConfirm={confirmWriteOff}
        onError={(err) =>
          addNotification({
            title: i18n.t('common.error'),
            message: err.message,
            type: 'error',
          })
        }
        title={i18n.t('finance.receipt.k50')}
        message={i18n.t('finance.receipt.k51', {
          v1: writeOffTarget?.collection_no ?? '',
          v2: formatMoney(writeOffTarget?.amount as number),
        })}
      />
    </>
  );
}
