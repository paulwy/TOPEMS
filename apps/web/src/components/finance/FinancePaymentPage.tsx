import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { paymentSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { loadSrmSupplierOptions } from '@/schemas/dynamicLoaders';
import { useTranslation } from 'react-i18next';

interface PaymentItemRow {
  invoice_no?: string;
  payable_amount?: number | string;
  payment_amount?: number | string;
  remark?: string;
}

const baseAdapter = createCrudPageAdapter({
  list: financeApi.payment.list,
  create: financeApi.payment.create,
  update: financeApi.payment.update,
  delete: (id: string) => financeApi.payment.remove(id),
});

/**
 * 批 12：CreatePaymentRequest 约束
 * - items 至少一行，且 sum(payment_amount) 必须等于 total_amount（后端校验，差 >0.0001 报错）
 * - supplier_name 后端不做反查，需前端按 supplier_id 回填（凭证摘要使用）
 */
async function resolveSupplierName(supplierId: unknown): Promise<string | undefined> {
  if (typeof supplierId !== 'string' || !supplierId) return undefined;
  try {
    const options = await loadSrmSupplierOptions();
    return options.find((o) => o.value === supplierId)?.label;
  } catch {
    return undefined;
  }
}

async function buildPayload(
  data: Partial<Record<string, unknown>>
): Promise<Partial<Record<string, unknown>>> {
  const rows = Array.isArray(data.items) ? (data.items as PaymentItemRow[]) : [];
  const items = rows.map((row) => ({
    invoice_no: row.invoice_no || undefined,
    payable_amount: Number(row.payable_amount ?? 0),
    payment_amount: Number(row.payment_amount ?? 0),
    remark: row.remark || undefined,
  }));
  const total = items.reduce(
    (sum, item) => sum + (Number.isFinite(item.payment_amount) ? item.payment_amount : 0),
    0
  );
  const supplierName = data.supplier_name ?? (await resolveSupplierName(data.supplier_id));
  return {
    supplier_id: data.supplier_id || undefined,
    supplier_name: supplierName || undefined,
    payment_method: data.payment_method,
    bank_account_no: data.bank_account_no || undefined,
    bank_name: data.bank_name || undefined,
    total_amount: total,
    currency: data.currency || 'CNY',
    payment_date: data.payment_date || undefined,
    remark: data.remark || undefined,
    items,
  };
}

/** 编辑弹窗只在用户改动子表时才提交 items，未改动时回落到服务端已有明细 */
async function withExistingItems(
  id: string,
  data: Partial<Record<string, unknown>>
): Promise<Partial<Record<string, unknown>>> {
  if (Array.isArray(data.items) && data.items.length > 0) return data;
  const res = await financeApi.payment.get(id);
  const existing = res.data?.items;
  if (!Array.isArray(existing) || existing.length === 0) return data;
  return {
    ...data,
    items: existing.map((row) => ({
      invoice_no: row.invoiceNo,
      payable_amount: row.payableAmount ?? 0,
      payment_amount: row.paymentAmount ?? 0,
      remark: row.remark,
    })),
  };
}

const apiAdapter = {
  ...baseAdapter,
  create: async (data: Partial<Record<string, unknown>>) =>
    baseAdapter.create(await buildPayload(data)),
  update: async (id: string, data: Partial<Record<string, unknown>>) =>
    baseAdapter.update(id, await buildPayload(await withExistingItems(id, data))),
};

export default function FinancePaymentPage() {
  const { t } = useTranslation('finance');
  return (
    <CrudPage
      schema={paymentSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[
        { label: t('finance.finance_payment_page.k1') },
        { label: t('finance.finance_payment_page.k0') },
      ]}
    />
  );
}
