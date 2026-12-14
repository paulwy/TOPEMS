import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import SrmContractDetailPage from '../SrmContractDetailPage';

const { srmApiMock } = vi.hoisted(() => ({
  srmApiMock: {
    getContract: vi.fn(),
    getContractTerms: vi.fn(),
    createContractTerms: vi.fn(),
  },
}));

vi.mock('@/api/srm', () => ({ srmApi: srmApiMock }));

vi.mock('@/store', () => {
  const addNotification = vi.fn();
  return {
    useNotificationStore: (selector?: any) =>
      selector ? selector({ addNotification }) : { addNotification },
  };
});

vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-router-dom')>();
  return { ...actual, useParams: () => ({ id: 'c-1' }) };
});

// setup-mocks 的 DetailPageTemplate 桩只渲染 children，sections 不渲染；
// 这里替换成会渲染每个 section 标题与内容的桩。
vi.mock('@/components/templates', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/components/templates')>();
  return {
    ...actual,
    DetailPageTemplate: ({ sections }: any) =>
      React.createElement(
        'div',
        null,
        (sections ?? []).map((s: any) =>
          React.createElement(
            'section',
            { key: s.id },
            React.createElement('div', null, s.title),
            s.content
          )
        )
      ),
  };
});

vi.mock('@/i18n', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/pages.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    default: { t: (k: string) => i18nMap[k] ?? k, language: 'zh' },
  };
});

vi.mock('react-i18next', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/pages.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    useTranslation: () => ({ t: (k: string) => i18nMap[k] ?? k, i18n: { language: 'zh' } }),
    initReactI18next: { type: '3rdParty', init: () => {} },
  };
});

const contract = {
  id: 'c-1',
  contractNo: 'SC-2026-001',
  supplier_id: 's-1',
  supplier_name: '华东供应商',
  title: '年度框架合同',
  contract_type: 'framework',
  total_amount: 100000,
  currency: 'CNY',
  status: 'active',
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-02T00:00:00Z',
};

const terms = [
  {
    id: 't-1',
    tenant_id: 't-1',
    contract_id: 'c-1',
    term_type: 'payment',
    title: 'Payment Terms',
    content: 'Net 30 days',
    sort_order: 1,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  },
];

beforeEach(() => {
  srmApiMock.getContract.mockReset().mockResolvedValue({ success: true, data: contract });
  srmApiMock.getContractTerms.mockReset().mockResolvedValue({ success: true, data: terms });
  srmApiMock.createContractTerms
    .mockReset()
    .mockResolvedValue({ success: true, data: [{ ...terms[0], id: 't-2' }] });
});

describe('SrmContractDetailPage — 合同条款', () => {
  it('lists terms from GET /supplier-contracts/{id}/terms', async () => {
    render(<SrmContractDetailPage />);

    expect(await screen.findByText('合同条款')).toBeInTheDocument();
    expect(screen.getByText('Net 30 days')).toBeInTheDocument();
    expect(srmApiMock.getContractTerms).toHaveBeenCalledWith('c-1');
  });

  it('submits new terms with contract_id filled from path', async () => {
    render(<SrmContractDetailPage />);

    fireEvent.click(await screen.findByText('新增条款'));

    await waitFor(() => {
      expect(screen.getByText('新增合同条款')).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText('条款类型'), { target: { value: 'delivery' } });
    fireEvent.change(screen.getByLabelText('标题'), { target: { value: 'Delivery Terms' } });
    fireEvent.click(screen.getByText('提交'));

    await waitFor(() => {
      expect(srmApiMock.createContractTerms).toHaveBeenCalledWith('c-1', [
        expect.objectContaining({ term_type: 'delivery', title: 'Delivery Terms', sort_order: 2 }),
      ]);
    });
  });
});
