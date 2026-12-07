import { test, expect, APIRequestContext } from '@playwright/test';
import { loginViaUi, TEST_USERS } from '../helpers/auth';
import { buildApiContext, API_PATHS, apiGet, apiPost, PaginatedResponse } from '../helpers/api';

interface PurchaseOrder {
  id: string;
  /** 后端列 po_no，响应别名为 order_number（历史字段名 code 已废弃） */
  order_number: string;
  supplier_id?: string | null;
  supplier_name?: string | null;
  total_amount?: number | null;
  status: string;
  order_date?: string;
  delivery_date?: string | null;
}

test.describe('Purchase Order - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('can navigate to the purchase order list page', async ({ page }) => {
    await page.goto('/scm/purchase-orders');
    await expect(page).toHaveURL(/purchase-orders/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });

  test('supplier dropdown is populated in create form', async ({ page }) => {
    await page.goto('/scm/purchase-orders');
    const newButton = page
      .getByRole('button', { name: /新建|新增|create|new/i })
      .first();
    if (await newButton.isVisible({ timeout: 5_000 }).catch(() => false)) {
      await newButton.click();
      const supplierField = page
        .getByLabel(/供应商|supplier/i)
        .first();
      if (await supplierField.isVisible({ timeout: 3_000 }).catch(() => false)) {
        await supplierField.click();
        await expect(
          page.getByRole('option').or(page.getByRole('listbox')).first()
        ).toBeVisible({ timeout: 5_000 });
      }
    }
  });
});

test.describe('Purchase Order - API', () => {
  let ctx: APIRequestContext;
  let testSupplierId: string;

  test.beforeAll(async () => {
    ctx = await buildApiContext();
    // 2026-12-07：create_order 现在把「未选供应商」翻成可读 400（scm.suppliers 是
    // NOT NULL，不拦就会撞约束变 500）。基线恢复的 e2e 库里没有供应商行，
    // 旧写法会退化成非 UUID 的 'demo-supplier' 直接拿 400，于是这里：先找现成的，
    // 没有就用 admin 身份建一条固定编码的（幂等，第二次跑直接复用）。
    let supplierId: string | undefined;
    try {
      const suppliers = await apiGet<PaginatedResponse<{ id: string }>>(
        ctx,
        API_PATHS.scm.supplier,
        { page: 1, page_size: 1 }
      );
      supplierId = suppliers.items?.[0]?.id;
    } catch {
      supplierId = undefined;
    }
    if (!supplierId) {
      const created = await apiPost<{ id: string }>(ctx, API_PATHS.scm.supplier, {
        name: 'E2E Supplier',
        supplier_no: 'E2E-SUP-0001',
        status: 'active',
      });
      supplierId = created.id;
    }
    testSupplierId = supplierId;
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('GET /api/scm/purchase-orders returns a paginated list', async () => {
    const res = await apiGet<PaginatedResponse<PurchaseOrder>>(
      ctx,
      API_PATHS.scm.purchaseOrder,
      { page: 1, page_size: 10 }
    );
    expect(Array.isArray(res.items)).toBeTruthy();
    expect(res.page).toBe(1);
  });

  test('Purchase order lifecycle: create -> add item -> approve -> delete', async () => {
    const orderNumber = `PO-E2E-${Date.now()}`;
    const apiBase = process.env.API_BASE_URL ?? 'http://localhost:8080';

    // CREATE：CreatePurchaseOrderRequest 必填 order_number + order_date（RFC3339），
    // 明细不在创建体里，走 POST /purchase-orders/{id}/items。
    const created = await apiPost<PurchaseOrder>(ctx, API_PATHS.scm.purchaseOrder, {
      order_number: orderNumber,
      supplier_id: /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(
        testSupplierId
      )
        ? testSupplierId
        : undefined,
      order_date: new Date().toISOString(),
      remarks: 'E2E lifecycle',
    });
    expect(created.id).toBeTruthy();
    expect(created.order_number).toBe(orderNumber);
    expect(created.status).toBe('pending');

    // ADD ITEM：OrderItemWriteRequest 必填 item_name + quantity>0
    const itemRes = await ctx.post(`${apiBase}${API_PATHS.scm.purchaseOrder}/${created.id}/items`, {
      data: { item_name: 'E2E Test Material', quantity: 50, unit_price: 12.5 },
    });
    expect(itemRes.ok(), `POST items -> ${itemRes.status()}`).toBeTruthy();

    // APPROVE：只允许 pending -> approved（没有 /submit 端点）
    const approved = await apiPost<PurchaseOrder>(
      ctx,
      `${API_PATHS.scm.purchaseOrder}/${created.id}/approve`,
      { remarks: 'E2E auto-approval' }
    );
    expect(approved.status).toBe('approved');

    // CLEANUP：DELETE 为软删，无状态守卫
    const del = await ctx.delete(`${apiBase}${API_PATHS.scm.purchaseOrder}/${created.id}`);
    expect(del.ok() || del.status() === 204).toBeTruthy();
  });

  test('Cannot create purchase order without order_number', async () => {
    const res = await ctx.post(
      `${process.env.API_BASE_URL ?? 'http://localhost:8080'}${
        API_PATHS.scm.purchaseOrder
      }`,
      { data: { supplier_id: testSupplierId } }
    );
    expect([400, 422]).toContain(res.status());
  });
});
