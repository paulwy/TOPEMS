import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: mockFinanceClient }, default: { finance: mockFinanceClient } };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('Finance Forecast V53 API', () => {
  beforeEach(() => vi.clearAllMocks());

  it('现金流：预测/列表/重训/精度 路径正确', async () => {
    const { forecastV53Api } = await import('../finance/forecastV53');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));

    const payload = { entity_id: 'e1', period: '2026-12', horizon_months: 12 };
    await forecastV53Api.predictCashFlow(payload);
    expect(post).toHaveBeenCalledWith('/forecast-v53/cash-flow/predict', payload);

    await forecastV53Api.listPredictions({ entity_id: 'e1' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/cash-flow/predictions', {
      params: { entity_id: 'e1' },
    });

    await forecastV53Api.retrainModel({ model: 'arima' });
    expect(post).toHaveBeenCalledWith('/forecast-v53/cash-flow/retrain', { model: 'arima' });

    await forecastV53Api.getAccuracy({ model: 'arima' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/cash-flow/accuracy', {
      params: { model: 'arima' },
    });
  });

  it('预算：分析/差异/报告/异常/趋势 路径正确', async () => {
    const { forecastV53Api } = await import('../finance/forecastV53');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));

    const payload = {
      entity_id: 'e1',
      period: '2026-12',
      budget_items: [
        { item_id: 'i1', item_name: 'travel', budget_amount: 100, actual_amount: 120 },
      ],
    };
    await forecastV53Api.analyzeBudget(payload);
    expect(post).toHaveBeenCalledWith('/forecast-v53/budget/analyze', payload);

    await forecastV53Api.getVariance({ period: '2026-12' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/budget/variance', {
      params: { period: '2026-12' },
    });

    await forecastV53Api.getVarianceReport({ entity_id: 'e1' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/budget/report', {
      params: { entity_id: 'e1' },
    });

    await forecastV53Api.detectAnomalies({ entity_id: 'e1' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/budget/anomalies', {
      params: { entity_id: 'e1' },
    });

    await forecastV53Api.getTrends({ entity_id: 'e1' });
    expect(get).toHaveBeenCalledWith('/forecast-v53/budget/trends', {
      params: { entity_id: 'e1' },
    });
  });
});
