import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import InboundReceiptDialog from '@/components/scm/InboundReceiptDialog';

const { summaryFixture, pendingFixture, receiveMock, refetchMock, addNotificationMock } =
  vi.hoisted(() => ({
    summaryFixture: {
      pending_count: 2,
      pending_quantity: 24,
      pending_amount: 20640,
      received_count: 1,
      received_quantity: 12,
      received_amount: 12000,
      today_received_count: 1,
      oldest_pending_days: 2,
    },
    pendingFixture: [
      {
        id: 'po-2b2',
        order_number: 'INB-PO-INB-T57-002',
        order_type: 'purchase',
        status: 'pending',
        supplier_name: 'AUTOname471960',
        purchase_order_number: 'PO-INB-T57-002',
        quantity: 8640,
        amount: 8640,
        created_at: '2026-11-30 14:00',
        received_at: null,
      },
    ],
    receiveMock: vi.fn(),
    refetchMock: vi.fn().mockResolvedValue({}),
    addNotificationMock: vi.fn(),
  }));

vi.mock('@/api/scm', () => ({
  scmApi: {
    inboundReceipts: {
      summary: vi.fn().mockResolvedValue({ success: true, data: summaryFixture }),
      list: vi.fn().mockResolvedValue({
        success: true,
        data: { items: pendingFixture, total: pendingFixture.length, page: 1, page_size: 100 },
      }),
      receive: receiveMock,
    },
  },
}));

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: () => ({ addNotification: addNotificationMock }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { PURCHASE_ORDERS: ['scm', 'purchase-orders'] } },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: ({ queryKey }: any) => {
    const isSummary = String(queryKey?.[2] ?? '') === 'receipt-summary';
    return {
      data: isSummary ? summaryFixture : pendingFixture,
      isLoading: false,
      isFetching: false,
      refetch: refetchMock,
    };
  },
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
    // k9 带插值参数，mock 里显式回填，便于断言
  },
}));

beforeEach(() => {
  receiveMock.mockReset();
  addNotificationMock.mockReset();
  refetchMock.mockClear();
});

describe('InboundReceiptDialog', () => {
  it('渲染待收货概况与入库单行', () => {
    render(
      <InboundReceiptDialog
        open
        onClose={vi.fn()}
      />
    );
    expect(screen.getByText('INB-PO-INB-T57-002')).toBeTruthy();
    expect(screen.getAllByText(/PO-INB-T57-002/).length).toBeGreaterThan(0);
    expect(screen.getByText('AUTOname471960')).toBeTruthy();
    expect(screen.getByText('scm.inbound_receipt.k18')).toBeTruthy();
  });

  it('确认收货后调用接口、提示成功并刷新', async () => {
    receiveMock.mockResolvedValue({
      success: true,
      data: {
        id: 'po-2b2',
        order_number: 'INB-PO-INB-T57-002',
        received_at: '2026-11-30 15:00',
        movement_no: 'MV-INB-PO-INB-T57-002',
        purchase_order_completed: true,
      },
    });
    const onChanged = vi.fn();

    render(
      <InboundReceiptDialog
        open
        onClose={vi.fn()}
        onChanged={onChanged}
      />
    );

    await userEvent.click(screen.getByText('scm.inbound_receipt.k18'));

    await waitFor(() => expect(receiveMock).toHaveBeenCalledWith('po-2b2'));
    expect(addNotificationMock).toHaveBeenCalledTimes(1);
    expect(onChanged).toHaveBeenCalledTimes(1);
  });

  it('收货接口失败时展示错误，不通知成功', async () => {
    receiveMock.mockResolvedValue({
      success: false,
      message: '该入库单不是待收货状态，无法重复收货',
    });

    render(
      <InboundReceiptDialog
        open
        onClose={vi.fn()}
      />
    );

    await userEvent.click(screen.getByText('scm.inbound_receipt.k18'));

    await waitFor(() =>
      expect(screen.getByText('该入库单不是待收货状态，无法重复收货')).toBeTruthy()
    );
    expect(addNotificationMock).not.toHaveBeenCalled();
  });

  it('关闭时回调 onClose', async () => {
    const onClose = vi.fn();
    render(
      <InboundReceiptDialog
        open
        onClose={onClose}
      />
    );
    await userEvent.click(screen.getByText('scm.inbound_receipt.k20'));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
