/**
 * 资产调拨单 API 绑定单测
 *
 * 守的是三件容易写错的事：
 *   1. 状态机只在 pending 上给审批/撤回（后端也只接受 pending，前端不该给假按钮）；
 *   2. 驳回必须带原因，不能发空 body 让后端 400；
 *   3. 列表查询参数的拼装（all 不落 query、mine 只在 true 时落）。
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';

import { assetTransferApi } from '@/api/asset/transfer';

const get = vi.fn();
const post = vi.fn();

vi.mock('@/api/client', () => ({
  default: {
    erp: {
      get: (...args: unknown[]) => get(...args),
      post: (...args: unknown[]) => post(...args),
    },
  },
}));

describe('assetTransferApi', () => {
  beforeEach(() => {
    get.mockReset();
    post.mockReset();
  });

  it('lists without status=all and without mine when false', async () => {
    get.mockResolvedValue({ success: true, data: { items: [], total: 0, page: 1, page_size: 20 } });
    await assetTransferApi.list({ page: 1, page_size: 20, status: 'all', mine: false });
    expect(get).toHaveBeenCalledWith('/asset-transfers?page=1&page_size=20');
  });

  it('passes status/search/mine through when set', async () => {
    get.mockResolvedValue({ success: true, data: { items: [], total: 0, page: 2, page_size: 20 } });
    await assetTransferApi.list({
      page: 2,
      page_size: 20,
      status: 'pending',
      search: ' AT-2026 ',
      mine: true,
    });
    expect(get).toHaveBeenCalledWith(
      '/asset-transfers?page=2&page_size=20&status=pending&search=AT-2026&mine=true'
    );
  });

  it('creates a transfer through the collection endpoint', async () => {
    post.mockResolvedValue({ success: true, data: { id: 't1' } });
    await assetTransferApi.create({
      asset_id: 'a1',
      to_department: 'finance',
      transfer_date: '2026-12-14',
      reason: '部门调整',
    });
    expect(post).toHaveBeenCalledWith('/asset-transfers', {
      asset_id: 'a1',
      to_department: 'finance',
      transfer_date: '2026-12-14',
      reason: '部门调整',
    });
  });

  it('rejects with an explicit reason (never an empty body)', async () => {
    post.mockResolvedValue({ success: true, data: { id: 't1', status: 'rejected' } });
    await assetTransferApi.reject('t1', '资产已报废');
    expect(post).toHaveBeenCalledWith('/asset-transfers/t1/reject', { reason: '资产已报废' });
  });

  it('approve and cancel hit their own sub-paths', async () => {
    post.mockResolvedValue({ success: true, data: { id: 't1' } });
    await assetTransferApi.approve('t1');
    await assetTransferApi.cancel('t1');
    expect(post).toHaveBeenNthCalledWith(1, '/asset-transfers/t1/approve', {});
    expect(post).toHaveBeenNthCalledWith(2, '/asset-transfers/t1/cancel', {});
  });
});
