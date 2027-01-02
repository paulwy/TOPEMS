import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';

import PurchaseOrderIntegrityDialog from '@/components/scm/PurchaseOrderIntegrityDialog';

const overview = vi.fn();
const recalcTotal = vi.fn();
const placeholderLine = vi.fn();
const placeholderLines = vi.fn();
const purgeShellDrafts = vi.fn();

vi.mock('@/api/scm/purchaseOrderIntegrity', () => ({
  purchaseOrderIntegrity: {
    overview: (...args: unknown[]) => overview(...args),
    recalcTotal: (...args: unknown[]) => recalcTotal(...args),
    placeholderLine: (...args: unknown[]) => placeholderLine(...args),
    placeholderLines: (...args: unknown[]) => placeholderLines(...args),
    purgeShellDrafts: (...args: unknown[]) => purgeShellDrafts(...args),
  },
}));

const notify = vi.fn();
vi.mock('@/store', () => ({
  useNotificationStore: (selector: (s: unknown) => unknown) =>
    selector({ addNotification: notify }),
}));

vi.mock('lucide-react', () => ({
  Calculator: () => <span aria-hidden='true' />,
  Check: () => <span aria-hidden='true' />,
  FilePlus: () => <span aria-hidden='true' />,
  Pencil: () => <span aria-hidden='true' />,
  Trash2: () => <span aria-hidden='true' />,
}));

const shellItem = {
  id: 'po-shell',
  poNo: 'PO-20261130-002',
  status: 'closed',
  totalAmount: '3200',
  lineCount: 0,
  lineSum: '0',
  delta: '-3200',
  receivedInbounds: 0,
  hasRequisition: true,
  issue: 'shell' as const,
  advice: '没有明细行：补明细或按表头生成占位明细后才能转入库单',
};

const mismatchItem = {
  id: 'po-mismatch',
  poNo: 'PO-20261130-009',
  status: 'approved',
  totalAmount: '1000',
  lineCount: 2,
  lineSum: '1200',
  delta: '200',
  receivedInbounds: 0,
  hasRequisition: false,
  issue: 'mismatch' as const,
  advice: '明细合计与表头金额不一致：按明细重算即可对齐，不影响明细内容',
};

const renderDialog = (onFixLines = vi.fn(), onChanged = vi.fn()) =>
  render(
    <PurchaseOrderIntegrityDialog
      open
      onClose={vi.fn()}
      onFixLines={onFixLines}
      onChanged={onChanged}
    />
  );

