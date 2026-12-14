import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    delete: vi.fn(),
  };
  return {
    apiClient: { finance: mockFinanceClient },
    default: { finance: mockFinanceClient },
  };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('Finance Treasury V58 API', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('现金池：创建/列表/详情/分配/调拨/余额/历史/归集 路径正确', async () => {
    const { treasuryV58Api } = await import('../finance/treasuryV58');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));

    await treasuryV58Api.createPool({ name: '华东池', currency: 'CNY' });
    expect(post).toHaveBeenCalledWith('/finance-v58/pool', { name: '华东池', currency: 'CNY' });

    await treasuryV58Api.listPools();
    expect(get).toHaveBeenCalledWith('/finance-v58/pools');

    await treasuryV58Api.getPool('p1');
    expect(get).toHaveBeenCalledWith('/finance-v58/pool/p1');

    const allocate = { pool_id: 'p1', allocations: [{ entity_id: 'e1', amount: 100 }] };
    await treasuryV58Api.allocateFunds(allocate);
    expect(post).toHaveBeenCalledWith('/finance-v58/pool/allocate', allocate);

    const transfer = { from_pool: 'p1', to_pool: 'p2', amount: 50, reference: 'R1' };
    await treasuryV58Api.transfer(transfer);
    expect(post).toHaveBeenCalledWith('/finance-v58/pool/transfer', transfer);

    await treasuryV58Api.getPoolBalance('p1');
    expect(get).toHaveBeenCalledWith('/finance-v58/pool/p1/balance');

    await treasuryV58Api.getPoolHistory('p1');
    expect(get).toHaveBeenCalledWith('/finance-v58/pool/p1/history');

    await treasuryV58Api.consolidateCash({ pool_id: 'p1' });
    expect(post).toHaveBeenCalledWith('/finance-v58/pool/consolidate', { pool_id: 'p1' });
  });

  it('资金预测：场景/运行/详情/列表/对比/汇总/假设 路径正确', async () => {
    const { treasuryV58Api } = await import('../finance/treasuryV58');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    const put = apiClient.finance.put as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));
    put.mockResolvedValue(ok(null));

    await treasuryV58Api.createScenario({ name: '保守', horizon_days: 30 });
    expect(post).toHaveBeenCalledWith('/finance-v58/forecast/scenario', {
      name: '保守',
      horizon_days: 30,
    });

    await treasuryV58Api.runForecast({ scenario_id: 's1' });
    expect(post).toHaveBeenCalledWith('/finance-v58/forecast/run', { scenario_id: 's1' });

    await treasuryV58Api.getForecast('s1');
    expect(get).toHaveBeenCalledWith('/finance-v58/forecast/s1');

    await treasuryV58Api.listScenarios();
    expect(get).toHaveBeenCalledWith('/finance-v58/forecast/scenarios');

    await treasuryV58Api.compareScenarios({ scenario_ids: ['s1', 's2'] });
    expect(post).toHaveBeenCalledWith('/finance-v58/forecast/compare', {
      scenario_ids: ['s1', 's2'],
    });

    await treasuryV58Api.getForecastSummary();
    expect(get).toHaveBeenCalledWith('/finance-v58/forecast/summary');

    await treasuryV58Api.updateAssumptions('s1', { assumptions: { growth: 0.05 } });
    expect(put).toHaveBeenCalledWith('/finance-v58/forecast/s1/assumptions', {
      assumptions: { growth: 0.05 },
    });
  });

  it('流动性：快照/优化/建议/执行/目标/设置目标/历史 路径正确', async () => {
    const { treasuryV58Api } = await import('../finance/treasuryV58');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    const put = apiClient.finance.put as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));
    put.mockResolvedValue(ok(null));

    await treasuryV58Api.getLiquiditySnapshot();
    expect(get).toHaveBeenCalledWith('/finance-v58/liquidity/snapshot');

    await treasuryV58Api.optimizeLiquidity();
    expect(post).toHaveBeenCalledWith('/finance-v58/liquidity/optimize', {});

    await treasuryV58Api.getRecommendations();
    expect(get).toHaveBeenCalledWith('/finance-v58/liquidity/recommendations');

    await treasuryV58Api.executeAction({ entity_id: 'e1', action_type: 'invest', amount: 100 });
    expect(post).toHaveBeenCalledWith('/finance-v58/liquidity/action', {
      entity_id: 'e1',
      action_type: 'invest',
      amount: 100,
    });

    await treasuryV58Api.getTargets();
    expect(get).toHaveBeenCalledWith('/finance-v58/liquidity/targets');

    const target = { entity_id: 'e1', min_balance: 10, max_balance: 90, target_balance: 50 };
    await treasuryV58Api.setTarget('t1', target);
    expect(put).toHaveBeenCalledWith('/finance-v58/liquidity/target/t1', target);

    await treasuryV58Api.getOptimizationHistory();
    expect(get).toHaveBeenCalledWith('/finance-v58/liquidity/history');
  });
});
