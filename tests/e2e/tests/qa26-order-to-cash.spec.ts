import { test, expect, APIRequestContext } from '@playwright/test';
import { loginViaUi, TEST_USERS } from '../helpers/auth';
import { apiGet, apiPost, buildApiContext, extractList } from '../helpers/api';

/**
 * QA27 订单到收款回归（QA26 租户）。
 *
 * 覆盖 next-batch-regression.md 的 P0 路径：
 *   销售发票创建 → issue → 回款登记 → 确认回款 → 发票 paid / 余额 0
 * 同时覆盖付款单状态机：create → submit → approve → execute。
 */

interface Customer {
  id: string;
  customer_name?: string;
  name?: string;
}

interface SalesInvoice {
  id: string;
  invoice_number: string;
  status: string;
  total_amount?: number | string;
  paid_amount?: number | string;
}

interface CollectionRecord {
  id: string;
  status: string;
}

interface Payment {
  id: string;
  payment_no?: string;
  status: string;
}

async function firstCustomer(ctx: APIRequestContext): Promise<Customer> {
  const data = await apiGet<unknown>(ctx, '/api/crm/customers', {
    page: 1,
    page_size: 1,
  });
  const rows = extractList<Customer>(data) ?? [];
  expect(rows.length, '至少需要一条可用客户主数据').toBeGreaterThan(0);
  return rows[0];
}

test.describe('QA27 订单到收款 - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('销售发票列表可打开', async ({ page }) => {
    await page.goto('/finance/invoices');
    await expect(page).toHaveURL(/invoices/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });
});

test.describe.serial('QA27 订单到收款 - API', () => {
  let ctx: APIRequestContext;
  let customer: Customer;

  test.beforeAll(async () => {
    ctx = await buildApiContext();
    customer = await firstCustomer(ctx);
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('发票 issue → 回款确认 → 发票 paid / 余额 0', async () => {
    const customerName = customer.customer_name ?? customer.name ?? 'QA27 Customer';
    const invoiceNumber = `QA27-SINV-${Date.now()}`;
    const total = 126;

    const created = await apiPost<SalesInvoice>(ctx, '/api/finance/sales-invoices', {
      invoice_number: invoiceNumber,
      customer_id: customer.id,
      customer_name: customerName,
      invoice_date: new Date().toISOString().slice(0, 10),
      due_date: new Date(Date.now() + 30 * 86400_000).toISOString().slice(0, 10),
      amount: 113,
      tax_amount: 13,
      totalAmount: total,
      invoice_type: 'tax',
    });
    expect(created.id).toBeTruthy();
    expect(created.status).toBe('draft');

    const issued = await apiPost<SalesInvoice>(
      ctx,
      `/api/finance/sales-invoices/${created.id}/issue`,
      {}
    );
    expect(issued.status).toBe('issued');

    const collection = await apiPost<CollectionRecord>(ctx, '/api/finance/sales-collections', {
      customer_id: customer.id,
      customer_name: customerName,
      invoice_id: created.id,
      collection_date: new Date().toISOString().slice(0, 10),
      amount: total,
      payment_method: 'bank_transfer',
      remark: 'QA27 order-to-cash regression',
    });
    expect(collection.id).toBeTruthy();
    expect(collection.status).toBe('pending');

    const confirmed = await apiPost<CollectionRecord>(
      ctx,
      `/api/finance/sales-collections/${collection.id}/confirm`,
      {}
    );
    expect(confirmed.status).toBe('confirmed');

    const paid = await apiGet<SalesInvoice>(
      ctx,
      `/api/finance/sales-invoices/${created.id}`
    );
    expect(paid.status).toBe('paid');
    expect(Number(paid.paid_amount)).toBe(total);
    expect(Number(paid.total_amount) - Number(paid.paid_amount)).toBe(0);
  });

  test('付款单 create → submit → approve → execute', async () => {
    const created = await apiPost<Payment>(ctx, '/api/finance/payments', {
      supplier_name: 'QA27 E2E Supplier',
      payment_method: 'bank_transfer',
      total_amount: 100,
      currency: 'CNY',
      payment_date: new Date().toISOString().slice(0, 10),
      remark: 'QA27 payment state machine regression',
      items: [
        {
          payable_amount: 100,
          payment_amount: 100,
          remark: 'QA27 E2E payment item',
        },
      ],
    });
    expect(created.id).toBeTruthy();
    expect(created.status).toBe('draft');

    const submitted = await apiPost<Payment>(
      ctx,
      `/api/finance/payments/${created.id}/submit`,
      {}
    );
    expect(submitted.status).toBe('pending');

    const approved = await apiPost<Payment>(
      ctx,
      `/api/finance/payments/${created.id}/approve`,
      {}
    );
    expect(approved.status).toBe('processing');

    const executed = await apiPost<Payment>(
      ctx,
      `/api/finance/payments/${created.id}/execute`,
      {
        bank_transaction_no: `QA27-BTX-${Date.now()}`,
        actual_payment_date: new Date().toISOString().slice(0, 10),
      }
    );
    expect(executed.status).toBe('completed');
  });
});
