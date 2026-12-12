import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';

import OpeningBalancePage from '../OpeningBalancePage';

const h = vi.hoisted(() => ({
  notifyError: vi.fn(),
  notifySuccess: vi.fn(),
  refetch: vi.fn(),
  importFn: vi.fn(),
}));
const notifyError = h.notifyError;
const notifySuccess = h.notifySuccess;
const refetch = h.refetch;
const importFn = h.importFn;

vi.mock('@/hooks/useNotification', () => ({
  useNotification: () => ({ error: h.notifyError, success: h.notifySuccess, info: vi.fn() }),
}));
vi.mock('@/hooks/useFinance', () => ({
  useAccountTree: () => ({
    data: { data: { asset: [], liability: [], equity: [], cost: [], expense: [], income: [] } },
    isLoading: false,
    error: null,
  }),
  useOpeningBalances: () => ({
    data: {
      data: {
        items: [
          {
            id: '1',
            company_id: 'c1',
            subject_code: '1001',
            subject_name: '库存现金',
            period: '202612',
            debit_balance: 100,
            credit_balance: 0,
          },
        ],
      },
    },
    isLoading: false,
    refetch: h.refetch,
    error: null,
  }),
  useSetOpeningBalance: () => ({ mutateAsync: vi.fn() }),
  useCarryForwardOpeningBalance: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('@/api/finance/openingBalance', () => ({
  // 批量导入的方法名是 bulkImport（早期叫 import，改名后测试没跟上）
  openingBalanceApi: { bulkImport: h.importFn },
}));
vi.mock('@/components/templates', () => ({
  ListPageTemplate: ({
    actions,
    children,
  }: {
    actions?: Array<{ label: React.ReactNode; onClick?: () => void }>;
    children?: React.ReactNode;
  }) => (
    <div>
      {(actions ?? []).map((a, i) => (
        <button
          key={i}
          onClick={a.onClick}
        >
          {a.label}
        </button>
      ))}
      {children}
    </div>
  ),
}));
vi.mock('@/components', () => ({ StatCardGroup: () => null }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k } }));

describe('OpeningBalancePage 导入/导出', () => {
  beforeEach(() => {
    notifyError.mockReset();
    notifySuccess.mockReset();
    importFn.mockReset();
  });

  it('导出：点击导出会生成 CSV 下载并提示成功', () => {
    render(<OpeningBalancePage />);
    const createObjectURL = vi.fn(() => 'blob:mock');
    const revokeObjectURL = vi.fn();
    Object.defineProperty(globalThis.URL, 'createObjectURL', {
      value: createObjectURL,
      configurable: true,
    });
    Object.defineProperty(globalThis.URL, 'revokeObjectURL', {
      value: revokeObjectURL,
      configurable: true,
    });
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    const buttons = screen.getAllByRole('button');
    fireEvent.click(buttons[buttons.length - 1]);
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(click).toHaveBeenCalledTimes(1);
    expect(notifySuccess).toHaveBeenCalled();
    click.mockRestore();
  });

  it('导入：CSV 合法时调用 batch 接口并刷新', async () => {
    importFn.mockResolvedValue({
      success: true,
      data: { success_count: 2, failed_count: 0, errors: [] },
    });
    const { container } = render(<OpeningBalancePage />);
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    const csv =
      'company_id,subject_code,period,debit_balance,credit_balance\n' +
      'c1,1001,202612,100,0\n' +
      'c1,1002,202612,0,50\n';
    const file = {
      text: async () => csv,
    } as unknown as File;
    Object.defineProperty(input, 'files', { value: [file], configurable: true });
    fireEvent.change(input);
    await vi.waitFor(() => expect(importFn).toHaveBeenCalledTimes(1));
    const rows = importFn.mock.calls[0][0] as Array<Record<string, unknown>>;
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatchObject({ company_id: 'c1', subject_code: '1001', debit_balance: 100 });
    expect(rows[1]).toMatchObject({ credit_balance: 50 });
    await vi.waitFor(() => expect(notifySuccess).toHaveBeenCalled());
    expect(refetch).toHaveBeenCalled();
  });

  it('导入：表头缺 company_id 时报错且不发请求', async () => {
    const { container } = render(<OpeningBalancePage />);
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    const file = {
      text: async () => 'subject_code,debit_balance\n1001,100\n',
    } as unknown as File;
    Object.defineProperty(input, 'files', { value: [file], configurable: true });
    fireEvent.change(input);
    await vi.waitFor(() => expect(notifyError).toHaveBeenCalled());
    expect(importFn).not.toHaveBeenCalled();
  });
});
