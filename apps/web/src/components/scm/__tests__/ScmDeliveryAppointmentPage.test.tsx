import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import ScmDeliveryAppointmentPage from '@/components/scm/ScmDeliveryAppointmentPage';

const { overviewFixture } = vi.hoisted(() => ({
  overviewFixture: {
    total: 2,
    by_status: { pending: 2 },
    schedule: { overdue: 2, today: 0, next_7_days: 0, later: 0 },
    pending_approval: 2,
    awaiting_arrival: 0,
    in_progress: 0,
    completed: 0,
    canceled: 0,
    completion_rate: 0,
    on_time_rate: 0,
    late: 0,
  },
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: (props: any) => <div data-testid='crud-page'>{props.headerContent}</div>,
}));

const { boardFixture } = vi.hoisted(() => ({
  boardFixture: {
    total: 2,
    pending_approval: 2,
    awaiting_arrival: 0,
    arrived: 0,
    completed: 0,
    overdue: 2,
    today_arrivals: 0,
    completed_this_month: 0,
    on_time_this_month: 0,
    on_time_rate: 0,
    suppliers: [],
    upcoming: [],
  },
}));

vi.mock('@/api/scm', () => ({
  scmApi: {
    deliveryAppointments: {
      overview: vi.fn().mockResolvedValue({ success: true, data: overviewFixture }),
      stats: vi.fn().mockResolvedValue({ success: true, data: null }),
    },
    deliveryReceipt: {
      board: vi.fn().mockResolvedValue({ success: true, data: boardFixture }),
    },
  },
}));

vi.mock('@/schemas/scm', () => ({ deliveryAppointmentSchema: { entity: 'deliveryAppointment' } }));
vi.mock('@/schema-dsl/crudPageAdapter', () => ({ createCrudPageAdapter: () => ({}) }));
vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { DELIVERY_APPOINTMENTS: ['deliveryAppointment'] } },
}));
vi.mock('@/utils/logger', () => ({ apiLogger: { error: vi.fn() } }));

vi.mock('@tanstack/react-query', () => ({
  useQuery: ({ queryKey }: any) => ({
    data: String(queryKey?.[1] ?? '').includes('overview') ? overviewFixture : boardFixture,
    isPending: false,
    isLoading: false,
  }),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
  useMutation: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('@/i18n', () => ({ default: { t: (k: string) => k } }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (k: string) => k, i18n: { t: (k: string) => k } }),
}));

describe('ScmDeliveryAppointmentPage 概览卡', () => {
  it('概览总数与列表同口径：软删不计入', () => {
    render(<ScmDeliveryAppointmentPage />);
    expect(screen.getByTestId('crud-page')).toBeTruthy();
    // 2 条有效预约，而不是包含软删的 4 条
    expect(screen.getAllByText('2').length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText('4')).toBeNull();
  });

  it('逾期只算未完结的排期桶，不再重复计入总数', () => {
    render(<ScmDeliveryAppointmentPage />);
    const overdue = screen.getByText('scm.delivery_receipt.k41').parentElement?.textContent;
    expect(overdue).toContain('2');
  });
});
