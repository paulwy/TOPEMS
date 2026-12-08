import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent, within } from '@/__tests__/test-utils';
import ContactsPage from '../ContactsPage';

// 让 t() 直接返回 key，断言不依赖具体语言包（i18n 文案由 i18n 门禁单独保证）。
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'zh' } }),
}));

const apiMocks = vi.hoisted(() => ({
  listContacts: vi.fn(),
  listFriends: vi.fn(),
  listFriendRequests: vi.fn(),
  sendFriendRequest: vi.fn(),
  updateFriendRemark: vi.fn(),
  removeFriend: vi.fn(),
  acceptFriendRequest: vi.fn(),
  rejectFriendRequest: vi.fn(),
  getPendingRequestCount: vi.fn(),
}));

vi.mock('@/api/im', () => ({
  imApi: {
    listContacts: apiMocks.listContacts,
    listFriends: apiMocks.listFriends,
    listFriendRequests: apiMocks.listFriendRequests,
    sendFriendRequest: apiMocks.sendFriendRequest,
    updateFriendRemark: apiMocks.updateFriendRemark,
    removeFriend: apiMocks.removeFriend,
    acceptFriendRequest: apiMocks.acceptFriendRequest,
    rejectFriendRequest: apiMocks.rejectFriendRequest,
    getPendingRequestCount: apiMocks.getPendingRequestCount,
  },
}));

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

const directoryItem = {
  id: 'u1',
  name: '张三',
  department: '研发部',
  position: '工程师',
  avatar_url: null,
};

const friendItem = {
  id: 'f1',
  friend_user_id: 'u2',
  name: '李四',
  remark: '同事',
  department: '产品部',
  position: '经理',
  avatar_url: null,
};

const requestItem = {
  id: 'r1',
  from_user_id: 'u3',
  to_user_id: 'me',
  message: '你好',
  status: 'pending',
  created_at: '2026-12-08T08:00:00.000Z',
  responded_at: null,
  counterpart: {
    id: 'u3',
    name: '王五',
    department: '市场部',
    position: '专员',
    avatar_url: null,
  },
};

describe('ContactsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.history.replaceState({}, '', '/');
    apiMocks.listContacts.mockResolvedValue(
      ok({ items: [directoryItem], total: 1, page: 1, page_size: 20 })
    );
    apiMocks.listFriends.mockResolvedValue(
      ok({ items: [friendItem], total: 1, page: 1, page_size: 20 })
    );
    apiMocks.listFriendRequests.mockResolvedValue(
      ok({ items: [requestItem], total: 1, page: 1, page_size: 20 })
    );
    apiMocks.sendFriendRequest.mockResolvedValue(
      ok({ status: 'pending', friend_user_id: 'u1', request_id: 'r9' })
    );
    apiMocks.removeFriend.mockResolvedValue(ok({ removed: true, friend_user_id: 'u2' }));
    apiMocks.acceptFriendRequest.mockResolvedValue(ok({ status: 'accepted', request_id: 'r1' }));
    apiMocks.getPendingRequestCount.mockResolvedValue(ok({ count: 0 }));
  });

  it('企业目录加载并发起好友申请（携带留言）', async () => {
    renderWithProviders(<ContactsPage />);

    await waitFor(() => expect(apiMocks.listContacts).toHaveBeenCalled());
    expect(await screen.findByText('张三')).toBeInTheDocument();
    expect(apiMocks.listContacts).toHaveBeenCalledWith({
      keyword: undefined,
      page: 1,
      page_size: 20,
    });

    // 打开加好友对话框并填写留言。
    fireEvent.click(screen.getAllByRole('button', { name: 'im.contacts_page.add_friend' })[0]);
    const messageInput = await screen.findByLabelText('im.contacts_page.add_message_label');
    fireEvent.change(messageInput, { target: { value: '我是研发部的' } });
    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.send' }));

    await waitFor(() =>
      expect(apiMocks.sendFriendRequest).toHaveBeenCalledWith('u1', '我是研发部的')
    );
  });

  it('好友列表展示备注，删除需二次确认并调用解除接口', async () => {
    renderWithProviders(<ContactsPage />);

    fireEvent.click(screen.getByRole('tab', { name: 'im.contacts_page.tab_friends' }));

    await waitFor(() => expect(apiMocks.listFriends).toHaveBeenCalled());
    expect(await screen.findByText('李四')).toBeInTheDocument();
    expect(screen.getByText('同事')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.remove_friend' }));
    const confirmButton = await screen.findByRole('button', { name: 'im.contacts_page.confirm' });
    fireEvent.click(confirmButton);

    await waitFor(() => expect(apiMocks.removeFriend).toHaveBeenCalledWith('u2'));
  });

  it('收到的申请可接受，调用 accept 接口', async () => {
    renderWithProviders(<ContactsPage />);

    fireEvent.click(screen.getByRole('tab', { name: 'im.contacts_page.tab_requests' }));

    await waitFor(() => expect(apiMocks.listFriendRequests).toHaveBeenCalled());
    expect(await screen.findByText('王五')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.accept' }));

    await waitFor(() => expect(apiMocks.acceptFriendRequest).toHaveBeenCalledWith('r1'));
  });

  it('?tab=requests 深链直达申请 Tab 并加载申请列表', async () => {
    window.history.replaceState({}, '', '/im/contacts?tab=requests');
    renderWithProviders(<ContactsPage />);

    const requestsTab = await screen.findByRole('tab', { name: /tab_requests/ });
    expect(requestsTab).toHaveAttribute('aria-selected', 'true');
    await waitFor(() => expect(apiMocks.listFriendRequests).toHaveBeenCalled());
    expect(await screen.findByText('王五')).toBeInTheDocument();
  });

  it('申请 Tab 展示待处理数量角标', async () => {
    apiMocks.getPendingRequestCount.mockResolvedValue(ok({ count: 3 }));
    renderWithProviders(<ContactsPage />);

    const requestsTab = await screen.findByRole('tab', { name: /tab_requests/ });
    await waitFor(() => expect(within(requestsTab).getByText('3')).toBeInTheDocument());
  });

  it('切换到申请 Tab 时重新拉取待处理计数', async () => {
    apiMocks.getPendingRequestCount.mockResolvedValue(ok({ count: 1 }));
    renderWithProviders(<ContactsPage />);

    await waitFor(() => expect(apiMocks.getPendingRequestCount).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole('tab', { name: /tab_requests/ }));

    await waitFor(() => expect(apiMocks.getPendingRequestCount).toHaveBeenCalledTimes(2));
  });
});
