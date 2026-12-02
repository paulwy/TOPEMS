import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

import ScmSupplierPage from '@/components/scm/ScmSupplierPage';

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ schema, breadcrumbs }: any) => (
    <div data-testid='crud-page'>
      <div data-testid='schema-name'>{schema?.name}</div>
      <div data-testid='breadcrumbs'>{breadcrumbs?.length}</div>
    </div>
  ),
}));

vi.mock('@/schema-dsl/crudPageAdapter', () => ({
  createCrudPageAdapter: vi.fn(() => ({})),
}));

vi.mock('@/schemas/scm', () => ({
  supplierSchema: { name: 'supplier' },
}));

vi.mock('@/api/scm', () => ({
  scmApi: { suppliers: {} },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

// T99 起页面用 useNavigate 做画像动作直达，测试需要 Router 上下文
const renderPage = () =>
  render(
    <MemoryRouter>
      <ScmSupplierPage />
    </MemoryRouter>
  );

describe('ScmSupplierPage', () => {
  it('渲染 CrudPage 并传入正确的 schema', () => {
    renderPage();
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe('supplier');
  });

  it('渲染 2 个面包屑', () => {
    renderPage();
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('2');
  });
});
