import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { receiptSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import type { ApiResponse, CollectionRecord } from '@/types/finance';
import { useTranslation } from 'react-i18next';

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
  return (
    <CrudPage
      schema={receiptSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[
        { label: t('finance.finance_receipt_page.k1') },
        { label: t('finance.finance_receipt_page.k0') },
      ]}
    />
  );
}
