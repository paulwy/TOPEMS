import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen } from '@testing-library/react';
import { renderWithProviders } from '@/__tests__/test-utils';

import FormPageTemplate from '@/components/templates/FormPageTemplate';

vi.unmock('@/components/templates/FormPageTemplate');

const { translations } = vi.hoisted(() => ({
  translations: {
    'components.form_page_template.progress': '填写进度',
    'components.form_page_template.draft_button': '草稿（{{count}}）',
    'components.form_page_template.draft_count': '有 {{count}} 个草稿可恢复',
  } as Record<string, string>,
}));

vi.mock('@/i18n', () => ({
  default: {
    language: 'zh-CN',
    changeLanguage: vi.fn(),
    t: (key: string, options?: Record<string, unknown>) => {
      const template = translations[key] ?? key;
      return options
        ? template.replace(/\{\{(\w+)\}\}/g, (_, name) => String(options[name] ?? ''))
        : template;
    },
  },
}));

describe('FormPageTemplate progress and draft labels', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it('uses a dedicated progress label instead of the draft-loaded message', () => {
    renderWithProviders(
      <FormPageTemplate
        title='资产调拨'
        sections={[]}
        showProgress
        onSubmit={vi.fn()}
      />
    );

    expect(screen.getByText('填写进度')).toBeInTheDocument();
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
    expect(screen.queryByText(/已加载草稿/)).not.toBeInTheDocument();
  });

  it('renders the draft count in the draft button', () => {
    window.localStorage.setItem(
      'form:draft:qa-0023-draft',
      JSON.stringify([{ data: { asset_id: 'AST-001' }, timestamp: 1765600000000 }])
    );

    renderWithProviders(
      <FormPageTemplate
        title='资产调拨'
        sections={[]}
        draftConfig={{ enabled: true, storageKey: 'qa-0023-draft' }}
        onSubmit={vi.fn()}
      />
    );

    expect(screen.getByText('草稿（1）')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '有 1 个草稿可恢复' })).toBeInTheDocument();
  });
});
