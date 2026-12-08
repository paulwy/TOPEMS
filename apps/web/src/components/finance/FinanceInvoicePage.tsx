import CrudPage from '@/components/templates/CrudPage';
import { isInvoiceTypeCode, type InvoiceTypeCode } from '@topems/shared-types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { invoiceSchema } from '@/schemas/finance';
import { crmFinanceApi } from '@/api/finance';
import { customerApi } from '@/api/crm';
import type { ApiResponse } from '@/api/client';
import { useTranslation } from 'react-i18next';

const ok = <T,>(data: T): ApiResponse<T> => ({
  success: true,
  code: 200,
  message: 'ok',
  data,
});

type InvoiceFormData = Record<string, unknown>;

async function customerName(customerId: unknown): Promise<string> {
  if (typeof customerId !== 'string' || !customerId) return '';
  try {
    const res = await customerApi.get(customerId);
    return res.success ? (res.data?.name ?? '') : '';
  } catch {
    return '';
  }
}

async function toCreatePayload(data: InvoiceFormData) {
  const amount = Number(data.amount ?? 0);
  const taxAmount = Number(data.tax_amount ?? 0);
  return {
    invoice_number: String(data.invoice_number ?? ''),
    customer_id: String(data.customer_id ?? ''),
    customer_name: await customerName(data.customer_id),
    invoice_date: (data.invoice_date as string | undefined) || undefined,
    due_date: (data.due_date as string | undefined) || undefined,
    amount,
    tax_amount: taxAmount,
    totalAmount: amount + taxAmount,
    invoice_type: normalizeInvoiceType(data.invoice_type as string | undefined),
  };
}


/** 发票类型码（DB 只存码值）：单一来源在 @topems/shared-types。 */
export type { InvoiceTypeCode };

/**
 * 发票类型码归一：只认码值，未知值兜底到普通发票。
 * 历史中文值由后端读写两侧统一归一（svc/finance/src/modules/sales_invoice.rs），
 * 前端不再重复一份中文映射。
 */
function normalizeInvoiceType(v?: string): InvoiceTypeCode {
  const code = (v ?? '').trim();
  return isInvoiceTypeCode(code) ? code : 'vat_general';
}

function toUpdatePayload(data: InvoiceFormData) {
  const amount = Number(data.amount ?? 0);
  const taxAmount = Number(data.tax_amount ?? 0);
  return {
    customer_name: (data.customer_name as string | undefined) || undefined,
    due_date: (data.due_date as string | undefined) || undefined,
    amount,
    tax_amount: taxAmount,
    invoice_type: (data.invoice_type as InvoiceTypeCode | undefined) || undefined,
  };
}

const apiAdapter = createCrudPageAdapter({
  list: async (params?: Record<string, unknown>) =>
    ok(await crmFinanceApi.getSalesInvoices(params)),
  create: async (data: unknown) => {
    const payload = await toCreatePayload(data as InvoiceFormData);
    return ok(await crmFinanceApi.createSalesInvoice(payload));
  },
  update: async (id: string, data: unknown) =>
    ok(await crmFinanceApi.updateSalesInvoice(id, toUpdatePayload(data as InvoiceFormData))),
  delete: async (id: string) => ok(await crmFinanceApi.deleteSalesInvoice(id)),
});

export default function FinanceInvoicePage() {
  const { t } = useTranslation('finance');
  return (
    <CrudPage
      schema={invoiceSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[
        { label: t('finance.finance_invoice_page.k1') },
        { label: t('finance.finance_invoice_page.k0') },
      ]}
    />
  );
}
