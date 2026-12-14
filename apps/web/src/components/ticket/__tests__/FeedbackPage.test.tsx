import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import FeedbackPage from '../FeedbackPage';

const { feedbackApiMock, openConfirmMock } = vi.hoisted(() => ({
  openConfirmMock: vi.fn(),
  feedbackApiMock: {
    list: vi.fn(),
    create: vi.fn(),
    respond: vi.fn(),
    remove: vi.fn(),
  },
}));

vi.mock('@/api/ticket/feedback', () => ({ feedbackApi: feedbackApiMock }));

vi.mock('@/hooks', () => ({
  useConfirmDialog: () => ({
    confirmOpen: false,
    confirmConfig: null,
    openConfirm: openConfirmMock,
    closeConfirm: vi.fn(),
  }),
}));

vi.mock('@/store', () => {
  const addNotification = vi.fn();
  return {
    useNotificationStore: (selector?: any) =>
      selector ? selector({ addNotification }) : { addNotification },
  };
});

vi.mock('react-i18next', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/ticket.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    useTranslation: () => ({ t: (k: string) => i18nMap[k] ?? k, i18n: { language: 'zh' } }),
    initReactI18next: { type: '3rdParty', init: () => {} },
  };
});

vi.mock('@/i18n', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/ticket.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    default: { t: (k: string) => i18nMap[k] ?? k, language: 'zh' },
  };
});

vi.mock('@tanstack/react-query', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@tanstack/react-query')>();
  return {
    ...actual,
    useQuery: ({ queryFn, enabled }: any) => {
      const [state, setState] = require('react').useState({ data: undefined, isLoading: true });
      require('react').useEffect(() => {
        if (enabled === false) return;
        let active = true;
        Promise.resolve(queryFn())
          .then((data: any) => active && setState({ data, isLoading: false }))
          .catch(() => active && setState({ data: undefined, isLoading: false }));
        return () => {
          active = false;
        };
      }, [enabled, queryFn]);
      return { ...state, isError: false, error: null, refetch: vi.fn() };
    },
    useMutation: (opts: any) => ({
      mutate: vi.fn((arg: any) => {
        Promise.resolve(opts.mutationFn(arg))
          .then((data: any) => opts.onSuccess?.(data, arg))
          .catch((err: any) => opts.onError?.(err));
      }),
      isPending: false,
    }),
    useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  };
});

const items = [
  {
    id: 'f-1',
    user_id: 'u-1',
    type: 'bug',
    title: '导出按钮点了没反应',
    description: '在库存页点导出没反应',
    screenshots: [],
    satisfaction: 2,
    status: 'open',
    response: '',
    created_at: '2026-12-01T10:00:00Z',
    updated_at: '2026-12-01T10:00:00Z',
  },
];

beforeEach(() => {
  feedbackApiMock.list.mockReset().mockResolvedValue({
    success: true,
    data: { items, total: items.length, page: 1, page_size: 50 },
  });
  feedbackApiMock.create.mockReset().mockResolvedValue({ success: true, data: items[0] });
  feedbackApiMock.respond.mockReset().mockResolvedValue({ success: true, data: true });
  feedbackApiMock.remove.mockReset().mockResolvedValue({ success: true, data: true });
});

describe('FeedbackPage', () => {
  it('renders feedback list from GET /feedbacks', async () => {
    render(<FeedbackPage />);

    expect(await screen.findByText('导出按钮点了没反应')).toBeInTheDocument();
    expect(feedbackApiMock.list).toHaveBeenCalled();
  });

  it('opens create dialog and submits trimmed payload', async () => {
    render(<FeedbackPage />);

    fireEvent.click(await screen.findByText('提交反馈'));

    await waitFor(() => {
      expect(screen.getByLabelText('标题')).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText('标题'), { target: { value: '  新反馈  ' } });
    fireEvent.change(screen.getByLabelText('描述'), { target: { value: '描述内容' } });
    fireEvent.click(screen.getAllByText('提交').pop()!);

    await waitFor(() => {
      expect(feedbackApiMock.create).toHaveBeenCalledWith(
        expect.objectContaining({ title: '新反馈', description: '描述内容', type: 'bug' })
      );
    });
  });

  it('opens reply dialog for an unresolved feedback', async () => {
    render(<FeedbackPage />);

    fireEvent.click(await screen.findByLabelText('回复'));

    await waitFor(() => {
      expect(screen.getByText('回复反馈')).toBeInTheDocument();
    });
    expect(screen.getByLabelText('回复内容')).toBeInTheDocument();
  });

  it('asks for confirmation before cancelling a feedback', async () => {
    openConfirmMock.mockClear();
    render(<FeedbackPage />);

    fireEvent.click(await screen.findByText('删除'));

    await waitFor(() => {
      expect(openConfirmMock).toHaveBeenCalledWith(
        expect.objectContaining({ title: '取消该反馈', danger: true })
      );
    });
    expect(feedbackApiMock.remove).not.toHaveBeenCalled();
  });
});
