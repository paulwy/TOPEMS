import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import KnowledgeBasePage from '../KnowledgeBasePage';
import { docApi } from '@/api/doc';
import type { TreePageTemplateProps } from '@/components/templates';

// 页面已接 unified-core 真实文档/目录接口；mock docApi.list / listFolders / delete。
vi.mock('@/api/doc', () => ({
  docApi: {
    list: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: [
        {
          id: 'D1',
          title: '产品快速入门指南',
          folder_id: 'F1',
          status: 'published',
          content_type: 'markdown',
          created_by: 'admin',
          updated_at: '2026-10-01T08:00:00Z',
        },
        {
          id: 'D2',
          title: '未挂目录草稿',
          folder_id: null,
          status: 'draft',
          content_type: 'markdown',
          created_by: 'admin',
          updated_at: '2026-10-02T08:00:00Z',
        },
      ],
    }),
    listFolders: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: [
        { id: 'F1', name: '产品手册', parentId: null, description: '产品功能介绍' },
        { id: 'F2', name: '技术文档', parentId: null },
      ],
    }),
    delete: vi.fn().mockResolvedValue({ success: true }),
  },
}));

// §4C 覆盖 barrel mock：全局 TreePageTemplate 是 children-only stub（吞掉 detailPanel），
// 这里覆盖为渲染 detailPanel 内容，并把顶层节点名暴露到 testid 便于断言。
vi.mock('@/components/templates', () => ({
  TreePageTemplate: ({ detailPanel, data }: TreePageTemplateProps) => (
    <div>
      <div data-testid='tree-data'>{JSON.stringify((data ?? []).map((n) => n.name))}</div>
      {detailPanel ? detailPanel(null) : null}
    </div>
  ),
}));

describe('KnowledgeBasePage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders empty-state hint when no category selected', () => {
    renderWithProviders(<KnowledgeBasePage />);

    // detailPanel(null) 渲染空态 i18n.t('pages.knowledge_base_page.k37')
    expect(screen.getByText('选择一个分类查看知识库文档')).toBeInTheDocument();
  });

  it('loads real folders and documents through docApi', async () => {
    renderWithProviders(<KnowledgeBasePage />);

    await waitFor(() => {
      expect(vi.mocked(docApi.listFolders)).toHaveBeenCalled();
      expect(vi.mocked(docApi.list)).toHaveBeenCalled();
    });

    // 顶层目录来自真实 listFolders 返回
    await waitFor(() => {
      expect(screen.getByTestId('tree-data')).toHaveTextContent('产品手册');
      expect(screen.getByTestId('tree-data')).toHaveTextContent('技术文档');
    });
  });
});
