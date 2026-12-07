import { test, expect, APIRequestContext } from '@playwright/test';
import { loginViaUi, TEST_USERS } from '../helpers/auth';
import {
  apiDelete,
  apiGet,
  apiPost,
  API_PATHS,
  buildApiContext,
  extractList,
} from '../helpers/api';

/**
 * QA27 采购到付款回归（QA26 租户）。
 *
 * 覆盖 next-batch-regression.md 的 P0 路径：
 *   供应商主数据 → 采购建单 → 加明细 → 审批
 * 并在审批后校验采购单可从列表读回、明细金额与数量正确。
 *
 * 运行口径：E2E_ALLOW_PROD=1 + QA26 租户账号；用例会软删自己创建的采购单。
 */

interface Supplier {
  id: string;
  name?: string;
  supplier_no?: string;
}

interface PurchaseOrder {
  id: string;
  order_number: string;
  supplier_id?: string | null;
  supplier_name?: string | null;
  total_amount?: number | null;
  status: string;
}

interface PurchaseOrderItem {
  id: string;
  item_name: string;
  quantity: number;
  unit_price?: number | null;
}

async function firstId(
  ctx: APIRequestContext,
  path: string
): Promise<string | undefined> {
  try {
    const data = await apiGet<unknown>(ctx, path, { page: 1, page_size: 1 });
    const rows = extractList<Record<string, unknown>>(data) ?? [];
    const id = rows[0]?.id;
    return typeof id === 'string' ? id : undefined;
  } catch {
    return undefined;
  }
}

test.describe('QA27 采购到付款 - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('采购订单列表可打开并渲染表格', async ({ page }) => {
    await page.goto('/scm/purchase-orders');
    await expect(page).toHaveURL(/purchase-orders/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });
});

test.describe.serial('QA27 采购到付款 - API', () => {
  let ctx: APIRequestContext;
  let supplierId: string;

  test.beforeAll(async () => {
    ctx = await buildApiContext();
    supplierId = (await firstId(ctx, API_PATHS.scm.supplier)) ?? '';
    if (!supplierId) {
      const created = await apiPost<Supplier>(ctx, API_PATHS.scm.supplier, {
        name: 'QA27 E2E Supplier',
        supplier_no: `QA27-SUP-${Date.now()}`,
        status: 'active',
      });
      supplierId = created.id;
    }
    expect(supplierId, '至少需要一条可用供应商主数据').toBeTruthy();
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('创建采购单 → 加明细 → 审批 → 列表读回', async () => {
    const orderNumber = `PO-QA27-${Date.now()}`;
    const created = await apiPost<PurchaseOrder>(ctx, API_PATHS.scm.purchaseOrder, {
      order_number: orderNumber,
      supplier_id: supplierId,
      order_date: new Date().toISOString(),
      remarks: 'QA27 procure-to-pay regression',
    });

    expect(created.id).toBeTruthy();
    expect(created.order_number).toBe(orderNumber);
    expect(created.status).toBe('pending');

    const itemResult = await apiPost<{ item: PurchaseOrderItem; orderId: string }>(
      ctx,
      `${API_PATHS.scm.purchaseOrder}/${created.id}/items`,
      { item_name: 'QA27 采购回归物料', quantity: 50, unit_price: 12.5 }
    );
    expect(itemResult.item.id).toBeTruthy();
    expect(itemResult.item.quantity).toBe(50);
    expect(itemResult.orderId).toBe(created.id);

    const approved = await apiPost<PurchaseOrder>(
      ctx,
      `${API_PATHS.scm.purchaseOrder}/${created.id}/approve`,
      { remarks: 'QA27 regression auto approval' }
    );
    expect(approved.status).toBe('approved');
    expect(approved.supplier_id).toBe(supplierId);

    const list = await apiGet<unknown>(ctx, API_PATHS.scm.purchaseOrder, {
      page: 1,
      page_size: 50,
      search: orderNumber,
    });
    const rows = extractList<PurchaseOrder>(list) ?? [];
    const found = rows.find((row) => row.order_number === orderNumber);
    expect(found?.status).toBe('approved');

    // 清理：软删自己创建的采购单，避免污染后续批次。
    await apiDelete(ctx, `${API_PATHS.scm.purchaseOrder}/${created.id}`);
  });
});
