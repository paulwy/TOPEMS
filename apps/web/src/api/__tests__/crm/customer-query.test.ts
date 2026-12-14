import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../client', () => {
  const mockCrmClient = {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    delete: vi.fn(),
  };
  return {
    apiClient: { crm: mockCrmClient },
    default: { crm: mockCrmClient },
  };
});

describe('CRM customer list query contract', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('sends canonical rating/industry filters with the CRM camelCase page size', async () => {
    const { customerApi } = await import('../../crm/customer');
    const { apiClient } = await import('../../client');
    (apiClient.crm.get as vi.Mock).mockResolvedValue({ data: { list: [], total: 0 } });

    await customerApi.list({
      page: 1,
      pageSize: 10,
      rating: 'A',
      industry: '制造业',
    });

    expect(apiClient.crm.get).toHaveBeenCalledWith('/customers', {
      params: {
        page: 1,
        pageSize: 10,
        rating: 'A',
        industry: '制造业',
      },
    });
  });
});
