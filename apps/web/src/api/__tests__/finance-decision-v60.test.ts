import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: mockFinanceClient }, default: { finance: mockFinanceClient } };
});
const ok = (data: unknown) => ({ success: true, data, message: 'ok' });
describe('Finance Decision V60 API', () => {
  beforeEach(() => vi.clearAllMocks());
  it('决策 8 条路径正确', async () => {
    const { decisionV60Api } = await import('../finance/decisionV60');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));
    await decisionV60Api.createScenario({ name: 's' });
    expect(post).toHaveBeenCalledWith('/finance-v60/decision/scenario', { name: 's' });
    await decisionV60Api.evaluateScenario('s1');
    expect(post).toHaveBeenCalledWith('/finance-v60/decision/evaluate/s1', {});
    await decisionV60Api.getDecision('d1');
    expect(get).toHaveBeenCalledWith('/finance-v60/decision/d1');
    await decisionV60Api.listScenarios();
    expect(get).toHaveBeenCalledWith('/finance-v60/decision/scenarios');
    await decisionV60Api.getAlternatives('s1');
    expect(get).toHaveBeenCalledWith('/finance-v60/decision/s1/alternatives');
    await decisionV60Api.compareScenarios(['s1', 's2']);
    expect(post).toHaveBeenCalledWith('/finance-v60/decision/compare', {
      scenario_ids: ['s1', 's2'],
    });
    await decisionV60Api.getDecisionHistory();
    expect(get).toHaveBeenCalledWith('/finance-v60/decision/history');
    await decisionV60Api.sensitivityAnalysis('s1', { variation: 0.1 });
    expect(post).toHaveBeenCalledWith('/finance-v60/decision/sensitivity/s1', { variation: 0.1 });
  });
  it('预警 8 条路径正确', async () => {
    const { decisionV60Api } = await import('../finance/decisionV60');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));
    await decisionV60Api.createAlertRule({ name: 'r', metric_name: 'm' });
    expect(post).toHaveBeenCalledWith('/finance-v60/alert/rule', { name: 'r', metric_name: 'm' });
    await decisionV60Api.listAlertRules();
    expect(get).toHaveBeenCalledWith('/finance-v60/alert/rules');
    await decisionV60Api.evaluateAlerts([{ metric_name: 'm', current_value: 1 }]);
    expect(post).toHaveBeenCalledWith('/finance-v60/alert/evaluate', {
      alerts: [{ metric_name: 'm', current_value: 1 }],
    });
    await decisionV60Api.getActiveAlerts({ status: 'active' });
    expect(get).toHaveBeenCalledWith('/finance-v60/alerts/active', {
      params: { status: 'active' },
    });
    await decisionV60Api.acknowledgeAlert('a1');
    expect(post).toHaveBeenCalledWith('/finance-v60/alert/a1/acknowledge', {});
    await decisionV60Api.resolveAlert('a1');
    expect(post).toHaveBeenCalledWith('/finance-v60/alert/a1/resolve', {});
    await decisionV60Api.getAlertHistory();
    expect(get).toHaveBeenCalledWith('/finance-v60/alert/history', { params: undefined });
    await decisionV60Api.configureChannel({ name: 'c', channel_type: 'email' });
    expect(post).toHaveBeenCalledWith('/finance-v60/alert/channel', {
      name: 'c',
      channel_type: 'email',
    });
  });
  it('调度 8 条路径正确', async () => {
    const { decisionV60Api } = await import('../finance/decisionV60');
    const { apiClient } = await import('../client');
    const get = apiClient.finance.get as vi.Mock;
    const post = apiClient.finance.post as vi.Mock;
    const put = apiClient.finance.put as vi.Mock;
    get.mockResolvedValue(ok(null));
    post.mockResolvedValue(ok(null));
    put.mockResolvedValue(ok(null));
    await decisionV60Api.createTask({ name: 't' });
    expect(post).toHaveBeenCalledWith('/finance-v60/schedule/task', { name: 't' });
    await decisionV60Api.listTasks({ status: 'active' });
    expect(get).toHaveBeenCalledWith('/finance-v60/schedule/tasks', {
      params: { status: 'active' },
    });
    await decisionV60Api.executeTask('t1');
    expect(post).toHaveBeenCalledWith('/finance-v60/schedule/t1/run', {});
    await decisionV60Api.getExecution('e1');
    expect(get).toHaveBeenCalledWith('/finance-v60/schedule/execution/e1');
    await decisionV60Api.listExecutions({ task_id: 't1' });
    expect(get).toHaveBeenCalledWith('/finance-v60/schedule/executions', {
      params: { task_id: 't1' },
    });
    await decisionV60Api.updateTask('t1', { status: 'active' });
    expect(put).toHaveBeenCalledWith('/finance-v60/schedule/task/t1', { status: 'active' });
    await decisionV60Api.pauseTask('t1');
    expect(post).toHaveBeenCalledWith('/finance-v60/schedule/t1/pause', {});
    await decisionV60Api.resumeTask('t1');
    expect(post).toHaveBeenCalledWith('/finance-v60/schedule/t1/resume', {});
  });
});
