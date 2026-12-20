import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const c = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { notification: c }, default: { notification: c } };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('notification 未读 / 星标接口', () => {
  beforeEach(() => vi.clearAllMocks());

  it('markAsUnread 打 PUT /notifications/{id}/unread（与后端 mark_as_unread 对齐）', async () => {
    const { markAsUnread } = await import('../notification/index');
    const { apiClient } = await import('../client');
    const put = apiClient.notification.put as vi.Mock;
    put.mockResolvedValue(ok(null));
    await markAsUnread('n-1');
    expect(put).toHaveBeenCalledWith('/notifications/n-1/unread');
  });

  it('setNotificationStarred 打 PUT /notifications/{id}/star 并带 { starred }', async () => {
    const { setNotificationStarred } = await import('../notification/index');
    const { apiClient } = await import('../client');
    const put = apiClient.notification.put as vi.Mock;
    put.mockResolvedValue(ok({ id: 'n-1', is_starred: true }));
    await setNotificationStarred('n-1', true);
    expect(put).toHaveBeenCalledWith('/notifications/n-1/star', { starred: true });
    await setNotificationStarred('n-1', false);
    expect(put).toHaveBeenLastCalledWith('/notifications/n-1/star', { starred: false });
  });

  it('notificationApi.markUnread 与导出的 markAsUnread 是同一实现', async () => {
    const mod = await import('../notification/index');
    expect(mod.notificationApi.markUnread).toBe(mod.markAsUnread);
  });
});
