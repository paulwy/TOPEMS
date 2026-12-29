import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, fireEvent, within } from '@/__tests__/test-utils';

import AnnouncementPage from '../AnnouncementPage';

// 当前登录人显示名：本文件用可变变量，让两条用例分别覆盖「有身份」「无身份」
const auth = vi.hoisted(() => ({ displayName: '' }));

const createMock = vi.hoisted(() =>
  vi.fn().mockResolvedValue({ success: true, code: 0, message: '', data: null })
);

vi.mock('@/store/authStore', () => ({
  useAuthDisplayName: () => auth.displayName,
}));

vi.mock('@/api/erp/core', () => ({
  announcementApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: { items: [], total: 0 },
    }),
    create: createMock,
    update: vi.fn(),
    delete: vi.fn(),
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (k: string) => k }),
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
    language: 'zh',
    on: () => {},
    use: () => ({ init: () => {} }),
    init: () => {},
  },
}));

const openCreateModalAndSubmit = () => {
  fireEvent.click(screen.getByRole('button', { name: 'oa.announcement_page.k11' }));
  const dialog = screen.getByRole('dialog');
  fireEvent.change(within(dialog).getByPlaceholderText('oa.announcement_page.k38'), {
    target: { value: '停电检修通知' },
  });
  fireEvent.change(within(dialog).getByPlaceholderText('oa.announcement_page.k42'), {
    target: { value: '本周六 9:00 起检修，预计 2 小时。' },
  });
  // k35 是「取消」，k34 才是新建弹窗的提交按钮（编辑态是 k36）
  fireEvent.click(within(dialog).getByRole('button', { name: 'oa.announcement_page.k34' }));
};

describe('AnnouncementPage 发布人身份', () => {
  beforeEach(() => {
    createMock.mockClear();
  });

  it('当前登录人缺失时拒绝提交，且不伪造 system 身份', async () => {
    auth.displayName = '';
    renderWithProviders(<AnnouncementPage />);

    openCreateModalAndSubmit();

    expect(createMock).not.toHaveBeenCalled();
    expect(await screen.findByText('oa.announcement_page.author_unavailable')).toBeTruthy();
  });

  it('当前登录人存在时用真实姓名作为 author', async () => {
    auth.displayName = '张三';
    renderWithProviders(<AnnouncementPage />);

    openCreateModalAndSubmit();

    expect(createMock).toHaveBeenCalledTimes(1);
    const payload = createMock.mock.calls[0][0] as { author: string };
    expect(payload.author).toBe('张三');
  });
});
