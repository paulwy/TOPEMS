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
 * QA27 人资与固资回归（QA26 租户）。
 *
 * 覆盖 next-batch-regression.md 的 P1 路径：
 *   员工创建：org_id = 公司 ID、部门/试用期落库、工号前缀可用
 *   固定资产：purchase_date 日期、原值/净值数值可读
 */

interface Organization {
  id: string;
  name?: string;
}

interface Department {
  id: string;
  name?: string;
}

interface Employee {
  id: string;
  employee_no?: string;
  employee_number?: string;
  name: string;
  org_id?: string | null;
  department_id?: string | null;
  probation_period?: number | null;
}

interface FixedAsset {
  id: string;
  asset_code: string;
  asset_name: string;
  purchase_date?: string;
  original_value?: number | string;
  net_value?: number | string;
}

async function first<T extends { id: string }>(
  ctx: APIRequestContext,
  path: string
): Promise<T> {
  const data = await apiGet<unknown>(ctx, path, { page: 1, page_size: 1 });
  const rows = extractList<T>(data) ?? [];
  expect(rows.length, `至少需要一条主数据：${path}`).toBeGreaterThan(0);
  return rows[0];
}

test.describe('QA27 人资与固资 - UI', () => {
  test.beforeEach(async ({ page }) => {
    await loginViaUi(page, TEST_USERS.admin);
  });

  test('员工列表与固定资产页可打开', async ({ page }) => {
    await page.goto('/hrm/employees');
    await expect(page).toHaveURL(/\/hrm/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });

    await page.goto('/asset/list');
    await expect(page).toHaveURL(/\/asset/);
    await expect(
      page.getByRole('table').or(page.getByText(/暂无数据|no data|empty/i)).first()
    ).toBeVisible({ timeout: 15_000 });
  });
});

test.describe.serial('QA27 人资与固资 - API', () => {
  let ctx: APIRequestContext;
  let organization: Organization;
  let department: Department;

  test.beforeAll(async () => {
    ctx = await buildApiContext();
    organization = await first<Organization>(ctx, API_PATHS.hrm.organization);
    department = await first<Department>(ctx, API_PATHS.hrm.department);
  });

  test.afterAll(async () => {
    await ctx.dispose();
  });

  test('员工创建：org_id / 部门 / 试用期 / 工号前缀', async () => {
    const suffix = Date.now().toString().slice(-6);
    const employeeNo = `QA27-EMP-${suffix}`;
    const created = await apiPost<Employee>(ctx, API_PATHS.hrm.employee, {
      employee_number: employeeNo,
      name: `QA27 回归员工 ${suffix}`,
      org_id: organization.id,
      department_id: department.id,
      hire_date: new Date().toISOString().slice(0, 10),
      probation_period: 3,
      position: 'QA27 回归岗',
      phone: `138${suffix.padStart(8, '0')}`,
      status: 'active',
    });

    expect(created.id).toBeTruthy();
    expect(created.employee_no ?? created.employee_number).toBe(employeeNo);
    expect(created.org_id).toBe(organization.id);
    expect(created.department_id).toBe(department.id);
    expect(Number(created.probation_period)).toBe(3);

    const detail = await apiGet<Employee>(
      ctx,
      `${API_PATHS.hrm.employee}/${created.id}`
    );
    expect(detail.employee_no ?? detail.employee_number).toBe(employeeNo);
    expect(detail.org_id).toBe(organization.id);

    await apiDelete(ctx, `${API_PATHS.hrm.employee}/${created.id}`);
  });

  test('固定资产创建：purchase_date / 原值 / 净值', async () => {
    const assetCode = `QA27-FA-${Date.now()}`;
    const created = await apiPost<FixedAsset>(ctx, '/api/erp/fixed-assets', {
      asset_code: assetCode,
      asset_name: 'QA27 回归固定资产',
      asset_type: '机器设备',
      asset_category: '生产设备',
      purchase_date: new Date().toISOString().slice(0, 10),
      original_value: 88000,
      depreciation_method: 'straight_line',
      useful_life_months: 60,
      location: 'QA27 苏州厂房',
    });

    expect(created.id).toBeTruthy();
    expect(created.asset_code).toBe(assetCode);
    expect(created.purchase_date).toBe(new Date().toISOString().slice(0, 10));
    expect(Number(created.original_value)).toBe(88000);
    expect(Number(created.net_value)).toBe(88000);

    const list = await apiGet<unknown>(ctx, '/api/erp/fixed-assets', {
      page: 1,
      page_size: 50,
      search: assetCode,
    });
    const rows = extractList<FixedAsset>(list) ?? [];
    expect(rows.some((row) => row.asset_code === assetCode)).toBeTruthy();

    await apiDelete(ctx, `/api/erp/fixed-assets/${created.id}`);
  });
});
