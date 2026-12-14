import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const c = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { file: c }, default: { file: c } };
});
vi.mock('../file/index', () => ({
  fileApi: { upload: vi.fn(), downloadAttachment: vi.fn() },
}));
const ok = (data: unknown) => ({ success: true, data, message: 'ok' });
describe('File Center API', () => {
  beforeEach(() => vi.clearAllMocks());
  it('列表/搜索/统计路径正确', async () => {
    const { fileCenterApi } = await import('../file/center');
    const { apiClient } = await import('../client');
    const g = apiClient.file.get as vi.Mock;
    g.mockResolvedValue(ok(null));
    await fileCenterApi.list({ page: 1, page_size: 50 });
    expect(g).toHaveBeenCalledWith('/files', { params: { page: 1, page_size: 50 } });
    await fileCenterApi.search('report');
    expect(g).toHaveBeenCalledWith('/files/search', { params: { search: 'report' } });
    await fileCenterApi.stats();
    expect(g).toHaveBeenCalledWith('/files/stats');
    await fileCenterApi.shared();
    expect(g).toHaveBeenCalledWith('/files/shared');
  });
  it('权限读写路径正确', async () => {
    const { fileCenterApi } = await import('../file/center');
    const { apiClient } = await import('../client');
    const g = apiClient.file.get as vi.Mock,
      p = apiClient.file.post as vi.Mock;
    g.mockResolvedValue(ok([]));
    p.mockResolvedValue(ok(null));
    await fileCenterApi.listPermissions('f1');
    expect(g).toHaveBeenCalledWith('/files/f1/permissions');
    await fileCenterApi.setPermission('f1', 'u1', 'write');
    expect(p).toHaveBeenCalledWith('/files/f1/permissions', { user_id: 'u1', permission: 'write' });
  });
  it('导出/重命名/删除路径正确', async () => {
    const { fileCenterApi } = await import('../file/center');
    const { apiClient } = await import('../client');
    const p = apiClient.file.post as vi.Mock,
      u = apiClient.file.put as vi.Mock,
      d = apiClient.file.delete as vi.Mock;
    p.mockResolvedValue(ok(null));
    u.mockResolvedValue(ok(null));
    d.mockResolvedValue(ok(null));
    await fileCenterApi.exportManifest(['f1', 'f2']);
    expect(p).toHaveBeenCalledWith('/files/export', { file_ids: ['f1', 'f2'] });
    await fileCenterApi.update('f1', { name: 'new' });
    expect(u).toHaveBeenCalledWith('/files/f1', { name: 'new' });
    await fileCenterApi.remove('f1');
    expect(d).toHaveBeenCalledWith('/files/f1');
  });
});
