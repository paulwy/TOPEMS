import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: mockFinanceClient }, default: { finance: mockFinanceClient } };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('Finance Risk V59 API', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('反欺诈：分析/决策/信号/设备/规则 路径正确', async () => {
    const { riskV59Api } = await import('../finance/riskV59');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));

    const analyze = { transaction_id: 't1', amount: 100, currency: 'CNY' };
    await riskV59Api.analyzeTransaction(analyze as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/fraud/analyze', analyze);

    await riskV59Api.getFraudDecision('d1');
    expect(get).toHaveBeenCalledWith('/finance-v59/fraud/decision/d1');

    await riskV59Api.getSignals({ signal_type: 'velocity' });
    expect(get).toHaveBeenCalledWith('/finance-v59/fraud/signals', {
      params: { signal_type: 'velocity' },
    });

    const device = { device_id: 'dev1', fingerprint: 'fp1', ip_history: [] };
    await riskV59Api.createDevice(device as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/fraud/device', device);

    await riskV59Api.getDevice('dev1');
    expect(get).toHaveBeenCalledWith('/finance-v59/fraud/device/dev1');

    await riskV59Api.listBlockedDevices();
    expect(get).toHaveBeenCalledWith('/finance-v59/fraud/blocked');

    const rule = { name: 'velocity', signal_type: 'velocity', threshold: 3, enabled: true };
    await riskV59Api.addRule(rule as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/fraud/rule', rule);

    await riskV59Api.getRules();
    expect(get).toHaveBeenCalledWith('/finance-v59/fraud/rules');
  });

  it('信用评分：评分/档案/模型/因子/对比/批量 路径正确', async () => {
    const { riskV59Api } = await import('../finance/riskV59');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    const put = apiClient.finance.put as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));
    put.mockResolvedValue(ok(null));

    const score = { entity_id: 'e1', features: {} };
    await riskV59Api.calculateScore(score as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/credit/score', score);

    await riskV59Api.getCreditProfile('e1');
    expect(get).toHaveBeenCalledWith('/finance-v59/credit/profile/e1');

    await riskV59Api.getModels();
    expect(get).toHaveBeenCalledWith('/finance-v59/credit/models');

    const model = { name: 'm1', version: 'v1', features: [], weights: {} };
    await riskV59Api.createModel(model as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/credit/model', model);

    await riskV59Api.updateModel('m1', { status: 'active' });
    expect(put).toHaveBeenCalledWith('/finance-v59/credit/model/m1', { status: 'active' });

    await riskV59Api.getFactors();
    expect(get).toHaveBeenCalledWith('/finance-v59/credit/factors');

    await riskV59Api.compareModels(['m1', 'm2']);
    expect(get).toHaveBeenCalledWith('/finance-v59/credit/compare', {
      params: { model_ids: ['m1', 'm2'] },
    });

    const bulk = { entity_ids: ['e1', 'e2'] };
    await riskV59Api.bulkScore(bulk as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/credit/bulk', bulk);
  });

  it('压力测试：场景/运行/结果/对比/参数/汇总 路径正确', async () => {
    const { riskV59Api } = await import('../finance/riskV59');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));

    const scenario = { name: 'rate+200bp', scenario_type: 'rate', parameters: {} };
    await riskV59Api.createScenario(scenario as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/stress/scenario', scenario);

    const run = { scenario_id: 's1' };
    await riskV59Api.runStressTest(run as never);
    expect(post).toHaveBeenCalledWith('/finance-v59/stress/run', run);

    await riskV59Api.getStressResult('r1');
    expect(get).toHaveBeenCalledWith('/finance-v59/stress/result/r1');

    await riskV59Api.listScenarios();
    expect(get).toHaveBeenCalledWith('/finance-v59/stress/scenarios');

    await riskV59Api.compareScenarios(['s1', 's2']);
    expect(post).toHaveBeenCalledWith('/finance-v59/stress/compare', {
      scenario_ids: ['s1', 's2'],
    });

    await riskV59Api.getScenarioParameters('s1');
    expect(get).toHaveBeenCalledWith('/finance-v59/stress/params', {
      params: { scenario_id: 's1' },
    });

    await riskV59Api.getStressSummary();
    expect(get).toHaveBeenCalledWith('/finance-v59/stress/summary');
  });
});
