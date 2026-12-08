import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: mockFinanceClient }, default: { finance: mockFinanceClient } };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('Finance Reports V57 API', () => {
  beforeEach(() => vi.clearAllMocks());

  it('报表：模板/生成/列表/详情/下载/删除/调度 路径正确', async () => {
    const { reportsV57Api } = await import('../finance/reportsV57');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    const del = apiClient.finance.delete as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));
    del.mockResolvedValue(ok(null));

    await reportsV57Api.createTemplate({ name: 'tpl', report_type: 'financial' });
    expect(post).toHaveBeenCalledWith('/finance-v57/report/template', {
      name: 'tpl',
      report_type: 'financial',
    });
    await reportsV57Api.listTemplates();
    expect(get).toHaveBeenCalledWith('/finance-v57/report/templates');
    const gen = {
      template_id: 't1',
      period_start: '2026-01-01T00:00:00Z',
      period_end: '2026-01-31T00:00:00Z',
    };
    await reportsV57Api.generateReport(gen);
    expect(post).toHaveBeenCalledWith('/finance-v57/report/generate', gen);
    await reportsV57Api.listReports({ status: 'generated' });
    expect(get).toHaveBeenCalledWith('/finance-v57/reports', { params: { status: 'generated' } });
    await reportsV57Api.getReport('r1');
    expect(get).toHaveBeenCalledWith('/finance-v57/report/r1');
    await reportsV57Api.downloadReport('r1');
    expect(get).toHaveBeenCalledWith('/finance-v57/report/r1/download', { responseType: 'blob' });
    await reportsV57Api.deleteReport('r1');
    expect(del).toHaveBeenCalledWith('/finance-v57/report/r1');
    await reportsV57Api.scheduleReport({ template_id: 't1', schedule: '0 8 * * 1' });
    expect(post).toHaveBeenCalledWith('/finance-v57/report/schedule', {
      template_id: 't1',
      schedule: '0 8 * * 1',
    });
  });

  it('分析：分析/透视/钻取/上卷/切片/切块/历史 路径正确', async () => {
    const { reportsV57Api } = await import('../finance/reportsV57');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));

    await reportsV57Api.analyze({ dimensions: ['dept'], measures: ['amount'] });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis', {
      dimensions: ['dept'],
      measures: ['amount'],
    });
    await reportsV57Api.pivot({ row_dimension: 'dept', col_dimension: 'month', measure: 'amount' });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis/pivot', {
      row_dimension: 'dept',
      col_dimension: 'month',
      measure: 'amount',
    });
    await reportsV57Api.drillDown({ result_id: 'a1', dimension: 'dept', value: 'sales' });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis/drill-down', {
      result_id: 'a1',
      dimension: 'dept',
      value: 'sales',
    });
    await reportsV57Api.rollUp({ result_id: 'a1', dimension: 'dept' });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis/roll-up', {
      result_id: 'a1',
      dimension: 'dept',
    });
    await reportsV57Api.slice({ result_id: 'a1', dimension: 'dept', value: 'sales' });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis/slice', {
      result_id: 'a1',
      dimension: 'dept',
      value: 'sales',
    });
    await reportsV57Api.dice({ result_id: 'a1', filters: {} });
    expect(post).toHaveBeenCalledWith('/finance-v57/analysis/dice', {
      result_id: 'a1',
      filters: {},
    });
    await reportsV57Api.getAnalysisHistory();
    expect(get).toHaveBeenCalledWith('/finance-v57/analysis/history');
  });

  it('洞察：预测/异常/洞察/训练/模型/趋势 路径正确', async () => {
    const { reportsV57Api } = await import('../finance/reportsV57');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));

    await reportsV57Api.generateForecast({ target_metric: 'revenue' });
    expect(post).toHaveBeenCalledWith('/finance-v57/forecast', { target_metric: 'revenue' });
    await reportsV57Api.detectAnomalies({ metric: 'revenue' });
    expect(post).toHaveBeenCalledWith('/finance-v57/anomaly/detect', { metric: 'revenue' });
    await reportsV57Api.listInsights();
    expect(get).toHaveBeenCalledWith('/finance-v57/insights');
    await reportsV57Api.trainModel({ target_metric: 'revenue' });
    expect(post).toHaveBeenCalledWith('/finance-v57/model/train', { target_metric: 'revenue' });
    await reportsV57Api.listModels();
    expect(get).toHaveBeenCalledWith('/finance-v57/models');
    await reportsV57Api.getTrend({ metric: 'revenue' });
    expect(get).toHaveBeenCalledWith('/finance-v57/trend', { params: { metric: 'revenue' } });
  });
});
