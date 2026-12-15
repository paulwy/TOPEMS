import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../../client', () => {
  const mockQmsClient = {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    delete: vi.fn(),
  };
  return {
    apiClient: { qms: mockQmsClient },
    default: { qms: mockQmsClient },
  };
});

// 2026-12-15：QmsAuditRedesignPage 的删除此前是 `setTimeout(500)` 假成功（不落库），
// QmsInspectionRedesignPage 同样。这里锁住两条真实删除请求的 URL / 方法 / 返回值，
// 避免以后又退回"前端假装删掉"。
describe('QMS 删除动作走真实接口', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('auditApi.deleteAuditPlan 调用 DELETE /audit-plans/{id}', async () => {
    const { auditApi } = await import('../audit');
    const { apiClient } = await import('../../client');
    vi.mocked(apiClient.qms.delete).mockResolvedValue({
      code: 200,
      success: true,
      data: true,
      message: '审核计划删除成功',
    } as never);

    const res = await auditApi.deleteAuditPlan('11111111-1111-1111-1111-111111111111');

    expect(apiClient.qms.delete).toHaveBeenCalledWith(
      '/audit-plans/11111111-1111-1111-1111-111111111111'
    );
    expect(res.success).toBe(true);
    expect(res.data).toBe(true);
  });

  it('inspectionApi.deleteCheck 调用 DELETE /checks/{id}', async () => {
    const { inspectionApi } = await import('../inspection');
    const { apiClient } = await import('../../client');
    vi.mocked(apiClient.qms.delete).mockResolvedValue({
      code: 200,
      success: true,
      data: true,
      message: '删除成功',
    } as never);

    await inspectionApi.deleteCheck('22222222-2222-2222-2222-222222222222');

    expect(apiClient.qms.delete).toHaveBeenCalledWith(
      '/checks/22222222-2222-2222-2222-222222222222'
    );
  });

  it('deleteAuditPlan 把后端 409 原样透出给调用方', async () => {
    const { auditApi } = await import('../audit');
    const { apiClient } = await import('../../client');
    vi.mocked(apiClient.qms.delete).mockRejectedValue(
      new Error('只有草稿或已取消的审核计划可以删除')
    );

    await expect(auditApi.deleteAuditPlan('33333333-3333-3333-3333-333333333333')).rejects.toThrow(
      '只有草稿或已取消的审核计划可以删除'
    );
  });
});
