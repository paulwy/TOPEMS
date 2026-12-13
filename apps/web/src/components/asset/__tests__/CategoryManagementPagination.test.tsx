import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';

import { CategoryManagementPage } from '../CategoryManagementPage';
import { assetCategoryApi } from '@/api/asset/assetCategory';

vi.mock('@/api/asset/assetCategory', () => ({
  assetCategoryApi: {
    listAll: vi.fn(),
  },
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: () => <div data-testid='crud-page' />,
}));

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

const categories = [
  {
    id: 'root-1',
    code: '01',
    name: '房屋及构筑物',
    status: 'active',
    created_at: '2026-12-13T00:00:00Z',
    updated_at: '2026-12-13T00:00:00Z',
  },
  {
    id: 'root-2',
    code: '02',
    name: '通用设备',
    status: 'active',
    created_at: '2026-12-13T00:00:00Z',
    updated_at: '2026-12-13T00:00:00Z',
  },
  {
    id: 'child-1',
    code: '0101',
    name: '生产用房',
    parentId: 'root-1',
    status: 'active',
    created_at: '2026-12-13T00:00:00Z',
    updated_at: '2026-12-13T00:00:00Z',
  },
];

const renderPage = () => {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
    },
  });

  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter>
        <CategoryManagementPage />
      </MemoryRouter>
    </QueryClientProvider>
  );
};

describe('资产分类树分页', () => {
  it('使用全量分类接口并显示完整数量', async () => {
    vi.mocked(assetCategoryApi.listAll).mockResolvedValue(categories);

    renderPage();

    await waitFor(() => {
      expect(assetCategoryApi.listAll).toHaveBeenCalledTimes(1);
    });

    expect(await screen.findByText('3')).toBeInTheDocument();
    expect(screen.getByText('房屋及构筑物')).toBeInTheDocument();
    expect(screen.getByText('通用设备')).toBeInTheDocument();
  });
});
