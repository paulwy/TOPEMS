import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsDocPage from '../RsDocPage';

vi.mock('@/api/rd', () => ({
  rdApi: {
    getStatistics: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        total_projects: 2,
        total_experiments: 1,
        total_formulas: 1,
        total_tasks: 1,
      },
    }),
  },
}));

describe('RsDocPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders h1 文档', async () => {
    renderWithProviders(<RsDocPage />);
    expect(await screen.findByRole('heading', { name: '文档' })).toBeInTheDocument();
  });

  it('renders doc rows derived from statistics', async () => {
    renderWithProviders(<RsDocPage />);
    await waitFor(() => {
      // 首行 doc_type 来自 total_projects=2 → 选项 project（标签 key rd.rs_doc_page.k0，
      // 测试环境 i18n 为桩，t() 原样回吐 key，因此接受「key 或译文」两种形态）
      // CrudPage 的列表单元格不把 select 的 value 映射成 label（映射只发生在筛选下拉），
      // 所以这里拿到的是枚举码 project；标签展示是独立的前端缺口，另行处理。
      expect(screen.getByTestId('cell-doc_type-0')).toHaveTextContent('project');
    });
  });
});