describe('PurchaseOrderIntegrityDialog', () => {
  beforeEach(() => {
    overview.mockReset();
    recalcTotal.mockReset();
    placeholderLine.mockReset();
    placeholderLines.mockReset();
    purgeShellDrafts.mockReset();
    notify.mockReset();
  });

  it('列出空壳单与金额不一致，并给出汇总', async () => {
    overview.mockResolvedValue({
      success: true,
      data: {
        summary: { totalOrders: 74, shellOrders: 1, mismatchOrders: 1 },
        items: [shellItem, mismatchItem],
      },
    });
    renderDialog();

    await waitFor(() => expect(screen.getByText('PO-20261130-002')).toBeInTheDocument());
    expect(screen.getByText('PO-20261130-009')).toBeInTheDocument();
    expect(screen.getByText(/74 张采购订单/)).toBeInTheDocument();
    expect(screen.getByText('无明细')).toBeInTheDocument();
    expect(screen.getByText('金额不一致')).toBeInTheDocument();
  });

  it('生成占位明细需要二次确认，确认后调用接口', async () => {
    overview.mockResolvedValue({
      success: true,
      data: {
        summary: { totalOrders: 74, shellOrders: 1, mismatchOrders: 0 },
        items: [shellItem],
      },
    });
    placeholderLine.mockResolvedValue({
      success: true,
      data: {
        orderId: 'po-shell',
        poNo: 'PO-20261130-002',
        lineNo: 1,
        itemName: '[待补全] PO-20261130-002 表头金额',
        quantity: 1,
        unitPrice: '3200',
        totalAmount: '3200',
      },
    });
    const onChanged = vi.fn();
    renderDialog(vi.fn(), onChanged);

    await waitFor(() => expect(screen.getByText('PO-20261130-002')).toBeInTheDocument());

    fireEvent.click(screen.getByRole('button', { name: '生成占位明细' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: '确认生成占位明细' })).toBeInTheDocument()
    );
    expect(placeholderLine).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: '确认生成占位明细' }));
    await waitFor(() => expect(placeholderLine).toHaveBeenCalledWith('po-shell'));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
  });

  it('金额不一致时按明细重算，并把差额报给用户', async () => {
    overview.mockResolvedValue({
      success: true,
      data: {
        summary: { totalOrders: 74, shellOrders: 0, mismatchOrders: 1 },
        items: [mismatchItem],
      },
    });
    recalcTotal.mockResolvedValue({
      success: true,
      data: {
        orderId: 'po-mismatch',
        poNo: 'PO-20261130-009',
        beforeTotal: 1000,
        afterTotal: 1200,
        lineCount: 2,
      },
    });
    renderDialog();

    await waitFor(() => expect(screen.getByText('PO-20261130-009')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: '按明细重算' }));

    await waitFor(() => expect(recalcTotal).toHaveBeenCalledWith('po-mismatch'));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        expect.objectContaining({
          title: '金额已对齐',
          message: 'PO-20261130-009：1,000.00 → 1,200.00',
        })
      )
    );
  });

  it('批量生成占位只选中金额大于 0 的空壳单，并回报跳过的张数', async () => {
    const zeroItem = {
      ...shellItem,
      id: 'po-zero',
      poNo: 'PO-20261130-003',
      totalAmount: '0',
      delta: '0',
      advice: '表头金额为 0',
    };
    overview.mockResolvedValue({
      success: true,
      data: {
        summary: { totalOrders: 3, shellOrders: 2, mismatchOrders: 0 },
        items: [shellItem, zeroItem],
      },
    });
    placeholderLines.mockResolvedValue({
      success: true,
      data: {
        processed: 1,
        skipped: [{ orderId: 'po-zero', poNo: 'PO-20261130-003', reason: '表头金额为 0' }],
        dryRun: false,
      },
    });
    renderDialog();

    await waitFor(() => expect(screen.getByText('PO-20261130-002')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /批量生成占位（1）/ }));
    await waitFor(() => expect(screen.getByText(/1 张表头金额为 0 会跳过/)).toBeInTheDocument());
    expect(placeholderLines).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: '确认批量生成' }));
    await waitFor(() => expect(placeholderLines).toHaveBeenCalledWith(['po-shell']));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        expect.objectContaining({
          title: '已批量生成占位明细',
          message: '处理 1 张订单，跳过 1 张（表头金额为 0，需直接补明细）',
        })
      )
    );
  });

  it('清理空草稿只选草稿状态且金额为 0 的空壳单', async () => {
    const draftZero = {
      ...shellItem,
      id: 'po-draft-zero',
      poNo: 'PO-20261130-010',
      status: 'draft',
      totalAmount: '0',
      delta: '0',
      advice: '草稿空壳单',
    };
    const confirmedShell = {
      ...shellItem,
      id: 'po-confirmed',
      poNo: 'PO-20261130-011',
      status: 'confirmed',
    };
    overview.mockResolvedValue({
      success: true,
      data: {
        summary: { totalOrders: 3, shellOrders: 2, mismatchOrders: 0 },
        items: [draftZero, confirmedShell],
      },
    });
    purgeShellDrafts.mockResolvedValue({
      success: true,
      data: { purged: 1, skipped: [], dryRun: false },
    });
    renderDialog();

    await waitFor(() => expect(screen.getByText('PO-20261130-010')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /清理空草稿（1）/ }));
    await waitFor(() => expect(screen.getByText(/将软删 1 张/)).toBeInTheDocument());
    expect(purgeShellDrafts).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: '确认清理' }));
    await waitFor(() => expect(purgeShellDrafts).toHaveBeenCalledWith(['po-draft-zero']));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        expect.objectContaining({
          title: '已清理空草稿单',
          message: '软删 1 张没有明细、没有金额的草稿订单',
        })
      )
    );
  });
});
