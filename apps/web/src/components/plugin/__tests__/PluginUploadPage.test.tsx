import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';
import PluginUploadPage from '../PluginUploadPage';

const mockUploadPlugin = vi.hoisted(() => vi.fn());
const mockAddNotification = vi.hoisted(() => vi.fn());

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'zh-CN' },
  }),
}));

vi.mock('@/api/plugin/plugin', () => ({
  pluginApi: { uploadPlugin: mockUploadPlugin },
}));

vi.mock('@/store', () => ({
  // 页面按 selector 取 `state.addNotification`，mock 必须支持两种调用形态
  useNotificationStore: (selector?: (state: { addNotification: unknown }) => unknown) => {
    const state = { addNotification: mockAddNotification };
    return selector ? selector(state) : state;
  },
}));

const fillBasics = () => {
  fireEvent.change(screen.getByLabelText(/plugin.upload_page.form.name/), {
    target: { value: '库存预警' },
  });
  fireEvent.change(screen.getByLabelText(/plugin.upload_page.form.code/), {
    target: { value: 'stock-alert' },
  });
  fireEvent.change(screen.getByLabelText(/plugin.upload_page.form.description/), {
    target: { value: '低于安全库存时告警' },
  });
};

const goToStep1 = async () => {
  fireEvent.click(screen.getByText('plugin.action.next'));
  await screen.findByLabelText(/plugin.upload_page.form.author/);
};

const goToStep2 = async () => {
  await goToStep1();
  fireEvent.change(screen.getByLabelText(/plugin.upload_page.form.author/), {
    target: { value: '王工' },
  });
  fireEvent.click(screen.getByText('plugin.action.next'));
  await screen.findByText('plugin.upload_page.section.upload_files');
};

describe('PluginUploadPage（提交真调用后端）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockUploadPlugin.mockReset();
  });

  it('提交调 pluginApi.uploadPlugin，入参与后端 UploadPluginRequest 对齐后进入成功页', async () => {
    mockUploadPlugin.mockResolvedValue({ success: true, data: { id: 'p-1', code: 'stock-alert' } });
    renderWithProviders(<PluginUploadPage />);

    fillBasics();
    await goToStep2();
    fireEvent.click(screen.getByText('plugin.action.submit'));

    await waitFor(() => {
      expect(mockUploadPlugin).toHaveBeenCalledTimes(1);
    });
    expect(mockUploadPlugin).toHaveBeenCalledWith({
      code: 'stock-alert',
      name: '库存预警',
      version: '1.0.0',
      description: '低于安全库存时告警',
      category: 'finance',
      plugin_type: 'business',
      is_free: true,
      price_cents: 0,
      author_name: '王工',
    });

    await screen.findByText('plugin.upload_page.success.title');
    // 成功页显示真实创建出来的 code，并明确是草稿
    expect(screen.getByText('plugin.upload_page.success.code')).toBeInTheDocument();
    expect(mockAddNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'success' }));
  });

  it('后端 success:false 时停在第 2 步并展示错误原文，不伪装成功', async () => {
    mockUploadPlugin.mockResolvedValue({ success: false, message: '插件代码已存在' });
    renderWithProviders(<PluginUploadPage />);

    fillBasics();
    await goToStep2();
    fireEvent.click(screen.getByText('plugin.action.submit'));

    await screen.findByText('插件代码已存在');
    expect(screen.queryByText('plugin.upload_page.success.title')).not.toBeInTheDocument();
    expect(screen.getByText('plugin.upload_page.section.upload_files')).toBeInTheDocument();
    expect(mockAddNotification).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'error', message: '插件代码已存在' })
    );
  });

  it('必填缺失时前端先拦，不发请求', async () => {
    renderWithProviders(<PluginUploadPage />);

    fireEvent.click(screen.getByText('plugin.action.next'));
    await waitFor(() => {
      expect(screen.getByText('plugin.upload_page.validation.name_required')).toBeInTheDocument();
    });
    expect(mockUploadPlugin).not.toHaveBeenCalled();
    // 仍停在第 0 步
    expect(screen.getByLabelText(/plugin.upload_page.form.name/)).toBeInTheDocument();
  });
});
