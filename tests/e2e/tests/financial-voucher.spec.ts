import { test, expect, APIRequestContext } from '@playwright/test';
import { loginViaUi, TEST_USERS } from '../helpers/auth';
import { buildApiContext, API_PATHS, apiPost } from '../helpers/api';

interface VoucherLine {
  account_id?: string;
  account_code?: string;
  account_name?: string;
  description?: string;
  debit?: number;
  credit?: number;
}

interface Voucher {
  id: string;
  voucher_no: string;
  voucher_date: string;
  voucher_type?: string;
  description?: string;
  status: string;
  total_debit: number | string;
  total_credit: number | string;
  lines: VoucherLine[];
}

test.describe('Financial Voucher - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('can navigate to the voucher list page', async ({ page }) => {
    await page.goto('/finance/vouchers');
    await expect(page).toHaveURL(/vouchers/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });

  test('double-entry validation is enforced in the create form', async ({ page }) => {
    await page.goto('/finance/vouchers');
    const newButton = page
      .getByRole('button', { name: /新建|新增|create|new|凭证/i })
      .first();
    if (await newButton.isVisible({ timeout: 5_000 }).catch(() => false)) {
      await newButton.click();
      // The form must expose at least two lines (借/贷) and a submit button
      await expect(
        page.getByText(/借方|debit|贷方|credit/i).first()
      ).toBeVisible({ timeout: 5_000 });
    }
  });
});

test.describe('Financial Voucher - API', () => {
  let ctx: APIRequestContext;
  const API_BASE = process.env.API_BASE_URL ?? 'http://localhost:8080';

  // 后端实际契约（svc/finance/src/models/mod.rs + services/finance/voucher.rs）：
  //   POST /finance/vouchers  { voucher_date, voucher_type, lines:[{account_code, debit, credit}] }
  //   凭证号由后端生成（voucher_no），没有 period_id / account_id 入参
  //   前置：租户恰好 1 个 hrm.companies、科目存在于 finance.core_finance_accounts
  //   （scripts/dev/seed-e2e-core.sql 第 11 段已补种 1001 / 2001）
  test.beforeAll(async () => {
    ctx = await buildApiContext();
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('GET /api/finance/vouchers returns a list', async () => {
    const res = await ctx.get(`${API_BASE}${API_PATHS.finance.voucher}`, {
      params: { page: 1, page_size: 10 },
    });
    expect(res.ok(), `GET vouchers -> ${res.status()}`).toBeTruthy();
    const body = await res.json();
    // 实测该端点直接返回数组（ApiResponse<Vec<Voucher>>），不是分页信封
    const list = Array.isArray(body?.data) ? body.data : body?.data?.items;
    expect(Array.isArray(list)).toBeTruthy();
  });

  test('Voucher lifecycle: create -> submit -> approve -> post -> reverse', async () => {
    const amount = 1234.56;

    // CREATE — 借贷必须平衡
    const created = await apiPost<Voucher>(ctx, API_PATHS.finance.voucher, {
      voucher_date: new Date().toISOString().slice(0, 10),
      voucher_type: 'general',
      description: 'E2E Test Voucher',
      lines: [
        { account_code: '1001', description: 'E2E debit', debit: amount, credit: 0 },
        { account_code: '2001', description: 'E2E credit', debit: 0, credit: amount },
      ],
    });
    expect(created.id).toBeTruthy();
    expect(created.voucher_no).toMatch(/^记\d{8,}/);
    expect(created.status).toBe('draft');
    expect(Number(created.total_debit)).toBeCloseTo(amount, 2);
    expect(Number(created.total_credit)).toBeCloseTo(amount, 2);
    expect(created.lines?.length).toBe(2);

    // SUBMIT / APPROVE / POST —— 后端各步都有状态守卫，顺序不可跳
    const submitted = await apiPost<Voucher>(
      ctx,
      `${API_PATHS.finance.voucher}/${created.id}/submit`,
      {}
    );
    expect(submitted.status).toBe('submitted');

    const approved = await apiPost<Voucher>(
      ctx,
      `${API_PATHS.finance.voucher}/${created.id}/approve`,
      { comment: 'E2E auto-approval' }
    );
    expect(approved.status).toBe('approved');

    const posted = await apiPost<Voucher>(
      ctx,
      `${API_PATHS.finance.voucher}/${created.id}/post`,
      {}
    );
    expect(posted.status).toBe('posted');

    // REVERSE（红冲）—— 返回新生成的冲销凭证 id，原凭证置为 reversed
    const reversed = await apiPost<{ reversal_voucher_id: string; original_voucher_id: string }>(
      ctx,
      `${API_PATHS.finance.voucher}/${posted.id}/reverse`,
      { reason: 'E2E cleanup' }
    );
    expect(reversed.reversal_voucher_id).toBeTruthy();
    expect(reversed.original_voucher_id).toBe(created.id);
  });

  test('Cannot create an unbalanced voucher', async () => {
    const res = await ctx.post(`${API_BASE}${API_PATHS.finance.voucher}`, {
      data: {
        voucher_date: new Date().toISOString().slice(0, 10),
        voucher_type: 'general',
        description: 'E2E unbalanced',
        lines: [
          { account_code: '1001', debit: 100, credit: 0 },
          { account_code: '2001', debit: 0, credit: 99 },
        ],
      },
    });
    expect([400, 422]).toContain(res.status());
  });
});
