import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import DeliveryReceiveDialog from '@/components/scm/DeliveryReceiveDialog';

const { previewFixture, blockedFixture, candidateFixture, receiveMock, refetchMock, addNotificationMock } =
  vi.hoisted(() => ({
    previewFixture: {
      appointment_no: 'DA-DEMO-T60',
      status: 'approved',
      delivery_date: '2026-11-30',
      supplier_name: 'AUTOname471960',
      destination_warehouse: '原材料仓库',
      purchase_order: {
        id: 'po-t60',
        po_no: 'PO-DEMO-T60',
        status: 'confirmed',
        total_amount: 3850,
        supplier_name: 'AUTOname471960',
        expected_date: '2026-11-30',
      },
      items: [
        {
          line_no: 1,
          item_name: '铝合金型材 6063',
          specification: '80x40x2.0mm',
          unit: '米',
          quantity: 100,
          unit_price: 38.5,
          total_price: 3850,
        },
      ],
      total_quantity: 100,
      existing_inbound: null,
      candidates: [],
      can_receive: true,
      block_reason: null,
    },
    blockedFixture: {
      appointment_no: 'DA-DEMO-T61',
      status: 'pending',
      delivery_date: '2026-12-01',
      supplier_name: 'AUTOname471960',
      destination_warehouse: null,
      purchase_order: null,
      items: [],
      total_quantity: 0,
      existing_inbound: null,
      candidates: [],
      can_receive: false,
      block_reason: '当前状态为pending，仅已审批或已到货的预约可入库',
    },
    candidateFixture: {
      appointment_no: 'DA-DEMO-T62',
      status: 'approved',
      delivery_date: '2026-12-01',
      supplier_name: 'AUTOname471960',
      destination_warehouse: null,
      purchase_order: null,
      items: [],
      total_quantity: 0,
      existing_inbound: null,
      candidates: [
        {
          id: 'po-t62',
          po_no: 'PO-DEMO-T60',
          status: 'confirmed',
          total_amount: 3850,
          supplier_name: 'AUTOname471960',
          expected_date: '2026-11-30',
        },
      ],
      can_receive: false,
      block_reason: '该预约尚未关联采购订单，请先关联后再入库',
    },
    receiveMock: vi.fn().mockResolvedValue({
      success: true,
      data: {
        appointment_no: 'DA-DEMO-T60',
        appointment_status: 'completed',
        purchase_order_no: 'PO-DEMO-T60',
        inbound_order_id: 'inb-t60',
        inbound_order_no: 'INB-DA-DEMO-T60',
        inbound_reused: false,
        movement_no: 'MV-INB-DA-DEMO-T60',
        total_quantity: 100,
        purchase_order_completed: true,
        stock_lines_updated: 1,
        stock_lines_skipped: 0,
      },
    }),
    refetchMock: vi.fn().mockResolvedValue({}),
    addNotificationMock: vi.fn(),
  }));

let currentPreview: any = previewFixture;

vi.mock('@/api/scm', () => ({
  scmApi: {
    deliveryReceipt: {
      preview: vi.fn().mockImplementation(async () => ({ success: true, data: currentPreview })),
      receive: receiveMock,
    },
  },
}));

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: () => ({ addNotification: addNotificationMock }),
}));

vi.mock('@/lib/reactQuery', () => ({
  QUERY_KEYS: { SCM: { DELIVERY_APPOINTMENTS: ['scm', 'delivery-appointments'] } },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: () => ({
    data: currentPreview,
    isLoading: false,
    isError: false,
    refetch: refetchMock,
  }),
  useQueryClient: () => ({
    invalidateQueries: vi.fn().mockResolvedValue(undefined),
  }),
  useMutation: () => ({ mutate: vi.fn(), isPending: false }),
  useQueryClient_: () => ({}),
}));

describe('DeliveryReceiveDialog', () => {
  beforeEach(() => {
    currentPreview = previewFixture;
    receiveMock.mockClear();
    addNotificationMock.mockClear();
  });

  it('展示关联采购订单与收货明细，并允许确认入库', async () => {
    render(
      <DeliveryReceiveDialog
        open
        appointmentId='apt-t60'
        onClose={() => {}}
      />
    );

    expect(await screen.findByText('PO-DEMO-T60')).toBeTruthy();
    expect(screen.getByText('铝合金型材 6063')).toBeTruthy();
    expect(screen.getAllByText('3,850.00').length).toBeGreaterThan(0);

    const confirm = screen.getByRole('button', { name: '确认入库' });
    await userEvent.click(confirm);

    await waitFor(() => expect(receiveMock).toHaveBeenCalledTimes(1));
    expect(receiveMock.mock.calls[0][0]).toBe('apt-t60');
  });

  it('预约未到审批态时禁用确认按钮并提示原因', async () => {
    currentPreview = blockedFixture;
    render(
      <DeliveryReceiveDialog
        open
        appointmentId='apt-t61'
        onClose={() => {}}
      />
    );

    expect(await screen.findByText(/仅已审批或已到货的预约可入库/)).toBeTruthy();
    const confirm = screen.getByRole('button', { name: '确认入库' }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
  });

  it('未关联采购订单时给出候选订单，点一下即带着订单入库', async () => {
    currentPreview = candidateFixture;
    render(
      <DeliveryReceiveDialog
        open
        appointmentId='apt-t62'
        onClose={() => {}}
      />
    );

    const useThis = await screen.findByRole('button', { name: '用此订单入库' });
    await userEvent.click(useThis);

    await waitFor(() => expect(receiveMock).toHaveBeenCalledTimes(1));
    expect(receiveMock.mock.calls[0][1]).toEqual({ purchase_order_id: 'po-t62' });
  });
});
