import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const c = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: c }, default: { finance: c } };
});
const ok = (data: unknown) => ({ success: true, data, message: 'ok' });
describe('Finance Audit V52 API', () => {
  beforeEach(() => vi.clearAllMocks());
  it('规则 CRUD 路径正确', async () => {
    const { auditV52Api } = await import('../finance/auditV52');
    const { apiClient } = await import('../client');
    const g = apiClient.finance.get as vi.Mock,
      p = apiClient.finance.post as vi.Mock;
    const u = apiClient.finance.put as vi.Mock,
      d = apiClient.finance.delete as vi.Mock;
    g.mockResolvedValue(ok(null));
    p.mockResolvedValue(ok(null));
    u.mockResolvedValue(ok(null));
    d.mockResolvedValue(ok(null));
    await auditV52Api.createRule({
      name: 'r',
      category: 'c',
      condition: {},
      severity: 'high',
      schedule: 'daily',
    });
    expect(p).toHaveBeenCalledWith('/audit-v52/rules', {
      name: 'r',
      category: 'c',
      condition: {},
      severity: 'high',
      schedule: 'daily',
    });
    await auditV52Api.listRules({ is_active: true });
    expect(g).toHaveBeenCalledWith('/audit-v52/rules', { params: { is_active: true } });
    await auditV52Api.updateRule('r1', { severity: 'low' });
    expect(u).toHaveBeenCalledWith('/audit-v52/rules/r1', { severity: 'low' });
    await auditV52Api.deleteRule('r1');
    expect(d).toHaveBeenCalledWith('/audit-v52/rules/r1');
  });
  it('发现/运行审计路径正确', async () => {
    const { auditV52Api } = await import('../finance/auditV52');
    const { apiClient } = await import('../client');
    const g = apiClient.finance.get as vi.Mock,
      p = apiClient.finance.post as vi.Mock;
    g.mockResolvedValue(ok(null));
    p.mockResolvedValue(ok(null));
    await auditV52Api.listFindings({ status: 'open', page: 1 });
    expect(g).toHaveBeenCalledWith('/audit-v52/findings', { params: { status: 'open', page: 1 } });
    await auditV52Api.resolveFinding('f1', 'fixed');
    expect(p).toHaveBeenCalledWith('/audit-v52/findings/f1/resolve', { resolution: 'fixed' });
    await auditV52Api.runAudit(['r1']);
    expect(p).toHaveBeenCalledWith('/audit-v52/run', { rule_ids: ['r1'] });
  });
  it('异常检测 4 条路径正确', async () => {
    const { auditV52Api } = await import('../finance/auditV52');
    const { apiClient } = await import('../client');
    const g = apiClient.finance.get as vi.Mock,
      p = apiClient.finance.post as vi.Mock;
    g.mockResolvedValue(ok(null));
    p.mockResolvedValue(ok(null));
    await auditV52Api.detectAnomalies({ detection_type: 'amount' });
    expect(p).toHaveBeenCalledWith('/audit-v52/anomaly/detect', { detection_type: 'amount' });
    await auditV52Api.listAnomalyAlerts({ severity: 'high' });
    expect(g).toHaveBeenCalledWith('/audit-v52/anomaly/alerts', { params: { severity: 'high' } });
    await auditV52Api.getAnomalySummary();
    expect(g).toHaveBeenCalledWith('/audit-v52/anomaly/summary', { params: undefined });
    await auditV52Api.configureDetection({ threshold: 3 });
    expect(p).toHaveBeenCalledWith('/audit-v52/anomaly/config', { threshold: 3 });
  });
  it('实时预警 4 条路径正确', async () => {
    const { auditV52Api } = await import('../finance/auditV52');
    const { apiClient } = await import('../client');
    const g = apiClient.finance.get as vi.Mock,
      p = apiClient.finance.post as vi.Mock;
    g.mockResolvedValue(ok(null));
    p.mockResolvedValue(ok(null));
    await auditV52Api.listAlerts({ channel: 'email' });
    expect(g).toHaveBeenCalledWith('/audit-v52/alerts', { params: { channel: 'email' } });
    await auditV52Api.createAlertConfig({ channel: 'email', threshold: 'high', recipients: {} });
    expect(p).toHaveBeenCalledWith('/audit-v52/alerts/config', {
      channel: 'email',
      threshold: 'high',
      recipients: {},
    });
    await auditV52Api.listAlertConfigs();
    expect(g).toHaveBeenCalledWith('/audit-v52/alerts/config/list');
    await auditV52Api.acknowledgeAlert('a1', 'u1');
    expect(p).toHaveBeenCalledWith('/audit-v52/alerts/a1/acknowledge', { acknowledged_by: 'u1' });
  });
});
