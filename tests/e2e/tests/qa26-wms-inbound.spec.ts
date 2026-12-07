import { test, expect, APIRequestContext } from '@playwright/test';
import { loginViaUi, TEST_USERS } from '../helpers/auth';
import { apiGet, apiPost, buildApiContext, extractList } from '../helpers/api';

/**
 * QA27 WMS 入库回归（QA26 租户）。
 *
 * 覆盖 next-batch-regression.md 的 P0 路径：
 *   WMS 入库单创建 → 加明细 → confirm → receive → 收货审批 → completed
 * 断言单头实收数量、明细库存入账质量结论与最终状态一致。
 */

interface Warehouse {
  id: string;
  warehouse_name?: string;
  name?: string;
}

interface InboundOrder {
  id: string;
  order_number: string;
  status: string;
  warehouse_id?: string | null;
  total_quantity?: number | null;
  received_quantity?: number | null;
}

interface InboundItem {
  id: string;
  material_code: string;
  expected_quantity: number;
  received_quantity?: number | null;
}

async function firstWarehouse(ctx: APIRequestContext): Promise<Warehouse> {
  const data = await apiGet<unknown>(ctx, '/api/wms/warehouses', {
    page: 1,
    page_size: 1,
  });
  const rows = extractList<Warehouse>(data) ?? [];
  expect(rows.length, '至少需要一条可用仓库主数据').toBeGreaterThan(0);
  return rows[0];
}

test.describe('QA27 WMS 入库 - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('入库单列表可打开并渲染表格', async ({ page }) => {
    await page.goto('/wms/inbound');
    await expect(page).toHaveURL(/\/wms/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });
});

test.describe.serial('QA27 WMS 入库 - API', () => {
  let ctx: APIRequestContext;
  let warehouse: Warehouse;

  test.beforeAll(async () => {
    ctx = await buildApiContext();
    warehouse = await firstWarehouse(ctx);
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('入库单 创建 → 明细 → confirm → receive → 审批完成', async () => {
    const orderNumber = `INB-QA27-${Date.now()}`;
    const created = await apiPost<InboundOrder>(ctx, '/api/wms/inbound-orders', {
      order_number: orderNumber,
      warehouse_id: warehouse.id,
      expected_arrival: new Date(Date.now() + 86400_000).toISOString(),
      total_amount: 200,
      remarks: 'QA27 WMS inbound regression',
    });
    expect(created.id).toBeTruthy();
    expect(created.order_number).toBe(orderNumber);
    expect(created.status).toBe('created');

    const item = await apiPost<InboundItem>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/items`,
      {
        line_number: 1,
        material_code: `QA27-MAT-${Date.now()}`,
        material_name: 'QA27 入库回归物料',
        expected_quantity: 100,
        unit: '件',
        unit_price: 2,
        remarks: 'QA27 WMS inbound item',
      }
    );
    expect(item.id).toBeTruthy();
    expect(item.material_code).toMatch(/^QA27-MAT-/);

    const confirmed = await apiPost<InboundOrder>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/confirm`,
      {}
    );
    expect(confirmed.status).toBe('confirmed');

    const received = await apiPost<{ order: InboundOrder; message: string }>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/receive`,
      [
        {
          item_id: item.id,
          received_quantity: 100,
          quality_status: 'qualified',
          remarks: 'QA27 全数合格',
        },
      ]
    );
    expect(received.order.status).toBe('received');
    expect(Number(received.order.received_quantity)).toBe(100);

    const started = await apiPost<Record<string, unknown>>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/approval/start`,
      { operator: 'qa26_admin', comment: 'QA27 收货审批启动' }
    );
    expect(started.approval_started).toBe(true);

    const approved = await apiPost<Record<string, unknown>>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/approval/approve`,
      { operator: 'qa26_admin', comment: 'QA27 收货审批通过' }
    );
    expect(approved.status).toBe('completed');

    const finalOrder = await apiGet<InboundOrder>(
      ctx,
      `/api/wms/inbound-orders/${created.id}`
    );
    expect(finalOrder.status).toBe('completed');
    expect(Number(finalOrder.received_quantity)).toBe(100);

    // 明细复核：收货数量与质量结论均落库。
    const itemList = await apiGet<unknown>(
      ctx,
      `/api/wms/inbound-orders/${created.id}/items`
    );
    const items = extractList<Record<string, unknown>>(itemList) ?? [];
    const savedItem = items.find((row) => row.id === item.id);
    expect(Number(savedItem?.received_quantity)).toBe(100);
    expect(savedItem?.quality_status).toBe('qualified');
  });
});
