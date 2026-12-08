import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockInstance = {
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  delete: vi.fn(),
  interceptors: {
    request: { use: vi.fn() },
    response: { use: vi.fn() },
  },
};

vi.mock('@/api/client', () => ({
  downloadBlob: vi.fn(),
  apiClient: {
    finance: mockInstance,
    getClient: vi.fn(() => mockInstance),
  },
}));

vi.mock('@topems/shared-types', () => ({
  toOpenApiParams: (params: Record<string, unknown>) => params,
  toOpenApiRequestBody: (data: Record<string, unknown>) => data,
}));

/**
 * 报表对比/趋势端点回归：FinancialAnalysisPage 的「期间对比与趋势」页签直接吃这两个方法，
 * 路径或参数名一旦漂移，页签会静默空白（后端 400 时前端只落一个空对象）。
 */
describe('financeReportApi 报表对比与趋势', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('reportComparison 走 GET /reports/comparison 并透传期间', async () => {
    const { financeReportApi } = await import('../report');
    await financeReportApi.reportComparison({ period_from: '202610', period_to: '202611' });

    expect(mockInstance.get).toHaveBeenCalledTimes(1);
    expect(mockInstance.get).toHaveBeenCalledWith('/reports/comparison', {
      params: { period_from: '202610', period_to: '202611' },
    });
  });

  it('三表历史分别走 /reports/{表}/history 并带 company_id', async () => {
    const { financeReportApi } = await import('../report');
    const params = {
      company_id: 'c-1',
      start_period: '202512',
      end_period: '202611',
      page: 1,
      page_size: 10,
    };

    await financeReportApi.balanceSheetHistory(params);
    expect(mockInstance.get).toHaveBeenCalledWith('/reports/balance-sheet/history', { params });

    await financeReportApi.incomeStatementHistory(params);
    expect(mockInstance.get).toHaveBeenCalledWith('/reports/income-statement/history', {
      params,
    });

    await financeReportApi.cashFlowHistory(params);
    expect(mockInstance.get).toHaveBeenCalledWith('/reports/cash-flow/history', { params });
  });

  it('reportTrend 走 GET /reports/trend 并透传期间', async () => {
    const { financeReportApi } = await import('../report');
    await financeReportApi.reportTrend({ period_from: '202512', period_to: '202611' });

    expect(mockInstance.get).toHaveBeenCalledTimes(1);
    expect(mockInstance.get).toHaveBeenCalledWith('/reports/trend', {
      params: { period_from: '202512', period_to: '202611' },
    });
  });
});
