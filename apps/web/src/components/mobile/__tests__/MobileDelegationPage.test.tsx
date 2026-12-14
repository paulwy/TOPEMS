import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import MobileDelegationPage from '../MobileDelegationPage';

const list = vi.fn();
const create = vi.fn();
const update = vi.fn();
const remove = vi.fn();

vi.mock('@/api/mobile/delegations', () => ({
  default: {
    list: (...args: unknown[]) => list(...args),
    create: (...args: unknown[]) => create(...args),
    update: (...args: unknown[]) => update(...args),
    remove: (...args: unknown[]) => remove(...args),
  },
}));

const rows = [
  {
    id: 'd-1',
    delegator_id: 'u-me',
    delegator_name: '我',
    delegate_id: 'u-2',
    delegate_name: '张三',
    reason: '出差',
    status: 'active',
    scope: 'all',
    start_date: '2026-12-01T00:00:00Z',
    end_date: '2026-12-10T00:00:00Z',
    created_at: '2026-11-30T00:00:00Z',
    direction: 'given',
  },
  {
    id: 'd-2',
    delegator_id: 'u-3',
    delegator_name: '李四',
    delegate_id: 'u-me',
    delegate_name: '我',
    reason: null,
    status: 'active',
    scope: 'specific_types',
    approval_types: ['leave'],
    start_date: '2026-12-02T00:00:00Z',
    end_date: null,
    created_at: '2026-11-30T00:00:00Z',
    direction: 'received',
  },
  {
    id: 'd-3',
    delegator_id: 'u-me',
    delegate_id: 'u-4',
    delegate_name: '王五',
    reason: null,
    status: 'revoked',
    scope: 'all',
    start_date: '2026-11-01T00:00:00Z',
    end_date: null,
    created_at: '2026-10-30T00:00:00Z',
    direction: 'given',
  },
];

describe('MobileDelegationPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    list.mockResolvedValue({ success: true, message: '', data: rows });
    create.mockResolvedValue({ success: true, message: '', data: rows[0] });
    update.mockResolvedValue({ success: true, message: '', data: rows[0] });
    remove.mockResolvedValue({ success: true, message: '', data: { id: 'd-1', deleted: true } });
  });

  it('renders rows, direction and status chips', async () => {
    renderWithProviders(<MobileDelegationPage />);
    await waitFor(() => {
      expect(list).toHaveBeenCalled();
      expect(screen.getByText('张三')).toBeInTheDocument();
      expect(screen.getByText('王五')).toBeInTheDocument();
    });
    expect(screen.getAllByText('生效中').length).toBeGreaterThan(0);
    expect(screen.getByText('已撤回')).toBeInTheDocument();
    expect(screen.getAllByText('我发起').length).toBeGreaterThan(0);
    expect(screen.getByText('受托给我')).toBeInTheDocument();
  });

  it('only exposes revoke/delete on active delegations given by me', async () => {
    renderWithProviders(<MobileDelegationPage />);
    await waitFor(() => expect(screen.getByText('张三')).toBeInTheDocument());
    // d-1 生效+我发起 → 有撤回/删除；d-2 受托给我 → 无；d-3 已撤回 → 无
    expect(screen.getAllByRole('button', { name: '撤回' })).toHaveLength(1);
    expect(screen.getAllByRole('button', { name: '删除' })).toHaveLength(1);
  });

  it('creates a delegation with scope types', async () => {
    renderWithProviders(<MobileDelegationPage />);
    await waitFor(() => expect(screen.getByText('张三')).toBeInTheDocument());

    fireEvent.click(screen.getByRole('button', { name: '新建委托' }));
    fireEvent.change(await screen.findByLabelText('受托人 ID（用户 UUID）'), {
      target: { value: 'u-new' },
    });
    // 默认 scope=all 不渲染类型输入，切到 specific_types 后才出现
    fireEvent.mouseDown(screen.getByLabelText('委托范围'));
    fireEvent.click(await screen.findByRole('option', { name: '指定审批类型' }));
    fireEvent.change(await screen.findByLabelText('审批类型（逗号分隔）'), {
      target: { value: 'leave, expense' },
    });
    fireEvent.change(screen.getByLabelText('委托原因'), { target: { value: '休假' } });

    fireEvent.click(screen.getByRole('button', { name: '确定创建' }));

    await waitFor(() => {
      expect(create).toHaveBeenCalledWith({
        delegate_id: 'u-new',
        reason: '休假',
        scope: 'specific_types',
        approval_types: ['leave', 'expense'],
        start_date: undefined,
        end_date: undefined,
      });
    });
  });

  it('revokes via PUT status=revoked', async () => {
    renderWithProviders(<MobileDelegationPage />);
    await waitFor(() => expect(screen.getByText('张三')).toBeInTheDocument());

    fireEvent.click(screen.getByRole('button', { name: '撤回' }));
    await waitFor(() => expect(update).toHaveBeenCalledWith('d-1', { status: 'revoked' }));
  });

  it('deletes via DELETE after confirm dialog', async () => {
    renderWithProviders(<MobileDelegationPage />);
    await waitFor(() => expect(screen.getByText('张三')).toBeInTheDocument());

    fireEvent.click(screen.getByRole('button', { name: '删除' }));
    await screen.findByText('删除委托');
    fireEvent.click(screen.getByRole('button', { name: '确认删除' }));

    await waitFor(() => expect(remove).toHaveBeenCalledWith('d-1'));
  });
});
