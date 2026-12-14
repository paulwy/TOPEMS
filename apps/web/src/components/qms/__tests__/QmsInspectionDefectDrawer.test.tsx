import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, fireEvent, screen } from '@testing-library/react';

import QmsInspectionRedesignPage from '@/components/qms/QmsInspectionRedesignPage';

vi.mock('@/api/qms/inspection', () => ({
  inspectionApi: {
    listChecks: vi.fn().mockResolvedValue({ data: { items: [], total: 0 } }),
    listDefectRecords: vi.fn().mockResolvedValue({
      data: {
        items: [
          {
            id: 'd1',
            inspection_id: 'insp-1',
            item_name: '外径尺寸',
            standard_value: '10±0.1',
            measured_value: '10.5',
            is_qualified: false,
            remark: '超差',
            created_at: '2026-12-08T10:00:00Z',
          },
        ],
        total: 1,
        page: 1,
        page_size: 10,
      },
    }),
    createCheck: vi.fn(),
    updateCheck: vi.fn(),
    deleteCheck: vi.fn(),
    reportDefect: vi.fn(),
  },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn((opts: { queryKey?: unknown[] }) => {
    const key = Array.isArray(opts?.queryKey) ? opts.queryKey.join('/') : '';
    if (key.includes('defect-records')) {
      return {
        data: {
          items: [
            {
              id: 'd1',
              inspection_id: 'insp-1',
              item_name: '外径尺寸',
              standard_value: '10±0.1',
              measured_value: '10.5',
              is_qualified: false,
              remark: '超差',
              created_at: '2026-12-08T10:00:00Z',
            },
          ],
          total: 1,
        },
        isLoading: false,
        refetch: vi.fn(),
      };
    }
    return { data: { inspections: [], total: 0 }, isLoading: false, error: null, refetch: vi.fn() };
  }),
  useMutation: vi.fn(() => ({ mutate: vi.fn(), mutateAsync: vi.fn(), isPending: false })),
  useQueryClient: vi.fn(() => ({ invalidateQueries: vi.fn() })),
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => vi.fn(),
  useLocation: () => ({ pathname: '/qms/inspection', search: '', hash: '' }),
  Link: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
  Navigate: () => null,
  Outlet: () => null,
  useSearchParams: () => [new URLSearchParams(), vi.fn()],
  useParams: () => ({}),
}));
vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

describe('QmsInspectionRedesignPage 缺陷记录抽屉', () => {
  it('点击「缺陷记录」后展示未合格项列表', () => {
    render(<QmsInspectionRedesignPage />);

    fireEvent.click(screen.getByText('qms.inspection_redesign.defect_records_entry'));

    expect(screen.getByText('外径尺寸')).toBeTruthy();
    expect(screen.getByText(/10±0.1/)).toBeTruthy();
    expect(screen.getByText('超差')).toBeTruthy();
  });
});
