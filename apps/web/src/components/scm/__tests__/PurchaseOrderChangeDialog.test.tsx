import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';

import PurchaseOrderChangeDialog from '@/components/scm/PurchaseOrderChangeDialog';

const preview = vi.fn();
const apply = vi.fn();

vi.mock('@/api/scm/purchaseOrderChange', () => ({
  purchaseOrderChange: {
    preview: (...args: unknown[]) => preview(...args),
    apply: (...args: unknown[]) => apply(...args),
    terminate: vi.fn(),
  },
}));

const notify = vi.fn();
vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: unknown) => unknown) =>
    selector({ addNotification: notify }),
}));

vi.mock('lucide-react', () => ({
  Save: () => <span aria-hidden='true' />,
}));

const basePreview = {
  orderId: 'po-1',
  poNo: 'PO-20261130-002',
  status: 'confirmed',
  changeable: true,
  blockReason: null,
  receivedInbounds: 0,
  changeCount: 0,
  expectedDate: '2026-12-10',
  totalAmount: 6400,
  items: [
    {
      lineNo: 1,
      itemName: '冷轧钢板',
      specification: '1.5mm',
      unit: '吨',
      quantity: 8,
      unitPrice: 800,
      totalPrice: 6400,
    },
  ],
};

const submit = () => screen.getByRole('button', { name: /提交变更/ });

describe('PurchaseOrderChangeDialog', () => {
  beforeEach(() => {
    preview.mockReset();
    apply.mockReset();
    notify.mockReset();
  });

  it('加载后展示原合计，并禁用未改动时的提交', async () => {
    preview.mockResolvedValue({ success: true, data: basePreview });
    render(
      <PurchaseOrderChangeDialog
        open
        orderId='po-1'
        orderNo='PO-20261130-002'
        onClose={vi.fn()}
        onChanged={vi.fn()}
      />
    );

    await waitFor(() => expect(screen.getByText('冷轧钢板')).toBeInTheDocument());
    expect(submit()).toBeDisabled();
  });

  it('改单价后实时算出差额，并提交行级变更', async () => {
    preview.mockResolvedValue({ success: true, data: basePreview });
    apply.mockResolvedValue({
      success: true,
      data: {
        orderId: 'po-1',
        poNo: 'PO-20261130-002',
        changeNo: 1,
        beforeTotal: 6400,
        afterTotal: 8000,
        changedLines: 1,
      },
    });
    const onChanged = vi.fn();

    render(
      <PurchaseOrderChangeDialog
        open
        orderId='po-1'
        orderNo='PO-20261130-002'
        onClose={vi.fn()}
        onChanged={onChanged}
      />
    );

    await waitFor(() => expect(screen.getByText('冷轧钢板')).toBeInTheDocument());

    const inputs = document.querySelectorAll('input[type="number"]');
    expect(inputs.length).toBe(2);
    // 第 2 个数字输入是单价
    fireEvent.change(inputs[1], { target: { value: '1000' } });
    await waitFor(() => expect(document.body.textContent).toContain('8000.00'));

    fireEvent.change(screen.getByLabelText(/变更原因/), {
      target: { value: '供应商涨价，重新议价' },
    });
    await waitFor(() => expect(submit()).not.toBeDisabled());

    fireEvent.click(submit());
    await waitFor(() =>
      expect(apply).toHaveBeenCalledWith('po-1', {
        expectedDate: '2026-12-10',
        items: [{ lineNo: 1, quantity: 8, unitPrice: 1000 }],
        reason: '供应商涨价，重新议价',
      })
    );
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
  });

  it('已收货订单不可变更时给出阻断原因', async () => {
    preview.mockResolvedValue({
      success: true,
      data: {
        ...basePreview,
        changeable: false,
        receivedInbounds: 1,
        blockReason: '订单已有 1 张收货入库单，不可变更，请改用终止剩余',
      },
    });
    render(
      <PurchaseOrderChangeDialog
        open
        orderId='po-1'
        onClose={vi.fn()}
        onChanged={vi.fn()}
      />
    );

    await waitFor(() =>
      expect(screen.getByText(/已有 1 张收货入库单/)).toBeInTheDocument()
    );
    expect(submit()).toBeDisabled();
  });
});
