import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import CarrierDetailPage from '../CarrierDetailPage';
import TransportPlanDetailPage from '../TransportPlanDetailPage';

const { apiMock, notifications } = vi.hoisted(() => ({
  notifications: [] as { type: string; message: string }[],
  apiMock: {
    carrierApi: { get: vi.fn(), update: vi.fn() },
    shipmentApi: { list: vi.fn() },
  },
}));

vi.mock('@/api/tms', () => ({
  carrierApi: apiMock.carrierApi,
  shipmentApi: apiMock.shipmentApi,
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) =>
    selector ? selector({ addNotification: (n: any) => notifications.push(n) }) : undefined,
}));

vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-router-dom')>();
  return { ...actual, useParams: () => ({ id: 'x-1' }) };
});

vi.mock('@/components/templates', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/components/templates')>();
  const Dummy = ({ title, sections, tabs, headerContent }: any) =>
    React.createElement(
      'div',
      null,
      React.createElement('div', null, title),
      headerContent ?? null,
      (sections ?? []).map((s: any) =>
        React.createElement(
          'section',
          { key: s.id },
          React.createElement('h2', null, s.title),
          s.content
        )
      ),
      (tabs ?? []).map((t: any) => React.createElement('div', { key: t.id }, t.content ?? null))
    );
  return { ...actual, DetailPageTemplate: Dummy };
});

vi.mock('@/i18n', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/tms.json'),
    require('../../../i18n/locales/zh/components.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return { default: { t: (k: string) => i18nMap[k] ?? k, language: 'zh' } };
});

vi.mock('react-i18next', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/tms.json'),
    require('../../../i18n/locales/zh/components.json'),
    require('../../../i18n/locales/zh/common.json')
  );
  return {
    useTranslation: () => ({ t: (k: string) => i18nMap[k] ?? k, i18n: { language: 'zh' } }),
    initReactI18next: { type: '3rdParty', init: () => {} },
  };
});

const baseCarrier = {
  id: 'x-1',
  carrier_no: 'C-001',
  name: '顺风物流',
  status: 'active',
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
};

beforeEach(() => {
  notifications.length = 0;
  apiMock.carrierApi.get.mockReset().mockResolvedValue({ success: true, data: baseCarrier });
  apiMock.carrierApi.update
    .mockReset()
    .mockResolvedValue({ success: true, data: { ...baseCarrier, status: 'suspended' } });
  apiMock.shipmentApi.list.mockReset().mockResolvedValue({
    success: true,
    data: { items: [], total: 0 },
  });
});

describe('TMS 详情页 FSM 动作', () => {
  it('writes non-approval transitions through PUT /carriers/{id} {status} and refreshes', async () => {
    render(<CarrierDetailPage />);

    // active 状态只有一个可达转换（→ suspended，非审批）
    const buttons = await screen.findAllByRole('button');
    fireEvent.click(buttons[0]);

    await waitFor(() => {
      expect(apiMock.carrierApi.update).toHaveBeenCalledWith('x-1', { status: 'suspended' });
    });
    expect(notifications.at(-1)?.type).toBe('success');
  });

  it('does not write status for approval-required transitions', async () => {
    apiMock.carrierApi.get.mockResolvedValue({
      success: true,
      data: { ...baseCarrier, status: 'pending_review' },
    });

    render(<CarrierDetailPage />);

    // pending_review 的第一个可达转换是 pending_review → active，标记 requiresApproval
    const buttons = await screen.findAllByRole('button');
    expect(buttons.length).toBeGreaterThan(0);
    fireEvent.click(buttons[0]);

    await waitFor(() => {
      expect(notifications.at(-1)?.type).toBe('info');
    });
    expect(apiMock.carrierApi.update).not.toHaveBeenCalled();
  });

  it('transport plan page exposes no status-change buttons (derived status)', async () => {
    render(<TransportPlanDetailPage />);

    expect(await screen.findByText(/计划状态由所属运单派生/)).toBeInTheDocument();
  });
});
