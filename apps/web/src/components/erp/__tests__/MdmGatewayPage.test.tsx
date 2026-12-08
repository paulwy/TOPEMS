import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import MdmGatewayPage from '../MdmGatewayPage';

const { mdmGatewayApiMock } = vi.hoisted(() => ({
  mdmGatewayApiMock: {
    stats: vi.fn(),
    route: vi.fn(),
    batch: vi.fn(),
    aggregate: vi.fn(),
  },
}));

vi.mock('@/api/erp/mdmGateway', () => ({ mdmGatewayApi: mdmGatewayApiMock }));

vi.mock('@/store', () => {
  const addNotification = vi.fn();
  return {
    useNotificationStore: (selector?: any) =>
      selector ? selector({ addNotification }) : { addNotification },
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

vi.mock('@/i18n', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/erp.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    default: { t: (k: string) => i18nMap[k] ?? k, language: 'zh' },
  };
});

vi.mock('react-i18next', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/erp.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    useTranslation: () => ({ t: (k: string) => i18nMap[k] ?? k, i18n: { language: 'zh' } }),
    initReactI18next: { type: '3rdParty', init: () => {} },
  };
});

const stats = {
  total_requests: 12,
  error_count: 1,
  error_rate: 0.08,
  avg_latency_ms: 21.5,
  routes_count: 2,
  routes: [
    {
      path: '/api/erp/master-data/entities',
      target_service: 'erp',
      methods: ['GET', 'POST'],
      transformations: ['field_mapping'],
      rate_limit: 1000,
    },
  ],
};

beforeEach(() => {
  mdmGatewayApiMock.stats.mockReset().mockResolvedValue({ success: true, data: stats });
  mdmGatewayApiMock.route.mockReset().mockResolvedValue({
    success: true,
    data: { status: 200, body: { routed_to: 'erp' }, headers: {}, latency_ms: 15 },
  });
  mdmGatewayApiMock.batch.mockReset().mockResolvedValue({
    success: true,
    data: [{ status: 200, body: { batch_index: 0 }, headers: {}, latency_ms: 10 }],
  });
});

describe('MdmGatewayPage', () => {
  it('shows gateway stats and route table from GET stats', async () => {
    render(<MdmGatewayPage />);

    expect(await screen.findByText(/累计请求: 12/)).toBeInTheDocument();
    expect(screen.getByText('/api/erp/master-data/entities')).toBeInTheDocument();
    expect(mdmGatewayApiMock.stats).toHaveBeenCalled();
  });

  it('posts a route request and renders the response body', async () => {
    render(<MdmGatewayPage />);

    fireEvent.click(screen.getByText('发送路由'));

    await waitFor(() => {
      expect(mdmGatewayApiMock.route).toHaveBeenCalledWith(
        expect.objectContaining({ path: '/api/erp/master-data/entities', method: 'GET' })
      );
    });

    await waitFor(() => {
      expect(screen.getByText(/routed_to/)).toBeInTheDocument();
    });
  });

  it('posts batch requests from the path list', async () => {
    render(<MdmGatewayPage />);

    fireEvent.click(screen.getByText('批量发送'));

    await waitFor(() => {
      expect(mdmGatewayApiMock.batch).toHaveBeenCalledWith([
        expect.objectContaining({ path: '/api/erp/master-data/entities' }),
        expect.objectContaining({ path: '/api/erp/master-data/sync' }),
      ]);
    });
  });
});
