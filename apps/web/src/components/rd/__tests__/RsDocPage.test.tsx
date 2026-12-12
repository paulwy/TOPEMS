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
      // 首行由 total_projects=2 派生：名称前缀取类型文案「设计文档」，
      // 类型列本身存码值 project（列表列不翻译码值）。
      expect(screen.getByTestId('cell-doc_name-0')).toHaveTextContent('设计文档');
      expect(screen.getByTestId('cell-doc_type-0')).toHaveTextContent('project');
    });
  });
});
