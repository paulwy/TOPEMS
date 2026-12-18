import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import AiKnowledgeBasePage from '../AiKnowledgeBasePage';

const mocks = vi.hoisted(() => ({
  addNotification: vi.fn(),
  listDocuments: vi.fn(),
  listKnowledgeBases: vi.fn(),
  createKnowledgeBase: vi.fn(),
  uploadDocument: vi.fn(),
  deleteDocument: vi.fn(),
  askQuestion: vi.fn(),
}));

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (
    selector?: (state: { addNotification: typeof mocks.addNotification }) => unknown
  ) =>
    selector
      ? selector({ addNotification: mocks.addNotification })
      : { addNotification: mocks.addNotification },
}));

vi.mock('@/api/ai/knowledge', () => ({
  knowledgeApi: {
    listDocuments: mocks.listDocuments,
    listKnowledgeBases: mocks.listKnowledgeBases,
    createKnowledgeBase: mocks.createKnowledgeBase,
    uploadDocument: mocks.uploadDocument,
    deleteDocument: mocks.deleteDocument,
    askQuestion: mocks.askQuestion,
  },
}));

vi.mock('@/components/templates', () => ({
  AiToolPageTemplate: ({
    leftPanel,
    rightPanel,
  }: {
    leftPanel?: React.ReactNode;
    rightPanel?: React.ReactNode;
  }) => (
    <div>
      <div data-testid='left-panel'>{leftPanel}</div>
      <div data-testid='right-panel'>{rightPanel}</div>
    </div>
  ),
}));

const documents = [
  {
    id: 'k1',
    title: '真实 ERP 操作手册',
    doc_type: 'manual',
    file_size: 2048,
    updated_at: '2026-12-01T00:00:00.000Z',
  },
  {
    id: 'k2',
    title: '真实财务指南',
    doc_type: 'guide',
    file_size: 1024,
    updated_at: '2026-12-02T00:00:00.000Z',
  },
];

describe('AiKnowledgeBasePage（真实文档列表与问答失败态）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listDocuments.mockResolvedValue({ success: true, data: documents });
    mocks.listKnowledgeBases.mockResolvedValue({ success: true, data: [] });
    mocks.createKnowledgeBase.mockResolvedValue({ success: true, data: { id: 'kb-1' } });
    mocks.uploadDocument.mockResolvedValue({ success: true, data: {} });
    mocks.deleteDocument.mockResolvedValue({ success: true, data: null });
    mocks.askQuestion.mockResolvedValue({
      success: true,
      data: { answer: '真实答案', sources: [], confidence: 0.9 },
    });
  });

  it('渲染真实文档，不再回退 2024 年样例', async () => {
    renderWithProviders(<AiKnowledgeBasePage />);

    await waitFor(() => {
      expect(screen.getByText('真实 ERP 操作手册')).toBeInTheDocument();
    });
    expect(screen.getByText('真实财务指南')).toBeInTheDocument();
    expect(screen.queryByText('pages.ai_knowledge_base_page.erp_0')).not.toBeInTheDocument();
    expect(screen.queryByText('pages.ai_knowledge_base_page.hrm_1')).not.toBeInTheDocument();
  });

  it('空列表显示空态', async () => {
    mocks.listDocuments.mockResolvedValueOnce({ success: true, data: [] });
    renderWithProviders(<AiKnowledgeBasePage />);

    await waitFor(() => {
      expect(screen.getByTestId('ai-knowledge-documents-empty')).toBeInTheDocument();
    });
  });

  it('列表失败显示错误态并支持重试', async () => {
    mocks.listDocuments.mockRejectedValueOnce(new Error('network error'));
    renderWithProviders(<AiKnowledgeBasePage />);

    await waitFor(() => {
      expect(screen.getByTestId('ai-knowledge-documents-error')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId('ai-knowledge-documents-retry'));

    await waitFor(() => {
      expect(screen.getByText('真实 ERP 操作手册')).toBeInTheDocument();
    });
    expect(mocks.listDocuments).toHaveBeenCalledTimes(2);
  });

  it('搜索和类型筛选只作用于真实文档', async () => {
    renderWithProviders(<AiKnowledgeBasePage />);

    await screen.findByText('真实 ERP 操作手册');
    const searchInput = screen.getByPlaceholderText('ai.knowledge_base.label.search_document');
    fireEvent.change(searchInput, { target: { value: '财务' } });

    expect(screen.queryByText('真实 ERP 操作手册')).not.toBeInTheDocument();
    expect(screen.getByText('真实财务指南')).toBeInTheDocument();

    fireEvent.change(searchInput, { target: { value: '' } });
    fireEvent.click(screen.getByRole('button', { name: 'ai.knowledge_base.type.manual' }));

    expect(screen.getByText('真实 ERP 操作手册')).toBeInTheDocument();
    expect(screen.queryByText('真实财务指南')).not.toBeInTheDocument();
  });

  it('问答失败时提示错误，不展示样例答案', async () => {
    mocks.askQuestion.mockRejectedValueOnce(new Error('ask failed'));
    renderWithProviders(<AiKnowledgeBasePage />);

    await screen.findByText('真实 ERP 操作手册');
    const questionInput = screen.getByPlaceholderText('ai.knowledge_base.label.input_question');
    fireEvent.change(questionInput, { target: { value: '如何创建凭证？' } });
    fireEvent.click(screen.getByRole('button', { name: 'ai.knowledge_base.button.ask' }));

    await waitFor(() => {
      expect(mocks.askQuestion).toHaveBeenCalledWith({ question: '如何创建凭证？', top_k: 5 });
    });
    await waitFor(() => {
      expect(mocks.addNotification).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      );
    });
    expect(screen.queryByText('pages.ai_knowledge_base_page.k3')).not.toBeInTheDocument();
  });
});
