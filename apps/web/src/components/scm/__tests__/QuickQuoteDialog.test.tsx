import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';

import QuickQuoteDialog from '@/components/scm/QuickQuoteDialog';

const lines = vi.fn();
const create = vi.fn();
const detail = vi.fn();
const replace = vi.fn();

vi.mock('@/api/scm/inquiryQuickQuote', () => ({
  inquiryQuickQuote: {
    lines: (...args: unknown[]) => lines(...args),
    create: (...args: unknown[]) => create(...args),
    detail: (...args: unknown[]) => detail(...args),
    replace: (...args: unknown[]) => replace(...args),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: unknown) => unknown) =>
    selector({ addNotification: vi.fn() }),
}));

vi.mock('lucide-react', () => ({
  FilePlus: () => <span>icon</span>,
}));

const baseLine = {
  inquiryItemId: '11111111-1111-1111-1111-111111111111',
  itemName: '冷轧钢板',
  specification: '1.5mm',
  unit: '吨',
  quantity: 4,
  targetPrice: 5000,
};

const renderDialog = (onDone = vi.fn()) =>
  render(
    <QuickQuoteDialog
      open
      inquiryId='inq-1'
      inquiryNo='RFQ-1'
      supplierId='sup-1'
      supplierName='河北恒力'
      onClose={vi.fn()}
      onDone={onDone}
    />
  );

describe('QuickQuoteDialog', () => {
  beforeEach(() => {
    lines.mockReset();
    create.mockReset();
  });

  it('按目标价预填单价并算出合计', async () => {
    lines.mockResolvedValue({ success: true, data: [baseLine], message: '' });
    renderDialog();

    await waitFor(() => expect(screen.getByText('冷轧钢板')).toBeTruthy());
    // 目标价 5000 × 4 吨 = 20000
    await waitFor(() => expect(screen.getAllByText('20000.00').length).toBeGreaterThan(0));
    const input = screen.getByDisplayValue('5000') as HTMLInputElement;
    expect(input).toBeTruthy();
  });

  it('改单价后按新价提交，且默认 submit', async () => {
    lines.mockResolvedValue({ success: true, data: [baseLine], message: '' });
    create.mockResolvedValue({
      success: true,
      data: {
        quoteId: 'q1',
        quoteNo: 'QT-1',
        status: 'submitted',
        totalAmount: 18000,
        lineCount: 1,
      },
      message: '',
    });
    const onDone = vi.fn();
    renderDialog(onDone);

    await waitFor(() => expect(screen.getByText('冷轧钢板')).toBeTruthy());
    const input = screen.getByDisplayValue('5000');
    fireEvent.change(input, { target: { value: '4500' } });
    await waitFor(() => expect(screen.getAllByText('18000.00').length).toBeGreaterThan(0));

    fireEvent.click(screen.getByText('提交报价'));

    await waitFor(() => expect(create).toHaveBeenCalledTimes(1));
    const [, payload] = create.mock.calls[0];
    expect(payload).toMatchObject({
      supplierId: 'sup-1',
      submit: true,
      items: [{ inquiryItemId: baseLine.inquiryItemId, unitPrice: 4500 }],
    });
    await waitFor(() => expect(onDone).toHaveBeenCalled());
  });

  it('单价留空时不允许提交', async () => {
    lines.mockResolvedValue({ success: true, data: [baseLine], message: '' });
    renderDialog();

    await waitFor(() => expect(screen.getByText('冷轧钢板')).toBeTruthy());
    fireEvent.change(screen.getByDisplayValue('5000'), { target: { value: '' } });
    const submit = screen.getByText('提交报价').closest('button') as HTMLButtonElement;
    await waitFor(() => expect(submit.disabled).toBe(true));
  });

  it('改价模式预填原报价单价，保存走 replace', async () => {
    lines.mockResolvedValue({ success: true, data: [baseLine], message: '' });
    detail.mockResolvedValue({
      success: true,
      data: {
        quoteId: 'q1',
        quoteNo: 'QT-1',
        supplierId: 'sup-1',
        status: 'submitted',
        totalAmount: 24000,
        deliveryDays: 20,
        items: [{ inquiryItemId: baseLine.inquiryItemId, unitPrice: 1200 }],
      },
      message: '',
    });
    replace.mockResolvedValue({
      success: true,
      data: {
        quoteId: 'q1',
        quoteNo: 'QT-1',
        status: 'submitted',
        totalAmount: 22000,
        lineCount: 1,
      },
      message: '',
    });
    const onDone = vi.fn();
    render(
      <QuickQuoteDialog
        open
        inquiryId='inq-1'
        inquiryNo='RFQ-1'
        supplierId='sup-1'
        supplierName='河北恒力'
        quoteId='q1'
        onClose={vi.fn()}
        onDone={onDone}
      />
    );

    // 原报价 1200 覆盖目标价 5000
    await waitFor(() => expect(screen.getByDisplayValue('1200')).toBeTruthy());
    fireEvent.change(screen.getByDisplayValue('1200'), { target: { value: '1100' } });
    fireEvent.click(screen.getByText('保存修改'));

    await waitFor(() => expect(replace).toHaveBeenCalledTimes(1));
    const [inquiryId, quoteId, payload] = replace.mock.calls[0];
    expect(inquiryId).toBe('inq-1');
    expect(quoteId).toBe('q1');
    expect(payload).toMatchObject({
      items: [{ inquiryItemId: baseLine.inquiryItemId, unitPrice: 1100 }],
    });
    expect(create).not.toHaveBeenCalled();
    await waitFor(() => expect(onDone).toHaveBeenCalled());
  });
});
