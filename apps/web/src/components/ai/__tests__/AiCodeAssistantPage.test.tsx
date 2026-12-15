import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import AiCodeAssistantPage from '@/components/ai/AiCodeAssistantPage';

const generateCode = vi.fn();
const explainCode = vi.fn();
const reviewCode = vi.fn();
const addNotification = vi.fn();

vi.mock('@/api/ai', () => ({
  aiApi: { listTemplates: vi.fn(async () => ({ success: true, data: [] })) },
}));

vi.mock('@/api/ai/code', () => ({
  codeApi: {
    generateCode: (...args: unknown[]) => generateCode(...args),
    explainCode: (...args: unknown[]) => explainCode(...args),
    fixCodeBug: vi.fn(),
    optimizeCode: vi.fn(),
    reviewCode: (...args: unknown[]) => reviewCode(...args),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: { addNotification: typeof addNotification }) => unknown) =>
    selector({ addNotification }),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/i18n', () => ({ default: { t: (key: string) => key, language: 'zh' } }));

vi.mock('@/components/templates', () => ({
  AiToolPageTemplate: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  // 其它模板页面共用该 barrel，这里给个空壳避免 import 失败
  ListPageTemplate: () => null,
  StatsPageTemplate: () => null,
  DetailPageTemplate: () => null,
  FormPageTemplate: () => null,
  SettingsPageTemplate: () => null,
}));

vi.mock('@/components/common', () => ({
  Grid: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: () => ({ data: undefined, isLoading: false, isError: false, refetch: vi.fn() }),
}));

vi.mock('@mui/material', async () => {
  const actual = await vi.importActual<Record<string, unknown>>('@mui/material');
  return actual;
});

const renderPage = () => render(<AiCodeAssistantPage />);

describe('AiCodeAssistantPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('生成走真实接口，并把模型返回的代码渲染出来', async () => {
    generateCode.mockResolvedValue({
      success: true,
      data: { code: 'export const answer = 42;', language: 'typescript', framework: 'react' },
    });

    renderPage();

    fireEvent.change(screen.getByPlaceholderText('ai.code_assistant.placeholder.describe_code'), {
      target: { value: '写一个常量' },
    });
    fireEvent.click(screen.getByText('ai.code_assistant.action.generate_code'));

    await waitFor(() =>
      expect(generateCode).toHaveBeenCalledWith({
        prompt: '写一个常量',
        language: 'typescript',
        framework: 'react',
      })
    );
    await waitFor(() => expect(screen.getByText('export const answer = 42;')).toBeTruthy());
  });

  it('模型未配置（503）时展示服务端说明，不伪造结果', async () => {
    generateCode.mockRejectedValue({
      response: { data: { message: 'AI 代码助手不可用：请配置模型服务' } },
    });

    renderPage();

    fireEvent.change(screen.getByPlaceholderText('ai.code_assistant.placeholder.describe_code'), {
      target: { value: '写一个常量' },
    });
    fireEvent.click(screen.getByText('ai.code_assistant.action.generate_code'));

    expect(await screen.findByText('AI 代码助手不可用：请配置模型服务')).toBeTruthy();
  });

  it('评审结果来自接口，分数不再是写死的 75', async () => {
    reviewCode.mockResolvedValue({
      success: true,
      data: {
        score: 62,
        issues: [
          { severity: 'warning', line: 3, description: '缺少错误处理', suggestion: '加 try/catch' },
        ],
        suggestions: ['补充单测'],
      },
    });

    renderPage();

    fireEvent.click(screen.getByText('ai.code_assistant.tab.review'));
    fireEvent.click(screen.getByText('ai.code_assistant.action.start_review'));

    await waitFor(() => expect(reviewCode).toHaveBeenCalledTimes(1));
    expect(await screen.findByText('62')).toBeTruthy();
    expect(await screen.findByText(/缺少错误处理/)).toBeTruthy();
    expect(await screen.findByText('补充单测', { exact: false })).toBeTruthy();
  });
});
