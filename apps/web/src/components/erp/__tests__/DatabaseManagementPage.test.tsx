import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';

import DatabaseManagementPage from '@/components/erp/DatabaseManagementPage';

vi.mock('@/components/templates', () => {
  const ListPage = (props: any) => (
    <div data-testid='list-page'>
      <span data-testid='title'>{props.header?.title}</span>
      <span data-testid='breadcrumbs'>{props.header?.breadcrumbs?.length ?? 0}</span>
      <div data-testid='header-content'>{props.headerContent}</div>
      <div data-testid='empty'>{props.emptyMessage}</div>
      <div data-testid='actions'>
        {(props.actions ?? []).map((a: any) => (
          <button key={a.label}>{a.label}</button>
        ))}
      </div>
    </div>
  );
  return { ListPageTemplate: ListPage, StatsPageTemplate: () => <div /> };
});

vi.mock('@/api/erp/database', () => {
  const makeApi = (): any =>
    new Proxy(function () {}, {
      get: (_t, key) => (key === 'then' ? undefined : makeApi()),
      apply: () => Promise.resolve({ success: true, data: [], total: 0 }),
    });
  return { databaseApi: makeApi() };
});

vi.mock('@/lib/reactQuery', () => {
  const keyProxy: any = new Proxy(
    function () {
      return ['k'];
    },
    {
      get: (t, p) => {
        if (p === 'then') return undefined;
        if (p === Symbol.iterator)
          return function* () {
            yield 'k';
          };
        return keyProxy;
      },
      apply: () => ['k'],
    }
  );
  return { QUERY_KEYS: keyProxy };
});

vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn(() => ({ data: undefined, isLoading: false, refetch: vi.fn() })),
  useMutation: vi.fn(() => ({ mutate: vi.fn(), isPending: false })),
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => vi.fn(),
  useSearchParams: () => [new URLSearchParams(), vi.fn()],
}));

vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k, exists: () => true } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

describe('DatabaseManagementPage', () => {
  it('渲染 ListPageTemplate', () => {
    render(<DatabaseManagementPage />);
    expect(document.querySelector('[data-testid="list-page"]')).toBeTruthy();
  });

  it('备份 tab 只给外部执行说明，不提供「立即备份」等假操作', () => {
    render(<DatabaseManagementPage />);

    // 默认在「数据表」tab：备份说明不出现
    expect(screen.queryByText('pages.database_management_page.backup_external_title')).toBeNull();

    fireEvent.click(screen.getAllByText('pages.database_management_page.k30')[0]);

    // 备份 tab：说明存在，且没有任何平台内备份/恢复按钮
    expect(screen.getByText('pages.database_management_page.backup_external_title')).toBeTruthy();
    expect(screen.getByText('pages.database_management_page.backup_external_body')).toBeTruthy();
    expect(screen.getByText('pages.database_management_page.backup_external_empty')).toBeTruthy();
    expect(screen.queryByText('pages.database_management_page.k26')).toBeNull();
    expect(screen.queryByText('pages.database_management_page.k6')).toBeNull();
  });

  it('数据表 tab 保留刷新操作', () => {
    render(<DatabaseManagementPage />);
    expect(screen.getByText('pages.database_management_page.k25')).toBeTruthy();
  });
});
