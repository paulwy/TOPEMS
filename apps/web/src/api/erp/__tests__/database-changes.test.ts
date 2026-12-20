import { describe, it, expect, vi, beforeEach } from 'vitest';

import { databaseApi } from '../database';
import apiClient from '../../client';

vi.mock('../../client', () => {
  const erp = { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() };
  const client = { erp, finance: erp };
  return { default: client, apiClient: client, downloadBlob: vi.fn() };
});

describe('databaseApi.listDbChanges', () => {
  const erp = apiClient.erp as unknown as { get: ReturnType<typeof vi.fn> };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('透传 1-based 分页与表名过滤', async () => {
    erp.get.mockResolvedValue({
      success: true,
      data: { items: [], total: 0, page: 2, page_size: 20 },
    });

    await databaseApi.listDbChanges({ page: 2, page_size: 20, table_name: 'erp_orders' });

    expect(erp.get).toHaveBeenCalledWith('/db/changes', {
      params: { page: 2, page_size: 20, table_name: 'erp_orders' },
    });
  });

  it('无参数时不造过滤条件', async () => {
    erp.get.mockResolvedValue({
      success: true,
      data: { items: [], total: 0, page: 1, page_size: 20 },
    });

    await databaseApi.listDbChanges();

    expect(erp.get).toHaveBeenCalledWith('/db/changes', { params: undefined });
  });
});
