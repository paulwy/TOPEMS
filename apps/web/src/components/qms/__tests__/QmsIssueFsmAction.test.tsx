import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import QmsIssueDetailPage from '../QmsIssueDetailPage';

const h = vi.hoisted(() => ({
  notifications: [] as any[],
  getIssue: vi.fn(),
  updateIssue: vi.fn(),
  resolveIssue: vi.fn(),
}));

vi.mock('@/api/qms/issue', () => ({
  issueApi: { getIssue: h.getIssue, updateIssue: h.updateIssue, resolveIssue: h.resolveIssue },
}));
vi.mock('@/api/qms/improvement', () => ({
  improvementApi: { listImprovements: vi.fn().mockResolvedValue({ success: true, data: [] }) },
}));
vi.mock('@/api/qms/eightD', () => ({
  eightDApi: { listEightDReports: vi.fn().mockResolvedValue({ success: true, data: [] }) },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) => {
    const state = { addNotification: (n: any) => h.notifications.push(n) };
    return selector ? selector(state) : state;
  },
}));

vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-router-dom')>();
  return { ...actual, useParams: () => ({ id: 'issue-1' }), useNavigate: () => vi.fn() };
});

vi.mock('@/i18n', () => {
  const map = require('../../../i18n/locales/zh/qms.json');
  return { default: { t: (k: string) => map[k] ?? k, language: 'zh' } };
});
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (k: string) => require('../../../i18n/locales/zh/qms.json')[k] ?? k,
  }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}));

vi.mock('@/components/templates/DetailPageTemplate', () => ({
  DetailPageTemplate: ({ title, headerContent }: any) =>
    React.createElement(
      'div',
      null,
      React.createElement('div', null, title),
      headerContent ?? null
    ),
}));

vi.mock('@/components/qms/StatusBadge', () => ({
  StatusBadge: ({ status }: any) => React.createElement('span', null, status),
}));

// 用与控制台一致的 issue 可达表（与真实 FSMActionButtons 同序）
vi.mock('@/components/qms/FSMActionButtons', () => {
  const table: Record<string, Array<{ targetStatus: string; requiresApproval?: boolean }>> = {
    open: [{ targetStatus: 'in_progress' }, { targetStatus: 'cancelled' }],
    in_progress: [
      { targetStatus: 'resolved' },
      { targetStatus: 'open' },
      { targetStatus: 'cancelled' },
    ],
    resolved: [{ targetStatus: 'closed', requiresApproval: true }, { targetStatus: 'in_progress' }],
  };
  return {
    FSMActionButtons: ({ currentStatus, onAction, disabled }: any) =>
      React.createElement(
        'div',
        null,
        (table[currentStatus] ?? []).map((t, i) =>
          React.createElement(
            'button',
            {
              key: `${t.targetStatus}-${i}`,
              disabled,
              onClick: () => onAction(t.targetStatus, !!t.requiresApproval),
            },
            t.targetStatus
          )
        )
      ),
  };
});

const baseIssue = {
  id: 'issue-1',
  issue_no: 'QI-001',
  title: '尺寸超差',
  description: '外径偏大 0.2mm',
  severity: 'major',
  category: 'process',
  status: 'open',
  assignee: 'u-1',
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
};

beforeEach(() => {
  h.notifications.length = 0;
  h.getIssue.mockReset().mockResolvedValue({ success: true, data: baseIssue });
  h.updateIssue
    .mockReset()
    .mockResolvedValue({ success: true, data: { ...baseIssue, status: 'in_progress' } });
  h.resolveIssue
    .mockReset()
    .mockResolvedValue({ success: true, data: { ...baseIssue, status: 'resolved' } });
});

describe('QMS 质量问题详情 FSM 动作', () => {
  it('writes non-approval transitions through PUT /issues/{id}', async () => {
    render(<QmsIssueDetailPage />);

    // open 状态可达转换：in_progress（k5）、cancelled（k6）
    const buttons = await screen.findAllByRole('button');
    fireEvent.click(buttons[0]);

    await waitFor(() =>
      expect(h.updateIssue).toHaveBeenCalledWith(
        'issue-1',
        expect.objectContaining({ status: 'in_progress' })
      )
    );
    expect(h.notifications.at(-1)?.type).toBe('success');
  });

  it('resolved goes through the dedicated resolve endpoint', async () => {
    h.getIssue.mockResolvedValue({ success: true, data: { ...baseIssue, status: 'in_progress' } });
    render(<QmsIssueDetailPage />);

    // in_progress 的第一个可达转换是 resolved（专用端点）
    const buttons = await screen.findAllByRole('button');
    fireEvent.click(buttons[0]);

    await waitFor(() => expect(h.resolveIssue).toHaveBeenCalledWith('issue-1'));
  });

  it('approval-required transition only informs, never writes status', async () => {
    h.getIssue.mockResolvedValue({ success: true, data: { ...baseIssue, status: 'resolved' } });
    render(<QmsIssueDetailPage />);

    const buttons = await screen.findAllByRole('button');
    fireEvent.click(buttons[0]); // resolved → closed（审批）

    await waitFor(() => expect(h.notifications.at(-1)?.type).toBe('info'));
    expect(h.updateIssue).not.toHaveBeenCalled();
    expect(h.resolveIssue).not.toHaveBeenCalled();
  });
});
