import { describe, it, expect, vi, beforeEach } from 'vitest';

import { imApi } from '../index';
import { apiClient } from '../../client';

// 测试位于 src/api/im/__tests__，client 在 src/api/client。
vi.mock('../../client', () => {
  const im = {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    delete: vi.fn(),
  };
  return { apiClient: { im }, default: { im } };
});

const ok = (data: unknown = null) => ({ success: true, data, message: 'ok' });

describe('IM 通讯录 / 好友 / 分组 API', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    (apiClient.im.get as vi.Mock).mockResolvedValue(ok({ items: [], total: 0 }));
    (apiClient.im.post as vi.Mock).mockResolvedValue(ok());
    (apiClient.im.put as vi.Mock).mockResolvedValue(ok());
    (apiClient.im.delete as vi.Mock).mockResolvedValue(ok());
  });

  it('企业目录：列表带查询参数、详情走 /contacts/{id}', async () => {
    await imApi.listContacts({ keyword: '张', page: 1, page_size: 20 });
    expect(apiClient.im.get).toHaveBeenCalledWith('/contacts', {
      params: { keyword: '张', page: 1, page_size: 20 },
    });

    await imApi.getContact('u1');
    expect(apiClient.im.get).toHaveBeenCalledWith('/contacts/u1');
  });

  it('好友：列表分页、发起申请、解除、改备注', async () => {
    await imApi.listFriends({ keyword: '同事', page: 2, page_size: 10 });
    expect(apiClient.im.get).toHaveBeenCalledWith('/friends', {
      params: { keyword: '同事', page: 2, page_size: 10 },
    });

    await imApi.sendFriendRequest('u2', '你好');
    expect(apiClient.im.post).toHaveBeenCalledWith('/contacts', {
      friend_user_id: 'u2',
      message: '你好',
    });

    // 无留言时不应携带 message 字段。
    await imApi.sendFriendRequest('u3');
    expect(apiClient.im.post).toHaveBeenLastCalledWith('/contacts', {
      friend_user_id: 'u3',
    });

    await imApi.removeFriend('u2');
    expect(apiClient.im.delete).toHaveBeenCalledWith('/contacts/u2');

    await imApi.updateFriendRemark('u2', '同事');
    expect(apiClient.im.put).toHaveBeenCalledWith('/contacts/u2', { remark: '同事' });

    // 清空备注传 null。
    await imApi.updateFriendRemark('u2', null);
    expect(apiClient.im.put).toHaveBeenLastCalledWith('/contacts/u2', { remark: null });
  });

  it('好友申请：列表方向、接受、拒绝', async () => {
    await imApi.listFriendRequests({ direction: 'outgoing', page: 1, page_size: 20 });
    expect(apiClient.im.get).toHaveBeenCalledWith('/friend-requests', {
      params: { direction: 'outgoing', page: 1, page_size: 20 },
    });

    await imApi.acceptFriendRequest('r1');
    expect(apiClient.im.post).toHaveBeenCalledWith('/friend-requests/r1/accept');

    await imApi.rejectFriendRequest('r1');
    expect(apiClient.im.post).toHaveBeenCalledWith('/friend-requests/r1/reject');
  });

  it('分组：列表/创建/更新/删除路径与请求体', async () => {
    await imApi.listContactGroups();
    expect(apiClient.im.get).toHaveBeenCalledWith('/contact-groups');

    await imApi.createContactGroup({ name: '同事', sort: 1 });
    expect(apiClient.im.post).toHaveBeenCalledWith('/contact-groups', {
      name: '同事',
      sort: 1,
    });

    await imApi.updateContactGroup('g1', { name: '好友' });
    expect(apiClient.im.put).toHaveBeenCalledWith('/contact-groups/g1', { name: '好友' });

    await imApi.deleteContactGroup('g1');
    expect(apiClient.im.delete).toHaveBeenCalledWith('/contact-groups/g1');
  });

  it('分组成员：批量加入与单个移除', async () => {
    await imApi.addGroupMembers('g1', ['u2', 'u3']);
    expect(apiClient.im.post).toHaveBeenCalledWith('/contact-groups/g1/members', {
      friend_user_ids: ['u2', 'u3'],
    });

    await imApi.removeGroupMember('g1', 'u2');
    expect(apiClient.im.delete).toHaveBeenCalledWith('/contact-groups/g1/members/u2');
  });
});
