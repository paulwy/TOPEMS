import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import AiModelSettingsPage from '../AiModelSettingsPage';

// 页面用 useTranslation + i18n.t；断言里只用 key 原文，避免依赖具体中文。
vi.mock('@/i18n', () => ({
  default: { t: (k: string) => k },
}));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (k: string) => k }),
}));

const MODELS = [
  {
    id: '11111111-1111-1111-1111-111111111111',
    name: 'Qwen-Max',
    provider: 'Alibaba',
    type: 'chat',
    status: 'active',
    description: '通用对话模型',
    max_tokens: 8192,
    pricing: { input_per_1k: 0.004, output_per_1k: 0.012 },
    capabilities: ['chat', 'tool'],
  },
  {
    id: '22222222-2222-2222-2222-222222222222',
    name: 'BGE-M3',
    provider: 'BAAI',
    type: 'embedding',
    status: 'inactive',
    description: '向量化模型',
    max_tokens: null,
    pricing: null,
    capabilities: null,
  },
];

const addNotification = vi.fn();

vi.mock('@/store', () => {
  return {
    useNotificationStore: (
      selector?: (s: { addNotification: typeof addNotification }) => unknown
    ) => (selector ? selector({ addNotification }) : { addNotification }),
  };
});

vi.mock('@/api/ai', () => {
  return {
    aiApi: {
      listModels: vi.fn(async () => ({ success: true, data: MODELS })),
      getSettings: vi.fn(async () => ({
        success: true,
        data: {
          default_model: '11111111-1111-1111-1111-111111111111',
          max_tokens: 2048,
          temperature: 0.7,
          enable_streaming: true,
          enable_function_calling: false,
          available_models: [],
        },
      })),
      updateSettings: vi.fn(async () => ({ success: true, data: {} })),
      getModelConfig: vi.fn(async () => ({
        success: true,
        data: {
          model_id: '11111111-1111-1111-1111-111111111111',
          temperature: 0.3,
          max_tokens: 4096,
          top_p: 0.9,
          frequency_penalty: 0,
          presence_penalty: 0,
          system_prompt: '你是财务助手',
        },
      })),
      updateModelConfig: vi.fn(async () => ({ success: true, data: { success: true } })),
      getUsageStats: vi.fn(async () => ({
        success: true,
        data: {
          total_tokens: 3000,
          total_requests: 30,
          total_cost: 1.5,
          breakdown: [
            {
              date: '2026-12-01',
              model_id: '11111111-1111-1111-1111-111111111111',
              tokens: 3000,
              requests: 30,
              cost: 1.5,
            },
          ],
        },
      })),
    },
  };
});

// 全局 setup-mocks 把 SettingsPageTemplate 换成了不渲染内容的 stub；
// 本用例要看页面真实内容，这里换成「把所有 tab 的 section 内容平铺渲染」的轻量桩。
vi.mock('@/components/templates', () => ({
  SettingsPageTemplate: ({
    title,
    tabs,
  }: {
    title: string;
    tabs?: Array<{
      id: string;
      label: string;
      sections?: Array<{ id: string; content?: React.ReactNode }>;
    }>;
  }) => (
    <div>
      <h1>{title}</h1>
      {(tabs ?? []).map((tab) => (
        <div
          key={tab.id}
          data-testid={`tab-${tab.id}`}
        >
          {(tab.sections ?? []).map((section) => (
            <div key={section.id}>{section.content}</div>
          ))}
        </div>
      ))}
    </div>
  ),
  default: () => null,
}));

// 图表在 jsdom 里没有尺寸，换成占位元素，只验证「拿到了真实数据」这件事
vi.mock('@/components/charts', () => ({
  LazyChart: ({ type, data }: { type: string; data: Array<Record<string, unknown>> }) => (
    <div data-testid={`chart-${type}`}>{JSON.stringify(data)}</div>
  ),
}));

describe('AiModelSettingsPage（模型设置接真实 API）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('模型卡片来自 /ai/models，不再渲染内置假模型', async () => {
    renderWithProviders(<AiModelSettingsPage />);
    await waitFor(() => {
      expect(screen.getByText('Qwen-Max')).toBeInTheDocument();
    });
    expect(screen.getByText('BGE-M3')).toBeInTheDocument();
    // 旧 mock 里的模型不应再出现
    expect(screen.queryByText('GPT-4')).not.toBeInTheDocument();
    expect(screen.queryByText('Claude 3 Opus')).not.toBeInTheDocument();
  });

  it('保存配置调用 updateModelConfig，并回填了后端下发的参数', async () => {
    const { aiApi } = await import('@/api/ai');
    renderWithProviders(<AiModelSettingsPage />);

    // 等配置读取完成并回填到表单（system_prompt 进文本框），再点保存
    await waitFor(() => {
      expect(aiApi.getModelConfig).toHaveBeenCalledWith('11111111-1111-1111-1111-111111111111');
    });
    await screen.findByDisplayValue('你是财务助手');

    const saveButton = await screen.findByRole('button', {
      name: 'ai.model_settings.action.save_config',
    });
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(aiApi.updateModelConfig).toHaveBeenCalledTimes(1);
    });
    expect(aiApi.updateModelConfig).toHaveBeenCalledWith(
      '11111111-1111-1111-1111-111111111111',
      expect.objectContaining({ temperature: 0.3, max_tokens: 4096, top_p: 0.9 })
    );
    await waitFor(() => {
      expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'success' }));
    });
  });

  it('保存失败时提示错误，而不是假报成功', async () => {
    const { aiApi } = await import('@/api/ai');
    (aiApi.updateModelConfig as unknown as ReturnType<typeof vi.fn>).mockRejectedValueOnce(
      new Error('403 无权限')
    );
    renderWithProviders(<AiModelSettingsPage />);

    const saveButton = await screen.findByRole('button', {
      name: 'ai.model_settings.action.save_config',
    });
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(addNotification).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error', message: '403 无权限' })
      );
    });
  });

  it('用量图与明细来自 /ai/models/usage 聚合结果', async () => {
    const { aiApi } = await import('@/api/ai');
    renderWithProviders(<AiModelSettingsPage />);

    await waitFor(() => {
      expect(aiApi.getUsageStats).toHaveBeenCalled();
    });
    await waitFor(() => {
      const chart = screen.getByTestId('chart-line');
      expect(chart.textContent).toContain('2026-12-01');
      expect(chart.textContent).toContain('3000');
    });
  });

  it('模型列表为空时给出空态，而不是编一个默认模型', async () => {
    const { aiApi } = await import('@/api/ai');
    (aiApi.listModels as unknown as ReturnType<typeof vi.fn>).mockResolvedValueOnce({
      success: true,
      data: [],
    });
    renderWithProviders(<AiModelSettingsPage />);
    await waitFor(() => {
      expect(screen.getByText('ai.model_settings.empty.title')).toBeInTheDocument();
    });
  });
});
