import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockFinanceClient = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  return { apiClient: { finance: mockFinanceClient }, default: { finance: mockFinanceClient } };
});

const ok = (data: unknown) => ({ success: true, data, message: 'ok' });

describe('Finance Settlement V55 API', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('对账：规则/批量/单笔/结果/通过/争议 路径正确', async () => {
    const { settlementV55Api } = await import('../finance/settlementV55');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    const put = apiClient.finance.put as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));
    put.mockResolvedValue(ok(null));

    await settlementV55Api.createReconRule({ name: 'exact', match_type: 'exact' });
    expect(post).toHaveBeenCalledWith('/finance-v55/reconcile/rules', {
      name: 'exact',
      match_type: 'exact',
    });

    await settlementV55Api.listReconRules({ enabled: true });
    expect(get).toHaveBeenCalledWith('/finance-v55/reconcile/rules', { params: { enabled: true } });

    const batch = { bank_transactions: [], system_records: [] };
    await settlementV55Api.reconcileBatch(batch);
    expect(post).toHaveBeenCalledWith('/finance-v55/reconcile/batch', batch);

    const single = {
      bank_transaction: {
        id: 'b1',
        date: '2026-12-08',
        description: 'd',
        amount: 1,
        currency: 'CNY',
        reference: 'r',
        counterparty: 'c',
      },
      system_record: {
        id: 's1',
        date: '2026-12-08',
        record_type: 'receivable',
        amount: 1,
        currency: 'CNY',
        reference: 'r',
        counterparty: 'c',
      },
    };
    await settlementV55Api.reconcileSingle(single);
    expect(post).toHaveBeenCalledWith('/finance-v55/reconcile/single', single);

    await settlementV55Api.getReconResults({ status: 'matched' });
    expect(get).toHaveBeenCalledWith('/finance-v55/reconcile/results', {
      params: { status: 'matched' },
    });

    await settlementV55Api.approveMatch('m1');
    expect(put).toHaveBeenCalledWith('/finance-v55/reconcile/match/m1/approve', {});

    await settlementV55Api.disputeMatch('m1');
    expect(put).toHaveBeenCalledWith('/finance-v55/reconcile/match/m1/dispute', {});
  });

  it('发票：识别/列表/详情/校验/过账/匹配 路径正确', async () => {
    const { settlementV55Api } = await import('../finance/settlementV55');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));

    await settlementV55Api.recognizeInvoice({ raw_text: 'invoice' });
    expect(post).toHaveBeenCalledWith('/finance-v55/invoice/recognize', { raw_text: 'invoice' });

    await settlementV55Api.listInvoices({ status: 'verified' });
    expect(get).toHaveBeenCalledWith('/finance-v55/invoices', { params: { status: 'verified' } });

    await settlementV55Api.getInvoice('i1');
    expect(get).toHaveBeenCalledWith('/finance-v55/invoice/i1');

    await settlementV55Api.validateInvoice('i1');
    expect(post).toHaveBeenCalledWith('/finance-v55/invoice/i1/validate', {});

    await settlementV55Api.postInvoice('i1');
    expect(post).toHaveBeenCalledWith('/finance-v55/invoice/i1/post', {});

    await settlementV55Api.matchInvoice({ invoice_id: 'i1', purchase_order_id: 'po1' });
    expect(post).toHaveBeenCalledWith('/finance-v55/invoice/match', {
      invoice_id: 'i1',
      purchase_order_id: 'po1',
    });
  });

  it('付款：发起/状态/冲正/列表/调度/方式 路径正确', async () => {
    const { settlementV55Api } = await import('../finance/settlementV55');
    const { apiClient } = await import('../client');
    const post = apiClient.finance.post as vi.Mock;
    const get = apiClient.finance.get as vi.Mock;
    post.mockResolvedValue(ok(null));
    get.mockResolvedValue(ok(null));

    const initiate = {
      amount: 100,
      currency: 'CNY',
      from_account: 'a',
      to_account: 'b',
      method: 'bank_transfer',
      reference: 'r',
    };
    await settlementV55Api.initiatePayment(initiate);
    expect(post).toHaveBeenCalledWith('/finance-v55/payment/initiate', initiate);

    await settlementV55Api.getPaymentStatus('p1');
    expect(get).toHaveBeenCalledWith('/finance-v55/payment/p1/status');

    await settlementV55Api.reversePayment('p1');
    expect(post).toHaveBeenCalledWith('/finance-v55/payment/p1/reverse', {});

    await settlementV55Api.listPayments({ status: 'completed' });
    expect(get).toHaveBeenCalledWith('/finance-v55/payments', {
      params: { status: 'completed' },
    });

    const schedule = { ...initiate, scheduled_at: '2026-12-09T10:00:00.000Z' };
    await settlementV55Api.schedulePayment(schedule);
    expect(post).toHaveBeenCalledWith('/finance-v55/payment/schedule', schedule);

    await settlementV55Api.getSupportedMethods();
    expect(get).toHaveBeenCalledWith('/finance-v55/payment/methods');
  });
});
