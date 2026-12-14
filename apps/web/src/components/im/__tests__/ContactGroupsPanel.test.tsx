import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';
import ContactGroupsPanel from '../ContactGroupsPanel';

// 让 t() 直接返回 key，断言不依赖具体语言包（i18n 文案由 i18n 门禁单独保证）。
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'zh' } }),
}));

const apiMocks = vi.hoisted(() => ({
  listContactGroups: vi.fn(),
  createContactGroup: vi.fn(),
  updateContactGroup: vi.fn(),
  deleteContactGroup: vi.fn(),
  addGroupMembers: vi.fn(),
  removeGroupMember: vi.fn(),
  listFriends: vi.fn(),
}));

vi.mock('@/api/im', () => ({
  imApi: {
    listContactGroups: apiMocks.listContactGroups,
    createContactGroup: apiMocks.createContactGroup,
    updateContactGroup: apiMocks.updateContactGroup,
    deleteContactGroup: apiMocks.deleteContactGroup,
    addGroupMembers: apiMocks.addGroupMembers,
    removeGroupMember: apiMocks.removeGroupMember,
    listFriends: apiMocks.listFriends,
  },
}));

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

const group1 = {
  id: 'g1',
  name: '同事组',
  sort: 0,
  member_count: 1,
  member_user_ids: ['u2'],
  created_at: '2026-12-08T08:00:00.000Z',
  updated_at: '2026-12-08T08:00:00.000Z',
};

const friendLi = {
  id: 'f2',
  friend_user_id: 'u2',
  name: '李四',
  remark: '产品经理',
  department: '产品部',
  position: '经理',
  avatar_url: null,
};

const friendWang = {
  id: 'f3',
  friend_user_id: 'u3',
  name: '王五',
  remark: null,
  department: '研发部',
  position: '工程师',
  avatar_url: null,
};

describe('ContactGroupsPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiMocks.listContactGroups.mockResolvedValue(ok({ items: [group1], total: 1 }));
    apiMocks.listFriends.mockResolvedValue(
      ok({ items: [friendLi, friendWang], total: 2, page: 1, page_size: 200 })
    );
    apiMocks.createContactGroup.mockResolvedValue(
      ok({ ...group1, id: 'g2', name: '项目组', member_user_ids: [], member_count: 0 })
    );
    apiMocks.updateContactGroup.mockResolvedValue(ok({ ...group1, name: '同事组2', sort: 5 }));
    apiMocks.addGroupMembers.mockResolvedValue(
      ok({ group_id: 'g1', requested: 1, added: ['u3'], added_count: 1, skipped: [] })
    );
    apiMocks.removeGroupMember.mockResolvedValue(
      ok({ group_id: 'g1', friend_user_id: 'u2', removed: true })
    );
    apiMocks.deleteContactGroup.mockResolvedValue(
      ok({ deleted: true, group_id: 'g1', removed_members: 1 })
    );
  });

  it('新建分组：填写名称后调用创建接口', async () => {
    renderWithProviders(<ContactGroupsPanel notify={() => undefined} />);

    expect(await screen.findByText('同事组')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_new' }));
    const nameInput = await screen.findByLabelText('im.contacts_page.group_name_label');
    fireEvent.change(nameInput, { target: { value: '  项目组  ' } });
    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.save' }));

    await waitFor(() =>
      expect(apiMocks.createContactGroup).toHaveBeenCalledWith({
        name: '项目组',
        sort: 0,
      })
    );
  });

  it('重命名并修改排序值时调用更新接口（含 sort）', async () => {
    renderWithProviders(<ContactGroupsPanel notify={() => undefined} />);

    expect(await screen.findByText('同事组')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_rename' }));
    const nameInput = await screen.findByLabelText('im.contacts_page.group_name_label');
    fireEvent.change(nameInput, { target: { value: '同事组2' } });

    const sortInput = await screen.findByLabelText('im.contacts_page.group_sort_label');
    fireEvent.change(sortInput, { target: { value: '5' } });

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.save' }));

    await waitFor(() =>
      expect(apiMocks.updateContactGroup).toHaveBeenCalledWith('g1', {
        name: '同事组2',
        sort: 5,
      })
    );
  });

  it('选中分组后可勾选未加入好友批量添加', async () => {
    renderWithProviders(<ContactGroupsPanel notify={() => undefined} />);

    fireEvent.click(await screen.findByText('同事组'));
    expect(await screen.findByText('李四')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_add_members' }));

    // 李四已在组内，候选只应出现王五。
    const wangCheckbox = await screen.findByRole('checkbox', { name: '王五' });
    expect(screen.queryByRole('checkbox', { name: '李四' })).not.toBeInTheDocument();
    fireEvent.click(wangCheckbox);

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_add_selected' }));

    await waitFor(() => expect(apiMocks.addGroupMembers).toHaveBeenCalledWith('g1', ['u3']));
  });

  it('移出成员需二次确认并调用移除接口', async () => {
    renderWithProviders(<ContactGroupsPanel notify={() => undefined} />);

    fireEvent.click(await screen.findByText('同事组'));
    expect(await screen.findByText('李四')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_remove_member' }));
    const confirmButton = await screen.findByRole('button', {
      name: 'im.contacts_page.confirm',
    });
    fireEvent.click(confirmButton);

    await waitFor(() => expect(apiMocks.removeGroupMember).toHaveBeenCalledWith('g1', 'u2'));
  });

  it('删除分组需二次确认并调用删除接口', async () => {
    renderWithProviders(<ContactGroupsPanel notify={() => undefined} />);

    expect(await screen.findByText('同事组')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'im.contacts_page.group_delete' }));
    const confirmButton = await screen.findByRole('button', {
      name: 'im.contacts_page.confirm',
    });
    fireEvent.click(confirmButton);

    await waitFor(() => expect(apiMocks.deleteContactGroup).toHaveBeenCalledWith('g1'));
  });
});
