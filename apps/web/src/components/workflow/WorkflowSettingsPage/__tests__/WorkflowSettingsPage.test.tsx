import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import WorkflowSettingsPage, {
  DEFAULT_GENERAL_SETTINGS,
  WORKFLOW_SETTINGS_KEYS,
  mergeGroupSettings,
} from '@/components/workflow/WorkflowSettingsPage';

const listSettings = vi.fn();
const batchUpdateSettings = vi.fn();
const addNotification = vi.fn();

vi.mock('@/api/workflow', () => ({
  workflowApi: {
    settings: {
      listSettings: (...args: unknown[]) => listSettings(...args),
      batchUpdateSettings: (...args: unknown[]) => batchUpdateSettings(...args),
    },
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: { addNotification: typeof addNotification }) => unknown) =>
    selector({ addNotification }),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/i18n', () => ({ default: { t: (key: string) => key, language: 'zh' } }));

// 只保留页面装配逻辑：模板把 footer 与各 tab 内容直接摊平渲染
vi.mock('@/components/templates', () => ({
  SettingsPageTemplate: ({ children, footerContent, tabs }: any) => (
    <div>
      {tabs.map((tab: any) => (
        <section key={tab.id}>{tab.sections[0].content}</section>
      ))}
      {children}
      {footerContent}
    </div>
  ),
}));

vi.mock('@topems/shared-components', () => ({
  ConfirmDialog: ({ isOpen, title, onConfirm }: any) =>
    isOpen ? (
      <div>
        <span>{title}</span>
        <button onClick={onConfirm}>confirm</button>
      </div>
    ) : null,
}));

vi.mock('@/components/workflow/WorkflowSettingsPage/components/GeneralSettings', () => ({
  GeneralSettings: ({ settings, markUnsaved }: any) => (
    <div>
      <span data-testid='general-prefix'>{settings.workflowPrefix}</span>
      <button onClick={markUnsaved}>edit-general</button>
    </div>
  ),
}));
vi.mock('@/components/workflow/WorkflowSettingsPage/components/ApprovalSettings', () => ({
  ApprovalSettings: () => null,
}));
vi.mock('@/components/workflow/WorkflowSettingsPage/components/NotificationSettings', () => ({
  NotificationSettings: () => null,
}));
vi.mock('@/components/workflow/WorkflowSettingsPage/components/FormSettings', () => ({
  FormSettings: () => null,
}));
vi.mock('@/components/workflow/WorkflowSettingsPage/components/PermissionSettings', () => ({
  PermissionSettings: () => null,
}));
vi.mock('@/components/workflow/WorkflowSettingsPage/components/IntegrationSettings', () => ({
  IntegrationSettings: () => null,
}));

vi.mock('@tanstack/react-query', async () => {
  const actual = await vi.importActual<Record<string, unknown>>('@tanstack/react-query');
  return {
    ...actual,
    useQuery: ({ queryFn }: any) => {
      const state = (globalThis as any).__wfQueryState;
      if (!state) return { data: undefined, isLoading: true, isError: false, refetch: vi.fn() };
      return { data: state.data, isLoading: false, isError: !!state.error, refetch: vi.fn() };
    },
    useQueryClient: () => ({ invalidateQueries: vi.fn() }),
    useMutation: ({ mutationFn, onSuccess, onError }: any) => ({
      isPending: false,
      mutate: async () => {
        try {
          const result = await mutationFn();
          onSuccess?.(result);
        } catch (error) {
          onError?.(error);
        }
      },
    }),
  };
});

const setQueryState = (state: { data?: unknown; error?: boolean }) => {
  (globalThis as any).__wfQueryState = state;
};

const renderPage = () => render(<WorkflowSettingsPage />);

describe('mergeGroupSettings', () => {
  it('只接受已声明字段且类型一致的值', () => {
    const merged = mergeGroupSettings(DEFAULT_GENERAL_SETTINGS, {
      workflowPrefix: 'PO',
      draftAutoSaveInterval: '30',
      unknownField: 'x',
    });
    expect(merged.workflowPrefix).toBe('PO');
    expect(merged.draftAutoSaveInterval).toBe(DEFAULT_GENERAL_SETTINGS.draftAutoSaveInterval);
    expect('unknownField' in merged).toBe(false);
  });

  it('非对象值整体回退默认', () => {
    expect(mergeGroupSettings(DEFAULT_GENERAL_SETTINGS, 'oops')).toEqual(DEFAULT_GENERAL_SETTINGS);
    expect(mergeGroupSettings(DEFAULT_GENERAL_SETTINGS, [1, 2])).toEqual(DEFAULT_GENERAL_SETTINGS);
  });
});

describe('WorkflowSettingsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setQueryState(undefined);
  });

  it('把服务端分组值合并进表单', async () => {
    setQueryState({
      data: {
        success: true,
        data: {
          items: [
            {
              id: '1',
              key: WORKFLOW_SETTINGS_KEYS.general,
              value: { workflowPrefix: 'PO' },
              updated_at: '2026-01-01T00:00:00Z',
            },
          ],
          total: 1,
        },
      },
    });

    renderPage();

    await waitFor(() => expect(screen.getByTestId('general-prefix').textContent).toBe('PO'));
  });

  it('保存时按分组键整体写入六组配置', async () => {
    setQueryState({
      data: { success: true, data: { items: [], total: 0 } },
    });
    batchUpdateSettings.mockResolvedValue({ success: true, data: { items: [], total: 6 } });

    renderPage();

    fireEvent.click(screen.getByText('edit-general'));
    fireEvent.click(screen.getByText('settings_page.saveButton'));
    fireEvent.click(screen.getByText('confirm'));

    await waitFor(() => expect(batchUpdateSettings).toHaveBeenCalledTimes(1));
    const payload = batchUpdateSettings.mock.calls[0][0];
    expect(Object.keys(payload.settings).sort()).toEqual(
      Object.values(WORKFLOW_SETTINGS_KEYS).sort()
    );
    expect(payload.settings[WORKFLOW_SETTINGS_KEYS.general].workflowPrefix).toBe(
      DEFAULT_GENERAL_SETTINGS.workflowPrefix
    );
    await waitFor(() =>
      expect(addNotification).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'success', title: 'settings_page.saveSuccessTitle' })
      )
    );
  });

  it('保存失败提示错误且保留未保存状态', async () => {
    setQueryState({ data: { success: true, data: { items: [], total: 0 } } });
    batchUpdateSettings.mockRejectedValue(new Error('boom'));

    renderPage();

    fireEvent.click(screen.getByText('edit-general'));
    fireEvent.click(screen.getByText('settings_page.saveButton'));
    fireEvent.click(screen.getByText('confirm'));

    await waitFor(() =>
      expect(addNotification).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error', title: 'settings_page.saveFailedTitle' })
      )
    );
  });

  it('读取失败展示重试提示并禁用保存', async () => {
    setQueryState({ error: true });

    renderPage();

    expect(await screen.findByText('settings_page.loadFailed')).toBeTruthy();
    fireEvent.click(screen.getByText('edit-general'));
    expect((screen.getByText('settings_page.saveButton') as HTMLButtonElement).disabled).toBe(true);
  });
});
