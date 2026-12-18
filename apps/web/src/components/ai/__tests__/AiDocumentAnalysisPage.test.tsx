import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import AiDocumentAnalysisPage from '../AiDocumentAnalysisPage';

const mocks = vi.hoisted(() => ({
  addNotification: vi.fn(),
  listDocuments: vi.fn(),
  summarizeDocument: vi.fn(),
  extractKeyPoints: vi.fn(),
  documentQA: vi.fn(),
  translateDocument: vi.fn(),
}));

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/store', () => ({
  useNotificationStore: (
    selector?: (state: { addNotification: typeof mocks.addNotification }) => unknown
  ) =>
    selector
      ? selector({ addNotification: mocks.addNotification })
      : { addNotification: mocks.addNotification },
}));

vi.mock('@/api/ai', () => ({
  aiApi: {
    listDocuments: mocks.listDocuments,
    summarizeDocument: mocks.summarizeDocument,
    extractKeyPoints: mocks.extractKeyPoints,
    documentQA: mocks.documentQA,
    translateDocument: mocks.translateDocument,
  },
}));

vi.mock('@/components/templates', () => ({
  AiToolPageTemplate: ({
    leftPanel,
    tabs,
    rightPanel,
  }: {
    leftPanel?: React.ReactNode;
    tabs?: React.ReactNode;
    rightPanel?: React.ReactNode;
  }) => (
    <div>
      <div data-testid='left-panel'>{leftPanel}</div>
      <div data-testid='tabs'>{tabs}</div>
      <div data-testid='right-panel'>{rightPanel}</div>
    </div>
  ),
}));

const realDocument = {
  id: 'doc-1',
  title: '真实手册.pdf',
  filename: 'real-manual.pdf',
  filesize: 2048,
  status: 'completed',
  created_at: '2026-12-01T00:00:00.000Z',
  updated_at: '2026-12-02T00:00:00.000Z',
};

describe('AiDocumentAnalysisPage（真实文档列表与分析）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listDocuments.mockResolvedValue({ success: true, data: [realDocument] });
    mocks.summarizeDocument.mockResolvedValue({
      success: true,
      data: { document_id: 'doc-1', summary: '真实摘要内容' },
    });
    mocks.extractKeyPoints.mockResolvedValue({
      success: true,
      data: { document_id: 'doc-1', key_points: ['真实要点'] },
    });
    mocks.documentQA.mockResolvedValue({
      success: true,
      data: { answer: '真实问答答案', confidence: 0.9, sources: [], follow_up_questions: [] },
    });
    mocks.translateDocument.mockResolvedValue({
      success: true,
      data: {
        document_id: 'doc-1',
        translated_content: 'Real translated content',
        target_language: 'en',
        source_language: 'zh',
      },
    });
  });

  it('渲染后端文档，不再展示 2024 年硬编码样例', async () => {
    renderWithProviders(<AiDocumentAnalysisPage />);

    await waitFor(() => {
      expect(screen.getByText('真实手册.pdf')).toBeInTheDocument();
    });
    expect(screen.queryByText('pages.ai_document_analysis_page.2024pdf_0')).not.toBeInTheDocument();
    expect(screen.queryByText('pages.ai_document_analysis_page.docx_1')).not.toBeInTheDocument();
  });

  it('文档为空时显示空态', async () => {
    mocks.listDocuments.mockResolvedValueOnce({ success: true, data: [] });
    renderWithProviders(<AiDocumentAnalysisPage />);

    await waitFor(() => {
      expect(screen.getByTestId('ai-document-list-empty')).toBeInTheDocument();
    });
  });

  it('文档列表失败时显示错误态并支持重试', async () => {
    mocks.listDocuments.mockRejectedValueOnce(new Error('network error'));
    renderWithProviders(<AiDocumentAnalysisPage />);

    await waitFor(() => {
      expect(screen.getByTestId('ai-document-list-error')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId('ai-document-list-retry'));

    await waitFor(() => {
      expect(screen.getByText('真实手册.pdf')).toBeInTheDocument();
    });
    expect(mocks.listDocuments).toHaveBeenCalledTimes(2);
  });

  it('选择真实文档后调用摘要和要点接口，不使用静态分析结果', async () => {
    renderWithProviders(<AiDocumentAnalysisPage />);

    const documentItem = await screen.findByText('真实手册.pdf');
    fireEvent.click(documentItem);
    fireEvent.click(
      screen.getByRole('button', { name: 'ai.document_analysis.button.start_analysis' })
    );

    await waitFor(() => {
      expect(mocks.summarizeDocument).toHaveBeenCalledWith('doc-1');
      expect(mocks.extractKeyPoints).toHaveBeenCalledWith('doc-1');
    });
    expect(await screen.findByText('真实摘要内容')).toBeInTheDocument();
    expect(screen.getByText('真实要点')).toBeInTheDocument();
  });

  it('上传文件尚未接入解析时禁止假分析并显示提示', async () => {
    renderWithProviders(<AiDocumentAnalysisPage />);

    const input = document.querySelector<HTMLInputElement>('#doc-upload');
    expect(input).not.toBeNull();
    fireEvent.change(input!, {
      target: { files: [new File(['content'], 'upload.pdf', { type: 'application/pdf' })] },
    });

    expect(await screen.findByTestId('ai-document-upload-not-connected')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'ai.document_analysis.button.start_analysis' })
    ).toBeDisabled();
  });

  it('文档问答失败时提示错误，不回退示例答案', async () => {
    mocks.documentQA.mockRejectedValueOnce(new Error('qa failed'));
    renderWithProviders(<AiDocumentAnalysisPage />);

    fireEvent.click(await screen.findByText('真实手册.pdf'));
    fireEvent.click(
      screen.getByRole('button', { name: 'ai.document_analysis.button.start_analysis' })
    );
    expect(await screen.findByText('真实摘要内容')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'ai.document_analysis.tab.qa' }));
    const questionInput = await screen.findByPlaceholderText(
      'ai.document_analysis.placeholder.qa_input'
    );
    fireEvent.change(questionInput, { target: { value: '年假有多少天？' } });
    fireEvent.click(screen.getByRole('button', { name: 'ai.document_analysis.button.ask' }));

    await waitFor(() => {
      expect(mocks.documentQA).toHaveBeenCalledWith({
        question: '年假有多少天？',
        document_ids: ['doc-1'],
        top_k: 5,
      });
    });
    await waitFor(() => {
      expect(mocks.addNotification).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      );
    });
    expect(screen.queryByText('ai.document_analysis.mock.qa_answer')).not.toBeInTheDocument();
  });
});
