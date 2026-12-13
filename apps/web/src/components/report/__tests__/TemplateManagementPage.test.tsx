import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import TemplateManagementPage from '../TemplateManagementPage';

vi.mock('@/api/template', () => ({
  templateApi: {
    list: vi.fn(async () => ({
      success: true,
      data: { items: [] },
    })),
    listCategories: vi.fn(async () => ({
      success: true,
      data: [],
    })),
    create: vi.fn(),
    update: vi.fn(),
    delete: vi.fn(),
    duplicate: vi.fn(),
    toggleStatus: vi.fn(),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: vi.fn((selector: (state: unknown) => unknown) =>
    selector({ addNotification: vi.fn() })
  ),
}));

vi.mock('@/hooks', () => ({
  useCrudMutations: vi.fn(() => {
    const mutation = {
      mutateAsync: vi.fn(),
      isPending: false,
    };

    return {
      createMutation: mutation,
      updateMutation: mutation,
      deleteMutation: mutation,
    };
  }),
}));

vi.mock('@/components/templates', () => ({
  ListPageTemplate: ({
    title,
    subtitle,
    actions,
    headerContent,
  }: {
    title: string;
    subtitle?: string;
    actions?: Array<{ label: string; onClick: () => void }>;
    headerContent?: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle ? <p>{subtitle}</p> : null}
      {headerContent}
      {actions?.map((action) => (
        <button
          key={action.label}
          type='button'
          onClick={action.onClick}
        >
          {action.label}
        </button>
      ))}
    </div>
  ),
}));

describe('TemplateManagementPage i18n labels', () => {
  it('uses dedicated search and refresh labels instead of mutation error keys', async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <TemplateManagementPage />
      </QueryClientProvider>
    );

    expect(await screen.findByPlaceholderText('搜索模板名称或编码')).toBeTruthy();
    expect(screen.getByRole('button', { name: '刷新' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '网格视图' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '列表视图' })).toBeTruthy();

    expect(screen.queryByText('创建失败')).toBeNull();
    expect(screen.queryByText('更新失败')).toBeNull();
  });

  it('uses semantic labels in the create template dialog', async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <TemplateManagementPage />
      </QueryClientProvider>
    );

    const createButton = await screen.findByRole('button', { name: '新增模板' });
    fireEvent.click(createButton);

    const dialog = await screen.findByRole('dialog');

    await waitFor(() => {
      const text = dialog.textContent || '';
      expect(text).toContain('模板名称');
      expect(text).toContain('模板编码');
      expect(text).toContain('分类');
      expect(text).toContain('所属模块');
      expect(text).toContain('模板内容');
      expect(text).toMatch(/使用[\s\S]*variable_name[\s\S]*作为变量占位符/);
    });

    expect(within(dialog).queryByText('复制失败')).toBeNull();
    expect(within(dialog).queryByText('状态更新成功')).toBeNull();
  });
});
