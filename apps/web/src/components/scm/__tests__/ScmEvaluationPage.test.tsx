import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';
import { render } from '@testing-library/react';

import ScmEvaluationPage from '@/components/scm/ScmEvaluationPage';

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
  evaluationSchema: { name: 'evaluation' },
}));

vi.mock('@/api/scm', () => ({
  scmApi: { evaluations: {} },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

describe('ScmEvaluationPage', () => {
  it('渲染 CrudPage 并传入正确的 schema', () => {
    render(
      <MemoryRouter>
        <ScmEvaluationPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe('evaluation');
  });

  it('渲染 2 个面包屑', () => {
    render(
      <MemoryRouter>
        <ScmEvaluationPage />
      </MemoryRouter>
    );
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('2');
  });
});
